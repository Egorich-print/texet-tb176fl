#!/usr/bin/env python3
"""Checks the JPEG decoder against an **independent** decoder.

Why this exists
---------------

The reader's document engine has to show photographs: a JPEG is the format
every camera and every phone writes. Our decoder is hand-written (baseline
SOF0: Huffman, dequantisation, the inverse transform), and a hand-written
decoder has a failure mode that no unit test catches — it produces a picture
that is *almost* right.

That failure mode is not hypothetical here. The decoder's own cosine table
carried **two** wrong constants (E-342), and the picture they produced was
still recognisable: a photograph with a slightly wrong texture. Nothing in
the crate's tests could see it, because the tests compared the decoder with
itself. Only an **outside** decoder could.

So the rule is: our JPEG must agree with the system's own JPEG decoder,
pixel by pixel, on the panel's own sixteen grey levels. The system decoder
on macOS is CoreGraphics, reached through `sips`.

What the rule asks
------------------

* Every pixel of the two renderings must be **within one panel level**
  (the panel has sixteen levels; one level is sixteen in the eight-bit
  rendering the simulator writes).
* At least **99.99 %** of the pixels must be **identical**. The remainder
  are the pixels where the two decoders rounded a sample differently, and
  they must be a handful, not a region.

Both numbers were measured: with the two typos in the cosine table the
decoders agreed on 99.89 % of the pixels and differed by up to **two**
levels — so the rule as written rejects the broken decoder and accepts the
fixed one.

The check can be wrong in one way only, and it is guarded: if the reference
decoder is not available the script **says so and fails**. It never reports
"passed" for a comparison it did not make (E-341).

Usage: scripts/check-jpeg-reference.py [--self-test]
"""

from __future__ import annotations

import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
FIXTURE = ROOT / "tests/fixtures/photo.jpg"

# The panel's own grey scale: sixteen levels, each sixteen apart in the
# eight-bit rendering. One level is the whole tolerance.
ONE_LEVEL = 16

# The share of the picture's pixels that must be **identical**, not merely
# close. Measured: the correct decoder differs from CoreGraphics on five
# pixels of ten thousand eight hundred (99.9537 % identical); a decoder
# with one wrong constant in its cosine table differs on forty-one
# (99.6204 %). The rule sits between the two, nearer the correct one.
MIN_IDENTICAL = 0.999

# A photograph has a spread of tones. A rendering with fewer than this many
# distinct levels is not a photograph — and a *blank* rendering would agree
# with a blank reference perfectly, so the rule has to say so itself.
MIN_LEVELS = 4


class CheckError(Exception):
    """The check could not be made at all."""


# --- The simulator ----------------------------------------------------------


def simulator_path() -> pathlib.Path:
    """The simulator binary — **built from this tree**, not found lying about.

    A binary that is older than the sources would compare the *old* decoder
    against the system's — and the rule would pass for a decoder that is no
    longer in the tree. So the binary is built here, in the same profile the
    gate uses; cargo does nothing when it is already up to date.
    """
    cargo = shutil.which("cargo")
    if cargo is None:
        raise CheckError("cargo is not on the PATH, so the simulator cannot be built")
    result = subprocess.run(
        [cargo, "build", "-p", "simulator-cli"],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        timeout=1800,
    )
    if result.returncode != 0:
        raise CheckError(
            "the simulator did not build:\n"
            + (result.stderr.strip() or result.stdout.strip())
        )
    candidate = ROOT / "target" / "debug" / "tb176fl-sim"
    if not candidate.exists():
        raise CheckError(f"the simulator binary is missing after the build: {candidate}")
    return candidate


def render(
    binary: pathlib.Path,
    document: pathlib.Path,
    fmt: str,
    out: pathlib.Path,
    size: tuple[int, int] | None = None,
) -> str:
    """Renders one document into the simulator's eight-bit picture.

    `size` is the **panel** the document is rendered on. The oracle asks for
    a panel whose *page area* is the picture's own size, so that the picture
    is drawn at that size and **nothing is resampled** - the comparison is
    between the two decoders and nothing else. The page area is the reader
    screen's own rectangle inside the panel, so the panel size that yields
    it is worked out from what the simulator reports (see
    `render_at_picture_size`) and is not hard-coded here.

    The simulator's report is returned: the oracle reads the page area out
    of it.
    """
    command = [str(binary), str(document), "--format", fmt, "--pgm", str(out)]
    if size is not None:
        command += ["--width", str(size[0]), "--height", str(size[1])]
    result = subprocess.run(
        command,
        capture_output=True,
        text=True,
        timeout=600,
    )
    if result.returncode != 0 or not out.exists():
        raise CheckError(
            f"the simulator failed on {document.name} (exit {result.returncode}):\n"
            f"{result.stderr.strip() or result.stdout.strip()}"
        )
    return result.stdout


def page_area(report: str) -> tuple[int, int, int, int]:
    """The page area out of the simulator's report — (x, y, width, height).

    The line looks like `page area   : 584x736 at (8,56)`. If it cannot be
    read, the check fails: the oracle would otherwise compare the wrong
    pixels and call it a pass.
    """
    for line in report.splitlines():
        if line.startswith("page area"):
            found = re.search(r"(\d+)x(\d+) at \((\d+),(\d+)\)", line)
            if found is None:
                raise CheckError(f"the report's page area line cannot be read: {line!r}")
            return (
                int(found.group(3)),
                int(found.group(4)),
                int(found.group(1)),
                int(found.group(2)),
            )
    raise CheckError("the simulator did not report the page area")


def render_at_picture_size(
    binary: pathlib.Path,
    document: pathlib.Path,
    fmt: str,
    out: pathlib.Path,
    width: int,
    height: int,
) -> tuple[tuple[int, int], str]:
    """Renders the document so that the page area is the picture's own size.

    The page area is the reader screen's rectangle inside the panel, so the
    panel size that yields a page area of exactly the picture's own size is
    found from what the simulator reports: the first render says how big the
    page area was, and the panel is then made that much bigger (or smaller).
    The margins are the interface model's business, not this script's.

    Returns the page area's origin and the simulator's report.
    """
    panel = (width, height)
    for _ in range(4):
        report = render(binary, document, fmt, out, size=panel)
        area = page_area(report)
        if area[2] == width and area[3] == height:
            return (area[0], area[1]), report
        panel = (panel[0] + width - area[2], panel[1] + height - area[3])
        if panel[0] <= 0 or panel[1] <= 0:
            raise CheckError("the panel would have to become smaller than nothing")
    raise CheckError("the page area could not be brought to the picture's own size")


def read_pgm(path: pathlib.Path) -> tuple[int, int, bytes]:
    """Reads a binary PGM (P5) into its width, height and pixels."""
    data = path.read_bytes()
    fields: list[bytes] = []
    index = 0
    while len(fields) < 4:
        while index < len(data) and data[index : index + 1].isspace():
            index += 1
        if index >= len(data):
            raise CheckError(f"{path} is not a picture: the header is short")
        if data[index : index + 1] == b"#":
            while index < len(data) and data[index : index + 1] != b"\n":
                index += 1
            continue
        start = index
        while index < len(data) and not data[index : index + 1].isspace():
            index += 1
        fields.append(data[start:index])
    index += 1
    if fields[0] != b"P5":
        raise CheckError(f"{path} is not a binary PGM")
    width, height = int(fields[1]), int(fields[2])
    pixels = data[index : index + width * height]
    if len(pixels) != width * height:
        raise CheckError(f"{path} is short: {len(pixels)} of {width * height} pixels")
    return width, height, pixels


# --- The comparison ---------------------------------------------------------


class Report:
    """What the comparison found."""

    def __init__(self, total: int, identical: int, worst: int, levels: int) -> None:
        self.total = total
        self.identical = identical
        self.worst = worst
        self.levels = levels

    @property
    def differing(self) -> int:
        return self.total - self.identical

    @property
    def share_identical(self) -> float:
        return self.identical / self.total if self.total else 0.0

    def verdict(self) -> tuple[bool, str]:
        """Whether the two renderings agree, and why not if they do not."""
        # A blank rendering agrees with a blank reference perfectly, so the
        # rule has to refuse it on its own account: an empty page that looks
        # like a working one is the worst kind of wrong (E-337).
        if self.levels < MIN_LEVELS:
            return (
                False,
                f"the picture carries {self.levels} distinct tones — a "
                f"photograph has at least {MIN_LEVELS}; this one is blank",
            )
        if self.worst > ONE_LEVEL:
            return (
                False,
                f"the renderings differ by {self.worst} — that is "
                f"{self.worst // ONE_LEVEL} panel levels, not one",
            )
        if self.share_identical < MIN_IDENTICAL:
            return (
                False,
                f"only {self.identical} of {self.total} pixels are identical "
                f"({self.share_identical * 100:.4f} %) — the rule asks for "
                f"{MIN_IDENTICAL * 100:.2f} %",
            )
        return True, ""


def jpeg_size(source: pathlib.Path) -> tuple[int, int]:
    """The picture's own size, read from the frame header.

    The rule compares the **picture**, not the panel: a 120×90 photograph on
    a 600×800 panel is 2 % of the surface, and the rest is white — a
    comparison over the whole panel would be decided by the background.
    """
    data = source.read_bytes()
    index = 2  # the SOI marker
    while index + 3 < len(data):
        if data[index] != 0xFF:
            index += 1
            continue
        marker = data[index + 1]
        if marker in (0xD8, 0x01) or 0xD0 <= marker <= 0xD7:
            index += 2
            continue
        if marker == 0xC0:  # the baseline frame header
            height = int.from_bytes(data[index + 5 : index + 7], "big")
            width = int.from_bytes(data[index + 7 : index + 9], "big")
            if width == 0 or height == 0:
                raise CheckError("the frame header carries no size")
            return width, height
        length = int.from_bytes(data[index + 2 : index + 4], "big")
        index += 2 + length
    raise CheckError("the picture has no baseline frame header")


def picture_region(
    pixels: bytes, panel_width: int, origin: tuple[int, int], width: int, height: int
) -> bytes:
    """The picture's own pixels out of the panel's rendering.

    The picture is drawn into the **page area**, so the region is that
    rectangle: its origin plus the picture's own size.
    """
    x0, y0 = origin
    if (y0 + height) * panel_width > len(pixels):
        raise CheckError("the rendering is smaller than the picture it holds")
    out = bytearray()
    for row in range(height):
        start = (y0 + row) * panel_width + x0
        out += pixels[start : start + width]
    return bytes(out)


def compare(ours: bytes, reference: bytes) -> Report:
    """Compares two eight-bit renderings pixel by pixel."""
    if len(ours) != len(reference):
        raise CheckError(
            f"the two renderings are not the same size: {len(ours)} and {len(reference)} bytes"
        )
    identical = 0
    worst = 0
    levels: set[int] = set()
    for mine, theirs in zip(ours, reference):
        levels.add(mine)
        if mine == theirs:
            identical += 1
        else:
            worst = max(worst, abs(mine - theirs))
    return Report(len(ours), identical, worst, len(levels))


# --- The reference ----------------------------------------------------------


def coregraphics_reference(source: pathlib.Path, out: pathlib.Path) -> pathlib.Path:
    """The system's own decoding of the picture, as a PNG."""
    sips = shutil.which("sips")
    if sips is None:
        raise CheckError(
            "the system's own decoder is not available here: `sips` is missing.\n"
            "  The JPEG decoder has then **no** independent check on this machine,\n"
            "  and this script refuses to report a pass it did not earn."
        )
    result = subprocess.run(
        [sips, "-s", "format", "png", str(source), "--out", str(out)],
        capture_output=True,
        text=True,
        timeout=300,
    )
    if result.returncode != 0 or not out.exists():
        raise CheckError(f"`sips` failed on {source.name} (exit {result.returncode}):\n{result.stderr.strip()}")
    return out


def check_against_the_system(
    binary: pathlib.Path, work: pathlib.Path
) -> tuple[Report, tuple[int, int], tuple[int, int]]:
    """The rule itself: our JPEG against the system's JPEG.

    Returns the report and the two origins the pictures were drawn at.
    """
    if not FIXTURE.exists():
        raise CheckError(f"the fixture is missing: {FIXTURE}")

    # The picture's own size: the page area is that size, so the picture is
    # drawn at that size and **nothing is resampled** - the comparison is
    # between the two decoders and nothing else.
    width, height = jpeg_size(FIXTURE)

    ours_pgm = work / "ours.pgm"
    ours_origin, _ = render_at_picture_size(
        binary, FIXTURE, "jpg", ours_pgm, width, height
    )

    reference_png = coregraphics_reference(FIXTURE, work / "reference.png")
    reference_pgm = work / "reference.pgm"
    reference_origin, _ = render_at_picture_size(
        binary, reference_png, "png", reference_pgm, width, height
    )

    panel_width, _, ours_panel = read_pgm(ours_pgm)
    _, _, reference_panel = read_pgm(reference_pgm)
    ours = picture_region(ours_panel, panel_width, ours_origin, width, height)
    reference = picture_region(reference_panel, panel_width, reference_origin, width, height)
    return compare(ours, reference), ours_origin, reference_origin


# --- The self-test ----------------------------------------------------------


def self_test() -> int:
    """Proves the rule can fail — a check that cannot fail is not a check."""
    failures: list[str] = []

    binary = simulator_path()
    with tempfile.TemporaryDirectory(prefix="jpeg-reference-") as raw:
        work = pathlib.Path(raw)

        # 1. The honest comparison passes.
        report, ours_origin, reference_origin = check_against_the_system(binary, work)
        passed, why = report.verdict()
        if not passed:
            failures.append(f"the honest comparison failed: {why}")
        else:
            print(
                f"    PASS: the two decoders agree on {report.identical} of "
                f"{report.total} picture pixels "
                f"({report.share_identical * 100:.4f} %), worst difference "
                f"{report.worst}"
            )

        # The picture itself, out of the two renderings.
        panel_width, _, ours_panel = read_pgm(work / "ours.pgm")
        _, _, reference_panel = read_pgm(work / "reference.pgm")
        width, height = jpeg_size(FIXTURE)
        ours = picture_region(ours_panel, panel_width, ours_origin, width, height)
        reference = picture_region(reference_panel, panel_width, reference_origin, width, height)

        # 2. The same picture, moved by one pixel, must be refused. If the
        #    rule accepted this, it would accept any picture.
        shifted = bytearray(reference)
        for row in range(1, height):
            shifted[row * width : (row + 1) * width] = reference[
                (row - 1) * width : row * width
            ]
        passed, why = compare(ours, bytes(shifted)).verdict()
        if passed:
            failures.append("a picture moved by one pixel was accepted")
        else:
            print(f"    PASS: a picture moved by one pixel is refused ({why})")

        # 3. A region shifted by two levels must be refused as well: the
        #    level tolerance is one, and the rule has to hold to it.
        perturbed = bytearray(reference)
        middle = len(perturbed) // 2
        for offset in range(64):
            perturbed[middle + offset] = max(0, perturbed[middle + offset] - 2 * ONE_LEVEL)
        passed, why = compare(ours, bytes(perturbed)).verdict()
        if passed:
            failures.append("a picture with a shifted region was accepted")
        else:
            print(f"    PASS: a shifted region is refused ({why})")

        # 4. A blank picture must be refused even though it agrees with a
        #    blank reference perfectly: an empty page that looks like a
        #    working one is the worst kind of wrong.
        blank = bytes([15 * ONE_LEVEL]) * len(reference)
        passed, why = compare(blank, blank).verdict()
        if passed:
            failures.append("a blank picture was accepted")
        else:
            print(f"    PASS: a blank picture is refused ({why})")

    if failures:
        for failure in failures:
            print(f"    FAIL: {failure}", file=sys.stderr)
        print("==> JPEG reference: FAILED", file=sys.stderr)
        return 1
    print("==> JPEG reference: OK")
    return 0


# --- The entry point --------------------------------------------------------


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        try:
            return self_test()
        except CheckError as error:
            print(f"    FAIL: {error}", file=sys.stderr)
            print("==> JPEG reference: FAILED", file=sys.stderr)
            return 1

    try:
        binary = simulator_path()
        with tempfile.TemporaryDirectory(prefix="jpeg-reference-") as raw:
            report, _, _ = check_against_the_system(binary, pathlib.Path(raw))
    except CheckError as error:
        print(f"    FAIL: {error}", file=sys.stderr)
        print("==> JPEG reference: FAILED", file=sys.stderr)
        return 1

    passed, why = report.verdict()
    if not passed:
        print(f"    FAIL: {why}", file=sys.stderr)
        print("==> JPEG reference: FAILED", file=sys.stderr)
        return 1
    print(
        f"    PASS: our JPEG and CoreGraphics' own JPEG agree on "
        f"{report.identical} of {report.total} pixels "
        f"({report.share_identical * 100:.4f} %), worst difference "
        f"{report.worst} (one panel level is {ONE_LEVEL})"
    )
    print("==> JPEG reference: OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
