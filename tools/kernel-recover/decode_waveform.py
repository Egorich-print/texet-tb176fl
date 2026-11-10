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
4. `epd_lut_data_get` @ `0xC05A0840` picks the record for (slot, temperature).
   The factory has **six** record formats ("slots"), not one: the refresh-mode
   id chooses the slot through a thirteen-entry dispatch table
   (`ebc_register_update` @ `0xC05A2130`, file `0x19A1E4`), and the slot
   chooses the block that reads the record:

       | mode | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 | 11 | 12 |
       | slot | 5 | 2 | 6 | 2 | 2 | 1 | 4 | 2 | 2 | 2 |  3 |  2 |  6 |

   Each slot has its own temperature-band table (a 0-terminated byte list at
   `temp_base`), its own offset table (u32 at `4·(temp_base − 0x1D) + 4·band`,
   in words `word_base = temp_base − 0x1D`), its own decode length and its
   own expansion:

       | slot | block      | temp base | word base | decoded bytes | expansion |
       | 1    | 0xC05A08F0 | 0x91      | 0x74      | (phases+3)/4  | `rst_format_change` (0xC05A06E0) -> phases*64 |
       | 2    | 0xC05A09D0 | 0xD1      | 0xB4      | phases*64     | none |
       | 3    | 0xC05A0A58 | 0x151     | 0x134     | phases*64     | none |
       | 4    | 0xC05A0AD8 | 0x191     | 0x174     | phases*8      | `gray2_data_change` (0xC05A0768) -> phases*64 |
       | 5    | 0xC05A0BA0 | 0xD1      | 0xB4      | phases*64     | none, then the `0x191` record merged in |
       | 6    | 0xC05A0D54 | 0x111     | 0xF4      | phases*64     | none |

   ⇒ **only mode 5 uses the RST form.** The modes this board drives — 2
   (`EPD_FULL_GC16`) and 12 (`EPD_A2`) — use slot 6 and decode their table
   **directly**, so slot 1's rule must not be applied to them (that is what
   staged 640 zero bytes into the EBC's DSP aperture; see
   `research/eink/EBC-PHASE-TABLE.md`).

   **Slot 5's second stage.** Slot 5's block decodes the `0xD1` record as
   `phases * 64` and then walks the `0x191` table **again**
   (`0xC05A0C48`), decodes that record as `phases * 8` (`0xC05A0CE4`) and
   merges its two 2-bit codes into every word of the first table
   (`0xC05A0CF8`–`0xC05A0D44`): the word's bits 0-1 and 30-31 are replaced,
   its bits 2-29 survive.  The second record is the one of the **same
   temperature** in the `0x191` table — the factory looks the temperature up
   again, so the two tables need not share their band boundaries.

   **The zero-phase fallbacks the model does not follow.** The factory sends
   a record that declares **no** phases to another slot's block: slot 3
   (`beq #0xC05A09D0` @ `0xC05A0AD0`) falls back to **slot 2** and slot 6
   (`beq #0xC05A0AD8` @ `0xC05A0DCC`) falls back to **slot 4**.  The project
   deliberately does **not** model that: a record without phases means "no
   waveform", and the driver refuses the update instead of driving another
   mode's table.  This tool reports such a record as the empty table it
   decodes to and does not follow the fallback.

5. A record is `{u8 phases; 3 bytes; compressed stream at +4}`; the driver
   decodes it with `zip_decode` @ `0xC05A1B8C` into the **slot's** length and
   then applies the **slot's** expansion.

Usage:
    tools/kernel-recover/decode_waveform.py <blob> [--json out.json]
"""
from __future__ import annotations

import hashlib
import json
import os
import struct
import sys
from typing import NamedTuple

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import zip_ref  # noqa: E402
from validate_lut_blob import validate  # noqa: E402

SEEDS = {
    b"Einks": (0xAA55AA55, 0x55AA55AA),
    b"OED": (0x55AA55AA, 0xAA55AA55),
}


class Slot(NamedTuple):
    """One of the factory's six record formats."""

    number: int          # the slot the mode dispatches to
    block: int           # the block of `epd_lut_data_get` that reads it
    name: str            # the path the factory's table belongs to
    temp_base: int       # the temperature-band table's base
    word_base: int       # the offset table's word base (temp_base - 0x1D)
    expansion: str       # "rst" | "gray2" | "none"
    secondary: int | None  # the base of a second table the slot merges


# The factory's six record formats.  The offset table lives at BYTES =
# word_base * 4 - see the note in the report: the driver computes
# `ldr r2, [r3, r2, lsl #2]` with `r2 = band + word_base`, so the *word
# index* is what the disassembly shows, and the byte offset is four times
# that.
SLOTS = (
    Slot(1, 0xC05A08F0, "Mode1", 0x91, 0x74, "rst", None),
    Slot(2, 0xC05A09D0, "Mode2", 0xD1, 0xB4, "none", None),
    Slot(3, 0xC05A0A58, "Mode3", 0x151, 0x134, "none", None),
    Slot(4, 0xC05A0AD8, "Mode4", 0x191, 0x174, "gray2", None),
    Slot(5, 0xC05A0BA0, "Mode2", 0xD1, 0xB4, "none", 0x191),
    Slot(6, 0xC05A0D54, "Default", 0x111, 0xF4, "none", None),
)

# The refresh-mode id -> slot map: the thirteen-entry dispatch table at file
# 0x19A1E4 (`ebc_register_update` @ `0xC05A2130`), whose per-mode blocks load
# the slot into `r1` (`mov r1, #imm`).
MODE_SLOTS = (5, 2, 6, 2, 2, 1, 4, 2, 2, 2, 3, 2, 6)

# How many bytes each slot decodes out of a record, and what it does with
# them.  The decode lengths are the factory's own arithmetic:
#   `rst`   - slot 1: `(phases + 3) / 4` (`add r7, r6, #3` + `asr r7, r7, #2`
#             @ `0xC05A0964`);
#   `gray2` - slot 4: `phases * 8` (`lsl r7, r6, #3` @ `0xC05A0B4C`);
#   `none`  - slots 2, 3, 5, 6: `phases * 64` (`lsl r6, r6, #6`).
DECODE_RULES = {
    "rst": "(phases+3)/4",
    "gray2": "phases*8",
    "none": "phases*64",
}

EXPANSIONS = {
    "rst": "rst_format_change (0xC05A06E0) -> phases*64",
    "gray2": "gray2_data_change (0xC05A0768) -> phases*64",
    "none": "none",
}


def deobfuscate_weights(blob: bytes, kind: bytes) -> list[int]:
    seeds = SEEDS[kind]
    return [struct.unpack_from("<I", blob, 0x6D0 + 4 * i)[0] ^ seeds[i & 1]
            for i in range(256)]


def band_table(blob: bytes, temp_base: int) -> list[int]:
    span = blob[temp_base:temp_base + 50]
    end = span.find(0)
    return list(span[:end]) if end >= 0 else []


def record_offsets(blob: bytes, word_base: int, count: int) -> list[int]:
    """The u32 record offsets of a table: `word_base * 4 + 4 * band`."""
    return [struct.unpack_from("<I", blob, word_base * 4 + 4 * i)[0]
            for i in range(count)]


def band_for_temp(boundaries: list[int], temp: int) -> int:
    """The band index the factory's scan gives for a temperature.

    The scan counts the boundaries that are `<= temp`
    (`epd_lut_data_get` @ `0xC05A091C`).
    """
    index = 0
    for boundary in boundaries:
        if boundary <= temp:
            index += 1
        else:
            break
    return index


def band_temp(boundaries: list[int], band: int) -> int:
    """A temperature inside the band — the factory looks records up by it.

    Band 0 covers 0…2 °C, band `n` starts at `boundaries[n-1]`, and the last
    entry (the offset table's end sentinel) starts at `boundaries[-1]`.
    """
    return 0 if band == 0 else boundaries[band - 1]


def decode_len(expansion: str, phases: int) -> int:
    """The number of bytes the factory decodes out of this slot's record."""
    if expansion == "rst":
        return (phases + 3) >> 2
    if expansion == "gray2":
        return phases * 8
    return phases * 64


def expand_rst(intermediate: bytes, phases: int) -> bytes:
    """The factory's `rst_format_change` @ `0xC05A06E0`.

    The intermediate is read as u32 groups of **16 phases**; each group word
    holds sixteen 2-bit fields, one per grey level, and each field is
    broadcast into all sixteen 2-bit lanes of a word (`v | v<<2 | ... |
    v<<30`).  The layout the factory writes is `[group][level][phase]`, i.e.
    byte offset `group * 1024 + level * 64 + phase * 4`, and the output is
    `phases * 64` bytes.

    The Python twin of the Rust `expand_rst`; the kernel's own code was
    checked against it in `tools/kernel-recover/verify_rst_emulation.py`.
    """
    groups = (phases + 15) // 16
    out = bytearray(phases * 64)
    for group in range(groups):
        chunk = intermediate[group * 4:group * 4 + 4]
        # The factory reads the group word with `ldr` (`0xC05A06FC`), which
        # reads up to three bytes past the end of the `(phases + 3) / 4`-byte
        # intermediate.  The missing bytes are taken as zero here - the same
        # choice the Rust `expand_rst` makes.
        word = struct.unpack_from("<I", chunk + b"\x00" * (4 - len(chunk)))[0]
        for level in range(16):
            value = (word >> (2 * level)) & 3
            lane = 0
            for shift in range(0, 32, 2):
                lane |= value << shift
            block = group * 1024 + level * 64
            for phase in range(16):
                off = block + phase * 4
                if off + 4 <= len(out):
                    out[off:off + 4] = struct.pack("<I", lane)
    return bytes(out)


def expand_gray2(intermediate: bytes, phases: int) -> bytes:
    """The factory's `gray2_data_change` @ `0xC05A0768`.

    The intermediate is **eight bytes per phase** - two u32 words - and the
    factory writes 64 bytes per phase: sixteen u32 words, one per lane:

        word[lane] = ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30)

    with `w0` = intermediate[phase * 8 .. phase * 8 + 4] and `w1` =
    intermediate[phase * 8 + 4 .. phase * 8 + 8] (both little endian); the
    word's byte offset is `phase * 64 + lane * 4`.

    **What the two codes mean is still `UNKNOWN`** - this is the factory's
    instruction sequence, not an interpretation of the DSP's format.
    """
    out = bytearray(phases * 64)
    for phase in range(phases):
        base = phase * 8
        w0 = struct.unpack_from("<I", intermediate, base)[0]
        w1 = struct.unpack_from("<I", intermediate, base + 4)[0]
        for lane in range(16):
            word = ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30)
            off = phase * 64 + lane * 4
            out[off:off + 4] = struct.pack("<I", word)
    return bytes(out)


def merge_gray2(table: bytes, intermediate: bytes, phases: int) -> bytes | None:
    """The factory's inline 2-bit merge @ `0xC05A0CF8`–`0xC05A0D44`.

    Slot 5's block merges the **second** record's codes into the table the
    first record produced.  For every phase of the second record and every
    one of that phase's sixteen words, the word keeps its bits 2-29 and gets
    the second record's bottom pair in bits 0-1 and its top pair in bits
    30-31 (`bic r8, r8, #0xc0000003`, then the two `orr`s):

        word[lane] = (word[lane] & ~0xC0000003)
                     | ((w0 >> (2 * lane)) & 3)
                     | (((w1 >> (2 * lane)) & 3) << 30)

    with `w0`/`w1` the second record's two u32 words for that phase.

    Returns `None` when the second record has more phases than the table can
    hold - the factory would write past its own buffer there, and the Rust
    `merge_gray2` refuses the table instead.
    """
    out = bytearray(table)
    for phase in range(phases):
        src = phase * 8
        dst = phase * 64
        if dst + 64 > len(out):
            return None
        w0 = struct.unpack_from("<I", intermediate, src)[0]
        w1 = struct.unpack_from("<I", intermediate, src + 4)[0]
        for lane in range(16):
            off = dst + lane * 4
            word = struct.unpack_from("<I", out, off)[0]
            word &= ~0xC0000003
            word |= ((w0 >> (2 * lane)) & 3) | (((w1 >> (2 * lane)) & 3) << 30)
            out[off:off + 4] = struct.pack("<I", word)
    return bytes(out)


def expand(data: bytes, expansion: str, phases: int) -> bytes:
    """Turn a decoded record into the table the controller is driven with."""
    if expansion == "rst":
        return expand_rst(data, phases)
    if expansion == "gray2":
        return expand_gray2(data, phases)
    return data


def modes_of(slot: int) -> list[int]:
    """The refresh-mode ids that dispatch to this slot."""
    return [mode for mode, mapped in enumerate(MODE_SLOTS) if mapped == slot]


def merge_second(blob: bytes, tree, second, table: bytes, temp: int) -> tuple[bytes | None, dict]:
    """Slot 5's second stage: the `0x191` record's codes merged into a table.

    `second` is the secondary table's (band table, offset table); `table` is
    what the slot's own record decoded to; `temp` is the temperature of the
    band being merged - the factory looks it up in the secondary table again.
    Returns the merged table (or `None`) and what is known about the second
    record.
    """
    second_bands, second_offs = second
    band = band_for_temp(second_bands, temp)
    off = second_offs[band]
    phases = blob[off]
    nxt = second_offs[band + 1] if band + 1 < len(second_offs) else len(blob)
    stream = blob[off + 4:nxt]
    info = {"secondary_band": band,
            "secondary_offset": off,
            "secondary_phases": phases,
            "secondary_decoded_bytes": phases * 8}
    try:
        intermediate = zip_ref.zip_decode(stream, phases * 8, tree)
    except ValueError as exc:
        info["merge_error"] = str(exc)
        return None, info
    merged = merge_gray2(table, intermediate, phases)
    if merged is None:
        info["merge_error"] = (f"the second record's {phases} phases do not fit "
                               f"the table's {len(table) // 64} phases")
        return None, info
    info["merge_error"] = None
    info["merged_bytes"] = phases * 64
    return merged, info


def decode_blob(blob: bytes) -> dict:
    verdict = validate(blob)
    if not verdict["ok"]:
        return {"ok": False, "verdict": verdict}
    kind = b"Einks" if blob[0x1C:0x21] == b"Einks" else b"OED"
    weights = deobfuscate_weights(blob, kind)
    tree = zip_ref.zip_init(weights)
    slots = []
    for slot in SLOTS:
        bands = band_table(blob, slot.temp_base)
        offs = record_offsets(blob, slot.word_base, len(bands) + 1)
        second = None
        if slot.secondary is not None:
            second_bands = band_table(blob, slot.secondary)
            second = (second_bands,
                      record_offsets(blob, slot.secondary - 0x1D, len(second_bands) + 1))
        records = []
        for i, off in enumerate(offs):
            phases = blob[off]
            nxt = offs[i + 1] if i + 1 < len(offs) else len(blob)
            stream = blob[off + 4:nxt]
            out_len = decode_len(slot.expansion, phases)
            try:
                data = zip_ref.zip_decode(stream, out_len, tree)
                expanded = expand(data, slot.expansion, phases)
                error = None
            except ValueError as exc:
                data = b""
                expanded = b""
                error = str(exc)
            record = {
                "slot": slot.number,
                "band": i,
                "offset": off,
                "phases": phases,
                "compressed_bytes": len(stream),
                "decoded_bytes": out_len,
                "decoded_hex": data.hex(),
                "expanded_bytes": len(expanded),
                "expanded_hex": expanded.hex(),
                "expanded_sha256": hashlib.sha256(expanded).hexdigest(),
                "error": error,
            }
            # A record without phases is "no waveform" - there is nothing to
            # merge into, and the Rust `LutSlot` refuses the record outright
            # (`expand` returns `None` for `phases == 0`).
            if second is not None and error is None and phases:
                merged, info = merge_second(blob, tree, second, expanded,
                                            band_temp(bands, i))
                record.update(info)
                if merged is not None:
                    record["expanded_bytes"] = len(merged)
                    record["expanded_hex"] = merged.hex()
                    record["expanded_sha256"] = hashlib.sha256(merged).hexdigest()
            records.append(record)
        text = EXPANSIONS[slot.expansion]
        if slot.secondary is not None:
            text += f" + gray2 merge of the 0x{slot.secondary:X} table"
        slots.append({"slot": slot.number, "name": slot.name, "block": slot.block,
                      "temp_base": slot.temp_base, "word_base": slot.word_base,
                      "expansion": slot.expansion, "expansion_text": text,
                      "secondary_temp_base": slot.secondary,
                      "decode": DECODE_RULES[slot.expansion],
                      "modes": modes_of(slot.number),
                      "bands": bands, "offsets": offs, "records": records})
    return {"ok": True, "verdict": verdict, "kind": kind.decode(),
            "weight_sum": sum(weights), "slots": slots}


def report(result: dict) -> str:
    out = []
    if not result["ok"]:
        out.append(f"REJECTED by the kernel's rules: {result['verdict']['why']}")
        return "\n".join(out)
    v = result["verdict"]
    out.append(f"blob accepted: size field {v['size_field']:#x}, magic {result['kind']}, "
               f"CRC {v['crc_stored']}")
    out.append(f"weight-table sum {result['weight_sum']}")
    out.append("")
    out.append("the factory's six record formats:")
    out.append(f"{'slot':>4} {'block':>10} {'modes':<24} {'table':>6} "
               f"{'decode':>14}  expansion")
    for slot in result["slots"]:
        modes = ",".join(str(mode) for mode in slot["modes"]) or "-"
        out.append(f"{slot['slot']:>4} {slot['block']:#10x} {modes:<24} "
                   f"{slot['temp_base']:#6x} {slot['decode']:>14}  "
                   f"{slot['expansion_text']}")
    out.append("")
    out.append(f"{'slot':>4} {'band':>4} {'temp<=':>7} {'record@':>9} {'phases':>7} "
               f"{'comp':>7} {'decoded':>8} {'expanded':>8} {'merge':>12}  sha256")
    for slot in result["slots"]:
        bands = slot["bands"]
        for rec in slot["records"]:
            limit = bands[rec["band"]] if rec["band"] < len(bands) else 49
            error = rec["error"] or rec.get("merge_error")
            flag = "" if error is None else "  <-- FAILED"
            merge = "-"
            if rec.get("secondary_offset") is not None:
                merge = f"{rec['secondary_offset']:#x}+{rec['secondary_phases']}"
            out.append(f"{rec['slot']:>4} {rec['band']:>4} {limit:>7} "
                       f"{rec['offset']:#9x} {rec['phases']:>7} "
                       f"{rec['compressed_bytes']:>7} {rec['decoded_bytes']:>8} "
                       f"{rec['expanded_bytes']:>8} {merge:>12}  "
                       f"{rec['expanded_sha256']}{flag}")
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
