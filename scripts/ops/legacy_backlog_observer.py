"""Low-frequency read-only BTC legacy backlog observation; no alert or repair."""
import datetime
import http.client
import json
import os
from pathlib import Path
import socket
import sqlite3
import sys
import time

SOURCE_TABLES=('contract_whale_signals','contract_whale_signal_archive','contract_whale_signal_permanent')
SOURCE_INDEXES=('idx_contract_whale_signals_symbol_ts','idx_contract_whale_signal_archive_symbol_ts','idx_contract_whale_signal_permanent_symbol_ts')
ROOT=Path('/opt/toxic-order-monitor-rs')
WORK=ROOT/'.runtime/sre-memory-c12-20261111-backend'
DB=ROOT/'data/btc-toxic-flow.sqlite'
OUTPUT=WORK/'legacy-backlog-observer.jsonl'
REVISION='c12aabc9a0de9851f718faccd4e09c9a54d905571b0a5f3aa527b96552535c11'
START_MS=1794307245000

def read_counts(conn,start,end,cap):
    if not all(isinstance(v,int) and not isinstance(v,bool) for v in (start,end,cap)) or not (0<=start<=end<=2**63-1 and 1<=cap<=200):
        raise ValueError('invalid_bounds')
    deadline=time.monotonic()+.5;old_busy=conn.execute('PRAGMA busy_timeout').fetchone()[0]
    conn.execute('PRAGMA busy_timeout=100');conn.set_progress_handler(lambda:1 if time.monotonic()>deadline else 0,1000)
    try:
        queued=list(conn.execute("SELECT event_ts FROM contract_legacy_calibration_deferred INDEXED BY idx_legacy_calibration_deferred_oldest WHERE symbol='BTC' ORDER BY first_deferred_at_ms,signal_id LIMIT 1001"))
        selected={};truncated=False
        for table,index in zip(SOURCE_TABLES,SOURCE_INDEXES):
            sql=f'''SELECT s.signal_id,s.ts FROM {table} AS s INDEXED BY {index}
              WHERE s.symbol='BTC' AND s.market_type='perp' AND s.ts>=? AND s.ts<=?
                AND NOT EXISTS (SELECT 1 FROM contract_whale_signal_outcomes o WHERE o.signal_id=s.signal_id)
                AND NOT EXISTS (SELECT 1 FROM contract_legacy_calibration_deferred q WHERE q.signal_id=s.signal_id)
              ORDER BY s.ts ASC,s.signal_id ASC LIMIT ?'''
            values=list(conn.execute(sql,(start,end,cap+1)))
            if len(values)>cap:truncated=True
            for ident,ts in values:
                if time.monotonic()>deadline:raise TimeoutError('observation_budget_exhausted')
                if not isinstance(ident,str) or not 0<len(ident.encode('utf8'))<=256 or not isinstance(ts,int) or isinstance(ts,bool) or ts<0:
                    raise ValueError('invalid_source_identity')
                if ident in selected and selected[ident]!=ts:raise ValueError('conflicting_source_identity')
                selected[ident]=ts
        if time.monotonic()>deadline:raise TimeoutError('observation_budget_exhausted')
        values=sorted(selected.values());truncated|=len(values)>cap
        if any(not isinstance(x[0],int) or isinstance(x[0],bool) or x[0]<0 for x in queued):raise ValueError('invalid_queue_time')
        return {'queuedCount':min(len(queued),1000),'queuedTruncated':len(queued)>1000,
                'oldestQueuedEventMs':None if len(queued)>1000 else min((x[0] for x in queued),default=None),
                'unqueuedCount':min(len(values),cap),'unqueuedTruncated':truncated,
                'oldestUnqueuedEventMs':values[0] if values else None,'scanStartMs':start,'scanEndMs':end}
    finally:
        conn.set_progress_handler(None,0);conn.execute(f'PRAGMA busy_timeout={int(old_busy)}')

class DockerHTTP(http.client.HTTPConnection):
    def connect(self):
        self.sock=socket.socket(socket.AF_UNIX,socket.SOCK_STREAM);self.sock.settimeout(3);self.sock.connect('/var/run/docker.sock')

def paused_from_env(env,key,active_when):
    values=[x.partition('=')[2].lower() for x in env if x.partition('=')[0]==key]
    if len(values)!=1 or values[0] not in ('true','false'):return None
    return values[0]==active_when

def sample(expected_generation=None):
    now=int(time.time()*1000)
    result={'at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'status':'unknown','revision':REVISION}
    try:
        if WORK.is_symlink() or DB.is_symlink() or DB.parent.is_symlink() or not DB.is_file():raise ValueError('unsafe_path')
        lines=(WORK/'server-observer.jsonl').read_text().splitlines()
        s=json.loads(lines[-1])
        if s.get('revisionMatches') is False or s.get('sameGeneration') is False:
            return dict(result,status='generation_changed'),expected_generation
        age=(datetime.datetime.now(datetime.timezone.utc)-datetime.datetime.fromisoformat(s['at'])).total_seconds()
        if not (-5<=age<150 and s.get('revisionMatches') is True and s.get('sameGeneration') is True):raise ValueError('stale_or_changed_observer')
        generation=(s['containerId'],s['startedAt'],s['restart'])
        if expected_generation is not None and generation!=expected_generation:
            return dict(result,status='generation_changed'),generation
        client=DockerHTTP('localhost',timeout=3);client.request('GET','/v1.45/containers/toxic-bot/json');response=client.getresponse();raw=response.read(1_048_577);client.close()
        if response.status!=200 or len(raw)>1_048_576:raise ValueError('docker_status_unavailable')
        c=json.loads(raw);state=c['State'];env=c['Config']['Env']
        if (c['Id'],state['StartedAt'],c['RestartCount'])!=generation:return dict(result,status='generation_changed'),generation
        current=DB.stat()
        db=sqlite3.connect(DB.as_uri()+'?mode=ro',uri=True,timeout=.1,isolation_level=None)
        try:
            db.execute('PRAGMA query_only=ON');db.execute('BEGIN')
            counts=read_counts(db,START_MS,now-300_000,200)
            db.execute('ROLLBACK')
        finally:db.close()
        after=DB.stat()
        if (current.st_dev,current.st_ino)!=(after.st_dev,after.st_ino):raise ValueError('database_identity_changed')
        result.update({'status':'observed','generation':generation,'calibrationPaused':paused_from_env(env,'CONTRACT_WHALE_OUTCOME_CALIBRATION_ENABLED','false'),
                       'gradeBackfillPaused':paused_from_env(env,'CONTRACT_WHALE_GRADE_BACKFILL_PAUSED','true'),'counts':counts})
        return result,generation
    except (OSError,ValueError,KeyError,IndexError,sqlite3.Error,TimeoutError,json.JSONDecodeError) as error:
        result['errorType']=type(error).__name__;return result,expected_generation

def main():
    if sys.argv[1:] not in (['--once'],['--collect']):raise SystemExit('unsupported_action')
    os.nice(19)
    if sys.argv[1:] == ['--once']:
        value,_=sample();print(json.dumps(value,separators=(',',':')));return 0 if value['status']=='observed' else 1
    if WORK.is_symlink() or not WORK.is_dir() or OUTPUT.exists() or OUTPUT.is_symlink():raise SystemExit('unsafe_output')
    fd=os.open(OUTPUT,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
    with os.fdopen(fd,'w',encoding='utf8') as stream:
        start=time.monotonic();generation=None
        for index in range(145):
            delay=start+600*index-time.monotonic()
            if delay>0:time.sleep(delay)
            value,observed=sample(generation)
            if generation is None and observed is not None:generation=observed
            value['index']=index;stream.write(json.dumps(value,separators=(',',':'))+'\n');stream.flush()
            if value['status']=='generation_changed':break
    return 0

if __name__=='__main__':sys.exit(main())
