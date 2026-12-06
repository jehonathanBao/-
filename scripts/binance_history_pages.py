"""Materialize bounded, read-only pages from checksum-verified Binance archives."""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def packed(value: object) -> bytes:
    return json.dumps(value, separators=(',', ':'), allow_nan=False).encode()


def atomic_write(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + '.pages-tmp')
    temporary.write_bytes(data)
    os.replace(temporary, path)


def write_scoped_manifests(root: Path, manifest: dict) -> None:
    for symbol, state in manifest['symbols'].items():
        if symbol not in ['BTCUSDT', 'ETHUSDT']: raise ValueError('invalid symbol')
        for interval, info in state['intervals'].items():
            if interval not in ['1m', '5m', '15m', '30m', '1h', '4h', '1d']: raise ValueError('invalid interval')
            scoped = {key: manifest[key] for key in ['version', 'source', 'status']}
            scoped['symbols'] = {symbol: {'intervals': {interval: info}}}
            target = root / symbol / interval / 'manifest.json.gz'
            data = gzip.compress(packed(scoped), compresslevel=6, mtime=0)
            if not target.exists() or target.read_bytes() != data: atomic_write(target, data)


def build_pages(root: Path, page_size: int = 500, min_free: int = 5 * 1024**3) -> dict:
    root = root.resolve()
    if not 1 <= page_size <= 500: raise ValueError('invalid page size')
    original = (root / 'manifest.json').read_bytes()
    manifest = json.loads(original)
    if manifest.get('version') != 1 or manifest.get('source') != 'binance_usdm' or manifest.get('failures'):
        raise ValueError('archive not ready')
    processed = 0
    for symbol, state in manifest['symbols'].items():
        if symbol not in ['BTCUSDT', 'ETHUSDT']: raise ValueError('invalid symbol')
        for interval, info in state['intervals'].items():
            if interval not in ['1m', '5m', '15m', '30m', '1h', '4h', '1d']: raise ValueError('invalid interval')
            for entry in info['months']:
                if shutil.disk_usage(root).free < min_free: raise RuntimeError('disk guard')
                month = entry['month']
                if not re.fullmatch(r'\d{4}-\d{2}', month): raise ValueError('invalid month path')
                prefix = f'{symbol}/{interval}/{month}'
                if entry['file'] != prefix + '.json.gz': raise ValueError('invalid source path')
                source = root / entry['file']
                if not source.resolve().is_relative_to(root) or source.is_symlink(): raise ValueError('invalid source path')
                compressed = source.read_bytes()
                if digest(compressed) != entry['sha256']: raise ValueError('source checksum mismatch')
                rows = json.loads(gzip.decompress(compressed))
                if not rows or len(rows) != entry['count'] or rows[0][0] != entry['firstTime'] or rows[-1][0] != entry['lastTime']:
                    raise ValueError('source count or bounds mismatch')
                metadata = []
                for start in range(0, len(rows), page_size):
                    page = rows[start:start + page_size]
                    filename = f'{prefix}.p{start // page_size:03d}.json.gz'
                    data = gzip.compress(packed(page), compresslevel=6, mtime=0)
                    target = root / filename
                    if not target.exists() or digest(target.read_bytes()) != digest(data): atomic_write(target, data)
                    metadata.append({'file': filename, 'count': len(page), 'firstTime': page[0][0], 'lastTime': page[-1][0], 'sha256': digest(data)})
                index = {'version': 1, 'symbol': symbol, 'interval': interval, 'month': month, 'count': len(rows), 'pageSize': page_size, 'sourceSha256': entry['sha256'], 'pages': metadata}
                index_data = gzip.compress(packed(index), compresslevel=6, mtime=0)
                filename = prefix + '.pages.json.gz'
                target = root / filename
                if not target.exists() or target.read_bytes() != index_data: atomic_write(target, index_data)
                entry['pageIndex'] = {'file': filename, 'count': len(metadata), 'sha256': digest(index_data)}
                processed += 1
                if processed % 50 == 0: print(json.dumps({'monthsPaged': processed}), flush=True)
    manifest['pagingVersion'] = 1
    if (root / 'manifest.json').read_bytes() != original: raise RuntimeError('manifest changed during paging')
    write_scoped_manifests(root, manifest)
    if (root / 'manifest.json').read_bytes() != original: raise RuntimeError('manifest changed during paging')
    atomic_write(root / 'manifest.json', packed(manifest))
    return manifest


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    args = parser.parse_args()
    # Serial, low-priority work; archive writers are also guarded by the final
    # manifest comparison so a concurrent download cannot be overwritten.
    import fcntl
    os.nice(15)
    with (args.root / '.history-pages.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        result = build_pages(args.root)
    print(json.dumps({'paged': True, 'symbols': list(result['symbols'])}), flush=True)
    return 0


if __name__ == '__main__': raise SystemExit(main())
