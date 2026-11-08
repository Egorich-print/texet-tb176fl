#!/usr/bin/env python3
"""Check a dump of the EBC window against the kernel's own container rule.

Why this exists
---------------
The E-Ink LUT container is parsed out of RAM at `0x6BE00000` by
`epd_lut_analying` (`E-190`, `E-191`, `E-202`). The window can be dumped from
the running board with a plain `dd` over `/dev/mem` — the board has a root
shell — and this script turns that dump into a verdict.

The rule, confirmed at the instruction level:

  * `u32` size field at **+0**, and it must be **≤ 0x40000**;
  * the magic **`rkf:v`** at **+8** (checked by the *SPI* loader only — the
    NAND path does not look at it);
  * the vendor tag **`Einks`** or **`OED`** at **+0x1C**;
  * the header checksum `100·b[13] + 10·b[15] + b[17] == 5429`, over the
    **decimal** indices 13/15/17 (= hex `0x0D`/`0x0F`/`0x11`) — the *date
    string* is at hex `0x13`, where the two collide;
  * the 256 XOR-obfuscated weights at **+0x6D0** (seeds `0xAA55AA55` /
    `0x55AA55AA`);
  * a CRC-32 at **+size** — the *vendor* variant: MSB-first, polynomial
    **`0x04C10DB7`** (not the standard `0x04C11DB7`), init 0, no final
    inversion.

Usage
-----
    scripts/check-ebc-window.py research/device/uart/live/ebc-window-dump.txt
    scripts/check-ebc-window.py --raw window.bin
"""

from __future__ import annotations

import argparse
import re
import struct
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))
from validate_lut_blob import crc32_vendor  # noqa: E402

LINE = re.compile(r"^\s*([0-9a-fA-F]+)\s+((?:[0-9a-fA-F]+\s+)*[0-9a-fA-F]+)\s*$")
OFFSETS = (0xAA55AA55, 0x55AA55AA)


def parse_hexdump(text: str) -> bytes:
    """Pull the bytes out of a dump transcript.

    Three formats have to be handled, because the host's `hexdump` and the
    device's busybox `hexdump`/`od` do not agree:

    * **byte tokens** — `30 13 01 00 …`;
    * **16-bit little-endian words** — `1330 0001 0ad0 …` (BSD `hexdump`,
      the macOS default);
    * **octal bytes** — `060 063 061 …` (busybox `od -b`).

    The format is decided by the **width of the data tokens**, which is
    unambiguous (2 or 4 hex digits, or 3 octal digits). The address column is
    honoured, so a truncated or partial line still lands at the right place.
    The ASCII column (`|…|`) is cut off first — it can contain hex-looking
    text that would otherwise be read as data.
    """
    buffer = bytearray()
    for line in text.splitlines():
        body = line.split("|", 1)[0].rstrip()
        if not body.strip():
            continue
        match = LINE.match(body)
        if not match:
            continue
        tokens = match.group(2).split()
        widths = {len(tok) for tok in tokens}
        if not tokens:
            continue
        if widths == {3}:
            # Octal bytes (busybox `od -b`); the address is octal too.
            try:
                base = int(match.group(1), 8)
            except ValueError:
                continue
            try:
                data = bytes(int(tok, 8) for tok in tokens)
            except ValueError:
                continue
        elif widths <= {2, 4} and 4 in widths:
            # 16-bit little-endian words (BSD hexdump).
            try:
                base = int(match.group(1), 16)
            except ValueError:
                continue
            data = bytearray()
            for tok in tokens:
                word = int(tok, 16)
                data.append(word & 0xFF)
                data.append((word >> 8) & 0xFF)
            data = bytes(data)
        elif widths == {2}:
            # Plain bytes.
            try:
                base = int(match.group(1), 16)
            except ValueError:
                continue
            try:
                data = bytes.fromhex("".join(tokens))
            except ValueError:
                continue
        else:
            continue
        if len(buffer) < base:
            buffer.extend(b"\x00" * (base - len(buffer)))
        buffer[base:base + len(data)] = data
    return bytes(buffer)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("path", help="the hexdump transcript, or a raw binary with --raw")
    ap.add_argument("--raw", action="store_true")
    args = ap.parse_args(argv)

    data = Path(args.path).read_bytes() if args.raw else parse_hexdump(
        Path(args.path).read_text(errors="replace")
    )

    print(f"=== {len(data)} bytes ===")
    if not data:
        print("no bytes recovered from the dump")
        return 1

    size = struct.unpack_from("<I", data, 0)[0]
    print(f"size field @+0x00 : 0x{size:x} ({size})"
          f"{'  [OK: <= 0x40000]' if 0 < size <= 0x40000 else '  [FAIL: out of range]'}")
    if len(data) >= 13:
        print(f"magic @+0x08     : {data[8:13]!r}")
    if len(data) >= 0x24:
        print(f"tag @+0x1C       : {data[0x1C:0x24]!r}")
    if len(data) >= 0x1C:
        print(f"date @+0x13      : {data[0x13:0x1C]!r}")
    if len(data) >= 18:
        checksum = 100 * data[13] + 10 * data[15] + data[17]
        print(f"header checksum  : {checksum} (want 5429)"
              f"{'  [OK]' if checksum == 5429 else '  [FAIL]'}")

    if len(data) >= 0x7D0:
        raw = struct.unpack_from("<16I", data, 0x6D0)
        print(f"weights @+0x6D0  : {' '.join(f'{w:08x}' for w in raw[:8])} ...")
        # De-obfuscate the 256 words with the vendor's seed pair and look for a
        # plausible record table.
        words = list(struct.unpack_from("<256I", data, 0x6D0))
        for seed in OFFSETS:
            decoded = [(w ^ seed) & 0xFFFFFFFF for w in words]
            total = sum(decoded)
            print(f"  seed 0x{seed:08x} -> sum {total}, "
                  f"first {decoded[:6]}")
    else:
        print("weights @+0x6D0  : (not in this dump)")

    if 0 < size <= 0x40000 and len(data) >= size + 4:
        stored = struct.unpack_from("<I", data, size)[0]
        computed = crc32_vendor(data[0:size])
        print(f"crc @+0x{size:x}      : stored 0x{stored:08x} "
              f"computed 0x{computed:08x}"
              f"{'  [OK]' if stored == computed else '  [FAIL]'}")
    elif 0 < size <= 0x40000:
        print(f"crc @+0x{size:x}      : (not in this dump — "
              f"{size + 4 - len(data)} bytes short)")

    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
