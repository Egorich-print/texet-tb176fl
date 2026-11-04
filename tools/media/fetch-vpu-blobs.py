#!/usr/bin/env python3
"""Fetch and verify the RK29xx VPU blobs from the public RK2918 tree.

The factory VPU service ships as two **uuencoded** objects in the Rockchip
BSP tree (`arch/arm/mach-rk29/vpu_service.uu`, `vpu_mem.uu`); the C sources
are not in the tree at all. They are the only description of the vendor's
user-space ABI that exists, and they are *not* part of the teXet firmware
image — so they have to be fetched separately.

This tool re-fetches them, uudecodes them, and verifies the SHA-256 of the
decoded objects against the inventory in
`research/media/RK29-VPU-REVERSE.md` — so the provenance can be re-checked
instead of remembered.

Usage:
    tools/media/fetch-vpu-blobs.py [outdir]
"""
from __future__ import annotations

import binascii
import hashlib
import os
import sys
import urllib.request

TREE = "https://github.com/DJNoXD/rockchip-kernel-rk2918"
REF = "39c3d4980d3a7451d5d7e0d7f64feb03f5516d72"
BASE = f"https://raw.githubusercontent.com/DJNoXD/rockchip-kernel-rk2918/{REF}/arch/arm/mach-rk29"

# The decoded objects, as inventoried in research/media/RK29-VPU-REVERSE.md.
EXPECTED = {
    "vpu_service.o": "c7058f6a9a6b9934cc6b7a851e159352fc0db4de3f08f32f3244a19f6c08d888",
    "vpu_mem.o": "1e59aab79b90a47991ce21c9883c2e2fb162a599d27af8ee96d5aea7405092ad",
}


def uudecode(data: bytes) -> bytes:
    """Decode a `begin 644 <name>` uuencoded file."""
    lines = data.split(b"\n")
    if not lines[0].startswith(b"begin "):
        raise ValueError("not a uuencoded file")
    out = bytearray()
    for line in lines[1:]:
        if line == b"end":
            break
        if not line or line == b"`":
            continue
        out += binascii.a2b_uu(line)
    return bytes(out)


def main(argv: list[str]) -> int:
    outdir = argv[0] if argv else "/tmp/vpu"
    os.makedirs(outdir, exist_ok=True)
    failures = 0
    for stem in ("vpu_service", "vpu_mem"):
        url = f"{BASE}/{stem}.uu"
        with urllib.request.urlopen(url, timeout=60) as fh:
            raw = fh.read()
        uu_path = os.path.join(outdir, f"{stem}.uu")
        with open(uu_path, "wb") as fh:
            fh.write(raw)
        obj = uudecode(raw)
        obj_path = os.path.join(outdir, f"{stem}.o")
        with open(obj_path, "wb") as fh:
            fh.write(obj)
        digest = hashlib.sha256(obj).hexdigest()
        expected = EXPECTED[obj_path.split("/")[-1]]
        ok = digest == expected
        failures += 0 if ok else 1
        print(f"{stem}: uu {len(raw)} B -> {os.path.basename(obj_path)} {len(obj)} B")
        print(f"  sha256 {digest} {'OK' if ok else 'MISMATCH, expected ' + expected}")
        print(f"  {obj_path}")
    print(f"tree: {TREE} @ {REF}")
    return 0 if failures == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
