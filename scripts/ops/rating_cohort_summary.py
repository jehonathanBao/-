"""Summarize already-selected rating rows without inventing population coverage."""
import json
import sys

MAX_ROWS = 10_000
MAX_INPUT_BYTES = 4 * 1024 * 1024


def _identity(value):
    return isinstance(value, str) and bool(value) and value == value.strip() and len(value.encode('utf8')) <= 256


def summarize(rows, *, truncated=False):
    if not isinstance(rows, list) or len(rows) > MAX_ROWS or not isinstance(truncated, bool):
        raise ValueError('invalid sample or truncation flag')
    versions = {}
    seen = set()
    episodes = {}
    for row in rows:
        if not isinstance(row, dict):
            raise ValueError('invalid rating row')
        event, version, grade, state = (row.get(k) for k in ('eventId','gradeVersion','grade','state'))
        episode = row.get('episodeId')
        if not _identity(event) or not _identity(version) or grade not in ('C','B','A','S') or state not in ('confirmed','provisional','evidence_insufficient'):
            raise ValueError('invalid rating identity, grade or state')
        if episode is not None and not _identity(episode):
            raise ValueError('invalid episode identity')
        identity = (event, version)
        if identity in seen:
            raise ValueError('duplicate event and version')
        seen.add(identity)
        group = versions.setdefault(version, {'sampleRows':0,'confirmedGrades':{},'provisional':0,'unrated':0,
                                               'missingEpisodeIds':0,'uniqueEpisodeIds':0,'independentEpisodes':None})
        episodes.setdefault(version, set())
        group['sampleRows'] += 1
        if state == 'confirmed':
            group['confirmedGrades'][grade] = group['confirmedGrades'].get(grade, 0) + 1
        elif state == 'provisional':
            group['provisional'] += 1
        else:
            group['unrated'] += 1
        if episode is None:
            group['missingEpisodeIds'] += 1
        else:
            episodes[version].add(episode)
    for version, group in versions.items():
        group['uniqueEpisodeIds'] = len(episodes[version])
        group['confirmedGrades'] = dict(sorted(group['confirmedGrades'].items()))
    return {'sampleRows':len(rows),'truncated':truncated,'populationComplete':False,
            'populationCompleteReason':'selection_scope_not_proven','versions':dict(sorted(versions.items()))}


def main():
    data = sys.stdin.buffer.read(MAX_INPUT_BYTES + 1)
    if len(data) > MAX_INPUT_BYTES:
        raise ValueError('input limit exceeded')
    value = json.loads(data)
    if not isinstance(value, dict) or set(value) != {'rows','truncated'}:
        raise ValueError('expected rows and truncation flag')
    print(json.dumps(summarize(value['rows'], truncated=value['truncated']), separators=(',',':')))


if __name__ == '__main__':
    try:
        main()
    except (ValueError, TypeError, UnicodeError, json.JSONDecodeError) as error:
        print('rating summary unavailable: ' + str(error), file=sys.stderr)
        sys.exit(2)
