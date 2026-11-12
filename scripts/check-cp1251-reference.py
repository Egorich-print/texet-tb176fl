#!/usr/bin/env python3
"""Checks the Windows-1251 table against an **independent** decoder.

Why this exists
---------------

Russian books arrive in Windows-1251, and the reader's FB2 decoder maps
every byte of that encoding to a character. The mapping used to cover only
the **letters** — 65 of the 127 non-ASCII bytes — so every byte of the
punctuation block (« » „ “ ” – — … № and forty more) arrived as `U+FFFD`:
a Russian reader saw replacement boxes where the punctuation should be.

That defect is the kind no unit test in this repository can see. A test
that compares our table with our own table compares the code with itself:
the JPEG decoder's cosine table carried **two** wrong constants and every
test in the crate passed, because the picture it produced still looked like
a photograph (E-342). Only an **outside** implementation can see a wrong
constant.

So the rule is: our table must agree with **Python's own `cp1251` codec**,
byte by byte, for all 256 bytes. That codec is Microsoft's CP1251.TXT — the
table Windows, .NET and every Russian book in the wild were written against
— and nobody in this repository wrote it.

What the rule asks
------------------

* All **256** bytes must match **exactly**: same byte, same character.
* The comparison must be made against the **real** implementation. The
  example `crates/document-formats/examples/cp1251_dump.rs` prints the
  table as the decoder itself sees it, and the script runs *that* binary —
  a copy of the table inside this script would be a second table, and a
  second table can be wrong in a way the first one is not.

The check can be wrong in one way only, and it is guarded: if the reference
or the binary cannot be produced, the script **says so and fails**. It never
reports "passed" for a comparison it did not make (E-341).

The one byte the two authorities do not agree on
------------------------------------------------

Microsoft leaves byte `0x98` **undefined**; Python's codec refuses it, and
its own `replace` handler answers with the replacement character — which is
what our table carries too. The WHATWG index maps that single byte to
`U+0098` instead, and the self-test **refuses** that value here: it is the
one byte where the two authorities differ, and the table follows the one
the oracle speaks for.

Usage: scripts/check-cp1251-reference.py [--self-test]
"""

from __future__ import annotations

import codecs
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
CRATE = ROOT / "crates/document-formats"
TABLE_SOURCE = CRATE / "src/cp1251.rs"
EXAMPLE_SOURCE = CRATE / "examples/cp1251_dump.rs"
EXAMPLE_NAME = "cp1251_dump"

# The byte Microsoft's table leaves undefined — and the only one.
UNDEFINED_BYTE = 0x98

# One line of the example's output: `0x85 U+2026`.
DUMP_LINE = re.compile(r"^0x([0-9A-F]{2}) U\+([0-9A-F]{4,6})$")


class CheckError(Exception):
    """The check could not be made at all."""


# --- The reference ----------------------------------------------------------


def reference_table() -> list[int]:
    """Python's own Windows-1251 codec — the reference this check compares against.

    The codec is an implementation nobody in this repository wrote, which is
    the whole point: it is the only table here that can tell ours is wrong.
    """
    try:
        codecs.lookup("cp1251")
    except LookupError as error:
        raise CheckError(
            f"Python has no cp1251 codec here ({error}).\n"
            "  The Windows-1251 table then has **no** independent check on this\n"
            "  machine, and this script refuses to report a pass it did not earn."
        )

    # Which bytes the codec leaves undefined — it says so by refusing them.
    undefined = []
    for byte in range(256):
        try:
            bytes([byte]).decode("cp1251")
        except UnicodeDecodeError:
            undefined.append(byte)
    if undefined != [UNDEFINED_BYTE]:
        raise CheckError(
            "Python's cp1251 codec leaves "
            + ", ".join(f"0x{byte:02X}" for byte in undefined)
            + " undefined; this check expects only 0x98 to be undefined, so the\n"
            "  reference has changed and the rule has to be re-read before it passes."
        )

    # The codec's own `replace` handler answers an undefined byte with the
    # replacement character, and that is what our table carries there.
    return [ord(c) for c in bytes(range(256)).decode("cp1251", errors="replace")]


# --- Our own implementation -------------------------------------------------


def parse_dump(output: str) -> list[int]:
    """Reads the example's output: 256 lines, one per byte, in byte order."""
    codepoints: list[int] = []
    for number, line in enumerate(output.splitlines(), start=1):
        text = line.strip()
        if not text:
            continue
        match = DUMP_LINE.match(text)
        if match is None:
            raise CheckError(
                f"the dump's line {number} is not machine-readable: {line!r}"
            )
        byte = int(match.group(1), 16)
        if byte != len(codepoints):
            raise CheckError(
                f"the dump's line {number} carries byte 0x{byte:02X}, "
                f"but 0x{len(codepoints):02X} was expected"
            )
        codepoints.append(int(match.group(2), 16))
    if len(codepoints) != 256:
        raise CheckError(f"the dump carries {len(codepoints)} entries, not 256")
    return codepoints


def run_example(manifest: pathlib.Path | None = None) -> list[int]:
    """Runs the example that prints the table, and reads what it printed.

    With no `manifest` the example is run out of this tree, so the table is
    the one the decoder uses. With a `manifest` it is run out of a
    throw-away crate — that is how the self-test breaks the table on
    purpose and watches the check refuse it.
    """
    cargo = shutil.which("cargo")
    if cargo is None:
        raise CheckError(
            "cargo is not on the PATH, so the table cannot be read from the tree.\n"
            "  The Windows-1251 table then has **no** independent check on this\n"
            "  machine, and this script refuses to report a pass it did not earn."
        )
    if manifest is None:
        command = [
            cargo,
            "run",
            "-p",
            "texet-document-formats",
            "--example",
            EXAMPLE_NAME,
            "--quiet",
        ]
        cwd = ROOT
    else:
        command = [
            cargo,
            "run",
            "--example",
            EXAMPLE_NAME,
            "--quiet",
            "--manifest-path",
            str(manifest),
        ]
        cwd = manifest.parent
    result = subprocess.run(
        command,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        timeout=1800,
    )
    if result.returncode != 0:
        raise CheckError(
            f"the example did not run (exit {result.returncode}):\n"
            + (result.stderr.strip() or result.stdout.strip())
        )
    return parse_dump(result.stdout)


# --- The comparison ---------------------------------------------------------


class Report:
    """What the comparison found."""

    def __init__(self, mismatches: list[tuple[int, int, int]]) -> None:
        # (byte, ours, theirs)
        self.mismatches = mismatches

    def verdict(self) -> tuple[bool, str]:
        """Whether the two tables agree, and why not if they do not."""
        if not self.mismatches:
            return True, ""
        lines = []
        for byte, ours, theirs in self.mismatches[:8]:
            lines.append(
                f"byte 0x{byte:02X}: ours U+{ours:04X}, "
                f"Python's codec U+{theirs:04X}"
            )
        more = len(self.mismatches) - 8
        if more > 0:
            lines.append(f"and {more} more")
        return False, "; ".join(lines)


def compare(ours: list[int], reference: list[int]) -> Report:
    """Compares the two tables byte by byte."""
    if len(ours) != len(reference):
        raise CheckError(
            f"the two tables are not the same size: {len(ours)} and {len(reference)}"
        )
    mismatches = [
        (byte, mine, theirs)
        for byte, (mine, theirs) in enumerate(zip(ours, reference))
        if mine != theirs
    ]
    return Report(mismatches)


# --- Breaking the table on purpose (the self-test's tool) -------------------


def replace_entry(text: str, byte: int, codepoint: int) -> str:
    """Puts another character into the table's slot for one byte."""
    pattern = re.compile(
        r"^(\s*)'\\u\{[0-9A-F]{4,6}\}', // 0x" + f"{byte:02X}" + r"\b",
        re.MULTILINE,
    )

    def swap(match: re.Match[str]) -> str:
        return f"{match.group(1)}'\\u{{{codepoint:04X}}}', // 0x{byte:02X}"

    new_text, count = pattern.subn(swap, text)
    if count != 1:
        raise CheckError(
            f"the table does not carry exactly one entry for byte 0x{byte:02X} "
            f"(found {count}) — the self-test cannot break it"
        )
    return new_text


def the_old_partial_table(text: str) -> str:
    """The table the decoder carried before this change.

    The letters were right and the punctuation was not: every byte of
    0x80..=0xBF became the replacement character, except `0xA8` (Ё) and
    `0xB8` (ё), which the old `match` got right by hand.
    """
    for byte in range(0x80, 0xC0):
        if byte in (0xA8, 0xB8):
            continue
        text = replace_entry(text, byte, 0xFFFD)
    return text


def probe_crate(work: pathlib.Path, table_text: str) -> pathlib.Path:
    """A throw-away crate carrying a **copy** of our table and our example.

    The self-test needs a table that is wrong *in the binary*, not wrong in
    a list inside this script: the check has to be seen refusing a decoder
    that really decodes wrongly. So the copy is built into a crate of its
    own and read through the same example.
    """
    if not TABLE_SOURCE.exists():
        raise CheckError(f"the table's source is missing: {TABLE_SOURCE}")
    if not EXAMPLE_SOURCE.exists():
        raise CheckError(f"the example is missing: {EXAMPLE_SOURCE}")

    (work / "src").mkdir(parents=True, exist_ok=True)
    (work / "examples").mkdir(parents=True, exist_ok=True)
    (work / "src" / "cp1251.rs").write_text(table_text, encoding="utf-8")
    (work / "src" / "lib.rs").write_text("pub mod cp1251;\n", encoding="utf-8")

    example = EXAMPLE_SOURCE.read_text(encoding="utf-8")
    rewritten = example.replace("texet_document_formats::", "cp1251_probe::")
    if rewritten == example:
        raise CheckError(
            "the example does not name the crate it belongs to, so the self-test\n"
            "  cannot build its copy — and a check that cannot be broken cannot\n"
            "  be shown to have teeth."
        )
    (work / "examples" / f"{EXAMPLE_NAME}.rs").write_text(rewritten, encoding="utf-8")

    (work / "Cargo.toml").write_text(
        "[package]\n"
        'name = "cp1251_probe"\n'
        'version = "0.0.0"\n'
        'edition = "2024"\n'
        "\n"
        "[workspace]\n",
        encoding="utf-8",
    )
    return work / "Cargo.toml"


# --- The self-test ----------------------------------------------------------


def self_test() -> int:
    """Proves the rule can fail — a check that cannot fail is not a check."""
    failures: list[str] = []
    reference = reference_table()

    # 1. The honest comparison passes.
    ours = run_example()
    passed, why = compare(ours, reference).verdict()
    if not passed:
        failures.append(f"the honest comparison failed: {why}")
    else:
        print("    PASS: our table and Python's own cp1251 codec agree on all 256 bytes")

    table_text = TABLE_SOURCE.read_text(encoding="utf-8")

    with tempfile.TemporaryDirectory(prefix="cp1251-reference-") as raw:
        work = pathlib.Path(raw)

        # 2. A table with **one** byte changed must be refused. The change is
        #    made in a copy of our own table and read through the same
        #    example, so the whole path — the binary, the parser, the
        #    comparison — is what refuses it.
        broken = probe_crate(work / "one-byte", replace_entry(table_text, 0x85, 0xFFFD))
        passed, why = compare(run_example(broken), reference).verdict()
        if passed:
            failures.append("a table with one wrong byte was accepted")
        else:
            print(f"    PASS: a table with one wrong byte is refused ({why})")

        # 3. The table the decoder carried before this change must be refused
        #    too — that is the defect this check was written for.
        old = probe_crate(work / "old-table", the_old_partial_table(table_text))
        report = compare(run_example(old), reference)
        passed, why = report.verdict()
        if passed:
            failures.append("the old partial table was accepted")
        else:
            print(
                f"    PASS: the old partial table is refused "
                f"({len(report.mismatches)} bytes differ — {why})"
            )

        # 4. The one byte the two authorities do not agree on: the WHATWG
        #    index says U+0098, Python's codec says the byte is undefined.
        #    The rule follows the codec, so this value is refused.
        whatwg = probe_crate(work / "whatwg-byte", replace_entry(table_text, 0x98, 0x0098))
        passed, why = compare(run_example(whatwg), reference).verdict()
        if passed:
            failures.append("the WHATWG value for byte 0x98 was accepted")
        else:
            print(f"    PASS: the WHATWG value for byte 0x98 is refused ({why})")

    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
        print("==> CP1251 reference: FAILED", file=sys.stderr)
        return 1
    print("==> CP1251 reference: OK")
    return 0


# --- The entry point --------------------------------------------------------


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        try:
            return self_test()
        except CheckError as error:
            print(f"    FAIL: {error}", file=sys.stderr)
            print("==> CP1251 reference: FAILED", file=sys.stderr)
            return 1

    try:
        reference = reference_table()
        ours = run_example()
        report = compare(ours, reference)
    except CheckError as error:
        print(f"    FAIL: {error}", file=sys.stderr)
        print("==> CP1251 reference: FAILED", file=sys.stderr)
        return 1

    passed, why = report.verdict()
    if not passed:
        print(f"    FAIL: {why}", file=sys.stderr)
        print("==> CP1251 reference: FAILED", file=sys.stderr)
        return 1
    print(
        f"    PASS: our Windows-1251 table and Python's own cp1251 codec agree "
        f"on all {len(reference)} bytes"
    )
    print("==> CP1251 reference: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
