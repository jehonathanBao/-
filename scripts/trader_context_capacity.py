"""Transaction-scoped WAL capacity proof for the research-only worker.

Worker integration is under review, not activated. A header alone is no proof.
"""
from __future__ import annotations

from dataclasses import dataclass, field
import os
from pathlib import Path
import stat
import struct
import sqlite3
import sys
import threading
import time
from contextlib import contextmanager
from collections.abc import Callable


@dataclass(frozen=True)
class WalStamp:
    identity: tuple[int, int]
    header: bytes = field(repr=False)
    page_size: int
    length: int

    def same_generation(self, other: WalStamp) -> bool:
        return self.identity == other.identity and self.header == other.header


def _page_size(header: bytes) -> int:
    if len(header) != 32:
        raise ValueError('capacity_wal_header_incomplete')
    magic, version, page_size = struct.unpack('>III', header[:12])
    if magic not in (0x377F0682, 0x377F0683) or version != 3007000:
        raise ValueError('capacity_wal_format_unsupported')
    if not 512 <= page_size <= 65536 or page_size & (page_size-1):
        raise ValueError('capacity_wal_page_size_invalid')
    words = struct.unpack(('>' if magic & 1 else '<') + '6I', header[:24])
    first = second = 0
    for index in range(0, 6, 2):
        first = (first + words[index] + second) & 0xFFFFFFFF
        second = (second + words[index+1] + first) & 0xFFFFFFFF
    if (first, second) != struct.unpack('>II', header[24:]):
        raise ValueError('capacity_wal_header_checksum_invalid')
    return page_size


def read_wal_stamp(database: Path, *, expected: WalStamp | None = None) -> WalStamp:
    """Read only two headers; reject identity, header, or length races.

    Length includes preallocated or incomplete tails, intentionally. Callers must
    still validate the database snapshot, layout, and writer transition.
    """
    path = Path(str(database) + '-wal')
    descriptor = None
    try:
        if path.is_symlink():
            raise ValueError('capacity_wal_symlink')
        descriptor = os.open(path, os.O_RDONLY | getattr(os, 'O_BINARY', 0)
                             | getattr(os, 'O_NOFOLLOW', 0) | getattr(os, 'O_NONBLOCK', 0))
        before = os.fstat(descriptor)
        header = os.read(descriptor, 32)
        after = os.fstat(descriptor)
        current = path.stat()
        # Bracket metadata with header reads. Restart may keep inode and length.
        os.lseek(descriptor, 0, os.SEEK_SET)
        again = os.read(descriptor, 32)
        identity = (before.st_dev, before.st_ino)
        if (not stat.S_ISREG(before.st_mode) or path.is_symlink()
                or identity != (after.st_dev, after.st_ino)
                or identity != (current.st_dev, current.st_ino)
                or header != again or after.st_size < before.st_size):
            raise ValueError('capacity_wal_identity_or_header_changed')
        value = WalStamp(identity, header, _page_size(header), max(before.st_size, after.st_size))
        if expected is not None and (not expected.same_generation(value) or value.length < expected.length):
            raise ValueError('capacity_wal_generation_or_length_changed')
        return value
    except OSError:
        raise ValueError('capacity_wal_unavailable') from None
    finally:
        if descriptor is not None:
            os.close(descriptor)


class CapacityUnavailable(ValueError):
    """No proven allowance; never an assertion that the exact limit was hit."""


class CapacityIdentityLost(CapacityUnavailable):
    """Terminal connection fault, never a request to refresh the same handle."""


class CapacityConnectionUnusable(CapacityUnavailable):
    """SQLite connection state could not be restored; no further business SQL."""


@dataclass(frozen=True)
class SqliteHandle:
    descriptor: int
    identity: tuple[int, int]
    path: Path


class CapacityPreparationChanged(CapacityUnavailable):
    """An external commit changed preparation; retry by taking a fresh view."""
    def __init__(self,when):
        super().__init__('capacity_preparation_changed')
        self.when=when if when in ('before_begin','after_begin') else 'unknown'


def _observe(trace,stage):
    """Diagnostics may fail; they never gain transaction authority."""
    if trace is not None:
        try:
            trace(stage)
        except Exception:
            pass


@dataclass(frozen=True)
class ReadProof:
    connection: sqlite3.Connection = field(repr=False)
    serial: int
    epoch: int
    schema: tuple[int, int]
    changes: int
    upper_bytes: int
    intake_available: bool
    exact_snapshot: bool


@dataclass(frozen=True)
class WriteProof:
    connection: sqlite3.Connection = field(repr=False)
    serial: int
    upper_bytes: int
    page_size: int
    used_pages: int
    page_count: int


class CapacityBaseline:
    """Amortize exact scans without retaining a SQLite read transaction.

    A closed exact snapshot plus the whole same-generation WAL is deliberately
    an upper bound. Age limits reuse; physical WAL size is never a WAL limit.
    The actual capacity policy remains unchanged. Unknown/near-limit proofs
    never produce an approximate overflow or an allowance.
    """
    def __init__(self, database: Path, *, intake_limit: int = 242*1024*1024,
                 hard_limit: int = 250*1024*1024, max_age: float = 30,
                 monotonic: Callable[[], float] = time.monotonic,
                 identity_loss_handler: Callable[[], None] | None = None,
                 connection_failure_handler: Callable[[], None] | None = None):
        self.path = Path(database).absolute()
        self.intake_limit, self.hard_limit = intake_limit, hard_limit
        self.max_age, self.clock = max_age, monotonic
        self._connection = None
        self._handles: dict[str, SqliteHandle] = {}
        self._before_open = {}
        self._identity_lost = False
        self._connection_unusable = False
        self._identity_loss_handler = identity_loss_handler
        self._connection_failure_handler = connection_failure_handler
        self._stamp = None
        self._serial = 0
        self._denied = False
        self._write = None
        self._read = None
        self._committing = False

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()

    def _lost(self):
        self._identity_lost = True
        # Production terminates here, before any rollback or SQLite close.
        if self._identity_loss_handler is not None:
            self._identity_loss_handler()
        raise CapacityIdentityLost('capacity_connection_identity_lost')

    def _unusable(self):
        self._connection_unusable = True
        self.close()
        if self._connection_failure_handler is not None:
            self._connection_failure_handler()
        raise CapacityConnectionUnusable('capacity_connection_restore_failed')

    def _descriptors(self):
        """Observe metadata only. Never open main/SHM, including via /proc."""
        found = {}
        for entry in Path('/proc/self/fd').iterdir():
            try:
                target = str(entry.readlink())
                if target in (str(self.path), str(self.path)+'-wal', str(self.path)+'-shm'):
                    info = entry.stat()
                    found[int(entry.name)] = (target, info.st_dev, info.st_ino)
            except FileNotFoundError:
                continue  # The directory iterator's own FD may already close.
        return found

    def _capture(self, suffix, before):
        path = Path(str(self.path)+suffix)
        after = self._descriptors()
        candidates = [(fd, row) for fd, row in after.items()
                      if row[0] == str(path) and before.get(fd) != row]
        if len(candidates) != 1:
            self._lost()  # Ambiguous/reused pre-existing FD is not attribution.
        fd, (_, device, inode) = candidates[0]
        self._handles[suffix] = SqliteHandle(fd, (device, inode), path)

    @contextmanager
    def connect(self, *, timeout=.005, factory=sqlite3.Connection, create=False):
        """Own one connection from SQLite open through SQLite-managed close.

        Linux binding requires a sequential, single-threaded owner. A second
        process may operate normally; arbitrary existing Python connections
        cannot be adopted. Windows exercises portable rules only, not POSIX QA.
        """
        if self._connection is not None or self._identity_lost or self._connection_unusable:
            raise CapacityUnavailable('capacity_connection_already_owned')
        if self.path.is_symlink():
            raise CapacityUnavailable('capacity_file_symlink')
        if sys.platform == 'linux':
            if threading.active_count() != 1:
                raise CapacityUnavailable('capacity_connection_open_not_serial')
            self._before_open = self._descriptors()
        elif sys.platform != 'win32':
            raise CapacityUnavailable('capacity_connection_platform_unsupported')
        # Production never recreates a missing database or research protocol.
        uri = self.path.as_uri()+('?mode=rwc' if create else '?mode=rw')
        c = sqlite3.connect(uri, uri=True, timeout=timeout, factory=factory)
        self._connection = c
        try:
            if sys.platform == 'linux':
                self._capture('', self._before_open)
            else:
                info = self.path.stat()
                self._handles[''] = SqliteHandle(-1, (info.st_dev, info.st_ino), self.path)
            self._identity()
            yield c
        finally:
            self.close()
            if not self._identity_lost:
                self._identity()
                c.close()  # VFS knows which other SQLite locks must survive.
                self._connection = None
                self._handles.clear()

    def _seal_wal(self):
        if '-wal' in self._handles:
            return
        if sys.platform == 'linux':
            before = self._descriptors()
            self._pragma(self._connection, 'main.schema_version')
            after = self._descriptors()
            # Usually first schema pin opens this connection's WAL. Synthetic
            # setup may already have opened it; require unique attribution to
            # the controlled open interval in that case too.
            fresh = {fd: row for fd, row in after.items()
                     if row[0] == str(self.path)+'-wal' and before.get(fd) != row}
            self._capture('-wal', before if fresh else self._before_open)
            shm = [(fd,row) for fd,row in after.items() if row[0] == str(self.path)+'-shm']
            if len(shm) != 1:
                self._lost()
            fd, (_, device, inode) = shm[0]
            self._handles['-shm'] = SqliteHandle(fd, (device,inode), Path(str(self.path)+'-shm'))
        else:
            for suffix in ('-wal','-shm'):
                path = Path(str(self.path)+suffix)
                info = path.stat()
                self._handles[suffix] = SqliteHandle(-1, (info.st_dev,info.st_ino), path)
        self._identity()

    @property
    def needs_refresh(self) -> bool:
        # Idle hint only: no capacity is granted by a filesystem observation.
        # Catch ordinary restart before preparation, avoiding a wasted five-
        # second scheduling cycle. An active transaction owns its frozen proof.
        if self._connection_unusable:
            raise CapacityConnectionUnusable('capacity_connection_restore_failed')
        if self._read is not None or self._write is not None:
            return False
        if self._stamp is None or self.clock()-self._created>=self.max_age:
            return True
        try:
            self._identity()
            read_wal_stamp(self.path,expected=self._stamp)
            return False
        except CapacityIdentityLost:
            raise
        except (OSError,ValueError):
            self.close()
            return True

    def close(self):
        self._serial += 1
        self._stamp = None
        self._write = None
        self._read = None
        # SQLite owns all main/WAL/SHM descriptors for the entire connection
        # lifetime. Cache invalidation must never close one of those handles.

    def _identity(self):
        if self._identity_lost:
            self._lost()
        if self._connection is None or '' not in self._handles:
            raise CapacityUnavailable('capacity_owned_connection_required')
        try:
            for handle in self._handles.values():
                current = handle.path.lstat()
                if not stat.S_ISREG(current.st_mode) or (current.st_dev,current.st_ino) != handle.identity:
                    self._lost()
                if sys.platform == 'linux':
                    held = os.fstat(handle.descriptor)
                    target = (Path('/proc/self/fd')/str(handle.descriptor)).readlink()
                    if (held.st_dev,held.st_ino) != handle.identity or target != handle.path or held.st_nlink != 1:
                        self._lost()
        except OSError:
            self._lost()

    def _wal_identity(self):
        if '-wal' not in self._handles:
            raise CapacityUnavailable('capacity_wal_unavailable')
        self._identity()

    @property
    def identity_lost(self):
        return self._identity_lost

    @property
    def connection_unusable(self):
        return self._connection_unusable

    def check_connection(self, c):
        if c is not self._connection:
            raise CapacityUnavailable('capacity_owned_connection_required')
        if self._connection_unusable:
            raise CapacityConnectionUnusable('capacity_connection_restore_failed')
        self._identity()

    @staticmethod
    def _pragma(c, name):
        return c.execute('PRAGMA '+name).fetchone()[0]

    def _state(self, c):
        self.check_connection(c)
        # schema_version pins the view before any filesystem observation.
        schema = (self._pragma(c, 'main.schema_version'), self._pragma(c, 'temp.schema_version'))
        if (self._pragma(c, 'journal_mode') != 'wal' or self._pragma(c, 'auto_vacuum') != 0
                or self._pragma(c, 'page_size') != self._page_size):
            raise CapacityUnavailable('capacity_layout_changed')
        databases = c.execute('PRAGMA database_list').fetchall()
        main = [Path(row[2]).absolute() for row in databases if row[1]=='main']
        if main != [self.path] or any(row[1] not in ('main', 'temp') for row in databases):
            raise CapacityUnavailable('capacity_connection_mismatch')
        return self._pragma(c, 'data_version'), schema, c.total_changes

    def _layout(self, c):
        for schema in ('main', 'temp'):
            if c.execute('SELECT 1 FROM '+schema+'.sqlite_master WHERE type=\'trigger\' LIMIT 1').fetchone():
                raise CapacityUnavailable('capacity_trigger_unsupported')
        if c.execute("SELECT 1 FROM temp.sqlite_master WHERE name GLOB 'contract_trader_context_*' LIMIT 1").fetchone():
            raise CapacityUnavailable('capacity_temp_namespace_unsupported')
        if c.execute("SELECT 1 FROM pragma_table_list WHERE schema='main' AND name GLOB 'contract_trader_context_*' AND type!='table' LIMIT 1").fetchone():
            raise CapacityUnavailable('capacity_virtual_namespace_unsupported')
        tables = c.execute("SELECT name,sql FROM sqlite_master WHERE type='table'").fetchall()
        for name, sql in tables:
            owned = name.startswith('contract_trader_context_research_')
            if owned and 'AUTOINCREMENT' in (sql or '').upper():
                raise CapacityUnavailable('capacity_autoincrement_unsupported')
            quoted = '"'+name.replace('"', '""')+'"'
            foreign = c.execute('PRAGMA foreign_key_list('+quoted+')').fetchall()
            if foreign and (owned or any(row[2].lower().startswith('contract_trader_context_research_') for row in foreign)):
                raise CapacityUnavailable('capacity_foreign_key_unsupported')

    def refresh(self, deadline: float):
        c = self._connection
        if c is None or c.in_transaction or self._read is not None or self._write is not None:
            raise CapacityUnavailable('capacity_idle_owned_connection_required')
        self.close()
        started = self.clock()
        self.check_connection(c)
        try:
            c.execute('PRAGMA query_only=ON');c.execute('BEGIN')
            self._seal_wal()
            self._page_size = self._pragma(c,'page_size')
            epoch, schema, _ = self._state(c)
            self._layout(c);self._identity()
            stamp = read_wal_stamp(self.path)
            if self._handles['-wal'].identity != stamp.identity:
                self._lost()
            c.set_progress_handler(lambda:int(self.clock()>=deadline),2000)
            exact = self._namespace_bytes(c)
            self._identity()
            stamp = read_wal_stamp(self.path,expected=stamp)
            if self.clock()>=deadline or self._state(c)[1]!=schema:
                raise CapacityUnavailable('capacity_refresh_unavailable')
            c.set_progress_handler(None,0)
            c.rollback()
            # SQLite-managed handles prevent inode ABA; no read txn survives.
            stamp = read_wal_stamp(self.path,expected=stamp)
        except Exception:
            self.close()
            raise
        finally:
            if not self._identity_lost:
                self._identity()
                try:
                    c.set_progress_handler(None,0)
                    c.rollback()
                    c.execute('PRAGMA query_only=OFF')
                    restored = not c.in_transaction and self._pragma(c,'query_only') == 0
                except Exception:
                    self._unusable()
                if not restored:
                    self._unusable()
        # Publish only after the owned connection is known to be usable again.
        self._stamp, self._exact, self._schema, self._created = stamp, exact, schema, started

    def _current(self, c):
        if self._stamp is None or self.clock()-self._created >= self.max_age:
            raise CapacityUnavailable('capacity_baseline_expired')
        self._identity()
        state = self._state(c)
        if state[1]!=self._schema:
            raise CapacityUnavailable('capacity_schema_changed')
        # Complete layout was checked in refresh; both schema cookies must
        # match. Manual cookie rollback or raw database edits are unsupported.
        stamp = read_wal_stamp(self.path,expected=self._stamp)
        if stamp.page_size!=self._page_size:
            raise CapacityUnavailable('capacity_wal_page_size_changed')
        self._stamp = stamp
        upper = self._exact+stamp.length  # Entire bytes: headers and partial tails overcount too.
        return state, upper

    @staticmethod
    def _namespace_bytes(c):
        return c.execute("SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE aggregate=TRUE AND name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')").fetchone()[0]

    def read_view(self, c) -> ReadProof:
        try:
            if not c.in_transaction:
                raise CapacityUnavailable('capacity_read_snapshot_required')
            (epoch,schema,changes),upper = self._current(c)
            # The entire same-generation WAL is already included in upper.
            # Re-scan only when that conservative allowance cannot prove intake,
            # not merely because unrelated/preallocated WAL bytes are large.
            exact = upper>=self.intake_limit
            if exact:
                # Distinct slow read phase, before writer acquisition. An upper
                # estimate never increments overflow or starves existing jobs.
                upper=self._namespace_bytes(c)
                if upper>self.hard_limit:
                    raise CapacityUnavailable('capacity_exact_namespace_exceeds_hard_limit')
            self._read=ReadProof(c,self._serial,epoch,schema,changes,upper,upper<self.intake_limit,exact)
            return self._read
        except (CapacityIdentityLost,CapacityConnectionUnusable):
            raise
        except (OSError,ValueError) as error:
            raise CapacityUnavailable(str(error) if isinstance(error,CapacityUnavailable) else 'capacity_file_changed') from None

    def _authorizer(self, action, table, column, database, origin):
        # Closed action list: native REINDEX can free unrelated pages without
        # invoking a DELETE callback, invalidating a net used-pages allowance.
        denied = True
        if action in (sqlite3.SQLITE_INSERT,sqlite3.SQLITE_UPDATE,sqlite3.SQLITE_DELETE):
            denied = database!='main' or origin is not None or not table.startswith('contract_trader_context_research_')
        elif action in (sqlite3.SQLITE_SELECT,sqlite3.SQLITE_READ,sqlite3.SQLITE_FUNCTION,sqlite3.SQLITE_RECURSIVE):
            denied = False
        elif action==sqlite3.SQLITE_TRANSACTION:
            denied = not (table=='COMMIT' and self._committing)
        elif action==sqlite3.SQLITE_SAVEPOINT:
            denied = column!='research_admission' or self._write is None
        elif action==sqlite3.SQLITE_PRAGMA:
            denied = column is not None or table.lower() not in (
                'schema_version','data_version','page_size','page_count',
                'freelist_count','database_list','journal_mode','auto_vacuum')
        if denied:
            self._denied=True
            return sqlite3.SQLITE_DENY
        return sqlite3.SQLITE_OK

    def enter_writer(self, c, read: ReadProof, *, trace=None) -> WriteProof:
        if c is not self._connection:
            raise CapacityUnavailable('capacity_owned_connection_required')
        issued,self._read=self._read,None
        try:
            if read is not issued or read.connection is not c or read.serial!=self._serial or not c.in_transaction:
                raise CapacityUnavailable('capacity_preparation_mismatch')
            _observe(trace,'recheck_before_begin')
            if self._state(c)!=(read.epoch,read.schema,read.changes):
                raise CapacityPreparationChanged('before_begin')
            c.rollback()
            _observe(trace,'acquire_writer')
            self._identity()
            c.execute('BEGIN IMMEDIATE')
            _observe(trace,'recheck_after_begin')
            state,upper=self._current(c)
            if state!=(read.epoch,read.schema,read.changes):
                raise CapacityPreparationChanged('after_begin')
            if read.exact_snapshot:
                # The same-connection epoch equality proves that the closed RO
                # exact view is still current after acquiring the writer lock.
                upper=read.upper_bytes
            pages=self._pragma(c,'page_count');free=self._pragma(c,'freelist_count')
            self._denied=False;c.set_authorizer(self._authorizer)
            self._write=WriteProof(c,self._serial,upper,self._page_size,pages-free,pages)
            return self._write
        except (CapacityIdentityLost,CapacityConnectionUnusable):
            raise
        except Exception:
            self._identity()
            c.rollback()
            raise

    def upper_after_writes(self, c, write: WriteProof) -> int:
        if write is not self._write or write.connection is not c or write.serial!=self._serial or not c.in_transaction or self._denied:
            raise CapacityUnavailable('capacity_write_scope_invalid')
        self._identity()
        # Own first spill can restart the header. It cannot replace the WAL FD.
        self._wal_identity()
        if self._state(c)[1]!=self._schema:
            raise CapacityUnavailable('capacity_write_schema_changed')
        pages=self._pragma(c,'page_count');free=self._pragma(c,'freelist_count')
        if self._pragma(c,'page_size')!=write.page_size or pages<write.page_count or not 0<=free<=pages:
            raise CapacityUnavailable('capacity_write_layout_changed')
        upper=write.upper_bytes+max(0,pages-free-write.used_pages)*write.page_size
        if upper>self.hard_limit:
            raise CapacityUnavailable('capacity_final_exact_required')
        return upper

    def commit(self, c, write: WriteProof, *, before_commit: Callable[[],None] | None = None, trace=None) -> bool:
        """Measure after every body write and authorize exactly the final COMMIT.

        The returned flag describes cache reuse only. A false flag after a
        successful commit is not a failed or rolled-back research transaction.
        """
        _observe(trace,'final_capacity')
        self.upper_after_writes(c,write)
        _observe(trace,'commit_validation')
        if before_commit is not None:
            before_commit()
        self._committing=True
        try:
            # Expire prepared SQL, including a previously authorized COMMIT.
            c.set_authorizer(self._authorizer)
            _observe(trace,'commit')
            c.commit()
        except BaseException:
            self._committing=False
            try:
                c.set_authorizer(self._authorizer)
            except Exception:
                pass
            raise
        self._committing=False
        # Everything after the successful COMMIT is cache maintenance only.
        _observe(trace,'post_commit')
        return self.finish(c,write)

    def abort(self, c):
        """Owner-only cleanup; no body SQL can end and restart the transaction."""
        self.check_connection(c)
        self._write=None
        self._read=None
        # A work-budget interrupt must not interrupt the cleanup ROLLBACK too.
        # Connection identity is proven above before changing any SQLite state.
        c.set_progress_handler(None,0)
        c.set_authorizer(None)
        c.rollback()

    def finish(self, c, write: WriteProof) -> bool:
        """Post-COMMIT cache maintenance never relabels a committed tick failure."""
        if c is not self._connection:
            raise CapacityUnavailable('capacity_owned_connection_required')
        try:
            self._identity()
            c.set_authorizer(None)
            if c.in_transaction or write is not self._write or write.connection is not c:
                self.close();return False
            self._write=None
            self._current(c)
            return True
        except (CapacityIdentityLost,CapacityConnectionUnusable):
            raise
        except Exception:
            self.close()
            return False
