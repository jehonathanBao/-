"""Forward-only research contracts; entirely synthetic, never Discord."""
import json
import sqlite3
import unittest
import behavior_trader_context as r

NOW = 1_800_000_000_000


class ForwardTests(unittest.TestCase):
    def setUp(self):
        self.c = sqlite3.connect(':memory:')
        r.initialize(self.c, NOW)

    def tearDown(self):
        self.c.close()

    def test_budget_first_come_and_rejections_are_immutable(self):
        for n in range(9):
            r.admit(self.c, 'volume_closed60_v1', str(n), 'bullish', NOW + n * 900001, {'why': 'known'})
        rows = self.c.execute('SELECT status FROM contract_trader_context_research_admissions ORDER BY admitted_at_ms').fetchall()
        self.assertEqual([v[0] for v in rows], ['accepted'] * 6 + ['daily_budget'] * 3)
        r.admit(self.c, 'volume_closed60_v1', '0', 'bearish', NOW + 99999999, {'future_mfe': 9000})
        self.assertEqual(self.c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0], 9)

    def test_cluster_and_unknown_direction_never_get_extra_independent_slots(self):
        r.admit(self.c, 'p', 'a', 'bullish', NOW, {})
        r.admit(self.c, 'p', 'b', 'bullish', NOW + 1000, {})
        r.admit(self.c, 'p', 'c', 'unknown', NOW + 2000, {})
        self.assertEqual(self.c.execute('SELECT status FROM contract_trader_context_research_admissions ORDER BY admitted_at_ms').fetchall(), [('accepted',), ('direction_cluster',), ('direction_unknown',)])

    def test_new_and_legacy_momentum_rules_do_not_share_identity(self):
        b = {'flow': {'buy_btc': 100, 'sell_btc': 0, 'coverage': 1}, 'start': {'price': 100000}, 'end': {'price': 100100}}
        self.assertEqual(r.closed_policies(b), [])
        b['flow']['buy_btc'] = 600
        self.assertEqual(r.closed_policies(b), ['volume_closed60_v1', 'volume_momentum_closed60_500btc_5bps_v1'])

    def test_price_coverage_and_reference_are_causal_not_backfilled(self):
        prices = [(NOW + i * 2500, NOW + i * 2500, 100000 + i * 3) for i in range(361)]
        result = r.path_outcome(NOW, 'bullish', prices, NOW + 905000)
        self.assertEqual(result['status'], 'complete')
        self.assertEqual(result['first_touch'], 'favorable')
        self.assertGreater(result['mfe_usd'], 500)
        self.assertIsNone(result['net_profit_usd'])
        late = [(t, k + 10000, p) for t, k, p in prices]
        self.assertEqual(r.path_outcome(NOW, 'bullish', late, NOW + 950000)['status'], 'unknown')
        self.assertEqual(r.path_outcome(NOW, 'bullish', prices, NOW + 5000)['status'], 'pending')
        bad = prices[:50] + prices[90:]
        self.assertEqual(r.path_outcome(NOW, 'bullish', bad, NOW + 905000)['status'], 'unknown')

    def test_protocol_is_fixed_and_holdout_is_purged_not_random(self):
        initial = r.protocol(self.c)
        r.initialize(self.c, NOW + 10000000)
        self.assertEqual(initial, r.protocol(self.c))
        self.assertEqual(r.split_at(initial, NOW + 14 * r.DAY - 1000), 'purged')
        self.assertEqual(r.split_at(initial, NOW + 14 * r.DAY + r.HORIZON), 'holdout')
        report = r.report(self.c, NOW + r.DAY)
        self.assertEqual(report['forecast_status'], 'unvalidated')
        self.assertEqual(report['readiness'], 'pending_28_natural_days')
        self.assertIsNone(report['actual_receipts']['primary_rate'])
        self.assertNotIn('winner', json.dumps(report))

    def test_component_probe_never_claims_production_ablation(self):
        f = {'quality': True, 'persistent': True, 'structure': True, 'book': None, 'spot': True}
        self.assertEqual(r.component_policies(f), ['component_probe_without_book_v1'])
        self.assertEqual(r.component_policies(dict(f, quality=False)), [])

    def test_real_camel_case_receipts_collapse_v1_candidate_and_v2_confirm(self):
        self.c.executescript('''CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT);
CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);''')
        for n in (1, 2):
            msg = str(123456789012345670 + n)
            a = dict(platform='discord', messageId=msg, gradeProcessId='same-v1', caseId='v1' if n == 1 else 'v2',
                associationStatus='unavailable' if n == 1 else 'context_attached_at_send', deliveryAckAtMs=NOW + n)
            o = dict(status='complete', evaluatedAtMs=NOW + 900001, firstTouch='favorable', mfeUsd=600, maeUsd=20)
            self.c.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)', ('discord', msg, a['caseId'], NOW + n, json.dumps(a)))
            self.c.execute('INSERT INTO contract_trader_context_outcomes VALUES(?,?,900,?)', ('discord', msg, json.dumps(o)))
        x = r.report(self.c, NOW + 1000000)['actual_receipts']
        self.assertEqual((x['messages'], x['independent_cases'], x['primary_rate']), (2, 1, 1))
        self.assertEqual(r.report(self.c, NOW + 10)['actual_receipts']['pending'], 1)
        self.assertNotIn('123456789012345671', json.dumps(x))

    def test_worker_uses_actual_control_column_and_preserves_paper_delay(self):
        self.c.execute('CREATE TABLE contract_behavior_anchors(process_id TEXT,phase TEXT,behavior TEXT,direction TEXT,anchor_at_ms INTEGER,source_at_ms INTEGER,features_json TEXT)')
        self.c.execute('INSERT INTO contract_behavior_anchors VALUES(?,?,?,?,?,?,?)', ('control1', 'control', 'volume_momentum_baseline', 'bullish', NOW + 1000, NOW, '{}'))
        self.c.commit()
        r.tick(self.c, NOW + 1000)
        rows = self.c.execute('SELECT policy,delay_ms,clock_ms FROM contract_trader_context_research_paper ORDER BY delay_ms').fetchall()
        admitted = self.c.execute("SELECT admitted_at_ms FROM contract_trader_context_research_admissions WHERE policy='legacy_volume_momentum_baseline'").fetchone()[0]
        self.assertTrue(NOW+1000 <= admitted < NOW+1250)
        self.assertEqual(rows, [('legacy_volume_momentum_baseline', d, admitted + d) for d in (500, 2000, 5000)])
        self.assertFalse(r.exists(self.c, 'contract_trader_context_anchors'))

    def test_unknown_stays_in_paper_denominator_and_future_payload_not_selected(self):
        r.admit(self.c, 'p', 'a', 'bullish', NOW, {})
        self.c.execute("UPDATE contract_trader_context_research_paper SET status='unknown',payload_json=?", (json.dumps(dict(status='unknown', mfe_usd=9999, first_touch='favorable', evaluated_at_ms=NOW+1000000)),))
        self.c.commit()
        x = r.report(self.c, NOW + 3600000)['paper']
        self.assertEqual(len(x), 3)
        for row in x:
            self.assertEqual((row['n'], row['unknown'], row['complete'], row['primary_rate']), (1, 1, 0, None))

    def test_past_report_retracts_future_paper_results_and_excludes_later_admissions(self):
        r.admit(self.c, 'p', 'a', 'bullish', NOW, {})
        self.c.execute("UPDATE contract_trader_context_research_paper SET status='complete',payload_json=?", (json.dumps(dict(status='complete', first_touch='favorable', evaluated_at_ms=NOW+1000000, mfe_usd=600, mae_usd=0)),))
        r.admit(self.c, 'q', 'b', 'bullish', NOW+10000, {})
        before = r.report(self.c, NOW+1000)['paper']
        self.assertEqual(len(before), 3)
        self.assertTrue(all((x['pending'], x['complete'], x['primary_rate']) == (1, 0, None) for x in before))
        self.assertEqual(sum(x['n'] for x in r.report(self.c, NOW+1000)['admissions']), 1)

    def test_real_receipt_after_protocol_end_cannot_change_fixed_cohort(self):
        self.c.executescript('''CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT);
CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);''')
        at = NOW + 29*r.DAY
        a = dict(platform='discord', messageId='123456789012345671', caseId='late', deliveryAckAtMs=at)
        o = dict(status='complete', firstTouch='favorable', evaluatedAtMs=at+1000000)
        self.c.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)', ('discord', a['messageId'], 'late', at, json.dumps(a)))
        self.c.execute('INSERT INTO contract_trader_context_outcomes VALUES(?,?,900,?)', ('discord', a['messageId'], json.dumps(o)))
        self.assertEqual(r.report(self.c, NOW+30*r.DAY)['actual_receipts']['messages'], 0)

    def test_corrupt_candidate_is_audited_without_starving_a_valid_candidate(self):
        self.c.execute('CREATE TABLE contract_trader_context_research_sources(source_event_id TEXT,evidence_key TEXT,source_at_ms INTEGER,observed_at_ms INTEGER,payload_json TEXT)')
        good = dict(direction='bullish', quality=True, source_qualified=True, persistent=True, structure=True, book=True, spot=True, reason_codes=[])
        self.c.executemany('INSERT INTO contract_trader_context_research_sources VALUES(?,?,?,?,?)', [('a', 'k1', NOW+1, NOW+2, '[]'), ('a-bad-pid', 'k3', NOW+1, NOW+2, json.dumps(dict(good, grade_process_id={'bad':1}))), ('b', 'k2', NOW+1, NOW+2, json.dumps(good))])
        self.c.commit()
        r.tick(self.c, NOW+1000)
        rows = self.c.execute("SELECT status FROM contract_trader_context_research_admissions WHERE policy='source_universe_v1' ORDER BY candidate_key").fetchall()
        self.assertEqual(rows, [('source_payload_unavailable',), ('source_payload_unavailable',), ('source_admitted',)])

    def test_retention_label_begins_when_first_denominator_can_expire(self):
        r.admit(self.c, 'p', 'first', 'bullish', NOW+1, {})
        self.c.execute("UPDATE contract_trader_context_research_paper SET status='unknown',payload_json=?", (json.dumps(dict(status='unknown', evaluated_at_ms=NOW+1000000)),))
        self.c.commit()
        r.tick(self.c, NOW+91*r.DAY)
        self.assertEqual(self.c.execute('SELECT COUNT(*) FROM contract_trader_context_research_admissions').fetchone()[0], 0)
        self.assertEqual(r.report(self.c, NOW+91*r.DAY)['readiness'], 'retention_expired_no_complete_denominator')


if __name__ == '__main__':
    unittest.main()

