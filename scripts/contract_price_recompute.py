"""Independent, bounded, offline verifier. Synthetic evidence is never live acceptance.

Usage: python scripts/contract_price_recompute.py tests/fixtures/contract_price_synthetic_v1.json
No production imports, network access, database access, CSV or runtime file reads.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import re
from pathlib import Path

MAX_BYTES = 1_048_576
MAX_ROWS = 2000
ELIGIBILITY = "validated_aggtrade_including_zero_normal_quantity"
RAW_DECIMAL = re.compile(r"[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?")


def number(value: object, *, positive: bool = False) -> float:
    if isinstance(value, bool) or not isinstance(value, (int, float, str)):
        raise ValueError("invalid_number")
    try:
        result = float(value)
    except (ValueError, OverflowError) as error:
        raise ValueError("invalid_number") from error
    if not math.isfinite(result) or (result <= 0 if positive else result < 0):
        raise ValueError("invalid_number")
    return result


def clock(value: object) -> int:
    if isinstance(value, bool) or not isinstance(value, int) or not 0 < value < 2**53:
        raise ValueError("invalid_clock_or_identity")
    return value


def unique_object(pairs: list) -> dict:
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate_json_key")
        result[key] = value
    return result


def load_fixture(path: Path) -> tuple[dict, str]:
    with path.open("rb") as source:
        raw = source.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError("input_byte_limit")
    value = json.loads(raw, object_pairs_hook=unique_object,
                       parse_constant=lambda _: (_ for _ in ()).throw(ValueError("nonfinite_json")))
    if not isinstance(value, dict):
        raise ValueError("document_required")
    return value, hashlib.sha256(raw).hexdigest()


def recompute(document: dict) -> dict:
    """Validate clocks/provenance, then recompute both independent price bases."""
    d = document
    if d.get("classification") != "SYNTHETIC_ENGINEERING_FIXTURE_NOT_NATURAL_OR_DELIVERED":
        raise ValueError("explicit_synthetic_classification_required")
    if (d.get("venue"), d.get("market"), d.get("providerSymbol")) != ("binance", "perp", "BTCUSDT"):
        raise ValueError("source_mismatch")
    if d.get("returnConvention") not in (None, "simple_bps") or d.get("priceEligibility") not in (None, ELIGIBILITY):
        raise ValueError("metadata_mismatch")
    rows, gaps = d.get("raw"), d.get("gaps")
    if not isinstance(rows, list) or not 2 <= len(rows) <= MAX_ROWS or not isinstance(gaps, list) or len(gaps) > MAX_ROWS:
        raise ValueError("record_limit")
    start, end, cutoff = (clock(d[key]) for key in ("windowStartMs", "windowEndMs", "cutoffMs"))
    if not start < end <= cutoff or end - start > 3_600_000:
        raise ValueError("window_invalid")
    witness, confirmation, fence = (clock(d[key]) for key in
        ("sampleCommitWitnessAtMs", "confirmationCallbackAtMs", "activationFenceMs"))
    if confirmation < witness or fence != confirmation // 5000 * 5000 + 5000:
        raise ValueError("activation_invalid")
    epoch = clock(d.get("epoch"))
    run = d.get("runId")
    if not isinstance(run, str) or not 1 <= len(run) <= 128:
        raise ValueError("run_invalid")
    sampled, ids, rx_slots = [], set(), set()
    total = normal = total_usd = normal_usd = 0.0
    zero_eligible = 0
    last_rx = last_id = 0
    for row in rows:
        combined = row["payload"]
        raw = combined["data"]
        if combined.get("stream") != "btcusdt@aggTrade" or raw.get("e") != "aggTrade" or raw.get("s") != "BTCUSDT":
            raise ValueError("raw_source_mismatch")
        if "st" in raw and (type(raw["st"]) is not int or raw["st"] != 1):
            raise ValueError("raw_subtype_mismatch")
        if any(not isinstance(raw.get(key), str) or RAW_DECIMAL.fullmatch(raw[key]) is None for key in ("p", "q", "nq")):
            raise ValueError("raw_numeric_string_required")
        if row.get("runId") != run or clock(row.get("epoch")) != epoch or not isinstance(raw.get("m"), bool):
            raise ValueError("raw_provenance_mismatch")
        identity = clock(raw.get("a"))
        if identity in ids or identity <= last_id:
            raise ValueError("duplicate_or_unordered_identity")
        ids.add(identity); last_id = identity
        native, event = clock(raw["T"]), clock(raw["E"])
        rx, observed = clock(row["receivedAtMs"]), clock(row["observedAtMs"])
        if rx < last_rx or not 0 <= rx-native <= 5000 or not 0 <= rx-event <= 5000 or not 0 <= observed-rx <= 5000 or witness < observed:
            raise ValueError("raw_clock_invalid")
        last_rx = rx
        price, q, nq = number(raw["p"], positive=True), number(raw["q"], positive=True), number(raw["nq"])
        if nq > q:
            raise ValueError("normal_exceeds_total")
        total += q; normal += nq; total_usd += q*price; normal_usd += nq*price
        if not all(math.isfinite(x) for x in (total, normal, total_usd, normal_usd)):
            raise ValueError("quantity_overflow")
        slot = rx // 2500
        if slot not in rx_slots:
            rx_slots.add(slot)
            sampled.append((native, price, rx, observed))
            zero_eligible += nq == 0
    eligible = [p for p in sampled if start-5000 <= p[0] <= end+5000]
    if len(eligible) < 2:
        raise ValueError("endpoints_missing")
    a = min(eligible, key=lambda p: (abs(p[0]-start), p[0]))
    b = min(eligible, key=lambda p: (abs(p[0]-end), p[0]))
    path = sorted(p for p in eligible if a[0] <= p[0] <= b[0])
    expected = (end-start+2499)//2500
    slots = {(p[0]-start)//2500 for p in path if start <= p[0] < end}
    coverage = len(slots)/expected
    max_gap = max([abs(a[0]-start), abs(b[0]-end)] + [y[0]-x[0] for x,y in zip(path,path[1:])])
    available = a[0] < b[0] and abs(a[0]-start) <= 5000 and abs(b[0]-end) <= 5000 and coverage >= .95 and max_gap <= 10000 and fence <= cutoff
    for gap in gaps:
        first, last = clock(gap["firstObservedMs"]), clock(gap["lastObservedMs"])
        if first > last:
            raise ValueError("gap_invalid")
        if first <= cutoff and first <= max(end,b[0])+10000 and last >= min(start,a[0]):
            available = False
    simple = (b[1]/a[1]-1)*10000 if available else None
    log = efficiency = None
    composite = d.get("composite")
    if composite is not None:
        if composite.get("source") != "monitor_btc_composite_mid":
            raise ValueError("composite_source_mismatch")
        ca, cb, flow = composite["start"], composite["end"], composite["flow"]
        pa,pb = number(ca["price"],positive=True),number(cb["price"],positive=True)
        known = clock(flow["knownAtMs"])
        valid = known >= end and known <= cutoff
        for point,target in ((ca,start),(cb,end)):
            native,rx = clock(point["sourceAtMs"]),clock(point["receivedAtMs"])
            if native > rx or not 0 <= target-native <= 5000:
                raise ValueError("composite_clock_invalid")
            valid = valid and rx <= cutoff
        buy,sell = number(flow["buyUsd"]),number(flow["sellUsd"])
        net, volume = buy-sell, buy+sell
        if valid and math.isfinite(volume) and volume > 0:
            log = 10000*math.log(pb/pa)
            if volume > 0 and abs(net) >= 1_000_000 and abs(net/volume) >= .05:
                efficiency = (1 if net > 0 else -1)*log/(abs(net)/1_000_000)
    if any(value is not None and not math.isfinite(value) for value in (simple,log,efficiency)):
        raise ValueError("computed_return_nonfinite")
    return {"classification":d["classification"], "status":"available" if available else "unavailable",
        "returnConvention":d.get("returnConvention"), "priceEligibility":d.get("priceEligibility"),
        "simpleBps":simple,"logBps":log,"compositeReturnConvention":"log_bps" if composite else None,
        "responsePerMillionNet":efficiency,"totalQuantity":total,"normalQuantity":normal,
        "totalNotionalUsd":total_usd,"normalNotionalUsd":normal_usd,"sampledRows":len(sampled),
        "zeroNormalPriceEligible":zero_eligible,"nativeSlotCoverage":coverage,"maxNativeGapMs":max_gap,
        "startPrice":a[1],"endPrice":b[1],"actualStartNativeMs":a[0],"actualEndNativeMs":b[0],
        "activationFenceMs":fence,"cutoffMs":cutoff,"naturalSamples":0,"deliveryReceipts":0}


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixture",type=Path)
    args=parser.parse_args()
    try:
        document,digest=load_fixture(args.fixture)
        result=recompute(document)
    except (ValueError, KeyError, TypeError, OverflowError, RecursionError) as error:
        parser.exit(2,"invalid synthetic fixture: "+type(error).__name__+"\n")
    result["fixtureSha256"]=digest
    print(json.dumps(result,indent=2,allow_nan=False))
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
