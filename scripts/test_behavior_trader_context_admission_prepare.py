"""Synthetic admission equivalence, writer work, and failure/skip semantics."""
from contextlib import closing
from pathlib import Path
import json,sqlite3,tempfile,time,unittest
from unittest.mock import patch
import behavior_trader_context as worker
from trader_context_capacity import CapacityBaseline
from test_behavior_trader_context_capacity import seed,NOW


class AdmissionPreparationTests(unittest.TestCase):
    def test_tick_writer_uses_no_per_candidate_admission_selects(self):
        class Witness(sqlite3.Connection):
            armed=False;wrote=False;admission_reads=0
            def execute(self,sql,*args):
                if self.armed:
                    if sql.startswith(('UPDATE ','INSERT ','DELETE ')):self.wrote=True
                    if self.wrote and sql.startswith('SELECT ') and 'FROM contract_trader_context_research_admissions' in sql:
                        self.admission_reads+=1
                return super().execute(sql,*args)
        with tempfile.TemporaryDirectory() as folder:
            with CapacityBaseline(Path(folder)/'fixture.sqlite') as proof,proof.connect(create=True,factory=Witness) as c:
                seed(c);proof.refresh(time.monotonic()+5);c.armed=True
                with patch.object(worker.time,'monotonic',return_value=0):worker.tick(c,NOW,capacity=proof)
                self.assertEqual(c.admission_reads,0)

    def test_owned_abort_disables_a_persistent_sqlite_interrupt_before_rollback(self):
        with tempfile.TemporaryDirectory() as folder:
            with CapacityBaseline(Path(folder)/'fixture.sqlite') as proof,proof.connect(create=True) as c:
                seed(c);proof.refresh(time.monotonic()+5)
                before=c.execute('SELECT * FROM contract_trader_context_research_health').fetchall()
                c.execute('BEGIN IMMEDIATE')
                c.execute('UPDATE contract_trader_context_research_health SET last_work_ms=99')
                c.set_progress_handler(lambda:1,1)
                proof.abort(c)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT * FROM contract_trader_context_research_health').fetchall(),before)

    def test_protocol_and_facts_encoding_do_not_repeat_inside_tick_writer(self):
        class Witness(sqlite3.Connection):
            wrote=False
            armed=False
            def execute(self,sql,*args):
                if self.armed and sql.startswith(('UPDATE ','INSERT ','DELETE ')):self.wrote=True
                return super().execute(sql,*args)
        with tempfile.TemporaryDirectory() as folder:
            with CapacityBaseline(Path(folder)/'fixture.sqlite') as proof,proof.connect(create=True,factory=Witness) as c:
                seed(c);proof.refresh(time.monotonic()+5);c.armed=True
                inside={'protocol':0,'factsJson':0}
                original_protocol=worker.protocol;original_dumps=worker.json.dumps
                def read_protocol(connection):
                    inside['protocol']+=int(c.wrote)
                    return original_protocol(connection)
                def encode(*args,**kwargs):
                    inside['factsJson']+=int(c.wrote)
                    return original_dumps(*args,**kwargs)
                # Functional phase ordering only; real CPU/quota measured separately.
                with patch.object(worker,'protocol',side_effect=read_protocol),patch.object(worker.json,'dumps',side_effect=encode),patch.object(worker.time,'monotonic',return_value=0):
                    worker.tick(c,NOW,capacity=proof)
                self.assertEqual(inside,{'protocol':0,'factsJson':0})
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_paper').fetchone()[0],18)

    def test_prepared_path_matches_public_admissions_for_ordered_boundaries(self):
        self.assertTrue(hasattr(worker,'_admit_prepared'),'prepared writer path is missing')
        day=NOW//worker.DAY*worker.DAY
        rows=[('cluster','a','bullish',NOW,{}),
              ('cluster','same','bullish',NOW,{}),
              ('cluster','inside','bullish',NOW+worker.HORIZON-1,{}),
              ('cluster','edge','bullish',NOW+worker.HORIZON,{}),
              ('cluster','unknown','unknown',NOW+worker.HORIZON+1,{}),
              ('cluster','bear','bearish',NOW+worker.HORIZON+1,{}),
              ('cluster','a','bullish',NOW+worker.HORIZON+2,{'quality':float('nan')}),
              ('long','x'*1024+'one','bullish',NOW,{}),
              ('long','x'*1024+'two','bearish',NOW+1,{}),
              ('future','later','bullish',NOW+100000,{}),
              ('future','earlier','bullish',NOW,{})]
        rows += [('daily',str(i),'bullish',day+1000+i*(worker.HORIZON+1),{}) for i in range(7)]
        rows += [('daily','next','bullish',day+worker.DAY,{})]
        rows += [('future_budget',str(i),'bullish',NOW+10000+i*(worker.HORIZON+1),{}) for i in range(6)]
        rows += [('future_budget','earlier','bullish',NOW,{})]
        snapshots=[]
        for prepared in (False,True):
            with closing(sqlite3.connect(':memory:')) as c:
                worker.initialize(c,day-100000)
                p=worker.protocol(c)
                cache=[]
                for policy,key,direction,at,facts in rows:
                    if prepared:
                        worker._admit_prepared(c,policy,key,direction,at,worker._prepare_admission_facts(facts),p,cache)
                    else:worker.admit(c,policy,key,direction,at,facts)
                c.commit()
                tables=[r[0] for r in c.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")]
                snapshots.append([(name,c.execute('SELECT * FROM '+name+' ORDER BY rowid').fetchall()) for name in tables])
        self.assertEqual(snapshots[0],snapshots[1])

    def test_unused_bad_facts_and_measurement_contract_keep_old_skip_behavior(self):
        self.assertTrue(hasattr(worker,'_admit_prepared'),'prepared writer path is missing')
        for prepared in (False,True):
            with self.subTest(prepared=prepared),closing(sqlite3.connect(':memory:')) as c:
                worker.initialize(c,NOW);worker.admit(c,'p','duplicate','bullish',NOW,{})
                c.commit();p=worker.protocol(c)
                def call(key,at,facts,direction='bullish'):
                    if prepared:return worker._admit_prepared(c,'p',key,direction,at,worker._prepare_admission_facts(facts),p)
                    return worker.admit(c,'p',key,direction,at,facts)
                c.execute('DELETE FROM contract_trader_context_research_measurement_contract');c.commit()
                call('duplicate',NOW,{'quality':float('nan')})
                call('outside',p['end_ms'],{'quality':float('nan')})
                call('cluster',NOW+1,{})
                call('unknown',NOW+2,{},'unknown')
                before=c.execute('SELECT * FROM contract_trader_context_research_admissions ORDER BY rowid').fetchall()
                with self.assertRaises(ValueError):call('bad',NOW+3,{'quality':float('nan')})
                self.assertEqual(c.execute('SELECT * FROM contract_trader_context_research_admissions ORDER BY rowid').fetchall(),before)
                # Accepted new rows still need the original measurement contract.
                with self.assertRaisesRegex(ValueError,'research_measurement_contract_missing_or_changed'):call('accepted',NOW+worker.HORIZON+1,{})
                self.assertEqual(c.execute('SELECT * FROM contract_trader_context_research_admissions ORDER BY rowid').fetchall(),before)

    def test_native_interrupt_during_admission_rolls_back_the_entire_tick(self):
        class Interrupted(sqlite3.Connection):
            armed=False
            def execute(self,sql,*args):
                if (self.armed and sql.startswith('INSERT OR IGNORE INTO contract_trader_context_research_admissions')
                        and args and args[0][0]!='source_universe_v1'):
                    self.set_progress_handler(lambda:1,1)
                return super().execute(sql,*args)
        with tempfile.TemporaryDirectory() as folder:
            with CapacityBaseline(Path(folder)/'fixture.sqlite') as proof,proof.connect(create=True,factory=Interrupted) as c:
                seed(c);proof.refresh(time.monotonic()+5)
                old_health=c.execute('SELECT * FROM contract_trader_context_research_health').fetchall()
                c.armed=True
                with patch.object(worker.time,'monotonic',return_value=0),self.assertRaises(sqlite3.OperationalError) as failure:
                    worker.tick(c,NOW,capacity=proof)
                c.armed=False;c.set_progress_handler(None,0)
                self.assertEqual(failure.exception.sqlite_errorcode,sqlite3.SQLITE_INTERRUPT)
                self.assertFalse(c.in_transaction)
                self.assertEqual(c.execute('SELECT * FROM contract_trader_context_research_health').fetchall(),old_health)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0],0)
                self.assertEqual(c.execute('SELECT COUNT(*) FROM contract_trader_context_research_paper').fetchone()[0],0)

    def test_suffix_failure_discards_cached_state_and_rolls_back_all_tables(self):
        class SuffixFailure(sqlite3.Connection):
            armed=False
            def execute(self,sql,*args):
                if self.armed and sql.startswith('DELETE FROM contract_trader_context_research_paper_horizons'):
                    raise sqlite3.OperationalError('synthetic suffix failure')
                return super().execute(sql,*args)
        def tables(c):
            names=[r[0] for r in c.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")]
            return [(name,c.execute('SELECT * FROM '+name+' ORDER BY rowid').fetchall()) for name in names]
        with tempfile.TemporaryDirectory() as folder:
            with CapacityBaseline(Path(folder)/'fixture.sqlite') as proof,proof.connect(create=True,factory=SuffixFailure) as c:
                seed(c);proof.refresh(time.monotonic()+5);before=tables(c);states=[]
                prepare=worker._AdmissionState.prepare
                def capture(*args,**kwargs):
                    state=prepare(*args,**kwargs);states.append(state);return state
                c.armed=True
                with patch.object(worker._AdmissionState,'prepare',side_effect=capture),patch.object(worker.time,'monotonic',return_value=0),self.assertRaises(sqlite3.OperationalError):
                    worker.tick(c,NOW,capacity=proof)
                c.armed=False
                self.assertFalse(c.in_transaction)
                self.assertEqual(tables(c),before)
                c.execute('BEGIN')
                with self.assertRaises(ValueError):states[0].contains(c,'current_source_admission_v1','s')
                with self.assertRaises(ValueError):states[0].activate(c)
                c.rollback()


if __name__=='__main__':unittest.main()
