#!/usr/bin/env python3
"""Decode a vendor E-Ink waveform blob end to end.

Pipeline (all steps taken from the factory kernel's disassembly):

1. `epd_lut_analying` @ `0xC05A0E30` validates the blob:
   size u32 at +0 (<= 0x40000), magic `Einks`/`OED` at +0x1C, and the
   trailing CRC-32 at +size.
2. The same function de-obfuscates the 256 u32 weights at `+0x6D0` by XORing
   them with the seed pair that belongs to the magic
   (`Einks` -> 0xAA55AA55 / 0x55AA55AA, `OED` -> swapped).
3. `zip_init` @ `0xC05A19F8` builds the Huffman tree from those weights.
4. `epd_lut_data_get` @ `0xC05A0840` picks the record for (mode, temperature):
   the temperature band table is a 0-terminated byte list at
   `temp_base = 0x91 + 0x40·path`, and the record offsets are u32 at
   `4·(temp_base − 0x1D) + 4·band`.
5. A record is `{u8 phases; 3 bytes; compressed stream at +4}` and the
   driver decodes `(phases + 3) / 4` bytes from it with `zip_decode`
   @ `0xC05A1B8C`.

Usage:
    tools/kernel-recover/decode_waveform.py <blob> [--json out.json]
"""
from __future__ import annotations

import json
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import zip_ref  # noqa: E402
from validate_lut_blob import validate  # noqa: E402

SEEDS = {
    b"Einks": (0xAA55AA55, 0x55AA55AA),
    b"OED": (0x55AA55AA, 0xAA55AA55),
}

# (name, temperature-band base, offset-table word base) per driver path.
# The offset table lives at BYTES = word_base * 4 - see the note in the
# report: the driver computes `ldr r2, [r3, r2, lsl #2]` with
# `r2 = band + word_base`, so the *word index* is what the disassembly
# shows, and the byte offset is four times that.
PATHS = (
    ("Mode1", 0x91, 0x74),
    ("Mode2", 0xD1, 0xB4),
    ("Mode3", 0x151, 0x134),
    ("Mode4", 0x191, 0x174),
    ("Default", 0x111, 0xF4),
)


def deobfuscate_weights(blob: bytes, kind: bytes) -> list[int]:
    seeds = SEEDS[kind]
    return [struct.unpack_from("<I", blob, 0x6D0 + 4 * i)[0] ^ seeds[i & 1]
            for i in range(256)]


def band_table(blob: bytes, temp_base: int) -> list[int]:
    span = blob[temp_base:temp_base + 50]
    end = span.find(0)
    return list(span[:end]) if end >= 0 else []


def decode_blob(blob: bytes) -> dict:
    verdict = validate(blob)
    if not verdict["ok"]:
        return {"ok": False, "verdict": verdict}
    kind = b"Einks" if blob[0x1C:0x21] == b"Einks" else b"OED"
    weights = deobfuscate_weights(blob, kind)
    table = zip_ref.zip_init(weights)
    paths = []
    for name, temp_base, word_base in PATHS:
        bands = band_table(blob, temp_base)
        offs = [struct.unpack_from("<I", blob, word_base * 4 + 4 * i)[0]
                for i in range(len(bands) + 1)]
        records = []
        for i, off in enumerate(offs):
            phases = blob[off]
            nxt = offs[i + 1] if i + 1 < len(offs) else len(blob)
            stream = blob[off + 4:nxt]
            out_len = (phases + 3) >> 2
            try:
                data = zip_ref.zip_decode(stream, out_len, table)
                error = None
            except ValueError as exc:
                data = b""
                error = str(exc)
            records.append({
                "band": i,
                "offset": off,
                "phases": phases,
                "compressed_bytes": len(stream),
                "decoded_bytes": out_len,
                "decoded_hex": data.hex(),
                "error": error,
            })
        paths.append({"path": name, "temp_base": temp_base,
                      "word_base": word_base, "bands": bands,
                      "offsets": offs, "records": records})
    return {"ok": True, "verdict": verdict, "kind": kind.decode(),
            "weight_sum": sum(weights), "paths": paths}


def report(result: dict) -> str:
    out = []
    if not result["ok"]:
        out.append(f"REJECTED by the kernel's rules: {result['verdict']['why']}")
        return "\n".join(out)
    v = result["verdict"]
    out.append(f"blob accepted: size field {v['size_field']:#x}, magic {result['kind']}, "
               f"CRC {v['crc_stored']}")
    out.append(f"temperature bands: {v['size_field'] and ''}"
               f"weight-table sum {result['weight_sum']}")
    out.append("")
    out.append(f"{'path':<8} {'band':>4} {'temp<=':>7} {'record@':>9} {'phases':>7} "
               f"{'comp':>7} {'dec':>5}")
    for path in result["paths"]:
        bands = path["bands"]
        for rec in path["records"]:
            limit = bands[rec["band"]] if rec["band"] < len(bands) else 49
            flag = "" if rec["error"] is None else "  <-- FAILED"
            out.append(f"{path['path']:<8} {rec['band']:>4} {limit:>7} "
                       f"{rec['offset']:#9x} {rec['phases']:>7} "
                       f"{rec['compressed_bytes']:>7} {rec['decoded_bytes']:>5}{flag}")
    return "\n".join(out)


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__)
        return 2
    path = argv[0]
    blob = open(path, "rb").read()
    result = decode_blob(blob)
    print(report(result))
    if "--json" in argv:
        dest = argv[argv.index("--json") + 1]
        with open(dest, "w") as fh:
            json.dump(result, fh, indent=2)
        print(f"\njson written to {dest}")
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
