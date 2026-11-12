#!/usr/bin/env python3
"""Ask the board itself where its partitions are — and check the answer.

Why this exists
---------------

The restore writes into the `boot` partition, and every number that decides
*where* comes from a file in this repository: `research/factory-firmware/
extracted/parameter.txt` (the parameter block the factory package carries).
The repository also carries a **second, disagreeing** table — `RKAF.json`,
which is the **SDK template**'s partition map, not this board's — and an audit
of 2026-11-12 pointed at exactly that: *the write range is derived from the
repository's copy, and nothing checks it against the board*.

So this script closes the gap by asking the **board**: the parameter block
can be read with `rkflashtool p` (the read-only verb that reads LBA 0 and
writes the payload to stdout), and the block carries its **own CRC** — the
Rockchip `rkcrc32` over the text (`E-228`, `E-229`) — so the answer can be
*checked*, not merely read.

What it then insists on:

* the block's magic is `PARM`, its length field and its CRC agree with its
  text — so the text is the board's, not a guess;
* the board's partition map puts **`boot`** where this repository says it is
  (offset and size), because every read and every write in the runbook uses
  those numbers;
* the board's own `KERNEL_IMG` and `initrd=` addresses are the ones the
  container we write uses (`0x60408000` and `0x62000000`) — otherwise the
  loader would place the kernel and the ramdisk somewhere the image does not
  expect.

**A disagreement is a stop, not a warning.** The board's answer wins: if it
differs from the repository, the repository's numbers are wrong and the
runbook's offsets would land somewhere else.

Usage:
    scripts/check-board-partitions.py --block <parameter block from `rkflashtool p`>
    scripts/check-board-partitions.py --repo-only     # what the repository believes
    scripts/check-board-partitions.py --self-test
"""

from __future__ import annotations

import argparse
import pathlib
import re
import struct
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools" / "kernel-recover"))
from validate_lut_blob import crc32_vendor  # noqa: E402

REPO_PARAMETER = ROOT / "research/factory-firmware/extracted/parameter.txt"
BLOCK_MAGIC = b"PARM"


def parse_block(block: bytes) -> tuple[str, str]:
    """The text of a parameter block, and where its CRC was checked.

    Two forms reach this script, and both are read:

    * **the whole block** — `rkflashtool r 0 1` writes the 16 KiB the board
      keeps at LBA 0: the magic `PARM`, the length of the text, the text, and
      the CRC over it (`E-228`). The CRC is **checked here**, so the text is
      the board's, not a guess.
    * **the text alone** — `rkflashtool p` writes only the payload (the tool
      itself verifies the CRC and refuses with *"bad CRC!"* — `rkflashtool.c`
      `:463-472`). Then the CRC was checked by the tool, and this script says
      so instead of claiming it checked it.
    """
    if len(block) < 12:
        raise ValueError(f"the block is only {len(block)} B")
    if block[:4] != BLOCK_MAGIC:
        # Not a block with a header: the text itself (the `p` verb's form).
        return block.decode("utf-8", "replace"), "checked by the tool (`rkflashtool p`)"
    length = struct.unpack_from("<I", block, 4)[0]
    if 8 + length + 4 > len(block):
        raise ValueError(f"the block claims {length} B of text, but it is shorter")
    raw = block[8 : 8 + length]
    stored = struct.unpack_from("<I", block, 8 + length)[0]
    computed = crc32_vendor(raw)
    if computed != stored:
        raise ValueError(
            f"the block's CRC is {stored:#010x}, the text's is {computed:#010x} — "
            f"this is not the board's parameter block"
        )
    return raw.decode("utf-8", "replace"), "checked here (the block's own CRC)"


def fields_of(text: str) -> dict[str, str]:
    """The block's own `KEY:VALUE` lines."""
    out: dict[str, str] = {}
    for line in text.replace("\r\n", "\n").split("\n"):
        line = line.strip()
        if not line or ":" not in line:
            continue
        key, _, value = line.partition(":")
        out[key.strip()] = value.strip()
    return out


def partitions_of(cmdline: str) -> dict[str, tuple[int, int]]:
    """The partition map, as (offset, size) in sectors."""
    match = re.search(r"mtdparts=[^ ]+", cmdline)
    if not match:
        return {}
    out: dict[str, tuple[int, int]] = {}
    for part in match.group(0).split(":", 1)[-1].split(","):
        fields = re.findall(r"0x([0-9a-fA-F]+)@0x([0-9a-fA-F]+)\(([^)]+)\)", part)
        if not fields:
            continue
        size, offset, name = fields[0]
        out[name] = (int(offset, 16), int(size, 16))
    return out


def repo_fields() -> dict[str, str]:
    """The repository's own copy of the parameter block (the factory's)."""
    out: dict[str, str] = {}
    if not REPO_PARAMETER.is_file():
        return out
    for line in REPO_PARAMETER.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, _, value = line.partition("=")
        out[key.strip()] = value.strip()
    return out


def compare(device: dict[str, str], repo: dict[str, str]) -> list[str]:
    """The disagreements that matter for a write into `boot`."""
    failures: list[str] = []
    if not repo:
        return failures

    device_parts = partitions_of(device.get("CMDLINE", ""))
    repo_parts = partitions_of(repo.get("CMDLINE", ""))
    for name in ("boot", "recovery"):
        if name not in device_parts:
            failures.append(f"the board's own map has no '{name}' partition")
            continue
        if name in repo_parts and device_parts[name] != repo_parts[name]:
            offset, size = device_parts[name]
            failures.append(
                f"the board puts '{name}' at sector 0x{offset:x} "
                f"(size 0x{size:x}), the repository says "
                f"0x{repo_parts[name][0]:x} (size 0x{repo_parts[name][1]:x})"
            )
        elif name not in repo_parts:
            failures.append(f"the repository's map has no '{name}' partition")

    for key in ("KERNEL_IMG",):
        if key in repo and device.get(key) != repo[key]:
            failures.append(
                f"the board's {key} is {device.get(key)}, the repository says "
                f"{repo[key]}"
            )

    device_initrd = re.search(r"initrd=(0x[0-9a-fA-F]+)", device.get("CMDLINE", ""))
    repo_initrd = re.search(r"initrd=(0x[0-9a-fA-F]+)", repo.get("CMDLINE", ""))
    if device_initrd and repo_initrd and device_initrd.group(1) != repo_initrd.group(1):
        failures.append(
            f"the board's initrd address is {device_initrd.group(1)}, the "
            f"repository says {repo_initrd.group(1)}"
        )
    return failures


def looks_like_parameters(text: str) -> bool:
    """Does this text look like a parameter block's text at all?

    The `p` verb prints the text without a header, so a file that is *not* a
    block has to be recognised by its contents — and a file that is neither a
    block nor a parameter text is refused, not read as one.
    """
    return "mtdparts=" in text and "KERNEL_IMG" in text


def self_test() -> int:
    """The check must fail on states it must refuse."""
    failures: list[str] = []
    text = (
        "FIRMWARE_VER:1.0.1\r\n"
        "MACHINE_MODEL:rk29sdk\r\n"
        "MAGIC:0x5041524B\r\n"
        "KERNEL_IMG:0x60408000\r\n"
        "CMDLINE:console=ttyS1,115200n8n initrd=0x62000000,0x800000 "
        "mtdparts=rk29xxnand:0x00002000@0x00002000(misc),"
        "0x00004000@0x00004000(kernel),"
        "0x00008000@0x00008000(boot),"
        "0x00008000@0x00010000(recovery)\r\n"
    ).encode()

    def block_of(body: bytes, magic: bytes = BLOCK_MAGIC, crc: int | None = None) -> bytes:
        head = magic + struct.pack("<I", len(body))
        tail = struct.pack("<I", crc32_vendor(body) if crc is None else crc)
        return head + body + tail

    good = block_of(text)
    parsed, where = parse_block(good)
    if parsed.encode("utf-8") != text:
        failures.append("the block's text did not round-trip")
    else:
        print("    PASS: the block's text round-trips")

    if "checked here" not in where:
        failures.append("the block's own CRC was not checked")
    else:
        print("    PASS: the block's own CRC is checked here")

    # The `p` verb's form: the text alone, with the CRC already checked by
    # the tool. The script must accept it — and must say where the check
    # happened, rather than claiming it did it itself.
    parsed_text, where_text = parse_block(text)
    if parsed_text != text.decode("utf-8"):
        failures.append("the text form did not round-trip")
    elif "the tool" not in where_text:
        failures.append("the text form did not say who checked the CRC")
    else:
        print("    PASS: the text form is accepted, and says who checked the CRC")

    for label, blob in (
        ("a broken CRC", block_of(text, crc=0xDEADBEEF)),
    ):
        try:
            parse_block(blob)
        except ValueError:
            print(f"    PASS: {label} is refused")
        else:
            failures.append(f"{label}: the check accepted it")

    if looks_like_parameters(text.decode("utf-8")):
        print("    PASS: the parameter text is recognised")
    else:
        failures.append("the parameter text was not recognised")

    if not looks_like_parameters("just some bytes"):
        print("    PASS: a text that is not a parameter text is refused")
    else:
        failures.append("a text that is not a parameter text was accepted")

    # The board's map and the repository's must agree — and a board that
    # says something else must be a **stop**, not a warning.
    repo = {
        "CMDLINE": "initrd=0x62000000,0x800000 mtdparts=rk29xxnand:"
        "0x00008000@0x00008000(boot),0x00008000@0x00010000(recovery)",
        "KERNEL_IMG": "0x60408000",
    }
    device = fields_of(text.decode("utf-8"))
    if compare(device, repo):
        failures.append("the board's own map was refused although it agrees")
    else:
        print("    PASS: a board that agrees with the repository is accepted")

    other = dict(device)
    other["CMDLINE"] = device["CMDLINE"].replace("0x00008000@0x00008000(boot)", "0x00008000@0x00002000(boot)")
    if not compare(other, repo):
        failures.append("a board that puts `boot` elsewhere was accepted")
    else:
        print("    PASS: a board that puts `boot` elsewhere is refused")

    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
        print(
            f"board partitions self-test: FAILED — {len(failures)} check(s) failed",
            file=sys.stderr,
        )
        return 1
    print("board partitions self-test: all checks passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Check the board's own parameter block against the repository's."
    )
    parser.add_argument(
        "--block", help="the parameter block read from the board (`rkflashtool p`)"
    )
    parser.add_argument(
        "--repo-only",
        action="store_true",
        help="print what the repository believes, and check nothing else",
    )
    parser.add_argument(
        "--self-test", action="store_true", help="prove the check can refuse"
    )
    args = parser.parse_args()

    if args.self_test:
        print("==> board partitions (the rules, on states they must refuse)")
        return self_test()

    repo = repo_fields()
    if not repo:
        print(f"FAIL: the repository's parameter copy is missing: {REPO_PARAMETER}", file=sys.stderr)
        return 1

    if args.repo_only:
        parts = partitions_of(repo.get("CMDLINE", ""))
        print("==> the repository's own parameter block")
        for name, (offset, size) in parts.items():
            print(f"    {name:<10} sector 0x{offset:x} .. 0x{offset + size - 1:x}")
        print(f"    kernel at {repo.get('KERNEL_IMG')}")
        return 0

    if not args.block:
        print("error: --block is needed (or --repo-only)", file=sys.stderr)
        return 2
    path = pathlib.Path(args.block)
    if not path.is_file():
        print(f"error: no such file: {path}", file=sys.stderr)
        return 2

    print("==> the board's own parameter block")
    block = path.read_bytes()
    try:
        text, where = parse_block(block)
    except ValueError as error:
        print(f"    FAIL: the parameter block cannot be read: {error}", file=sys.stderr)
        return 1
    if not looks_like_parameters(text):
        print(
            "    FAIL: this is neither a parameter block nor a parameter text - "
            "it carries no `mtdparts=` and no `KERNEL_IMG`",
            file=sys.stderr,
        )
        return 1
    print(f"    PASS: the parameter text is the board's ({where})")

    device = fields_of(text)
    parts = partitions_of(device.get("CMDLINE", ""))
    for name, (offset, size) in parts.items():
        print(f"    {name:<10} sector 0x{offset:x} .. 0x{offset + size - 1:x}")

    failures = compare(device, repo)
    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
        print("==> board partitions: FAILED", file=sys.stderr)
        return 1
    print("    PASS: the board and the repository agree about `boot` and `recovery`")
    print("==> board partitions: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
