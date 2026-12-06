"""Public aggregate exports only; synthetic observations never sent anywhere."""
import csv
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest

import behavior_trader_context as research
import trader_context_report_exports as exports

NOW = 1_800_000_000_000


class ExportTables(unittest.TestCase):
    def test_actual_receipt_observed_wait_is_measured_from_its_own_ack(self):
        with sqlite3.connect(':memory:') as c:
            research.initialize(c, NOW)
            c.executescript('CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT); CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);')
            message = '123456789012345678'
            anchor = dict(platform='discord', messageId=message, caseId='synthetic', deliveryAckAtMs=NOW)
            c.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',
                      ('discord', message, 'synthetic', NOW, json.dumps(anchor)))
            for horizon in (60, 300, 900):
                result = dict(status='complete', evaluatedAtMs=NOW + horizon * 1000,
                              firstTouch='favorable', favorableFirstAtMs=NOW + 15000,
                              mfeUsd=700, maeUsd=20)
                c.execute('INSERT INTO contract_trader_context_outcomes VALUES(?,?,?,?)',
                          ('discord', message, horizon, json.dumps(result)))
            report = research.report(c, NOW + 1_000_000)
            self.assertEqual([row.get('lead_mean_ms') for row in report['actual_receipts']['horizons']], [15000] * 3)

    def test_actual_report_cli_exports_and_hashes_both_horizon_tables(self):
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / 'observations.db'
            output = Path(directory) / 'export'
            with closing(sqlite3.connect(database)) as c:
                research.initialize(c, NOW)
            ran = subprocess.run([sys.executable, str(Path(research.__file__).resolve()),
                                  'report', '--db', str(database), '--output', str(output)],
                                 capture_output=True, text=True)
            self.assertEqual(ran.returncode, 0, ran.stderr)
            manifest = json.loads((output / 'manifest.json').read_text(encoding='utf-8'))
            for name in ('paper-horizons.csv', 'actual-receipt-horizons.csv', 'strata.csv', 'actual-receipt-strata.csv', 'horizon-tables.md'):
                self.assertTrue((output / name).is_file(), name)
                self.assertIn(name, manifest)

    def test_same_report_cohort_exports_three_horizons_without_zero_filling(self):
        with sqlite3.connect(':memory:') as c, tempfile.TemporaryDirectory() as directory:
            research.initialize(c, NOW)
            research.admit(c, 'p', 'synthetic', 'bullish', NOW, {})
            report = research.report(c, NOW + 70000)
            report['actual_receipts']['messageId'] = 'private-message-must-not-export'
            exports.write_horizon_exports(report, Path(directory))
            def rows(name):
                with (Path(directory) / name).open(encoding='utf-8-sig', newline='') as f:
                    return list(csv.DictReader(f))
            paper = rows('paper-horizons.csv')
            actual = rows('actual-receipt-horizons.csv')
            self.assertEqual(len(paper), 9)
            self.assertEqual(len(actual), 3)
            self.assertEqual({int(row['horizon_sec']) for row in paper}, {60, 300, 900})
            for row in paper:
                self.assertEqual(row['n'], '1')
                self.assertEqual(row['mfe_mean_usd'], '')
                self.assertEqual(row['clock_kind'], 'paper_latency_assumption')
            self.assertTrue(all(row['clock_kind'] == 'actual_delivery_ack' for row in actual))
            text = (Path(directory) / 'horizon-tables.md').read_text(encoding='utf-8')
            self.assertIn('真实送达后', text)
            self.assertIn('模拟延迟观察', text)
            self.assertIn('尚未验证', text)
            self.assertIn('MFE', text)
            self.assertIn('MAE', text)
            for path in Path(directory).iterdir():
                self.assertNotIn('private-message-must-not-export', path.read_text(encoding='utf-8-sig'))

    def test_export_values_equal_json_and_identity_unknown_is_not_zero(self):
        with sqlite3.connect(':memory:') as c, tempfile.TemporaryDirectory() as directory:
            research.initialize(c, NOW)
            report = research.report(c, NOW)
            for row in report['actual_receipts']['horizons']:
                row.update(independent_cases=None, pending=None, unknown=None,
                           denominator_status='unavailable_identity', mfe_mean_usd=None)
            exports.write_horizon_exports(report, Path(directory))
            with (Path(directory) / 'actual-receipt-horizons.csv').open(encoding='utf-8-sig') as f:
                rows = list(csv.DictReader(f))
            self.assertEqual([row['independent_cases'] for row in rows], ['', '', ''])
            self.assertTrue(all(row['denominator_status'] == 'unavailable_identity' for row in rows))


class ReceiptStrataExport(unittest.TestCase):
    def test_export_matches_aggregate_and_masks_non_allowlisted_fields(self):
        with sqlite3.connect(':memory:') as c, tempfile.TemporaryDirectory() as directory:
            research.initialize(c,NOW)
            report=research.report(c,NOW)
            report['actual_receipts']['strata']=[dict(horizon_sec=60,split='development',direction='bullish',
                behavior_type='unknown',source_coverage='unknown',n=1,evaluable=0,pending=0,unknown=1,
                primary_rate=None,mfe_mean_usd=None,mae_mean_usd=None,clock_kind='actual_delivery_ack',
                denominator_status='complete_receipt_identity',messageId='private-do-not-export')]
            exports.write_horizon_exports(report,Path(directory))
            path=Path(directory)/'actual-receipt-strata.csv'
            with path.open(encoding='utf-8-sig',newline='') as stream:
                rows=list(csv.DictReader(stream))
            self.assertEqual(len(rows),1)
            self.assertEqual(rows[0]['unknown'],'1')
            self.assertEqual(rows[0]['primary_rate'],'')
            self.assertEqual(rows[0]['clock_kind'],'actual_delivery_ack')
            self.assertNotIn('private-do-not-export',path.read_text(encoding='utf-8-sig'))


if __name__ == '__main__':
    unittest.main()
