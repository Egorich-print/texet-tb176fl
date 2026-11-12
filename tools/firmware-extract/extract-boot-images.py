#!/usr/bin/env python3
"""Split the factory boot containers out of a Rockchip RKFW package.

The teXet TB-176FL update package is a Rockchip RKFW container, and the items
it boots are **Android boot images** (`"ANDROID!"`), not uImage/zImage
wrappers.  The container header says where the loader puts each payload, so
the kernel Image and the ramdisk can be taken out of the package by reading
that header instead of guessing at signatures:

    header -> kernel at the first page boundary -> ramdisk after the kernel's
    *pages* (the loader rounds payload sizes up to whole pages, E-230).

Three things make the result more than a byte copy:

* the loader **checksums its own images** — a SHA-1 over the kernel bytes, the
  ramdisk bytes and eleven header words, compared with the `id` field
  (`E-230`).  Recomputing it over the extracted pair reproduces the stored
  digest byte for byte, so the pair is provably the one the board boots.
  The recipe is not re-derived here: it is `scripts/make-boot-image.py`'s.
* the ramdisk's **contents** say what a container is: the factory boot
  initramfs carries `/init`, `/default.prop` and `/sbin/adbd`; the recovery
  container carries `/sbin/recovery` and a whole `/system`.
* the **parameter block** says where the loader puts things: `KERNEL_IMG` and
  the command line's `initrd=` must agree with the header's `kernel_addr` and
  `ramdisk_addr`, or the extracted pair is not the one the board loads.

What the kernel Image does **not** contain is decided by the same cross-check:
the command line, the ATAG block and the memory map are built by the loader
at boot time (`E-227`), not compiled into the image.

Nothing here is executed: the package is read, the gzip is inflated with
`zlib`, the cpio is walked by hand, and files are written to the host.

Usage:
    extract-boot-images.py [--image PATH] [--out DIR]

    --image PATH   the RKFW package (default: the factory image in the tree)
    --out DIR      where to write the extracted artefacts
                   (default: research/factory-firmware/extracted/boot/)

The extracted blobs are proprietary vendor code and are **not** committed: the
hashes are the evidence (`BOOT-IMAGES.md`, `boot-images.json`), the bytes stay
out of the tree.

Exit codes: 0 = done, 1 = no boot image found, 2 = usage error.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import mmap
import os
import re
import struct
import sys
import zlib

REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))

DEFAULT_IMAGE = os.path.join(
    REPO, "research", "factory-firmware", "original", "teXet_TB-176FL_firmware_v1.0.img"
)
DEFAULT_OUT = os.path.join(REPO, "research", "factory-firmware", "extracted", "boot")

BOOTIMG_MAGIC = b"ANDROID!"
GZIP_MAGIC = b"\x1f\x8b\x08"
CPIO_MAGIC = b"070701"          # cpio "newc" archive magic
UIMAGE_MAGIC = b"\x27\x05\x19\x56"   # uImage: magic 0x27051956, big-endian
ZIMAGE_MAGIC = b"\x18\x28\x6f\x01"   # zImage header magic 0x016F2818
ANDROID_BOOT_MAGIC = b"ANDROID!"

#: The `RKAF` descriptor's partition table: "part_name offset:size:flags".
RKAF_PARTITION_RE = re.compile(
    r"^\s*(?P<name>\S+)\s+(?P<offset>0x[0-9A-Fa-f]+):(?P<size>0x[0-9A-Fa-f]+):?(?P<flags>\S*)\s*$"
)


def load_by_path(path: str, name: str):
    """Import a project script by path.

    The tree's tools are scripts, not a package, and some carry a hyphen in
    their name — so they are loaded by path rather than imported by name
    (the same trick `scripts/prepared-images.py` uses).
    """
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:  # pragma: no cover - a broken tree
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


# The parameter-block reader and the loader's digest recipe are reused, not
# re-derived: three tools that each know their own copy of a format is how
# they drift apart.
extract_firmware = load_by_path(
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "extract_firmware.py"),
    "extract_firmware",
)
make_boot_image = load_by_path(
    os.path.join(REPO, "scripts", "make-boot-image.py"), "make_boot_image"
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def repo_relative(path: str) -> str:
    """The path as the tree spells it.

    The report must not depend on where the repository happens to live, so
    the artefacts carry a tree-relative path whenever the file is in the tree.
    """
    try:
        return os.path.relpath(os.path.abspath(path), REPO).replace(os.sep, "/")
    except ValueError:  # pragma: no cover - a different drive on Windows
        return path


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


def align_up(value: int, to: int) -> int:
    return (value + to - 1) // to * to


# --- Android boot images ----------------------------------------------------

def parse_bootimg(mm: mmap.mmap, off: int) -> dict:
    """Decode one `"ANDROID!"` header and cut out its two payloads.

    The header is read with the project's own decoder (`scripts/make-boot-image.py`)
    so the two tools cannot disagree about the layout, and the payload
    boundaries come from its `payload_offsets`, which rounds every payload up
    to a whole page — the rule the loader itself follows (E-230).
    """
    blob = mm[off:off + 0x1000]
    fields = make_boot_image.read_container_header(blob)
    page = fields["page_size"]
    kernel_at, ramdisk_at = make_boot_image.payload_offsets(fields["kernel_size"], page)

    kernel = mm[off + kernel_at:off + kernel_at + fields["kernel_size"]]
    ramdisk = mm[off + ramdisk_at:off + ramdisk_at + fields["ramdisk_size"]]

    # The loader's own check on the image it is given (E-230).
    digest = make_boot_image.loader_digest(blob, kernel, ramdisk)
    stored = blob[0x240:0x254]

    return {
        "header_offset": off,
        "kernel_offset": off + kernel_at,
        "ramdisk_offset": off + ramdisk_at,
        "kernel": kernel,
        "ramdisk": ramdisk,
        "kernel_addr": fields["kernel_addr"],
        "ramdisk_addr": fields["ramdisk_addr"],
        "kernel_size": fields["kernel_size"],
        "ramdisk_size": fields["ramdisk_size"],
        "second_size": fields["second_size"],
        "second_addr": fields["second_addr"],
        "tags_addr": fields["tags_addr"],
        "page_size": page,
        "name": fields["name"],
        "cmdline": fields["cmdline"],
        "id": stored.hex(),
        "loader_digest": digest.hex(),
        "loader_digest_matches": digest == stored,
        "id_tail_zero": blob[0x254:0x260] == b"\x00" * 12,
    }


# --- Ramdisk ----------------------------------------------------------------

def gunzip(data: bytes | memoryview) -> bytes | None:
    """Inflate one gzip member, or return None if it is not one.

    The input may be a view over the package's mapping, so that surveying
    every gzip magic in 162 MB does not copy 162 MB.
    """
    try:
        obj = zlib.decompressobj(16 + zlib.MAX_WBITS)
        out = obj.decompress(data)
    except zlib.error:
        return None
    if not out or not obj.eof:
        return None
    return out


def cpio_entries(data: bytes, limit: int = 4096) -> list[tuple[str, int]]:
    """The names and sizes in a cpio "newc" archive.

    The "newc" header is 110 bytes: the magic, nine 8-hex-digit fields, and
    the name's length at +94; the name follows at +110 and the file's data
    follows the name, both padded to a four-byte boundary.
    """
    out: list[tuple[str, int]] = []
    pos = 0
    while pos + 110 <= len(data) and len(out) < limit:
        if data[pos:pos + 6] != CPIO_MAGIC:
            break
        if data[pos + 110:pos + 116] == b"TRAILER":
            break
        try:
            namesize = int(data[pos + 94:pos + 102], 16)
            filesize = int(data[pos + 54:pos + 62], 16)
        except ValueError:
            break
        if namesize == 0 or namesize > 4096:
            break
        name = data[pos + 110:pos + 110 + namesize - 1].decode("ascii", "replace")
        out.append((name, filesize))
        pos += 110 + namesize
        pos = align_up(pos, 4)
        pos = align_up(pos + filesize, 4)
    return out


def classify_ramdisk(names: list[str]) -> str:
    """What kind of ramdisk this is, read from what is inside it.

    The factory boot initramfs carries `/init` (the `init=/init` the command
    line names), `/default.prop` and the NAND driver module; the recovery
    container carries `/sbin/recovery` and a whole `/system`.
    """
    if "sbin/recovery" in names:
        return "recovery"
    if "init" in names and "default.prop" in names:
        return "boot"
    return "unknown"


# --- The package's own metadata --------------------------------------------

def parse_rkaf(mm: mmap.mmap) -> dict | None:
    """The `RKAF` descriptor: its RAM window, its file list and its partitions.

    The descriptor is a *second, independent* statement about the machine —
    and on this board it is a foreign one: it names `rk2818sdk` and
    `rk28xxnand`, and its RAM window is 128 MB, while the board's own
    parameter block says `rk29sdk`/`rk29xxnand` and the loader reports
    256 MB.  The numbers are recorded as they are found; the conflict is
    resolved in `BOOT-IMAGES.md`, not here.
    """
    off = mm.find(b"RKAF")
    if off < 0:
        return None

    # The RAM window: "BEGIN RAM" ... "END".
    ram: dict[str, str] = {}
    ram_at = mm.find(b"BEGIN RAM", off)
    if ram_at >= 0:
        for raw in mm[ram_at:mm.find(b"END", ram_at)].split(b"\n"):
            line = raw.strip().decode("latin1", "replace")
            if "=" in line and not line.startswith("BEGIN"):
                key, _, value = line.partition("=")
                ram[key.strip()] = value.strip()

    # The file list: the descriptor's entries are a fixed 0x70-byte stride,
    # each with three header words, a 32-byte name and a 32-byte path. The
    # stride is walked from the first name rather than guessed from string
    # runs, because the padding between the entries holds bytes that look
    # like one-character strings.
    files_at = mm.find(b"package-file", off)
    file_list: list[dict[str, str]] = []
    if files_at >= 0:
        entry = files_at - 0x0C
        while entry + 0x4C <= len(mm):
            name = mm[entry + 0x0C:entry + 0x2C].split(b"\x00")[0]
            path = mm[entry + 0x2C:entry + 0x4C].split(b"\x00")[0]
            if not name or not path:
                break
            if not all(32 <= b < 127 for b in name + path):
                break
            file_list.append({"name": name.decode("ascii"),
                              "path": path.decode("ascii")})
            entry += 0x70

    # The partition table: "part_name offset:size:flags".
    partitions: list[dict[str, str]] = []
    part_at = mm.find(b"BEGIN PARTITIONS", off)
    if part_at >= 0:
        for raw in mm[part_at:mm.find(b"END", part_at)].split(b"\n"):
            line = raw.decode("latin1", "replace").rstrip("\r")
            if not line or line.startswith("#") or line.startswith("BEGIN"):
                continue
            m = RKAF_PARTITION_RE.match(line)
            if not m:
                continue
            partitions.append({
                "name": m.group("name"),
                "offset": m.group("offset"),
                "size": m.group("size"),
                "flags": m.group("flags"),
            })

    return {
        "offset": off,
        "ram": ram,
        "files": file_list,
        "partitions": partitions,
    }


def parse_initrd_cmdline(cmdline: str) -> tuple[str, str] | None:
    """The `initrd=<address>,<size>` the factory command line carries."""
    m = re.search(r"initrd=(0x[0-9a-fA-F]+),(\S+)", cmdline)
    if not m:
        return None
    return m.group(1), m.group(2)


# --- Output -----------------------------------------------------------------

def write_blob(outdir: str, name: str, data: bytes) -> str:
    """Write a blob and its `.sha256` sidecar.

    The sidecar is in `sha256sum`'s format, so it can be checked with
    `sha256sum -c`; the bytes themselves stay out of the repository.
    """
    path = os.path.join(outdir, name)
    with open(path, "wb") as fh:
        fh.write(data)
    digest = sha256_bytes(data)
    with open(path + ".sha256", "w", encoding="utf-8") as fh:
        fh.write(f"{digest}  {name}\n")
    return digest


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Extract the factory kernel Image and ramdisk from a Rockchip RKFW package.",
    )
    parser.add_argument("--image", default=DEFAULT_IMAGE, help="the RKFW package to read")
    parser.add_argument("--out", default=DEFAULT_OUT, help="where to write the artefacts")
    args = parser.parse_args()

    if not os.path.isfile(args.image):
        print(f"extract-boot-images: error: {args.image} not found", file=sys.stderr)
        return 2

    os.makedirs(args.out, exist_ok=True)

    with open(args.image, "rb") as fh:
        mm = mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ)
        size = len(mm)

        print(f"image            : {repo_relative(args.image)} ({size} bytes)")

        # --- the wrappers that are NOT there -------------------------------
        # The package stores a raw ARM Image, so the uImage and zImage
        # magics must be absent; the count is printed so that the absence
        # is a measurement and not an assumption.
        uimage_hits = find_all(mm, UIMAGE_MAGIC)
        zimage_hits = find_all(mm, ZIMAGE_MAGIC)
        print(f"uImage magic     : {len(uimage_hits)} (0x27051956)")
        print(f"zImage magic     : {len(zimage_hits)} (0x016F2818)")

        # The gzip magic also occurs inside data that is not a gzip member;
        # the count of real members is what matters, so both are printed.
        # The window is bounded: a member that does not end inside it is not
        # counted, and the package's largest member is 5.3 MB.
        view = memoryview(mm)
        gzip_hits = find_all(mm, GZIP_MAGIC)
        gzip_members = [off for off in gzip_hits
                        if gunzip(view[off:off + 0x1000000]) is not None]
        # The view keeps the mapping exported; it has to let go before the
        # mapping can be closed.
        view.release()
        print(f"gzip magic       : {len(gzip_hits)} ({len(gzip_members)} real members)")

        # --- the boot images ----------------------------------------------
        headers = find_all(mm, ANDROID_BOOT_MAGIC)
        containers = []
        for off in headers:
            try:
                containers.append(parse_bootimg(mm, off))
            except Exception as error:  # noqa: BLE001 - a bad header is data
                print(f"  {off:#x}: cannot decode ({error})")

        # --- the parameter block ------------------------------------------
        param = extract_firmware.parse_parameter_block(mm)
        params = dict(param[0]) if param else {}
        cmdline = params.get("CMDLINE", "")

        # --- the ramdisks --------------------------------------------------
        for container in containers:
            ramdisk = container["ramdisk"]
            plain = gunzip(ramdisk)
            if plain is None:
                container["ramdisk_kind"] = "not a gzip member"
                container["ramdisk_entries"] = []
                container["role"] = "unknown"
                continue
            entries = cpio_entries(plain)
            names = [name for name, _ in entries]
            container["ramdisk_kind"] = "gzip -> cpio newc"
            container["ramdisk_unpacked_size"] = len(plain)
            container["ramdisk_unpacked_sha256"] = sha256_bytes(plain)
            container["ramdisk_entries"] = len(entries)
            container["ramdisk_paths"] = names
            container["role"] = classify_ramdisk(names)

        boot = next((c for c in containers if c["role"] == "boot"), None)
        recovery = next((c for c in containers if c["role"] == "recovery"), None)

        for container in containers:
            print(f"boot image       : {container['header_offset']:#x} "
                  f"({container['role']}, page {container['page_size']:#x})")
            print(f"  kernel         : {container['kernel_offset']:#x} "
                  f"{container['kernel_size']} B -> {container['kernel_addr']:#010x}")
            print(f"  ramdisk        : {container['ramdisk_offset']:#x} "
                  f"{container['ramdisk_size']} B -> {container['ramdisk_addr']:#010x}")
            print(f"  tags_addr      : {container['tags_addr']:#010x}  "
                  f"second {container['second_size']} @ {container['second_addr']:#010x}")
            print(f"  loader SHA-1   : {container['loader_digest']} "
                  f"matches id: {container['loader_digest_matches']}")
            if container["ramdisk_entries"]:
                print(f"  ramdisk        : {container['ramdisk_kind']}, "
                      f"{container['ramdisk_entries']} entries, "
                      f"{container['ramdisk_unpacked_size']} B unpacked")

        # --- the cross-checks ----------------------------------------------
        kernel_img = params.get("KERNEL_IMG")
        initrd = parse_initrd_cmdline(cmdline)
        print(f"parameter block  : {param[1]:#x}" if param else "parameter block  : not found")
        print(f"  KERNEL_IMG     : {kernel_img}")
        print(f"  ATAG           : {params.get('ATAG')}")
        print(f"  initrd=        : {initrd[0] if initrd else '(none)'},"
              f" {initrd[1] if initrd else ''}")
        if boot:
            print(f"  kernel_addr == KERNEL_IMG : "
                  f"{boot['kernel_addr'] == int(kernel_img, 16) if kernel_img else '?'}")
            if initrd:
                print(f"  ramdisk_addr == initrd=   : "
                      f"{boot['ramdisk_addr'] == int(initrd[0], 16)}")

        rkaf = parse_rkaf(mm)
        if rkaf:
            print(f"rkaf descriptor  : {rkaf['offset']:#x}  ram {rkaf['ram']}")
            print(f"  files          : "
                  + ", ".join(f"{f['name']}->{f['path']}" for f in rkaf["files"]))
            print(f"  partitions     : "
                  + ", ".join(f"{p['name']}@{p['offset']}:{p['size']}:{p['flags']}"
                              for p in rkaf["partitions"]))

        # --- the artefacts --------------------------------------------------
        written: dict[str, str] = {}
        manifest: dict = {
            "source": {
                "path": repo_relative(args.image),
                "size": size,
                "sha256": extract_firmware.sha256_file(args.image),
            },
            "tool": {
                "name": "extract-boot-images.py",
                "strategy": "android-boot-image-container",
                "executes_extracted_code": False,
            },
            "absent_magics": {
                "uImage_0x27051956": len(uimage_hits),
                "zImage_0x016F2818": len(zimage_hits),
                "gzip_0x1f8b08": len(gzip_hits),
                "gzip_members": len(gzip_members),
            },
            "parameter_block": {
                "offset": param[1] if param else None,
                "KERNEL_IMG": kernel_img,
                "ATAG": params.get("ATAG"),
                "WAV_ADDR": params.get("WAV_ADDR"),
                "initrd": list(initrd) if initrd else None,
            },
            "containers": [],
        }

        for container in containers:
            entry = {k: v for k, v in container.items()
                     if k not in ("kernel", "ramdisk")}
            entry["kernel_sha256"] = sha256_bytes(container["kernel"])
            entry["ramdisk_sha256"] = sha256_bytes(container["ramdisk"])
            # The addresses are the point of the exercise, so they are spelled
            # the way they are written everywhere else: in hex.
            for key in ("header_offset", "kernel_offset", "ramdisk_offset",
                        "kernel_addr", "ramdisk_addr", "tags_addr", "second_addr"):
                entry[key + "_hex"] = f"0x{container[key]:x}"
            manifest["containers"].append(entry)

        if boot:
            written["kernel.bin"] = write_blob(args.out, "kernel.bin", boot["kernel"])
        for container, label in ((boot, "boot"), (recovery, "recovery")):
            if container is None:
                continue
            plain = gunzip(container["ramdisk"])
            if plain is None:
                continue
            written[f"ramdisk-{label}.cpio.gz"] = write_blob(
                args.out, f"ramdisk-{label}.cpio.gz", container["ramdisk"]
            )
            written[f"ramdisk-{label}.cpio"] = write_blob(
                args.out, f"ramdisk-{label}.cpio", plain
            )

        manifest["written"] = written
        with open(os.path.join(args.out, "boot-images.json"), "w", encoding="utf-8") as fh:
            json.dump(manifest, fh, indent=2, sort_keys=True)
            fh.write("\n")

        mm.close()

    if boot is None:
        # The two failures are different: a package with no boot image at all,
        # and a package whose boot image could not be told from the recovery
        # one because its ramdisk says nothing.
        if not containers:
            print("extract-boot-images: error: no boot image found in the package",
                  file=sys.stderr)
        else:
            print("extract-boot-images: error: no boot image could be identified "
                  f"({len(containers)} container(s), none of them a factory boot image)",
                  file=sys.stderr)
        return 1

    print(f"written          : {args.out}")
    for name in sorted(written):
        print(f"  {name}")
    print("  boot-images.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
