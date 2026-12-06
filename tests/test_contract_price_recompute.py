"""Synthetic verification only; no exchange, database or account access."""
import copy
import importlib.util
import json
import math
from pathlib import Path
import unittest
import tempfile

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("contract_price_recompute", ROOT / "scripts/contract_price_recompute.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

class RecomputeTests(unittest.TestCase):
    def fixture(self):
        return json.loads((ROOT / "tests/fixtures/contract_price_synthetic_v1.json").read_text())

    def test_loader_rejects_duplicate_keys_nonfinite_and_oversize(self):
        for raw in [b'{"a":1,"a":2}', b'{"value":NaN}', b' '* (module.MAX_BYTES+1)]:
            with tempfile.TemporaryDirectory() as name:
                path=Path(name)/"sample.json";path.write_bytes(raw)
                with self.assertRaises(ValueError):module.load_fixture(path)

    def test_frozen_manifest_matches_independent_output(self):
        document,digest=module.load_fixture(ROOT / "tests/fixtures/contract_price_synthetic_v1.json")
        expected=json.loads((ROOT / "tests/fixtures/contract_price_synthetic_v1.expected.json").read_text())
        actual=module.recompute(document);actual["fixtureSha256"]=digest
        self.assertEqual(actual,expected)

    def test_distinct_returns_and_q_nq_zero_price_eligibility(self):
        actual = module.recompute(self.fixture())
        self.assertEqual(actual["status"], "available")
        self.assertAlmostEqual(actual["simpleBps"], 10)
        self.assertAlmostEqual(actual["logBps"], 10000 * math.log(1.001))
        self.assertAlmostEqual(actual["responsePerMillionNet"], 10000 * math.log(1.001) / 6)
        self.assertGreater(actual["totalQuantity"], actual["normalQuantity"])
        self.assertEqual(actual["startPrice"], 100000)
        self.assertEqual(actual["sampledRows"], 25)
        self.assertEqual(actual["zeroNormalPriceEligible"], 1)

    def test_old_cutoff_never_gains_future_activation(self):
        document=self.fixture();document["cutoffMs"]=165000
        self.assertEqual(module.recompute(document)["status"], "unavailable")

    def test_large_change_distinguishes_conventions(self):
        document=self.fixture();document["raw"][-1]["payload"]["data"]["p"]="110000"
        document["composite"]["end"]["price"]=110000
        actual=module.recompute(document)
        self.assertAlmostEqual(actual["simpleBps"],1000)
        self.assertAlmostEqual(actual["logBps"],953.1017980432493)

    def test_missing_composite_remains_unknown(self):
        document=self.fixture();document["composite"]=None
        actual=module.recompute(document);self.assertIsNone(actual["logBps"])
        self.assertAlmostEqual(actual["simpleBps"],10)

    def test_invalid_nonfinite_duplicate_source_and_size_rejected(self):
        for change in [lambda d:d["raw"][0]["payload"]["data"].update(p="NaN"),
                       lambda d:d["raw"][0]["payload"]["data"].update(nq="101"),
                       lambda d:d["raw"][0]["payload"]["data"].update(s="ETHUSDT"),
                       lambda d:d["raw"].append(copy.deepcopy(d["raw"][0])),
                       lambda d:d["raw"][0].update(observedAtMs=999999),
                       lambda d:d["raw"][0]["payload"]["data"].update(T=100003),
                       lambda d:d["raw"][0].update(runId="wrong-run"),
                       lambda d:d["composite"].update(source="last"),
                       lambda d:d.update(activationFenceMs=170000),
                       lambda d:d.update(raw=d["raw"]*1000)]:
            document=self.fixture();change(document)
            with self.assertRaises(ValueError):module.recompute(document)

    def test_raw_numeric_types_and_non_um_subtype_do_not_gain_price_eligibility(self):
        for key,value in [("st",2),("st",True),("st","1"),("q",100),("nq",10),("p",100000),("q"," 100"),("q","1_00"),("q","\uff11\uff10\uff10"),("m",1)]:
            document=self.fixture()
            for row in document["raw"]:row["payload"]["data"][key]=value
            with self.subTest(key=key,value=value), self.assertRaises(ValueError):module.recompute(document)
        for subtype in (None,1):
            document=self.fixture()
            for row in document["raw"]:
                if subtype is not None:row["payload"]["data"]["st"]=subtype
            self.assertEqual(module.recompute(document)["status"],"available")

    def test_empty_or_nonfinite_total_flow_cannot_produce_composite_response(self):
        for buy,sell in [(0,0),(1e308,1e308)]:
            document=self.fixture();document["composite"]["flow"].update(buyUsd=buy,sellUsd=sell)
            actual=module.recompute(document)
            self.assertIsNone(actual["logBps"])
            self.assertIsNone(actual["responsePerMillionNet"])
            self.assertAlmostEqual(actual["simpleBps"],10)

    def test_nonfinite_computed_return_is_rejected(self):
        document=self.fixture();document["composite"]["start"]["price"]=1e-308
        document["composite"]["end"]["price"]=1e308
        with self.assertRaises(ValueError):module.recompute(document)

    def test_gap_and_unknown_metadata_cannot_strengthen_result(self):
        document=self.fixture();document["gaps"]=[{"firstObservedMs":120000,"lastObservedMs":120000}]
        self.assertEqual(module.recompute(document)["status"],"unavailable")
        document=self.fixture();document["returnConvention"]="log_bps"
        with self.assertRaises(ValueError):module.recompute(document)

if __name__ == "__main__":unittest.main()
