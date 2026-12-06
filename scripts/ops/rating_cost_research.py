"""Bounded, hypothetical trade cost calculation; no production or network access.

The caller supplies all prices, clocks, funding schedule and completeness
assertions. This tool cannot verify any of them, market depth, fills, or capital
availability. A modelled result is not realised P&L or promotion evidence.
Funding is charged when entry < settlement <= exit; trades exactly at a
settlement therefore require a separately justified clock convention.
"""
import json
import math
import sys

MAX_TIME = (1 << 53) - 1
MAX_INPUT = 65_536
MAX_SETTLEMENTS = 1000


def _unique_json_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError('duplicate_json_key')
        result[key] = value
    return result


def _finite_float(value):
    parsed = float(value)
    if not math.isfinite(parsed):
        raise ValueError('invalid_json_number')
    return parsed


def parse_research_json(data):
    return json.loads(data, object_pairs_hook=_unique_json_object, parse_float=_finite_float,
                      parse_constant=lambda _: (_ for _ in ()).throw(ValueError('invalid_number')))


def _number(value, low, high):
    return type(value) in (int, float) and math.isfinite(value) and low <= value <= high


def _time(value):
    return type(value) is int and 0 < value <= MAX_TIME


def _quote(quote, row, when, max_age):
    if not isinstance(quote, dict):
        raise ValueError('quote_missing')
    if quote.get('symbol') != row['symbol'] or quote.get('venue') != row['venue']:
        raise ValueError('quote_identity')
    bid, ask = quote.get('bid'), quote.get('ask')
    event, received = quote.get('eventAtMs'), quote.get('receivedAtMs')
    if (not _number(bid, 1e-9, 1e9) or not _number(ask, 1e-9, 1e9) or bid > ask
            or not _time(event) or not _time(received) or not event <= received <= when
            or when - event > max_age):
        raise ValueError('quote_invalid_or_stale')
    return bid, ask


def estimate_trade(row):
    unavailable = {'state': 'unavailable', 'netUsd': None, 'netBps': None,
                   'provenance': 'caller_asserted_unverified', 'promotionEligible': False}
    try:
        if not isinstance(row, dict):
            raise ValueError('invalid_sample')
        if (row.get('costVersion') != 'research_cost_v1'
                or row.get('symbol') != 'BTCUSDT' or row.get('venue') != 'binance'
                or row.get('side') not in ('long', 'short')
                or row.get('fillModel') != 'full_size_at_quote_assumed'
                or row.get('overlapPolicy') != 'independent_hypothetical'):
            raise ValueError('unsupported_model')
        decision, entry, exit_at = (row.get(k) for k in ('decisionAtMs', 'entryAtMs', 'exitAtMs'))
        delay, age = row.get('reactionDelayMs'), row.get('maxQuoteAgeMs')
        if (not all(_time(v) for v in (decision, entry, exit_at))
                or type(delay) is not int or not 0 <= delay <= 86_400_000
                or type(age) is not int or not 0 <= age <= 60_000
                or entry < decision + delay or exit_at <= entry):
            raise ValueError('invalid_trade_time')
        size, fee, slip = (row.get(k) for k in ('sizeBtc', 'feeBpsPerSide', 'slippageBpsPerSide'))
        if not _number(size, 1e-12, 1e6) or not _number(fee, 0, 10_000) or not _number(slip, 0, 9_999):
            raise ValueError('invalid_cost_or_size')
        ebid, eask = _quote(row.get('entryQuote'), row, entry, age)
        xbid, xask = _quote(row.get('exitQuote'), row, exit_at, age)
        funding = row.get('funding')
        if not isinstance(funding, dict) or funding.get('coverageComplete') is not True:
            raise ValueError('funding_coverage_unavailable')
        anchor, interval, settlements = (funding.get(k) for k in ('scheduleAnchorMs', 'intervalMs', 'settlements'))
        if (not _time(anchor) or type(interval) is not int or not 1 <= interval <= 86_400_000
                or not isinstance(settlements, list) or len(settlements) > MAX_SETTLEMENTS):
            raise ValueError('funding_schedule_invalid')
        first = (entry - anchor) // interval + 1
        last = (exit_at - anchor) // interval
        if last - first + 1 > MAX_SETTLEMENTS:
            raise ValueError('funding_schedule_oversized')
        expected = {anchor + n * interval for n in range(first, last + 1)}
        actual = {}
        for item in settlements:
            if not isinstance(item, dict):
                raise ValueError('funding_invalid')
            at, rate, mark = item.get('atMs'), item.get('rate'), item.get('markPrice')
            if (not _time(at) or at in actual or at not in expected
                    or not _number(rate, -1, 1) or not _number(mark, 1e-9, 1e9)):
                raise ValueError('funding_invalid')
            actual[at] = (rate, mark)
        if set(actual) != expected:
            raise ValueError('funding_settlements_missing')
        is_long = row['side'] == 'long'
        entry_price, exit_price = (eask, xbid) if is_long else (ebid, xask)
        gross = size * (exit_price - entry_price) * (1 if is_long else -1)
        slippage = size * (entry_price + exit_price) * slip / 10_000
        slipped_entry = entry_price * (1 + slip / 10_000 if is_long else 1 - slip / 10_000)
        slipped_exit = exit_price * (1 - slip / 10_000 if is_long else 1 + slip / 10_000)
        fees = size * (slipped_entry + slipped_exit) * fee / 10_000
        funding_usd = sum(-size * rate * mark * (1 if is_long else -1) for rate, mark in actual.values())
        net = gross - slippage - fees + funding_usd
        return {'state': 'modeled', 'costVersion': row['costVersion'], 'grossUsd': gross,
                'slippageUsd': slippage, 'feesUsd': fees, 'fundingUsd': funding_usd,
                'netUsd': net, 'netBps': net / (size * slipped_entry) * 10_000,
                'fundingSettlementCount': len(actual), 'fillModel': row['fillModel'],
                'overlapPolicy': row['overlapPolicy'], 'provenance': 'caller_asserted_unverified',
                'promotionEligible': False}
    except (KeyError, TypeError, ValueError, OverflowError) as exc:
        return {**unavailable, 'reason': str(exc) if isinstance(exc, ValueError) else 'invalid_sample'}


def main():
    data = sys.stdin.buffer.read(MAX_INPUT + 1)
    if len(data) > MAX_INPUT:
        raise ValueError('input_too_large')
    row = parse_research_json(data)
    result = estimate_trade(row)
    print(json.dumps(result, allow_nan=False, separators=(',', ':')))
    return 0 if result['state'] == 'modeled' else 2


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (ValueError, UnicodeError, json.JSONDecodeError):
        print('{"state":"unavailable","reason":"invalid_input","netUsd":null,"netBps":null,"promotionEligible":false}')
        raise SystemExit(2)
