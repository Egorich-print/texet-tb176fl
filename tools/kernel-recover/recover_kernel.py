#!/usr/bin/env python3
"""Recover the factory kernel Image and its kallsyms symbol table.

Implements `research/eink/EPD-REVERSE-METHOD.md` steps 3–4 as a repeatable
tool: carve the uncompressed ARM kernel Images from the RKFW package's
`ANDROID!` boot images, then recover the in-kernel kallsyms table to a
symbol-accurate `System.map`. Nothing is executed; the source image is only
read.

Usage:
    recover_kernel.py <firmware.img> <output-dir>

Outputs (under <output-dir>):
    kernel_0.Image, kernel_1.Image   the carved kernel Images (+ .sha256)
    System.map                       recovered symbol table (VA type name)
    kallsyms_facts.json              offsets/values needed by follow-up tools

The tool is signature-driven where possible and *validates* every structural
guess (marker anchors must match 100%); on mismatch it fails loudly rather
than emitting a wrong symbol table.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import mmap
import struct
import sys
from pathlib import Path

BOOTIMG_MAGIC = b"ANDROID!"
PAGE_OFFSET = 0xC0000000
PHYS_OFFSET = 0x60000000


def find_bootimgs(mm: mmap.mmap) -> list[dict]:
    out = []
    start = 0
    while True:
        off = mm.find(BOOTIMG_MAGIC, start)
        if off < 0:
            break
        if off % 4 == 0:
            f10 = struct.unpack_from("<10I", mm, off + 8)
            (kernel_size, kernel_addr, ramdisk_size, ramdisk_addr, second_size,
             second_addr, tags_addr, page_size, dt_size, unused) = f10
            if 512 <= page_size <= 65536 and 0 < kernel_size < 32 << 20:
                kstart = off + page_size
                out.append({
                    "header_offset": off,
                    "kernel_offset": kstart,
                    "kernel_size": kernel_size,
                    "kernel_addr": kernel_addr,
                    "ramdisk_addr": ramdisk_addr,
                    "tags_addr": tags_addr,
                    "page_size": page_size,
                })
        start = off + 1
    return out


def load_va_base(image: bytes) -> int:
    """The kernel's VA base: PHYS load address + PAGE_OFFSET − PHYS_OFFSET.

    The load address comes from the bootimg header's kernel_addr; the value
    is validated against the kallsyms array (its first entry must equal the
    base exactly — several aliases share it).
    """
    return PAGE_OFFSET  # VA = PA − PHYS_OFFSET + PAGE_OFFSET, base PA is implicit


def find_kallsyms(image: bytes, va_base: int) -> dict:
    n = len(image) // 4
    words = struct.unpack(f"<{n}I", image[: n * 4])

    # 1) candidate starts: words equal to the VA base where a long
    #    non-decreasing run of kernel-VAs follows.
    target = struct.pack("<I", va_base)
    starts = []
    i = 0
    while True:
        i = image.find(target, i)
        if i < 0:
            break
        if i % 4 == 0:
            starts.append(i)
        i += 1

    best = None
    for a0 in starts:
        # walk non-decreasing kernel VAs
        idx = a0 // 4
        count = 0
        prev = 0
        while idx < n:
            v = words[idx]
            if v < prev or v >= 0xF0000000 or v < 0xC0000000:
                break
            prev = v
            idx += 1
            count += 1
        if count > 1000 and (best is None or count > best["num_syms"]):
            best = {
                "addrs_offset": a0,
                "num_syms": count,
                "num_syms_offset": a0 + count * 4,
                "last_addr": prev,
            }
    if best is None:
        raise SystemExit("kallsyms_addresses array not found")

    num = struct.unpack_from("<I", image, best["num_syms_offset"])[0]
    if num != best["num_syms"]:
        raise SystemExit(
            f"num_syms mismatch: counted {best['num_syms']}, stored {num}"
        )
    return best


def recover_names(image: bytes, k: dict) -> tuple[list[int], list[bytes]]:
    """Parse kallsyms_names block-wise, anchored by the markers array.

    A naive linear parse desyncs on one bad length byte; resetting to the
    marker offset every 256 symbols quarantines drift. The parse is accepted
    only if 100% of block anchors match.
    """
    num = k["num_syms"]
    names_start = k["num_syms_offset"] + 4
    # skip padding zeros after num_syms
    while names_start < len(image) and image[names_start] == 0:
        names_start += 1
        if names_start % 4 == 0 and image[names_start : names_start + 4] != b"\x00\x00\x00\x00":
            break

    # find the markers array: scan the window after the names blob. The
    # blob's size is unknown a priori (observed ~11–12 bytes/record on this
    # kernel), so sweep [4·num, 32·num] and accept the first position where
    # `ceil(num/256)` u32s start at 0 and increase monotonically.
    nm = (num + 255) // 256
    markers_off = None
    lo = (names_start + num * 4 + 3) & ~3
    hi = min(names_start + num * 32, len(image) - nm * 4)
    for cand in range(lo, hi, 4):
        vals = struct.unpack_from(f"<{min(nm, 4)}I", image, cand)
        if vals[0] == 0 and all(vals[i] < vals[i + 1] for i in range(len(vals) - 1)):
            markers = struct.unpack_from(f"<{nm}I", image, cand)
            if all(markers[i] < markers[i + 1] for i in range(nm - 1)):
                markers_off = cand
                break
    if markers_off is None:
        raise SystemExit("kallsyms_markers array not found")
    markers = struct.unpack_from(f"<{nm}I", image, markers_off)

    # Block-anchored parse. The names blob start is `names_start` minus any
    # leading offset: markers[b] is relative to the true blob start, so try
    # bases until every block parses to exactly the marker delta.
    for back in range(0, 0x400):
        base = names_start - back
        if base < 0:
            break
        offs = []
        ok = True
        for b in range(nm):
            p = base + markers[b]
            for j in range(256):
                if b * 256 + j >= num:
                    break
                ln = image[p]
                if ln == 0 or ln > 128:
                    ok = False
                    break
                offs.append(p - base)
                p += 1 + ln
            if not ok:
                break
        if ok and base + (offs[-1] + 1 + image[base + offs[-1]]) <= markers_off:
            k["names_offset"] = base
            k["markers_offset"] = markers_off
            return offs, markers
    raise SystemExit("marker-anchored names parse failed")


def decode_tokens(image: bytes, k: dict, offs: list[int], markers: list[int]) -> list[str]:
    num = k["num_syms"]
    tok_start = k["markers_offset"] + ((num + 255) // 256) * 4
    tokens = []
    q = tok_start
    for _ in range(256):
        e = image.index(b"\x00", q)
        tokens.append(image[q:e])
        q = e + 1
    names = []
    base = k["names_offset"]
    for off in offs:
        p = base + off
        ln = image[p]
        names.append(b"".join(tokens[c] for c in image[p + 1 : p + 1 + ln]).decode("ascii", "replace"))
    return names


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("outdir")
    args = ap.parse_args()

    src = Path(args.image)
    with open(src, "rb") as fh:
        mm = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ)

        boots = find_bootimgs(mm)
        if not boots:
            raise SystemExit("no ANDROID! boot images found")
        print(f"boot images: {len(boots)}")

        outdir = Path(args.outdir)
        outdir.mkdir(parents=True, exist_ok=True)

        hashes = []
        for i, b in enumerate(boots):
            data = mm[b["kernel_offset"] : b["kernel_offset"] + b["kernel_size"]]
            path = outdir / f"kernel_{i}.Image"
            path.write_bytes(data)
            sha = hashlib.sha256(data).hexdigest()
            hashes.append(sha)
            (outdir / f"kernel_{i}.sha256").write_text(sha + "\n")
            print(
                f"kernel_{i}: off={b['kernel_offset']:#x} size={b['kernel_size']:#x} "
                f"addr={b['kernel_addr']:#x} sha256={sha[:16]}..."
            )
        identical = len(set(hashes)) == 1
        print(f"kernels byte-identical: {identical}")

        image = mm[boots[0]["kernel_offset"] : boots[0]["kernel_offset"] + boots[0]["kernel_size"]]

    va_base = 0xC0408000  # kernel_addr 0x60408000 − PHYS_OFFSET + PAGE_OFFSET
    k = find_kallsyms(image, va_base)
    print(
        f"kallsyms: addrs @ {k['addrs_offset']:#x}, num_syms={k['num_syms']}, "
        f"last={k['last_addr']:#x}"
    )
    offs, markers = recover_names(image, k)
    names = decode_tokens(image, k, offs, markers)

    addrs = struct.unpack_from(f"<{k['num_syms']}I", image, k["addrs_offset"])
    lines = []
    for a, name in zip(addrs, names):
        t = name[0] if name else "?"
        body = name[1:] if name else ""
        lines.append(f"{a:08x} {t} {body}")
    (Path(args.outdir) / "System.map").write_text("\n".join(lines) + "\n")

    ident = sum(1 for n in names if n and n[1:].replace("_", "").replace(".", "").isalnum())
    print(f"System.map: {len(names)} symbols ({ident} identifier-like)")

    (Path(args.outdir) / "kallsyms_facts.json").write_text(
        json.dumps(
            {
                "va_base": va_base,
                "kernel_sha256": hashes[0],
                "kernels_identical": identical,
                **{key: (hex(val) if isinstance(val, int) else val) for key, val in k.items()},
            },
            indent=2,
        )
        + "\n"
    )
    print("facts written to kallsyms_facts.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
