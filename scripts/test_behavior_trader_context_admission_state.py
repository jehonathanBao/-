"""Compare the cached state with original SQL, including ignored real inserts."""
from contextlib import closing
from pathlib import Path
import sqlite3,tempfile,unittest
import behavior_trader_context as worker
from trader_context_admission_state import AdmissionState

NOW=1_800_000_000_000
TABLE='contract_trader_context_research_admissions'

def snapshot(c):
    names=[r[0] for r in c.execute("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")]
    return [(name,c.execute('SELECT * FROM '+name+' ORDER BY rowid').fetchall()) for name in names]

def run_case(cached,jobs,existing=(),schema=None,index=None):
    with closing(sqlite3.connect(':memory:')) as c:
        if schema:c.execute(schema)
        worker.initialize(c,NOW-worker.DAY)
        c.executemany('INSERT INTO '+TABLE+' VALUES(?,?,?,?,?,?)',existing)
        if index:c.execute(index)
        c.commit();p=worker.protocol(c)
        c.execute('BEGIN')
        state=None
        if cached:
            state=AdmissionState.prepare(c,[(pol,key) for pol,key,*_ in jobs],min(r[3] for r in jobs),max(r[3] for r in jobs),lambda:None)
            state.activate(c)
        cache=[]
        for policy,key,direction,at,facts in jobs:
            if cached:
                worker._admit_prepared(c,policy,key,direction,at,worker._prepare_admission_facts(facts),p,cache,state)
            else:worker.admit(c,policy,key,direction,at,facts)
        if state:state.discard()
        c.commit()
        return snapshot(c)


class AdmissionStateContracts(unittest.TestCase):
    def assert_equivalent(self,jobs,existing=(),schema=None,index=None):
        self.assertEqual(run_case(False,jobs,existing,schema,index),run_case(True,jobs,existing,schema,index))

    def test_actual_unique_ignore_does_not_create_a_cluster_or_paper(self):
        existing=[('p','original','bullish',NOW-worker.HORIZON-1,'accepted','{}')]
        jobs=[('p','ignored','bullish',NOW,{}),('p','ignored-again','bullish',NOW+1,{}),
              ('p','real','bearish',NOW+2,{}),('p','cluster','bearish',NOW+3,{})]
        self.assert_equivalent(jobs,existing,index='CREATE UNIQUE INDEX extra_direction ON '+TABLE+"(policy,direction) WHERE status='accepted'")

    def test_actual_check_ignore_does_not_consume_the_next_acceptance(self):
        schema='CREATE TABLE '+TABLE+"(policy TEXT NOT NULL,candidate_key TEXT NOT NULL,direction TEXT NOT NULL,admitted_at_ms INTEGER NOT NULL,status TEXT NOT NULL,facts_json TEXT NOT NULL,PRIMARY KEY(policy,candidate_key),CHECK(candidate_key NOT LIKE 'blocked%'))"
        self.assert_equivalent([('p','blocked-first','bullish',NOW,{}),('p','actual','bullish',NOW+1,{}),('p','later','bullish',NOW+2,{})],schema=schema)

    def test_future_rows_count_for_day_cap_but_not_cluster_and_prior_day_tail_counts(self):
        day=NOW//worker.DAY*worker.DAY
        end=day+worker.DAY
        existing=[('future',str(i),'bullish',end+1000+i,'accepted','{}') for i in range(6)]
        existing += [('tail','old','bearish',end-100,'accepted','{}')]
        jobs=[('future','now','bullish',end-1,{}),('future','tomorrow','bullish',end,{}),
              ('tail','cluster','bearish',end+1,{}),('tail','reverse','bullish',end+2,{})]
        self.assert_equivalent(jobs,existing)

    def test_horizon_endpoint_and_sixth_seventh_priority(self):
        existing=[('edge','old','bullish',NOW-worker.HORIZON,'accepted','{}')]
        existing += [('budget',str(i),'bullish',NOW-worker.HORIZON-1-i*1000,'accepted','{}') for i in range(5)]
        jobs=[('edge','accepted','bullish',NOW,{}),('edge','cluster','bullish',NOW+1,{}),
              ('budget','sixth','bullish',NOW,{}),('budget','seventh','bearish',NOW+1,{}),
              ('budget','cluster-priority','bullish',NOW+2,{}),('budget','unknown-priority','unknown',NOW+3,{})]
        self.assert_equivalent(jobs,existing)

    def test_full_key_skip_and_truncation_conflicts_stay_distinct(self):
        existing=[('p','exact','bullish',NOW-worker.HORIZON-1,'direction_unknown','{}'),
                  ('p','x'*1024,'unknown',NOW-worker.HORIZON-1,'direction_unknown','{}')]
        jobs=[('p','exact','bullish',NOW,{'quality':float('nan')}),
              ('p','x'*1024+'one','bullish',NOW+1,{}),('p','x'*1024+'two','bearish',NOW+2,{}),
              ('p','good','bullish',NOW+3,{})]
        self.assert_equivalent(jobs,existing)

    def test_clock_bounds_scope_and_one_use_are_fail_closed(self):
        with closing(sqlite3.connect(':memory:')) as c,closing(sqlite3.connect(':memory:')) as foreign:
            worker.initialize(c,NOW);c.commit();c.execute('BEGIN')
            state=AdmissionState.prepare(c,[('p','key')],NOW,NOW+1000,lambda:None)
            with self.assertRaises(ValueError):state.activate(foreign)
            state.activate(c)
            with self.assertRaises(TimeoutError):state.status(c,'p','bullish',NOW+1001)
            with self.assertRaises(ValueError):state.contains(c,'p','unprepared')
            state.discard()
            with self.assertRaises(ValueError):state.activate(c)
            with self.assertRaises(ValueError):state.contains(c,'p','key')

    def test_accepted_overflow_is_unavailable_instead_of_empty(self):
        with closing(sqlite3.connect(':memory:')) as c:
            worker.initialize(c,NOW)
            c.executemany('INSERT INTO '+TABLE+' VALUES(?,?,?,?,?,?)',[('p',str(i),'bullish',NOW,'accepted','{}') for i in range(4097)])
            c.commit();c.execute('BEGIN')
            with self.assertRaisesRegex(ValueError,'bounded_admission_state_overflow'):
                AdmissionState.prepare(c,[('p','new')],NOW,NOW+1000,lambda:None)

    def test_collated_key_layout_is_explicitly_unavailable(self):
        with closing(sqlite3.connect(':memory:')) as c:
            c.execute('CREATE TABLE '+TABLE+'(policy TEXT COLLATE NOCASE NOT NULL,candidate_key TEXT NOT NULL,direction TEXT NOT NULL,admitted_at_ms INTEGER NOT NULL,status TEXT NOT NULL,facts_json TEXT NOT NULL,PRIMARY KEY(policy,candidate_key))')
            worker.initialize(c,NOW);c.commit();c.execute('BEGIN')
            with self.assertRaisesRegex(ValueError,'research_admission_key_layout_unavailable'):
                AdmissionState.prepare(c,[('p','new')],NOW,NOW+1000,lambda:None)

    def test_requested_key_join_uses_primary_key_search(self):
        with closing(sqlite3.connect(':memory:')) as c:
            worker.initialize(c,NOW)
            rows=c.execute('EXPLAIN QUERY PLAN WITH requested(policy,candidate_key) AS (VALUES (?,?),(?,?)) SELECT r.policy,r.candidate_key FROM requested r JOIN '+TABLE+' a ON a.policy=r.policy AND a.candidate_key=r.candidate_key',('p','a','p','b')).fetchall()
            details=[r[3] for r in rows]
            self.assertTrue(any('SEARCH a USING COVERING INDEX' in d for d in details),details)
            self.assertFalse(any(d.startswith('SCAN a') for d in details),details)

if __name__=='__main__':unittest.main()
