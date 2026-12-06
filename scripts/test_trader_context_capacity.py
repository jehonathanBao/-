"""Synthetic file-format checks; never opens the production database."""
from contextlib import closing
from dataclasses import replace
from pathlib import Path
import sqlite3
import tempfile
import unittest
import os
from unittest.mock import patch

from trader_context_capacity import read_wal_stamp, CapacityBaseline, CapacityUnavailable, CapacityPreparationChanged


class WalIdentityTests(unittest.TestCase):
    def test_restart_between_header_and_metadata_reads_is_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as c:
                self.seed(c)
                with Path(str(path)+'-wal').open('rb') as f:old=f.read(32)
                c.execute('PRAGMA wal_checkpoint(TRUNCATE)')
                c.execute('INSERT INTO sample VALUES(2,zeroblob(10000))');c.commit()
                with Path(str(path)+'-wal').open('rb') as f:new=f.read(32)
            fixture=Path(folder)/'fixture.sqlite';wal=Path(str(fixture)+'-wal')
            wal.write_bytes(old+b'x'*4096)
            expected=read_wal_stamp(fixture)
            original=os.fstat;calls=[]
            def racing_stat(fd):
                calls.append(fd)
                if len(calls)==2:wal.write_bytes(new+b'x'*4096)
                return original(fd)
            with patch('trader_context_capacity.os.fstat',side_effect=racing_stat):
                with self.assertRaises(ValueError):read_wal_stamp(fixture,expected=expected)

    def seed(self, connection):
        connection.execute('PRAGMA journal_mode=WAL')
        connection.execute('PRAGMA wal_autocheckpoint=0')
        connection.execute('CREATE TABLE sample(k INTEGER PRIMARY KEY,p BLOB)')
        connection.execute('INSERT INTO sample VALUES(1,zeroblob(10000))')
        connection.commit()

    def test_real_sqlite_wal_header_and_generation_restart(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as c:
                self.seed(c)
                first = read_wal_stamp(path)
                self.assertEqual(first.page_size, c.execute('PRAGMA page_size').fetchone()[0])
                self.assertGreater(first.length, 32)
                c.execute('PRAGMA wal_checkpoint(TRUNCATE)')
                c.execute('INSERT INTO sample VALUES(2,zeroblob(10000))');c.commit()
                second = read_wal_stamp(path)
                self.assertFalse(first.same_generation(second))
                with self.assertRaises(ValueError):
                    read_wal_stamp(path, expected=first)

    def test_read_transaction_at_checkpoint_does_not_hide_restart(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as writer, closing(sqlite3.connect(path)) as reader:
                self.seed(writer)
                writer.execute('PRAGMA wal_checkpoint(FULL)')
                reader.execute('BEGIN')
                self.assertEqual(reader.execute('SELECT COUNT(*) FROM sample').fetchone()[0], 1)
                first = read_wal_stamp(path)
                writer.execute('INSERT INTO sample VALUES(2,zeroblob(10000))');writer.commit()
                self.assertEqual(reader.execute('SELECT COUNT(*) FROM sample').fetchone()[0], 1)
                self.assertFalse(first.same_generation(read_wal_stamp(path)))
                with self.assertRaises(ValueError):read_wal_stamp(path, expected=first)
                reader.rollback()

    def test_partial_tail_is_counted_and_same_header_truncation_rejected(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as c:
                self.seed(c)
                with Path(str(path)+'-wal').open('rb') as f:header=f.read(32)
            fixture=Path(folder)/'fixture.sqlite';wal=Path(str(fixture)+'-wal')
            wal.write_bytes(header+b'x'*5000)
            first=read_wal_stamp(fixture)
            with wal.open('ab') as f:f.write(b'partial')
            second=read_wal_stamp(fixture,expected=first)
            self.assertEqual(second.length,first.length+7)
            wal.write_bytes(header+b'x')
            with self.assertRaises(ValueError):read_wal_stamp(fixture,expected=second)

    def test_corrupt_or_partial_header_is_never_a_capacity_proof(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as c:
                self.seed(c)
                with Path(str(path)+'-wal').open('rb') as f:
                    header = f.read(32)
            other = Path(folder)/'fixture.sqlite'
            wal = Path(str(other)+'-wal')
            for value in (b'', header[:31], bytes([header[0]^1])+header[1:], header[:20]+bytes([header[20]^1])+header[21:]):
                with self.subTest(length=len(value)):
                    wal.write_bytes(value)
                    with self.assertRaises(ValueError):read_wal_stamp(other)

    def test_file_replacement_rejects_even_identical_valid_header(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as c:
                self.seed(c)
                with Path(str(path)+'-wal').open('rb') as f:
                    header = f.read(32)
            fixture = Path(folder)/'fixture.sqlite';wal = Path(str(fixture)+'-wal')
            wal.write_bytes(header)
            first = read_wal_stamp(fixture)
            held = Path(folder)/'old.wal';wal.rename(held)
            wal.write_bytes(header)
            second = read_wal_stamp(fixture)
            self.assertFalse(first.same_generation(second))
            with self.assertRaises(ValueError):read_wal_stamp(fixture, expected=first)


class CapacityTransactionTests(unittest.TestCase):
    def test_refresh_restore_failure_discards_proof_and_disables_connection_reuse(self):
        import time
        for fault in ('query_only','progress','rollback'):
            with self.subTest(fault=fault),tempfile.TemporaryDirectory() as folder:
                class RestoreFailure(sqlite3.Connection):
                    armed=False
                    progress_restores=rollback_calls=0
                    def execute(self,sql,*args):
                        if self.armed and fault=='query_only' and sql=='PRAGMA query_only=OFF':
                            raise sqlite3.OperationalError('synthetic restore failure')
                        return super().execute(sql,*args)
                    def set_progress_handler(self,handler,n):
                        if self.armed and handler is None:
                            self.progress_restores+=1
                            if fault=='progress' and self.progress_restores==2:
                                raise sqlite3.OperationalError('synthetic restore failure')
                        return super().set_progress_handler(handler,n)
                    def rollback(self):
                        if self.armed:
                            self.rollback_calls+=1
                            if fault=='rollback' and self.rollback_calls==2:
                                raise sqlite3.OperationalError('synthetic restore failure')
                        return super().rollback()
                with CapacityBaseline(Path(folder)/'sample.sqlite') as proof, proof.connect(create=True,factory=RestoreFailure) as c:
                    self.fixture(c);c.armed=True
                    try:
                        with self.assertRaises((sqlite3.Error,CapacityUnavailable)):
                            proof.refresh(time.monotonic()+5)
                        self.assertIsNone(proof._stamp,'proof published before connection restoration succeeded')
                        with self.assertRaises(CapacityUnavailable):proof.check_connection(c)
                    finally:c.armed=False

    def test_default_connection_refuses_missing_database_without_creating_one(self):
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'missing.sqlite'
            with CapacityBaseline(path) as proof:
                with self.assertRaises(sqlite3.OperationalError):
                    with proof.connect():pass
                self.assertFalse(path.exists())

    def test_refresh_cannot_discard_active_read_proof(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            with CapacityBaseline(Path(folder)/'sample.sqlite') as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');read=proof.read_view(c)
                with self.assertRaises(CapacityUnavailable):proof.refresh(time.monotonic()+5)
                self.assertIs(proof._read,read)
                proof.abort(c)

    def test_existing_foreign_connection_cannot_be_adopted_or_rolled_back(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c, closing(sqlite3.connect(path)) as other:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');read=proof.read_view(c)
                other.execute('BEGIN')
                for action in (lambda:proof.read_view(other),lambda:proof.enter_writer(other,read),
                               lambda:proof.abort(other),lambda:proof.finish(other,None)):
                    with self.assertRaises(CapacityUnavailable):action()
                    self.assertTrue(other.in_transaction)
                other.rollback();proof.abort(c)

    def fixture(self, writer):
        writer.execute('PRAGMA journal_mode=WAL')
        writer.execute('PRAGMA wal_autocheckpoint=0')
        writer.execute('CREATE TABLE contract_trader_context_research_items(k INTEGER PRIMARY KEY,p BLOB)')
        writer.execute('CREATE TABLE unrelated(k INTEGER PRIMARY KEY,p BLOB)')
        writer.execute('CREATE INDEX unrelated_payload ON unrelated(p)')
        writer.execute('INSERT INTO unrelated VALUES(1,zeroblob(100000))')
        writer.commit()

    def exact(self, c):
        return c.execute("SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE aggregate=TRUE AND name IN (SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')").fetchone()[0]

    def test_external_growth_then_owned_transaction_stays_below_proven_bound(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5)
                external.execute('DELETE FROM unrelated')
                external.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(80000))');external.commit()
                c.execute('BEGIN');read=proof.read_view(c)
                self.assertGreaterEqual(read.upper_bytes,self.exact(c))
                write=proof.enter_writer(c,read)
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(2,zeroblob(30000))')
                self.assertGreaterEqual(proof.upper_after_writes(c,write),self.exact(c))
                proof.commit(c,write)
                self.assertEqual(external.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()[0],2)

    def test_external_commit_invalidates_prepared_read_before_write(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');read=proof.read_view(c)
                external.execute('INSERT INTO unrelated VALUES(2,zeroblob(20))');external.commit()
                with self.assertRaises(CapacityUnavailable):proof.enter_writer(c,read)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()[0],0)

    def test_near_limit_rechecks_exact_capacity_and_keeps_maintenance_available(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path,intake_limit=1) as proof, proof.connect(create=True) as c:
                self.fixture(external)
                external.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(10))');external.commit()
                proof.refresh(time.monotonic()+5)
                c.execute('BEGIN')
                read=proof.read_view(c)
                self.assertTrue(read.exact_snapshot)
                self.assertFalse(read.intake_available)
                self.assertEqual(read.upper_bytes,self.exact(c))
                write=proof.enter_writer(c,read)
                # An already admitted paper row can still be evaluated/updated.
                c.execute('UPDATE contract_trader_context_research_items SET p=NULL')
                proof.commit(c,write)
                self.assertEqual(external.execute('SELECT k,p FROM contract_trader_context_research_items').fetchall(),[(1,None)])

    def test_forbidden_dml_or_schema_change_cannot_escape_owned_growth_bound(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                with self.assertRaises(sqlite3.DatabaseError):c.execute('DELETE FROM unrelated')
                with self.assertRaises(CapacityUnavailable):proof.upper_after_writes(c,write)
                proof.abort(c)

    def test_fast_transaction_does_not_rescan_dbstat(self):
        import time
        class NoScan(sqlite3.Connection):
            fast=False
            def execute(self, sql, *args):
                if self.fast and 'dbstat' in sql:raise AssertionError('unexpected global capacity rescan')
                if self.fast and 'foreign_key_list' in sql:raise AssertionError('unexpected unchanged schema rescan')
                return super().execute(sql,*args)
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True,factory=NoScan) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5);c.fast=True
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(20))')
                proof.upper_after_writes(c,write);proof.commit(c,write)

    def test_commit_requires_final_measurement_and_includes_last_body_write(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(1000))')
                with self.assertRaises(sqlite3.DatabaseError):c.commit()
                proof.abort(c)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                before=proof.upper_after_writes(c,write)
                proof.hard_limit=before+4096
                # A write after a prior estimate must be included by commit itself.
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(80000))')
                with self.assertRaises(CapacityUnavailable):proof.commit(c,write)
                proof.abort(c)
                self.assertEqual(external.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()[0],0)

    def test_commit_generation_change_discards_cache_without_relabeling_success(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5)
                external.execute('PRAGMA wal_checkpoint(FULL)')
                old=read_wal_stamp(path)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(1000))')
                kept=proof.commit(c,write)
                self.assertFalse(old.same_generation(read_wal_stamp(path)))
                self.assertFalse(kept)
                self.assertFalse(c.in_transaction)
                self.assertEqual(external.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()[0],1)
                c.execute('BEGIN')
                with self.assertRaises(CapacityUnavailable):proof.read_view(c)
                c.rollback()

    def test_expiry_and_failed_refresh_invalidate_cache_without_closing_sqlite(self):
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite';clock=[0.0]
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path,monotonic=lambda:clock[0]) as proof, proof.connect(create=True) as c:
                self.fixture(external);proof.refresh(5)
                clock[0]=30;c.execute('BEGIN')
                with self.assertRaises(CapacityUnavailable):proof.read_view(c)
                c.rollback()
                with self.assertRaises((CapacityUnavailable,sqlite3.Error)):proof.refresh(29)
                self.assertIsNone(proof._stamp)
                self.assertIs(proof._connection,c)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('PRAGMA query_only').fetchone()[0],0)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM unrelated').fetchone()[0],1)

    def test_layout_escapes_are_rejected_before_or_during_writer(self):
        import time
        definitions=(
            'CREATE TRIGGER unrelated_trigger AFTER INSERT ON unrelated BEGIN SELECT 1; END',
            'CREATE TABLE contract_trader_context_research_fk(k REFERENCES unrelated(k))',
            'CREATE TABLE external_fk(k REFERENCES contract_trader_context_research_items(k))',
            'CREATE TABLE contract_trader_context_research_sequence(k INTEGER PRIMARY KEY AUTOINCREMENT)',
            'CREATE VIRTUAL TABLE contract_trader_context_research_virtual USING fts5(body)',
        )
        for sql in definitions:
            with self.subTest(sql=sql),tempfile.TemporaryDirectory() as folder:
                path=Path(folder)/'sample.sqlite'
                with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                    self.fixture(c);c.execute(sql);c.commit()
                    with self.assertRaises(CapacityUnavailable):proof.refresh(time.monotonic()+5)
                    self.assertIsNone(proof._stamp)
                    self.assertIs(proof._connection,c)
        for sql in ('CREATE TEMP TABLE t(k)', 'SAVEPOINT hidden', "ATTACH ':memory:' AS other", 'PRAGMA user_version=9', 'REINDEX', 'PRAGMA optimize'):
            with self.subTest(sql=sql),tempfile.TemporaryDirectory() as folder:
                path=Path(folder)/'sample.sqlite'
                with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                    self.fixture(c);proof.refresh(time.monotonic()+5)
                    c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                    with self.assertRaises(sqlite3.DatabaseError):c.execute(sql)
                    with self.assertRaises(CapacityUnavailable):proof.upper_after_writes(c,write)
                    proof.abort(c)

    def test_fixed_admission_savepoint_cannot_restart_after_outer_rollback(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('SAVEPOINT research_admission')
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(20))')
                c.execute('ROLLBACK TO research_admission');c.execute('RELEASE research_admission')
                proof.upper_after_writes(c,write)
                with self.assertRaises(sqlite3.DatabaseError):c.rollback()
                c.execute('SAVEPOINT research_admission');c.execute('RELEASE research_admission')
                with self.assertRaises(CapacityUnavailable):proof.upper_after_writes(c,write)
                proof.abort(c);c.execute('BEGIN')
                with self.assertRaises(CapacityUnavailable):proof.upper_after_writes(c,write)
                c.rollback()

    def test_post_commit_cleanup_failure_keeps_durable_success(self):
        import time
        class CleanupFailure(sqlite3.Connection):
            fail_cleanup=False
            def set_authorizer(self, callback):
                if self.fail_cleanup and callback is None:
                    raise OSError('private diagnostic')
                return super().set_authorizer(callback)
            def commit(self):
                super().commit();self.fail_cleanup=True
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True,factory=CleanupFailure) as c:
                self.fixture(external);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(20))')
                self.assertFalse(proof.commit(c,write))
                self.assertEqual(external.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()[0],1)
                self.assertIsNone(proof._stamp)
                c.fail_cleanup=False;c.set_authorizer(None)

    def test_cache_close_never_raw_closes_sqlite_owned_descriptors(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                with patch('trader_context_capacity.os.close',side_effect=AssertionError('raw SQLite FD close')):
                    proof.close()
                self.assertIsNone(proof._stamp)
                self.assertIs(proof._connection,c)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM unrelated').fetchone()[0],1)

    def test_read_only_source_foreign_keys_do_not_disable_research_writer(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c)
                c.execute('CREATE TABLE contract_trader_context_source_parent(k INTEGER PRIMARY KEY)')
                c.execute('CREATE TABLE contract_trader_context_source_child(k REFERENCES contract_trader_context_source_parent(k))')
                c.commit();proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(20))')
                proof.commit(c,write)

    def test_main_temp_or_attached_schema_change_invalidates_fast_proof(self):
        import time
        for sql in ('CREATE TABLE contract_trader_context_source_new(k)',
                    'CREATE TEMP TABLE contract_trader_context_research_items(k)',
                    "ATTACH ':memory:' AS other"):
            with self.subTest(sql=sql),tempfile.TemporaryDirectory() as folder:
                path=Path(folder)/'sample.sqlite'
                with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                    self.fixture(c);proof.refresh(time.monotonic()+5)
                    c.execute(sql);c.commit();c.execute('BEGIN')
                    with self.assertRaises(CapacityUnavailable):proof.read_view(c)
                    c.rollback()

    def test_safe_upper_with_wal_above_64mib_does_not_repeat_namespace_scan(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c)
                c.execute('CREATE TABLE wal_filler(p BLOB)')
                c.execute('INSERT INTO wal_filler VALUES(zeroblob(68157440))');c.commit()
                proof.refresh(time.monotonic()+5)
                exact=self.exact(c)
                self.assertGreater(Path(str(path)+'-wal').stat().st_size,64*1024*1024)
                c.execute('BEGIN')
                with patch.object(proof,'_namespace_bytes',side_effect=AssertionError('safe upper rescanned namespace')):
                    read=proof.read_view(c)
                self.assertFalse(read.exact_snapshot)
                self.assertTrue(read.intake_available)
                self.assertGreaterEqual(read.upper_bytes,exact)
                self.assertLess(read.upper_bytes,proof.intake_limit)
                write=proof.enter_writer(c,read)
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(20))')
                self.assertGreaterEqual(proof.upper_after_writes(c,write),self.exact(c))
                proof.commit(c,write)

    def test_large_physical_wal_uses_exact_view_without_false_capacity_overflow(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path,intake_limit=64*1024) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');read=proof.read_view(c)
                self.assertTrue(read.exact_snapshot)
                self.assertTrue(read.intake_available)
                self.assertEqual(read.upper_bytes,self.exact(c))
                write=proof.enter_writer(c,read)
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(20))')
                proof.commit(c,write)

    def test_upper_equal_to_intake_limit_still_requires_exact_scan(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                proof.intake_limit=proof._exact+read_wal_stamp(path).length
                c.execute('BEGIN')
                read=proof.read_view(c)
                self.assertTrue(read.exact_snapshot)
                self.assertTrue(read.intake_available)
                self.assertEqual(read.upper_bytes,self.exact(c))
                proof.abort(c)

    def test_exact_fallback_preserves_intake_maintenance_and_hard_limit_boundaries(self):
        import time
        for intake_delta,hard_delta in ((4096,8192),(0,8192),(-4096,0),(-8192,-4096)):
            with self.subTest(intake_delta=intake_delta,hard_delta=hard_delta),tempfile.TemporaryDirectory() as folder:
                path=Path(folder)/'sample.sqlite'
                with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                    self.fixture(c)
                    c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,zeroblob(50000))');c.commit()
                    proof.refresh(time.monotonic()+5)
                    exact=self.exact(c)
                    proof.intake_limit=exact+intake_delta;proof.hard_limit=exact+hard_delta
                    c.execute('BEGIN')
                    if hard_delta<0:
                        with self.assertRaises(CapacityUnavailable):proof.read_view(c)
                    else:
                        read=proof.read_view(c)
                        self.assertTrue(read.exact_snapshot)
                        self.assertEqual(read.upper_bytes,exact)
                        self.assertEqual(read.intake_available,intake_delta>0)
                        write=proof.enter_writer(c,read)
                        c.execute('UPDATE contract_trader_context_research_items SET p=NULL')
                        proof.commit(c,write)
                    proof.abort(c)

    def test_exact_read_authority_cannot_be_forged_or_replayed(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');read=proof.read_view(c)
                fake=replace(read,upper_bytes=0,exact_snapshot=True)
                with self.assertRaises(CapacityUnavailable):proof.enter_writer(c,fake)
                self.assertFalse(c.in_transaction)

    def test_idle_preflight_requests_refresh_after_real_wal_restart(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                self.assertFalse(proof.needs_refresh)
                c.execute('PRAGMA wal_checkpoint(TRUNCATE)')
                c.execute('INSERT INTO unrelated VALUES(2,zeroblob(100))');c.commit()
                self.assertTrue(proof.needs_refresh)

    def test_conflict_observation_distinguishes_optimistic_change_from_native_lock(self):
        import time
        for kind in ('before_begin','after_begin','native_lock'):
            with self.subTest(kind=kind),tempfile.TemporaryDirectory() as folder:
                path=Path(folder)/'sample.sqlite';stages=[]
                with closing(sqlite3.connect(path,timeout=.005)) as external, CapacityBaseline(path) as proof, proof.connect(create=True,timeout=.005) as c:
                    self.fixture(c);proof.refresh(time.monotonic()+5)
                    c.execute('BEGIN');read=proof.read_view(c)
                    if kind=='before_begin':
                        c.execute('UPDATE contract_trader_context_research_items SET p=NULL')
                        # An actual row change is needed to change total_changes.
                        c.execute('INSERT INTO contract_trader_context_research_items VALUES(9,NULL)')
                    elif kind=='after_begin':
                        external.execute('UPDATE unrelated SET p=NULL');external.commit()
                    else:external.execute('BEGIN IMMEDIATE')
                    if kind=='native_lock':
                        with self.assertRaises(sqlite3.OperationalError) as caught:proof.enter_writer(c,read,trace=stages.append)
                        self.assertEqual(caught.exception.sqlite_errorcode&255,sqlite3.SQLITE_BUSY)
                        self.assertEqual(stages[-1],'acquire_writer')
                    else:
                        with self.assertRaises(CapacityPreparationChanged) as caught:proof.enter_writer(c,read,trace=stages.append)
                        self.assertEqual(caught.exception.when,kind)
                    self.assertFalse(c.in_transaction)
                    external.rollback()

    def test_post_commit_observer_failure_does_not_relabel_durable_success(self):
        import time
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'sample.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                self.fixture(c);proof.refresh(time.monotonic()+5)
                c.execute('BEGIN');write=proof.enter_writer(c,proof.read_view(c))
                c.execute('INSERT INTO contract_trader_context_research_items VALUES(1,NULL)')
                def trace(stage):
                    if stage=='post_commit':raise OSError('private diagnostic')
                proof.commit(c,write,trace=trace)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_items').fetchone()[0],1)


if __name__ == '__main__':
    unittest.main()
