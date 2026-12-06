import json
import pathlib
import sqlite3
import tempfile
import time
import unittest

import legacy_retry_rescue as rescue

ROOT=pathlib.Path(__file__).resolve().parents[2]/'.runtime'

class LegacyRetryRescueTests(unittest.TestCase):
    def setUp(self):
        ROOT.mkdir(exist_ok=True)
        self.tmp=tempfile.TemporaryDirectory(dir=ROOT,prefix='legacy-retry-test-')
        self.addCleanup(self.tmp.cleanup)
        self.db=pathlib.Path(self.tmp.name)/'fixture.sqlite'
        self.conn=sqlite3.connect(self.db,isolation_level=None)
        self.addCleanup(self.conn.close)
        for table,index in zip(rescue.SOURCE_TABLES,rescue.SOURCE_INDEXES):
            self.conn.execute(f'CREATE TABLE {table}(signal_id TEXT PRIMARY KEY,symbol TEXT,ts INTEGER,market_type TEXT,payload_json TEXT)')
            self.conn.execute(f'CREATE INDEX {index} ON {table}(symbol,ts)')
        self.conn.execute('CREATE TABLE contract_whale_signal_outcomes(signal_id TEXT PRIMARY KEY)')
        self.conn.execute('CREATE TABLE contract_legacy_calibration_deferred(signal_id TEXT PRIMARY KEY,symbol TEXT,event_ts INTEGER,first_deferred_at_ms INTEGER,next_attempt_at_ms INTEGER,attempts INTEGER)')

    def add(self,name,ts=1000,symbol='BTC',market='perp',table='contract_whale_signals',payload=None):
        if payload is None:payload=json.dumps({'id':name,'ts':ts,'symbol':symbol})
        self.conn.execute(f'INSERT INTO {table} VALUES(?,?,?,?,?)',(name,symbol,ts,market,payload))

    def test_plan_is_read_only_and_only_includes_unfinished_btc_perpetuals(self):
        self.add('eligible');self.add('eth',symbol='ETH');self.add('spot',market='spot')
        self.add('done');self.conn.execute("INSERT INTO contract_whale_signal_outcomes VALUES('done')")
        self.add('queued');self.conn.execute("INSERT INTO contract_legacy_calibration_deferred VALUES('queued','BTC',1000,1,2,3)")
        p=rescue.make_plan(self.conn,0,2000,200)
        self.assertEqual(p.count,1);self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],1)

    def test_apply_requires_pause_and_exact_plan_and_is_idempotent(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        with self.assertRaises(ValueError):rescue.apply_plan(self.conn,p,'wrong',5000,paused=True,verify_paused=lambda:True)
        with self.assertRaises(ValueError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=False,verify_paused=lambda:False)
        result=rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True)
        self.assertEqual(result.inserted,1)
        row=self.conn.execute('SELECT symbol,event_ts,first_deferred_at_ms,next_attempt_at_ms,attempts FROM contract_legacy_calibration_deferred').fetchone()
        self.assertEqual(row,('BTC',1000,5000,35000,0))
        self.assertEqual(rescue.make_plan(self.conn,0,2000,200).count,0)

    def test_source_identity_change_fails_before_writing(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        self.conn.execute("UPDATE contract_whale_signals SET payload_json=? WHERE signal_id='eligible'",[json.dumps({'id':'eligible','ts':1000,'symbol':'BTC','changed':True})])
        with self.assertRaises(ValueError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],0)

    def test_conflicting_duplicate_appearing_before_batch_is_rejected(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        def insert_duplicate(_):
            self.add('eligible',table='contract_whale_signal_archive',payload=json.dumps({'id':'eligible','ts':1000,'symbol':'BTC','changed':True}))
        with self.assertRaises(ValueError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True,before_batch=insert_duplicate)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],0)

    def test_busy_writer_does_not_wait_for_default_five_second_timeout(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        other=sqlite3.connect(self.db,isolation_level=None);other.execute('BEGIN IMMEDIATE')
        try:
            start=time.monotonic()
            with self.assertRaises(sqlite3.OperationalError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True)
            self.assertLess(time.monotonic()-start,0.8)
        finally:other.execute('ROLLBACK');other.close()

    def test_slow_batch_rolls_back_before_commit(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        self.conn.create_function('slow_fixture',0,lambda:time.sleep(0.6))
        self.conn.execute('CREATE TRIGGER slow_insert BEFORE INSERT ON contract_legacy_calibration_deferred BEGIN SELECT slow_fixture(); END')
        with self.assertRaises(TimeoutError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],0)

    def test_automatic_sqlite_rollback_preserves_original_error(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        self.conn.execute("CREATE TRIGGER abort_fixture BEFORE INSERT ON contract_legacy_calibration_deferred BEGIN SELECT RAISE(ROLLBACK,'fixture_abort'); END")
        with self.assertRaisesRegex(sqlite3.IntegrityError,'fixture_abort'):
            rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True)
        self.assertFalse(self.conn.in_transaction)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],0)

    def test_malformed_or_inconsistent_source_is_rejected(self):
        self.add('eligible',payload='not json')
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)
        self.conn.execute("UPDATE contract_whale_signals SET payload_json=?",[json.dumps({'id':'other','ts':1000,'symbol':'BTC'})])
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)

    def test_nonstandard_json_and_boolean_timestamp_are_rejected(self):
        self.add('eligible',payload='{"id":"eligible","ts":1000,"symbol":"BTC","x":NaN}')
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)
        self.conn.execute("UPDATE contract_whale_signals SET ts=1,payload_json=?",[json.dumps({'id':'eligible','ts':True,'symbol':'BTC'})])
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)

    def test_payload_growing_before_batch_is_rejected_and_limit_restored(self):
        self.add('eligible');p=rescue.make_plan(self.conn,0,2000,200)
        original_limit=self.conn.getlimit(sqlite3.SQLITE_LIMIT_LENGTH)
        def grow(_):
            other=sqlite3.connect(self.db)
            other.execute("UPDATE contract_whale_signals SET payload_json=?",['x'*(rescue.MAX_PAYLOAD+10_000)])
            other.commit();other.close()
        with self.assertRaises(ValueError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True,before_batch=grow)
        self.assertEqual(self.conn.getlimit(sqlite3.SQLITE_LIMIT_LENGTH),original_limit)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],0)

    def test_utf8_identifier_and_timestamp_limits(self):
        self.add('汉'*100)
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)
        self.conn.execute('DELETE FROM contract_whale_signals');self.add('valid')
        p=rescue.make_plan(self.conn,0,2000,200)
        with self.assertRaises(ValueError):rescue.apply_plan(self.conn,p,p.digest,2**63-1,paused=True,verify_paused=lambda:True)

    def test_bounded_plan_and_partial_batches_are_resumable(self):
        for i in range(25):self.add(f'event-{i:03}',1000+i)
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,20)
        p=rescue.make_plan(self.conn,0,2000,200)
        def fail_before_second(index):
            if index==1:raise RuntimeError('simulated interruption')
        with self.assertRaises(RuntimeError):rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,verify_paused=lambda:True,before_batch=fail_before_second)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],20)
        remaining=rescue.make_plan(self.conn,0,2000,200)
        self.assertEqual(remaining.count,5);rescue.apply_plan(self.conn,remaining,remaining.digest,5000,paused=True,verify_paused=lambda:True)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],25)

    def test_runtime_pause_is_rechecked_before_every_batch(self):
        for i in range(25):self.add(f'event-{i:03}',1000+i)
        p=rescue.make_plan(self.conn,0,2000,200);state={'paused':True}
        def resume_before_second(index):
            if index==1:state['paused']=False
        with self.assertRaises(ValueError):
            rescue.apply_plan(self.conn,p,p.digest,5000,paused=True,
                              verify_paused=lambda:state['paused'],before_batch=resume_before_second)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],20)

    def test_exclusive_writer_does_not_block_plan_for_five_seconds(self):
        self.add('eligible');other=sqlite3.connect(self.db,isolation_level=None);other.execute('BEGIN EXCLUSIVE')
        try:
            start=time.monotonic()
            with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)
            self.assertLess(time.monotonic()-start,0.8)
        finally:other.execute('ROLLBACK');other.close()

    def test_missing_source_index_fails_closed(self):
        self.add('eligible');self.conn.execute(f'DROP INDEX {rescue.SOURCE_INDEXES[0]}')
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)
        self.assertEqual(self.conn.execute('SELECT COUNT(*) FROM contract_legacy_calibration_deferred').fetchone()[0],0)

    def test_duplicate_source_identity_with_different_payload_rejected(self):
        self.add('duplicate');self.add('duplicate',table='contract_whale_signal_archive',payload=json.dumps({'id':'duplicate','ts':1000,'symbol':'BTC','changed':True}))
        with self.assertRaises(ValueError):rescue.make_plan(self.conn,0,2000,200)

if __name__=='__main__':unittest.main()
