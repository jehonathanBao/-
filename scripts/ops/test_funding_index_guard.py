import pathlib
import sqlite3
import tempfile
import unittest

from funding_index_guard import INDEX, apply_funding_index


class FundingIndexGuardTests(unittest.TestCase):
    def setUp(self):
        workspace=pathlib.Path(__file__).resolve().parents[2]
        scratch=workspace/'.runtime'
        if scratch.is_symlink():
            raise RuntimeError('scratch path must not be a symlink')
        scratch.mkdir(exist_ok=True)
        self.tmp=tempfile.TemporaryDirectory(prefix='funding-index-test-',dir=scratch)
        self.path=pathlib.Path(self.tmp.name)/'funding.sqlite'
        self.db=sqlite3.connect(self.path,timeout=.05,isolation_level=None)
        self.db.execute('PRAGMA journal_mode=WAL')
        self.db.execute('CREATE TABLE funding_minute(symbol TEXT NOT NULL,time INTEGER NOT NULL,observed_at INTEGER NOT NULL,PRIMARY KEY(symbol,time))')
        self.db.execute('BEGIN')
        self.db.executemany('INSERT INTO funding_minute VALUES(?,?,?)',(('BTCUSDT',i,20000-i) for i in range(10000)))
        self.db.execute('COMMIT')

    def tearDown(self):
        self.db.close()
        self.tmp.cleanup()

    def has_index(self):
        return self.db.execute('SELECT 1 FROM sqlite_master WHERE type=? AND name=?',('index',INDEX)).fetchone() is not None

    def test_success_preserves_rows_and_is_idempotent(self):
        before=self.db.execute("SELECT count(*),min(observed_at) FROM funding_minute WHERE symbol='BTCUSDT'").fetchone()
        result=apply_funding_index(self.db)
        self.assertTrue(result['committed'])
        self.assertEqual(before,self.db.execute("SELECT count(*),min(observed_at) FROM funding_minute WHERE symbol='BTCUSDT'").fetchone())
        self.assertTrue(apply_funding_index(self.db)['alreadyPresent'])

    def test_concurrent_change_before_lock_aborts_without_index(self):
        other=sqlite3.connect(self.path,isolation_level=None)
        try:
            with self.assertRaisesRegex(RuntimeError,'funding_changed_before_lock'):
                apply_funding_index(self.db,before_lock=lambda:other.execute("INSERT INTO funding_minute VALUES('BTCUSDT',10001,1)"))
            self.assertFalse(self.has_index())
            self.assertFalse(self.db.in_transaction)
            self.assertEqual(self.db.execute('SELECT count(*) FROM funding_minute').fetchone()[0],10001)
        finally:
            other.close()

    def test_interrupted_index_rolls_back(self):
        ticks=iter(i/1000 for i in range(1000000))
        with self.assertRaises(sqlite3.OperationalError):
            apply_funding_index(self.db,scan_budget=10000,ddl_budget=.0001,clock=lambda:next(ticks))
        self.assertFalse(self.has_index())
        self.assertFalse(self.db.in_transaction)
        self.assertEqual(self.db.execute('SELECT count(*) FROM funding_minute').fetchone()[0],10000)

    def test_busy_writer_aborts_without_index(self):
        other=sqlite3.connect(self.path,isolation_level=None)
        try:
            other.execute('BEGIN IMMEDIATE')
            with self.assertRaises(sqlite3.OperationalError):
                apply_funding_index(self.db)
            self.assertFalse(self.has_index())
        finally:
            other.execute('ROLLBACK')
            other.close()

    def test_existing_wrong_index_is_not_replaced(self):
        self.db.execute('CREATE INDEX idx_funding_symbol_observed_at ON funding_minute(symbol,time)')
        with self.assertRaisesRegex(RuntimeError,'existing_index_definition_mismatch'):
            apply_funding_index(self.db)
        columns=[r[2] for r in self.db.execute('PRAGMA index_info(idx_funding_symbol_observed_at)')]
        self.assertEqual(columns,['symbol','time'])


if __name__=='__main__':
    unittest.main()
