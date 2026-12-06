"""Three-horizon paper contracts; synthetic sampler rows, never real receipts."""
import json
import sqlite3
import unittest

import behavior_trader_context as research


NOW = 1_800_000_000_000


class PaperHorizons(unittest.TestCase):
    def setUp(self):
        self.connection = sqlite3.connect(':memory:')
        research.initialize(self.connection, NOW)

    def tearDown(self):
        self.connection.close()

    def test_new_admission_preserves_three_delay_clocks_and_creates_only_short_supplements(self):
        frozen = research.protocol(self.connection)
        research.admit(self.connection, 'p', 'new', 'bullish', NOW, {})
        self.assertTrue(research.exists(self.connection, 'contract_trader_context_research_paper_horizons'),
                        'The original 900s primary must have separate forward-only 60/300s observations')
        rows = self.connection.execute('SELECT delay_ms,horizon_sec,clock_ms,horizon_end_ms '
                                       'FROM contract_trader_context_research_paper_horizons '
                                       'ORDER BY delay_ms,horizon_sec').fetchall()
        self.assertEqual(rows, [(delay, horizon, NOW + delay, NOW + delay + horizon * 1000)
                                for delay in (500, 2000, 5000) for horizon in (60, 300)])
        self.assertEqual(research.protocol(self.connection), frozen)
        self.assertFalse(research.exists(self.connection, 'contract_trader_context_anchors'))

    def test_real_worker_can_finish_one_minute_without_finishing_fifteen_minutes(self):
        research.admit(self.connection, 'p', 'new', 'bullish', NOW, {})
        self.connection.execute('CREATE TABLE tof_alert_price_observations('
                                'reference_source TEXT,source_ts_ms INTEGER,received_at_ms INTEGER,price REAL)')
        self.connection.executemany('INSERT INTO tof_alert_price_observations VALUES(?,?,?,?)',
                                    [('monitor_btc_composite_mid', NOW + offset, NOW + offset,
                                      100_000 + offset / 1000) for offset in range(0, 70_001, 2500)])
        self.connection.commit()
        research.tick(self.connection, NOW + 71_000)
        paper = research.report(self.connection, NOW + 72_000)['paper']
        self.assertEqual(len(paper), 3)
        for row in paper:
            self.assertIn('horizons', row, 'Paper report must expose each mature horizon independently')
            horizons = {x['horizon_sec']: x for x in row['horizons']}
            self.assertEqual(set(horizons), {60, 300, 900})
            self.assertEqual(horizons[60]['complete'], 1)
            self.assertIsNotNone(horizons[60]['mfe_mean_usd'])
            self.assertEqual((horizons[300]['pending'], horizons[900]['pending']), (1, 1))
            self.assertEqual(row['complete'], 0, 'The existing 15m primary must remain pending')

    def test_old_completed_primary_cannot_be_backfilled_into_short_term_successes(self):
        self.connection.execute('INSERT INTO contract_trader_context_research_admissions VALUES(?,?,?,?,?,?)',
                                ('p', 'old', 'bullish', NOW, 'accepted', '{}'))
        old = dict(status='complete', first_touch='favorable', mfe_usd=700, mae_usd=0,
                   evaluated_at_ms=NOW + 1_000_000, evaluation_version='trader_context_paper_path_v1')
        self.connection.execute('INSERT INTO contract_trader_context_research_paper VALUES(?,?,?,?,?,?)',
                                ('p', 'old', 2000, NOW + 2000, 'complete', json.dumps(old)))
        paper = research.report(self.connection, NOW + 1_100_000)['paper'][0]
        self.assertIn('horizons', paper)
        horizons = {x['horizon_sec']: x for x in paper['horizons']}
        self.assertEqual((horizons[60]['unknown'], horizons[300]['unknown']), (1, 1))
        self.assertIsNone(horizons[60]['primary_rate'])
        self.assertEqual((paper['primary_rate'], horizons[900]['primary_rate']), (1, 1))


if __name__ == '__main__':
    unittest.main()
