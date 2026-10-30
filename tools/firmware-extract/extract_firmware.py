#!/usr/bin/env python3
"""Signature-driven extractor for Rockchip RKFW firmware packages (teXet TB-176FL).

The extractor is intentionally *content-driven* rather than table-driven: the RKFW
container variant shipped with the teXet TB-176FL factory image does not expose a
stable public entry table, so every artefact is located by its own signature
(magic bytes / marker strings) and the offsets are recorded in a manifest.

Nothing extracted here is ever executed. The tool only reads bytes and writes files.

Usage:
    extract_firmware.py <firmware.img> <output-dir> [--max-carve BYTES]

Outputs:
    <output-dir>/MANIFEST.json          machine-readable inventory
    <output-dir>/PARTITION-MAP.md       partition table derived from mtdparts
    <output-dir>/parameter.txt          decoded Rockchip parameter block
    <output-dir>/carved/...             extracted blobs
"""

from __future__ import annotations

import argparse
import zlib
import hashlib
import json
import mmap
import os
import re
import struct
import sys
from dataclasses import dataclass, field, asdict
from typing import Any

# --- Signatures -------------------------------------------------------------

SIG_RKFW = b"RKFW"
SIG_BOOT = b"BOOT"
SIG_PARW = b"PARMw"
SIG_CPIO = b"070701"          # cpio "newc" archive magic
SIG_GZIP = b"\x1f\x8b\x08"
SIG_ELF = b"\x7fELF"
LINUX_BANNER = re.compile(rb"Linux version \d+\.\d+")
LINUX_BANNER_PREFIX = b"Linux version "

# Rockchip mtdparts: "<size>@<offset>(<name>)" entries, sizes/offsets in sectors.
MTDPARTS_RE = re.compile(r"mtdparts=[^:\s]+:(.*)")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


@dataclass
class Entry:
    kind: str
    offset: int
    length: int
    sha256: str
    path: str | None = None
    detail: dict[str, Any] = field(default_factory=dict)


# --- Helpers ----------------------------------------------------------------

def find_all(mm: mmap.mmap, sig: bytes, limit: int = 4096) -> list[int]:
    out: list[int] = []
    start = 0
    while len(out) < limit:
        i = mm.find(sig, start)
        if i < 0:
            break
        out.append(i)
        start = i + 1
    return out


def printable_strings(buf: bytes, min_len: int = 4) -> list[str]:
    return [m.group().decode("ascii", "replace")
            for m in re.finditer(rb"[\x20-\x7e]{%d,}" % min_len, buf)]


# --- Parameter block --------------------------------------------------------

def parse_parameter_block(mm: mmap.mmap) -> tuple[dict[str, str], int] | None:
    """Locate and decode the Rockchip `PARMw` parameter block.

    Layout (RK29 SDK): a small header followed by "KEY:VALUE" lines, each line
    prefixed with a 4-byte length, terminated by NULs.
    """
    off = mm.find(SIG_PARW)
    if off < 0:
        return None
    window = mm[off:off + 0x400]
    # The block mixes 4-byte-length-prefixed lines; decode tolerantly by
    # scanning for "KEY:VALUE" pairs directly.
    params: dict[str, str] = {}
    for m in re.finditer(rb"([A-Z_][A-Z0-9_]{1,30}):\s*([^\x00\r\n]{1,600})", window):
        key = m.group(1).decode()
        val = m.group(2).decode("ascii", "replace").strip()
        params.setdefault(key, val)
    return params, off


def parse_mtdparts(params: dict[str, str]) -> list[dict[str, Any]]:
    cmdline = params.get("CMDLINE", "")
    m = MTDPARTS_RE.search(cmdline)
    if not m:
        return []
    parts: list[dict[str, Any]] = []
    for entry in m.group(1).split(","):
        entry = entry.strip()
        if not entry:
            continue
        pm = re.match(r"^([0-9a-fA-Fx]+)@([0-9a-fA-Fx]+)\(([^)]*)\)$", entry)
        if not pm:
            # "-" size means "rest of the device".
            rest = re.match(r"^-@([0-9a-fA-Fx]+)\(([^)]*)\)$", entry)
            if rest:
                offset = int(rest.group(1), 16)
                parts.append({
                    "name": rest.group(2),
                    "size_sectors": None,
                    "offset_sectors": offset,
                    "size_sectors_hex": "-",
                    "offset_sectors_hex": hex(offset),
                    "size_bytes_512": None,
                    "offset_bytes_512": offset * 512,
                    "note": "size is the remainder of the device",
                    "raw": entry,
                })
                continue
            parts.append({"raw": entry, "parse_error": True})
            continue
        size_raw, off_raw, name = pm.groups()
        size = int(size_raw, 16) if not size_raw.startswith("0x") else int(size_raw, 16)
        offset = int(off_raw, 16)
        parts.append({
            "name": name,
            "size_sectors": size,
            "offset_sectors": offset,
            "size_sectors_hex": hex(size),
            "offset_sectors_hex": hex(offset),
            # Rockchip mtdparts units are 512-byte sectors on RK29 NAND.
            "size_bytes_512": size * 512,
            "offset_bytes_512": offset * 512,
            "raw": entry,
        })
    return parts


# --- RKFW header ------------------------------------------------------------

def parse_rkfw_header(mm: mmap.mmap) -> dict[str, Any]:
    if mm[:4] != SIG_RKFW:
        return {}
    u32 = struct.unpack_from("<%dI" % 24, mm, 0)
    return {
        "magic": "RKFW",
        "code_version": hex(u32[1] >> 16),
        "format_version": hex(u32[1] & 0xFFFF),
        "field_0x08": hex(u32[2]),
        "field_0x0c": hex(u32[3]),
        "field_0x10": hex(u32[4]),
        "field_0x14": hex(u32[5]),
        "field_0x18": hex(u32[6]),
        "field_0x1c": hex(u32[7]),
        "field_0x20": hex(u32[8]),
        "field_0x24": hex(u32[9]),
        "entry_count_field_0x28": u32[10],
        "field_0x2c": hex(u32[11]),
        "field_0x34": hex(u32[13]),
        "header_size": 0x60,
    }


def parse_boot_entry(mm: mmap.mmap) -> dict[str, Any]:
    """Decode the `BOOTf` USB-plug / loader entry that starts the RKFW package.

    This is the Rockchip "usbplug" (Loader) image header. The loader itself is a
    Rockchip ARM binary executed by the BootROM over USB in LOADER mode; it is
    NOT a bootable kernel.
    """
    off = mm.find(SIG_BOOT + b"f")
    if off < 0:
        return {}
    blob = mm[off:off + 0x400]
    u16 = struct.unpack_from("<%dH" % (len(blob) // 2), blob, 0)
    u32 = struct.unpack_from("<%dI" % (len(blob) // 4), blob, 0)
    utf16 = blob.decode("utf-16-le", "ignore")
    strings = printable_strings(utf16.encode("latin-1", "ignore"), 4)
    # Recover UTF-16 strings properly.
    u16_strings = [m.group() for m in re.finditer(r"(?:[\x20-\x7e]\x00){4,}", blob.decode("latin-1"))]
    u16_strings = [s.replace("\x00", "") for s in u16_strings]
    return {
        "offset": off,
        "entry_size_field": u32[1],
        "chip_type_field": hex(u32[3]) if len(u32) > 3 else None,
        "year_field": u16[7] if len(u16) > 7 else None,
        "month_field": u16[8] if len(u16) > 8 else None,
        "day_field": u16[9] if len(u16) > 9 else None,
        "ddr_parameters": [hex(u32[i]) for i in range(13, 19)] if len(u32) > 18 else [],
        "utf16_strings": u16_strings,
    }


# --- Carving ----------------------------------------------------------------

def carve_kernel(mm: mmap.mmap, banner_off: int, search_back: int = 0x20000) -> tuple[int, int]:
    """Locate the start of an uncompressed ARM kernel containing `banner_off`.

    Rockchip stores the kernel uncompressed in the package, so the image is a
    flat ARM binary. We look for the standard ARM zImage / uImage magic walking
    backwards and otherwise fall back to the nearest preceding page boundary.
    """
    for back in range(0, search_back, 4):
        off = banner_off - back
        if off < 0:
            break
        val = struct.unpack_from("<I", mm, off)[0]
        if val in (0x016F2818, 0x27051956, 0x644D5247):  # zImage, uImage, "gDMD"
            return off, banner_off - off + 0x10000
    # Fall back: previous 0x1000-aligned boundary, and find the end via the next
    # known structure (gzip ramdisk) — bounded by 4 MiB.
    start = (banner_off // 0x1000) * 0x1000
    return start, banner_off - start


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("image")
    ap.add_argument("outdir")
    ap.add_argument("--max-carve", type=int, default=64 * 1024 * 1024,
                    help="maximum size of any single carved blob")
    args = ap.parse_args()

    if not os.path.isfile(args.image):
        print(f"error: {args.image} not found", file=sys.stderr)
        return 2

    os.makedirs(args.outdir, exist_ok=True)
    carved_dir = os.path.join(args.outdir, "carved")
    os.makedirs(carved_dir, exist_ok=True)

    src_sha = sha256_file(args.image)
    src_size = os.path.getsize(args.image)

    entries: list[Entry] = []

    with open(args.image, "rb") as fh:
        mm = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ)
        size = len(mm)

        rkfw = parse_rkfw_header(mm)
        boot = parse_boot_entry(mm)
        param = parse_parameter_block(mm)
        params = param[0] if param else {}
        param_off = param[1] if param else None
        parts = parse_mtdparts(params)

        # --- kernel(s) ---
        kernels = []
        for off in find_all(mm, LINUX_BANNER_PREFIX):
            if not LINUX_BANNER.match(mm, off):
                continue
            start, length = carve_kernel(mm, off)
            banner = mm[off:off + 160].split(b"\x00")[0].decode("ascii", "replace")
            kernels.append({"banner_offset": off, "start": start, "length": length, "banner": banner})

        # --- gzip ramdisks ---
        gzips = []
        for off in find_all(mm, SIG_GZIP):
            try:
                # zlib's raw-gzip decompressor stops at the end of the member
                # and tolerates the trailing image data, unlike gzip.GzipFile
                # which insists on a seekable, exactly-sized stream.
                obj = zlib.decompressobj(16 + zlib.MAX_WBITS)
                data = obj.decompress(mm[off:off + 64 * 1024 * 1024], 64 * 1024 * 1024)
                if not data:
                    continue
                gzips.append({"offset": off, "uncompressed_size": len(data), "sha256": sha256_bytes(data)})
            except Exception:
                continue

        # --- cpio archives ---
        # Each cpio *entry* starts with the "070701" magic, so a naive scan
        # matches inside archives as well. Parse sequentially and skip any
        # candidate that falls inside an already-consumed archive.
        cpi: list[dict[str, Any]] = []
        consumed: list[tuple[int, int]] = []
        for off in find_all(mm, SIG_CPIO):
            if any(start <= off < end for start, end in consumed):
                continue
            names: list[dict[str, Any]] = []
            p = off
            try:
                for _ in range(4096):
                    if mm[p:p + 6] != SIG_CPIO:
                        break
                    if mm[p + 110:p + 116] == b"TRAILER":
                        p += 110
                        break
                    namesize = int(mm[p + 94:p + 102], 16)
                    filesize = int(mm[p + 54:p + 62], 16)
                    if namesize > 4096 or filesize > (1 << 30):
                        break
                    name = mm[p + 110:p + 110 + namesize - 1].decode("ascii", "replace")
                    names.append({"name": name, "size": filesize})
                    p += 110 + namesize
                    p = (p + 3) & ~3
                    p += filesize
                    p = (p + 3) & ~3
            except (ValueError, IndexError):
                continue
            if names:
                consumed.append((off, p))
                cpi.append({"offset": off, "end": p, "entries": names})

        # --- ELF binaries ---
        elfs = []
        for off in find_all(mm, SIG_ELF):
            if off + 0x14 >= size:
                continue
            ei_class = mm[off + 4]
            ei_data = mm[off + 5]
            if ei_class != 1 or ei_data != 1:
                continue  # only 32-bit little-endian ARM
            e_type = struct.unpack_from("<H", mm, off + 16)[0]
            e_machine = struct.unpack_from("<H", mm, off + 18)[0]
            if e_machine != 40:
                continue
            elfs.append({"offset": off, "type": {2: "EXEC", 3: "DYN"}.get(e_type, str(e_type))})

        # --- write carved artefacts ---
        def emit(kind: str, offset: int, length: int, name: str, **detail) -> None:
            length = max(0, min(length, args.max_carve))
            data = mm[offset:offset + length]
            path = os.path.join(carved_dir, name)
            with open(path, "wb") as out:
                out.write(data)
            entries.append(Entry(kind=kind, offset=offset, length=length,
                                 sha256=sha256_bytes(data),
                                 path=os.path.relpath(path, args.outdir), detail=detail))

        if boot:
            emit("rockchip-usbplug-loader", boot["offset"], 0x20000,
                 "rockchip_usbplug_loader.bin", **{k: v for k, v in boot.items() if k != "offset"})

        for i, k in enumerate(kernels):
            emit("linux-kernel", k["start"], k["length"], f"kernel_{i}.bin",
                 banner=k["banner"], banner_offset=k["banner_offset"])

        for i, g in enumerate(gzips):
            emit("gzip-ramdisk", g["offset"], min(g["uncompressed_size"], args.max_carve),
                 f"ramdisk_{i}.cpio.gz", uncompressed_size=g["uncompressed_size"])

        for i, c in enumerate(cpi):
            total = 0
            for e in c["entries"]:
                total += e["size"]
            emit("cpio-archive", c["offset"], max(total * 2, 4096), f"cpio_{i}.cpio",
                 entries=[e["name"] for e in c["entries"]])

        for i, e in enumerate(elfs):
            emit("arm-elf", e["offset"], 0x20000, f"elf_{i:02d}.so",
                 elf_type=e["type"])

        # --- parameter block dump ---
        if param_off is not None:
            ppath = os.path.join(args.outdir, "parameter.txt")
            with open(ppath, "w", encoding="utf-8") as out:
                out.write("# Rockchip parameter block extracted from the factory image\n")
                out.write(f"# image offset: 0x{param_off:x}\n")
                out.write(f"# image sha256: {src_sha}\n\n")
                for k, v in params.items():
                    out.write(f"{k}={v}\n")
            entries.append(Entry(kind="parameter-block", offset=param_off,
                                 length=0x400, sha256="", path="parameter.txt",
                                 detail={"keys": sorted(params)}))

        # --- partition map markdown ---
        pm_path = os.path.join(args.outdir, "PARTITION-MAP.md")
        with open(pm_path, "w", encoding="utf-8") as out:
            out.write("# Flash partition map — teXet TB-176FL\n\n")
            out.write(f"Source image: `{os.path.basename(args.image)}`  \n")
            out.write(f"Image SHA-256: `{src_sha}`  \n")
            out.write(f"Image size: {src_size} bytes\n\n")
            out.write("> Derived from the Rockchip `PARMw` parameter block embedded in the\n"
                      "> factory image. This is factory evidence, not inference.\n\n")
            out.write("## Boot parameters\n\n```\n")
            for k in ("MACHINE_MODEL", "MACHINE_ID", "MANUFACTURER", "FIRMWARE_VER",
                      "MAGIC", "ATAG", "KERNEL_IMG", "WAV_ADDR", "CHECK_MASK"):
                if k in params:
                    out.write(f"{k}: {params[k]}\n")
            out.write("```\n\n## Kernel command line\n\n```\n")
            out.write(params.get("CMDLINE", "(not found)") + "\n```\n\n")
            out.write("## Partitions (mtdparts)\n\n")
            out.write("| # | Name | Size (sectors) | Size (hex) | Offset (sectors) | Offset (hex) |\n")
            out.write("|---|------|---------------|-----------|------------------|-------------|\n")
            for i, p in enumerate(parts):
                if p.get("parse_error"):
                    out.write(f"| {i} | (unparsed) | | | | `{p['raw']}` |\n")
                    continue
                size_txt = p["size_sectors"] if p["size_sectors"] is not None else "rest of device"
                out.write(f"| {i} | {p['name']} | {size_txt} | `{p['size_sectors_hex']}` "
                          f"| {p['offset_sectors']} | `{p['offset_sectors_hex']}` |\n")
            out.write("\n## Combination key\n\n")
            out.write(f"`{params.get('COMBINATION_KEY', '(not found)')}`\n")

        # --- manifest ---
        manifest = {
            "source": {
                "path": os.path.abspath(args.image),
                "size": src_size,
                "sha256": src_sha,
            },
            "tool": {
                "name": "extract_firmware.py",
                "strategy": "signature-driven",
                "executes_extracted_code": False,
            },
            "rkfw_header": rkfw,
            "usbplug_loader_entry": boot,
            "parameter_block": {
                "offset": param_off,
                "params": params,
                "partitions": parts,
            },
            "kernels": kernels,
            "gzip_streams": gzips,
            "cpio_archives": cpi,
            "arm_elf_binaries": elfs,
            "carved": [asdict(e) for e in entries],
        }
        with open(os.path.join(args.outdir, "MANIFEST.json"), "w", encoding="utf-8") as out:
            json.dump(manifest, out, indent=2, ensure_ascii=False)

        print(f"source sha256      : {src_sha}")
        print(f"rkfw header        : {rkfw.get('format_version')} / entries field {rkfw.get('entry_count_field_0x28')}")
        print(f"parameter block    : 0x{param_off:x} ({len(params)} keys)")
        print(f"partitions         : {len(parts)}")
        print(f"kernel banners     : {len(kernels)}")
        print(f"gzip streams       : {len(gzips)}")
        print(f"cpio archives      : {len(cpi)}")
        print(f"arm elf binaries   : {len(elfs)}")
        print(f"carved files       : {len(entries)} -> {carved_dir}")
        mm.close()
    return 0


class _SliceFile:
    """Minimal read-only file-like view over a slice of an mmap (for gzip)."""

    def __init__(self, mm: mmap.mmap, offset: int) -> None:
        self._mm = mm
        self._pos = offset

    def read(self, n: int = -1) -> bytes:
        if n is None or n < 0:
            n = len(self._mm) - self._pos
        data = self._mm[self._pos:self._pos + n]
        self._pos += len(data)
        return data

    def seek(self, pos: int, whence: int = 0) -> int:
        if whence == 0:
            self._pos = pos
        elif whence == 1:
            self._pos += pos
        else:
            self._pos = len(self._mm) + pos
        return self._pos

    def tell(self) -> int:
        return self._pos

    def readable(self) -> bool:
        return True

    def writable(self) -> bool:
        return False

    def seekable(self) -> bool:
        return False


if __name__ == "__main__":
    raise SystemExit(main())
