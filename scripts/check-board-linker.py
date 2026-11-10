#!/usr/bin/env python3
"""Check the board linker script against the board's memory map.

Run from the repository root:

    python3 scripts/check-board-linker.py [--root DIR]

It fails (exit code 1) when

  1. `firmware/kernel/linker/board.ld` does not place the image at the
     handover address 0x60408000 (`KERNEL_IMG`, `E-023`);
  2. the vector table is not the first loadable section, or is not placed at
     ORIGIN;
  3. the region the script declares does not fit in the board's RAM span;
  4. `firmware/kernel/linker/qemu.ld` was modified — its SHA-256 is pinned
     below, so the QEMU build cannot be broken from under this check.

If the RAM size were ever *not* settled, assertion 3 would be skipped with a
loud SKIP line instead of pretending; the status constant below says which
case this is.

Provenance of the constants (see research/boot/BOARD-RAM-EXTENT.md):

  HANDOVER_ADDR 0x60408000  `E-023`, `parameter.txt:13` (`KERNEL_IMG=0x60408000`)
  ATAG_ADDR     0x60000800  `E-022`, `parameter.txt:10` (`ATAG=0x60000800`)
  RAM_BASE      0x60000000  `E-029` (`RKAF` `BEGIN RAM` `base_addr`)
  RAM_TOP       0x6BDFFFFF  `E-181`/`E-182`, the board's live `/proc/iomem`:
                             `60000000-6bdfffff : System RAM` (190 MiB)

qemu.ld SHA-256 (recorded 2026-11-09, before any board work):
  f9df2487b890ca6b0b9eff2e6088c341b8e9ee8ffdb19d3af29be9113a60d01f
"""

from __future__ import annotations

import argparse
import hashlib
import re
import struct
import sys
from pathlib import Path

# --- the board's memory map (see the docstring) -----------------------------
HANDOVER_ADDR = 0x60408000
ATAG_ADDR = 0x60000800
RAM_BASE = 0x60000000
RAM_TOP = 0x6BDFFFFF

# "VERIFIED" or "UNKNOWN". If the RAM size is not settled, assertion 3 is
# skipped loudly instead of being faked.
RAM_SIZE_STATUS = "VERIFIED"

# The QEMU linker script must not change; its hash is pinned.
QEMU_LD_SHA256 = "f9df2487b890ca6b0b9eff2e6088c341b8e9ee8ffdb19d3af29be9113a60d01f"

BOARD_LD = Path("firmware/kernel/linker/board.ld")
QEMU_LD = Path("firmware/kernel/linker/qemu.ld")

# The board's own ELF — the one `scripts/build-board-image.sh` produces and
# the only one a board image may be built from. It has its own target
# directory, because the QEMU smoke test rebuilds the *same* target in
# release with `linker/qemu.ld`, and the two artifacts used to fight over
# one path.
BOARD_ELF = "firmware/kernel/target/board/armv7a-none-eabihf/release/tb176fl-kernel"

# The QEMU model's ELFs. They are *supposed* to be linked at 0, so their
# base says nothing about the board.
QEMU_ELF_CANDIDATES = (
    "firmware/kernel/target/armv7a-none-eabihf/release/tb176fl-kernel",
    "firmware/kernel/target/armv7a-none-eabihf/debug/tb176fl-kernel",
)


class Fail(Exception):
    """A check that did not pass."""


# --- tiny helpers -----------------------------------------------------------

def parse_number(text: str) -> int:
    """Parse a linker-script number: 0x…, decimal, or a K/M/G suffix."""
    t = text.strip().rstrip(",").strip()
    m = re.fullmatch(r"(0[xX][0-9a-fA-F]+|\d+)\s*([KMG]?)", t)
    if not m:
        raise Fail(f"cannot parse the number {text.strip()!r}")
    value = int(m.group(1), 0)
    return value * {"": 1, "K": 1024, "M": 1024**2, "G": 1024**3}[m.group(2).upper()]


def strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    return re.sub(r"//[^\n]*", " ", text)


def parse_memory(text: str) -> dict:
    """Return {region: (origin, length)} from the MEMORY block."""
    mem = re.search(r"\bMEMORY\b\s*\{(.*?)\}", text, flags=re.S)
    if not mem:
        raise Fail("no MEMORY block found")
    regions = {}
    for m in re.finditer(
        r"(\w+)\s*\(([^)]*)\)\s*:\s*ORIGIN\s*=\s*([^,]+?)\s*,\s*LENGTH\s*=\s*([^;\n}]+)",
        mem.group(1),
    ):
        regions[m.group(1)] = (parse_number(m.group(3)), parse_number(m.group(4)))
    if not regions:
        raise Fail("no memory region parsed out of the MEMORY block")
    return regions


def parse_sections(text: str) -> list:
    """Return [(name, address-expression)] for the output sections, in order."""
    sec = re.search(r"\bSECTIONS\b\s*\{(.*)", text, flags=re.S)
    if not sec:
        raise Fail("no SECTIONS block found")
    body = sec.group(1)
    out = []
    for m in re.finditer(r"^\s*(\.[\w.]+)\s*([^:{]*?)\s*(?:\{|:)", body, flags=re.M):
        out.append((m.group(1), m.group(2).strip()))
    if not out:
        raise Fail("no output sections found")
    return out


def elf_alloc_regions(path: Path):
    """Return (low, high, first_section_name) of the allocatable ELF sections.

    The ELF header and the program headers are *not* sections: GNU ld places
    them in a separate segment below the first section (here 0x60400000,
    32 KiB below the vector table), and they are not part of the image that
    is written to RAM. Only the sections are.
    """
    d = path.read_bytes()
    if d[:4] != b"\x7fELF":
        raise Fail(f"{path} is not an ELF file")
    if d[4] != 1:
        raise Fail(f"{path} is not a 32-bit ELF (class {d[4]})")
    end = "<" if d[5] == 1 else ">"
    try:
        (e_phoff, e_shoff, e_flags, e_ehsize, e_phentsize, e_phnum,
         e_shentsize, e_shnum, e_shstrndx) = struct.unpack_from(
            end + "IIIHHHHHH", d, 28)
    except struct.error as exc:
        raise Fail(f"{path}: cannot read the ELF header ({exc})")
    if not e_shnum:
        raise Fail(f"{path} has no section headers")
    secs = []
    for i in range(e_shnum):
        off = e_shoff + i * e_shentsize
        try:
            (sh_name, sh_type, sh_flags, sh_addr, sh_offset, sh_size, _link,
             _info, _align, _entsize) = struct.unpack_from(
                end + "IIIIIIIIII", d, off)
        except struct.error as exc:
            raise Fail(f"{path}: cannot read the section headers ({exc})")
        secs.append((sh_name, sh_type, sh_flags, sh_addr, sh_offset, sh_size))
    _, _, _, _, str_off, str_size = secs[e_shstrndx]
    strtab = d[str_off:str_off + str_size]

    def name_of(s):
        o = s[0]
        return strtab[o:strtab.index(b"\0", o)].decode()

    alloc = sorted(
        (s[3], s[5], name_of(s)) for s in secs if s[2] & 0x2  # SHF_ALLOC
    )
    if not alloc:
        raise Fail(f"{path} has no allocatable section")
    low = alloc[0][0]
    high = max(a + size for a, size, _ in alloc)
    return low, high, alloc[0][2]


# --- the checks -------------------------------------------------------------

def check_origin(regions: dict) -> int:
    if "RAM" not in regions:
        raise Fail("the board script has no RAM region")
    origin, _length = regions["RAM"]
    if origin != HANDOVER_ADDR:
        raise Fail(
            f"board.ld ORIGIN is {origin:#010x}, expected {HANDOVER_ADDR:#010x} "
            "(the handover address, KERNEL_IMG, E-023)"
        )
    return origin


def check_vector_table(sections: list, origin: int) -> None:
    name, expr = sections[0]
    if name != ".vector_table":
        raise Fail(
            f"the first output section is {name!r}, not '.vector_table' — the "
            "vector table has to be the first loadable section"
        )
    if expr.replace(" ", "") not in ("ORIGIN(RAM)",):
        if re.fullmatch(r"0[xX][0-9a-fA-F]+|\d+", expr.replace(" ", "")):
            addr = parse_number(expr)
            if addr != origin:
                raise Fail(
                    f".vector_table is placed at {addr:#010x}, not at ORIGIN "
                    f"({origin:#010x})"
                )
        else:
            raise Fail(
                f".vector_table is placed at {expr!r}, which is neither "
                "ORIGIN(RAM) nor a literal address"
            )
    # No other section may be placed below the handover address.
    for sec_name, sec_expr in sections[1:]:
        if re.fullmatch(r"0[xX][0-9a-fA-F]+|\d+", sec_expr.replace(" ", "")):
            if parse_number(sec_expr) < origin:
                raise Fail(
                    f"{sec_name} is placed at {sec_expr}, below the handover "
                    f"address {origin:#010x}"
                )


def check_fit(regions: dict, origin: int):
    """The declared region must fit in the RAM span.

    Returns (status, detail) with status "PASS" or "SKIP". If the RAM size is
    not settled, the assertion is skipped loudly rather than faked.
    """
    if RAM_SIZE_STATUS != "VERIFIED":
        return (
            "SKIP",
            "the RAM size is UNKNOWN (see research/boot/BOARD-RAM-EXTENT.md) — "
            "the fit assertion is skipped rather than faked",
        )
    _o, length = regions["RAM"]
    if length <= 0:
        raise Fail(f"board.ld LENGTH is {length:#x}, which is not a size")
    top = origin + length - 1
    if origin < RAM_BASE:
        raise Fail(
            f"the image starts at {origin:#010x}, below the DRAM base "
            f"{RAM_BASE:#010x}"
        )
    if top > RAM_TOP:
        raise Fail(
            f"the image would run to {top:#010x}, past the top of System RAM "
            f"({RAM_TOP:#010x}) — it does not fit in the board's RAM"
        )
    if ATAG_ADDR >= origin and ATAG_ADDR <= top:
        raise Fail(
            f"the image would cover the ATAG block at {ATAG_ADDR:#010x}"
        )
    return (
        "PASS",
        f"region {origin:#010x}..{top:#010x} fits inside System RAM "
        f"{RAM_BASE:#010x}..{RAM_TOP:#010x}",
    )


def check_qemu_ld(root: Path) -> str:
    path = root / QEMU_LD
    if not path.is_file():
        raise Fail(f"{QEMU_LD} is missing")
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if digest != QEMU_LD_SHA256:
        raise Fail(
            f"{QEMU_LD} was modified: sha256 {digest}, expected "
            f"{QEMU_LD_SHA256}. The QEMU link path must not change."
        )
    return f"{QEMU_LD} is unchanged (sha256 {digest[:16]}…)"


def check_built_image(root: Path, origin: int, length: int):
    """The board's ELF must be board-linked — and a wrong one is a FAILURE.

    This used to be a soft check: an ELF whose first allocatable section was
    at 0 was reported as a SKIP ("it is the QEMU-linked image"), and the
    gate went on to say that everything had passed. That is how a board
    image linked for the QEMU model reached the device and hung the board in
    silence (`E-266`, `research/boot/BOARD-LINK-BASE.md`): the gate's own
    build of the board image was overwritten by the QEMU smoke test's build,
    and the check that should have caught it reported a skip.

    So the board's ELF is now **required** to be board-linked, and the QEMU
    model's own ELFs are only mentioned for the record.
    """
    board = root / BOARD_ELF
    if board.is_file():
        low, high, first = elf_alloc_regions(board)
        if low != origin:
            raise Fail(
                f"{BOARD_ELF} starts at {low:#010x} (first allocatable section "
                f"{first!r}), not at the handover address {origin:#010x} — it "
                "was not linked with linker/board.ld. A board image built "
                "from it would store its first return address outside DRAM "
                "and hang the board in silence (E-266)."
            )
        if high > origin + length:
            raise Fail(
                f"{BOARD_ELF} runs to {high:#010x}, past the end of the "
                f"declared region ({origin + length:#010x})"
            )
        return (
            "PASS",
            f"{BOARD_ELF}: {first} at {low:#010x}, image spans {low:#010x}.."
            f"{high - 1:#010x} ({high - low} bytes), inside the declared region",
        )

    for rel in QEMU_ELF_CANDIDATES:
        path = root / rel
        if path.is_file():
            low, _high, first = elf_alloc_regions(path)
            return (
                "SKIP",
                f"no board-linked ELF yet — {rel} is the QEMU model's image "
                f"({first} at {low:#010x}); build one with "
                "scripts/build-board-image.sh",
            )
    return (
        "SKIP",
        "no board-linked ELF found — build one with scripts/build-board-image.sh",
    )


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="repository root (default: the parent of this script's directory)",
    )
    args = ap.parse_args()
    root = args.root.resolve()

    print("check-board-linker:")
    results = []

    def run(label: str, fn, *a):
        try:
            out = fn(*a)
        except Fail as exc:
            results.append((label, "FAIL", str(exc)))
        else:
            if isinstance(out, tuple):
                results.append((label, out[0], out[1]))
            else:
                results.append((label, "PASS", out))

    # 1. the QEMU script must be untouched (before anything else: it is the
    #    path this check is not allowed to break)
    run("qemu script", check_qemu_ld, root)

    board = root / BOARD_LD
    if not board.is_file():
        print(f"  FAIL  board script      {BOARD_LD} is missing")
        return 1

    try:
        text = strip_comments(board.read_text())
        regions = parse_memory(text)
        sections = parse_sections(text)
    except Fail as exc:
        print(f"  FAIL  board script      {BOARD_LD}: {exc}")
        return 1

    origin = 0
    length = 0

    def do_origin():
        nonlocal origin
        origin = check_origin(regions)
        return f"{origin:#010x} (handover address, E-023)"

    def do_vector():
        check_vector_table(sections, origin)
        return (
            f"'.vector_table' is the first output section and sits at "
            f"{origin:#010x}"
        )

    def do_fit():
        nonlocal length
        length = regions["RAM"][1]
        return check_fit(regions, origin)

    run("origin", do_origin)
    if results[-1][1] == "PASS":
        run("vector table", do_vector)
        run("ram span", do_fit)
        if results[-1][1] == "PASS":
            run("built image", check_built_image, root, origin, length)
        else:
            results.append(
                ("built image", "SKIP", "skipped: the RAM span check did not pass")
            )
    else:
        results.append(("vector table", "SKIP", "skipped: ORIGIN is wrong"))
        results.append(("ram span", "SKIP", "skipped: ORIGIN is wrong"))
        results.append(("built image", "SKIP", "skipped: ORIGIN is wrong"))

    failed = False
    for label, status, detail in results:
        if status == "FAIL":
            failed = True
        print(f"  {status:4s}  {label:17s} {detail}")

    if failed:
        print("check-board-linker: FAILED")
        return 1
    print("check-board-linker: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
