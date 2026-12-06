import sqlite3
import subprocess
import sys
import unittest
from unittest.mock import patch

from rating_bucket_journal import ScratchJournal, JournalError


def trade(identity, ts=1234500, side='buy', qty='1', price='100'):
    return {'id': identity, 'ts_ms': ts, 'side': side, 'qty_btc': qty, 'price_usd': price}


class BucketJournalTest(unittest.TestCase):
    def setUp(self):
        self.journal = ScratchJournal()

    def tearDown(self):
        self.journal.close()

    def test_replay_across_restart_is_idempotent_and_late_trade_is_added_once(self):
        self.journal.ingest('generation-a', [trade('1'), trade('2', side='sell', qty='0.5')])
        self.journal.reopen()
        self.journal.ingest('generation-b', [trade('1'), trade('3', qty='2')])
        state = self.journal.observed(1234000)
        self.assertEqual((state['buy_btc'], state['sell_btc'], state['trade_count']), ('3', '0.5', 3))
        self.assertEqual(state['state'], 'partial')

    def test_conflict_rolls_back_every_member_in_batch(self):
        self.journal.ingest('one', [trade('1')])
        with self.assertRaisesRegex(JournalError, 'conflicting_trade_identity'):
            self.journal.ingest('two', [trade('2'), trade('1', qty='2')])
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)
        self.journal.reopen()
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)

    def test_legacy_bucket_is_preserved_and_never_added_to_observation(self):
        self.journal.fixture_legacy_bucket(1234000, '10')
        self.journal.ingest('new', [trade('1')])
        self.assertEqual(self.journal.observed(1234000), {'state':'unknown', 'reason':'legacy_overlap_unknown'})
        self.assertEqual(self.journal.fixture_legacy_value(1234000), '10')

    def test_total_limit_fails_closed_and_rolls_back_batch(self):
        with patch('rating_bucket_journal.MAX_TOTAL_MEMBERS', 2):
            self.journal.ingest('one', [trade('1')])
            with self.assertRaisesRegex(JournalError, 'journal_capacity'):
                self.journal.ingest('two', [trade('2'),trade('3')])
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)

    def test_bucket_limit_fails_closed(self):
        with patch('rating_bucket_journal.MAX_BUCKET_MEMBERS', 1):
            self.journal.ingest('one', [trade('1')])
            with self.assertRaisesRegex(JournalError, 'bucket_capacity'):
                self.journal.ingest('two', [trade('2')])
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)

    def test_missing_id_and_oversized_batch_cannot_write(self):
        with self.assertRaises(JournalError): self.journal.ingest('one', [trade(None)])
        with patch('rating_bucket_journal.MAX_BATCH_MEMBERS', 1):
            with self.assertRaisesRegex(JournalError, 'batch_capacity'):
                self.journal.ingest('one', [trade('1'), trade('2')])
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 0)

    def test_same_id_with_changed_bucket_is_conflict(self):
        self.journal.ingest('one', [trade('1')])
        with self.assertRaisesRegex(JournalError, 'conflicting_trade_identity'):
            self.journal.ingest('two', [trade('1', ts=1235500)])
        self.assertEqual(self.journal.observed(1235000)['trade_count'], 0)

    def test_connection_close_rolls_back_uncommitted_rows(self):
        self.journal.ingest('one', [trade('1')])
        conn = self.journal._conn
        conn.execute('BEGIN IMMEDIATE')
        conn.execute('INSERT INTO members VALUES (?,?,?,?,?,?,?)', ('uncommitted',1234500,1234000,'buy','7','100','two'))
        self.journal.reopen()
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)

    def test_database_busy_is_fail_closed_and_does_not_partially_commit(self):
        self.journal.ingest('one', [trade('1')])
        blocker = sqlite3.connect(self.journal._path, timeout=0.05, isolation_level=None)
        try:
            blocker.execute('BEGIN IMMEDIATE')
            with self.assertRaisesRegex(JournalError, 'journal_busy'):
                self.journal.ingest('two', [trade('2')])
            blocker.rollback()
        finally:
            blocker.close()
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)
        self.journal.ingest('two', [trade('2')])
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 2)

    def test_abrupt_process_exit_does_not_commit_partial_batch(self):
        self.journal.ingest('one', [trade('1')])
        source = '''import os,sqlite3,sys
c=sqlite3.connect(sys.argv[1],isolation_level=None)
c.execute("BEGIN IMMEDIATE")
c.execute("INSERT INTO members VALUES (?,?,?,?,?,?,?)",("crash",1234500,1234000,"buy","8","100","two"))
c.execute("UPDATE meta SET amount=amount+1 WHERE id=1")
os._exit(0)
'''
        result = subprocess.run([sys.executable, '-c', source, str(self.journal._path)], timeout=10)
        self.assertEqual(result.returncode, 0)
        self.journal.reopen()
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 1)
        self.journal.ingest('two', [trade('2')])
        self.assertEqual(self.journal.observed(1234000)['trade_count'], 2)


if __name__ == '__main__':
    unittest.main()
