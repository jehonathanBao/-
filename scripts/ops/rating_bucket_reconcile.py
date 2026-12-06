"""Experimental member-level reconciliation; never proves exchange completeness.

This pure, bounded helper is not connected to production writes or grading.
Its inputs are assertions by the caller, not authenticated source evidence.
Legacy aggregates without member identities cannot be merged with new data.
"""
from decimal import Decimal, InvalidOperation, localcontext

MAX_MEMBERS_PER_SNAPSHOT = 4096
MAX_VALUE_CHARS = 32


def _unknown(reason):
    return {'state': 'unknown', 'reason': reason}


def _value(raw, maximum):
    if not isinstance(raw, str) or not raw or len(raw) > MAX_VALUE_CHARS:
        raise ValueError('invalid_decimal')
    try:
        value = Decimal(raw)
    except InvalidOperation as exc:
        raise ValueError('invalid_decimal') from exc
    if not value.is_finite() or value <= 0 or value > maximum or value.as_tuple().exponent < -18:
        raise ValueError('invalid_decimal')
    return value


def _member(raw, bucket):
    if not isinstance(raw, dict):
        raise ValueError('invalid_member')
    identity = raw.get('id')
    ts = raw.get('ts_ms')
    side = raw.get('side')
    if (not isinstance(identity, str) or not identity or len(identity) > 128 or len(identity.encode('utf8')) > 128
            or any(ord(ch) < 32 for ch in identity) or type(ts) is not int
            or not bucket <= ts < bucket + 1000 or side not in ('buy', 'sell')):
        raise ValueError('invalid_member')
    return identity, (ts, side, _value(raw.get('qty_btc'), Decimal('1000000000')),
                      _value(raw.get('price_usd'), Decimal('1000000000')))


def _format(value):
    result = format(value, 'f')
    return result.rstrip('0').rstrip('.') if '.' in result else result


def reconcile(left, right):
    if not isinstance(left, dict) or not isinstance(right, dict):
        return _unknown('invalid_snapshot')
    keys = ('venue', 'product', 'market', 'bucket_ms')
    scope = tuple(left.get(k) for k in keys)
    if scope != tuple(right.get(k) for k in keys):
        return _unknown('scope_mismatch')
    bucket = scope[3]
    if (scope[:3] != ('binance', 'BTCUSDT', 'perp') or type(bucket) is not int
            or bucket <= 0 or bucket % 1000):
        return _unknown('unsupported_scope')
    a, b = left.get('members'), right.get('members')
    if a is None or b is None:
        return _unknown('membership_unavailable')
    if not isinstance(a, list) or not isinstance(b, list):
        return _unknown('invalid_snapshot')
    if len(a) > MAX_MEMBERS_PER_SNAPSHOT or len(b) > MAX_MEMBERS_PER_SNAPSHOT:
        return _unknown('member_limit_exceeded')
    members = {}
    try:
        for item in (*a, *b):
            identity, payload = _member(item, bucket)
            if identity in members and members[identity] != payload:
                return _unknown('conflicting_trade_identity')
            members[identity] = payload
    except (ValueError, UnicodeError):
        return _unknown('invalid_member')
    with localcontext() as context:
        context.prec = 64
        buys = sum((p[2] for p in members.values() if p[1] == 'buy'), Decimal(0))
        sells = sum((p[2] for p in members.values() if p[1] == 'sell'), Decimal(0))
    return {'state': 'partial', 'reason': 'source_coverage_unverified',
            'buy_btc': _format(buys), 'sell_btc': _format(sells), 'trade_count': len(members)}
