#!/usr/bin/env python3
"""Read-only Linux extent verification; unwritten preallocation is valid data space."""

import json
import os
import stat
import struct
import sys

FIEMAP = 0xC020660B
HEADER = struct.Struct("=QQIIII")
EXTENT = struct.Struct("=QQQQQIIII")
BATCH_SIZE = 128
MAX_EXTENTS = 524288
MAX_OVERHEAD = 16 * 1024 * 1024
EXTERNAL_RESERVE = 1000000000
# LAST, UNWRITTEN and MERGED are valid for reserved, private physical extents.
ALLOWED_FLAGS = 0x0001 | 0x0800 | 0x1000


def validate_coverage(extents, size):
    end = 0
    count = 0
    for logical, physical, length, flags in extents:
        count += 1
        if count > MAX_EXTENTS or length <= 0 or physical <= 0:
            raise ValueError("invalid_or_excessive_extents")
        if flags & ~ALLOWED_FLAGS:
            raise ValueError("unreserved_or_shared_extent")
        if logical != end:
            raise ValueError("sparse_or_overlapping_extent")
        end = logical + length
        if end >= size:
            return count
    raise ValueError("incomplete_allocation")


def extent_batches(fd, size):
    import fcntl

    start = 0
    for _ in range(MAX_EXTENTS // BATCH_SIZE + 1):
        buffer = bytearray(HEADER.size + BATCH_SIZE * EXTENT.size)
        # FIEMAP_FLAG_SYNC flushes pending allocation before reading the mapping.
        HEADER.pack_into(buffer, 0, start, size - start, 1, 0, BATCH_SIZE, 0)
        fcntl.ioctl(fd, FIEMAP, buffer, True)
        mapped = HEADER.unpack_from(buffer)[3]
        if not 0 < mapped <= BATCH_SIZE:
            return
        last = 0
        for index in range(mapped):
            logical, physical, length, _, _, flags, _, _, _ = EXTENT.unpack_from(
                buffer, HEADER.size + index * EXTENT.size
            )
            yield logical, physical, length, flags
            start = logical + length
            last = flags
        if start >= size or last & 1:
            return
    raise ValueError("extent_limit_exceeded")


def allocation_budget(size, allocated):
    overhead = allocated - size
    if not 0 <= overhead <= MAX_OVERHEAD:
        raise ValueError("allocation_size_outside_budget")
    remaining = EXTERNAL_RESERVE - overhead
    if allocated + remaining > 150000000000:
        raise ValueError("total_budget_exceeded")
    return {
        "allocatedImageBytes": allocated,
        "allocationOverheadBytes": overhead,
        "externalReserveRemainingBytes": remaining,
    }


def check_image(path, size):
    if sys.platform != "linux" or size <= 0:
        raise ValueError("linux_and_positive_size_required")
    fd = os.open(path, os.O_RDONLY | os.O_CLOEXEC | os.O_NOFOLLOW)
    try:
        before = os.fstat(fd)
        if not stat.S_ISREG(before.st_mode) or before.st_nlink != 1 or before.st_size != size:
            raise ValueError("unsafe_image")
        count = validate_coverage(extent_batches(fd, size), size)
        after = os.fstat(fd)
        if after.st_size != size or after.st_nlink != 1:
            raise ValueError("image_changed")
        result = allocation_budget(size, after.st_blocks * 512)
        result["extentCount"] = count
        return result
    finally:
        os.close(fd)


if __name__ == "__main__":
    try:
        if len(sys.argv) != 3:
            raise ValueError("usage_image_and_expected_bytes")
        print(json.dumps(check_image(sys.argv[1], int(sys.argv[2])), separators=(",", ":")))
    except (OSError, ValueError, struct.error) as error:
        # Never print paths or file contents. Only selected validation categories.
        reason = str(error) if isinstance(error, ValueError) else "allocation_inspection_failed"
        print("BACM allocation check failed: " + reason, file=sys.stderr)
        sys.exit(1)
