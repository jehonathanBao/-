"""Resumable public Binance USD-M minute archive and UTC interval materializer.

No credentials or trading endpoints. Raw official ZIPs and CHECKSUMs are retained;
missing archive months use rate-limited public REST. Manifest progress is atomic.
"""
from __future__ import annotations

import argparse
import concurrent.futures
import csv
from datetime import datetime, timezone
import gzip
import hashlib
import io
import json
import math
from pathlib import Path
import shutil
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile

MINUTE = 60_000
INTERVALS = {'1m': 1, '5m': 5, '15m': 15, '30m': 30, '1h': 60, '4h': 240, '1d': 1440}
FIRST_DAYS = {'BTCUSDT': '2019-09-08', 'ETHUSDT': '2019-11-27'}
BASE = 'https://data.binance.vision/data/futures/um'
REST = 'https://fapi.binance.com/fapi/v1/klines'


def epoch(value: str) -> int:
    return int(datetime.fromisoformat(value).replace(tzinfo=timezone.utc).timestamp() * 1000)


def month_bounds(month: str) -> tuple[int, int]:
    year, number = map(int, month.split('-'))
    return epoch(month + '-01'), epoch(f'{year + (number == 12):04d}-{number % 12 + 1:02d}-01')


def months_between(start: int, end: int) -> list[str]:
    current = datetime.fromtimestamp(start / 1000, timezone.utc).strftime('%Y-%m')
    result = []
    while month_bounds(current)[0] <= end:
        result.append(current)
        current = datetime.fromtimestamp(month_bounds(current)[1] / 1000, timezone.utc).strftime('%Y-%m')
    return result


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def atomic_write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + '.part')
    temporary.write_bytes(data)
    temporary.replace(path)


def parse_row(raw: list[str | int | float]) -> list[int | float]:
    stamp = int(raw[0])
    if stamp >= 10**15:
        stamp //= 1000
    row = [stamp, *[float(raw[i]) for i in (1, 2, 3, 4, 5, 7)], int(raw[8]), float(raw[9]), float(raw[10])]
    if stamp % MINUTE or not all(math.isfinite(v) for v in row):
        raise ValueError('non-finite or misaligned row')
    _, opening, high, low, close, volume, quote, trades, buy, buy_quote = row
    if min(opening, high, low, close) <= 0 or low > min(opening, close) or high < max(opening, close) or low > high:
        raise ValueError('invalid OHLC')
    if min(volume, quote, trades, buy, buy_quote) < 0 or buy > volume * 1.000000001 or buy_quote > quote * 1.000000001:
        raise ValueError('invalid volume')
    return row


def validate_rows(rows: list[list], start: int, end: int) -> list[dict]:
    previous = None
    gaps = []
    for row in rows:
        stamp = row[0]
        if not start <= stamp < end:
            raise ValueError('row outside requested month')
        if previous is not None:
            if stamp <= previous:
                raise ValueError('duplicate or unordered minute')
            if stamp != previous + MINUTE:
                gaps.append({'fromTime': previous + MINUTE, 'toTime': stamp - MINUTE, 'missingMinutes': (stamp - previous) // MINUTE - 1})
        previous = stamp
    return gaps


def aggregate(rows: list[list], minutes: int, closed_end: int, *, allow_initial_partial: bool = False) -> list[list]:
    step = minutes * MINUTE
    result = []
    bucket = []
    def finish() -> None:
        if not bucket:
            return
        stamp = bucket[0][0] // step * step
        if stamp + step > closed_end:
            return
        if len(bucket) != minutes and not (allow_initial_partial and bucket[0][0] == rows[0][0]):
            return
        # Never invent a candle spanning missing internal minute observations.
        if any(b[0] - a[0] != MINUTE for a, b in zip(bucket, bucket[1:])):
            return
        result.append([stamp, bucket[0][1], max(r[2] for r in bucket), min(r[3] for r in bucket), bucket[-1][4],
                       sum(r[5] for r in bucket), sum(r[6] for r in bucket), sum(r[7] for r in bucket),
                       sum(r[8] for r in bucket), sum(r[9] for r in bucket)])
    for row in rows:
        if bucket and row[0] // step != bucket[0][0] // step:
            finish()
            bucket = []
        bucket.append(row)
    finish()
    return result


class PublicClient:
    """Bounded retry and shared REST throttle for both symbol workers."""
    def __init__(self) -> None:
        self.lock = threading.Lock()
        self.last_rest = 0.0

    def get(self, url: str, *, missing_ok: bool = False) -> bytes | None:
        for attempt in range(5):
            if url.startswith(REST):
                with self.lock:
                    time.sleep(max(0, .36 - (time.monotonic() - self.last_rest)))
                    self.last_rest = time.monotonic()
            try:
                request = urllib.request.Request(url, headers={'User-Agent': 'public-history-archive/1'})
                with urllib.request.urlopen(request, timeout=60) as response:
                    return response.read()
            except urllib.error.HTTPError as error:
                if error.code == 404 and missing_ok:
                    return None
                if error.code not in (418, 429, 500, 502, 503, 504):
                    raise
                if attempt == 4:
                    raise
            except (OSError, TimeoutError):
                if attempt == 4:
                    raise
            time.sleep(min(30, 2 ** attempt))
        raise RuntimeError('unreachable retry state')

    def rest_rows(self, symbol: str, start: int, end: int, cache: Path, *, interval: str = '1m') -> list[list]:
        result = []
        cursor = start
        while cursor < end:
            target = cache / f'{cursor}-{end}.json'
            if target.exists():
                body = target.read_bytes()
            else:
                query = urllib.parse.urlencode({'symbol': symbol, 'interval': interval, 'startTime': cursor, 'endTime': end - 1, 'limit': 1500})
                body = self.get(REST + '?' + query)
                atomic_write(target, body)
            raw = json.loads(body)
            if not isinstance(raw, list):
                raise ValueError('REST response is not a candle array')
            if not raw:
                break
            batch = [parse_row(r) for r in raw]
            if batch[0][0] < cursor or batch[-1][0] >= end:
                raise ValueError('REST returned out-of-range candles')
            result.extend(batch)
            cursor = batch[-1][0] + INTERVALS[interval] * MINUTE
        return result

    def archive_rows(self, symbol: str, month: str, raw_root: Path) -> list[list] | None:
        name = f'{symbol}-1m-{month}.zip'
        path = raw_root / symbol / name
        checksum_path = path.with_suffix('.zip.CHECKSUM')
        url = f'{BASE}/monthly/klines/{symbol}/1m/{name}'
        checksum = checksum_path.read_bytes() if checksum_path.exists() else self.get(url + '.CHECKSUM', missing_ok=True)
        if checksum is None:
            return None
        expected = checksum.decode('ascii').split()[0]
        if len(expected) != 64 or any(c not in '0123456789abcdefABCDEF' for c in expected):
            raise ValueError('invalid official checksum')
        body = path.read_bytes() if path.exists() else self.get(url)
        if digest(body) != expected.lower():
            raise ValueError('official archive checksum mismatch: ' + name)
        if not path.exists():
            atomic_write(path, body)
        if not checksum_path.exists():
            atomic_write(checksum_path, checksum)
        with zipfile.ZipFile(io.BytesIO(body)) as archive:
            members = archive.namelist()
            if len(members) != 1 or not members[0].endswith('.csv'):
                raise ValueError('unexpected ZIP members')
            with archive.open(members[0]) as stream:
                reader = csv.reader(io.TextIOWrapper(stream, encoding='utf-8-sig'))
                first = next(reader, None)
                if first is None:
                    raise ValueError('empty archive')
                if first[0] == 'open_time':
                    rows = []
                else:
                    rows = [parse_row(first)]
                rows.extend(parse_row(r) for r in reader if r)
        return rows


def merge_native_buckets(output: list[list], native: list[list], step: int, closed_end: int) -> list[list]:
    """Use official native candles for buckets affected by unavailable minute data."""
    merged = {row[0]: row for row in output}
    for row in native:
        if row[0] % step or row[0] + step > closed_end:
            raise ValueError('native candle is misaligned or not yet closed')
        merged[row[0]] = row
    return [merged[stamp] for stamp in sorted(merged)]


def recover_native_gaps(root: Path, client: PublicClient | None = None) -> dict:
    """Reconcile only affected native buckets, retaining the unavailable 1m evidence."""
    client = client or PublicClient()
    manifest = json.loads((root / 'manifest.json').read_text())
    closed_end = manifest['requestedThroughTime'] + MINUTE
    for symbol, state in manifest['symbols'].items():
        recovery = []
        for interval, minutes in INTERVALS.items():
            if minutes == 1:
                continue
            step = minutes * MINUTE
            starts = set()
            for gap in state.get('gaps', []):
                starts.update(range(gap['fromTime'] // step * step, gap['toTime'] // step * step + step, step))
            by_month = {}
            for stamp in sorted(starts):
                if stamp + step > closed_end:
                    continue
                native = client.rest_rows(symbol, stamp, stamp + step,
                    root / 'raw' / symbol / 'native' / interval, interval=interval)
                if not native:
                    recovery.append({'interval': interval, 'bucketTime': stamp, 'status': 'unavailable', 'source': 'public_rest_native_interval'})
                    continue
                if len(native) != 1 or native[0][0] != stamp:
                    raise ValueError('unexpected native gap response')
                month = datetime.fromtimestamp(stamp / 1000, timezone.utc).strftime('%Y-%m')
                by_month.setdefault(month, []).extend(native)
                recovery.append({'interval': interval, 'bucketTime': stamp, 'status': 'recovered', 'source': 'public_rest_native_interval'})
            entry = state['intervals'].get(interval)
            if not entry:
                continue
            for month, native in by_month.items():
                item = next(item for item in entry['months'] if item['month'] == month)
                output = json.loads(gzip.decompress((root / item['file']).read_bytes()))
                output = merge_native_buckets(output, native, step, closed_end)
                canonical = json.dumps(output, separators=(',', ':'), allow_nan=False).encode()
                encoded = gzip.compress(canonical, compresslevel=5, mtime=0)
                atomic_write(root / item['file'], encoded)
                item.update(firstTime=output[0][0], lastTime=output[-1][0], count=len(output), sha256=digest(encoded), contentSha256=digest(canonical))
                checkpoint = state['completedMonths'][month]
                checkpoint['files'] = [item if old['file'] == item['file'] else old for old in checkpoint['files']]
            if by_month:
                entry.update(firstTime=entry['months'][0]['firstTime'], lastTime=entry['months'][-1]['lastTime'], count=sum(item['count'] for item in entry['months']))
        state['nativeGapRecovery'] = recovery
    manifest['generatedAtMs'] = int(time.time() * 1000)
    atomic_write(root / 'manifest.json', json.dumps(manifest, separators=(',', ':'), allow_nan=False).encode())
    return manifest


def build_overviews(root: Path) -> dict:
    """Publish small daily overview files without rewriting source partitions."""
    manifest = json.loads((root / 'manifest.json').read_text())
    for symbol, state in manifest['symbols'].items():
        entry = state['intervals'].get('1d')
        if not entry:
            continue
        rows = []
        previous = None
        for item in entry['months']:
            body = (root / item['file']).read_bytes()
            if digest(body) != item['sha256']:
                raise ValueError('overview source compressed checksum mismatch')
            content = gzip.decompress(body)
            if digest(content) != item['contentSha256']:
                raise ValueError('overview source content checksum mismatch')
            partition = json.loads(content)
            if len(partition) != item['count'] or not partition or partition[0][0] != item['firstTime'] or partition[-1][0] != item['lastTime']:
                raise ValueError('overview source count or bounds mismatch')
            for row in partition:
                if len(row) != 10 or not all(isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v) for v in row):
                    raise ValueError('invalid overview row')
                if row[0] % entry['stepMs'] or (previous is not None and row[0] <= previous):
                    raise ValueError('overview source timestamps unordered or misaligned')
                previous = row[0]
                rows.append(row)
                if len(rows) > 50_000:
                    raise ValueError('daily overview exceeds 50000 rows')
        if len(rows) != entry['count'] or not rows or rows[0][0] != entry['firstTime'] or rows[-1][0] != entry['lastTime']:
            raise ValueError('overview total count or bounds mismatch')
        canonical = json.dumps(rows, separators=(',', ':'), allow_nan=False).encode()
        encoded = gzip.compress(canonical, compresslevel=5, mtime=0)
        relative = f'{symbol}/1d/all.json.gz'
        target = root / relative
        if not target.exists() or digest(target.read_bytes()) != digest(encoded):
            atomic_write(target, encoded)
        entry['overview'] = {'month': 'all', 'file': relative, 'count': len(rows), 'firstTime': rows[0][0],
                             'lastTime': rows[-1][0], 'sha256': digest(encoded), 'contentSha256': digest(canonical)}
    manifest['generatedAtMs'] = int(time.time() * 1000)
    atomic_write(root / 'manifest.json', json.dumps(manifest, separators=(',', ':'), allow_nan=False).encode())
    return manifest


class Archive:
    def __init__(self, root: Path, symbols: list[str], cutoff: int) -> None:
        self.root = root
        self.root.mkdir(parents=True, exist_ok=True)
        self.client = PublicClient()
        self.lock = threading.Lock()
        self.cutoff = cutoff
        path = root / 'manifest.json'
        self.manifest = json.loads(path.read_text()) if path.exists() else {'version': 1, 'source': 'binance_usdm', 'symbols': {}}
        self.manifest.update(status='running', requestedStartTime=epoch('2019-01-01'), requestedThroughTime=cutoff - MINUTE,
                             rowFields=['time','open','high','low','close','volumeBase','volumeQuote','tradeCount','buyBase','buyQuote'], failures=[])
        for symbol in symbols:
            self.manifest['symbols'].setdefault(symbol, {'intervals': {}, 'gaps': []})
        self.save()

    def save(self) -> None:
        self.manifest['generatedAtMs'] = int(time.time() * 1000)
        atomic_write(self.root / 'manifest.json', json.dumps(self.manifest, separators=(',', ':'), allow_nan=False).encode())

    def run_symbol(self, symbol: str) -> None:
        first = epoch(FIRST_DAYS[symbol])
        query = urllib.parse.urlencode({'symbol': symbol, 'interval': '1m', 'startTime': first, 'limit': 1})
        discovery = json.loads(self.client.get(REST + '?' + query))
        if not discovery or not isinstance(discovery, list):
            raise ValueError('unable to determine actual first minute')
        first = parse_row(discovery[0])[0]
        prior = None
        all_gaps = []
        for month in months_between(first, self.cutoff - MINUTE):
            if shutil.disk_usage(self.root).free < 5 * 1024**3:
                raise RuntimeError('disk guard: less than 5 GiB available')
            start, end = month_bounds(month)
            end = min(end, self.cutoff)
            start = max(start, first)
            # Immutable completed months can be reused only after every emitted hash verifies.
            with self.lock:
                state = self.manifest['symbols'][symbol]
                checkpoint = state.get('completedMonths', {}).get(month)
            if checkpoint and checkpoint['endExclusive'] == end and all(
                (self.root / item['file']).exists() and digest((self.root / item['file']).read_bytes()) == item['sha256']
                for item in checkpoint['files']):
                rows = json.loads(gzip.decompress((self.root / checkpoint['files'][0]['file']).read_bytes()))
                source = checkpoint['source']
            else:
                rows = self.client.archive_rows(symbol, month, self.root / 'raw') if end == month_bounds(month)[1] else None
                source = 'official_monthly_sha256' if rows is not None else 'public_rest'
                if rows is None:
                    rows = self.client.rest_rows(symbol, start, end, self.root / 'raw' / symbol / 'rest')
            gaps = validate_rows(rows, start, end)
            if not rows:
                raise ValueError(f'no candles for {symbol} {month}')
            expected_start = prior + MINUTE if prior is not None else start
            if rows[0][0] > expected_start:
                gaps.insert(0, {'fromTime': expected_start, 'toTime': rows[0][0] - MINUTE, 'missingMinutes': (rows[0][0] - expected_start) // MINUTE})
            if rows[-1][0] + MINUTE < end:
                gaps.append({'fromTime': rows[-1][0] + MINUTE, 'toTime': end - MINUTE, 'missingMinutes': (end - rows[-1][0]) // MINUTE - 1})
            prior = rows[-1][0]
            all_gaps.extend(gaps)
            files = []
            updates = {}
            for interval, minutes in INTERVALS.items():
                output = rows if minutes == 1 else aggregate(rows, minutes, end, allow_initial_partial=start == first)
                if not output:
                    continue
                relative = f'{symbol}/{interval}/{month}.json.gz'
                canonical = json.dumps(output, separators=(',', ':'), allow_nan=False).encode()
                encoded = gzip.compress(canonical, compresslevel=5, mtime=0)
                target = self.root / relative
                if not target.exists() or digest(target.read_bytes()) != digest(encoded):
                    atomic_write(target, encoded)
                item = {'month': month, 'file': relative, 'firstTime': output[0][0], 'lastTime': output[-1][0], 'count': len(output), 'sha256': digest(encoded), 'contentSha256': digest(canonical)}
                files.append(item)
                updates[interval] = item
            with self.lock:
                state = self.manifest['symbols'][symbol]
                for interval, item in updates.items():
                    entry = state['intervals'].setdefault(interval, {'stepMs': INTERVALS[interval] * MINUTE, 'months': []})
                    entry['months'] = sorted([m for m in entry['months'] if m['month'] != month] + [item], key=lambda m: m['month'])
                    entry.update(firstTime=entry['months'][0]['firstTime'], lastTime=entry['months'][-1]['lastTime'], count=sum(m['count'] for m in entry['months']))
                state.update(firstTime=state['intervals']['1m']['firstTime'], lastTime=rows[-1][0], gaps=all_gaps,
                             missingMinutes=sum(g['missingMinutes'] for g in all_gaps), availableFromTime=first,
                             unavailableBeforeReason='USD-M perpetual instrument not yet listed')
                state.setdefault('completedMonths', {})[month] = {'endExclusive': end, 'source': source, 'files': files}
                self.save()
            print(json.dumps({'symbol': symbol, 'month': month, 'rows': len(rows), 'source': source, 'gaps': len(gaps)}), flush=True)

    def run(self, symbols: list[str]) -> bool:
        with concurrent.futures.ThreadPoolExecutor(max_workers=2) as pool:
            futures = {pool.submit(self.run_symbol, symbol): symbol for symbol in symbols}
            for future in concurrent.futures.as_completed(futures):
                try:
                    future.result()
                except Exception as error:
                    with self.lock:
                        self.manifest['failures'].append({'symbol': futures[future], 'error': str(error)})
                        self.save()
        if not self.manifest['failures']:
            try:
                self.manifest = recover_native_gaps(self.root, self.client)
                self.manifest = build_overviews(self.root)
            except Exception as error:
                self.manifest['failures'].append({'stage': 'native_gap_recovery', 'error': str(error)})
        with self.lock:
            failures = self.manifest['failures']
            gaps = any(self.manifest['symbols'][s].get('missingMinutes', 0) for s in symbols)
            self.manifest['status'] = 'failed' if failures else 'complete_with_gaps' if gaps else 'complete'
            self.save()
        return not failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--symbols', nargs='+', choices=sorted(FIRST_DAYS), default=sorted(FIRST_DAYS))
    parser.add_argument('--build-overviews', action='store_true', help='Build compact daily overview files from existing verified partitions')
    parser.add_argument('--repair-native-gaps', action='store_true', help='Reconcile existing archive native candles around minute gaps')
    parser.add_argument('--through-ms', type=int, help='Exclusive UTC minute boundary; default latest closed minute')
    args = parser.parse_args()
    if args.build_overviews:
        manifest = build_overviews(args.root)
        print(json.dumps({'status': manifest['status'], 'overviews': {symbol: state['intervals'].get('1d', {}).get('overview') for symbol, state in manifest['symbols'].items()}}))
        return 0
    if args.repair_native_gaps:
        manifest = recover_native_gaps(args.root)
        print(json.dumps({'status': manifest['status'], 'nativeGapRecovery': {symbol: state.get('nativeGapRecovery') for symbol, state in manifest['symbols'].items()}}))
        return 0
    cutoff = args.through_ms or int(time.time() * 1000) // MINUTE * MINUTE
    if cutoff % MINUTE or cutoff > int(time.time() * 1000) // MINUTE * MINUTE:
        parser.error('through-ms must be a closed UTC minute boundary')
    return 0 if Archive(args.root, args.symbols, cutoff).run(args.symbols) else 1


if __name__ == '__main__':
    raise SystemExit(main())
