import gzip
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import binance_history_pages as pages


class PageTests(unittest.TestCase):
    def setup_archive(self, root):
        rows = [[stamp, 10, 12, 9, 11, 7, 70, 3, 4, 40] for stamp in [60000, 180000, 240000, 300000, 360000]]
        source = root / 'BTCUSDT/1m/2019-09.json.gz'; source.parent.mkdir(parents=True)
        raw = gzip.compress(json.dumps(rows).encode(), mtime=0); source.write_bytes(raw)
        entry = {'month': '2019-09', 'file': 'BTCUSDT/1m/2019-09.json.gz', 'count': 5, 'firstTime': 60000, 'lastTime': 360000, 'sha256': hashlib.sha256(raw).hexdigest()}
        manifest = {'version': 1, 'source': 'binance_usdm', 'status': 'complete_with_gaps', 'failures': [], 'symbols': {'BTCUSDT': {'intervals': {'1m': {'stepMs': 60000, 'months': [entry]}}}}}
        (root / 'manifest.json').write_text(json.dumps(manifest))
        return rows, source, raw

    def test_pages_preserve_original_rows_gaps_and_are_repeatable(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); rows, source, raw = self.setup_archive(root)
            result = pages.build_pages(root, page_size=2, min_free=0)
            meta = result['symbols']['BTCUSDT']['intervals']['1m']['months'][0]['pageIndex']
            index = json.loads(gzip.decompress((root / meta['file']).read_bytes()))
            actual = []
            for item in index['pages']:
                data = (root / item['file']).read_bytes()
                self.assertEqual(hashlib.sha256(data).hexdigest(), item['sha256'])
                actual.extend(json.loads(gzip.decompress(data)))
            self.assertEqual(actual, rows)
            self.assertEqual(source.read_bytes(), raw)
            scoped = json.loads(gzip.decompress((root / 'BTCUSDT/1m/manifest.json.gz').read_bytes()))
            self.assertEqual(scoped['symbols']['BTCUSDT']['intervals']['1m'], result['symbols']['BTCUSDT']['intervals']['1m'])
            self.assertEqual(index['pages'][-1]['count'], 1)
            self.assertEqual(pages.build_pages(root, page_size=2, min_free=0), result)

    def test_refuses_source_hash_mismatch_without_publishing(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); _, source, _ = self.setup_archive(root)
            before = (root / 'manifest.json').read_bytes(); source.write_bytes(b'wrong')
            with self.assertRaisesRegex(ValueError, 'checksum'):
                pages.build_pages(root, min_free=0)
            self.assertEqual((root / 'manifest.json').read_bytes(), before)

    def test_refuses_unsafe_source_paths(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); self.setup_archive(root)
            manifest = json.loads((root / 'manifest.json').read_text())
            manifest['symbols']['BTCUSDT']['intervals']['1m']['months'][0]['file'] = '../outside.gz'
            (root / 'manifest.json').write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError, 'path'):
                pages.build_pages(root, min_free=0)

    def test_does_not_overwrite_a_concurrently_changed_manifest(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); self.setup_archive(root)
            write = pages.atomic_write
            def concurrent_write(path, data):
                write(path, data)
                (root / 'manifest.json').write_text('{"changed":true}')
            with patch.object(pages, 'atomic_write', side_effect=concurrent_write):
                with self.assertRaisesRegex(RuntimeError, 'manifest changed'):
                    pages.build_pages(root, min_free=0)
            self.assertEqual((root / 'manifest.json').read_text(), '{"changed":true}')


if __name__ == '__main__': unittest.main()
