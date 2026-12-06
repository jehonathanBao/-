"""Explicit bounded, local-only H1/H2 research. Standard library; no worker writes.

A: original CWM delivery outcomes + exact original context receipt labels.
B: immutable producer-memory observations + newly recomputed price paths.
C: exporter first-read-completed observations + newly recomputed price paths.
These are different clocks and evaluation contracts and are never pooled.
"""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from contextlib import closing, contextmanager
import csv
from dataclasses import dataclass
import hashlib
import io
import json
import math
import os
from pathlib import Path
import random
import sqlite3
import sys
from statistics import fmean
import time
from typing import Any

import behavior_comparison as comparison

DAY = comparison.DAY
HORIZON = comparison.HORIZON
REFERENCE = comparison.REFERENCE
EXPLANATION = 'cwm_behavior_explanation_v1'
EVALUATION = 'explanation_sampled_composite_path_v1'
HARD_BYTES = 250*1024*1024
SOFT_BYTES = HARD_BYTES-8*1024*1024
MAX_FILE = 32*1024*1024
MAX_RECORDS = 100000
MAX_DURATION = 1200
MAX_QUERY_SECONDS = 5
MAX_REPORT_SECONDS = 30
MAX_INPUT_FILES = 256
PRIMARY = 'volume_momentum_baseline'
SIDES = {'active_buy':'bullish', 'active_sell':'bearish', 'passive_bid':'bullish', 'passive_ask':'bearish'}

# Fixed allowlist: neither SQL identifiers nor executable content come from input.
TABLES = {
    'contract_behavior_phase_outcomes': ('anchor_at_ms', 'process_id,phase,behavior_version,evaluation_version,horizon_sec,anchor_at_ms,status,payload_json'),
    'contract_behavior_anchors': ('anchor_at_ms', 'process_id,phase,behavior_version,source_event_id,source_at_ms,anchor_at_ms,behavior,direction,features_json,message_id,reference_price,reference_source_ts_ms'),
    'contract_trader_context_anchors': ('delivery_ack_at_ms', 'platform,message_id,case_id,source_event_id,rule_version,delivery_ack_at_ms,payload_json'),
    'contract_trader_context_snapshots': ('observed_at_ms', 'case_id,source_event_id,observed_at_ms,transition_key,payload_json'),
    'contract_trader_context_current': ('observed_at_ms', 'case_id,observed_at_ms,evidence_cutoff_ms,transition_key,payload_json'),
    'contract_trader_context_pressure_windows': ('known_at_ms', 'source,window_ms,end_ms,known_at_ms,payload_json'),
    'contract_trader_context_research_sources': ('observed_at_ms', 'source_event_id,evidence_key,source_at_ms,observed_at_ms,payload_json'),
    'tof_alert_price_observations': ('source_ts_ms', 'reference_source,source_ts_ms,received_at_ms,price'),
}


@dataclass(frozen=True)
class Limits:
    records: int = MAX_RECORDS
    bytes: int = MAX_FILE
    seconds: float = MAX_QUERY_SECONDS

    def validate(self) -> None:
        if (type(self.records) is not int or not 1<=self.records<=MAX_RECORDS
                or type(self.bytes) is not int or not 512<=self.bytes<=MAX_FILE
                or not 0<self.seconds<=MAX_QUERY_SECONDS):
            raise ValueError('invalid_bounded_limits')


def now_ms() -> int:
    return time.time_ns()//1000000


def datetime_utc(at: int) -> str:
    return comparison.datetime.fromtimestamp(at/1000,comparison.timezone.utc).isoformat()


def check_deadline(deadline: float | None) -> None:
    if deadline is not None and time.monotonic()>=deadline:
        raise TimeoutError('report_cpu_deadline')


def same_database(a: dict, b: dict) -> bool:
    return all(a.get(k)==b.get(k) for k in ('path','device','inode'))


def canonical(value: Any) -> bytes:
    return json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(',', ':'), allow_nan=False).encode('utf8')


def digest(value: Any) -> str:
    return hashlib.sha256(canonical(value)).hexdigest()


def strict_json(raw: str | bytes, max_bytes: int = MAX_FILE) -> Any:
    if len(raw.encode('utf8') if isinstance(raw,str) else raw)>max_bytes:
        raise ValueError('json_byte_limit')
    def pairs(items):
        result={}
        for k,v in items:
            if k in result:
                raise ValueError('duplicate_json_key')
            result[k]=v
        return result
    def reject(_):
        raise ValueError('nonfinite_json')
    try:
        value=json.loads(raw,object_pairs_hook=pairs,parse_constant=reject)
    except (json.JSONDecodeError,RecursionError,UnicodeError) as e:
        raise ValueError('invalid_json') from e
    stack=[(value,0)]; nodes=0
    while stack:
        item,depth=stack.pop();nodes+=1
        if depth>24 or nodes>250000:
            raise ValueError('json_structure_limit')
        if isinstance(item,float) and not math.isfinite(item):
            raise ValueError('nonfinite_json')
        if isinstance(item,dict):
            stack.extend((v,depth+1) for v in item.values())
        elif isinstance(item,list):
            stack.extend((v,depth+1) for v in item)
    return value


def csv_safe(value: Any) -> Any:
    if isinstance(value,str) and (value.lstrip().startswith(('=','+','-','@')) or value.startswith(('\t','\r','\n'))):
        return "'"+value
    return value


def namespace_root(db: Path) -> Path:
    return db.resolve().with_name(db.name+'.context-research')


def source_identity(db: Path) -> dict[str, Any]:
    s=db.stat()
    if not db.is_file() or db.is_symlink():
        raise ValueError('source_identity_untrusted')
    return dict(path=str(db.resolve()), device=s.st_dev, inode=s.st_ino, size=s.st_size, mtimeNs=s.st_mtime_ns)


def file_stamp(s: os.stat_result) -> tuple:
    return s.st_dev,s.st_ino,s.st_size,s.st_mtime_ns


@contextmanager
def stable_input(path: Path):
    """Bind bounded reads to an unchanged regular-file path and open handle."""
    before=path.stat()
    if not path.is_file() or path.is_symlink():raise ValueError('input_file_identity_untrusted')
    with path.open('rb') as f:
        opened=os.fstat(f.fileno())
        if file_stamp(before)!=file_stamp(opened):raise ValueError('input_file_changed_before_open')
        yield f
        if file_stamp(opened)!=file_stamp(os.fstat(f.fileno())) or file_stamp(opened)!=file_stamp(path.stat()):
            raise ValueError('input_file_changed_during_read')


def bounded_file(path: Path, limit: int) -> bytes:
    with stable_input(path) as f:
        raw=f.read(limit+1)
        if len(raw)>limit:raise ValueError('input_file_byte_limit')
    return raw


@contextmanager
def namespace_lease(root: Path):
    """All our file writers serialize; production writers do not honor this lease."""
    root.mkdir(exist_ok=True)
    lock=root/'.research-output-lease'
    with lock.open('xb') as handle:
        try:yield
        finally:
            handle.close()
            lock.unlink()


def connect_readonly(db: Path, deadline: float):
    if not db.is_file():
        raise ValueError('existing_database_required')
    c=sqlite3.connect(db.resolve().as_uri()+'?mode=ro',uri=True,timeout=min(.2,max(.001,deadline-time.monotonic())))
    # Bound SQLite's own value/row materialization as well as Python's projected
    # fields. 256KiB accommodates a legal 64KiB case plus all identity columns.
    if not hasattr(c,'setlimit'):
        c.close();raise ValueError('sqlite_runtime_value_limit_unavailable')
    c.setlimit(sqlite3.SQLITE_LIMIT_LENGTH,256*1024)
    c.setlimit(sqlite3.SQLITE_LIMIT_SQL_LENGTH,64*1024)
    c.execute('PRAGMA query_only=ON')
    c.set_progress_handler(lambda: int(time.monotonic()>=deadline),1000)
    c.execute('BEGIN')
    return c


def capacity_check(db: Path, root: Path, reserve: int, *, soft_limit: int = SOFT_BYTES) -> dict[str, Any]:
    """Exact dbstat pages + ALL cohort files + requested reservation, fail closed.

    This is a local snapshot check, not an atomic reservation against production
    writers. The capture manifest explicitly preserves that activation limitation.
    """
    if root.resolve()!=namespace_root(db) or root.is_symlink() or not 0<reserve<=MAX_FILE:
        raise ValueError('namespace_identity_untrusted')
    before=source_identity(db); file_bytes=0; count=0
    if root.exists():
        for p in root.rglob('*'):
            count+=1
            if count>10000 or p.is_symlink():
                raise ValueError('namespace_identity_untrusted')
            if p.is_file():
                file_bytes+=p.stat().st_size
    with closing(connect_readonly(db,time.monotonic()+MAX_QUERY_SECONDS)) as c:
        # No aggregate=TRUE: SQLite's progress handler can interrupt page traversal.
        db_bytes=c.execute("SELECT COALESCE(SUM(pgsize),0) FROM dbstat WHERE name IN "
            "(SELECT name FROM sqlite_master WHERE tbl_name GLOB 'contract_trader_context_*')").fetchone()[0]
        # Conservatively reserve the whole current WAL, even if unrelated tables own frames.
        wal=db.with_name(db.name+'-wal')
        wal_bytes=wal.stat().st_size if wal.exists() else 0
    if source_identity(db)!=before or type(db_bytes) is not int or db_bytes<0:
        raise ValueError('namespace_identity_changed')
    if db_bytes+wal_bytes+file_bytes+reserve>=min(HARD_BYTES,SOFT_BYTES,soft_limit):
        raise ValueError('namespace_capacity_exceeded_narrow_or_archive_explicitly')
    return dict(databaseNamespaceBytes=db_bytes, conservativeWalBytes=wal_bytes, allCohortFileBytes=file_bytes,
        reservedOutputBytes=reserve, hardLimitBytes=HARD_BYTES, intakeLimitBytes=min(SOFT_BYTES,soft_limit),
        concurrentWriterReservationProven=False, productionActivationAllowed=False, databaseIdentity=before)


def code_identity() -> dict[str,str]:
    return {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in
        (Path(__file__),Path(comparison.__file__))}


def ablation_contract() -> dict:
    """Frozen research evidence requirements; never a production rule replay."""
    components=['persistence','same_window_response','paired_refill','structure_position','oi_spot_background']
    return dict(version='frozen_evidence_deletion_v2',components=components,
        attempts=['full_reference','available_core']+['without_'+c for c in components],
        cores={'H1':['persistence','same_window_response'],'H2':['paired_refill','same_window_response']},
        evidence='P_M_true_only_original_qualified_established_legal_summary_otherwise_unknown_R_original_priceState',
        commonGate='original_identity_clock_schema_availability_sourceQuality_sourceAdmitted_sourcePriceAccepted_fixed_side',
        responseIntegrity='exact_binance_perp_window_source_end_and_source_known_match_original_metric_at_absolute_tolerance_1e_minus_8_no_bad_path_fallback',
        logic='Kleene_three_valued_AND_false_dominates_unknown_no_missing_as_zero',
        unavailable=['structure_position','oi_spot_background'],
        deletion='remove_one_research_evidence_requirement_from_available_core_not_production_admission',
        fullReference='all_five_requirements_not_identifiable_without_frozen_background_encoding',
        allocation='one_original_allocation_same_selected_control_anchor_side_outcome_no_refunds',
        estimand='descriptive_original_pair_outcomes_in_core_variant_transition_subsets_no_new_primary_test',
        interpretation='secondary_observational_sensitivity_not_detector_counterfactual_causality_probability_or_profit')


def freeze_protocol(db: Path, output: Path, start: int, *, now_ms: int | None = None) -> dict[str, Any]:
    with namespace_lease(namespace_root(db)):
        return _freeze_protocol(db,output,start,now_ms=now_ms)


def _freeze_protocol(db: Path, output: Path, start: int, *, now_ms: int | None = None) -> dict[str, Any]:
    freeze=globals()['now_ms']() if now_ms is None else now_ms
    if output.exists():
        raise FileExistsError(output)
    if type(start) is not int or freeze>start:
        raise ValueError('freeze_after_start')
    root=namespace_root(db)
    if output.parent.resolve()!=root:
        raise ValueError('output_must_be_in_database_research_namespace')
    capacity=capacity_check(db,root,16384)
    root.mkdir(exist_ok=True)
    p=dict(protocolVersion='behavior_explanation_protocol_v2', componentAblation=ablation_contract(),startMs=start,splitMs=start+14*DAY,
        endMs=start+28*DAY,purgeMs=HORIZON,freezeAtMs=freeze, explanationVersion=EXPLANATION,
        primaryBaseline=PRIMARY,hypotheses=['H1','H2'],familySize=2,bootstrapSeed=20261026,
        bootstrapSamples=2000,minimumIndependentDays=7,sampleIntervalMs=5000,captureWindowSec=1800,
        signalVersion=comparison.DELIVERY_VERSION,controlVersion=comparison.VERSION,
        evaluationVersion=comparison.EVALUATION, recomputationVersion=EVALUATION,
        prospectiveProof='local_attestation_only',priceSource=REFERENCE,quantityBasis='observed_btc',
        returnConvention='simple_bps',thresholdUsd=500,
        directionPolicy='A_same_parent_direction_BC_frozen_research_side_independent_unsigned_path_recomputation',
        hypothesisPredicate='availability_available_and_sourceState_established_valid_frozen_evidence',
        primaryScope=dict(mode='C',sourceCoverage=['binance:perp'],period='confirmation',stages='all_frozen_stages'),
        primaryEstimand='equal_weight_UTC_day_mean_paired_difference_conditional_on_evaluable_pairs',
        worstBoundsEstimand='all_matched_pair_population_pair_weighted',
        randomization='two_sided_day_sign_flip_symmetry_assumption_exact_through_16_days_else_2000_draws',
        simultaneousInterval='Bonferroni_two_97.5pct_day_bootstrap_percentile_intervals_family95',
        selection='one_global_first_process_overlap_budget_then_source_period_label_projection_no_refunds',
        baselineEndpointContract='UTC60_end_known_delay_ge_5000_source_and_RX_at_or_before_each_boundary_nearest_age_le_5000',
        priceClockContract='source_RX_horizon_C_reference_first_read_by_anchor_future_export_read_delay_retained',
        forecastStatus='unvalidated',promotionAllowed=False,codeIdentity=code_identity(),capacityAtFreeze=capacity)
    p['protocolHash']=digest(p)
    with output.open('xb') as f:
        f.write(canonical(p)+b'\n')
    return p


def load_protocol(path: Path) -> dict[str, Any]:
    p=strict_json(bounded_file(path,65536),65536)
    if not isinstance(p,dict) or p.get('protocolHash')!=digest({k:v for k,v in p.items() if k!='protocolHash'}):
        raise ValueError('protocol_hash_mismatch')
    if (p.get('codeIdentity')!=code_identity() or p.get('familySize')!=2 or p.get('hypotheses')!=['H1','H2']
            or p.get('primaryBaseline')!=PRIMARY or p.get('explanationVersion')!=EXPLANATION
            or not all(type(p.get(k)) is int for k in ('startMs','splitMs','endMs','freezeAtMs','purgeMs'))
            or p['freezeAtMs']>p['startMs'] or p['splitMs']-p['startMs']!=14*DAY
            or p['endMs']-p['startMs']!=28*DAY or p['purgeMs']!=HORIZON):
        raise ValueError('incompatible_frozen_protocol')
    expected=dict(protocolVersion='behavior_explanation_protocol_v2',componentAblation=ablation_contract(),bootstrapSamples=2000,bootstrapSeed=20261026,
        minimumIndependentDays=7,sampleIntervalMs=5000,captureWindowSec=1800,
        signalVersion=comparison.DELIVERY_VERSION,controlVersion=comparison.VERSION,
        evaluationVersion=comparison.EVALUATION,recomputationVersion=EVALUATION,
        primaryScope=dict(mode='C',sourceCoverage=['binance:perp'],period='confirmation',stages='all_frozen_stages'),
        priceSource=REFERENCE,quantityBasis='observed_btc',returnConvention='simple_bps',thresholdUsd=500,
        forecastStatus='unvalidated',promotionAllowed=False,
        directionPolicy='A_same_parent_direction_BC_frozen_research_side_independent_unsigned_path_recomputation')
    if any(p.get(k)!=v for k,v in expected.items()):
        raise ValueError('incompatible_frozen_protocol')
    identity=p.get('capacityAtFreeze',{}).get('databaseIdentity')
    if not isinstance(identity,dict) or not all(k in identity for k in ('path','device','inode')):
        raise ValueError('incompatible_frozen_protocol')
    return p


def read_database(db: Path, start: int, end: int, *, max_records: int = MAX_RECORDS,
                  max_bytes: int = MAX_FILE, query_seconds: float = MAX_QUERY_SECONDS) -> dict[str, Any]:
    limits=Limits(max_records,max_bytes,query_seconds);limits.validate()
    if not all(type(t) is int for t in (start,end)) or not 0<end-start<=29*DAY:
        raise ValueError('bounded_source_window_required')
    identity=source_identity(db) if db.exists() else None
    began=now_ms(); deadline=time.monotonic()+query_seconds; total=0; size=0; tables={};missing=[]
    with closing(connect_readonly(db,deadline)) as c:
        actual=c.execute('PRAGMA database_list').fetchall()
        if not any(name=='main' and Path(filename).resolve()==db.resolve() for _,name,filename in actual):
            raise ValueError('source_database_identity_connection_mismatch')
        names={r[0] for r in c.execute('SELECT name FROM sqlite_master WHERE type=? AND name IN ('+
            ','.join('?' for _ in TABLES)+')',('table',*TABLES))}
        if not same_database(identity,source_identity(db)):
            raise ValueError('source_database_identity_changed_after_open')
        for name,(clock,columns) in TABLES.items():
            if time.monotonic()>=deadline:
                raise TimeoutError('query_deadline')
            if name not in names:
                missing.append(name);continue
            cols=columns.split(','); projected=[];oversized=[]
            for col in cols:
                # Guard EVERY text/blob before SQLite materializes its value in Python.
                condition="(typeof("+col+") IN ('text','blob') AND length(CAST("+col+" AS BLOB))>65536)"
                oversized.append(condition)
                projected.append('CASE WHEN '+condition+' THEN NULL ELSE '+col+' END AS '+col)
            query='SELECT '+','.join(projected)+',CASE WHEN '+' OR '.join(oversized)+' THEN 1 ELSE 0 END FROM '+name+' WHERE '+clock+'>=? AND '+clock+'<=?'
            if name=='tof_alert_price_observations':
                query+=' AND reference_source=?'; params=(start,end,REFERENCE,max_records-total+1)
            else:
                params=(start,end,max_records-total+1)
            query+=' ORDER BY '+clock+' LIMIT ?'
            rows=[]
            for values in c.execute(query,params):
                if values[-1]:raise ValueError('sql_field_byte_limit')
                total+=1
                if total>max_records:
                    raise ValueError('record_limit_exceeded_narrow_source_window')
                row=dict(zip(cols,values[:-1]))
                for col,v in row.items():
                    if col.endswith('_json'):
                        if v is None:
                            raise ValueError('payload_byte_limit')
                        if not isinstance(strict_json(v,65536),dict):
                            raise ValueError('payload_object_required')
                size+=len(canonical(row))
                if size>max_bytes:
                    raise ValueError('byte_limit_exceeded_narrow_source_window')
                rows.append(row)
            tables[name]=rows
        completed=now_ms()
        if completed<began:
            raise ValueError('local_read_clock_reversed')
        if not same_database(identity,source_identity(db)):
            raise ValueError('source_database_identity_changed_during_read')
        # A completion clock belongs to this reader, never to source observed_at.
    if not same_database(identity,source_identity(db)):
        raise ValueError('source_database_identity_changed_after_read')
    return dict(recordType='read_view',readStartedAtMs=began,readCompletedAtMs=completed,
        sourceWindowStartMs=start,sourceWindowEndMs=end,databaseIdentity=identity,
        sourceCoverageStatus='coverage_unproven', missingTables=missing, records=total,
        tables=tables,tableContentHash=digest(tables))


def capture(db: Path, protocol_path: Path, output: Path, **options) -> dict[str,Any]:
    with namespace_lease(namespace_root(db)):
        return _capture(db,protocol_path,output,**options)


def _capture(db: Path, protocol_path: Path, output: Path, *, duration_sec: float = 0,
            max_records: int = MAX_RECORDS, max_bytes: int = MAX_FILE,
            query_seconds: float = MAX_QUERY_SECONDS) -> dict[str, Any]:
    limits=Limits(max_records,max_bytes,query_seconds);limits.validate()
    if not 0<=duration_sec<=MAX_DURATION:
        raise ValueError('short_bounded_duration_required')
    if output.exists():
        raise FileExistsError(output)
    p=load_protocol(protocol_path);root=namespace_root(db)
    if output.parent.resolve()!=root or protocol_path.parent.resolve()!=root:
        raise ValueError('output_must_be_in_database_research_namespace')
    cap=capacity_check(db,root,max_bytes)
    if not same_database(cap['databaseIdentity'],p['capacityAtFreeze']['databaseIdentity']):
        raise ValueError('source_database_identity_mismatch')
    lease=root/'.capture-lease'
    # Only our explicit tools honor this lease. It is not a production DB lock.
    with lease.open('xb') as lease_file:
        lease_file.write(b'local_capture_only_no_production_reservation')
        lease_file.flush()
        try:
            cap=capacity_check(db,root,max_bytes)
            with output.open('xb') as f:
                start=time.monotonic(); finish=start+duration_sec; written=0; records=0; frames=0; previous='';seen=set()
                state='bounded_complete';reason='duration_completed'
                try:
                    while True:
                        remaining=max(.001,min(query_seconds,finish-time.monotonic())) if duration_sec else query_seconds
                        at=now_ms(); begin=max(1,at-p['captureWindowSec']*1000)
                        view=read_database(db,begin,max(begin+1,at),
                            max_records=max_records,max_bytes=max_bytes,query_seconds=remaining)
                        if not same_database(view.get('databaseIdentity',{}),p['capacityAtFreeze']['databaseIdentity']) or not same_database(
                                view.get('databaseIdentity',{}),source_identity(db)):
                            raise ValueError('source_database_identity_changed_before_frame')
                        repeated=0
                        for name,rows in view['tables'].items():
                            fresh=[]
                            for row in rows:
                                token=(name,digest(row))
                                if token in seen:
                                    repeated+=1
                                else:
                                    seen.add(token);fresh.append(row)
                            view['tables'][name]=fresh
                        view['records']=sum(len(rows) for rows in view['tables'].values())
                        if records+view['records']>max_records:
                            raise ValueError('record_limit_exceeded')
                        view.update(repeatedRowsOmitted=repeated,tableContentHash=digest(view['tables']),
                            samplingPlan=dict(intervalMs=p['sampleIntervalMs'],rollingWindowSec=p['captureWindowSec'],
                                dedupe='exact_table_row_hash_within_chunk',lateBeyondRollingWindow='not_observed_gap_unknown'))
                        view.update(protocolHash=p['protocolHash'],capacity=cap,previousFrameHash=previous)
                        view['frameHash']=digest(view); raw=canonical(view)+b'\n'
                        strict_json(raw,max_bytes)
                        if written+len(raw)+400>max_bytes:
                            raise ValueError('byte_limit_exceeded')
                        if not same_database(view['databaseIdentity'],source_identity(db)):
                            raise ValueError('source_database_identity_changed_before_frame_commit')
                        f.write(raw);f.flush();written+=len(raw);records+=view['records'];frames+=1;previous=view['frameHash']
                        if duration_sec==0 or time.monotonic()>=finish:
                            break
                        if records>=max_records:
                            raise ValueError('record_limit_exceeded')
                        time.sleep(min(p['sampleIntervalMs']/1000,max(0,finish-time.monotonic())))
                        cap=capacity_check(db,root,max_bytes-written)
                except (ValueError,sqlite3.Error,TimeoutError,OSError,KeyboardInterrupt) as e:
                    state='incomplete';reason='interrupted' if isinstance(e,KeyboardInterrupt) else type(e).__name__+':'+str(e)[:96]
                status=dict(recordType='capture_status',status=state,reason=reason,frames=frames,records=records,
                    protocolHash=p['protocolHash'],lastFrameHash=previous,concurrentWriterReservationProven=False,
                    productionActivationAllowed=False)
                raw=canonical(status)+b'\n'
                if written+len(raw)>max_bytes:
                    raise ValueError('status_byte_limit')
                f.write(raw)
            return status
        finally:
            lease_file.close()
            lease.unlink()


def load_capture(path: Path, *, max_bytes: int = MAX_FILE, max_records: int = MAX_RECORDS) -> list[dict[str,Any]]:
    if not path.is_file() or path.stat().st_size>max_bytes:
        raise ValueError('capture_byte_limit')
    frames=[];previous='';count=0;status=None
    consumed=0;hasher=hashlib.sha256()
    with stable_input(path) as f:
        while True:
            line=f.readline(max_bytes-consumed+1)
            if not line:break
            consumed+=len(line)
            hasher.update(line)
            if consumed>max_bytes:raise ValueError('capture_actual_byte_limit')
            row=strict_json(line,max_bytes)
            if not isinstance(row,dict):
                raise ValueError('capture_object_required')
            if status is not None:
                raise ValueError('capture_after_terminal_status')
            if row.get('recordType')=='capture_status':
                status=row;continue
            body={k:v for k,v in row.items() if k!='frameHash'}
            if row.get('frameHash')!=digest(body) or row.get('previousFrameHash')!=previous:
                raise ValueError('capture_hash_chain_invalid')
            if row.get('tableContentHash')!=digest(row.get('tables')):
                raise ValueError('capture_table_hash_invalid')
            if not all(type(row.get(k)) is int for k in ('readStartedAtMs','readCompletedAtMs')) or row['readCompletedAtMs']<row['readStartedAtMs']:
                raise ValueError('capture_read_clock_invalid')
            count+=sum(len(v) for v in row['tables'].values())
            if count>max_records:
                raise ValueError('capture_record_limit')
            previous=row['frameHash'];frames.append(row)
            if len(frames)>MAX_INPUT_FILES:
                raise ValueError('capture_frame_limit')
    if not status or status.get('status')!='bounded_complete':
        raise ValueError('capture_incomplete_not_a_complete_cohort')
    if status.get('lastFrameHash')!=previous or status.get('frames')!=len(frames) or status.get('records')!=count:
        raise ValueError('capture_terminal_identity_invalid')
    if not frames:raise ValueError('capture_no_read_view')
    for frame in frames:
        frame['inputFile']=dict(path=str(path.resolve()),sha256=hasher.hexdigest(),bytes=consumed,
            hashScope='complete_stable_capture_file')
    return frames


def load_inputs(paths: list[Path], p: dict, *, max_bytes: int = MAX_FILE,
                max_records: int = MAX_RECORDS, deadline: float | None = None) -> list[dict]:
    Limits(max_records,max_bytes).validate()
    if not paths or len(paths)>MAX_INPUT_FILES:
        raise ValueError('aggregate_capture_file_limit')
    size=0;count=0;bundles=[];seen_paths=set()
    expected=p['capacityAtFreeze']['databaseIdentity']
    for path in paths:
        check_deadline(deadline)
        identity=path.resolve()
        if identity in seen_paths:
            raise ValueError('duplicate_capture_file')
        seen_paths.add(identity)
        if size+path.stat().st_size>max_bytes:
            raise ValueError('aggregate_capture_byte_limit_narrow_chunk_selection')
        loaded=load_capture(path,max_bytes=max_bytes-size,max_records=max_records-count)
        size+=loaded[0]['inputFile']['bytes']
        for b in loaded:
            count+=b['records']
            if count>max_records or len(bundles)>=MAX_INPUT_FILES:
                raise ValueError('aggregate_capture_record_or_frame_limit')
            if b.get('protocolHash')!=p['protocolHash'] or not same_database(b.get('databaseIdentity',{}),expected):
                raise ValueError('capture_protocol_or_source_database_identity_mismatch')
            bundles.append(b)
    return sorted(bundles,key=lambda b:b['readCompletedAtMs'])


def finite(x: Any) -> bool:
    return comparison.finite(x)


def key(row: dict[str,Any]) -> tuple:
    # Selection still uses comparison.independent's original process key. A
    # later explanation must never overwrite the label of that first anchor.
    return row['processId'],row['phase'],row['behaviorVersion'],row['anchorAtMs']


def valid_times(value: Any, cutoff: int) -> bool:
    """Recursively reject any supplied nested future clock, including new fields."""
    if isinstance(value,dict):
        for k,v in value.items():
            if (k.endswith(('AtMs','CutoffMs','EndMs','StartMs')) and v is not None
                    and (type(v) is not int or v<0 or v>cutoff)):
                return False
            if not valid_times(v,cutoff):
                return False
    elif isinstance(value,list):
        return all(valid_times(v,cutoff) for v in value)
    return True


def case_member_types_valid(c: Any) -> bool:
    """Reject JSON containers where frozen DTO identities/enums require strings."""
    if not isinstance(c,dict):return False
    names=('caseId','sourceEventId','executionProcessId','behavior','behaviorStage','direction','currentPriceValidation')
    if any(k in c and not isinstance(c[k],str) for k in names):return False
    for name in ('firstSeenPrice','confirmationPrice','deliveryReferencePrice'):
        m=c.get(name)
        if isinstance(m,dict) and 'status' in m and not isinstance(m['status'],str):return False
    e=c.get('behaviorExplanation');hypotheses=e.get('hypotheses') if isinstance(e,dict) else None
    if isinstance(hypotheses,list):
        for h in hypotheses:
            if isinstance(h,dict) and any(k in h and not isinstance(h[k],str) for k in
                    ('id','side','sourceState','priceState','quantityBasis','priceBasis','returnConvention')):return False
    return True


def labels(case: Any, at: int, *, missing: str = 'missing_at_anchor', research_side: bool = False) -> tuple[dict[str,dict],str]:
    if not isinstance(case,dict) or not isinstance(case.get('behaviorExplanation'),dict):
        return {},missing
    if not case_member_types_valid(case):return {},'invalid_JSON_enum_type'
    if not full_case_schema(case):return {},'partial_or_invalid_case_DTO'
    e=case['behaviorExplanation'];cut=e.get('evidenceCutoffMs');known=e.get('sourceKnownAtMs')
    if e.get('sourceEventId')!=case.get('sourceEventId') or known!=case.get('sourceKnownAtMs'):
        return {},'explanation_identity_mismatch'
    if (not all(type(v) is int for v in (known,cut,e.get('windowStartMs'),e.get('windowEndMs')))
            or not 0<e['windowStartMs']<e['windowEndMs']<=known<=cut<=at or not valid_times(e,cut)):
        return {},'explanation_clock_invalid'
    if (type(case.get('eventAtMs')) is not int or e['windowEndMs']!=case['eventAtMs']+1
            or (e['windowEndMs']-e['windowStartMs'])%1000):
        return {},'explanation_window_identity_mismatch'
    hypotheses=e.get('hypotheses')
    if (e.get('schemaVersion')!=EXPLANATION or e.get('evidenceScope')!='latest_frozen_source_window'
            or e.get('validationStatus')!='unvalidated' or not isinstance(hypotheses,list)
            or len(hypotheses)!=2 or {h.get('id') for h in hypotheses if isinstance(h,dict)}!={'H1','H2'}
            or any(type(e.get(k)) is not bool for k in ('sourceQuality','sourceAdmitted','sourcePriceAccepted',
                'sourceQualified','processConfirmed','sameVenueAcceptanceProven'))
            or e.get('processPriceBasis')!=REFERENCE or e.get('processEvidenceScope')!='existing_process_summary'
            or e.get('processConfirmed')!=(case.get('behaviorStage') in {'confirmed','strengthened'})
            or not isinstance(e.get('timing'),dict)
            or any(not bounded_codes(e.get(k)) for k in ('support','conflicts','missing'))):
        return {},'explanation_schema_invalid'
    if not all(hypothesis_schema(h,e['windowEndMs']-e['windowStartMs']) for h in hypotheses):
        return {},'explanation_evidence_schema_invalid'
    if e.get('availability')!='available':
        return {},'explanation_not_available'
    result={}
    for h in hypotheses:
        if h.get('sourceState')=='established' and h.get('side') in SIDES and (research_side or SIDES[h['side']]==case.get('direction')):
            if h['id']=='H1' and h.get('side') not in {'active_buy','active_sell'}:
                continue
            if h['id']=='H2' and h.get('side') not in {'passive_bid','passive_ask'}:
                continue
            result[h['id']]={k:h.get(k) for k in ('side','sourceState','priceState','quantityBasis','priceBasis','returnConvention')}
    return result,'label_available' if result else 'direction_or_source_state_mismatch'


def bounded_codes(value: Any) -> bool:
    return isinstance(value,list) and len(value)<=16 and all(isinstance(v,str) and len(v)<=200 for v in value)


def full_case_schema(c: dict) -> bool:
    """Required serialized TraderCaseContext fields; no partial DTO promotion."""
    if not case_member_types_valid(c):return False
    required={'caseId','sourceEventId','gradeProcessId','executionProcessId','canonicalGrade','eventAtMs',
        'firstSeenAtMs','firstSeenPrice','sourceKnownAtMs','behaviorConfirmedAtMs','confirmationPrice',
        'deliveryAckAtMs','deliveryReferencePrice','behavior','behaviorStage','direction','currentPriceValidation',
        'expiresAtMs','pressure','structure','opportunity','confluence','invalidation','timeline','evaluationSummary',
        'receiptOutcomes','messageUpdate','missingReasons'}
    if not required<=c.keys():return False
    if any(not isinstance(c[k],str) or not 0<len(c[k])<=512 for k in
            ('caseId','sourceEventId','executionProcessId','behavior','behaviorStage','currentPriceValidation')):return False
    if c['direction'] not in {'bullish','bearish','unknown'}:return False
    if any(type(c[k]) is not int or c[k]<=0 for k in ('eventAtMs','firstSeenAtMs','sourceKnownAtMs','expiresAtMs')):return False
    if any(c[k] is not None and type(c[k]) is not int for k in ('behaviorConfirmedAtMs','deliveryAckAtMs')):return False
    for k in ('firstSeenPrice','confirmationPrice','deliveryReferencePrice'):
        m=c[k]
        if (not isinstance(m,dict) or not {'status','value','unit','source','sourceAtMs','receivedAtMs','reasonCodes'}<=m.keys()
                or m['status'] not in {'available','unavailable','stale','conflicting','insufficient_samples'}
                or not isinstance(m['unit'],str) or not isinstance(m['source'],str) or not isinstance(m['reasonCodes'],list)
                or m['value'] is not None and not finite(m['value'])):return False
    if any(c[k] is not None and not isinstance(c[k],dict) for k in
            ('pressure','structure','opportunity','confluence','invalidation','evaluationSummary')):return False
    return (all(isinstance(c[k],list) for k in ('timeline','receiptOutcomes','missingReasons'))
        and isinstance(c['messageUpdate'],dict))


def hypothesis_schema(h: dict, window_ms: int) -> bool:
    if not isinstance(h,dict) or not all(isinstance(h.get(k),str) for k in
            ('id','side','sourceState','priceState','quantityBasis','priceBasis','returnConvention')):return False
    if (h.get('sourceState') not in {'established','not_established','missing','invalidated','expired'}
            or h.get('side') not in set(SIDES)|{'unknown'}
            or any(not bounded_codes(h.get(k)) for k in ('support','conflicts','missing','alternatives'))
            or not {'persistence','passive','alignedResponseBps'}<=h.keys()):
        return False
    if h.get('priceState')=='unknown':
        if (h.get('alignedResponseBps') is not None or h.get('priceBasis')!='unknown' or h.get('returnConvention')!='unknown'):
            return False
    elif (h.get('priceState') not in {'same_direction','weak_or_opposing'} or h.get('priceBasis')!='binance_perp_last'
            or h.get('returnConvention')!='simple_bps' or not finite(h.get('alignedResponseBps'))
            or (h['alignedResponseBps']>0)!=(h['priceState']=='same_direction')):
        return False
    if h['id']=='H1':
        if h.get('quantityBasis') not in {'q','unknown'} or h['passive'] is not None:
            return False
        r=h['persistence']
        if h['sourceState']=='established' and not isinstance(r,dict):
            return False
        if r is not None and (not isinstance(r,dict) or not all(type(r.get(k)) is int for k in ('observedBins','expectedBins'))
                or r['expectedBins']!={60000:6,300000:5,900000:15,3600000:60}.get(window_ms)
                or not 0<r['observedBins']<=r['expectedBins']
                or not all(finite(r.get(k)) and 0<=r[k]<=1 for k in ('alignedBinFraction','netParticipation'))):
            return False
    else:
        if h.get('quantityBasis') not in {'nq','unknown'} or h['persistence'] is not None:
            return False
        r=h['passive']
        if h['sourceState']=='established' and (not isinstance(r,dict) or h.get('quantityBasis')!='nq'):
            return False
        if r is not None:
            if (not isinstance(r,dict) or r.get('quantityBasis')!='nq'
                    or not all(finite(r.get(k)) and r[k]>=0 for k in ('matchedNormalNotionalUsd','replenishedNormalNotionalUsd'))
                    or r['matchedNormalNotionalUsd']<=0
                    or h['sourceState']=='established' and r['replenishedNormalNotionalUsd']<=0
                    or type(r.get('independentBins')) is not int or r['independentBins']<1
                    or not finite(r.get('activityCoverage')) or not 0<=r['activityCoverage']<=1):
                return False
            trio=[r.get(k) for k in ('pairedSideNormalNotionalUsd','pairedTotalNormalNotionalUsd','coveredDurationMs')]
            if any(v is not None for v in trio) and (not all(finite(v) and v>=0 for v in trio)
                    or trio[0]>trio[1] or type(trio[2]) is not int):
                return False
            paired=any(v is not None for v in trio)
            # Intrinsic consistency of retained facts, not a new qualification
            # threshold. Discovery v3 uses the original 1e-6/1e-9 tolerances;
            # visible v2 has no paired duration and keeps its exact refill cap.
            if r['replenishedNormalNotionalUsd']>r['matchedNormalNotionalUsd']+(1e-6 if paired else 0.):
                return False
            if paired and (trio[1]<=0 or r['matchedNormalNotionalUsd']>trio[0]+1e-6
                    or not 0<trio[2]<=window_ms
                    or abs(trio[2]/window_ms-r['activityCoverage'])>1e-9):
                return False
    return True


def response_metric_valid(m: Any, cutoff: int) -> bool:
    return (isinstance(m,dict) and m.get('status')=='available' and finite(m.get('value'))
        and m.get('unit')=='bps' and m.get('source')=='binance_perp_last_price_basis_not_mid'
        and all(type(m.get(k)) is int for k in ('sourceAtMs','receivedAtMs'))
        and 0<m['sourceAtMs']<=m['receivedAtMs']<=cutoff)


def response_path_valid(path: dict, e: dict) -> bool:
    """Validate the retained Rust metric_at contract, not a new price detector."""
    cutoff=e['evidenceCutoffMs'];start=e['windowStartMs'];end=e['windowEndMs'];width=end-start
    m=path.get('responseBps');a=path.get('start');b=path.get('end')
    if (not response_metric_valid(m,cutoff) or not isinstance(a,dict) or not isinstance(b,dict)
            or path.get('venue')!='binance' or path.get('market')!='perp' or path.get('basis')!='last_executed_trade_price'
            or path.get('windowStartAtMs')!=start or path.get('windowEndAtMs')!=end or not 0<width<=3600000
            or path.get('returnConvention') not in (None,'simple_bps')
            or path.get('priceEligibility') not in (None,'validated_aggtrade_including_zero_normal_quantity')
            or not all(type(path.get(k)) is int for k in ('expectedNativeSlots','observedNativeSlots','maxNativeGapMs'))
            or path['expectedNativeSlots']!=(width+2499)//2500 or not 0<=path['observedNativeSlots']<=path['expectedNativeSlots']
            or not finite(path.get('nativeSlotCoverage')) or not .95<=path['nativeSlotCoverage']<=1
            or abs(path['nativeSlotCoverage']-path['observedNativeSlots']/path['expectedNativeSlots'])>=1e-9
            or not 0<=path['maxNativeGapMs']<=10000):return False
    for point,boundary in ((a,start),(b,end)):
        names=('transactionAtMs','eventAtMs','receivedAtMs','observedAtMs','sampleCommitWitnessAtMs','activationFenceMs','boundaryDistanceMs')
        if not all(type(point.get(k)) is int for k in names) or not finite(point.get('price')) or point['price']<=0:return False
        t,event,rx,observed,witness,fence,distance=(point[k] for k in names)
        if (not 0<t<=rx or not 0<event<=rx or rx-t>5000 or rx-event>5000 or not 0<=observed-rx<=5000
                or witness<observed or not witness<fence<=cutoff or fence%5000
                or distance!=abs(t-boundary) or distance>5000):return False
    value=(b['price']/a['price']-1)*10000
    return (a['transactionAtMs']<b['transactionAtMs'] and m['sourceAtMs']==b['transactionAtMs']
        and m['receivedAtMs']>=max(a['activationFenceMs'],b['activationFenceMs'])
        and math.isfinite(value) and abs(m['value']-value)<1e-8)


def response_integrity_reason(c: dict, e: dict, h: dict) -> str | None:
    """Only exact retained source witnesses may contradict the frozen summary.

    Missing/unrelated/unavailable context never fills or withdraws a summary.
    A matching available witness cannot be corrupted to evade the comparison.
    """
    con=c.get('confluence');sources=con.get('sources') if isinstance(con,dict) else None
    if not isinstance(sources,list):return None
    for source in sources:
        if (not isinstance(source,dict) or source.get('status')!='available' or source.get('venue')!='binance'
                or source.get('market')!='perp' or source.get('windowStartAtMs')!=e['windowStartMs']
                or source.get('windowEndAtMs')!=e['windowEndMs'] or source.get('sourceAtMs')!=e['windowEndMs']
                or source.get('knownAtMs')!=e['sourceKnownAtMs']):continue
        outer=source.get('priceResponseBps');path=source.get('pricePath');cutoff=e['evidenceCutoffMs']
        outer_available=isinstance(outer,dict) and outer.get('status')=='available'
        if path is None:
            if not outer_available:continue
            if not response_metric_valid(outer,cutoff) or outer['sourceAtMs']!=e['windowEndMs']:
                return 'matched_response_contract_invalid'
            metric=outer
        else:
            metric=path.get('responseBps') if isinstance(path,dict) else None
            if not isinstance(metric,dict) or metric.get('status')!='available':
                if outer_available:return 'matched_response_contract_invalid'
                continue
            if not response_path_valid(path,e):return 'matched_response_contract_invalid'
            if outer_available and (not response_metric_valid(outer,cutoff)
                    or any(outer[k]!=metric[k] for k in ('unit','source','sourceAtMs','receivedAtMs'))
                    or abs(outer['value']-metric['value'])>=1e-8):return 'matched_response_witness_conflict'
        sign=1 if SIDES[h['side']]=='bullish' else -1
        if h['alignedResponseBps'] is not None and abs(sign*metric['value']-h['alignedResponseBps'])>=1e-8:
            return 'matched_response_summary_conflict'
    return None


def component_facts(c: Any, reason: str, direction: str) -> dict:
    """Project only already-validated frozen evidence, keeping the original side."""
    result={};common=reason in {'label_available','direction_or_source_state_mismatch'}
    e=c.get('behaviorExplanation',{}) if isinstance(c,dict) else {}
    if not isinstance(e,dict):e={}
    quality=common and all(e.get(k) is True for k in ('sourceQuality','sourceAdmitted','sourcePriceAccepted'))
    hypotheses=e['hypotheses'] if common else []
    for ident,component,summary,basis,sides in [('H1','persistence','persistence','q',{'active_buy','active_sell'}),
            ('H2','paired_refill','passive','nq',{'passive_bid','passive_ask'})]:
        h=next((h for h in hypotheses if h.get('id')==ident),{})
        side=h.get('side');side_ok=side in sides and SIDES[side]==direction
        reasons=[]
        if not common:reasons.append('common_proof_rejected:'+reason)
        elif not quality:reasons.append('common_source_quality_or_admission_unproven')
        if not side_ok:reasons.append('frozen_side_incompatible')
        response_problem=response_integrity_reason(c,e,h) if quality and side_ok else None
        if response_problem:reasons.append(response_problem)
        evidence={name:None for name in ablation_contract()['components']}
        if quality and side_ok and not response_problem:
            if h.get('sourceState')=='established' and e.get('sourceQualified') is True and h.get('quantityBasis')==basis and isinstance(h.get(summary),dict):
                evidence[component]=True
            else:reasons.append(component+'_not_originally_qualified_or_retained')
            evidence['same_window_response']={'same_direction':True,'weak_or_opposing':False}.get(h.get('priceState'))
            if evidence['same_window_response'] is None:reasons.append('same_window_response_unknown')
        result[ident]=dict(commonProven=quality and side_ok and not response_problem,evidence=evidence,reasons=reasons,
            side=side if common and side in sides else None,sourceState=h.get('sourceState') if common else None,
            quantityBasis=h.get('quantityBasis') if common else None,
            stage=c.get('behaviorStage','unknown') if common else 'unknown')
    return result


def snowflake(x: Any) -> bool:
    return isinstance(x,str) and x.isascii() and x.isdigit() and 1<=len(x)<=20 and not x.startswith('0') and int(x)<2**64


def safe_id(x: Any, n: int) -> bool:
    return isinstance(x,str) and 0<len(x)<=n and all(c.isascii() and (c.isalnum() or c in '-_:.') for c in x)


def receipt_labels(row: dict, anchor: dict | None, context_sql: dict | None, duplicate: bool) -> tuple[dict,str]:
    if anchor is None:
        return {},'missing_cwm_anchor'
    if duplicate:
        return {},'message_identity_ambiguous'
    if context_sql is None:
        return {},'missing_original_context'
    a=strict_json(context_sql['payload_json'],65536);c=a.get('contextAtDelivery')
    if any(a.get(k)!=context_sql.get(col) for k,col in [('platform','platform'),('messageId','message_id'),
        ('caseId','case_id'),('sourceEventId','source_event_id'),('ruleVersion','rule_version'),('deliveryAckAtMs','delivery_ack_at_ms')]):
        return {},'context_sql_identity_mismatch'
    if not isinstance(c,dict):
        return {},'missing_original_context'
    if (a.get('gradeProcessId')!=row['processId'] or c.get('gradeProcessId')!=row['processId']
            or a.get('sourceEventId')!=anchor.get('source_event_id') or c.get('sourceEventId')!=anchor.get('source_event_id')
            or a.get('sourceEventAtMs')!=row.get('sourceAtMs') or c.get('eventAtMs')!=row.get('sourceAtMs')
            or a.get('caseId')!=a.get('executionProcessId') or a.get('caseId')!=c.get('caseId')
            or c.get('caseId')!=c.get('executionProcessId')):
        return {},'grade_execution_source_mismatch'
    if a.get('deliveryAckAtMs')!=row['anchorAtMs']:
        return {},'ack_clock_mismatch'
    times=[a.get(k) for k in ('sourceEventAtMs','contextAsOfMs','sendStartedAtMs','deliveryAckAtMs')]
    if (not all(type(v) is int for v in times+[c.get('sourceKnownAtMs'),c.get('expiresAtMs')])
            or not 0<times[0]<=c['sourceKnownAtMs']<=times[1]<=times[2]<=times[3]
            or times[2]-times[1]>=15000 or c['expiresAtMs']<=times[2]):
        return {},'receipt_clock_or_expiry_invalid'
    embeds=a.get('messageEmbeds'); ref=a.get('referencePrice',{})
    ref_ok=(isinstance(ref,dict) and ref.get('status')!='available' and ref.get('value') is None)
    if isinstance(ref,dict) and ref.get('status')=='available':
        ts=ref.get('sourceAtMs');received=ref.get('receivedAtMs')
        ref_ok=(finite(ref.get('value')) and ref['value']>0 and ref.get('unit')=='USD'
            and ref.get('source')==REFERENCE and type(ts) is int and type(received) is int
            and 0<ts<=received<=times[3] and times[3]-ts<=5000)
    if (a.get('platform')!='discord' or a.get('messageId')!=anchor.get('message_id')
            or not snowflake(a.get('messageId')) or not snowflake(a.get('channelId'))
            or not all(safe_id(a.get(k),n) for k,n in [('routeKey',128),('caseId',512),('sourceEventId',512)])
            or a.get('ruleVersion')!='trader_context_v1' or a.get('caseIdentityVersion')!=comparison.VERSION
            or a.get('associationStatus')!='context_attached_at_send'
            or not isinstance(a.get('stage'),str) or a.get('stage') not in {'waiting','confirmed','strengthened','reversed','invalidated','unassociated'}
            or not isinstance(a.get('direction'),str) or a.get('direction') not in {'bullish','bearish','unknown'}
            or not isinstance(a.get('directionBasis'),str) or not a['directionBasis']
            or not isinstance(embeds,list) or len(embeds)>10 or not all(isinstance(e,dict) for e in embeds) or not ref_ok):
        return {},'receipt_schema_invalid'
    if c.get('direction')!=row.get('direction'):
        return {},'direction_basis_mismatch'
    return labels(c,times[1],missing='missing_at_send')


def table_rows(bundles: list[dict], name: str) -> list[dict]:
    # Repeated bounded reads do not manufacture additional immutable records.
    found={}
    for b in bundles:
        for r in b.get('tables',{}).get(name,[]):
            found.setdefault(digest(r),r)
    return list(found.values())


def delivered_rows(bundles: list[dict], p: dict, asof: int) -> tuple[list,dict,Counter]:
    anchors=defaultdict(list);contexts=defaultdict(list);messages=defaultdict(set)
    for a in table_rows(bundles,'contract_behavior_anchors'):
        anchors[(a.get('process_id'),a.get('phase'),a.get('behavior_version'))].append(a)
        if a.get('phase')=='delivered':
            messages[a.get('message_id')].add((a.get('process_id'),a.get('source_event_id'),a.get('anchor_at_ms')))
    for c in table_rows(bundles,'contract_trader_context_anchors'):
        contexts[(c.get('platform'),c.get('message_id'))].append(c)
    values=[]; associations={};audit=Counter()
    raw_outcomes=table_rows(bundles,'contract_behavior_phase_outcomes')
    for sql in raw_outcomes:
        check_deadline(p.get('_deadline'))
        o=strict_json(sql['payload_json'],65536)
        phase=sql.get('phase');version=sql.get('behavior_version')
        if sql.get('horizon_sec') in {60,300}:
            continue
        if (sql.get('evaluation_version')!=p['evaluationVersion'] or sql.get('horizon_sec')!=900
                or version not in {p['signalVersion'],p['controlVersion']}):
            audit['incompatible_sql_contract']+=1;continue
        # Anchor rows own selection identity even when payload cannot be trusted.
        checks={'processId':'process_id','phase':'phase','behaviorVersion':'behavior_version',
            'evaluationVersion':'evaluation_version','horizonSec':'horizon_sec','anchorAtMs':'anchor_at_ms','status':'status'}
        invalid=any(o.get(k)!=sql.get(col) for k,col in checks.items())
        aa=anchors.get((sql['process_id'],phase,version),[]); a=aa[0] if len(aa)==1 else None
        if a is None:
            invalid=True
        else:
            invalid|=any(o.get(k)!=a.get(col) for k,col in [('anchorAtMs','anchor_at_ms'),('sourceAtMs','source_at_ms'),
                ('behavior','behavior'),('direction','direction'),('referencePrice','reference_price'),('referenceSourceTsMs','reference_source_ts_ms')])
            invalid|=o.get('features')!=strict_json(a['features_json'],65536)
        for k,col in checks.items():
            o[k]=sql[col]
        if not comparison.eligible(o,version,p['evaluationVersion']):
            audit['incompatible_outcome_contract']+=1;continue
        outcome_clock=o.get('evaluatedAtMs')
        if o['anchorAtMs']<=asof<o['anchorAtMs']+HORIZON:
            o=dict(o,status='pending')
        elif o['status']!='pending' and (type(outcome_clock) is not int or not o['anchorAtMs']+HORIZON<=outcome_clock<=asof):
            invalid=True
        reason='outcome_or_anchor_identity_invalid' if invalid else 'not_signal'
        if invalid:
            o=dict(o,status='unknown')
        label={}
        if phase=='delivered' and version==p['signalVersion']:
            cc=contexts.get(('discord',a.get('message_id') if a else None),[])
            if not invalid:
                label,reason=receipt_labels(o,a,cc[0] if len(cc)==1 else None,
                    bool(a and (len(messages[a.get('message_id')])!=1 or len(cc)>1)))
            associations[key(o)]=(label,reason)
            audit[reason]+=1
            context=strict_json(cc[0]['payload_json'],65536).get('contextAtDelivery') if len(cc)==1 else None
            o['_componentFacts']=component_facts(context,reason,o.get('direction'))
        values.append(o)
    shorts=defaultdict(list)
    for sql in raw_outcomes:
        if sql['horizon_sec'] in {60,300}:
            shorts[(sql['process_id'],sql['phase'],sql['behavior_version'],sql['evaluation_version'],sql['anchor_at_ms'],sql['horizon_sec'])].append(sql)
    for o in values:
        check_deadline(p.get('_deadline'))
        o['secondaryHorizons']={}
        for horizon in (60,300):
            found=shorts[(o['processId'],o['phase'],o['behaviorVersion'],o['evaluationVersion'],o['anchorAtMs'],horizon)]
            if len(found)!=1:
                continue
            sql=found[0];q=strict_json(sql['payload_json'],65536)
            same=all(q.get(k)==o.get(k) for k in ('processId','phase','behaviorVersion','evaluationVersion',
                'anchorAtMs','sourceAtMs','direction','referenceSource','quoteCurrency','referencePrice','referenceSourceTsMs','features'))
            same &= q.get('horizonSec')==horizon and q.get('status')==sql['status']
            end=o['anchorAtMs']+horizon*1000
            if asof<end:
                q=dict(q,status='pending')
            elif not same or q.get('status')!='pending' and (type(q.get('evaluatedAtMs')) is not int or not end<=q['evaluatedAtMs']<=asof):
                q=dict(q,status='unknown')
            o['secondaryHorizons'][str(horizon)]=q
    return values,associations,audit


def normalized_prices(bundles: list[dict], mode: str) -> list[dict]:
    result=[]
    for frame in bundles:
        read=frame['readCompletedAtMs']
        for r in frame.get('tables',{}).get('tof_alert_price_observations',[]):
            result.append(dict(source=r.get('reference_source'),sourceAtMs=r.get('source_ts_ms'),
                receivedAtMs=r.get('received_at_ms'),price=r.get('price'),readCompletedAtMs=read))
    return result


def recompute_path(at: int, direction: str, prices: list[dict], asof: int, mode: str,
                   horizon: int = 900, deadline: float | None = None) -> dict[str,Any]:
    """Independent sampled source/receipt-horizon evaluator, not signed relabeling.

    B endpoints use source+received<=endpoint. C additionally requires reference
    first-read<=anchor; future observations may be exported later, with the read
    delay retained. Such paths measure source/receipt-time sampled movement,
    never claim the database or exporter knew the future at the source clock.
    """
    end=at+horizon*1000
    out=dict(evaluationVersion=EVALUATION+'_'+mode,horizonSec=horizon,anchorAtMs=at,
        referenceSource=REFERENCE,quoteCurrency='mixed_usd_usdt',direction=direction,
        status='pending' if asof<end else 'unknown',reasonCodes=[],evaluatedAtMs=asof,
        coverage=0.,maxGapMs=None,oneSided500=None,directionalApplicable=False,
        signedReturnBps=None,directionalMfe=None,directionalMae=None,observedFirstTouch=None,
        observedFirstTouchAfterMs=None,referencePrice=None,referenceSourceTsMs=None,
        maxExportReadDelayMs=None,exportReadDelayStatus='not_evaluated')
    unique={};conflict=False
    for i,r in enumerate(prices):
        if i%1000==0:
            check_deadline(deadline)
        t,k,price=r.get('sourceAtMs'),r.get('receivedAtMs'),r.get('price')
        if (r.get('source')!=REFERENCE or type(t) is not int or type(k) is not int
                or not at-10000<=t<=end or not t<=k<=min(end,asof) or not finite(price) or price<=0):
            continue
        old=unique.get(t)
        if old and old['price']!=price:
            conflict=True
        if old is None or (r.get('readCompletedAtMs',asof),k)<(old.get('readCompletedAtMs',asof),old['receivedAtMs']):
            unique[t]=r
    if conflict:
        out['reasonCodes'].append('conflicting_price_timestamp');out['status']='unknown';return out
    refs=[r for t,r in unique.items() if t<=at and r['receivedAtMs']<=at
        and (mode!='C' or type(r.get('readCompletedAtMs')) is int and r['readCompletedAtMs']<=at)]
    if not refs:
        out['reasonCodes'].append('reference_not_frozen_at_anchor');return out
    ref=max(refs,key=lambda r:r['sourceAtMs']);p0=ref['price']
    out.update(referencePrice=p0,referenceSourceTsMs=ref['sourceAtMs'])
    future=sorted((r for t,r in unique.items() if at<t<=end),key=lambda r:r['sourceAtMs'])
    if asof<end:
        return out
    slots={(r['receivedAtMs']-at-1)//2500 for r in future if at<r['receivedAtMs']<=end}
    gaps=[b-a for a,b in zip([at]+[r['sourceAtMs'] for r in future],[r['sourceAtMs'] for r in future]+[end])]
    out.update(coverage=len(slots)/(horizon*1000/2500),maxGapMs=max(gaps))
    if out['coverage']<.95 or out['maxGapMs']>30000 or not future or end-future[-1]['sourceAtMs']>10000:
        out['reasonCodes'].append('sampled_path_coverage_gap');return out
    endpoint=future[-1]['price'];up=max(0.,max(r['price']-p0 for r in future));down=max(0.,max(p0-r['price'] for r in future))
    touch=next((r for r in future if abs(r['price']-p0)>=500),None)
    out.update(status='complete',oneSided500=up>=500 or down>=500,
        observedFirstTouch=('up' if touch['price']>p0 else 'down') if touch else 'none',
        observedFirstTouchAfterMs=touch['sourceAtMs']-at if touch else None)
    read_deltas=[r['readCompletedAtMs']-r['receivedAtMs'] for r in future if type(r.get('readCompletedAtMs')) is int]
    if len(read_deltas)!=len(future):
        out['exportReadDelayStatus']='read_completion_unavailable'
    elif any(delta<0 for delta in read_deltas):
        out['exportReadDelayStatus']='clock_domains_not_comparable'
        out['reasonCodes'].append('export_read_before_source_received_clock_domains_not_comparable')
    else:
        out.update(maxExportReadDelayMs=max(read_deltas),exportReadDelayStatus='observed_nonnegative')
    if direction in {'bullish','bearish'}:
        sign=1 if direction=='bullish' else -1
        out.update(directionalApplicable=True,signedReturnBps=sign*(endpoint/p0-1)*10000,
            directionalMfe=up if sign==1 else down,directionalMae=down if sign==1 else up)
    return out


def source_coverage(c: dict, cutoff: int) -> tuple[str,...] | None:
    con=c.get('confluence');sources=con.get('sources',[]) if isinstance(con,dict) else []
    valid=[]
    for s in sources if isinstance(sources,list) else []:
        if not isinstance(s,dict):continue
        t=[s.get(k) for k in ('windowStartAtMs','windowEndAtMs','sourceAtMs','knownAtMs')]
        if (s.get('status')=='available' and all(type(v) is int for v in t) and 0<t[0]<t[1]==t[2]<=t[3]<=cutoff
                and finite(s.get('activityCoverage')) and .95<=s['activityCoverage']<=1
                and isinstance(s.get('venue'),str) and s.get('venue') in {'binance','okx','bybit'} and s.get('market')=='perp'):
            valid.append(s['venue']+':perp')
    return tuple(sorted(set(valid))) or None


def baseline_facts(r: dict, anchor: int) -> dict | None:
    b=strict_json(r['payload_json'],65536);f=b.get('flow');a=b.get('start');z=b.get('end')
    if not all(isinstance(v,dict) for v in (f,a,z)):
        return None
    t=[f.get(k) for k in ('start_ms','end_ms','known_at_ms')]
    venues=f.get('venue');parts=venues.split('+') if isinstance(venues,str) else []
    if (not all(type(v) is int for v in t) or not 0<t[0]<t[1]<=t[2]<=anchor or t[1]-t[0]!=60000
            or t[1]%60000!=0 or t[2]-t[1]<5000
            or r.get('window_ms')!=60000 or r.get('end_ms')!=t[1] or r.get('known_at_ms')!=t[2]
            or f.get('source')!=r.get('source') or f.get('source')!=str(venues)+'_perp_execution'
            or f.get('market')!='perp' or not 1<=len(parts)<=3 or len(set(parts))!=len(parts)
            or any(v not in {'binance','okx','bybit'} for v in parts)
            or not finite(f.get('coverage')) or not .95<=f['coverage']<=1):
        return None
    for price in (a,z):
        if (price.get('source')!=REFERENCE or not all(type(price.get(k)) is int for k in ('source_at_ms','received_at_ms'))
                or not 0<price['source_at_ms']<=price['received_at_ms']<=anchor
                or not finite(price.get('price')) or price['price']<=0):
            return None
    if any(not 0<=boundary-price['source_at_ms']<=5000 or price['received_at_ms']>boundary
            for boundary,price in ((t[0],a),(t[1],z))):
        return None
    if not all(finite(f.get(k)) and f[k]>=0 for k in ('buy_btc','sell_btc','buy_usd','sell_usd')):
        return None
    volume=f['buy_btc']+f['sell_btc'];move=(z['price']/a['price']-1)*10000
    return dict(features=dict(volumeBtc=volume,precedingMoveBps=move,lookbackSec=60,asOfMs=t[1]),
        direction='bullish' if move>0 else 'bearish' if move<0 else 'unknown',
        sourceCoverage=tuple(sorted(v+':perp' for v in parts)),flowEndMs=t[1],flow=f,
        isPrimary=volume>=500 and abs(move)>=5 and (f['buy_btc']-f['sell_btc'])*move>0)


def observed_rows(bundles: list[dict], p: dict, asof: int, mode: str) -> tuple[list,dict,Counter]:
    values=[];associations={};audit=Counter();seen=set();prices=normalized_prices(bundles,mode);baselines=[]
    # C deduplicates each actual case/flow version at its FIRST completed read.
    for frame in sorted(bundles,key=lambda b:b['readCompletedAtMs']):
        for r in frame.get('tables',{}).get('contract_trader_context_pressure_windows',[]):
            check_deadline(p.get('_deadline'))
            identity=('control',r['source'],r['window_ms'],r['end_ms'])
            if identity in seen:
                continue
            seen.add(identity);at=r['known_at_ms'] if mode=='B' else frame['readCompletedAtMs']
            facts=baseline_facts(r,at)
            if facts is None:
                audit['invalid_baseline_identity_or_clock']+=1;continue
            baselines.append((r,at,facts))
            if not facts['isPrimary']:
                audit['baseline_primary_predicate_not_met']+=1;continue
            o=recompute_path(at,facts['direction'],prices,asof,mode,deadline=p.get('_deadline'))
            o.update(processId='control:'+digest(identity),phase='control',behaviorVersion='frozen_baseline_v1',
                behavior=PRIMARY,features=facts['features'],sourceCoverage=facts['sourceCoverage'],stage='control',
                secondaryHorizons={str(h):recompute_path(at,facts['direction'],prices,asof,mode,h,
                    deadline=p.get('_deadline')) for h in (60,300)})
            values.append(o)
    table='contract_trader_context_snapshots' if mode=='B' else 'contract_trader_context_current'
    for frame in sorted(bundles,key=lambda b:b['readCompletedAtMs']):
        for r in frame.get('tables',{}).get(table,[]):
            check_deadline(p.get('_deadline'))
            identity=('signal',r.get('case_id'),r.get('observed_at_ms'),r.get('payload_json'))
            if identity in seen:
                continue
            seen.add(identity);at=r['observed_at_ms'] if mode=='B' else frame['readCompletedAtMs']
            c=strict_json(r['payload_json'],65536);malformed_types=not case_member_types_valid(c)
            if not isinstance(c,dict):c={}
            e=c.get('behaviorExplanation');cut=e.get('evidenceCutoffMs') if isinstance(e,dict) else None
            label,reason=labels(c,at,research_side=True)
            if (c.get('caseId')!=r.get('case_id') or c.get('executionProcessId')!=r.get('case_id')
                    or mode=='B' and c.get('sourceEventId')!=r.get('source_event_id')):
                label={};reason='case_sql_identity_mismatch'
            if mode=='C' and (type(r.get('evidence_cutoff_ms')) is not int or cut is not None and cut!=r['evidence_cutoff_ms']):
                label={};reason='case_cutoff_identity_mismatch'
            cutoff=cut if type(cut) is int else r.get('evidence_cutoff_ms',at)
            coverage=source_coverage(c,cutoff)
            # Only original same-source/same-window preanchor 60s baseline can
            # supply matching features; never infer them from the future path.
            same=[f for br,ba,f in baselines if ba<=at and f['sourceCoverage']==coverage
                and isinstance(e,dict) and f['flowEndMs']==e.get('windowEndMs')]
            features=same[0]['features'] if len(same)==1 else None
            directions={SIDES[h['side']] for h in label.values()}
            product_direction=c.get('direction','unknown')
            if malformed_types or product_direction not in ('bullish','bearish','unknown'):product_direction='unknown'
            direction=next(iter(directions)) if len(directions)==1 else product_direction
            if len(directions)>1:
                label={};reason='conflicting_frozen_research_sides'
            o=recompute_path(at,direction,prices,asof,mode,deadline=p.get('_deadline'))
            o.update(processId=str(r.get('case_id')) if malformed_types else c.get('caseId',str(r.get('case_id'))),phase='observed',behaviorVersion=EXPLANATION,
                behavior='frozen_explanation',features=features,sourceCoverage=coverage,stage='unknown' if malformed_types else c.get('behaviorStage','unknown'),
                productDirection=product_direction,directionBasis='predeclared_frozen_research_side_not_product_direction',
                sourceObservedAtMs=r.get('observed_at_ms'), explanationCutoffMs=cut,
                secondaryHorizons={str(h):recompute_path(at,direction,prices,asof,mode,h,deadline=p.get('_deadline')) for h in (60,300)})
            if malformed_types:
                for value in [o,*o['secondaryHorizons'].values()]:
                    value['status']='unknown';value['reasonCodes'].append('invalid_JSON_enum_type')
            associations[key(o)]=(label,reason);audit[reason]+=1;values.append(o)
            o['_componentFacts']=component_facts(c,reason,direction)
    return values,associations,audit


def primary_value(row: dict) -> int | None:
    if not comparison.directional(row):
        return None
    touch=row.get('observedFirstTouch')
    if touch in {'up','down'}:
        delay=row.get('observedFirstTouchAfterMs')
        if type(delay) is not int or not 0<delay<=HORIZON:
            return None
        return int(touch=={'bullish':'up','bearish':'down'}[row['direction']])
    if touch in {None,'none'} and row.get('oneSided500') is False and row['directionalMfe']<500 and row['directionalMae']<500:
        return 0
    return None


def holm(values: list[float | None]) -> list[float | None]:
    if len(values)!=2:
        raise ValueError('fixed_H1_H2_family_required')
    result=[None,None];last=0.
    for rank,(i,p) in enumerate(sorted(enumerate(values),key=lambda v:1. if v[1] is None else v[1])):
        if p is None:
            continue
        if not finite(p) or not 0<=p<=1:
            raise ValueError('invalid_p_value')
        last=max(last,min(1.,p*(2-rank)));result[i]=last
    return result


def pair_statistics(pairs: list[tuple[dict,dict]], p: dict) -> dict[str,Any]:
    check_deadline(p.get('_deadline'))
    days=defaultdict(list);success_s=success_c=unknown_s=unknown_c=0;evaluable=0
    for s,c in pairs:
        a,b=primary_value(s),primary_value(c)
        success_s+=a==1;success_c+=b==1;unknown_s+=a is None;unknown_c+=b is None
        if a is not None and b is not None:
            days[s['anchorAtMs']//DAY].append(a-b);evaluable+=1
    effects=[fmean(v) for _,v in sorted(days.items())];n=len(pairs);interval=None;simultaneous=None;pv=None
    point=fmean(effects) if effects else None
    if len(effects)>=p['minimumIndependentDays']:
        rng=random.Random(p['bootstrapSeed']);draws=sorted(fmean(rng.choices(effects,k=len(effects))) for _ in range(p['bootstrapSamples']))
        quantile=lambda q:draws[min(len(draws)-1,int(q*len(draws)))]
        interval=[quantile(.025),quantile(.975)]
        simultaneous=[quantile(.0125),quantile(.9875)]
        observed=abs(point)
        if len(effects)<=16:
            total=2**len(effects);hits=0
            for mask in range(total):
                if mask%1000==0:
                    check_deadline(p.get('_deadline'))
                v=fmean(x if mask&(1<<i) else -x for i,x in enumerate(effects))
                hits+=abs(v)>=observed-1e-15
            pv=hits/total
        else:
            rng=random.Random(p['bootstrapSeed']);hits=0
            for _ in range(p['bootstrapSamples']):
                hits+=abs(fmean(x*rng.choice((-1,1)) for x in effects))>=observed-1e-15
            pv=(hits+1)/(p['bootstrapSamples']+1)
    return dict(matchedPairs=n,evaluablePairs=evaluable,signalKnownSuccess=success_s,controlKnownSuccess=success_c,
        signalUnknown=unknown_s,controlUnknown=unknown_c,
        worstCaseAllMatchedPairDifference=[(success_s-success_c-unknown_c)/n,(success_s+unknown_s-success_c)/n] if n else None,
        worstBoundsEstimand='all_matched_pair_population_pair_weighted',
        conditional_on_evaluable_pairs=dict(meanUtcDayDifference=point,utcDays=len(effects),
            pairWeightedDifference=fmean(x for v in days.values() for x in v) if evaluable else None,
            unadjustedDayBootstrap95=interval),
        bonferroniSimultaneousFamily95=simultaneous,randomizationP=pv,
        statisticalStatus='conditional_observational_only' if pv is not None else 'insufficient_independent_days',
        signalStates=dict(Counter(s['status'] for s,_ in pairs)),controlStates=dict(Counter(c['status'] for _,c in pairs)),
        signalFirstTouchStates=dict(Counter(str(s.get('observedFirstTouch')) for s,_ in pairs)),
        controlFirstTouchStates=dict(Counter(str(c.get('observedFirstTouch')) for _,c in pairs)))


def secondary_metrics(pairs: list[tuple[dict,dict]]) -> dict:
    result={}
    for metric in ('signedReturnBps','directionalMfe','directionalMae'):
        differences=[s[metric]-c[metric] for s,c in pairs if comparison.directional(s) and comparison.directional(c)]
        result[metric]=dict(evaluablePairs=len(differences),meanPairDifference=fmean(differences) if differences else None)
    return result


def future_summary(rows: list[dict]) -> dict:
    summaries={}
    for horizon in ('60','300','900'):
        outcomes=[r if horizon=='900' else r.get('secondaryHorizons',{}).get(horizon,
            dict(status='unknown',direction='unknown')) for r in rows]
        evaluable=[r for r in outcomes if primary_value(r) is not None]
        directional=[r for r in outcomes if comparison.directional(r)]
        summaries[horizon]=dict(raw=len(rows),states=dict(Counter(r['status'] for r in outcomes)),
            evaluable=len(evaluable),unknown=len(rows)-len(evaluable),successes=sum(primary_value(r)==1 for r in evaluable),
            meanSignedReturnBps=fmean(r['signedReturnBps'] for r in directional) if directional else None,
            meanMfeUsd=fmean(r['directionalMfe'] for r in directional) if directional else None,
            meanMaeUsd=fmean(r['directionalMae'] for r in directional) if directional else None)
    return summaries


def stage_material(values: list[dict], frozen: dict, p: dict, associations: dict) -> tuple[list, list]:
    """Descriptive original-anchor stage paths; no new selection or controls."""
    rows=frozen['rawSignals'];selected={key(r) for r in frozen['selected']};stages=[];processes=defaultdict(list)
    for r in rows:processes[(r['processId'],r['behaviorVersion'],r['evaluationVersion'])].append(r)
    for stage in sorted({r.get('stage','delivered') for r in rows}):
        raw=[r for r in rows if r.get('stage','delivered')==stage]
        chosen=[r for r in raw if key(r) in selected];unselected=[r for r in raw if key(r) not in selected]
        pairs=[(s,c) for s,c in frozen['pairs'] if s.get('stage','delivered')==stage]
        stages.append(dict(stage=stage,raw=len(raw),selected=len(chosen),unselectedDescriptive=len(unselected),
            inheritedMatchedPairs=len(pairs),evaluablePairs=sum(primary_value(s) is not None and primary_value(c) is not None for s,c in pairs),
            unknownPairs=sum(primary_value(s) is None or primary_value(c) is None for s,c in pairs),
            futureOutcomes=future_summary(raw),selectedFutureOutcomes=future_summary(chosen),
            unselectedFutureOutcomes=future_summary(unselected),secondaryPaired=secondary_metrics(pairs),
            hypotheses={h:dict(rawLabelAvailable=sum(h in associations.get(key(r),({},''))[0] for r in raw),
                selected=sum(h in associations.get(key(r),({},''))[0] for r in chosen),
                inheritedMatchedPairs=sum(h in associations.get(key(s),({},''))[0] for s,c in pairs),
                futureOutcomes=future_summary([r for r in raw if h in associations.get(key(r),({},''))[0]])) for h in ('H1','H2')},
            interpretation='descriptive_original_anchor_only_no_new_budget_or_primary_test'))
    transitions=[]
    for identity,group in sorted(processes.items()):
        waiting=sorted((r for r in group if r.get('stage') in {'waiting','forming','candidate'}),key=lambda r:r['anchorAtMs'])
        confirmed=sorted((r for r in group if r.get('stage') in {'confirmed','strengthened'}),key=lambda r:r['anchorAtMs'])
        a=waiting[0] if waiting else None
        b=next((r for r in confirmed if a and r['anchorAtMs']>a['anchorAtMs']),None)
        prices_known=bool(a and b and finite(a.get('referencePrice')) and finite(b.get('referencePrice')))
        transitions.append(dict(processIdentity=digest(identity),observedStages=[r.get('stage') for r in sorted(group,key=lambda r:r['anchorAtMs'])],
            discoveryToConfirmationDelayMs=b['anchorAtMs']-a['anchorAtMs'] if a and b else None,
            observedPriceChangeUsd=b['referencePrice']-a['referencePrice'] if prices_known else None,
            observedSimplePriceChangeBps=(b['referencePrice']/a['referencePrice']-1)*10000 if prices_known else None,
            reason='observed_stage_transition' if a and b else 'missing_ordered_discovery_or_confirmation_stage',
            clockMeaning='first_retained_stage_anchor_difference_not_unobserved_transition_time',
            directionalOrProfitClaim=False))
    return stages,transitions


def freeze_allocation(values: list[dict], p: dict, mode: str) -> dict:
    """One process/overlap budget and causal source-qualified allocation per cohort.

    Reuse the old candidate eligibility/independence functions unchanged. Source
    and predeclared period are additional pool keys, never new budgets.
    """
    signals=[r for r in values if r['phase']==('delivered' if mode=='A' else 'observed')
        and (mode!='A' or r['behaviorVersion']==p['signalVersion'])
        and p['startMs']<=r['anchorAtMs']<p['endMs'] and r['anchorAtMs']<=p['_asof']]
    selected=comparison.independent(signals)
    controls=[r for r in values if r['phase']=='control' and (mode!='A' or r['behaviorVersion']==p['controlVersion'])
        and p['startMs']<=r['anchorAtMs'] and r['anchorAtMs']+HORIZON<=p['endMs']]
    exclusions=[r for r in values if r['phase']!='control']
    raw,candidates,_=comparison.select_pairs([],controls,exclusions,PRIMARY)
    def period(r):
        at=r['anchorAtMs']
        if at<p['splitMs'] and at+HORIZON<=p['splitMs']:return 'discovery'
        if p['splitMs']<=at and at+HORIZON<=p['endMs']:return 'confirmation'
        return None
    def pool_key(r):
        source='original_cwm_contract' if mode=='A' else r.get('sourceCoverage')
        match=comparison.stratum(r,True)
        return (r['evaluationVersion'],source,period(r),match) if source and match and period(r) else None
    pools=defaultdict(list)
    for r in candidates:
        k=pool_key(r)
        if k is not None:pools[k].append(r)
    pairs=[]
    for signal in selected:
        pool=pools.get(pool_key(signal),[])
        available=[i for i,r in enumerate(pool) if r['anchorAtMs']+HORIZON<=signal['anchorAtMs']]
        if available:
            i=max(available,key=lambda i:(pool[i]['anchorAtMs'],pool[i]['processId']))
            pairs.append((signal,pool.pop(i)))
    return dict(rawSignals=signals,selected=selected,rawControls=raw,candidates=candidates,pairs=pairs)


def analyze_stratum(values: list[dict], associations: dict, p: dict, mode: str, period: str, start: int, end: int,
                    frozen: dict) -> dict:
    all_signals=[r for r in values if r['phase']!='control']
    raw=[r for r in all_signals if r['phase']==('delivered' if mode=='A' else 'observed')
        and (mode!='A' or r['behaviorVersion']==p['signalVersion'])
        and start<=r['anchorAtMs'] and r['anchorAtMs']+HORIZON<=end and r['anchorAtMs']<=p['_asof']]
    raw_keys={key(r) for r in raw}
    selected=[r for r in frozen['selected'] if key(r) in raw_keys]
    controls=[r for r in values if r['phase']=='control' and start<=r['anchorAtMs'] and r['anchorAtMs']+HORIZON<=end]
    control_keys={key(r) for r in controls}
    raw_controls=[r for r in frozen['rawControls'] if key(r) in control_keys]
    candidates=[r for r in frozen['candidates'] if key(r) in control_keys]
    selected_keys={key(r) for r in selected}
    pairs=[(s,c) for s,c in frozen['pairs'] if key(s) in selected_keys]
    primary={}; reasons=Counter(associations.get(key(s),({},'association_unknown'))[1] for s in raw)
    for hypothesis in ('H1','H2'):
        eligible={key(s) for s in selected if hypothesis in associations.get(key(s),({},''))[0]}
        subset=[(s,c) for s,c in pairs if key(s) in eligible]
        stats=pair_statistics(subset,p)
        stats.update(labelAvailable=len(eligible),unmatchedSignals=len(eligible)-len(subset),
            equalBudgetScope='matched_independent_subset_only',familySize=2,
            sideCounts=dict(Counter(associations[key(s)][0][hypothesis]['side'] for s in selected if key(s) in eligible)),
            secondary=secondary_metrics(subset),
            secondaryHorizons={str(h):secondary_metrics([(s['secondaryHorizons'][str(h)],c['secondaryHorizons'][str(h)])
                for s,c in subset if str(h) in s.get('secondaryHorizons',{}) and str(h) in c.get('secondaryHorizons',{})])
                for h in (60,300)})
        primary[hypothesis]=stats
    adjusted=holm([primary[h]['randomizationP'] for h in ('H1','H2')])
    for h,pv in zip(('H1','H2'),adjusted):
        primary[h]['holmAdjustedP']=pv
    no_dir=sum(s.get('direction') not in {'bullish','bearish'} for s in selected)
    return dict(period=period,clockDomain={'A':'original_discord_ack','B':'producer_memory_domain','C':'exporter_read_completed'}[mode],
        evaluationVersion=p['evaluationVersion'] if mode=='A' else EVALUATION+'_'+mode,
        dbVisibleAtAnchor='unknown' if mode=='B' else 'original_receipt_adoption' if mode=='A' else 'reader_observed',
        delivered=mode=='A',referenceSource=REFERENCE,quoteCurrency='mixed_usd_usdt',horizonSec=900,
        sourceCoverageStatus='coverage_unproven',selectionUniverse={
            'A':'retained_original_CWM_delivery_ledger_with_exact_original_context_receipt',
            'B':'retained_immutable_case_transitions_and_60s_pressure_windows_only',
            'C':'actually_observed_current_projection_MAX_CASES20_and_60s_pressure_windows'}[mode],
        denominators=dict(rawSignals=len(raw),selectedSignals=len(selected),overlapRemoved=len(raw)-len(selected),
            rawControls=len(raw_controls),independentNoSignalControls=len(candidates),matchedPairs=len(pairs),
            unmatchedSignals=len(selected)-len(pairs),noDirection=no_dir,
            productNoDirection=sum(s.get('productDirection',s.get('direction')) not in {'bullish','bearish'} for s in selected),
            selectedStates=dict(Counter(s['status'] for s in selected))),
        associationReasons=dict(reasons),primaryComparisons=primary,
        pairAssignments=[dict(signalId=digest(key(s)),controlId=digest(key(c)),signalAnchorAtMs=s['anchorAtMs'],
            controlAnchorAtMs=c['anchorAtMs']) for s,c in pairs],
        counterexamples=[dict(identity=digest(key(s)),anchorAtMs=s['anchorAtMs'],reason=associations.get(key(s),({},'association_unknown'))[1],
            outcome=s['status'],firstTouch=s.get('observedFirstTouch')) for s in selected
            if not associations.get(key(s),({},''))[0] or primary_value(s)!=1])


def three_and(values: list[bool | None]) -> bool | None:
    if any(v is False for v in values):return False
    return None if any(v is None for v in values) else True


def component_ablation(frozen: dict, p: dict, mode: str) -> dict:
    """Describe fixed evidence deletions on ONE allocation and original outcomes.

    Membership is not a new alert, missing candidates are not reconstructed, and
    different selector subsets are never described as a causal effect estimate.
    """
    contract=ablation_contract();ids=contract['attempts'];selected={key(s) for s in frozen['selected']}
    controls={key(s):c for s,c in frozen['pairs']};groups=defaultdict(list);ledger=[]
    def denominators(raw,chosen):
        return dict(rawSignals=len(raw),selectedSignals=len(chosen),overlapRemoved=len(raw)-len(chosen),
            matchedPairs=sum(key(s) in controls for s in chosen),unmatchedSignals=sum(key(s) not in controls for s in chosen),
            noDirection=sum(s.get('direction') not in {'bullish','bearish'} for s in chosen),
            pending=sum(s['status']=='pending' for s in chosen),
            unknown=sum(s['status']!='pending' and primary_value(s) is None for s in chosen))
    def describe(chosen):
        paired=[(s,controls[key(s)]) for s in chosen if key(s) in controls]
        evaluated=[(s,c) for s,c in paired if primary_value(s) is not None and primary_value(c) is not None]
        days=defaultdict(list)
        for s,c in evaluated:days[s['anchorAtMs']//DAY].append(primary_value(s)-primary_value(c))
        return dict(selectedSignals=len(chosen),matchedPairs=len(paired),unmatchedSignals=len(chosen)-len(paired),
            evaluablePairs=len(evaluated),outcomeUnknownPairs=len(paired)-len(evaluated),
            selectedUtcDays=len({s['anchorAtMs']//DAY for s in chosen}),evaluableUtcDays=len(days),
            conditionalPairMeanDifference=fmean(primary_value(s)-primary_value(c) for s,c in evaluated) if evaluated else None,
            conditionalUtcDayMeanDifference=fmean(fmean(v) for v in days.values()) if days else None,
            signalStates=dict(Counter(s['status'] for s,_ in paired)),controlStates=dict(Counter(c['status'] for _,c in paired)),
            interpretation='original_fixed_pair_results_conditional_on_evaluable_pairs_in_this_selector_subset')
    for s in frozen['rawSignals']:
        check_deadline(p.get('_deadline'))
        at=s['anchorAtMs']
        period=('discovery' if at<p['splitMs'] and at+HORIZON<=p['splitMs'] else
            'confirmation' if p['splitMs']<=at and at+HORIZON<=p['endMs'] else 'purged_boundary')
        facts=s.get('_componentFacts',component_facts(None,'missing_original_context',s.get('direction')))
        for h in ('H1','H2'):
            f=facts[h];core=contract['cores'][h];states={i:None for i in ids}
            if f['commonProven']:
                states['available_core']=three_and([f['evidence'][c] for c in core])
                for c in core:states['without_'+c]=three_and([f['evidence'][v] for v in core if v!=c])
            source=tuple(s.get('sourceCoverage') or ()) if mode!='A' else ('original_cwm_contract',)
            group=(source,s['evaluationVersion'],period,f['stage'],h,f['side'])
            groups[group].append((s,states))
            if key(s) in selected:
                control=controls.get(key(s));ledger.append(dict(signalId=digest(key(s)),hypothesis=h,
                    controlId=digest(key(control)) if control else None,anchorAtMs=at,sourceCoverage=list(source) or None,
                    evaluationVersion=s['evaluationVersion'],period=period,stage=f['stage'],side=f['side'],
                    frozenOutcomeDirection=s.get('direction'),sourceState=f['sourceState'],quantityBasis=f['quantityBasis'],
                    commonProven=f['commonProven'],evidence=f['evidence'],reasons=f['reasons'],selectors=states,
                    signalStatus=s['status'],signalPrimaryValue=primary_value(s),
                    controlStatus=control['status'] if control else None,controlPrimaryValue=primary_value(control) if control else None))
    output=[]
    state_name=lambda value:'unknown' if value is None else 'true' if value else 'false'
    for (source,evaluation,period,stage,h,side),raw in sorted(groups.items(),key=lambda x:str(x[0])):
        check_deadline(p.get('_deadline'))
        chosen=[(s,states) for s,states in raw if key(s) in selected]
        counts=denominators([s for s,_ in raw],[s for s,_ in chosen]);attempts=[]
        for ident in ids:
            component=ident.removeprefix('without_');status='descriptive'
            reasons=[]
            if ident=='full_reference' or component in contract['unavailable']:
                status='not_identifiable';reasons=['structure_position_frozen_encoding_not_established','oi_spot_same_window_encoding_not_established']
            elif ident.startswith('without_') and component not in contract['cores'][h]:
                status='not_applicable';reasons=[component+'_not_in_'+h+'_available_core']
            transitions={a+'->'+b:0 for a in ('true','false','unknown') for b in ('true','false','unknown')}
            subsets={name:[] for name in ('both_selected','only_variant','only_core','neither','selector_unknown')}
            selectors=Counter()
            for s,states in chosen:
                a,b=states['available_core'],states[ident];selectors[state_name(b)]+=1
                transitions[state_name(a)+'->'+state_name(b)]+=1
                name=('selector_unknown' if a is None or b is None else 'both_selected' if a and b else
                    'only_variant' if b else 'only_core' if a else 'neither')
                subsets[name].append(s)
            attempts.append(dict(id=ident,attemptIdentity=digest(dict(contract=contract,hypothesis=h,attempt=ident)),
                status=status,reasons=reasons,denominators=counts,selectorCounts={k:selectors[k] for k in ('true','false','unknown')},
                coreToVariant=transitions,subsets={k:describe(v) for k,v in subsets.items()}))
        output.append(dict(sourceMode=mode,sourceCoverage=list(source) or None,evaluationVersion=evaluation,
            period=period,stage=stage,hypothesis=h,side=side,commonOriginalOutcomePopulation=describe([s for s,_ in chosen]),attempts=attempts))
    return dict(version=contract['version'],contract=contract,attempts=ids,role='secondary_descriptive_no_primary_family_expansion',
        denominators=denominators(frozen['rawSignals'],frozen['selected']),ledger=ledger,groups=output,
        limitations=['full_five_component_reference_not_identifiable','no_production_detector_counterfactual_replay',
            'deletion_pass_is_only_a_research_evidence_condition_not_production_qualification',
            'same_selected_and_control_budget_unknowns_never_refunded','different_selector_subsets_are_not_causal_net_effects',
            'retained_candidate_universe_incomplete_no_new_negative_candidates_reconstructed'],
        forecastStatus='unvalidated',promotionAllowed=False)


def make_report(p: dict, bundles: list[dict], mode: str, asof: int, *, time_budget_seconds: float = MAX_REPORT_SECONDS,
                max_bytes: int = MAX_FILE, reproduction: dict | None = None) -> dict[str,Any]:
    if not 0<=time_budget_seconds<=MAX_REPORT_SECONDS:
        raise ValueError('invalid_report_time_budget')
    deadline=time.monotonic()+time_budget_seconds
    check_deadline(deadline)
    if mode not in {'A','B','C'} or type(asof) is not int or p['primaryBaseline']!=PRIMARY or p['familySize']!=2:
        raise ValueError('invalid_report_contract')
    if sum(sum(len(r) for r in b.get('tables',{}).values()) for b in bundles)>MAX_RECORDS:
        raise ValueError('report_record_limit')
    if sum(len(canonical(b)) for b in bundles)>max_bytes:
        raise ValueError('report_byte_limit')
    protocol_identity=p.get('protocolHash') or digest(p);original_protocol=dict(p)
    p=dict(p,_asof=asof,_deadline=deadline)
    ignored_future_frames=0
    if mode=='C':
        ignored_future_frames=sum(b['readCompletedAtMs']>asof for b in bundles)
        bundles=[b for b in bundles if b['readCompletedAtMs']<=asof]
    if mode=='A':
        values,assoc,audit=delivered_rows(bundles,p,asof)
    else:
        values,assoc,audit=observed_rows(bundles,p,asof,mode)
    frozen=freeze_allocation(values,p,mode)
    stages,transitions=stage_material(values,frozen,p,assoc)
    # Cross-evaluation/source/phase/price/version identities never share pairs.
    grouped=defaultdict(list)
    for row in values:
        if row['phase']=='control':
            continue
        group=(row.get('sourceCoverage'),row['evaluationVersion'])
        grouped[group].append(row)
    if not grouped:
        grouped[(None,p['evaluationVersion'] if mode=='A' else EVALUATION+'_'+mode)]=[]
    strata=[]
    for (coverage,evaluation),signals in sorted(grouped.items(),key=lambda kv:str(kv[0])):
        check_deadline(deadline)
        controls=[r for r in values if r['phase']=='control' and r['evaluationVersion']==evaluation
            and (r['behaviorVersion']==p['controlVersion'] if mode=='A' else r.get('sourceCoverage')==coverage)]
        for period,start,end in [('discovery',p['startMs'],p['splitMs']),('confirmation',p['splitMs'],p['endMs'])]:
            # Controls excluded by ALL phases, not only the H1/H2 label subset.
            local=signals+controls
            s=analyze_stratum(local,assoc,p,mode,period,start,end,frozen)
            scope=p.get('primaryScope',dict(mode='C',sourceCoverage=['binance:perp'],period='confirmation'))
            is_primary=(mode==scope['mode'] and period==scope['period'] and list(coverage or [])==scope['sourceCoverage'])
            s.update(stage='delivered' if mode=='A' else 'all_frozen_stages',sourceCoverage=list(coverage) if coverage else None,
                stageCounts=dict(Counter(r.get('stage','delivered') for r in signals if start<=r['anchorAtMs']<end)),
                inferentialRole='primary_fixed_H1_H2_family' if is_primary else 'descriptive_no_overall_primary_claim')
            strata.append(s)
    compact=table_rows(bundles,'contract_trader_context_research_sources')
    represented={json.loads(r['payload_json']).get('sourceEventId') for b in bundles
        for name in ('contract_trader_context_current','contract_trader_context_snapshots')
        for r in b.get('tables',{}).get(name,[])}
    episodes=[]
    for r in values:
        label,reason=assoc.get(key(r),({},'baseline_not_hypothesis'))
        fields=('anchorAtMs','evaluationVersion','horizonSec','referenceSource','quoteCurrency','direction','productDirection',
            'directionBasis','stage','sourceObservedAtMs','explanationCutoffMs','status','coverage','maxGapMs','reasonCodes',
            'signedReturnBps','directionalMfe','directionalMae','observedFirstTouch','observedFirstTouchAfterMs',
            'referencePrice','referenceSourceTsMs','maxExportReadDelayMs','exportReadDelayStatus','secondaryHorizons')
        episodes.append(dict(identity=digest(key(r)),kind='control' if r['phase']=='control' else 'signal',
            hypotheses=label,associationReason=reason,**{k:r.get(k) for k in fields}))
    result=dict(reportVersion='behavior_explanation_report_v1',protocolIdentity=protocol_identity,
        protocol=original_protocol,reproduction=reproduction or dict(status='API_inputs_require_original_bounded_bundles',inputs=[]),
        sourceManifestIdentity=digest(bundles),asOfMs=asof,sourceMode=mode,availabilityAudit=dict(audit),strata=strata,
        observedCompactSources=len(compact),unrepresentedSourceRows=sum(r['source_event_id'] not in represented for r in compact),
        purgedAcrossSplit=sum(r['phase']!='control' and r['anchorAtMs']<p['splitMs']<r['anchorAtMs']+HORIZON for r in values),
        pendingOutsideMatureWindow=sum(r['phase']!='control' and r['anchorAtMs']<=asof<r['anchorAtMs']+HORIZON for r in values),
        ignoredFutureReadFrames=ignored_future_frames,
        samplingAudit=dict(readViews=len(bundles),
            gapsBeyondDeclaredInterval=sum(b['readCompletedAtMs']-a['readCompletedAtMs']>p.get('sampleIntervalMs',5000)
                for a,b in zip(sorted(bundles,key=lambda b:b['readCompletedAtMs']),sorted(bundles,key=lambda b:b['readCompletedAtMs'])[1:])),
            rollingWindowSec=p.get('captureWindowSec',1800),lateBeyondWindow='unknown_not_reconstructed',
            completeCandidateUniverse=False),
        episodes=episodes,
        behaviorStages=stages,stageTransitions=transitions,
        cohortSelection=dict(rawSignals=len(frozen['rawSignals']),selectedSignals=len(frozen['selected']),
            matchedPairs=len(frozen['pairs']),policy='one_first_process_overlap_budget_before_source_period_labels'),
        inputAvailability=[{k:b.get(k) for k in ('readStartedAtMs','readCompletedAtMs','sourceWindowStartMs',
            'sourceWindowEndMs','missingTables','tableContentHash','sourceCoverageStatus')} for b in bundles],
        forecastStatus='unvalidated',promotionAllowed=False,readOnly=True,executionEnabled=False,userDisplayProven=False,
        actualDeliveryClaim='original_receipt_ledger_subset_only' if mode=='A' else 'none',
        prospectiveHoldoutProven=False,productionActivationAllowed=False,
        statisticalMethods=dict(primaryEstimand='equal_weight_UTC_day_mean_conditional_on_evaluable_pairs',
            worstBoundsEstimand='all_matched_pairs_pair_weighted', family=['H1','H2'],primaryBaseline=PRIMARY,
            bootstrapSeed=p['bootstrapSeed'],bootstrapSamples=p['bootstrapSamples'],minimumIndependentDays=p['minimumIndependentDays'],
            pValues='two_sided_day_sign_flip_requires_symmetric_independent_day_effects',
            intervals='unadjusted_95_and_Bonferroni_two_97.5pct_percentile_day_bootstrap_family95',
            interpretation='observational_association_not_causality_or_profitability'),
        limitations=['coverage_unproven_retention_and_full_universe_not_attested',
            'MAX_CASES20_old_transition_trigger_and_polling_gaps_remain',
            'A_same_parent_direction_BC_research_side_independent_path_no_flipped_signed_outcome_reuse',
            'source_and_received_horizon_observations_not_complete_tick_path',
            'C_future_prices_may_be_read_later_export_read_delays_not_backdated',
            'local_hash_clock_and_protocol_freeze_are_attestations_not_external_holdout_proof',
            'no_atomic_reservation_against_production_writer_no_production_activation',
            'B_paper_worker_exact_pointer_adapter_not_implemented_not_claimed',
            'clock_and_large_volume_baselines_not_primary_no_best_baseline_search'])
    if p.get('protocolVersion')=='behavior_explanation_protocol_v2':
        if p.get('componentAblation')!=ablation_contract():raise ValueError('incompatible_frozen_component_contract')
        result.update(reportVersion='behavior_explanation_report_v2',componentAblation=component_ablation(frozen,p,mode))
    # Prove JSON finiteness even through direct Python API inputs.
    canonical(result)
    check_deadline(deadline)
    return result


def write_report(report: dict, output: Path, db: Path, max_bytes: int = MAX_FILE) -> None:
    with namespace_lease(namespace_root(db)):
        _write_report(report,output,db,max_bytes)


def _write_report(report: dict, output: Path, db: Path, max_bytes: int = MAX_FILE) -> None:
    root=namespace_root(db)
    if output.parent.resolve()!=root:
        raise ValueError('output_must_be_in_database_research_namespace')
    if output.exists():
        raise FileExistsError(output)
    capacity=capacity_check(db,root,max_bytes)
    expected=report.get('protocol',{}).get('capacityAtFreeze',{}).get('databaseIdentity')
    if expected and not same_database(capacity['databaseIdentity'],expected):
        raise ValueError('report_source_database_identity_mismatch_inside_lease')
    buf=io.StringIO(newline='');fields=['identity','kind','anchorAtMs','evaluationVersion','status','direction','productDirection',
        'signedReturnBps','directionalMfe','directionalMae','observedFirstTouch','observedFirstTouchAfterMs','associationReason']
    w=csv.DictWriter(buf,fieldnames=fields);w.writeheader()
    for r in report['episodes']:
        w.writerow({k:csv_safe(r.get(k)) for k in fields})
    provenance=dict(report['reproduction']);inputs=[]
    for item in provenance.get('inputs',[]):
        item=dict(item)
        try:item['relativePath']=os.path.relpath(item['path'],output)
        except ValueError:item['relativePath']=None
        inputs.append(item)
    source_manifest=dict(protocolIdentity=report['protocolIdentity'],protocolRelativePath='protocol.json',
        sourceManifestIdentity=report['sourceManifestIdentity'],inputs=inputs,parameters=provenance.get('parameters',{}),
        codeIdentity=code_identity(),asOfMs=report['asOfMs'],sourceMode=report['sourceMode'],reproducibilityStatus=provenance.get('status'))
    argv=[str(output/'protocol.json') if a=='__PROTOCOL__' else str(output.with_name(output.name+'-reproduced'))
        if a=='__OUTPUT__' else a for a in provenance.get('argvTemplate',[])]
    powershell='& '+' '.join("'"+str(a).replace("'","''")+"'" for a in argv) if argv else '# API-only input bundle; original bounded inputs are required.'
    files={'comparisons.json':canonical(report)+b'\n','outcomes.csv':buf.getvalue().encode('utf8'),
        'episodes.jsonl':b''.join(canonical(e)+b'\n' for e in report['episodes']),
        'protocol.json':canonical(report['protocol'])+b'\n',
        'quality-report.json':canonical(dict(availabilityAudit=report['availabilityAudit'],limitations=report['limitations']))+b'\n',
        'source-manifest.json':canonical(source_manifest)+b'\n',
        'reproduce.json':canonical(dict(argv=argv,codeIdentity=code_identity(),inputs=inputs))+b'\n',
        'reproduce.ps1':(powershell+'\n').encode('utf8'),
        'counterexamples.md':('Synthetic fixtures are not natural evidence.\n\n'+json.dumps([
            x for s in report['strata'] for x in s['counterexamples']],indent=2)).encode('utf8'),
        'reproduce.md':('Reproduce using the exact inputs and code hashes in source-manifest.json; protocol.json is included. '
            'Source read-view hashes/capture hashes are checked by the executable command. The destination must not exist.\n\n'
            '```powershell\n'+powershell+'\n```\n').encode('utf8')}
    if 'componentAblation' in report:files['component-ablation.json']=canonical(report['componentAblation'])+b'\n'
    manifest={name:hashlib.sha256(raw).hexdigest() for name,raw in files.items()}
    files['manifest.json']=canonical(manifest)+b'\n'
    if sum(len(raw) for raw in files.values())+512>max_bytes:
        raise ValueError('output_byte_limit')
    output.mkdir()
    try:
        for name,raw in files.items():
            if expected and not same_database(source_identity(db),expected):
                raise ValueError('report_source_database_identity_changed_before_write')
            with (output/name).open('xb') as f:
                f.write(raw)
    except BaseException as error:
        # The common lease remains held; this retained prefix is counted by
        # every later namespace scan. Never remove partial research evidence.
        with (output/'incomplete.json').open('xb') as marker:
            marker.write(canonical(dict(status='incomplete',reason=type(error).__name__,retainedPrefixCounted=True)))
        raise


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__)
    sub=parser.add_subparsers(dest='command',required=True)
    for command in ('freeze-protocol','capture','report'):
        q=sub.add_parser(command);q.add_argument('--db',type=Path,required=True)
        q.add_argument('--output',type=Path,required=True)
        if command=='freeze-protocol':
            q.add_argument('--start',type=comparison.utc_ms,required=True)
        else:
            q.add_argument('--protocol',type=Path,required=True)
            q.add_argument('--max-bytes',type=int,default=MAX_FILE)
            q.add_argument('--max-records',type=int,default=MAX_RECORDS)
            q.add_argument('--query-seconds',type=float,default=MAX_QUERY_SECONDS)
        if command=='capture':
            q.add_argument('--duration-sec',type=float,default=0)
        if command=='report':
            q.add_argument('--mode',choices=('A','B','C'),required=True)
            q.add_argument('--capture',type=Path,action='append',default=[])
            q.add_argument('--as-of',type=comparison.utc_ms,required=True)
            q.add_argument('--window-start',type=comparison.utc_ms)
            q.add_argument('--window-end',type=comparison.utc_ms)
            q.add_argument('--report-seconds',type=float,default=MAX_REPORT_SECONDS)
            q.add_argument('--expected-source-view-sha256')
            q.add_argument('--expected-capture-sha256',action='append',default=[])
    a=parser.parse_args()
    try:
        if a.command=='freeze-protocol':
            p=freeze_protocol(a.db,a.output,a.start)
            print(json.dumps(dict(protocolHash=p['protocolHash'],forecastStatus='unvalidated',promotionAllowed=False)))
        elif a.command=='capture':
            status=capture(a.db,a.protocol,a.output,duration_sec=a.duration_sec,max_bytes=a.max_bytes,
                max_records=a.max_records,query_seconds=a.query_seconds)
            print(json.dumps(status));return 0 if status['status']=='bounded_complete' else 2
        else:
            p=load_protocol(a.protocol);Limits(a.max_records,a.max_bytes,a.query_seconds).validate()
            if not same_database(source_identity(a.db),p['capacityAtFreeze']['databaseIdentity']):
                raise ValueError('source_database_identity_mismatch')
            if a.mode=='C' and not a.capture:
                raise ValueError('C_requires_actual_frozen_capture_files_not_current_history_reconstruction')
            if not 0<a.report_seconds<=MAX_REPORT_SECONDS:
                raise ValueError('invalid_report_time_budget')
            deadline=time.monotonic()+a.report_seconds
            bundles=load_inputs(a.capture,p,max_bytes=a.max_bytes,max_records=a.max_records,deadline=deadline) if a.capture else []
            if not a.capture:
                bundles=[read_database(a.db,a.window_start or max(1,p['startMs']-10000),a.window_end or min(a.as_of,p['endMs']+HORIZON),
                    max_bytes=a.max_bytes,max_records=a.max_records,query_seconds=a.query_seconds)]
            if a.capture and any(b.get('protocolHash')!=p['protocolHash'] for b in bundles):
                raise ValueError('capture_protocol_mismatch')
            expected_database=p['capacityAtFreeze']['databaseIdentity']
            if any(not same_database(b.get('databaseIdentity',{}),expected_database) for b in bundles):
                raise ValueError('report_actual_view_source_database_identity_mismatch')
            inputs=[]
            for path in a.capture:
                matching=[b for b in bundles if b['inputFile']['path']==str(path.resolve())]
                item=dict(matching[0]['inputFile']);item.update(kind='capture',
                    windowStartMs=min(b['sourceWindowStartMs'] for b in matching),windowEndMs=max(b['sourceWindowEndMs'] for b in matching))
                inputs.append(item)
            if a.expected_capture_sha256 and (len(a.expected_capture_sha256)!=len(inputs) or
                    any(expected!=item['sha256'] for expected,item in zip(a.expected_capture_sha256,inputs))):
                raise ValueError('expected_capture_hash_mismatch')
            if not a.capture:
                view=bundles[0];view_hash=digest(view['tables'])
                if a.expected_source_view_sha256 and a.expected_source_view_sha256!=view_hash:raise ValueError('expected_source_view_hash_mismatch')
                inputs=[dict(kind='sqlite_read_view',path=str(a.db.resolve()),sha256=view_hash,hashScope='selected_readonly_rows_not_whole_database',
                    databaseIdentity=view['databaseIdentity'],windowStartMs=view['sourceWindowStartMs'],windowEndMs=view['sourceWindowEndMs'])]
            args=[sys.executable,str(Path(__file__).resolve()),'report','--db',str(a.db.resolve()),'--protocol','__PROTOCOL__',
                '--mode',a.mode,'--as-of',datetime_utc(a.as_of),'--output','__OUTPUT__','--max-bytes',str(a.max_bytes),
                '--max-records',str(a.max_records),'--query-seconds',str(a.query_seconds),'--report-seconds',str(a.report_seconds)]
            for item in inputs:
                if item['kind']=='capture':args+=['--capture',item['path'],'--expected-capture-sha256',item['sha256']]
                else:args+=['--window-start',datetime_utc(item['windowStartMs']),'--window-end',datetime_utc(item['windowEndMs']),
                    '--expected-source-view-sha256',item['sha256']]
            reproduction=dict(status='exact_bounded_inputs_and_code_required',inputs=inputs,argvTemplate=args,
                parameters=dict(mode=a.mode,asOfMs=a.as_of,maxBytes=a.max_bytes,maxRecords=a.max_records,
                    querySeconds=a.query_seconds,reportSeconds=a.report_seconds))
            report=make_report(p,bundles,a.mode,a.as_of,max_bytes=a.max_bytes,
                time_budget_seconds=max(0,deadline-time.monotonic()),reproduction=reproduction)
            if not same_database(source_identity(a.db),expected_database):
                raise ValueError('report_source_database_identity_changed_after_evaluation')
            write_report(report,a.output,a.db,a.max_bytes)
            print(json.dumps(dict(sourceMode=a.mode,strata=len(report['strata']),forecastStatus='unvalidated',promotionAllowed=False)))
        return 0
    except (ValueError,sqlite3.Error,TimeoutError,OSError) as e:
        print(json.dumps(dict(status='refused',reason=type(e).__name__+':'+str(e)[:160],forecastStatus='unvalidated',promotionAllowed=False)))
        return 2


if __name__=='__main__':
    raise SystemExit(main())
