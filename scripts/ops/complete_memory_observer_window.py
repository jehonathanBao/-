"""Record one read-only sample after an existing 1440-minute observer finishes."""
import datetime as dt
import importlib.util
import json
import os
import pathlib
import sys
import time

REVISION = '25932cdf8098d9af57a718e5da796fe1be023c69015b18e43f44c28db2559e69'
WORK = pathlib.Path('/opt/toxic-order-monitor-rs/.runtime/sre-memory-diag-25932cdf-20261111-backend')
SOURCE = WORK/'server-observer.jsonl'
TAIL = WORK/'server-observer-tail.jsonl'

def identity(row):
    return row.get('containerId'), row.get('startedAt'), row.get('restart')

def target_time(first):
    at = dt.datetime.fromisoformat(first['at'])
    if at.tzinfo is None:
        raise ValueError('first sample has no timezone')
    return at.timestamp() + 24 * 3600 + 0.1

def validate(rows, sample):
    if len(rows) != 1440 or any(row.get('index') != i for i, row in enumerate(rows)):
        raise ValueError('original observer did not finish its expected samples')
    first = rows[0]
    expected = identity(first)
    if any(value is None for value in expected):
        raise ValueError('original generation missing')
    if any(identity(row) != expected or row.get('sameGeneration') is not True or
           row.get('revisionMatches') is not True for row in rows):
        raise ValueError('original samples are not from one verified generation')
    if identity(sample) != expected or (sample.get('healthz') or {}).get('sourceRevision') != REVISION:
        raise ValueError('generation or revision changed')
    if dt.datetime.fromisoformat(sample['at']).timestamp() < target_time(first) - 0.1:
        raise ValueError('sample was taken before the 24-hour boundary')
    return dict(sample, index=1440, sameGeneration=True, revisionMatches=True)

def main():
    if WORK.is_symlink() or not WORK.is_dir() or SOURCE.is_symlink() or not SOURCE.is_file() or TAIL.exists():
        raise SystemExit('unsafe observer path or existing tail')
    with SOURCE.open(encoding='utf8') as source:
        first = json.loads(source.readline())
    if first.get('index') != 0 or first.get('revisionMatches') is not True:
        raise SystemExit('invalid original observer')
    deadline = target_time(first)
    # Bound the helper even if the wall clock moves backwards unexpectedly.
    remaining = max(0.0, deadline - time.time())
    if remaining > 24 * 3600 + 60:
        raise SystemExit('unexpected target time')
    end = time.monotonic() + remaining + 300
    while time.time() < deadline:
        if time.monotonic() >= end:
            raise SystemExit('clock did not reach expected boundary')
        time.sleep(min(300, max(0.1, deadline - time.time())))
    rows = [json.loads(line) for line in SOURCE.read_text(encoding='utf8').splitlines()]
    spec = importlib.util.spec_from_file_location('observer', WORK/'server-observer.py')
    observer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(observer)
    result = validate(rows, observer.sample())
    fd = os.open(TAIL, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w', encoding='utf8') as output:
        output.write(json.dumps(result, separators=(',', ':')) + '\n')
    print('24-hour boundary sample recorded', flush=True)

if __name__ == '__main__':
    main()
