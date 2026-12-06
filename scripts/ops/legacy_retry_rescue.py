"""Bounded retry-queue planning primitives; no production CLI or implicit writes.

Callers must use a private SQLite connection, verify the running generation and
pause state independently, validate candidate payloads with the deployed Rust
decoder, and supply an explicitly reviewed plan digest.
"""
from dataclasses import dataclass
import hashlib
import json
import sqlite3
import time

SOURCE_TABLES=('contract_whale_signals','contract_whale_signal_archive','contract_whale_signal_permanent')
SOURCE_INDEXES=('idx_contract_whale_signals_symbol_ts','idx_contract_whale_signal_archive_symbol_ts','idx_contract_whale_signal_permanent_symbol_ts')
MAX_ROWS=200
MAX_PAYLOAD=262_144
BATCH_ROWS=20

@dataclass(frozen=True)
class Candidate:
    source: str
    signal_id: str
    symbol: str
    ts: int
    payload_hash: str

@dataclass(frozen=True)
class Plan:
    start: int
    end: int
    cap: int
    rows: tuple[Candidate,...]
    digest: str
    @property
    def count(self): return len(self.rows)

@dataclass(frozen=True)
class ApplyResult:
    inserted: int

def _candidate(source,row):
    ident,symbol,ts,payload=row
    if not isinstance(ident,str) or not 0<len(ident.encode('utf8'))<=256 or symbol!='BTC' or not isinstance(ts,int) or isinstance(ts,bool) or not 0<=ts<=2**63-1:
        raise ValueError('invalid source identity')
    if not isinstance(payload,str) or len(payload.encode('utf8'))>MAX_PAYLOAD:
        raise ValueError('source payload exceeds limit')
    def reject_constant(_): raise ValueError('nonstandard JSON constant')
    try: obj=json.loads(payload,parse_constant=reject_constant)
    except (ValueError,TypeError) as error: raise ValueError('invalid source payload') from error
    if not isinstance(obj,dict) or obj.get('id')!=ident or obj.get('symbol')!=symbol or not isinstance(obj.get('ts'),int) or isinstance(obj.get('ts'),bool) or obj.get('ts')!=ts:
        raise ValueError('source identity mismatch')
    return Candidate(source,ident,symbol,ts,hashlib.sha256(payload.encode('utf8')).hexdigest())

def _digest(start,end,cap,rows):
    values=[[r.source,r.signal_id,r.symbol,r.ts,r.payload_hash] for r in rows]
    return hashlib.sha256(json.dumps([start,end,cap,values],ensure_ascii=True,separators=(',',':')).encode()).hexdigest()

def make_plan(conn,start,end,cap):
    if not all(isinstance(v,int) and not isinstance(v,bool) for v in (start,end,cap)) or not (0<=start<=end<=2**63-1 and 1<=cap<=MAX_ROWS):
        raise ValueError('invalid scan bounds')
    selected={}
    limit_key=sqlite3.SQLITE_LIMIT_LENGTH
    prior=conn.getlimit(limit_key);prior_busy=conn.execute('PRAGMA busy_timeout').fetchone()[0]
    conn.execute('PRAGMA busy_timeout=100')
    deadline=time.monotonic()+2
    conn.set_progress_handler(lambda:1 if time.monotonic()>deadline else 0,1000)
    conn.setlimit(limit_key,min(prior,MAX_PAYLOAD+4096))
    try:
        for source,index in zip(SOURCE_TABLES,SOURCE_INDEXES):
            sql=f'''SELECT s.signal_id,s.symbol,s.ts,s.payload_json FROM {source} AS s INDEXED BY {index}
                WHERE s.symbol='BTC' AND s.market_type='perp' AND s.ts>=? AND s.ts<=?
                AND NOT EXISTS (SELECT 1 FROM contract_whale_signal_outcomes o WHERE o.signal_id=s.signal_id)
                AND NOT EXISTS (SELECT 1 FROM contract_legacy_calibration_deferred q WHERE q.signal_id=s.signal_id)
                ORDER BY s.ts ASC,s.signal_id ASC LIMIT ?'''
            for row in conn.execute(sql,(start,end,cap+1)):
                if time.monotonic()>deadline: raise TimeoutError('source planning budget exhausted')
                candidate=_candidate(source,row)
                old=selected.get(candidate.signal_id)
                if old is not None and (old.symbol,old.ts,old.payload_hash)!=(candidate.symbol,candidate.ts,candidate.payload_hash):
                    raise ValueError('conflicting source identities')
                if old is None: selected[candidate.signal_id]=candidate
                if len(selected)>cap: raise ValueError('candidate limit exceeded')
            if time.monotonic()>deadline: raise TimeoutError('source planning budget exhausted')
    except (sqlite3.DataError,sqlite3.OperationalError) as error:
        raise ValueError('source read failed or exceeded limit') from error
    finally:
        conn.set_progress_handler(None,0)
        conn.setlimit(limit_key,prior)
        conn.execute(f'PRAGMA busy_timeout={int(prior_busy)}')
    rows=tuple(sorted(selected.values(),key=lambda r:(r.ts,r.signal_id,r.source)))
    return Plan(start,end,cap,rows,_digest(start,end,cap,rows))

def apply_plan(conn,plan,expected_digest,now_ms,paused,*,verify_paused,before_batch=lambda index:None):
    if paused is not True or not callable(verify_paused) or not verify_paused() or not isinstance(now_ms,int) or isinstance(now_ms,bool) or not 0<=now_ms<=2**63-1-30_000:
        raise ValueError('calibration must be verified paused')
    if not isinstance(plan,Plan) or expected_digest!=plan.digest or _digest(plan.start,plan.end,plan.cap,plan.rows)!=plan.digest:
        raise ValueError('unreviewed or altered plan')
    inserted=0;limit_key=sqlite3.SQLITE_LIMIT_LENGTH;prior=conn.getlimit(limit_key)
    prior_busy=conn.execute('PRAGMA busy_timeout').fetchone()[0]
    conn.execute('PRAGMA busy_timeout=100')
    try:
        if make_plan(conn,plan.start,plan.end,plan.cap).digest!=plan.digest:
            raise ValueError('source changed after plan')
        conn.setlimit(limit_key,min(prior,MAX_PAYLOAD+4096))
        for index in range(0,len(plan.rows),BATCH_ROWS):
            before_batch(index//BATCH_ROWS)
            if not verify_paused(): raise ValueError('runtime pause changed before batch')
            chunk=plan.rows[index:index+BATCH_ROWS]
            deadline=time.monotonic()+0.5
            conn.set_progress_handler(lambda:1 if time.monotonic()>deadline else 0,1000)
            try:
                conn.execute('BEGIN IMMEDIATE')
                try:
                    for candidate in chunk:
                        if time.monotonic()>deadline: raise TimeoutError('retry batch budget exhausted')
                        if candidate.source not in SOURCE_TABLES: raise ValueError('invalid source table')
                        original_found=False
                        for source in SOURCE_TABLES:
                            if time.monotonic()>deadline: raise TimeoutError('retry batch budget exhausted')
                            row=conn.execute(f"SELECT signal_id,symbol,ts,payload_json FROM {source} WHERE signal_id=? AND symbol='BTC' AND market_type='perp'",[candidate.signal_id]).fetchone()
                            if row is None: continue
                            current=_candidate(source,row)
                            if (current.symbol,current.ts,current.payload_hash)!=(candidate.symbol,candidate.ts,candidate.payload_hash):
                                raise ValueError('source changed before batch')
                            original_found|=source==candidate.source
                        if not original_found: raise ValueError('source changed before batch')
                        if conn.execute('SELECT 1 FROM contract_whale_signal_outcomes WHERE signal_id=?',[candidate.signal_id]).fetchone() or conn.execute('SELECT 1 FROM contract_legacy_calibration_deferred WHERE signal_id=?',[candidate.signal_id]).fetchone():
                            raise ValueError('candidate already processed or queued')
                        conn.execute('INSERT INTO contract_legacy_calibration_deferred(signal_id,symbol,event_ts,first_deferred_at_ms,next_attempt_at_ms,attempts) VALUES(?,?,?,?,?,0)',
                                     (candidate.signal_id,candidate.symbol,candidate.ts,now_ms,now_ms+30_000))
                    if time.monotonic()>deadline: raise TimeoutError('retry batch budget exhausted')
                    conn.execute('COMMIT');inserted+=len(chunk)
                except BaseException:
                    conn.set_progress_handler(None,0)
                    if conn.in_transaction: conn.execute('ROLLBACK')
                    raise
            finally:
                conn.set_progress_handler(None,0)
    except sqlite3.DataError as error:
        raise ValueError('source row exceeded SQLite limit') from error
    finally:
        conn.setlimit(limit_key,prior)
        conn.execute(f'PRAGMA busy_timeout={int(prior_busy)}')
    return ApplyResult(inserted)
