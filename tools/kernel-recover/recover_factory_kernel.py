#!/usr/bin/env python3
"""Recover the factory kernel Image and its symbol table from a teXet update image.

The teXet TB-176FL update package (`teXet_TB-176FL_firmware_v1.0.img`) is a
Rockchip RKFW container. Its "kernel" item is a **raw ARM kernel Image** (not a
zImage): the file holds one contiguous virtual-address range, so a single
constant `K` maps every virtual address to a file offset:

    file_offset = VA - K

The mission needed three things from that kernel and could not get them without
the device:

* the **NAND controller driver** that this board actually runs (Q-002),
* the **waveform container format** the E-Ink driver parses (Q-003),
* the **symbol table**, so a claim about "what the kernel does" can point at
  code rather than at a string.

This tool recovers the Image and the symbol table *by signature*, and it
refuses to emit anything it cannot anchor:

1. The kernel's virtual base comes from the board's own parameter block
   (`KERNEL_IMG=0x60408000` -> `VA = 0xC0408000`); it is not guessed.
2. The kallsyms **address array** is found by walking a long non-decreasing
   run of kernel virtual addresses, then the **names** are parsed with the
   marker-anchored method of `recover_kernel.py` (a naive linear parse
   desynchronises on one bad length byte).
3. The file-to-VA constant `K` is fixed by **two independent anchors** that
   must agree: the `__kstrtab_*` strings (data) and the ARM `__error` pattern
   (text). If they disagree, the tool fails instead of guessing.
4. The carved Image is validated: the Linux banner must land exactly where
   `linux_banner` says, and `__error` must decode to a branch-to-self.

Nothing is executed; the update image is only read.

Usage:
    recover_factory_kernel.py <firmware.img> <output-dir>

Outputs (under <output-dir>):
    kernel_0.Image, kernel_1.Image   the carved kernel Images (+ .sha256)
    System.map                       recovered symbol table (VA type name)
    kallsyms_facts.json              the anchors and offsets that were used
    nand-chip-table.tsv              Rockchip's flash-id table, decoded
    nand-manuf-table.tsv             Rockchip's manufacturer-id table, decoded
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import struct
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from recover_kernel import decode_tokens, find_kallsyms, recover_names  # noqa: E402

# The board's parameter block says the kernel is loaded at 0x60408000, and the
# ARM virtual base is 0xC0000000 with a 0x60000000 physical offset.
KERNEL_VA_BASE = 0xC0408000
KERNEL_VA_MIN = 0xC0000000
KERNEL_VA_MAX = 0xC1000000

LINUX_BANNER = b"Linux version "
GZIP_MAGIC = b"\x1f\x8b\x08"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def find_banners(image: bytes) -> list[int]:
    """Every 'Linux version ' offset in the image (the kernel's own banner)."""
    out = []
    start = 0
    while True:
        off = image.find(LINUX_BANNER, start)
        if off < 0:
            break
        out.append(off)
        start = off + 1
    return out


def looks_like_va_run(image: bytes, off: int) -> bool:
    """Cheap pre-check: do the words after `off` look like sorted kernel VAs?"""
    prev = 0
    for i in range(1, 8):
        (value,) = struct.unpack_from("<I", image, off + i * 4)
        if not (KERNEL_VA_MIN <= value < KERNEL_VA_MAX) or value < prev:
            return False
        prev = value
    return True


def find_kallsyms_array(image: bytes) -> dict:
    """Locate the kallsyms address array and parse the symbol names.

    The address array is a sorted list of kernel virtual addresses. It is found
    by walking a long non-decreasing run that starts at the kernel's own base
    address, exactly as `recover_kernel.find_kallsyms` does; the names are
    then parsed with the marker-anchored method, which validates every block.
    """
    k = find_kallsyms(image, KERNEL_VA_BASE)
    offs, markers = recover_names(image, k)
    names = decode_tokens(image, k, offs, markers)
    addrs = struct.unpack_from(f"<{k['num_syms']}I", image, k["addrs_offset"])
    # A kallsyms name carries its type as its first character ("t", "T", "r"...).
    plain = [n[1:] if n else "" for n in names]
    return {"k": k, "addrs": addrs, "names": names, "plain": plain}


def kstrtab_anchor(image: bytes, addrs, plain, window: tuple[int, int]) -> dict | None:
    """Fix the file-to-VA constant `K` from the `__kstrtab_*` strings.

    A `__kstrtab_X` symbol's address *is* the address of the bytes "X\\0", so
    finding those bytes in the file and subtracting gives `K`. Two independent
    symbols have to agree, otherwise the anchor is not trusted.

    The search is limited to `window` (the .rodata neighbourhood of the
    kallsyms tables): the string also occurs in the symbol *names* blob, and
    scanning the whole 160 MB package for every name would be pointless.
    """
    votes: dict[int, list[str]] = {}
    lo, hi = window
    seen = 0
    for addr, name in zip(addrs, plain):
        if not name.startswith("__kstrtab_"):
            continue
        seen += 1
        if seen > 64:
            break
        text = name[len("__kstrtab_") :].encode("ascii", "replace") + b"\x00"
        pos = lo
        while pos < hi:
            off = image.find(text, pos, hi)
            if off < 0:
                break
            k = addr - off
            votes.setdefault(k, []).append(name)
            pos = off + 1
    best = None
    for k, voters in votes.items():
        if len(set(voters)) >= 2 and (best is None or len(voters) > len(best[1])):
            best = (k, voters)
    return {"k": best[0], "voters": sorted(set(best[1]))} if best else None


def text_anchor(image: bytes, addrs, plain, k: int) -> dict | None:
    """Independently check `K` against the ARM `__error` pattern.

    `__error` is the kernel's undefined-instruction trap: an endless loop
    (`b .`) or a UDF word. It lives in the *text* segment, so it validates the
    same constant from the other end of the image.
    """
    for addr, name in zip(addrs, plain):
        if name != "__error":
            continue
        off = addr - k
        if not (0 <= off <= len(image) - 8):
            return None
        word = struct.unpack_from("<I", image, off)[0]
        nxt = struct.unpack_from("<I", image, off + 4)[0]
        # ARM's `__error` is either a UDF word or an endless loop: a `b` whose
        # target is the trap instruction itself.
        def target(insn: int, at: int) -> int | None:
            if (insn & 0x0E000000) != 0x0A000000:
                return None
            delta = insn & 0x00FFFFFF
            if delta & 0x800000:
                delta -= 0x1000000
            return at + 8 + delta * 4

        udf = word == 0xE320F000
        endless = target(word, addr) == addr or target(nxt, addr + 4) == addr
        return {"offset": off, "word": word, "endless": endless, "udf": udf,
                "next": nxt}
    return None


BOOTIMG_MAGIC = b"ANDROID!"


def carve(image: bytes, k: int) -> tuple[int, int, str]:
    """The kernel Image's file range, from its first byte to its last.

    The image starts at the kernel's base virtual address (the ARM exception
    vector table). Where the package also carries the `ANDROID!` boot-image
    header, that header's declared kernel size is used, so the artefact is
    byte-identical to the kernel the *device* stores in its own flash
    (E-144). Without the header the carve ends at the last non-zero byte
    before the next package item (the RAM-disk gzip).
    """
    start = KERNEL_VA_BASE - k
    if start < 0:
        raise SystemExit(f"kernel start {start:#x} is before the file")
    end = image.find(GZIP_MAGIC, start)
    if end < 0:
        raise SystemExit("no RAM-disk gzip found after the kernel")
    while end > start and image[end - 1] == 0:
        end -= 1

    # The boot-image header sits one page before the kernel payload.
    page = None
    for candidate in range(max(0, start - 0x10000), start):
        if image[candidate : candidate + 8] != BOOTIMG_MAGIC:
            continue
        page_size, = struct.unpack_from("<I", image, candidate + 8 + 7 * 4)
        kernel_size, = struct.unpack_from("<I", image, candidate + 8)
        kernel_addr, = struct.unpack_from("<I", image, candidate + 8 + 4)
        if page_size in (512, 2048, 4096, 8192, 16384, 32768, 65536):
            if candidate + page_size == start and kernel_addr == 0x60408000:
                page = (candidate, page_size, kernel_size)
                break
    if page is not None:
        _, _, kernel_size = page
        return start, start + kernel_size, "bootimg header"
    return start, end, "last non-zero byte before the next item"


def decode_nand_tables(image: bytes, addrs, plain, k: int) -> dict:
    """Decode Rockchip's flash-id and manufacturer-id tables.

    The tables are exported symbols, so the kernel's own ksymtab holds their
    addresses: a `kernel_symbol` entry stores the value and the name as offsets
    from 2^32 (the kernel is linked at 0x100000000 in the ROM's view).
    """
    out: dict = {}
    for addr, name in zip(addrs, plain):
        if not name.startswith("__ksymtab_"):
            continue
        target = name[len("__ksymtab_") :]
        if target not in ("nand_flash_ids", "nand_manuf_ids"):
            continue
        off = addr - k
        if not (0 <= off <= len(image) - 8):
            continue
        value_off, _name_off = struct.unpack_from("<ii", image, off)
        table_va = (0x100000000 + value_off) & 0xFFFFFFFF
        table_off = table_va - k
        if not (0 <= table_off <= len(image) - 64):
            continue
        rows = []
        if target == "nand_flash_ids":
            # { char *name; u32 id; u32 page; u32 capacity_mib; u32 erase; u32 flags }
            for i in range(64):
                base = table_off + i * 24
                if base + 24 > len(image):
                    break
                name_ptr, f_id, f_page, f_cap, f_erase, f_flags = struct.unpack_from(
                    "<6I", image, base
                )
                if name_ptr == 0:
                    break
                noff = name_ptr - k
                label = ""
                if 0 <= noff < len(image):
                    raw = image[noff : noff + 64].split(b"\x00")[0]
                    label = raw.decode("latin-1")
                if not label.startswith("NAND "):
                    # The next table starts here: this entry's label belongs to
                    # a different family (its name pointer is even one byte
                    # off), so the table is over.
                    break
                rows.append(
                    {
                        "index": i,
                        "label": label,
                        "id": f_id,
                        "page_bytes": f_page,
                        "capacity_mib": f_cap,
                        "erase_bytes": f_erase,
                        "flags": f_flags,
                    }
                )
        else:
            # { u32 id; char *name; }
            for i in range(64):
                base = table_off + i * 8
                if base + 8 > len(image):
                    break
                manu_id, name_ptr = struct.unpack_from("<2I", image, base)
                if manu_id == 0 and name_ptr == 0:
                    break
                if manu_id > 0xFF:
                    # Past the table: a manufacturer id is a byte, so a word
                    # here means the next data structure has begun.
                    break
                noff = name_ptr - k
                label = ""
                if 0 <= noff < len(image):
                    raw = image[noff : noff + 64].split(b"\x00")[0]
                    label = raw.decode("latin-1")
                rows.append({"index": i, "id": manu_id, "name": label})
        out[target] = {"table_va": table_va, "rows": rows}
    return out


def decode_irqs(image: bytes, k: int) -> list[dict]:
    """The kernel's IRQ resources: { int irq; int flags; const char *name; }.

    IORESOURCE_IRQ is 0x400; the resource's `start` is the interrupt number and
    its `end` repeats the trigger flags. The kernel names its own interrupts
    ("ebc irq", "lcdc irq"), which is how the E-Ink controller's IRQ 47 is
    confirmed from the firmware rather than from a public header.
    """
    rows = []
    for off in range(0, len(image) - 16, 4):
        irq, end, name, flags = struct.unpack_from("<4I", image, off)
        if flags != 0x400 or not (0 < irq < 256):
            continue
        if end != irq:
            # Rockchip's IRQ resources repeat the number in `end`; anything
            # else is a word of code that happens to look like a resource.
            continue
        label = ""
        if name:
            noff = name - k
            if 0 <= noff < len(image):
                raw = image[noff : noff + 32].split(b"\x00")[0]
                if all(32 <= c < 127 for c in raw):
                    label = raw.decode("latin-1")
        rows.append({"irq": irq, "flags": end, "name": label})
    rows.sort(key=lambda r: r["irq"])
    unique = []
    for r in rows:
        if not unique or unique[-1] != r:
            unique.append(r)
    return unique


def decode_resources(image: bytes, k: int) -> list[dict]:
    """The kernel's own `struct resource` entries (what /proc/iomem shows).

    A resource is { unsigned long start; unsigned long end; const char *name;
    unsigned long flags; ... } and IORESOURCE_MEM is 0x200, so a memory
    resource is recognised by its flags. The board's own kernel therefore
    states its peripheral map, without the device being present.
    """
    rows = []
    for off in range(0, len(image) - 16, 4):
        start, end, name, flags = struct.unpack_from("<4I", image, off)
        if flags != 0x200:
            continue
        if not (0x10000000 <= start < 0x18000000) or end < start:
            continue
        if end - start > 0x200000:
            continue
        label = ""
        if name:
            noff = name - k
            if 0 <= noff < len(image):
                label = image[noff : noff + 48].split(b"\x00")[0].decode("latin-1")
        rows.append(
            {
                "start": start,
                "end": end,
                "size": end - start + 1,
                "name": label,
            }
        )
    rows.sort(key=lambda r: r["start"])
    # The kernel keeps the list twice (a .data copy and its .init.data twin);
    # the map is a set of ranges, so duplicates carry no information.
    unique = []
    for r in rows:
        if not unique or unique[-1] != r:
            unique.append(r)
    return unique


def write_nand_tables(outdir: Path, tables: dict) -> None:
    flash = tables.get("nand_flash_ids")
    if flash:
        lines = ["index\tlabel\tid\tpage_bytes\tcapacity_mib\terase_bytes\tflags"]
        for r in flash["rows"]:
            lines.append(
                f"{r['index']}\t{r['label']}\t0x{r['id']:02x}\t{r['page_bytes']}\t"
                f"{r['capacity_mib']}\t{r['erase_bytes']}\t{r['flags']}"
            )
        (outdir / "nand-chip-table.tsv").write_text("\n".join(lines) + "\n")
    manuf = tables.get("nand_manuf_ids")
    if manuf:
        lines = ["index\tmanufacturer_id\tname"]
        for r in manuf["rows"]:
            lines.append(f"{r['index']}\t0x{r['id']:02x}\t{r['name']}")
        (outdir / "nand-manuf-table.tsv").write_text("\n".join(lines) + "\n")


def recover_one(image: bytes, banner_off: int) -> dict:
    """Recover the kernel Image that contains the given banner offset.

    The candidates are the places where the kernel's base address appears; the
    one that *explains the banner* (its `linux_banner` symbol lands exactly on
    the banner's bytes) is the right one. Every candidate is checked against
    the same anchors, so a wrong guess cannot pass silently.
    """
    target = struct.pack("<I", KERNEL_VA_BASE)
    pos = 0
    reasons = []
    while True:
        cand = image.find(target, pos)
        if cand < 0:
            break
        pos = cand + 4
        if not looks_like_va_run(image, cand):
            continue
        window = image[cand : cand + 0x600000]
        try:
            found = find_kallsyms_array(window)
        except SystemExit as exc:
            reasons.append(str(exc))
            continue
        except Exception:
            continue
        if found["k"]["num_syms"] < 1000:
            continue
        lo = max(0, cand - 0x100000)
        hi = min(len(image), cand + 0x100000)
        anchor = kstrtab_anchor(image, found["addrs"], found["plain"], (lo, hi))
        if anchor is None:
            reasons.append("no kstrtab anchor")
            continue
        k = anchor["k"]

        banner_va = None
        for addr, name in zip(found["addrs"], found["plain"]):
            if name == "linux_banner":
                banner_va = addr
                break
        if banner_va is None:
            reasons.append("linux_banner is not in the symbol table")
            continue
        if banner_va - k != banner_off:
            reasons.append("the banner does not land on linux_banner")
            continue

        text = text_anchor(image, found["addrs"], found["plain"], k)
        if text is None or not (text["endless"] or text["udf"]):
            reasons.append("the text anchor does not confirm the file-to-VA constant")
            continue

        start, end, carve_mode = carve(image, k)
        if not (start <= banner_off < end):
            reasons.append("the banner is not inside the carved kernel")
            continue

        return {
            "kernel": image[start:end],
            "start": start,
            "end": end,
            "k": k,
            "addrs": found["addrs"],
            "names": found["names"],
            "plain": found["plain"],
            "kallsyms": found["k"],
            "kallsyms_addrs_offset": cand,
            "anchor": anchor,
            "text_anchor": text,
            "banner_offset": banner_off,
            "banner_va": banner_va,
            "carve_mode": carve_mode,
        }
    raise SystemExit("; ".join(sorted(set(reasons))[:4]) or "no candidate")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("outdir")
    args = ap.parse_args()

    src = Path(args.image)
    image = src.read_bytes()
    outdir = Path(args.outdir)
    outdir.mkdir(parents=True, exist_ok=True)

    banners = find_banners(image)
    print(f"source            : {src.name} ({len(image)} bytes)")
    print(f"linux banners     : {[hex(b) for b in banners]}")
    if not banners:
        raise SystemExit("no kernel banner found")

    recovered = []
    for banner in banners:
        try:
            info = recover_one(image, banner)
        except SystemExit as exc:
            print(f"  banner {banner:#x}: skipped ({exc})")
            continue
        recovered.append(info)

    if not recovered:
        raise SystemExit("no kernel could be recovered")
    if len(recovered) > 1:
        hashes = {sha256_bytes(r["kernel"]) for r in recovered}
        if len(hashes) > 1:
            print("  note: the recovered kernels differ (kernel vs recovery)")

    facts = {
        "source": {"path": str(src), "size": len(image), "sha256": sha256_bytes(image)},
        "kernels": [],
    }
    for i, info in enumerate(recovered):
        name = f"kernel_{i}.Image"
        (outdir / name).write_bytes(info["kernel"])
        sha = sha256_bytes(info["kernel"])
        (outdir / f"kernel_{i}.sha256").write_text(sha + "\n")
        print(
            f"  {name}: file [{info['start']:#x},{info['end']:#x}) "
            f"size={len(info['kernel'])} sha256={sha[:16]}..."
        )
        facts["kernels"].append(
            {
                "file": name,
                "sha256": sha,
                "file_start": info["start"],
                "file_end": info["end"],
                "size": len(info["kernel"]),
                "va_base": KERNEL_VA_BASE,
                "va_to_file_constant": info["k"],
                "kallsyms_addrs_offset": info["kallsyms_addrs_offset"],
                "num_syms": info["kallsyms"]["num_syms"],
                "anchor_voters": info["anchor"]["voters"],
                "text_anchor": info["text_anchor"],
                "carve_mode": info["carve_mode"],
                "banner_file_offset": info["banner_offset"],
                "banner_va": info["banner_va"],
            }
        )

    info = recovered[0]
    lines = []
    for addr, name in zip(info["addrs"], info["names"]):
        t = name[0] if name else "?"
        body = name[1:] if name else ""
        lines.append(f"{addr:08x} {t} {body}")
    (outdir / "System.map").write_text("\n".join(lines) + "\n")
    print(f"  System.map: {len(lines)} symbols")

    tables = decode_nand_tables(image, info["addrs"], info["plain"], info["k"])
    write_nand_tables(outdir, tables)
    if "nand_flash_ids" in tables:
        rows = tables["nand_flash_ids"]["rows"]
        print(f"  nand chip table: {len(rows)} entries")
    if "nand_manuf_ids" in tables:
        rows = tables["nand_manuf_ids"]["rows"]
        print(f"  nand manuf table: {len(rows)} entries")
    facts["nand_tables"] = tables

    irqs = decode_irqs(image, info["k"])
    if irqs:
        lines = ["irq\ttrigger_flags\tname"]
        for r in irqs:
            lines.append(f"{r['irq']}\t{r['flags']}\t{r['name']}")
        (outdir / "iomem-irqs.tsv").write_text("\n".join(lines) + "\n")
        print(f"  irq resources: {len(irqs)}")
    facts["iomem_irqs"] = irqs

    resources = decode_resources(image, info["k"])
    if resources:
        lines = ["start\tend\tsize\tname"]
        for r in resources:
            lines.append(
                f"0x{r['start']:08x}\t0x{r['end']:08x}\t0x{r['size']:x}\t{r['name']}"
            )
        (outdir / "iomem-resources.tsv").write_text("\n".join(lines) + "\n")
        print(f"  iomem resources: {len(resources)}")
    facts["iomem_resources"] = resources

    (outdir / "kallsyms_facts.json").write_text(json.dumps(facts, indent=2) + "\n")
    print("facts written to kallsyms_facts.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
