#!/usr/bin/env python3
"""Decode the factory kernel's board-data resource table.

The RK29 kernel carries a board-data blob: a packed table of NUL-separated
resource names plus a table of records `{start, end, name_ptr, flags}` where

    flags 0x200 = IORESOURCE_MEM
    flags 0x400 = IORESOURCE_IRQ

The names live in one blob, the records in another; the link is a virtual
address that has to be resolved against the blob's load base. This tool finds
the base by anchoring on a resource whose address is already known (the EBC
register block), then prints every resource it can decode.

Usage:
    tools/kernel-recover/parse_board_data.py <kernel_partition.bin>

The input is the *partition payload* (the uncompressed RKAF content of the
`kernel` partition), not the recovered kernel Image: the board data is a
separate blob with its own layout.
"""
from __future__ import annotations

import re
import struct
import sys

# Resources already known from other evidence; used to find the blob's base.
ANCHOR_NAME = b"ebc reg"
ANCHOR_VA = 0xC086347D          # the VA of that string in the factory kernel
FLAGS = {0x200: "MEM", 0x400: "IRQ", 0x600: "MEM|IRQ", 0x800: "?"}
NAME_RE = re.compile(r"[a-z][a-z0-9_ ]*[a-z0-9]\Z")


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    data = open(sys.argv[1], "rb").read()

    name_off = data.find(ANCHOR_NAME)
    if name_off < 0:
        print("anchor resource name not found — is this the right payload?")
        return 1
    base = ANCHOR_VA - name_off
    print(f"blob base (VA -> file offset) = {base:#x}")

    def name_of(va: int) -> str | None:
        off = va - base
        if off < 0 or off >= len(data):
            return None
        end = data.find(b"\x00", off)
        if end < 0 or end - off > 40:
            return None
        s = data[off:end]
        if not s or any(c < 0x20 or c > 0x7E for c in s):
            return None
        return s.decode("ascii", "replace")

    found: dict[tuple[str, int, int, int], int] = {}
    for p in range(0, len(data) - 16, 4):
        start, end, name_ptr, flags = struct.unpack_from("<IIII", data, p)
        if flags not in FLAGS:
            continue
        nm = name_of(name_ptr)
        if not nm or not NAME_RE.match(nm):
            continue
        if start == 0 and end == 0 or end < start:
            continue
        found.setdefault((nm, start, end, flags), p)

    print(f"\n{len(found)} board resources:\n")
    for (nm, start, end, flags), off in sorted(found.items(), key=lambda kv: kv[0][1]):
        kind = FLAGS.get(flags, hex(flags))
        size = (end - start + 1) if end > start else 0
        extra = f"  ({size} bytes)" if size else ""
        print(f"  {nm:20s} {start:#012x} .. {end:#012x}  {kind}{extra}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
