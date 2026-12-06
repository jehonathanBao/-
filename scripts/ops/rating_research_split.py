"""Build a bounded research split from externally supplied point-in-time evidence.

This is not a data extractor or a calibration engine. Caller-supplied cluster
and qualification provenance is checked for time consistency, not independently
verified. Population coverage and statistical independence remain unproven.
No production database, network, orders, or notifications are accessed.
"""
import base64
import hashlib
import json
import math
import sys

MAX_ROWS = 10_000
MAX_INPUT_BYTES = 4 * 1024 * 1024
MAX_BUNDLE_BYTES = 16 * 1024 * 1024
MAX_TIME = (1 << 53) - 1
COHORT_FIELDS = ('symbol', 'sourcePolicy', 'gradeVersion', 'labelVersion', 'clusterVersion')


def _identity(value):
    return isinstance(value, str) and bool(value) and value == value.strip() and len(value.encode('utf8')) <= 256


def _integer(value, *, lower=0):
    return type(value) is int and lower <= value <= MAX_TIME


def build_split(rows, *, test_start_ms, test_end_ms, as_of_ms, embargo_ms, truncated):
    if not isinstance(rows, list) or len(rows) > MAX_ROWS or type(truncated) is not bool or truncated:
        raise ValueError('sample missing, oversized, or truncated')
    if (not _integer(test_start_ms, lower=1) or not _integer(test_end_ms, lower=1)
            or not _integer(as_of_ms, lower=1) or not _integer(embargo_ms)
            or test_start_ms >= test_end_ms or as_of_ms < test_end_ms or embargo_ms >= test_start_ms):
        raise ValueError('invalid split times')
    cutoff = test_start_ms - embargo_ms
    cohort = None
    horizon = None
    event_ids, decision_ids = set(), set()
    clusters = {}
    for row in rows:
        if not isinstance(row, dict):
            raise ValueError('invalid candidate')
        event, decision, cluster = (row.get(k) for k in ('eventId', 'decisionId', 'clusterId'))
        identity = tuple(row.get(k) for k in COHORT_FIELDS)
        if not all(_identity(x) for x in (event, decision, cluster, *identity)):
            raise ValueError('missing candidate identity')
        if event in event_ids or decision in decision_ids:
            raise ValueError('duplicate event or decision')
        event_ids.add(event); decision_ids.add(decision)
        if cohort is None: cohort = identity
        if cohort != identity:
            raise ValueError('mixed research cohort')
        decision_at, end_at, known, qualified_at, duration, available = (row.get(k) for k in
            ('decisionAtMs', 'labelEndMs', 'clusterKnownAtMs', 'qualificationKnownAtMs',
             'horizonMs', 'labelAvailableAtMs'))
        if (not all(_integer(x, lower=1) for x in (decision_at, end_at, known, qualified_at, duration))
                or type(row.get('qualified')) is not bool or decision_at >= test_end_ms
                or known > decision_at or qualified_at > decision_at or end_at - decision_at != duration
                or (available is not None and (not _integer(available, lower=1) or available < end_at))):
            raise ValueError('invalid time, evidence, or qualification')
        windows=row.get('windows')
        if not isinstance(windows,list) or not 1 <= len(windows) <= 4:
            raise ValueError('missing or oversized window evidence')
        seen_windows=set()
        for window in windows:
            if not isinstance(window,dict) or set(window)!={'windowMs','startMs','endMs','availableAtMs'}:
                raise ValueError('invalid window evidence')
            w,start,end,ready=(window[k] for k in ('windowMs','startMs','endMs','availableAtMs'))
            if (not _integer(w,lower=1) or w>86_400_000 or not _integer(start)
                    or not _integer(end,lower=1) or not _integer(ready,lower=1)
                    or end-start!=w or ready<end or ready>decision_at or w in seen_windows):
                raise ValueError('window evidence not known at decision')
            seen_windows.add(w)
        if horizon is None: horizon = duration
        if duration != horizon:
            raise ValueError('mixed label horizon')
        clusters.setdefault(cluster, []).append(row)

    result = {'cohort':dict(zip(COHORT_FIELDS,cohort)) if cohort is not None else None,
              'horizonMs':horizon, 'sourceRows':len(rows), 'uniqueDecisions':len(decision_ids),
              'uniqueClusters':len(clusters), 'unqualifiedRows':sum(not row['qualified'] for row in rows), 'train':[], 'test':[], 'trainUpgrades':0,
              'testUpgrades':0, 'excludedCrossSplitClusters':0, 'trainPurgedInterval':0,
              'trainLabelUnavailable':0, 'testLabelUnavailable':0,
              'independentSampleCount':None, 'weightedSampleCount':None,
              'populationComplete':False, 'populationCompleteReason':'selection_scope_not_proven',
              'clusterProvenance':'caller_asserted_time_consistency_only',
              'candidateManifestProvenance':'caller_asserted_not_population_proof',
              'candidateManifestScope':'selection_fields_only_not_a_frozen_raw_dataset',
              'intervalSemantics':'closed', 'testStartMs':test_start_ms, 'testEndMs':test_end_ms,
              'embargoMs':embargo_ms, 'asOfMs':as_of_ms}
    dispositions = {row['decisionId']: 'unqualified' for row in rows}
    for cluster, members in sorted(clusters.items()):
        members.sort(key=lambda x:(x['decisionAtMs'],x['decisionId']))
        before = [x for x in members if x['decisionAtMs'] < test_start_ms]
        after = [x for x in members if x['decisionAtMs'] >= test_start_ms]
        before_qualified = [x for x in before if x['qualified']]
        after_qualified = [x for x in after if x['qualified']]
        result['trainUpgrades'] += max(0,len(before_qualified)-1)
        result['testUpgrades'] += max(0,len(after_qualified)-1)
        if before and after:
            result['excludedCrossSplitClusters'] += 1
            for row in members:
                dispositions[row['decisionId']] = 'excluded_cross_split'
            continue
        for row in before_qualified[1:]:
            dispositions[row['decisionId']] = 'train_upgrade'
        for row in after_qualified[1:]:
            dispositions[row['decisionId']] = 'test_upgrade'
        if before_qualified:
            primary = before_qualified[0]
            if primary['labelEndMs'] >= cutoff:
                result['trainPurgedInterval'] += 1
                dispositions[primary['decisionId']] = 'train_purged_interval'
            elif primary['labelAvailableAtMs'] is None or primary['labelAvailableAtMs'] > cutoff:
                result['trainLabelUnavailable'] += 1
                dispositions[primary['decisionId']] = 'train_label_unavailable'
            else:
                dispositions[primary['decisionId']] = 'train_selected'
                result['train'].append({'decisionId':primary['decisionId'],'eventId':primary['eventId'],
                                        'clusterId':cluster,'decisionAtMs':primary['decisionAtMs'],
                                        'labelEndMs':primary['labelEndMs'],
                                        'windows':[dict(x) for x in primary['windows']],
                                        'outcomeAvailable':True})
        if after_qualified:
            primary=after_qualified[0]
            available=primary['labelAvailableAtMs'] is not None and primary['labelAvailableAtMs'] <= as_of_ms
            if not available: result['testLabelUnavailable'] += 1
            dispositions[primary['decisionId']] = 'test_selected' if available else 'test_selected_outcome_unavailable'
            result['test'].append({'decisionId':primary['decisionId'],'eventId':primary['eventId'],
                                   'clusterId':cluster,'decisionAtMs':primary['decisionAtMs'],
                                   'labelEndMs':primary['labelEndMs'],
                                   'windows':[dict(x) for x in primary['windows']],
                                   'outcomeAvailable':available})
    result['candidateManifest'] = [
        {'eventId': row['eventId'], 'decisionId': row['decisionId'], 'clusterId': row['clusterId'],
         'decisionAtMs': row['decisionAtMs'], 'labelEndMs': row['labelEndMs'],
         'labelAvailableAtMs': row['labelAvailableAtMs'] if (
             row['labelAvailableAtMs'] is not None and row['labelAvailableAtMs'] <=
             (cutoff if row['decisionAtMs'] < test_start_ms else as_of_ms)) else None,
         'qualified': row['qualified'],
         'disposition': dispositions[row['decisionId']]}
        for row in rows
    ]
    return result


def _unique_json_object(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError('duplicate_json_key')
        obj[key] = value
    return obj


def _reject_nonfinite(_value):
    raise ValueError('invalid_json_number')


def _finite_float(value):
    parsed = float(value)
    if not math.isfinite(parsed):
        raise ValueError('invalid_json_number')
    return parsed


def _parse_json(raw):
    return json.loads(raw, object_pairs_hook=_unique_json_object, parse_constant=_reject_nonfinite,
                      parse_float=_finite_float)


def _split_input(raw):
    if len(raw)>MAX_INPUT_BYTES: raise ValueError('input limit exceeded')
    data=_parse_json(raw)
    expected={'rows','testStartMs','testEndMs','asOfMs','embargoMs','truncated'}
    if not isinstance(data,dict) or set(data)!=expected: raise ValueError('invalid input contract')
    output=build_split(data['rows'],test_start_ms=data['testStartMs'],test_end_ms=data['testEndMs'],
                       as_of_ms=data['asOfMs'],embargo_ms=data['embargoMs'],truncated=data['truncated'])
    output.update(inputSha256=hashlib.sha256(raw).hexdigest(), inputBytes=len(raw),
                  inputDigestScope='exact_input_bytes_not_provenance_or_coverage')
    return output


def _canonical(value):
    return json.dumps(value,sort_keys=True,separators=(',',':'),allow_nan=False)


def main():
    args=sys.argv[1:]
    if args not in ([],['--bundle'],['--verify-bundle']):
        raise ValueError('invalid_arguments')
    limit=MAX_BUNDLE_BYTES if args==['--verify-bundle'] else MAX_INPUT_BYTES
    raw=sys.stdin.buffer.read(limit+1)
    if len(raw)>limit: raise ValueError('input limit exceeded')
    if args==['--verify-bundle']:
        bundle=_parse_json(raw)
        expected={'artifactType','rawInputBase64','split','trainingFeatureEligible','provenance'}
        if (not isinstance(bundle,dict) or set(bundle)!=expected
                or bundle.get('artifactType')!='rating_research_input_bundle_v1'
                or bundle.get('trainingFeatureEligible') is not False
                or bundle.get('provenance')!='caller_asserted_unverified'):
            raise ValueError('invalid_bundle')
        encoded=bundle.get('rawInputBase64')
        if not isinstance(encoded,str) or len(encoded)>4*((MAX_INPUT_BYTES+2)//3):
            raise ValueError('invalid_bundle_input')
        source=base64.b64decode(encoded,validate=True)
        split=_split_input(source)
        if _canonical(bundle['split'])!=_canonical(split):
            raise ValueError('bundle_mismatch')
        output={'state':'verified_recomputation_only','inputSha256':split['inputSha256'],
                'candidates':split['sourceRows'],'provenance':'caller_asserted_unverified',
                'trainingFeatureEligible':False}
    else:
        split=_split_input(raw)
        output=split if not args else {'artifactType':'rating_research_input_bundle_v1',
            'rawInputBase64':base64.b64encode(raw).decode('ascii'),'split':split,
            'trainingFeatureEligible':False,'provenance':'caller_asserted_unverified'}
    serialized=json.dumps(output,separators=(',',':'),allow_nan=False)
    if args==['--bundle'] and len(serialized.encode('utf8'))>MAX_BUNDLE_BYTES:
        raise ValueError('bundle_limit_exceeded')
    print(serialized)


if __name__ == '__main__':
    try: main()
    except (ValueError,TypeError,UnicodeError,json.JSONDecodeError,RecursionError) as error:
        print('research split unavailable: '+str(error),file=sys.stderr)
        sys.exit(2)
