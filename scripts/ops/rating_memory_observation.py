"""Read-only observation summary; never approves a release or accesses services.

Input is bounded JSONL exported from a single observer. Timestamps, identities,
and metrics are caller-supplied observations, not independent proof. Missing
samples are unknown; comparable market load and source completeness are not
established here. The warmup is an explicit descriptive analysis assumption.
"""
import datetime
import json
import math
import statistics
import sys

MAX_INPUT_BYTES=8*1024*1024
MAX_ROWS=1500
MIB=1024*1024


def _stamp(value):
    if not isinstance(value,str): return None
    try:
        parsed=datetime.datetime.fromisoformat(value.replace('Z','+00:00'))
        return parsed.astimezone(datetime.timezone.utc) if parsed.tzinfo is not None else None
    except (ValueError,OverflowError): return None


def _slope(points):
    if len(points)<2: return None
    mean_x=sum(x for x,_ in points)/len(points)
    mean_y=sum(y for _,y in points)/len(points)
    denom=sum((x-mean_x)**2 for x,_ in points)
    return sum((x-mean_x)*(y-mean_y) for x,y in points)/denom if denom else None


def evaluate(rows, *, now, warmup_hours=3):
    if not isinstance(rows,list) or len(rows)>MAX_ROWS or not isinstance(now,datetime.datetime) or now.tzinfo is None:
        raise ValueError('invalid_observation_input')
    if type(warmup_hours) is not int or not 0<=warmup_hours<=12:
        raise ValueError('invalid_warmup')
    now=now.astimezone(datetime.timezone.utc)
    reasons=set();valid=[];previous=None;identity=None;revision=None;memory_limit=None
    unknown_sources={'binance':0,'bitfinex':0};disconnected={'binance':0,'bitfinex':0}
    gap_values={'binance':[],'bitfinex':[]};gap_unknown={'binance':0,'bitfinex':0}
    time_relations={name:{'nonnegativeDifferenceSamples':0,'sampleAtLeast30SecondsAfterSourceSamples':0,
                          'maxNonnegativeDifferenceSeconds':None,'sourceAfterSampleAtSamples':0,
                          'unknownSamples':0} for name in unknown_sources}
    for position,row in enumerate(rows):
        if not isinstance(row,dict): reasons.add('invalid_sample');continue
        at=_stamp(row.get('at'))
        index_ok=type(row.get('index')) is int and row['index']==position
        time_ok=at is not None and (previous is None or 30<=(at-previous).total_seconds()<=90)
        if not index_ok:
            reasons.add('missing_or_reordered_index')
        if at is None: reasons.add('timestamp_unknown')
        elif not time_ok:
            reasons.add('timestamp_gap_or_clock_change')
        if at is not None: previous=at
        current_identity=(row.get('containerId'),row.get('startedAt'),row.get('restart'))
        current_revision=(row.get('healthz') or {}).get('sourceRevision') if isinstance(row.get('healthz'),dict) else None
        generation_ok=not (not isinstance(current_identity[0],str) or not current_identity[0]
                or not isinstance(current_identity[1],str) or not current_identity[1]
                or type(current_identity[2]) is not int or current_identity[2]!=0
                or not isinstance(current_revision,str) or not current_revision
                or row.get('sameGeneration') is not True or row.get('revisionMatches') is not True)
        if not generation_ok:
            reasons.add('generation_or_revision_unknown')
        elif identity is None:
            identity=current_identity;revision=current_revision
        elif current_identity!=identity or current_revision!=revision:
            generation_ok=False
            reasons.add('generation_or_revision_changed')
        healthy=row.get('health')=='healthy'
        if not healthy: reasons.add('health_unknown_or_unhealthy')
        healthz=row.get('healthz') if isinstance(row.get('healthz'),dict) else {}
        application_healthy=healthz.get('ok') is True
        if not application_healthy: reasons.add('application_health_unknown_or_unhealthy')
        ready=row.get('ready') if isinstance(row.get('ready'),dict) else {}
        ready_ok=(ready.get('ok') is True and ready.get('runtime')=='ready' and ready.get('storage')=='ready')
        if not ready_ok: reasons.add('readiness_unknown_or_not_ready')
        mem=row.get('memory') if isinstance(row.get('memory'),dict) else {}
        events=mem.get('memoryEvents') if isinstance(mem.get('memoryEvents'),dict) else {}
        metrics=[mem.get(k) for k in ('currentBytes','anonymousBytes','workingSetBytes')]
        limit=mem.get('limitBytes')
        limit_ok=type(limit) is int and limit>0 and mem.get('status')=='available'
        if not limit_ok: reasons.add('memory_limit_or_status_unknown')
        elif memory_limit is None: memory_limit=limit
        elif limit!=memory_limit:
            limit_ok=False;reasons.add('memory_limit_changed')
        if limit_ok and type(metrics[0]) is int and metrics[0]>limit:
            limit_ok=False;reasons.add('memory_above_observed_limit')
        if any(type(x) is not int or x<0 for x in metrics) or metrics[0]==0:
            reasons.add('memory_unknown')
        elif any(type(events.get(k)) is not int or events[k]<0 for k in ('max','oom','oom_kill')):
            reasons.add('memory_events_unknown')
        elif any(events[k]>0 for k in ('max','oom','oom_kill')):
            reasons.add('memory_limit_or_oom_observed')
        elif time_ok and index_ok and generation_ok and healthy and application_healthy and ready_ok and limit_ok:
            valid.append((position,at,*metrics))
        pair=row.get('pair') if isinstance(row.get('pair'),dict) else {}
        sources=pair.get('sources') if isinstance(pair.get('sources'),dict) else {}
        for name in unknown_sources:
            item=sources.get(name) if isinstance(sources.get(name),dict) else {}
            if item.get('connected') is False: disconnected[name]+=1
            elif item.get('connected') is not True: unknown_sources[name]+=1
            gap=item.get('gaps')
            if type(gap) is int and gap>=0: gap_values[name].append(gap)
            else: gap_unknown[name]+=1
            source_at=item.get('lastSourceAtMs');relation=time_relations[name]
            if at is None or type(source_at) is not int or not 0<source_at<=(1<<53)-1:
                relation['unknownSamples']+=1
            else:
                sample_at=int((at-datetime.datetime(1970,1,1,tzinfo=datetime.timezone.utc)).total_seconds()*1000)
                difference=sample_at-source_at
                if difference<0:
                    relation['sourceAfterSampleAtSamples']+=1
                else:
                    relation['nonnegativeDifferenceSamples']+=1
                    relation['sampleAtLeast30SecondsAfterSourceSamples']+=int(difference>=30_000)
                    seconds=difference/1000
                    previous_max=relation['maxNonnegativeDifferenceSeconds']
                    relation['maxNonnegativeDifferenceSeconds']=seconds if previous_max is None else max(previous_max,seconds)
    if not rows: reasons.add('no_samples')
    if valid and not 0<=(now-valid[-1][1]).total_seconds()<=150:
        reasons.add('latest_sample_stale_or_future')
    if any(unknown_sources.values()): reasons.add('source_connection_unknown')
    if any(disconnected.values()): reasons.add('source_disconnection_observed')
    span=(valid[-1][1]-valid[0][1]).total_seconds() if len(valid)>1 else 0
    hourly={}
    if valid:
        origin=valid[0][1]
        for _,at,_,anonymous,_ in valid:
            elapsed=(at-origin).total_seconds()
            if elapsed>=0:hourly.setdefault(int(elapsed//3600),[]).append((elapsed,anonymous/MIB))
    medians=[]
    for hour,points in sorted(hourly.items()):
        if (hour<warmup_hours or span<(hour+1)*3600 or len(points)<40
                or points[0][0]-hour*3600>90 or (hour+1)*3600-points[-1][0]>90
                or any(not 0<b[0]-a[0]<=90 for a,b in zip(points,points[1:]))):
            continue
        medians.append((statistics.median(p[0] for p in points)/3600,
                        statistics.median(p[1] for p in points)))
    warm_slope=_slope(medians)
    warm_difference=medians[-1][1]-medians[0][1] if len(medians)>1 else None
    recent_slope=None
    if valid and span>=10800:
        end=valid[-1][1];start=end-datetime.timedelta(hours=3)
        recent=[row for row in valid if start<=row[1]<=end]
        if (len(recent)>=121 and (recent[0][1]-start).total_seconds()<=90
                and all(0<(b[1]-a[1]).total_seconds()<=90 for a,b in zip(recent,recent[1:]))):
            recent_slope=_slope([((row[1]-start).total_seconds()/3600,row[3]/MIB) for row in recent])
    if warm_slope is None or warm_difference is None: trend='unknown'
    elif warm_slope>5 or warm_difference>128: trend='exceeds_reference'
    else: trend='within_reference_unverified'
    if trend=='exceeds_reference': reasons.add('memory_reference_exceeded')
    gaps={}
    for name,values_for_source in gap_values.items():
        monotonic=all(a<=b for a,b in zip(values_for_source,values_for_source[1:]))
        gaps[name]={'firstObserved':values_for_source[0] if values_for_source else None,
                    'lastObserved':values_for_source[-1] if values_for_source else None,
                    'observedDelta':values_for_source[-1]-values_for_source[0] if values_for_source and not gap_unknown[name] and monotonic else None,
                    'unknownSamples':gap_unknown[name],
                    'counterState':'sampled_monotonic' if values_for_source and not gap_unknown[name] and monotonic else 'unknown'}
        if gaps[name]['counterState']=='unknown': reasons.add('gap_counter_unknown_or_reset')
        elif gaps[name]['observedDelta']>0: reasons.add('gap_counter_increased_needs_explanation')
    if reasons: state='needs_review'
    elif len(valid)<1441 or span<86400: state='collecting'
    else: state='complete'
    values=sorted(row[4]/MIB for row in valid)
    p95=values[math.ceil(len(values)*.95)-1] if values else None
    return {'observationState':state,'releaseApproved':False,'sameLoadState':'unverified',
        'validSamples':len(valid),'totalSamples':len(rows),'spanHours':round(span/3600,3),
        'spanSeconds':span,'durationRequirementMet':span>=86400,
        'sampleCountRequirementMet':len(valid)>=1441,
        'requiredSpanHours':24,'requiredSamples':1441,'warmupHoursAssumed':warmup_hours,
        'firstObservedMemoryLimitBytes':memory_limit,
        'timeAggregation':'elapsed_clock_hours_with_bounded_sampling_gaps',
        'warmFullHours':len(medians),'warmHourlyMedianSlopeMiBPerHour':warm_slope,
        'warmFirstLastMedianDifferenceMiB':warm_difference,'referenceTrendSignal':trend,
        'lastThreeHoursAnonymousSlopeMiBPerHour':recent_slope,'gapCounters':gaps,
        'workingSetP95MiB':p95,'disconnectedSamples':disconnected,'unknownSourceSamples':unknown_sources,
        'sourceTimeRelations':time_relations,'sourceTimeRelationState':'unverified_clocks_and_non_atomic_sample',
        'reasons':sorted(reasons),'provenance':'observer_input_unverified','readOnly':True}


def evaluate_sensitivity(rows, *, now):
    keys=('warmupHoursAssumed','warmFullHours','warmHourlyMedianSlopeMiBPerHour',
          'warmFirstLastMedianDifferenceMiB','referenceTrendSignal','lastThreeHoursAnonymousSlopeMiBPerHour',
          'spanHours','validSamples','sameLoadState','observationState','reasons')
    comparisons=[]
    for hours in (3,6,9):
        result=evaluate(rows,now=now,warmup_hours=hours)
        comparisons.append({key:result[key] for key in keys})
    return {'comparisons':comparisons,'warmupSelectionState':'not_pre_registered',
            'sameLoadState':'unverified','releaseApproved':False,'readOnly':True}


def main():
    args=sys.argv[1:]
    if args not in ([],['--sensitivity'],['--first-24h'],['--first-24h','--sensitivity']):
        raise ValueError('invalid_arguments')
    first_day='--first-24h' in args
    if first_day:
        raw=bytearray();first_at=None
        for index in range(MAX_ROWS):
            line=sys.stdin.buffer.readline(MAX_INPUT_BYTES+1-len(raw))
            if not line: break
            raw.extend(line)
            if len(raw)>MAX_INPUT_BYTES: raise ValueError('input_limit')
            row=json.loads(line)
            at=_stamp(row.get('at')) if isinstance(row,dict) else None
            if index==0:first_at=at
            if index>=1440 and first_at is not None and at is not None and (at-first_at).total_seconds()>=86400:
                break
    else:
        raw=sys.stdin.buffer.read(MAX_INPUT_BYTES+1)
        if len(raw)>MAX_INPUT_BYTES: raise ValueError('input_limit')
    lines=raw.splitlines()
    if len(lines)>MAX_ROWS: raise ValueError('sample_limit')
    rows=[json.loads(line) for line in lines]
    now=datetime.datetime.now(datetime.timezone.utc)
    result=evaluate_sensitivity(rows,now=now) if '--sensitivity' in args else evaluate(rows,now=now)
    if first_day:
        result['inputSelection']='first_day_minimum_1441_samples'
        result['laterSamplesExamined']=False
    print(json.dumps(result,allow_nan=False,separators=(',',':')))


if __name__=='__main__':
    try: main()
    except (ValueError,TypeError,OverflowError,UnicodeError,RecursionError):
        print('observation unavailable: invalid_input',file=sys.stderr)
        sys.exit(2)
