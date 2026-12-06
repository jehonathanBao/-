import copy
import json
import subprocess
import sys
import unittest

from rating_cost_research import estimate_trade


def sample():
    return {
        'costVersion': 'research_cost_v1', 'symbol': 'BTCUSDT', 'venue': 'binance',
        'side': 'long', 'sizeBtc': 1.0, 'decisionAtMs': 1_000_000,
        'entryAtMs': 1_005_000, 'exitAtMs': 1_025_000, 'reactionDelayMs': 5_000,
        'maxQuoteAgeMs': 1_000, 'feeBpsPerSide': 2.0, 'slippageBpsPerSide': 1.0,
        'entryQuote': {'symbol':'BTCUSDT','venue':'binance','bid':99.0,'ask':101.0,'eventAtMs':1_004_900,'receivedAtMs':1_004_950},
        'exitQuote': {'symbol':'BTCUSDT','venue':'binance','bid':109.0,'ask':111.0,'eventAtMs':1_024_900,'receivedAtMs':1_024_950},
        'funding': {'scheduleAnchorMs':1_000_000,'intervalMs':20_000,'coverageComplete':True,
                    'settlements':[{'atMs':1_020_000,'rate':0.001,'markPrice':105.0}]},
        'overlapPolicy':'independent_hypothetical', 'fillModel':'full_size_at_quote_assumed',
    }


class RatingCostResearchTests(unittest.TestCase):
    def test_long_and_short_use_executable_sides_and_funding_sign(self):
        row = sample()
        long = estimate_trade(row)
        self.assertEqual(long['state'], 'modeled')
        self.assertAlmostEqual(long['fundingUsd'], -0.105)
        self.assertAlmostEqual(long['grossUsd'], 8.0)
        row['side'] = 'short'
        short = estimate_trade(row)
        self.assertAlmostEqual(short['fundingUsd'], 0.105)
        self.assertAlmostEqual(short['grossUsd'], -12.0)
        self.assertLess(short['netUsd'], short['grossUsd'] + short['fundingUsd'])

    def test_no_funding_settlement_means_no_funding_payment(self):
        row = sample(); row['exitAtMs'] = 1_019_000
        row['exitQuote']['eventAtMs'] = 1_018_900; row['exitQuote']['receivedAtMs'] = 1_018_950
        row['funding']['settlements'] = []
        self.assertEqual(estimate_trade(row)['fundingUsd'], 0.0)

    def test_missing_funding_or_quotes_is_unavailable(self):
        for mutation in ('settlements', 'coverageComplete', 'entryQuote'):
            row = sample()
            if mutation == 'entryQuote': row['entryQuote'] = None
            elif mutation == 'coverageComplete': row['funding'][mutation] = False
            else: row['funding'][mutation] = []
            result = estimate_trade(row)
            self.assertEqual(result['state'], 'unavailable')
            self.assertIsNone(result['netUsd'])

    def test_delays_stale_future_wrong_venue_and_crossed_books_rejected(self):
        cases = []
        row = sample(); row['entryAtMs'] -= 1; cases.append(row)
        row = sample(); row['entryQuote']['receivedAtMs'] = row['entryAtMs'] + 1; cases.append(row)
        row = sample(); row['entryQuote']['eventAtMs'] -= 2_000; cases.append(row)
        row = sample(); row['entryQuote']['venue'] = 'other'; cases.append(row)
        row = sample(); row['entryQuote']['bid'] = 102.0; cases.append(row)
        row = sample(); row['sizeBtc'] = float('nan'); cases.append(row)
        for row in cases:
            self.assertEqual(estimate_trade(row)['state'], 'unavailable')

    def test_duplicate_or_extra_settlement_is_not_treated_as_complete(self):
        row = sample(); row['funding']['settlements'].append(copy.deepcopy(row['funding']['settlements'][0]))
        self.assertEqual(estimate_trade(row)['state'], 'unavailable')

    def test_fees_slippage_and_negative_funding_are_signed(self):
        row = sample(); row['funding']['settlements'][0]['rate'] = -0.001
        value = estimate_trade(row)
        self.assertAlmostEqual(value['slippageUsd'], 0.021)
        self.assertAlmostEqual(value['feesUsd'], (101.0101 + 108.9891) * 0.0002)
        self.assertAlmostEqual(value['fundingUsd'], 0.105)
        self.assertAlmostEqual(value['netUsd'], value['grossUsd'] - value['slippageUsd'] - value['feesUsd'] + value['fundingUsd'])
        self.assertFalse(value['promotionEligible'])

    def test_settlement_boundaries_and_unknown_fill_policy(self):
        row = sample(); row['entryAtMs'] = 1_020_000
        row['entryQuote']['eventAtMs'] = 1_019_900; row['entryQuote']['receivedAtMs'] = 1_019_950
        row['funding']['settlements'] = []
        self.assertEqual(estimate_trade(row)['fundingSettlementCount'], 0)
        row = sample(); row['exitAtMs'] = 1_020_000
        row['exitQuote']['eventAtMs'] = 1_019_900; row['exitQuote']['receivedAtMs'] = 1_019_950
        self.assertEqual(estimate_trade(row)['fundingSettlementCount'], 1)
        row['fillModel'] = 'partial'
        self.assertEqual(estimate_trade(row)['state'], 'unavailable')

    def test_cli_rejects_oversized_invalid_or_nonfinite_input(self):
        path = __import__('pathlib').Path(__file__).with_name('rating_cost_research.py')
        for raw in (b'{' , b'{"sizeBtc":NaN}', b' ' * 65_537):
            result = subprocess.run([sys.executable, str(path)], input=raw, capture_output=True)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(json.loads(result.stdout)['state'], 'unavailable')

    def test_cli_reports_modeled_not_realized_result(self):
        path = __import__('pathlib').Path(__file__).with_name('rating_cost_research.py')
        result = subprocess.run([sys.executable, str(path)], input=json.dumps(sample()).encode(), capture_output=True)
        self.assertEqual(result.returncode, 0)
        self.assertEqual(json.loads(result.stdout)['provenance'], 'caller_asserted_unverified')

    def test_cli_rejects_ambiguous_nested_keys_and_overflow_numbers(self):
        path = __import__('pathlib').Path(__file__).with_name('rating_cost_research.py')
        raw = json.dumps(sample())
        examples = (
            raw.replace('{', '{"side":"short",', 1),
            raw.replace('"bid": 99.0', '"bid": 98.0, "bid": 99.0', 1),
            raw.replace('{', '{"unrelated":1e999,', 1),
        )
        for example in examples:
            with self.subTest(example=example[:40]):
                result = subprocess.run([sys.executable, str(path)], input=example.encode(), capture_output=True)
                self.assertEqual(result.returncode, 2)
                self.assertEqual(json.loads(result.stdout)['state'], 'unavailable')


if __name__ == '__main__':
    unittest.main()
