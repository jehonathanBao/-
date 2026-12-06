import copy
import unittest

from rating_bucket_reconcile import reconcile


def trade(identity, ts=1234500, side='buy', qty='1', price='100'):
    return {'id': identity, 'ts_ms': ts, 'side': side, 'qty_btc': qty, 'price_usd': price}


def snapshot(members, **kwargs):
    return {'venue': 'binance', 'product': 'BTCUSDT', 'market': 'perp',
            'bucket_ms': 1234000, 'members': members, **kwargs}


class BucketReconcileTest(unittest.TestCase):
    def test_replay_and_late_arrival_count_each_identity_once(self):
        first = snapshot([trade('1'), trade('2', side='sell', qty='0.5')])
        second = snapshot([trade('2', side='sell', qty='0.5'), trade('3', qty='2')])
        result = reconcile(first, second)
        self.assertEqual((result['buy_btc'], result['sell_btc'], result['trade_count']), ('3', '0.5', 3))
        self.assertEqual(result['state'], 'partial')
        self.assertEqual(result['reason'], 'source_coverage_unverified')

    def test_conflicting_payload_for_same_id_has_no_total(self):
        result = reconcile(snapshot([trade('1')]), snapshot([trade('1', qty='2')]))
        self.assertEqual(result, {'state': 'unknown', 'reason': 'conflicting_trade_identity'})

    def test_legacy_aggregate_without_members_cannot_be_combined(self):
        result = reconcile(snapshot(None), snapshot([trade('new')]))
        self.assertEqual(result, {'state': 'unknown', 'reason': 'membership_unavailable'})

    def test_two_different_ids_at_same_price_are_distinct(self):
        result = reconcile(snapshot([trade('1')]), snapshot([trade('2')]))
        self.assertEqual((result['buy_btc'], result['trade_count']), ('2', 2))

    def test_bucket_and_market_scope_must_match(self):
        for change in ({'venue': 'bitfinex'}, {'market': 'spot'}, {'product': 'ETHUSDT'}, {'bucket_ms': 1235000}):
            other = snapshot([trade('1')]); other.update(change)
            self.assertEqual(reconcile(snapshot([]), other)['reason'], 'scope_mismatch')

    def test_trade_outside_bucket_or_invalid_side_rejected(self):
        for bad in (trade('1', ts=1235000), trade('2', side='unknown'), trade('', qty='1')):
            self.assertEqual(reconcile(snapshot([bad]), snapshot([]))['state'], 'unknown')

    def test_decimal_validation_and_exact_sum(self):
        result = reconcile(snapshot([trade('1', qty='0.1')]), snapshot([trade('2', qty='0.2')]))
        self.assertEqual(result['buy_btc'], '0.3')
        for bad in ('NaN', 'Infinity', '-1', '0', '1e999999'):
            self.assertEqual(reconcile(snapshot([trade('1', qty=bad)]), snapshot([]))['state'], 'unknown')

    def test_size_cap_fails_closed(self):
        one = snapshot([trade(str(i)) for i in range(4097)])
        self.assertEqual(reconcile(one, snapshot([])), {'state': 'unknown', 'reason': 'member_limit_exceeded'})

    def test_does_not_mutate_callers_and_empty_does_not_claim_completeness(self):
        one, two = snapshot([]), snapshot([])
        before = copy.deepcopy((one, two))
        self.assertEqual(reconcile(one, two)['state'], 'partial')
        self.assertEqual((one, two), before)

    def test_order_and_decimal_spelling_do_not_change_observed_union(self):
        left = snapshot([trade('1', qty='1.00'), trade('2', side='sell', qty='0.50')])
        right = snapshot([trade('2', side='sell', qty='.5'), trade('3', qty='2')])
        self.assertEqual(reconcile(left, right), reconcile(right, left))
        self.assertEqual(reconcile(left, right)['trade_count'], 3)

    def test_missing_id_oversized_id_or_non_string_quantity_fail_closed(self):
        for bad in (trade(None), trade('x' * 129), trade('1', qty=1)):
            result = reconcile(snapshot([bad]), snapshot([]))
            self.assertEqual(result, {'state': 'unknown', 'reason': 'invalid_member'})


if __name__ == '__main__':
    unittest.main()
