"""Actual SQLite WAL worker integration; synthetic data and no external services."""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import time
import unittest
from unittest.mock import patch

import behavior_trader_context as worker
from trader_context_capacity import CapacityBaseline,CapacityUnavailable

NOW=1_800_000_000_000

def seed(c):
    c.execute('PRAGMA journal_mode=WAL')
    c.execute('PRAGMA wal_autocheckpoint=0')
    worker.initialize(c,NOW-2*worker.HORIZON)
    c.execute('CREATE TABLE contract_trader_context_research_sources(source_event_id TEXT,evidence_key TEXT,source_at_ms INTEGER,observed_at_ms INTEGER,payload_json TEXT)')
    facts=dict(direction='bullish',quality=True,source_qualified=True,persistent=True,
               structure=True,book=True,spot=True,reason_codes=[])
    c.execute('INSERT INTO contract_trader_context_research_sources VALUES(?,?,?,?,?)',
              ('s','k',NOW-1000,NOW-1000,json.dumps(facts)))
    c.commit()

class WorkerCapacityTests(unittest.TestCase):
    def test_failure_observation_is_structured_and_never_prints_exception_text(self):
        error=sqlite3.OperationalError('private secret sql payload')
        error.sqlite_errorcode=sqlite3.SQLITE_BUSY
        observation={'stage':'acquire_writer','elapsedMs':22,'stageElapsedMs':6,
                     'remainingTotalMs':978,'remainingWriterMs':94,'committed':False}
        result=worker.worker_failure_details(error,observation)
        self.assertEqual(result['reason'],'sqlite_busy')
        self.assertEqual(result['sqlitePrimaryCode'],sqlite3.SQLITE_BUSY)
        self.assertNotIn('private',json.dumps(result))
        self.assertNotIn('secret',json.dumps(result))

    def test_success_observation_preserves_sql_and_records_real_commit(self):
        snapshots=[];traces=[]
        with tempfile.TemporaryDirectory() as folder:
            for observed in (False,True):
                path=Path(folder)/('worker-'+str(observed)+'.sqlite')
                with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                    seed(c);proof.refresh(time.monotonic()+5)
                    trace=[];c.set_trace_callback(trace.append);observation={}
                    with patch.object(worker.time,'monotonic',return_value=0):
                        worker.tick(c,NOW,capacity=proof,observation=observation if observed else None)
                    c.set_trace_callback(None);traces.append(trace)
                    snapshots.append(c.execute('SELECT * FROM contract_trader_context_research_admissions ORDER BY policy,candidate_key').fetchall())
                    if observed:
                        self.assertTrue(observation['committed'])
                        self.assertEqual(observation['stage'],'post_commit')
                        self.assertIn('final_capacity',[step['stage'] for step in observation['stages']])
            self.assertEqual(traces[0],traces[1])
            self.assertEqual(snapshots[0],snapshots[1])

    def test_fast_worker_pins_all_facts_and_measures_after_final_health_write(self):
        class Witness(sqlite3.Connection):
            fast=False
            last_write=None
            def execute(self,sql,*args):
                if self.fast:
                    if 'dbstat' in sql:raise AssertionError('fast tick rescanned full namespace')
                    if 'FROM contract_trader_context_research_protocol' in sql:
                        assert self.in_transaction,'protocol was read outside preparation snapshot'
                    if sql.startswith(('UPDATE ','INSERT ','DELETE ')):self.last_write=sql
                return super().execute(sql,*args)
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'worker.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True,factory=Witness) as c:
                seed(c);proof.refresh(time.monotonic()+5);c.fast=True
                measure=proof.upper_after_writes
                def final(connection,write):
                    self.assertIn('SET last_work_ms=',c.last_write)
                    return measure(connection,write)
                # This checks ordering, not scheduler speed. Real Linux quota
                # timing is accepted separately under the unchanged deadlines.
                with patch.object(proof,'upper_after_writes',side_effect=final),patch.object(worker.time,'monotonic',return_value=0):
                    worker.tick(c,NOW,capacity=proof)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0],NOW)
                self.assertEqual(c.execute("SELECT COUNT(*) FROM contract_trader_context_research_admissions WHERE policy='current_source_admission_v1'").fetchone()[0],1)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_paper').fetchone()[0],18)

    def test_maintenance_continues_without_new_intake_or_false_overflow(self):
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'worker.sqlite'
            with CapacityBaseline(path,intake_limit=1) as proof, proof.connect(create=True) as c:
                seed(c);worker.admit(c,'existing','old','bullish',NOW-worker.HORIZON-1000,{})
                c.commit();proof.refresh(time.monotonic()+5)
                def pending():
                    return sum(c.execute('SELECT COUNT(*) FROM '+table+" WHERE status='pending'").fetchone()[0] for table in (
                        'contract_trader_context_research_paper','contract_trader_context_research_paper_horizons'))
                before=pending()
                worker.tick(c,NOW,capacity=proof)
                after=pending()
                self.assertLess(after,before)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0],1)
                self.assertEqual(c.execute('SELECT overflow FROM contract_trader_context_research_health').fetchone()[0],0)

    def test_external_commit_during_preparation_rolls_back_entire_worker_tick(self):
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'worker.sqlite'
            with closing(sqlite3.connect(path)) as external, CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                seed(c);proof.refresh(time.monotonic()+5)
                prepare=worker.prepare_candidate_work
                def concurrent(*args):
                    result=prepare(*args)
                    external.execute('UPDATE contract_trader_context_research_health SET last_work_ms=17')
                    external.commit()
                    return result
                with patch.object(worker,'prepare_candidate_work',side_effect=concurrent):
                    with self.assertRaises(CapacityUnavailable):worker.tick(c,NOW,capacity=proof)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0],0)
                self.assertEqual(c.execute('SELECT last_tick_ms,last_work_ms FROM contract_trader_context_research_health').fetchone(),(NOW-2*worker.HORIZON,17))

    def test_expiry_during_final_capacity_check_rolls_back_all_admissions(self):
        clock=[0.0]
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'worker.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                seed(c)
                c.execute('UPDATE contract_trader_context_research_sources SET source_at_ms=?,observed_at_ms=?',(NOW-9990,NOW-9990))
                c.commit();proof.refresh(time.monotonic()+5)
                measure=proof.upper_after_writes
                def slow(*args):
                    result=measure(*args);clock[0]+=.020
                    return result
                with patch.object(worker.time,'monotonic',side_effect=lambda:clock[0]),patch.object(proof,'upper_after_writes',side_effect=slow):
                    with self.assertRaisesRegex(ValueError,'research_prepared_input_expired'):worker.tick(c,NOW,capacity=proof)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0],0)

    def test_owned_writer_deadline_still_aborts_after_100ms(self):
        clock=[0.0]
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'worker.sqlite'
            with CapacityBaseline(path) as proof, proof.connect(create=True) as c:
                seed(c);proof.refresh(time.monotonic()+5)
                measure=proof.upper_after_writes
                def over_budget(*args):
                    upper=measure(*args);clock[0]+=.101
                    return upper
                with patch.object(worker.time,'monotonic',side_effect=lambda:clock[0]),patch.object(proof,'upper_after_writes',side_effect=over_budget):
                    with self.assertRaisesRegex(TimeoutError,'research_work_budget_exceeded'):
                        worker.tick(c,NOW,capacity=proof)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0],0)
                self.assertEqual(c.execute('SELECT last_tick_ms FROM contract_trader_context_research_health').fetchone()[0],NOW-2*worker.HORIZON)

if __name__=='__main__':unittest.main()
