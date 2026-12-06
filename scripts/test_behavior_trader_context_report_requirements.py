"""Original taskbook report requirements; synthetic data, no network or delivery."""
import json
import sqlite3
import unittest

import behavior_trader_context as research


NOW = 1_800_000_000_000


class ReportRequirements(unittest.TestCase):
    def setUp(self):
        self.connection = sqlite3.connect(':memory:')
        research.initialize(self.connection, NOW)

    def tearDown(self):
        self.connection.close()

    def receipt_tables(self):
        self.connection.executescript('''
CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT);
CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);
''')

    def test_corrupt_anchor_identity_keeps_message_count_and_disables_case_ratio(self):
        self.receipt_tables()
        self.connection.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',
                                ('discord', '123456789012345671', 'real-column-case', NOW, '{damaged'))
        rows = research.receipt_horizon_summaries(self.connection, research.protocol(self.connection), NOW + 1_000_000)
        for row in rows:
            self.assertEqual(row['messages'], 1, 'A persisted receipt cannot silently disappear because its payload is damaged')
            self.assertEqual(row['denominator_status'], 'unavailable_identity')
            self.assertIsNone(row['independent_cases'])
            self.assertIsNone(row['primary_rate'])

    def test_receipt_horizon_sql_count_does_not_grow_per_case(self):
        self.receipt_tables()
        for index in range(20):
            message = str(123456789012345670 + index)
            case = f'case-{index}'
            anchor = dict(platform='discord', messageId=message, caseId=case, deliveryAckAtMs=NOW)
            self.connection.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',
                                    ('discord', message, case, NOW, json.dumps(anchor)))
        queries = []
        self.connection.set_trace_callback(queries.append)
        try:
            research.receipt_horizon_summaries(self.connection, research.protocol(self.connection), NOW + 1_000_000)
        finally:
            self.connection.set_trace_callback(None)
        selects = [sql for sql in queries if sql.lstrip().upper().startswith('SELECT')]
        self.assertLessEqual(len(selects), 6, 'Use a batch receipt/outcome read, not queries per case and horizon')

    def test_later_confirmation_cannot_replace_first_candidate_missing_outcome(self):
        self.receipt_tables()
        for index, case in enumerate(('candidate', 'confirmation')):
            message = str(123456789012345670 + index)
            anchor = dict(platform='discord', messageId=message, caseId=case,
                          gradeProcessId='same-process', deliveryAckAtMs=NOW + index * 1000)
            self.connection.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',
                                    ('discord', message, case, anchor['deliveryAckAtMs'], json.dumps(anchor)))
            if index:
                outcome = dict(status='complete', evaluatedAtMs=NOW + 901_000,
                               firstTouch='favorable', mfeUsd=600, maeUsd=0)
                self.connection.execute('INSERT INTO contract_trader_context_outcomes VALUES(?,?,900,?)',
                                        ('discord', message, json.dumps(outcome)))
        result = research.report(self.connection, NOW + 1_000_000)['actual_receipts']
        self.assertEqual(result['messages'], 2)
        self.assertEqual(result['independent_cases'], 1)
        self.assertIsNone(result['primary_rate'], 'Do not select a later successful message because the first outcome is missing')

    def test_actual_report_preserves_all_three_persisted_receipt_horizons(self):
        self.connection.executescript('''
CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT);
CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);
''')
        message = '123456789012345671'
        anchor = dict(platform='discord', messageId=message, caseId='synthetic-case', deliveryAckAtMs=NOW)
        self.connection.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',
                                ('discord', message, anchor['caseId'], NOW, json.dumps(anchor)))
        for horizon, mfe, mae in [(60, 10, 2), (300, 50, 20), (900, 150, 100)]:
            outcome = dict(status='complete', evaluatedAtMs=NOW + horizon * 1000,
                           firstTouch='none', mfeUsd=mfe, maeUsd=mae)
            self.connection.execute('INSERT INTO contract_trader_context_outcomes VALUES(?,?,?,?)',
                                    ('discord', message, horizon, json.dumps(outcome)))
        actual = research.report(self.connection, NOW + 1_000_000)['actual_receipts']
        self.assertIn('horizons', actual, 'Taskbook requires real-receipt 1/5/15m MFE and MAE, not only the 900s primary rate')
        rows = {row['horizon_sec']: row for row in actual['horizons']}
        self.assertEqual(set(rows), {60, 300, 900})
        for horizon, mfe, mae in [(60, 10, 2), (300, 50, 20), (900, 150, 100)]:
            self.assertEqual((rows[horizon]['mfe_mean_usd'], rows[horizon]['mae_mean_usd']), (mfe, mae))
        self.assertNotIn(message, json.dumps(actual))

    def test_admission_freezes_behavior_and_observed_source_coverage_for_stratification(self):
        facts = dict(behavior_type='persistent_buy_pressure', source_coverage=['binance:perp'],
                     future_mfe=9999, recipient_id='must-not-be-retained')
        research.admit(self.connection, 'current_source_admission_v1', 'synthetic-source', 'bullish', NOW, facts)
        payload = json.loads(self.connection.execute(
            'SELECT facts_json FROM contract_trader_context_research_admissions').fetchone()[0])
        self.assertEqual(payload.get('behavior_type'), 'persistent_buy_pressure', 'Behavior must be frozen at admission, not reconstructed after outcomes')
        self.assertEqual(payload.get('source_coverage'), ['binance:perp'])
        self.assertNotIn('future_mfe', payload)
        self.assertNotIn('recipient_id', payload)

    def test_missing_mature_horizon_is_unknown_and_future_result_stays_pending(self):
        self.connection.executescript('''
CREATE TABLE contract_trader_context_anchors(platform TEXT,message_id TEXT,case_id TEXT,delivery_ack_at_ms INTEGER,payload_json TEXT);
CREATE TABLE contract_trader_context_outcomes(platform TEXT,message_id TEXT,horizon_sec INTEGER,payload_json TEXT);
''')
        message = '123456789012345671'
        anchor = dict(platform='discord', messageId=message, caseId='synthetic-case', deliveryAckAtMs=NOW)
        self.connection.execute('INSERT INTO contract_trader_context_anchors VALUES(?,?,?,?,?)',
                                ('discord', message, anchor['caseId'], NOW, json.dumps(anchor)))
        early = research.receipt_horizon_summaries(self.connection, research.protocol(self.connection), NOW + 30_000)
        self.assertTrue(all(row['pending'] == 1 and row['unknown'] == 0 for row in early))
        mature = research.receipt_horizon_summaries(self.connection, research.protocol(self.connection), NOW + 70_000)
        self.assertEqual((mature[0]['unknown'], mature[0]['evaluable'], mature[0]['primary_rate']), (1, 0, None))
        outcome = dict(status='complete', evaluatedAtMs=NOW + 900_000,
                       firstTouch='favorable', mfeUsd=9000, maeUsd=0)
        self.connection.execute('INSERT INTO contract_trader_context_outcomes VALUES(?,?,?,?)',
                                ('discord', message, 60, json.dumps(outcome)))
        future = research.receipt_horizon_summaries(self.connection, research.protocol(self.connection), NOW + 70_000)
        self.assertEqual((future[0]['pending'], future[0]['evaluable'], future[0]['mfe_mean_usd']), (1, 0, None))

    def test_public_strata_are_immutable_allowlisted_and_reported_without_reconstruction(self):
        original = dict(behavior_type='persistent_buy_pressure', source_coverage=['binance:perp'])
        research.admit(self.connection, 'p', 'synthetic', 'bullish', NOW, original)
        research.admit(self.connection, 'p', 'synthetic', 'bullish', NOW + 1,
                       dict(behavior_type='persistent_sell_pressure', source_coverage=['okx:perp']))
        stored = json.loads(self.connection.execute(
            'SELECT facts_json FROM contract_trader_context_research_admissions').fetchone()[0])
        self.assertEqual(stored['behavior_type'], original['behavior_type'])
        self.assertEqual(stored['source_coverage'], original['source_coverage'])
        rows = research.report(self.connection, NOW + 1000)['strata']
        self.assertEqual(len(rows), 3)
        self.assertTrue(all(row['behavior_type'] == 'persistent_buy_pressure'
                            and row['source_coverage'] == 'binance:perp' and row['n'] == 1 for row in rows))
        invalid = research.public_strata_facts(dict(behavior_type='private-arbitrary-text',
                                                    source_coverage=['binance:perp', 'private-arbitrary-text']))
        self.assertEqual(invalid, dict(behavior_type='unknown', source_coverage=None))
        self.assertEqual(research.public_strata_facts({}), dict(behavior_type='unknown', source_coverage=None))


if __name__ == '__main__':
    unittest.main()
