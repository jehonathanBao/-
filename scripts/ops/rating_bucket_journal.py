"""Transactional scratch journal for synthetic reconciliation experiments.

This deliberately creates its own temporary database. It has no production
path, source ingestion, promotion, notifications, or claim of completeness.
It is a test fixture for the later Rust/database design, not a live writer.
"""
from decimal import Decimal, localcontext
import sqlite3
import tempfile
from pathlib import Path

from rating_bucket_reconcile import _format, _member

MAX_BATCH_MEMBERS = 1024
MAX_BUCKET_MEMBERS = 4096
MAX_TOTAL_MEMBERS = 50_000


class JournalError(Exception):
    pass


class ScratchJournal:
    def __init__(self):
        self._directory = tempfile.TemporaryDirectory(prefix='rating-bucket-journal-')
        self._path = Path(self._directory.name) / 'scratch.sqlite'
        self._conn = None
        self.reopen()
        self._conn.executescript('''
        CREATE TABLE members (
          id TEXT PRIMARY KEY, ts INTEGER NOT NULL, bucket INTEGER NOT NULL,
          side TEXT NOT NULL, qty TEXT NOT NULL, price TEXT NOT NULL,
          first_generation TEXT NOT NULL
        ) WITHOUT ROWID;
        CREATE INDEX members_by_bucket ON members(bucket);
        CREATE TABLE bucket_counts (bucket INTEGER PRIMARY KEY, amount INTEGER NOT NULL);
        CREATE TABLE meta (id INTEGER PRIMARY KEY CHECK(id=1), amount INTEGER NOT NULL);
        INSERT INTO meta VALUES (1, 0);
        CREATE TABLE legacy_fixture (bucket INTEGER PRIMARY KEY, volume TEXT NOT NULL);
        ''')

    def reopen(self):
        if self._conn is not None:
            self._conn.close()
        self._conn = sqlite3.connect(self._path, timeout=0.05, isolation_level=None)

    def close(self):
        if self._conn is not None:
            self._conn.close()
            self._conn = None
        self._directory.cleanup()

    def ingest(self, generation, members):
        if (not isinstance(generation, str) or not 0 < len(generation) <= 64
                or any(not (ch.isascii() and (ch.isalnum() or ch in '-_')) for ch in generation)):
            raise JournalError('invalid_generation')
        if not isinstance(members, list) or len(members) > MAX_BATCH_MEMBERS:
            raise JournalError('batch_capacity')
        normalized = []
        try:
            for item in members:
                if not isinstance(item, dict) or type(item.get('ts_ms')) is not int:
                    raise ValueError('invalid_member')
                bucket = item['ts_ms'] // 1000 * 1000
                if bucket <= 0 or bucket > 2**63 - 1000:
                    raise ValueError('invalid_bucket')
                identity, (ts, side, qty, price) = _member(item, bucket)
                normalized.append((identity, ts, bucket, side, _format(qty), _format(price)))
        except (ValueError, UnicodeError) as exc:
            raise JournalError('invalid_member') from exc
        conn = self._conn
        if conn is None or conn.in_transaction:
            raise JournalError('journal_unavailable')
        try:
            conn.execute('BEGIN IMMEDIATE')
        except sqlite3.OperationalError as exc:
            code = getattr(exc, 'sqlite_errorcode', 0) & 255
            raise JournalError('journal_busy' if code in (sqlite3.SQLITE_BUSY, sqlite3.SQLITE_LOCKED)
                               else 'journal_unavailable') from exc
        try:
            for identity, ts, bucket, side, qty, price in normalized:
                prior = conn.execute('SELECT ts,bucket,side,qty,price FROM members WHERE id=?', (identity,)).fetchone()
                if prior is not None:
                    if prior != (ts, bucket, side, qty, price):
                        raise JournalError('conflicting_trade_identity')
                    continue
                total = conn.execute('SELECT amount FROM meta WHERE id=1').fetchone()[0]
                row = conn.execute('SELECT amount FROM bucket_counts WHERE bucket=?', (bucket,)).fetchone()
                count = row[0] if row else 0
                if total >= MAX_TOTAL_MEMBERS: raise JournalError('journal_capacity')
                if count >= MAX_BUCKET_MEMBERS: raise JournalError('bucket_capacity')
                conn.execute('INSERT INTO members VALUES (?,?,?,?,?,?,?)', (identity, ts, bucket, side, qty, price, generation))
                conn.execute('INSERT INTO bucket_counts VALUES (?,1) ON CONFLICT(bucket) DO UPDATE SET amount=amount+1', (bucket,))
                conn.execute('UPDATE meta SET amount=amount+1 WHERE id=1')
            conn.commit()
        except BaseException:
            conn.rollback()
            raise

    def observed(self, bucket):
        if type(bucket) is not int or bucket <= 0 or bucket % 1000:
            raise JournalError('invalid_bucket')
        if self._conn.execute('SELECT 1 FROM legacy_fixture WHERE bucket=?', (bucket,)).fetchone():
            return {'state':'unknown', 'reason':'legacy_overlap_unknown'}
        rows = self._conn.execute('SELECT side,qty FROM members WHERE bucket=? ORDER BY id LIMIT ?', (bucket, MAX_BUCKET_MEMBERS + 1)).fetchall()
        if len(rows) > MAX_BUCKET_MEMBERS: return {'state':'unknown', 'reason':'bucket_capacity'}
        with localcontext() as context:
            context.prec=64
            buy=sum((Decimal(qty) for side,qty in rows if side=='buy'), Decimal(0))
            sell=sum((Decimal(qty) for side,qty in rows if side=='sell'), Decimal(0))
        return {'state':'partial','reason':'source_coverage_unverified','buy_btc':_format(buy),
                'sell_btc':_format(sell),'trade_count':len(rows)}

    def fixture_legacy_bucket(self, bucket, volume):
        self._conn.execute('INSERT INTO legacy_fixture VALUES (?,?)', (bucket, volume))

    def fixture_legacy_value(self, bucket):
        return self._conn.execute('SELECT volume FROM legacy_fixture WHERE bucket=?', (bucket,)).fetchone()[0]
