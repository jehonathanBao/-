"""Read-only, bounded audit of one rating source, frozen decision and outbox.

A local outbox receipt or alias is not proof of a grade-specific external
message. Strict replay remains unavailable without independently witnessed
input, model, publish and clock provenance. This tool never changes a decision.
"""
import argparse
import hashlib
import json
from pathlib import Path
import sqlite3
import sys
import time

MAX_ID_BYTES=256
MAX_RECORD_BYTES=400_000
BUDGET_SECONDS=0.5
SOURCE_TABLES=('contract_whale_signals','contract_whale_signal_archive','contract_whale_signal_permanent')


def _identity(value):
    return isinstance(value,str) and value==value.strip() and 0<len(value.encode('utf8'))<=MAX_ID_BYTES


def _positive_time(value,now_ms):
    return type(value) is int and 0<value<=now_ms


def _digest(value):
    return hashlib.sha256(value.encode('utf8')).hexdigest()


def _bounded_json_depth(value,maximum=64):
    depth=0;in_string=False;escaped=False
    for ch in value:
        if in_string:
            if escaped:escaped=False
            elif ch=='\\':escaped=True
            elif ch=='"':in_string=False
        elif ch=='"':in_string=True
        elif ch in '[{':
            depth+=1
            if depth>maximum:return False
        elif ch in ']}':
            depth-=1
            if depth<0:return False
    return not in_string and depth==0


def inspect_decision(conn,event_id,grade_version,*,now_ms):
    """Inspect one current snapshot using a private connection and bounded work.

    This installs a progress handler; callers must not share the connection.
    Result IDs are hashed. Current outbox status is not a historical replay.
    """
    if not _identity(event_id) or not _identity(grade_version) or type(now_ms) is not int or now_ms<=0:
        raise ValueError('invalid audit identity or clock')
    if conn.in_transaction:raise ValueError('private idle connection required')
    previous_timeout=conn.execute('PRAGMA busy_timeout').fetchone()[0]
    previous_query_only=conn.execute('PRAGMA query_only').fetchone()[0]
    previous_limit=conn.getlimit(sqlite3.SQLITE_LIMIT_LENGTH)
    if previous_limit<=0:raise ValueError('invalid sqlite limit')
    conn.execute('PRAGMA query_only=ON')
    conn.execute('PRAGMA busy_timeout=50')
    conn.setlimit(sqlite3.SQLITE_LIMIT_LENGTH,min(previous_limit,MAX_RECORD_BYTES))
    deadline=time.monotonic()+BUDGET_SECONDS
    conn.set_progress_handler(lambda: int(time.monotonic()>=deadline),1000)
    try:
        conn.execute('BEGIN')
        source_rows=[]
        for table in SOURCE_TABLES:
            row=conn.execute(f'SELECT ts,symbol,market_type FROM {table} WHERE signal_id=? LIMIT 1',(event_id,)).fetchone()
            if row is not None:source_rows.append(row)
        unique=set(source_rows)
        source_state='missing' if not source_rows else 'present' if len(unique)==1 else 'conflicted'
        source=source_rows[0] if source_state=='present' else None
        if source is not None and (not _positive_time(source[0],now_ms) or source[1]!='BTC' or source[2]!='perp'):
            source_state='conflicted';source=None
        grade=conn.execute('''SELECT episode_id,symbol,grade,state,assessed_at_ms,reason_codes_json,evidence_json
          FROM contract_event_impact_grades WHERE event_id=? AND grade_version=? LIMIT 1''',(event_id,grade_version)).fetchone()
        ledger=conn.execute('''SELECT episode_id,symbol,grade,assessment_state,assessed_at_ms,source_event_ms,source_cutoff_ms,
          received_at_ms,feature_available_at_ms,decision_at_ms,decision_clock_status,published_at_ms,
          notification_enqueued_at_ms,notification_sent_at_ms,evidence_sha256,reason_codes_sha256,recorded_at_ms
          FROM contract_volume_decision_ledger WHERE event_id=? AND grade_version=? LIMIT 1''',(event_id,grade_version)).fetchone()
        grade_state='missing';recorded_grade=None
        if grade is None and ledger is not None:grade_state='orphan_ledger'
        elif grade is not None and ledger is None:grade_state='legacy_unwitnessed'
        elif grade is not None and ledger is not None:
            episode,symbol,letter,state,assessed,reasons,evidence=grade
            if not isinstance(reasons,str) or not isinstance(evidence,str) or len(reasons.encode('utf8'))>65536 or len(evidence.encode('utf8'))>262144:
                raise ValueError('grade payload unavailable')
            try:
                if not _bounded_json_depth(reasons) or not _bounded_json_depth(evidence):
                    raise ValueError('json depth exceeded')
                reasons_value=json.loads(reasons);evidence_value=json.loads(evidence)
            except (ValueError,TypeError,RecursionError):
                reasons_value=evidence_value=None
            decision_at,clock,recorded=ledger[9],ledger[10],ledger[16]
            valid_decision_clock=(decision_at is None and clock=='unavailable') or (
                type(decision_at) is int and clock=='unverified_wall_clock'
                and type(assessed) is int and type(ledger[6]) is int and type(recorded) is int
                and decision_at>=max(assessed,ledger[6]) and decision_at<=recorded)
            valid_input_times=all(value is None or (type(value) is int and value>0
                and type(decision_at) is int and value<=decision_at) for value in (ledger[7],ledger[8]))
            basic=(isinstance(reasons_value,list) and isinstance(evidence_value,dict) and letter in ('C','B','A','S')
                and state in ('confirmed','provisional','evidence_insufficient') and _positive_time(assessed,now_ms)
                and source_state=='present' and source is not None and source[1]==symbol=='BTC'
                and source[0]==ledger[5] and type(ledger[6]) is int and ledger[6]==source[0]+1
                and ledger[:5]==grade[:5] and ledger[14]==_digest(evidence) and ledger[15]==_digest(reasons)
                and _positive_time(ledger[16],now_ms) and valid_decision_clock and valid_input_times)
            grade_state='selected_fields_match_unverified' if basic else 'conflicted'
            if basic:recorded_grade=letter
        alias=conn.execute('''SELECT episode_id,projection_event_id,source_event_id FROM contract_event_impact_aliases
            WHERE alias_id=? AND grade_version=? LIMIT 1''',(event_id,grade_version)).fetchone()
        if alias is None:projection='not_recorded'
        elif grade is None or alias[0]!=grade[0] or alias[2]!=event_id:projection='conflicted'
        else:projection='alias_recorded_ui_unverified'
        route=conn.execute('SELECT delivery_signal_id FROM contract_whale_event_tape_aliases WHERE source_signal_id=? LIMIT 1',(event_id,)).fetchone()
        if route is not None and not _identity(route[0]):raise ValueError('invalid delivery identity')
        delivery_id=route[0] if route is not None else event_id
        association='unverified_source_alias_only' if route is not None else 'unverified_direct_identity'
        outbox=conn.execute('SELECT status,created_at,sent_at FROM contract_whale_discord_outbox WHERE signal_id=? LIMIT 1',(delivery_id,)).fetchone()
        delivery_state='not_recorded';sent_at=None
        if outbox is not None:
            status,created,sent=outbox
            if not _positive_time(created,now_ms) or (sent is not None and (not _positive_time(sent,now_ms) or sent<created)) or (status=='sent' and sent is None) or (status!='sent' and sent is not None):
                delivery_state='inconsistent_time'
            elif status=='sent':delivery_state='recorded_sent';sent_at=sent
            elif status in ('pending','sending','retry','failed'):delivery_state='recorded_'+status
            else:delivery_state='unknown_status'
        # These are comparisons of recorded timestamps, not proof that a
        # particular grade was included in a notification or received outside.
        # Source, decision and delivery clocks have not been independently verified.
        source_order='unknown'
        decision_order='unknown'
        if sent_at is not None and source_state=='present' and source is not None:
            source_order='before_source_event' if sent_at<source[0] else 'at_or_after_source_event'
        if sent_at is not None and grade_state=='selected_fields_match_unverified' and ledger is not None and type(ledger[9]) is int:
            decision_order='before_decision' if sent_at<ledger[9] else 'at_or_after_decision'
        replay_reasons=['model_artifact_provenance_unknown','window_integrity_unverified',
                        'source_payload_and_canonical_grade_unverified','clock_unverified']
        if ledger is None:
            replay_reasons.extend(['decision_ledger_missing','source_received_time_unknown',
                'feature_available_time_unknown','decision_time_unknown','published_time_unknown'])
        else:
            if ledger[7] is None:replay_reasons.append('source_received_time_unknown')
            if ledger[8] is None:replay_reasons.append('feature_available_time_unknown')
            if ledger[9] is None:replay_reasons.append('decision_time_unknown')
            if ledger[11] is None:replay_reasons.append('published_time_unknown')
        if grade_state!='selected_fields_match_unverified':replay_reasons.append('decision_not_verified')
        if time.monotonic()>=deadline:raise TimeoutError('audit budget exceeded')
        return {'status':'observed','observedAtMs':now_ms,'clockState':'unverified_wall_clock',
            'eventKeySha256':_digest(event_id),'policyKeySha256':_digest(grade_version),
            'source':{'state':source_state,'tiersObserved':len(source_rows),'validation':'identity_columns_only'},
            'decision':{'state':grade_state,'grade':None,'recordedGrade':recorded_grade,
                        'gradeValidation':'not_performed','checkScope':'selected_identity_time_and_hashes_only','trustedForTrading':False},
            'projection':{'state':projection,'checkScope':'grade_alias_exact_identity_only',
                          'pageState':'not_checked'},
            'delivery':{'state':delivery_state,'gradeAssociation':association,'sentAtMs':sent_at,
                        'sourceTimeOrder':source_order,'decisionTimeOrder':decision_order,
                        'timeComparisonBasis':'unverified_clocks',
                        'receiptMeaning':'local_outbox_only_not_external_delivery_proof'},
            'strictReplay':{'state':'unavailable','reasons':replay_reasons},
            'readOnly':True,'networkAccess':False}
    finally:
        conn.set_progress_handler(None,0)
        if conn.in_transaction:conn.rollback()
        conn.setlimit(sqlite3.SQLITE_LIMIT_LENGTH,previous_limit)
        conn.execute('PRAGMA busy_timeout='+str(int(previous_timeout)))
        conn.execute('PRAGMA query_only='+str(int(previous_query_only)))


def main():
    parser=argparse.ArgumentParser(description='Read-only audit of one rating identity')
    parser.add_argument('--db',required=True);parser.add_argument('--event-id',required=True);parser.add_argument('--grade-version',required=True)
    args=parser.parse_args()
    path=Path(args.db)
    if not path.is_absolute() or not path.is_file() or path.is_symlink() or path.parent.is_symlink():
        raise ValueError('unsafe database path')
    conn=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True,timeout=.05,isolation_level=None)
    try:result=inspect_decision(conn,args.event_id,args.grade_version,now_ms=time.time_ns()//1_000_000)
    finally:conn.close()
    print(json.dumps(result,separators=(',',':')))

if __name__=='__main__':
    try:main()
    except (ValueError,TypeError,UnicodeError,sqlite3.Error,TimeoutError,OSError):
        print('{"status":"unavailable","errorCode":"decision_audit_unavailable"}',file=sys.stderr)
        sys.exit(2)
