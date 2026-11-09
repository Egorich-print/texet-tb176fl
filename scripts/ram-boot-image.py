#!/usr/bin/env python3
"""Turn the board-linked kernel ELF into the flat image the RAM boot writes.

`rkflashtool M <offset> <nbytes> <file` writes a **flat blob** into device
RAM, and the CPU is then jumped to that address. So the thing we hand to `M`
must be the image as it lies in memory, starting exactly at the vector table —
not the ELF, whose program headers and section table sit *below* the image and
would shift it by 32 KiB if they were copied in.

The ELF carries one `PT_LOAD` segment at `0x60400000` (the ELF header and the
program headers, 0xF4 bytes) and the real image from `0x60408000` — the
handover address (`E-023`). This script therefore:

* reads the ELF's section table itself (no `objcopy` needed, and the result is
  auditable);
* writes the sections `.vector_table`, `.text` and `.data` — in that order,
  which is their address order — into one flat blob;
* **verifies the vector table**: the ARMv7-A table holds *branch
  instructions*, not handler addresses, and the reset vector must land inside
  the image. A wrong blob is caught here, not on the board.

    python3 scripts/ram-boot-image.py \
        firmware/kernel/target/armv7a-none-eabihf/release/tb176fl-kernel-board.elf \
        --out /tmp/ram-boot/tb176fl-kernel.bin

Exit code 0 means the image is ready to write; non-zero means it is not.
"""

from __future__ import annotations

import argparse
import pathlib
import struct
import sys

# The sections the flat image consists of, in address order. `.bss` and
# `.stack` are NOBITS: they occupy no space in the file and the kernel clears
# them itself.
IMAGE_SECTIONS = (".vector_table", ".text", ".data")

SHT_NOBITS = 8


def read_elf_sections(data: bytes) -> dict[str, dict]:
    """Return {name: section} for a little-endian 32-bit ARM ELF."""
    if data[:4] != b"\x7fELF":
        raise ValueError("not an ELF file")
    if data[4] != 1 or data[5] != 1:
        raise ValueError("not a little-endian 32-bit ELF")
    machine = struct.unpack_from("<H", data, 18)[0]
    if machine != 40:
        raise ValueError(f"not an ARM ELF (e_machine={machine})")
    e_shoff, = struct.unpack_from("<I", data, 32)
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 46)
    if e_shoff == 0 or e_shnum == 0:
        raise ValueError("the ELF has no section table")
    headers = []
    for i in range(e_shnum):
        off = e_shoff + i * e_shentsize
        headers.append(struct.unpack_from("<10I", data, off))
    str_off = headers[e_shstrndx][4]
    out: dict[str, dict] = {}
    for header in headers:
        sh_name, sh_type, _flags, sh_addr, sh_offset, sh_size = header[:6]
        end = data.index(b"\x00", str_off + sh_name)
        name = data[str_off + sh_name:end].decode(errors="replace")
        out[name] = {
            "type": sh_type,
            "addr": sh_addr,
            "offset": sh_offset,
            "size": sh_size,
        }
    return out


def decode_branch(word: int) -> tuple[str, int]:
    """Decode an ARM `b`/`bl` word: (kind, target offset from the word)."""
    if (word & 0x0F000000) != 0x0A000000:
        return ("not a branch", 0)
    kind = "bl" if word & 0x01000000 else "b"
    offset = word & 0x00FFFFFF
    if offset & 0x00800000:
        offset -= 0x01000000
    return (kind, offset * 4)


def build(elf_path: pathlib.Path, out_path: pathlib.Path | None) -> int:
    data = elf_path.read_bytes()
    sections = read_elf_sections(data)

    missing = [name for name in IMAGE_SECTIONS if name not in sections]
    if missing:
        print(f"missing section(s): {', '.join(missing)}", file=sys.stderr)
        return 2
    for name in IMAGE_SECTIONS:
        if sections[name]["type"] == SHT_NOBITS:
            print(f"{name} is NOBITS — it has no file content", file=sys.stderr)
            return 2

    base = sections[IMAGE_SECTIONS[0]]["addr"]
    chunks = []
    for name in IMAGE_SECTIONS:
        sec = sections[name]
        if sec["addr"] < base:
            print(f"{name} lies below the image base", file=sys.stderr)
            return 2
        chunks.append((sec["addr"], data[sec["offset"]:sec["offset"] + sec["size"]]))

    # The sections must be contiguous in the image; a hole would be filled with
    # zeros, which is legal but means the linker script changed shape.
    image = bytearray()
    cursor = base
    for addr, payload in chunks:
        if addr != cursor:
            if addr < cursor:
                print(f"overlapping sections at 0x{addr:08x}", file=sys.stderr)
                return 2
            print(f"note: 0x{cursor:08x}..0x{addr:08x} is a hole, filled with zeros")
            image += bytes(addr - cursor)
            cursor = addr
        image += payload
        cursor += len(payload)

    # --- the vector table check ------------------------------------------------
    table = chunks[0][1]
    if len(table) < 32:
        print("the vector table is too short to be an ARMv7-A table", file=sys.stderr)
        return 2
    words = struct.unpack_from("<8I", table, 0)
    kinds = []
    for index, word in enumerate(words):
        kind, offset = decode_branch(word)
        kinds.append(kind)
        if kind == "not a branch":
            print(
                f"vector {index} is not a branch instruction (0x{word:08x}) — "
                "the table must hold branches, not handler addresses",
                file=sys.stderr,
            )
            return 2
    reset_target = base + 8 + ((words[0] & 0x00FFFFFF) << 2 if not (words[0] & 0x00800000)
                               else ((words[0] & 0x00FFFFFF) - 0x1000000) * 4)
    if not (base <= reset_target < base + len(image)):
        print(
            f"the reset vector points outside the image (0x{reset_target:08x})",
            file=sys.stderr,
        )
        return 2

    print(f"ELF:       {elf_path}")
    print(f"image at:  0x{base:08x} ({base})")
    print(f"size:      {len(image)} bytes")
    print("vectors:   " + ", ".join(
        f"{name}={kind}" for name, kind in zip(
            ("reset", "undef", "swi", "prefetch", "data", "reserved", "irq", "fiq"), kinds
        )
    ))
    print(f"reset ->   0x{reset_target:08x} (inside the image)")

    if out_path is not None:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_bytes(bytes(image))
        print(f"written:   {out_path}")
    return 0


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("elf", type=pathlib.Path)
    ap.add_argument("--out", type=pathlib.Path, default=None)
    args = ap.parse_args(argv)
    return build(args.elf, args.out)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
