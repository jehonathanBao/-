import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "bacm_allocation", Path(__file__).resolve().parents[1] / "bacm-allocation-check.py"
)
allocation = importlib.util.module_from_spec(spec)
spec.loader.exec_module(allocation)


class AllocationChecks(unittest.TestCase):
    def test_contiguous_unwritten_extents_are_reserved(self):
        self.assertEqual(allocation.validate_coverage([(0, 4096, 4096, 0x800), (4096, 12288, 4096, 1)], 8192), 2)

    def test_hole_rejected_even_when_metadata_inflates_block_count(self):
        with self.assertRaisesRegex(ValueError, "sparse_or_overlapping_extent"):
            allocation.validate_coverage([(0, 4096, 4096, 0), (8192, 16384, 4096, 1)], 12288)

    def test_incomplete_tail_rejected(self):
        with self.assertRaisesRegex(ValueError, "incomplete_allocation"):
            allocation.validate_coverage([(0, 4096, 4096, 1)], 8192)

    def test_unreserved_and_shared_extents_rejected(self):
        for flags in (0x2, 0x4, 0x2000, 0x8000):
            with self.subTest(flags=flags), self.assertRaisesRegex(ValueError, "unreserved_or_shared_extent"):
                allocation.validate_coverage([(0, 4096, 4096, flags)], 4096)

    def test_extent_overhead_is_deducted_from_external_reserve(self):
        size = 148999999488
        result = allocation.allocation_budget(size, size + 65536)
        self.assertEqual(result["externalReserveRemainingBytes"], 999934464)
        self.assertLessEqual(result["allocatedImageBytes"] + result["externalReserveRemainingBytes"], 150000000000)

    def test_size_budget_rejects_short_or_excessive_allocation(self):
        size = 148999999488
        for allocated in (size - 4096, size + allocation.MAX_OVERHEAD + 4096):
            with self.subTest(allocated=allocated), self.assertRaises(ValueError):
                allocation.allocation_budget(size, allocated)

    def test_extent_parser_structs_match_linux_abi(self):
        self.assertEqual(allocation.HEADER.size, 32)
        self.assertEqual(allocation.EXTENT.size, 56)


if __name__ == "__main__":
    unittest.main()
