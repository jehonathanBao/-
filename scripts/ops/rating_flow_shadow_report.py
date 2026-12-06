"""Bounded offline aggregation; caller input and sample selection remain unverified."""

from collections import Counter
import hashlib
import json
import sys

from rating_cost_research import parse_research_json
from rating_flow_shadow import MAX_INPUT_BYTES, evaluate_shadow

MAX_SAMPLES = 128
MAX_BASELINES = 512


def summarize_shadow(samples, baselines, policy):
    if (not isinstance(samples, list) or not 1 <= len(samples) <= MAX_SAMPLES
            or not isinstance(baselines, list) or len(baselines) > MAX_BASELINES):
        raise ValueError('invalid_report_size')
    seen = set()
    for row in samples:
        if (not isinstance(row, dict) or not isinstance(row.get('id'), str)
                or not 0 < len(row['id']) <= 128 or row['id'] != row['id'].strip() or 'event' not in row):
            raise ValueError('invalid_sample')
        if row['id'] in seen:
            raise ValueError('duplicate_sample_identity')
        seen.add(row['id'])
    values = []
    by_window = {}
    for row in samples:
        event = row['event']
        value = evaluate_shadow(event, baselines, policy)
        values.append(value)
        window = event.get('windowSec') if isinstance(event, dict) else None
        key = str(window) if type(window) is int and window in (300, 900) else 'unknown'
        group = by_window.setdefault(key, {'samples': 0, 'observed': 0, 'responseCounts': Counter()})
        group['samples'] += 1
        group['observed'] += value['state'] == 'observed'
        group['responseCounts'][value['responseLabel']] += 1
    baseline_counts = Counter((v.get('baseline') or {}).get('state', 'not_evaluated') for v in values)
    canonical_policy = next((v['policy'] for v in values if v['state'] == 'observed'), None)
    return {'state': 'research_only',
            'observationCounts': dict(Counter(row['state'] for row in values)),
            'responseCounts': dict(Counter(row['responseLabel'] for row in values)),
            'baselineCounts': dict(baseline_counts), 'byWindowSec': by_window, 'policy': canonical_policy,
            'promotionEligible': False, 'sampleIndependence': 'not_proven',
            'selectionCoverage': 'caller_unknown', 'provenance': 'caller_asserted_unverified',
            'labelCalibration': 'unvalidated_hypothesis'}


def main():
    try:
        raw = sys.stdin.buffer.read(MAX_INPUT_BYTES + 1)
        if len(raw) > MAX_INPUT_BYTES:
            raise ValueError('input_too_large')
        value = parse_research_json(raw)
        if not isinstance(value, dict) or set(value) != {'samples', 'baselines', 'policy'}:
            raise ValueError('invalid_input_shape')
        result = summarize_shadow(value['samples'], value['baselines'], value['policy'])
        result['inputSha256'] = hashlib.sha256(raw).hexdigest()
        result['inputBytes'] = len(raw)
        print(json.dumps(result, allow_nan=False, separators=(',', ':')))
    except (ValueError, TypeError, RecursionError, OverflowError):
        print('invalid_research_input', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
