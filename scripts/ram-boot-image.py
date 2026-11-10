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

# The **board's** memory window, from `firmware/kernel/linker/board.ld`.
#
# The image starts at the handover address — the parameter block's
# `KERNEL_IMG=0x60408000` (`E-023`) — and the System RAM the board's own
# kernel was given ends at 0x6BDFFFFF. Everything the kernel touches at run
# time (the stack, the 16 MiB heap inside `.bss`) must be **inside** that
# window.
#
# This matters because the wrong linker script fails *silently*. The kernel's
# own `.cargo/config.toml` links the **QEMU model** with `linker/qemu.ld`,
# whose ORIGIN is 0. A board image built without the `board.ld` override is a
# perfectly well-formed ELF whose every absolute address is 16 MiB too low:
# the stack pointer becomes 0x0105d480 instead of 0x614681c0, and the first
# store of the return address lands outside DRAM. The CPU stalls on the bus
# with no exception and no output — a silent hang that looks exactly like
# "the board did not boot" (`E-266`).
BOARD_BASE = 0x6040_8000
BOARD_RAM_TOP = 0x6BDF_FFFF

# The linker-defined symbols the layout is judged by.
LAYOUT_SYMBOLS = (
    "__vector_table_start",
    "__data_start",
    "__bss_start",
    "__bss_end",
    "__stack_start",
    "__stack_top",
)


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


def read_elf_symbols(data: bytes) -> dict[str, int]:
    """Return {name: value} for the linker-defined symbols of an ARM ELF.

    The layout of a board image is judged by the symbols the linker script
    defines — `__stack_top` above all: it is the value the CPU loads into
    SP, so it is the one number that decides whether the kernel can run at
    all.
    """
    e_shoff, = struct.unpack_from("<I", data, 32)
    e_shentsize, e_shnum, e_shstrndx = struct.unpack_from("<HHH", data, 46)
    if e_shoff == 0 or e_shnum == 0:
        return {}
    headers = []
    for i in range(e_shnum):
        off = e_shoff + i * e_shentsize
        headers.append(struct.unpack_from("<10I", data, off))
    str_off = headers[e_shstrndx][4]
    out: dict[str, int] = {}
    for header in headers:
        sh_type, = header[1:2]
        if sh_type != 2:  # SHT_SYMTAB
            continue
        off, size, link, entsize = header[4], header[5], header[6], header[9]
        stroff = headers[link][4]
        for i in range(size // entsize):
            st_name, st_value = struct.unpack_from("<II", data, off + i * entsize)
            end = data.index(b"\x00", stroff + st_name)
            name = data[stroff + st_name:end].decode(errors="replace")
            if name:
                out[name] = st_value
    return out


def read_stack_pointer(image: bytes, offset: int = 0x40) -> int | None:
    """The value the CPU actually loads into SP, read out of the image.

    The reset trampoline is `ldr sp, =__stack_top; bl rust_boot_main`. The
    literal pool that `ldr sp, [pc, #imm]` reads is what the CPU uses, so
    this is checked rather than trusted: a symbol that says one thing and a
    literal that says another is exactly the kind of mismatch that hangs a
    board without a word.
    """
    if len(image) < offset + 0x10:
        return None
    word, = struct.unpack_from("<I", image, offset)
    # `ldr sp, [pc, #imm]` = 0xE59FD000 | imm12: cond=AL, P=1, U=1, B=0,
    # W=0, L=1, Rn=PC (0xF), Rd=SP (0xD). The fixed part is checked in two
    # pieces, because Rd and Rn live in different nibbles. The parentheses
    # matter: in Python `&` binds tighter than `!=`.
    fixed_ok = (word & 0x0FFF0000) == 0x059F0000  # cond, op, P/U/B/W/L, Rn=PC
    rd_ok = (word & 0x0000F000) == 0x0000D000      # Rd=SP
    if not fixed_ok or not rd_ok:
        return None
    imm = word & 0xFFF
    pool = ((offset + 8 + imm) & ~3)
    if pool + 4 > len(image):
        return None
    value, = struct.unpack_from("<I", image, pool)
    return value


def board_layout_problems(
    sections: dict[str, dict], symbols: dict[str, int], image: bytes
) -> list[str]:
    """Everything that is wrong with a board image's memory layout.

    An empty list means the image may be written to the device.
    """
    problems: list[str] = []

    missing = [name for name in LAYOUT_SYMBOLS if name not in symbols]
    if missing:
        problems.append(
            "the ELF has no linker symbols " + ", ".join(missing) +
            " — it was not linked by the board's linker script"
        )
        return problems

    vector = symbols["__vector_table_start"]
    if vector != BOARD_BASE:
        problems.append(
            f"the vector table is at 0x{vector:08x}, not the handover address "
            f"0x{BOARD_BASE:08x} — the image was linked for the wrong base"
        )

    stack_top = symbols["__stack_top"]
    if not (BOARD_BASE < stack_top <= BOARD_RAM_TOP + 1):
        problems.append(
            f"the stack top is 0x{stack_top:08x}, outside the board's RAM "
            f"[0x{BOARD_BASE:08x}, 0x{BOARD_RAM_TOP:08x}] — the kernel would "
            "store its first return address outside DRAM"
        )

    bss_start, bss_end = symbols["__bss_start"], symbols["__bss_end"]
    if bss_start < BOARD_BASE or bss_end > BOARD_RAM_TOP + 1:
        problems.append(
            f"the heap and .bss span 0x{bss_start:08x}..0x{bss_end:08x}, "
            f"outside the board's RAM [0x{BOARD_BASE:08x}, 0x{BOARD_RAM_TOP:08x}]"
        )

    if BOARD_BASE + len(image) - 1 > BOARD_RAM_TOP:
        problems.append(
            f"the image ends at 0x{BOARD_BASE + len(image) - 1:08x}, past the "
            f"System RAM top 0x{BOARD_RAM_TOP:08x}"
        )

    # The trampoline's offset in the image comes from the `_start` symbol, so
    # the check does not depend on the vector table's size.
    base = symbols["__vector_table_start"]
    start = symbols.get("_start")
    offset = (start - base) if start is not None else 0x40
    literal = read_stack_pointer(image, offset)
    if literal is None:
        problems.append(
            "the reset trampoline does not load the stack pointer with "
            "`ldr sp, [pc, #imm]` — the layout check cannot confirm it"
        )
    elif literal != stack_top:
        problems.append(
            f"the image loads SP = 0x{literal:08x} but the linker says the "
            f"stack top is 0x{stack_top:08x}"
        )

    return problems


def decode_branch(word: int) -> tuple[str, int]:
    """Decode an ARM `b`/`bl` word: (kind, target offset from the word)."""
    if (word & 0x0F000000) != 0x0A000000:
        return ("not a branch", 0)
    kind = "bl" if word & 0x01000000 else "b"
    offset = word & 0x00FFFFFF
    if offset & 0x00800000:
        offset -= 0x01000000
    return (kind, offset * 4)


def build(elf_path: pathlib.Path, out_path: pathlib.Path | None, require_board: bool = False) -> int:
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
    #
    # The table is read out of the **image**, not out of the `.vector_table`
    # section: the section's own size depends on the build profile (the
    # release profile keeps `global_asm!` in a section of its own, the dev
    # profile folds it into `.text`), but the bytes the CPU executes at the
    # handover address are the same either way. What matters is what is at
    # the image's head.
    table = bytes(image[:32])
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

    # --- the board layout check ------------------------------------------------
    #
    # The image is only good for the board if every absolute address in it is
    # a board address. The wrong linker script does not fail loudly — it
    # produces an image that is well-formed and hangs the board in silence
    # (`E-266`). So the check is here, where the image is made.
    if require_board:
        symbols = read_elf_symbols(data)
        problems = board_layout_problems(sections, symbols, bytes(image))
        if problems:
            print("ram-boot-image: the image is not a board image:", file=sys.stderr)
            for problem in problems:
                print(f"  - {problem}", file=sys.stderr)
            print(
                "ram-boot-image: build it with the board's linker script: "
                "RUSTFLAGS=\"-C link-arg=-Tlinker/board.ld\" (see "
                "scripts/build-board-image.sh)",
                file=sys.stderr,
            )
            return 2
        print(f"layout:    stack=0x{symbols['__stack_top']:08x} "
              f"heap=0x{symbols['__bss_start']:08x}..0x{symbols['__bss_end']:08x} "
              f"(board RAM)")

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
    ap.add_argument(
        "--board",
        action="store_true",
        help="require the board's memory layout and refuse the image otherwise",
    )
    args = ap.parse_args(argv)
    return build(args.elf, args.out, require_board=args.board)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
