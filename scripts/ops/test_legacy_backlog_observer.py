import pathlib
import sqlite3
import tempfile
import time
import unittest
from unittest import mock

import legacy_backlog_observer as observer

ROOT=pathlib.Path(__file__).resolve().parents[2]/'.runtime'

class BacklogObserverTests(unittest.TestCase):
    def setUp(self):
        ROOT.mkdir(exist_ok=True);self.tmp=tempfile.TemporaryDirectory(dir=ROOT,prefix='legacy-watch-test-')
        self.addCleanup(self.tmp.cleanup);self.path=pathlib.Path(self.tmp.name)/'fixture.sqlite'
        self.c=sqlite3.connect(self.path,isolation_level=None);self.addCleanup(self.c.close)
        for table,index in zip(observer.SOURCE_TABLES,observer.SOURCE_INDEXES):
            self.c.execute(f'CREATE TABLE {table}(signal_id TEXT PRIMARY KEY,symbol TEXT,ts INTEGER,market_type TEXT)')
            self.c.execute(f'CREATE INDEX {index} ON {table}(symbol,ts)')
        self.c.execute('CREATE TABLE contract_whale_signal_outcomes(signal_id TEXT PRIMARY KEY)')
        self.c.execute('CREATE TABLE contract_legacy_calibration_deferred(signal_id TEXT PRIMARY KEY,symbol TEXT,event_ts INTEGER,first_deferred_at_ms INTEGER)')
        self.c.execute('CREATE INDEX idx_legacy_calibration_deferred_oldest ON contract_legacy_calibration_deferred(first_deferred_at_ms,signal_id)')

    def add(self,id,ts=1000,symbol='BTC',market='perp',table='contract_whale_signals'):
        self.c.execute(f'INSERT INTO {table} VALUES(?,?,?,?)',(id,symbol,ts,market))

    def test_queue_and_unqueued_are_separate_without_writes(self):
        self.add('queued',1000);self.add('new',1100);self.add('done',1200);self.add('eth',symbol='ETH');self.add('spot',market='spot')
        self.c.execute("INSERT INTO contract_legacy_calibration_deferred VALUES('queued','BTC',1000,10)")
        self.c.execute("INSERT INTO contract_whale_signal_outcomes VALUES('done')")
        changes=self.c.total_changes;v=observer.read_counts(self.c,0,2000,200)
        self.assertEqual(v['queuedCount'],1);self.assertEqual(v['oldestQueuedEventMs'],1000)
        self.assertEqual(v['unqueuedCount'],1);self.assertEqual(v['oldestUnqueuedEventMs'],1100)
        self.assertFalse(v['unqueuedTruncated']);self.assertEqual(self.c.total_changes,changes)

    def test_duplicate_identity_is_deduplicated_and_conflict_is_unknown(self):
        self.add('same',1000);self.add('same',1000,table='contract_whale_signal_archive')
        v=observer.read_counts(self.c,0,2000,200);self.assertEqual(v['unqueuedCount'],1)
        self.c.execute("UPDATE contract_whale_signal_archive SET ts=1001 WHERE signal_id='same'")
        with self.assertRaises(ValueError):observer.read_counts(self.c,0,2000,200)

    def test_limit_reports_lower_bound_and_missing_index_fails_closed(self):
        for i in range(4):self.add(f'event-{i}',1000+i)
        v=observer.read_counts(self.c,0,2000,2)
        self.assertEqual(v['unqueuedCount'],2);self.assertTrue(v['unqueuedTruncated'])
        self.c.execute(f'DROP INDEX {observer.SOURCE_INDEXES[0]}')
        with self.assertRaises(sqlite3.OperationalError):observer.read_counts(self.c,0,2000,2)

    def test_invalid_parameters_are_rejected(self):
        for args in [(2,1,1),(0,1,0),(0,1,201)]:
            with self.assertRaises(ValueError):observer.read_counts(self.c,*args)

    def test_busy_database_fails_quickly_without_reporting_zero(self):
        other=sqlite3.connect(self.path,isolation_level=None);other.execute('BEGIN EXCLUSIVE')
        try:
            start=time.monotonic()
            with self.assertRaises(sqlite3.OperationalError):observer.read_counts(self.c,0,2000,200)
            self.assertLess(time.monotonic()-start,0.8)
        finally:other.execute('ROLLBACK');other.close()

    def test_truncated_queue_does_not_claim_oldest_for_entire_queue(self):
        self.c.executemany('INSERT INTO contract_legacy_calibration_deferred VALUES(?,?,?,?)',
                           [(f'e{i}','BTC',2000-i,i) for i in range(1002)])
        v=observer.read_counts(self.c,0,2000,200)
        self.assertEqual(v['queuedCount'],1000);self.assertTrue(v['queuedTruncated'])
        self.assertIsNone(v['oldestQueuedEventMs'])

    def test_unknown_flag_remains_unknown(self):
        self.assertIsNone(observer.paused_from_env([], 'CAL', active_when='false'))
        self.assertTrue(observer.paused_from_env(['CAL=false'], 'CAL', active_when='false'))
        self.assertFalse(observer.paused_from_env(['CAL=true'], 'CAL', active_when='false'))
        self.assertIsNone(observer.paused_from_env(['CAL=false','CAL=true'], 'CAL', active_when='false'))

    def test_changed_observer_generation_stops_without_database_read(self):
        work=pathlib.Path(self.tmp.name)/'work';work.mkdir()
        (work/'server-observer.jsonl').write_text('{"revisionMatches":false,"sameGeneration":false}\n',encoding='utf8')
        with mock.patch.object(observer,'WORK',work),mock.patch.object(observer,'DB',self.path):
            value,_=observer.sample(('old','old',0))
        self.assertEqual(value['status'],'generation_changed')

if __name__=='__main__':unittest.main()
