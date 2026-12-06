"""Bounded, one-tick admission reads. This module never writes or grants a lock.

The worker must retain its same-snapshot epoch/schema check before activating
this copy. Actual INSERT rowcount, never predicted key absence, updates it.
"""
from bisect import bisect_right,insort
from collections import Counter,defaultdict
import re

DAY=86400000
HORIZON=900000
TABLE='contract_trader_context_research_admissions'


class AdmissionState:
    def __init__(self,connection,minimum_clock,maximum_clock,requests,keys,accepted):
        self._connection=connection
        self.minimum_clock,self.maximum_clock=minimum_clock,maximum_clock
        self._keys=keys
        self._requests=frozenset(requests)
        self._times=defaultdict(list)
        self._daily=Counter()
        self._used=self._active=False
        for policy,direction,at in accepted:
            if not isinstance(at,int):
                raise ValueError('research_admission_timestamp_unavailable')
            self._times[policy,direction].append(at)
            self._daily[policy,at//DAY]+=1
        for times in self._times.values():times.sort()

    @classmethod
    def prepare(cls,c,candidates,minimum_clock,maximum_clock,check):
        if not c.in_transaction or maximum_clock<minimum_clock:
            raise ValueError('research_admission_snapshot_required')
        requests=set()
        policies=set()
        for policy,key,*_ in candidates:
            check()
            if not isinstance(policy,str) or not isinstance(key,str):
                raise ValueError('research_admission_key_unavailable')
            policies.add(policy)
            requests.update(((policy,key),(policy,key[:1024])))
        if len(requests)>2048 or len(policies)>64:
            raise ValueError('bounded_admission_state_overflow')
        if not requests:
            return cls(c,minimum_clock,maximum_clock,requests,set(),[])
        # Python key comparison must agree with the table's equality. Additional
        # UNIQUE indexes/CHECK constraints remain supported via actual rowcount.
        ddl=c.execute("SELECT sql FROM sqlite_master WHERE type='table' AND name=?",(TABLE,)).fetchone()
        if not ddl or re.search(r'\bCOLLATE\b|\bWITHOUT\s+ROWID\b',ddl[0],re.I):
            raise ValueError('research_admission_key_layout_unavailable')
        columns={r[1]:r for r in c.execute('PRAGMA table_xinfo('+TABLE+')').fetchall()}
        if any(name not in columns or columns[name][2].upper()!='TEXT' or columns[name][5]!=position
               for name,position in (('policy',1),('candidate_key',2))):
            raise ValueError('research_admission_key_layout_unavailable')
        indexes=c.execute('PRAGMA index_list('+TABLE+')').fetchall()
        primary=[r[1] for r in indexes if r[3]=='pk']
        if len(primary)!=1:
            raise ValueError('research_admission_key_layout_unavailable')
        quoted='"'+primary[0].replace('"','""')+'"'
        key_columns=[r for r in c.execute('PRAGMA index_xinfo('+quoted+')').fetchall() if r[5]]
        if [(r[2],r[4].upper()) for r in key_columns]!=[('policy','BINARY'),('candidate_key','BINARY')]:
            raise ValueError('research_admission_key_layout_unavailable')
        keys=set()
        ordered=sorted(requests)
        for offset in range(0,len(ordered),128):
            check();chunk=ordered[offset:offset+128]
            values=','.join('(?,?)' for _ in chunk)
            rows=c.execute('WITH requested(policy,candidate_key) AS (VALUES '+values+') '
                           'SELECT r.policy,r.candidate_key FROM requested r JOIN '+TABLE+' a '
                           'ON a.policy=r.policy AND a.candidate_key=r.candidate_key',
                           tuple(item for pair in chunk for item in pair)).fetchall()
            keys.update(rows)
        # Counts include all future accepted rows within each relevant UTC day.
        # Cluster selection later uses only (actual_clock-HORIZON,actual_clock].
        lower=min(minimum_clock//DAY*DAY,minimum_clock-HORIZON)
        upper=(maximum_clock//DAY+1)*DAY
        names=sorted(policies)
        rows=c.execute('SELECT policy,direction,admitted_at_ms FROM '+TABLE+
                       " WHERE policy IN ("+','.join('?' for _ in names)+") AND status='accepted' "
                       'AND admitted_at_ms>=? AND admitted_at_ms<? ORDER BY policy,admitted_at_ms,direction LIMIT 4097',
                       (*names,lower,upper)).fetchall()
        if len(rows)>4096:
            raise ValueError('bounded_admission_state_overflow')
        check()
        return cls(c,minimum_clock,maximum_clock,requests,keys,rows)

    def activate(self,c):
        if self._used or c is not self._connection or not c.in_transaction:
            raise ValueError('research_admission_state_scope_invalid')
        self._used=self._active=True

    def _require(self,c):
        if not self._active or c is not self._connection or not c.in_transaction:
            raise ValueError('research_admission_state_scope_invalid')

    def contains(self,c,policy,key):
        self._require(c)
        if (policy,key) not in self._requests:
            raise ValueError('research_admission_unprepared_key')
        return (policy,key) in self._keys

    def status(self,c,policy,direction,now):
        self._require(c)
        if not self.minimum_clock<=now<=self.maximum_clock:
            raise TimeoutError('research_admission_clock_outside_preparation')
        if direction not in ('bullish','bearish'):
            return 'direction_unknown'
        times=self._times[policy,direction]
        if bisect_right(times,now)>bisect_right(times,now-HORIZON):
            return 'direction_cluster'
        return 'daily_budget' if self._daily[policy,now//DAY]>=6 else 'accepted'

    def inserted(self,c,policy,key,direction,now,status,rowcount):
        self._require(c)
        if (policy,key) not in self._requests:
            raise ValueError('research_admission_unprepared_key')
        if rowcount not in (0,1):
            raise ValueError('research_admission_insert_witness_unavailable')
        if rowcount==1:
            self._keys.add((policy,key[:1024]))
            if status=='accepted':
                insort(self._times[policy,direction],now)
                self._daily[policy,now//DAY]+=1

    def discard(self):
        self._active=False
        self._used=True
