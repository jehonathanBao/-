import gzip
import hashlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import binance_history_archive as archive


def raw(stamp=0):
    return [stamp, '10', '12', '9', '11', '2', stamp+59999, '21', '3', '1', '10', '0']


class ArchiveTests(unittest.TestCase):
    def test_mapping_and_microseconds(self):
        value = archive.parse_row(raw(1_700_000_040_000))
        self.assertEqual(value, [1_700_000_040_000, 10, 12, 9, 11, 2, 21, 3, 1, 10])
        self.assertEqual(archive.parse_row(raw(1_700_000_040_000_000)), value)

    def test_invalid_rows_rejected(self):
        for index, value in [(1, 'NaN'), (2, '8'), (5, '-1'), (9, '3')]:
            row = raw()
            row[index] = value
            with self.assertRaises(ValueError):
                archive.parse_row(row)

    def test_duplicate_and_gap_evidence(self):
        rows = [archive.parse_row(raw(t)) for t in (0, 120000)]
        self.assertEqual(archive.validate_rows(rows, 0, 180000)[0]['missingMinutes'], 1)
        with self.assertRaises(ValueError):
            archive.validate_rows([rows[0], rows[0]], 0, 180000)
        with self.assertRaises(ValueError):
            archive.validate_rows(rows, 0, 60000)

    def test_utc_aggregation_and_open_bucket_exclusion(self):
        rows = [archive.parse_row(raw(t*60000)) for t in range(7)]
        self.assertEqual(archive.aggregate(rows, 5, 7*60000), [[0,10,12,9,11,10,105,15,5,50]])
        self.assertEqual(archive.aggregate([rows[0],rows[2]], 5, 5*60000), [])
        self.assertEqual(archive.aggregate(rows[1:5], 5, 5*60000), [])
        self.assertEqual(len(archive.aggregate(rows[1:5], 5, 5*60000, allow_initial_partial=True)), 1)

    def test_calendar(self):
        self.assertEqual(archive.month_bounds('2020-02')[1]-archive.month_bounds('2020-02')[0], 29*86400000)
        self.assertEqual(archive.months_between(archive.epoch('2019-12-31'), archive.epoch('2020-01-01')), ['2019-12','2020-01'])

    def test_checksum_archive_headers_and_resume(self):
        memory = io.BytesIO()
        with zipfile.ZipFile(memory, 'w') as z:
            z.writestr('x.csv', 'open_time,open,high,low,close,volume,close_time,quote_volume,count,taker_buy_volume,taker_buy_quote_volume,ignore\n'+','.join(map(str,raw()))+'\n')
        body = memory.getvalue()
        checksum = (hashlib.sha256(body).hexdigest()+'  file.zip').encode()
        with tempfile.TemporaryDirectory() as directory:
            client = archive.PublicClient()
            with patch.object(client, 'get', side_effect=[checksum, body]) as fetch:
                self.assertEqual(len(client.archive_rows('BTCUSDT','2020-01',Path(directory))),1)
                self.assertEqual(fetch.call_count,2)
            with patch.object(client, 'get', side_effect=AssertionError('unexpected download')):
                self.assertEqual(len(client.archive_rows('BTCUSDT','2020-01',Path(directory))),1)
            next(Path(directory).rglob('*.zip')).write_bytes(b'corrupt')
            with self.assertRaises(ValueError):
                client.archive_rows('BTCUSDT','2020-01',Path(directory))

    def test_missing_minute_preserves_official_native_daily_candle(self):
        first = archive.epoch('2019-09-08')
        minute_rows = [archive.parse_row(raw(first)), archive.parse_row(raw(first+120000))]
        self.assertEqual(archive.aggregate(minute_rows, 1440, first+86400000, allow_initial_partial=True), [])
        official_day = archive.parse_row(raw(first))
        official_day[5] = 100
        restored = archive.merge_native_buckets([], [official_day], 86400000, first+86400000)
        self.assertEqual(restored, [official_day])
        self.assertEqual(len(minute_rows), 2)
        self.assertEqual(archive.merge_native_buckets(restored, [official_day], 86400000, first+86400000), restored)
        with self.assertRaises(ValueError):
            archive.merge_native_buckets([], [official_day], 86400000, first+60000)

    def test_native_gap_recovery_updates_files_hashes_and_provenance(self):
        first = archive.epoch('2019-09-08')
        gap = first + 19*3600000
        later_day = archive.parse_row(raw(first+86400000))
        original = gzip.compress(json.dumps([later_day]).encode())
        item = {'month':'2019-09','file':'BTCUSDT/1d/2019-09.json.gz','count':1,'firstTime':later_day[0],'lastTime':later_day[0], 'sha256':archive.digest(original)}
        manifest = {'requestedThroughTime':first+2*86400000-60000,'symbols':{'BTCUSDT':{'gaps':[{'fromTime':gap,'toTime':gap,'missingMinutes':1}],'intervals':{'1d':{'stepMs':86400000,'months':[item]}},'completedMonths':{'2019-09':{'files':[item]}}}}}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive.atomic_write(root/item['file'],original)
            archive.atomic_write(root/'manifest.json',json.dumps(manifest).encode())
            client = archive.PublicClient()
            def native(symbol, start, end, cache, *, interval):
                return [archive.parse_row(raw(start))]
            with patch.object(client,'rest_rows',side_effect=native):
                fixed = archive.recover_native_gaps(root,client)
                state = fixed['symbols']['BTCUSDT']
                self.assertEqual(state['intervals']['1d']['count'],2)
                self.assertEqual(state['intervals']['1d']['firstTime'],first)
                self.assertEqual(state['gaps'],manifest['symbols']['BTCUSDT']['gaps'])
                self.assertEqual(len(state['nativeGapRecovery']),6)
                repaired = (root/item['file']).read_bytes()
                self.assertEqual(archive.digest(repaired),state['intervals']['1d']['months'][0]['sha256'])
                again = archive.recover_native_gaps(root,client)
                self.assertEqual(again['symbols']['BTCUSDT']['intervals']['1d']['count'],2)
                self.assertEqual((root/item['file']).read_bytes(),repaired)

    def test_daily_overview_preserves_months_and_checks_integrity(self):
        first = archive.epoch('2020-01-31')
        originals = {}
        partitions = []
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for index, month in enumerate(('2020-01','2020-02')):
                row = archive.parse_row(raw(first+index*86400000))
                content = json.dumps([row]).encode()
                body = gzip.compress(content)
                relative = f'BTCUSDT/1d/{month}.json.gz'
                archive.atomic_write(root/relative,body)
                originals[relative] = body
                partitions.append({'month':month,'file':relative,'count':1,'firstTime':row[0],'lastTime':row[0], 'sha256':archive.digest(body),'contentSha256':archive.digest(content)})
            state = {'gaps':[{'fromTime':first,'missingMinutes':1}],'completedMonths':{'preserve':'yes'}, 'intervals':{'1d':{'stepMs':86400000,'count':2,'firstTime':first,'lastTime':first+86400000,'months':partitions}}}
            manifest = {'status':'complete_with_gaps','requestedThroughTime':first+2*86400000,'symbols':{'BTCUSDT':state}}
            archive.atomic_write(root/'manifest.json',json.dumps(manifest).encode())
            built = archive.build_overviews(root)
            result = built['symbols']['BTCUSDT']
            self.assertEqual(result['gaps'],state['gaps'])
            self.assertEqual(result['completedMonths'],state['completedMonths'])
            self.assertEqual(result['intervals']['1d']['months'],partitions)
            overview = result['intervals']['1d']['overview']
            self.assertEqual(overview['count'],2)
            compressed = (root/overview['file']).read_bytes()
            self.assertEqual(archive.digest(compressed),overview['sha256'])
            self.assertEqual(archive.digest(gzip.decompress(compressed)),overview['contentSha256'])
            for name, body in originals.items():
                self.assertEqual((root/name).read_bytes(),body)
            again = archive.build_overviews(root)
            self.assertEqual(again['symbols']['BTCUSDT']['intervals']['1d']['overview'],overview)
            (root/partitions[0]['file']).write_bytes(b'corrupt')
            with self.assertRaises(ValueError):
                archive.build_overviews(root)

    def test_manifest_hashes_and_failed_state(self):
        first = archive.epoch('2019-09-08')
        cutoff = first + 6*60000
        rows = [archive.parse_row(raw(first+i*60000)) for i in range(6)]
        with tempfile.TemporaryDirectory() as directory:
            job = archive.Archive(Path(directory), ['BTCUSDT'], cutoff)
            with patch.object(job.client, 'get', return_value=json.dumps([raw(first)]).encode()), patch.object(job.client, 'rest_rows', return_value=rows):
                self.assertTrue(job.run(['BTCUSDT']))
            manifest = json.loads((Path(directory)/'manifest.json').read_text())
            self.assertEqual(manifest['status'], 'complete')
            self.assertEqual(manifest['symbols']['BTCUSDT']['intervals']['1m']['count'], 6)
            for interval in manifest['symbols']['BTCUSDT']['intervals'].values():
                for item in interval['months']:
                    body = (Path(directory)/item['file']).read_bytes()
                    self.assertEqual(archive.digest(body),item['sha256'])
                    self.assertEqual(archive.digest(gzip.decompress(body)),item['contentSha256'])
            with patch.object(job.client, 'get', side_effect=ValueError('fixture failure')):
                self.assertFalse(job.run(['BTCUSDT']))
            self.assertEqual(json.loads((Path(directory)/'manifest.json').read_text())['status'], 'failed')

    def test_rest_pagination_and_cache(self):
        client = archive.PublicClient()
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(client,'get',side_effect=[json.dumps([raw(0),raw(60000)]).encode(),json.dumps([raw(120000)]).encode()]):
                rows = client.rest_rows('BTCUSDT',0,180000,Path(directory))
                self.assertEqual([r[0] for r in rows],[0,60000,120000])
            with patch.object(client,'get',side_effect=AssertionError('unexpected download')):
                self.assertEqual(client.rest_rows('BTCUSDT',0,180000,Path(directory)),rows)


if __name__ == '__main__':
    unittest.main()
