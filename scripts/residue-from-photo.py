#!/usr/bin/env python3
"""Reads the residual image (ghosting) out of a photograph of the panel's glass.

What it is
----------
A **host** tool: a dependency-free Python 3 script that takes

* the calibration **plan** — the JSON `cargo run -p calibration-plan` prints,
  which says where the patches are, what tone each of them carries in each
  stage, which patches are the **reference** and which ones are **measured**;
* a **photograph** of the teXet TB-176FL's glass, taken by the owner;
* the **stage** the photograph was taken in (`A`, `B` or `C` — the plan
  names them `fast`, `full` and `differential`);

and prints the **residue** of every measured patch — the fraction of the old
tone the panel kept after the drive:

    residue = (observed_tone - target) / (old - target)

Why it exists
-------------
The residual is a property of **this film**. No table, no waveform and no
datasheet carries it (`research/simulator/RESIDUAL-EXPERIMENT.md`): the
simulator's residue constants stay a *calibration* until a photograph of this
board's own glass says what they are, and the photograph is the only
measurement of them that exists.

Why it is careful
-----------------
A photograph of an E-Ink screen is a bad measurement — uneven light, a blur,
a crop that is a few pixels off, the device held sideways. A tool that
printed a clean-looking number anyway would be worse than no tool, because
that number would go into `texet_eink_simulator::MEASURED_RESIDUE_PARTIAL`
as if it had been measured. So this one **refuses to look clean when it is
not**: the calibration's own quality, the plausibility of every residue and
the monotonicity of the reference ladder are all checked, and a failure is
printed as a failure with the reason next to it.

The numbers are therefore only as good as the photograph, and the tool says
so in every direction it can.

One convention, worth stating because it is easy to get backwards
-----------------------------------------------------------------
The panel renders **tone 0 as black and tone 15 as white**
(`Gray::BLACK = Gray(0)`, `Gray::from_u8(0) == Gray::BLACK`), so in the
photograph the **grey rises with the tone**: tone 0 is the *darkest* pixel
of the ladder. The calibration is therefore the map **tone -> grey**, and it
is inverted to turn a measured grey back into a tone. The reference ladder
sorted by tone must have a **rising** grey, and a pair that falls is an
*inversion* — which is what a photograph taken with the device the wrong way
round produces, in quantity.

What it works with
------------------
* `cargo run -p calibration-plan` → the plan JSON (`apps/calibration-plan`);
* the pattern it describes (`crates/eink-core/src/pattern.rs`);
* the experiment it belongs to (`research/simulator/RESIDUAL-EXPERIMENT.md`);
* the owner's photograph of the glass — any PNG, or any format macOS `sips`
  can turn into one.

Usage
-----
    scripts/residue-from-photo.py --plan /tmp/calibration-plan.json \
        --stage differential --photo /tmp/glass.jpg

    --plan PATH         the plan JSON (required)
    --stage NAME        the stage in the plan (default: the last one)
    --photo PATH        the photograph of the glass
    --crop X,Y,W,H      the panel's rectangle in the photograph, in
                        photograph pixels (default: the tool finds it)
    --max-size N        downscale the photo so its longest side is at most
                        N pixels (default: 1600; 0 disables)
    --out PATH          also write the JSON result to this file
    --self-test         run the built-in synthetic test and exit

The human report (the table of patches and the verdict) goes to **stderr**;
**stdout** carries the JSON result and nothing else, so the tool can be
piped straight into `jq`.

Exit codes
----------
    0  the measurement was made (the verdict may still be "not trustworthy")
    1  the photograph could not be read
    2  usage error
"""

from __future__ import annotations

import argparse
import json
import math
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

TOOL = "residue-from-photo.py"
SCHEMA = "texet.residue-from-photo/1"

EXIT_OK = 0
EXIT_ERROR = 1
EXIT_USAGE = 2

# The margin left around a patch when it is sampled: 20% of its width and
# height on every side, so the sample never reaches the patch's edge — that
# is where the display's own border, the neighbouring patch and the
# photograph's blur live.
PATCH_MARGIN = 0.20

# A patch whose old and target tones differ by less than this carries almost
# no signal: one level of grey out of fifteen is inside the photograph's own
# noise. Such patches are reported, but they are left out of every summary
# number.
MIN_DISTANCE = 3

# The calibration's own quality: the RMS of the interpolation residuals, in
# grey levels. Above this the photograph is not good enough to read a tone
# from it.
MAX_CALIBRATION_RMS = 3.0

# A residue outside this range is not physics. The panel keeps at most all
# of the old tone, and it cannot keep more than a little of it.
RESIDUE_MIN = -0.2
RESIDUE_MAX = 1.2

# How far the **model's** prediction may be from the photograph, in grey
# levels, before the two disagree.
#
# The tolerance is the photograph's own noise: the tone is read through the
# calibration curve, and that curve's RMS is how well the photograph can
# say anything at all. One level is the floor — below that, the two numbers
# are the same number.
PREDICTION_TOLERANCE_FLOOR = 1.0

# The photograph is downscaled to this longest side before it is analysed —
# a phone's 12 MP picture is far more pixels than the 600x800 panel needs,
# and the pure-Python PNG decoder is the slow part.
DEFAULT_MAX_SIZE = 1600

# The luma coefficients, as tables, so the hot loop does no arithmetic.
_LUMA_R = bytes(int(0.299 * value + 0.5) for value in range(256))
_LUMA_G = bytes(int(0.587 * value + 0.5) for value in range(256))
_LUMA_B = bytes(int(0.114 * value + 0.5) for value in range(256))


class ToolError(Exception):
    """A failure the operator can do something about."""


# ---------------------------------------------------------------- the plan --


def load_plan(path: Path) -> dict:
    """Reads and checks the calibration plan."""
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as exc:
        raise ToolError(f"cannot read the plan {path}: {exc}") from exc
    try:
        plan = json.loads(text)
    except json.JSONDecodeError as exc:
        raise ToolError(f"{path} is not JSON: {exc}") from exc
    if not isinstance(plan, dict):
        raise ToolError(f"{path}: the plan is not a JSON object")
    schema = plan.get("schema")
    if schema != "texet.calibration-plan/1":
        raise ToolError(f"{path}: unexpected plan schema {schema!r} "
                        "(expected 'texet.calibration-plan/1')")
    for key in ("panel", "patches", "stages"):
        if key not in plan:
            raise ToolError(f"{path}: the plan has no {key!r}")
    if not plan["stages"]:
        raise ToolError(f"{path}: the plan has no stages")
    return plan


def find_stage(plan: dict, name: str | None) -> dict:
    """The stage to read, by name; the last stage by default."""
    stages = plan["stages"]
    if name is None:
        return stages[-1]
    for stage in stages:
        if stage.get("name") == name:
            return stage
    known = ", ".join(str(stage.get("name")) for stage in stages)
    raise ToolError(f"the plan has no stage {name!r}; it has: {known}")


# -------------------------------------------------------------------- PNG ---


def _png_chunks(data: bytes):
    """Yields (kind, payload) for every chunk of a PNG file."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ToolError("not a PNG file (bad signature)")
    position = 8
    while position + 8 <= len(data):
        (length,) = struct.unpack(">I", data[position:position + 4])
        kind = data[position + 4:position + 8]
        end = position + 8 + length
        if end + 4 > len(data):
            raise ToolError("truncated PNG (a chunk runs past the end)")
        yield kind, data[position + 8:end]
        position = end + 4


def png_header(data: bytes) -> dict:
    """The IHDR of a PNG, as a dict."""
    for kind, payload in _png_chunks(data):
        if kind == b"IHDR":
            (width, height, depth, colour, compression, filtering,
             interlace) = struct.unpack(">IIBBBBB", payload)
            return {
                "width": width,
                "height": height,
                "depth": depth,
                "colour": colour,
                "interlace": interlace,
                "compression": compression,
                "filtering": filtering,
            }
        break
    raise ToolError("the PNG has no IHDR chunk")


def _unfilter(raw: bytes, width: int, height: int, channels: int) -> list[bytes]:
    """Undoes the per-scanline PNG filters (types 0-4)."""
    stride = width * channels
    rows: list[bytes] = []
    previous = bytes(stride)
    position = 0
    for _ in range(height):
        if position + 1 + stride > len(raw):
            raise ToolError("the PNG's image data is shorter than its size says")
        filter_type = raw[position]
        position += 1
        line = bytearray(raw[position:position + stride])
        position += stride
        if filter_type == 0:
            pass
        elif filter_type == 1:
            for index in range(channels, stride):
                line[index] = (line[index] + line[index - channels]) & 0xFF
        elif filter_type == 2:
            for index in range(stride):
                line[index] = (line[index] + previous[index]) & 0xFF
        elif filter_type == 3:
            for index in range(stride):
                left = line[index - channels] if index >= channels else 0
                line[index] = (line[index] + ((left + previous[index]) >> 1)) & 0xFF
        elif filter_type == 4:
            for index in range(stride):
                left = line[index - channels] if index >= channels else 0
                above = previous[index]
                upper_left = previous[index - channels] if index >= channels else 0
                estimate = left + above - upper_left
                distance_left = abs(estimate - left)
                distance_above = abs(estimate - above)
                distance_upper = abs(estimate - upper_left)
                if distance_left <= distance_above and distance_left <= distance_upper:
                    predictor = left
                elif distance_above <= distance_upper:
                    predictor = above
                else:
                    predictor = upper_left
                line[index] = (line[index] + predictor) & 0xFF
        else:
            raise ToolError(f"the PNG uses the unknown filter type {filter_type}")
        rows.append(bytes(line))
        previous = line
    return rows


def decode_png(data: bytes) -> tuple[int, int, int, list[bytes]]:
    """Decodes an 8-bit PNG into (width, height, channels, rows)."""
    header = png_header(data)
    if header["compression"] != 0 or header["filtering"] != 0:
        raise ToolError("the PNG uses an unknown compression or filter method")
    if header["interlace"] != 0:
        raise ToolError("the PNG is interlaced (Adam7), which is not supported")
    if header["depth"] != 8:
        raise ToolError(f"the PNG's bit depth is {header['depth']}; only 8 is "
                        "supported (convert it with `sips`)")
    channels = {0: 1, 2: 3, 4: 2, 6: 4}.get(header["colour"])
    if channels is None:
        raise ToolError(f"the PNG's colour type is {header['colour']}; only "
                        "grey, RGB, grey+alpha and RGBA are supported")

    compressed = bytearray()
    for kind, payload in _png_chunks(data):
        if kind == b"IDAT":
            compressed += payload
        elif kind == b"IEND":
            break
    if not compressed:
        raise ToolError("the PNG has no image data")
    try:
        raw = zlib.decompress(bytes(compressed))
    except zlib.error as exc:
        raise ToolError(f"cannot decompress the PNG's image data: {exc}") from exc
    expected = header["height"] * (1 + header["width"] * channels)
    if len(raw) < expected:
        raise ToolError(f"the PNG's image data is short ({len(raw)} of "
                        f"{expected} bytes)")
    rows = _unfilter(raw, header["width"], header["height"], channels)
    return header["width"], header["height"], channels, rows


def luma_rows(rows: list[bytes], channels: int) -> list[bytes]:
    """The luminance (0.299R + 0.587G + 0.114B) of every pixel, per row."""
    if channels == 1:
        return [bytes(row) for row in rows]
    if channels == 2:
        # Grey + alpha: the alpha is ignored, the glass is what is measured.
        return [bytes(row[0::2]) for row in rows]
    if channels == 3:
        return [bytes(_LUMA_R[r] + _LUMA_G[g] + _LUMA_B[b]
                      for r, g, b in zip(row[0::3], row[1::3], row[2::3]))
                for row in rows]
    # RGBA: the alpha is ignored, for the same reason.
    return [bytes(_LUMA_R[r] + _LUMA_G[g] + _LUMA_B[b]
                  for r, g, b in zip(row[0::4], row[1::4], row[2::4]))
            for row in rows]


# -------------------------------------------------------------------- sips ---


def sips_available() -> bool:
    return shutil.which("sips") is not None


def run_sips(arguments: list[str], what: str) -> str:
    """Runs `sips` and returns its output, or fails with a clear message."""
    try:
        finished = subprocess.run(["sips", *arguments], capture_output=True,
                                  text=True)
    except OSError as exc:
        raise ToolError(f"cannot run `sips` ({what}): {exc}") from exc
    if finished.returncode != 0:
        detail = (finished.stderr or finished.stdout or "").strip()
        raise ToolError(f"`sips` failed ({what}): {detail}")
    return finished.stdout


def sips_size(path: Path) -> tuple[int, int] | None:
    """The pixel size of a picture, read with `sips`."""
    if not sips_available():
        return None
    output = run_sips(["-g", "pixelWidth", "-g", "pixelHeight", str(path)],
                      f"reading the size of {path.name}")
    width = height = None
    for line in output.splitlines():
        if "pixelWidth" in line:
            width = _sips_number(line)
        elif "pixelHeight" in line:
            height = _sips_number(line)
    if width is None or height is None:
        return None
    return width, height


def _sips_number(line: str) -> int | None:
    """The number in a `sips -g` line, or None if there is not one."""
    tail = line.split(":")[-1].strip()
    try:
        return int(tail)
    except ValueError:
        # `sips` answers "<nil>" for a file that is not a picture at all.
        return None


def convert_to_png(path: Path, out: Path) -> None:
    """Turns any picture macOS understands into a PNG."""
    if not sips_available():
        raise ToolError(f"{path}: not a PNG, and macOS `sips` is not on PATH, "
                        "so it cannot be converted")
    run_sips(["-s", "format", "png", str(path), "--out", str(out)],
             f"converting {path.name} to PNG")


# ------------------------------------------------------------- the picture ---


def prepare_photo(path: Path, workdir: Path,
                  max_size: int) -> tuple[list[bytes], int, int, dict]:
    """Loads the photograph and returns (luma rows, width, height, notes).

    The crop the operator gives is in the **original** photograph's pixels,
    so the notes carry the scale factor between the two.
    """
    if not path.exists():
        raise ToolError(f"there is no photograph at {path}")
    if path.is_dir():
        raise ToolError(f"{path} is a directory, not a photograph")

    notes = {
        "photo": str(path),
        "original_size": None,
        "analysis_size": None,
        "scale": 1.0,
        "converted_with_sips": False,
        "downscaled_with_sips": False,
        "max_size": max_size,
    }

    try:
        data = path.read_bytes()
    except OSError as exc:
        raise ToolError(f"cannot read {path}: {exc}") from exc

    header = None
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        header = png_header(data)

    if header is None:
        # Not a PNG at all: let sips make one.
        original = sips_size(path)
        converted = workdir / "converted.png"
        convert_to_png(path, converted)
        data = converted.read_bytes()
        header = png_header(data)
        notes["converted_with_sips"] = True
        notes["original_size"] = list(original) if original else None
    else:
        notes["original_size"] = [header["width"], header["height"]]

    supported_depth = header["depth"] == 8 and header["colour"] in (0, 2, 4, 6)
    if not supported_depth or header["interlace"] != 0:
        # sips rewrites the picture as a plain 8-bit PNG.
        if not sips_available():
            raise ToolError(f"{path}: the PNG is {header['depth']}-bit / colour "
                            f"type {header['colour']}, which is not supported, "
                            "and macOS `sips` is not on PATH to convert it")
        converted = workdir / "converted.png"
        convert_to_png(path, converted)
        data = converted.read_bytes()
        header = png_header(data)
        notes["converted_with_sips"] = True
        if not (header["depth"] == 8 and header["colour"] in (0, 2, 4, 6)):
            raise ToolError(f"{path}: `sips` left the picture at {header['depth']} "
                            f"bit / colour type {header['colour']}, which is "
                            "still not supported")

    original_width = header["width"]
    original_height = header["height"]
    if notes["original_size"] is None:
        notes["original_size"] = [original_width, original_height]

    # --- downscale ----------------------------------------------------------
    if max_size > 0 and max(original_width, original_height) > max_size:
        if not sips_available():
            raise ToolError(f"{path}: the photo is {original_width}x"
                            f"{original_height} and macOS `sips` is not on "
                            "PATH, so it cannot be downscaled")
        small = workdir / "small.png"
        run_sips(["-Z", str(max_size), str(path), "--out", str(small)],
                 f"downscaling {path.name} to {max_size} pixels")
        data = small.read_bytes()
        header = png_header(data)
        notes["downscaled_with_sips"] = True

    width, height, channels, rows = decode_png(data)
    notes["analysis_size"] = [width, height]
    original_size = notes["original_size"] or [width, height]
    notes["scale"] = width / original_size[0] if original_size[0] else 1.0
    return luma_rows(rows, channels), width, height, notes


# ---------------------------------------------------------- the screen ---


def percentile_threshold(rows: list[bytes], fraction: float = 0.70) -> int:
    """A luminance threshold taken from the picture itself."""
    histogram = [0] * 256
    for row in rows:
        for value in row:
            histogram[value] += 1
    total = sum(histogram)
    if total == 0:
        return 0
    wanted = fraction * total
    seen = 0
    for value in range(256):
        seen += histogram[value]
        if seen >= wanted:
            return value
    return 255


def find_panel(rows: list[bytes], width: int,
               height: int) -> tuple[tuple[int, int, int, int], dict]:
    """Finds the bright rectangle of the screen in the photograph.

    The screen is a large bright rectangle against a darker bezel, so the
    rows and columns that are mostly brighter than the picture's own 70th
    percentile are the screen's. When the pattern covers the screen so
    completely that no row is mostly bright, the extent of the bright pixels
    is used instead — and the tool says which rule it used, because the
    rectangle has to be checked by a human anyway.
    """
    threshold = percentile_threshold(rows, 0.70)
    table = bytes(1 if value > threshold else 0 for value in range(256))
    bright = [row.translate(table) for row in rows]
    row_fraction = [row.count(1) / width for row in bright]
    column_fraction = [sum(column) / height for column in zip(*bright)]

    def extent(fractions: list[float], cutoff: float) -> list[int]:
        kept = [index for index, fraction in enumerate(fractions)
                if fraction > cutoff]
        if not kept:
            return []
        return [kept[0], kept[-1]]

    strict_rows = extent(row_fraction, 0.5)
    strict_columns = extent(column_fraction, 0.5)
    weak_rows = extent(row_fraction, 0.01)
    weak_columns = extent(column_fraction, 0.01)

    if not weak_rows or not weak_columns:
        raise ToolError("no bright rectangle was found in the photograph — the "
                        "photo may be of the wrong thing entirely; give the "
                        "screen's rectangle with --crop X,Y,W,H")

    def box(rows_extent: list[int], columns_extent: list[int]) -> tuple:
        x, y = columns_extent[0], rows_extent[0]
        return (x, y, columns_extent[1] - x + 1, rows_extent[1] - y + 1)

    bright_box = box(weak_rows, weak_columns)
    method = "the extent of the bright pixels"
    chosen = bright_box
    if strict_rows and strict_columns:
        strict_box = box(strict_rows, strict_columns)
        # The strict rule is preferred, but only when it does not cut the
        # bright region in half — the pattern can cover the screen so
        # completely that no row of it is mostly bright.
        if (strict_box[2] * strict_box[3]
                >= 0.5 * bright_box[2] * bright_box[3]):
            chosen = strict_box
            method = "the rows and columns that are mostly bright"

    info = {
        "threshold": threshold,
        "method": method,
        "bright_box": list(bright_box),
    }
    return chosen, info


# ------------------------------------------------------- the calibration ---


class Curve:
    """A piecewise-linear map with linear extrapolation outside its range.

    The calibration is the map **tone -> grey** of the panel: the grey the
    photograph shows for each of the sixteen tones. The grey rises with the
    tone (tone 0 is black), and the map is inverted to turn a measured grey
    back into a tone.
    """

    def __init__(self, points: list[tuple[float, float]]):
        if not points:
            raise ToolError("the calibration has no points")
        self.points = sorted(points)
        self.xs = [point[0] for point in self.points]
        self.ys = [point[1] for point in self.points]

    def __call__(self, x: float) -> float:
        xs, ys = self.xs, self.ys
        if len(xs) == 1:
            return ys[0]
        if x <= xs[0]:
            index = 0
        elif x >= xs[-1]:
            index = len(xs) - 2
        else:
            index = 0
            while index < len(xs) - 2 and xs[index + 1] < x:
                index += 1
        x0, x1 = xs[index], xs[index + 1]
        y0, y1 = ys[index], ys[index + 1]
        if x1 == x0:
            return y0
        return y0 + (x - x0) * (y1 - y0) / (x1 - x0)

    def inverse(self, value: float) -> float:
        """The x whose curve value is `value`."""
        xs, ys = self.xs, self.ys
        if len(xs) == 1:
            return xs[0]
        if ys[-1] < ys[0]:
            # Decreasing: the curve is the panel's tone -> grey map.
            if value >= ys[0]:
                index = 0
            elif value <= ys[-1]:
                index = len(xs) - 2
            else:
                index = 0
                while index < len(xs) - 2 and ys[index + 1] > value:
                    index += 1
        else:
            if value <= ys[0]:
                index = 0
            elif value >= ys[-1]:
                index = len(xs) - 2
            else:
                index = 0
                while index < len(xs) - 2 and ys[index + 1] < value:
                    index += 1
        x0, x1 = xs[index], xs[index + 1]
        y0, y1 = ys[index], ys[index + 1]
        if y1 == y0:
            return x0
        return x0 + (value - y0) * (x1 - x0) / (y1 - y0)


def count_inversions(greys: list[float]) -> int:
    """The pairs of reference patches whose grey falls as the tone rises.

    The panel renders tone 0 as black and tone 15 as white
    (`Gray::BLACK = Gray(0)`, `Gray::from_u8(0) == Gray::BLACK`), so the
    grey of the photograph must **rise** with the tone. A pair that falls is
    an inversion — and a photograph taken with the device the wrong way
    round produces nothing but inversions.
    """
    inversions = 0
    for first in range(len(greys)):
        for second in range(first + 1, len(greys)):
            if greys[first] > greys[second]:
                inversions += 1
    return inversions


def calibration_rms(points: list[tuple[float, float]]) -> float | None:
    """The RMS of the calibration's interpolation residuals, in grey levels.

    Every reference patch is taken out of the curve in turn and predicted
    from the others: what is left is the residual of the interpolation, and
    its RMS is the picture's own noise — and, in a photograph with uneven
    light, much more than noise.

    The two end points are left out of the sum: dropping one of them leaves
    an *extrapolation* and not an interpolation, and a strongly curved
    panel would be punished for its own shape.
    """
    if len(points) < 4:
        return None
    total = 0.0
    counted = 0
    for index in range(1, len(points) - 1):
        rest = points[:index] + points[index + 1:]
        curve = Curve(rest)
        residual = points[index][1] - curve(points[index][0])
        total += residual * residual
        counted += 1
    if counted == 0:
        return None
    return math.sqrt(total / counted)


# ------------------------------------------------------------- the sample ---


def panel_to_photo(px: float, py: float, crop: tuple[int, int, int, int],
                   rotation: int, panel_width: int,
                   panel_height: int) -> tuple[float, float]:
    """Where a point of the panel's own coordinates sits in the photograph."""
    x, y, width, height = crop
    u = px / panel_width
    v = py / panel_height
    if rotation == 0:
        return (x + u * width, y + v * height)
    if rotation == 1:
        # The panel turned a quarter turn clockwise.
        return (x + (1.0 - v) * width, y + u * height)
    if rotation == 2:
        return (x + (1.0 - u) * width, y + (1.0 - v) * height)
    # A quarter turn counter-clockwise.
    return (x + v * width, y + (1.0 - u) * height)


def sample_patch(rows: list[bytes], width: int, height: int, patch: dict,
                 crop: tuple[int, int, int, int], rotation: int,
                 panel_width: int, panel_height: int) -> float:
    """The mean luma of the interior of a patch."""
    margin = PATCH_MARGIN
    x0 = patch["x"] + margin * patch["w"]
    x1 = patch["x"] + (1.0 - margin) * patch["w"]
    y0 = patch["y"] + margin * patch["h"]
    y1 = patch["y"] + (1.0 - margin) * patch["h"]
    corners = [
        panel_to_photo(x0, y0, crop, rotation, panel_width, panel_height),
        panel_to_photo(x1, y0, crop, rotation, panel_width, panel_height),
        panel_to_photo(x0, y1, crop, rotation, panel_width, panel_height),
        panel_to_photo(x1, y1, crop, rotation, panel_width, panel_height),
    ]
    left = max(0, int(math.floor(min(corner[0] for corner in corners))))
    right = min(width - 1, int(math.ceil(max(corner[0] for corner in corners))) - 1)
    top = max(0, int(math.floor(min(corner[1] for corner in corners))))
    bottom = min(height - 1, int(math.ceil(max(corner[1] for corner in corners))) - 1)
    if right < left or bottom < top:
        raise ToolError(f"patch {patch['index']} lies outside the photograph")
    total = 0
    count = 0
    for y in range(top, bottom + 1):
        row = rows[y]
        for x in range(left, right + 1):
            total += row[x]
            count += 1
    if count == 0:
        raise ToolError(f"patch {patch['index']} covers no pixels")
    return total / count


# ------------------------------------------------------------ the analysis ---


def analyse(rows: list[bytes], width: int, height: int, plan: dict,
            stage: dict, crop: tuple[int, int, int, int] | None,
            notes: dict) -> dict:
    """Reads the photograph and returns the result as a dict."""
    panel_width = int(plan["panel"]["width"])
    panel_height = int(plan["panel"]["height"])
    patches = {int(patch["index"]): patch for patch in plan["patches"]}
    tones = stage["tones"]
    reference = [int(index) for index in stage["reference"]]
    measurements = list(stage["measure"])

    if not reference:
        raise ToolError(f"the stage {stage['name']!r} has no reference patches "
                        "— the photograph cannot be calibrated")
    if not measurements:
        raise ToolError(f"the stage {stage['name']!r} measures nothing — "
                        "there is no residue to read")
    for index in reference:
        if index not in patches:
            raise ToolError(f"the stage {stage['name']!r} uses patch {index} "
                            "as a reference, which the plan does not have")
        if index >= len(tones):
            raise ToolError(f"the plan's tones for the stage "
                            f"{stage['name']!r} do not cover patch {index}")

    warnings: list[str] = []
    reasons: list[str] = []

    # --- the crop ------------------------------------------------------------
    crop_source = "given"
    method = "given on the command line"
    if crop is None:
        crop, panel_info = find_panel(rows, width, height)
        crop_source = "auto"
        method = panel_info["method"]
        warnings.append("the crop was found automatically — CHECK IT against "
                        "the photograph; a crop a few pixels off is enough to "
                        "move the patch interiors")
    crop = (int(crop[0]), int(crop[1]), int(crop[2]), int(crop[3]))
    if crop[0] < 0 or crop[1] < 0 or crop[0] + crop[2] > width \
            or crop[1] + crop[3] > height:
        raise ToolError(f"the crop {crop} does not fit the {width}x{height} "
                        "picture")

    # --- which way round -----------------------------------------------------
    candidates = []
    for rotation in (0, 1, 2, 3):
        points = []
        for index in reference:
            grey = sample_patch(rows, width, height, patches[index], crop,
                                rotation, panel_width, panel_height)
            points.append((float(tones[index]), grey))
        points.sort()
        greys = [grey for _, grey in points]
        inversions = count_inversions(greys)
        rms = calibration_rms(points)
        key = (inversions, rms if rms is not None else float("inf"), rotation)
        candidates.append((key, rotation, points, inversions, rms))
    candidates.sort(key=lambda candidate: candidate[0])
    _, rotation, reference_points, inversions, rms = candidates[0]

    if inversions:
        reasons.append(f"the reference ladder is not monotonic ({inversions} "
                       "inversions): the device was probably held the wrong "
                       "way round, or the crop is wrong")
    if rms is not None and rms > MAX_CALIBRATION_RMS:
        reasons.append(f"the calibration's RMS is {rms:.2f} grey levels "
                       f"(> {MAX_CALIBRATION_RMS}): the light was uneven, or "
                       "the photograph is blurred")
    elif rms is None:
        warnings.append("there are too few reference patches to check the "
                        "calibration's own quality")

    # The aspect of the crop is a cheap check that the rotation is right.
    expected = (panel_width, panel_height)
    if rotation in (1, 3):
        expected = (panel_height, panel_width)
    aspect = crop[2] / crop[3]
    wanted = expected[0] / expected[1]
    if abs(aspect - wanted) / wanted > 0.05:
        warnings.append(f"the crop is {crop[2]}x{crop[3]} but the panel in "
                        f"this rotation should be about {expected[0]}x"
                        f"{expected[1]} — the crop or the rotation is off")

    # --- the measured patches ------------------------------------------------
    curve = Curve(reference_points)
    results = []
    for measurement in measurements:
        index = int(measurement["patch"])
        old = float(measurement["old"])
        target = float(measurement["target"])
        patch = patches.get(index)
        if patch is None:
            raise ToolError(f"the stage measures patch {index}, which the plan "
                            "does not have")
        grey = sample_patch(rows, width, height, patch, crop, rotation,
                            panel_width, panel_height)
        tone = curve.inverse(grey)
        distance = abs(old - target)
        if distance == 0:
            residue = None
        else:
            residue = (tone - target) / (old - target)
        included = distance >= MIN_DISTANCE
        # What the **model** expects the glass to show here, and what the
        # board's own table pushes this pair for. The plan carries both
        # (`E-307`); an older plan carries neither, and then there is
        # nothing to compare.
        predicted = measurement.get("predicted_tone")
        predicted = None if predicted is None else float(predicted)
        pulses = measurement.get("drive_pulses")
        results.append({
            "patch": index,
            "role": patch.get("role", "?"),
            "old": old,
            "target": target,
            "distance": distance,
            "grey": round(grey, 3),
            "tone": round(tone, 4),
            "residue": None if residue is None else round(residue, 5),
            "included": included,
            "drive_pulses": pulses,
            "predicted_tone": None if predicted is None else round(predicted, 4),
            "predicted_residue": None
            if predicted is None or residue is None
            else round((predicted - target) / (old - target), 5),
            "difference": None
            if predicted is None
            else round(tone - predicted, 4),
        })
        if residue is not None and not (RESIDUE_MIN <= residue <= RESIDUE_MAX):
            reasons.append(f"patch {index}: the residue {residue:.3f} is "
                           "outside [-0.2, 1.2] — the photograph is probably "
                           "not of this stage, or the crop is wrong")

    included = [item for item in results if item["included"]
                and item["residue"] is not None]
    excluded = [item for item in results if not item["included"]]
    if not included:
        reasons.append("no measured patch carries enough signal (every "
                       "change is smaller than "
                       f"{MIN_DISTANCE} levels) — there is no residue to "
                       "read")
    residues = [item["residue"] for item in included]
    mean_residue = sum(residues) / len(residues) if residues else None
    if mean_residue is not None and mean_residue > 0.6:
        warnings.append(f"the panel barely moved (the mean residue is "
                        f"{mean_residue:.2f}) — that is what a photograph of "
                        "the wrong stage, or one taken before the drive, "
                        "looks like; check which photograph this is")
    # --- the model's own prediction ------------------------------------------
    #
    # The photograph is not only a **source** for the simulator's numbers — it
    # is a **test** of them. The plan carries what the model expects each
    # patch to show (`E-307`), and the two are compared here: the tolerance is
    # the photograph's own noise, because that is how well the photograph can
    # say anything at all.
    compared = [item for item in included if item["difference"] is not None]
    tolerance = PREDICTION_TOLERANCE_FLOOR
    if rms is not None:
        tolerance = max(tolerance, rms)
    model_agreeing = None
    model_rms = None
    if compared:
        differences = [item["difference"] for item in compared]
        model_agreeing = sum(1 for value in differences if abs(value) <= tolerance)
        model_rms = (sum(value * value for value in differences)
                     / len(differences)) ** 0.5
        if model_agreeing < len(compared):
            warnings.append(
                f"the model and the photograph disagree on "
                f"{len(compared) - model_agreeing} of {len(compared)} patches "
                f"(more than {tolerance:.2f} grey levels apart) — the residue "
                "is not the same for every pair, and the simulator's constant "
                "does not describe this panel")

    summary = {
        "measured": len(results),
        "included": len(included),
        "excluded": len(excluded),
        "mean_residue": None if mean_residue is None else round(mean_residue, 5),
        "min_residue": round(min(residues), 5) if residues else None,
        "max_residue": round(max(residues), 5) if residues else None,
        "calibration_rms_grey": None if rms is None else round(rms, 4),
        "calibration_points": len(reference_points),
        "inversions": inversions,
        "model_compared": len(compared),
        "model_agreeing": model_agreeing,
        "model_tolerance_grey": round(tolerance, 4),
        "model_rms_grey": None if model_rms is None else round(model_rms, 4),
    }

    verdict = "not-trustworthy" if reasons else "trustworthy"
    if reasons:
        warnings.append("the measurement is NOT trustworthy — see the reasons")

    result = {
        "tool": TOOL,
        "schema": SCHEMA,
        "stage": stage["name"],
        "stage_intent": stage.get("intent"),
        "stage_expect": stage.get("expect"),
        "stage_photo": stage.get("photo"),
        "photo": notes.get("photo"),
        "photo_size": notes.get("original_size"),
        "analysis_size": notes.get("analysis_size"),
        "downscale": {
            "max_size": notes.get("max_size"),
            "scale": round(notes.get("scale", 1.0), 6),
            "applied": bool(notes.get("downscaled_with_sips")),
            "tool": "sips",
        },
        "converted_with_sips": bool(notes.get("converted_with_sips")),
        "crop": {
            "x": crop[0], "y": crop[1], "w": crop[2], "h": crop[3],
            "source": crop_source,
            "method": method,
        },
        "rotation": rotation * 90,
        "panel": {"width": panel_width, "height": panel_height},
        "calibration": {
            "points": [{"tone": tone, "grey": round(grey, 3)}
                       for tone, grey in reference_points],
            "rms_grey": None if rms is None else round(rms, 4),
            "inversions": inversions,
        },
        "measurements": results,
        "summary": summary,
        "verdict": verdict,
        "reasons": reasons,
        "warnings": warnings,
    }
    return result


# --------------------------------------------------------------- the report ---


def print_report(result: dict, stream=sys.stderr) -> None:
    """Prints the human report: the table, the summary and the verdict."""
    print(f"=== {TOOL} ===", file=stream)
    print(f"stage        : {result['stage']} "
          f"(intent={result['stage_intent']}, expect={result['stage_expect']}, "
          f"photograph {result['stage_photo']})", file=stream)
    photo_size = result.get("photo_size")
    analysis_size = result.get("analysis_size")
    size_text = ""
    if photo_size and analysis_size:
        size_text = (f" ({photo_size[0]}x{photo_size[1]} -> analysed at "
                     f"{analysis_size[0]}x{analysis_size[1]})")
    print(f"photo        : {result['photo']}{size_text}", file=stream)
    downscale = result["downscale"]
    if downscale["applied"]:
        print(f"downscale    : yes, by macOS `sips` to {downscale['max_size']} "
              f"pixels (factor {downscale['scale']:.4f}); the crop was scaled "
              "with it", file=stream)
    elif downscale["max_size"]:
        print(f"downscale    : not needed (already within "
              f"{downscale['max_size']} pixels)", file=stream)
    else:
        print("downscale    : disabled (--max-size 0)", file=stream)
    if result.get("converted_with_sips"):
        print("converted    : yes, by macOS `sips` (the picture was not a PNG "
              "this tool can read)", file=stream)
    crop = result["crop"]
    print(f"crop         : x={crop['x']} y={crop['y']} w={crop['w']} "
          f"h={crop['h']} ({crop['source']}: {crop['method']})", file=stream)
    print(f"rotation     : {result['rotation']} degrees", file=stream)
    rms = result["summary"]["calibration_rms_grey"]
    rms_text = "n/a" if rms is None else f"{rms}"
    print(f"calibration  : {result['summary']['calibration_points']} reference "
          f"patches, RMS {rms_text} grey levels", file=stream)
    print("", file=stream)
    print("  patch  role       old  target  dist       grey     tone   residue",
          file=stream)
    for item in result["measurements"]:
        residue = item["residue"]
        residue_text = "n/a" if residue is None else f"{residue:8.4f}"
        if not item["included"] and residue is not None:
            residue_text += "  (excluded: too small a change)"
        print(f"  {item['patch']:5d}  {item['role']:8s} "
              f"{int(item['old']):4d}  {int(item['target']):6d}  "
              f"{int(item['distance']):4d}  {item['grey']:8.2f}  "
              f"{item['tone']:7.3f}  {residue_text}", file=stream)
    print("", file=stream)
    summary = result["summary"]
    print("--- summary ---", file=stream)
    print(f"measured            : {summary['measured']}", file=stream)
    print(f"excluded (distance < {MIN_DISTANCE}) : {summary['excluded']}",
          file=stream)
    mean = summary["mean_residue"]
    print(f"mean residue        : "
          f"{'n/a' if mean is None else f'{mean:.4f}'} "
          f"(over the {summary['included']} patches with distance >= "
          f"{MIN_DISTANCE})", file=stream)
    print(f"min / max residue   : {summary['min_residue']} / "
          f"{summary['max_residue']}", file=stream)
    print(f"calibration RMS     : {summary['calibration_rms_grey']} grey levels",
          file=stream)
    if summary["model_compared"]:
        print("", file=stream)
        print("--- the model against the photograph ---", file=stream)
        print("  patch   pulses   model   photo   difference", file=stream)
        for item in result["measurements"]:
            if item["difference"] is None:
                continue
            pulses = item["drive_pulses"]
            pulses_text = "n/a" if pulses is None else f"{int(pulses):5d}"
            print(f"  {item['patch']:5d}   {pulses_text}  "
                  f"{item['predicted_tone']:6.2f}  {item['tone']:6.2f}  "
                  f"{item['difference']:+9.2f}", file=stream)
        print(f"the model agrees with the photograph on "
              f"{summary['model_agreeing']} of {summary['model_compared']} "
              f"patches (within {summary['model_tolerance_grey']} grey levels), "
              f"the RMS of the difference is "
              f"{summary['model_rms_grey']} grey levels", file=stream)
    print("", file=stream)
    if result["verdict"] == "trustworthy":
        print("verdict             : TRUSTWORTHY", file=stream)
    else:
        print("verdict             : NOT TRUSTWORTHY", file=stream)
        for reason in result["reasons"]:
            print(f"    - {reason}", file=stream)
    for warning in result["warnings"]:
        print(f"note                : {warning}", file=stream)


# ------------------------------------------------------------- the self-test ---


class Lcg:
    """A tiny deterministic generator — the test must not depend on `random`."""

    def __init__(self, seed: int):
        self.state = seed & 0xFFFFFFFF

    def next_unit(self) -> float:
        """A number in [-1, 1)."""
        self.state = (1664525 * self.state + 1013904223) & 0xFFFFFFFF
        return (self.state >> 8) / 8388608.0 - 1.0


def synthetic_plan(residue: float | None = None) -> dict:
    """The plan the self-test draws: the same geometry as the real pattern.

    `residue` is the residue the **model** predicts for the measured patches
    — the prediction the photograph is checked against. `None` leaves it out,
    and then the tool has nothing to compare the measurement with.
    """
    patches = []
    index = 0
    for row in range(4):
        for column in range(4):
            patches.append({"index": index, "role": "clean",
                            "x": 5 + 150 * column, "y": 5 + 100 * row,
                            "w": 140, "h": 95})
            index += 1
    for row in range(4):
        for column in range(4):
            patches.append({"index": index, "role": "residual",
                            "x": 20 + 140 * column, "y": 420 + 90 * row,
                            "w": 100, "h": 70})
            index += 1
    tones = list(range(16)) + list(range(16))
    measure = []
    for step in range(16):
        old = 15 - step
        target = step
        entry = {"patch": 16 + step, "old": old, "target": target}
        if residue is not None:
            entry["predicted_tone"] = target + (old - target) * residue
            entry["drive_pulses"] = 21 - abs(15 - 2 * step)
        measure.append(entry)
    return {
        "schema": "texet.calibration-plan/1",
        "panel": {"width": 600, "height": 800},
        "patches": patches,
        "stages": [
            {
                "name": "base", "intent": "quality", "expect": "full",
                "photo": None, "tones": tones,
                "reference": list(range(32)), "measure": [],
            },
            {
                "name": "differential", "intent": "fast", "expect": "partial",
                "photo": "C", "tones": tones,
                "reference": list(range(16)), "measure": measure,
            },
        ],
    }


def tone_to_grey(tone: float) -> float:
    """The synthetic panel's tone -> grey curve.

    It is deliberately **not** linear: a linear calibration would read a
    wrong tone off it. It rises with the tone (tone 0 is black) and it is
    curved, so the piecewise-linear map has something to interpolate.
    """
    return 14.0 + 236.0 * (max(0.0, min(15.0, tone)) / 15.0) ** 1.35


def render_synthetic_photo(plan: dict, stage: dict, residue: float,
                           path: Path) -> None:
    """Writes a photograph of the glass with a known residue in it."""
    panel_width = plan["panel"]["width"]
    panel_height = plan["panel"]["height"]
    photo_width = panel_width + 300
    photo_height = panel_height + 400
    origin_x = 150
    origin_y = 200

    picture = bytearray([26] * (photo_width * photo_height))

    # The panel's background is white, like the real pattern's.
    background = int(round(tone_to_grey(15)))
    for y in range(panel_height):
        start = (origin_y + y) * photo_width + origin_x
        picture[start:start + panel_width] = bytes([background]) * panel_width

    tones = stage["tones"]
    for patch in plan["patches"]:
        index = patch["index"]
        if index >= 16:
            # A measured patch: the glass kept a fraction of the old tone.
            step = index - 16
            old = 15 - step
            target = step
            tone = target + residue * (old - target)
        else:
            tone = float(tones[index])
        grey = int(round(tone_to_grey(tone)))
        for y in range(patch["y"], patch["y"] + patch["h"]):
            start = (origin_y + y) * photo_width + origin_x + patch["x"]
            picture[start:start + patch["w"]] = bytes([grey]) * patch["w"]

    # A little deterministic noise, so the test does not read a perfect
    # picture and get away with it.
    generator = Lcg(20261111)
    for index in range(len(picture)):
        picture[index] = max(0, min(255, picture[index]
                                    + int(generator.next_unit() * 0.5 + 0.5)))

    write_png(path, photo_width, photo_height, bytes(picture))


def write_png(path: Path, width: int, height: int, pixels: bytes) -> None:
    """Writes a greyscale 8-bit PNG, using a different filter on every row.

    The filters are all five, so the decoder in this script is exercised by
    the test that is supposed to check it.
    """
    stride = width
    raw = bytearray()
    previous = bytes(stride)
    for y in range(height):
        line = pixels[y * stride:(y + 1) * stride]
        filter_type = y % 5
        reconstructed = bytearray(stride)
        encoded = bytearray(stride)
        for index in range(stride):
            left = reconstructed[index - 1] if index >= 1 else 0
            above = previous[index]
            upper_left = previous[index - 1] if index >= 1 else 0
            if filter_type == 0:
                predictor = 0
            elif filter_type == 1:
                predictor = left
            elif filter_type == 2:
                predictor = above
            elif filter_type == 3:
                predictor = (left + above) >> 1
            else:
                estimate = left + above - upper_left
                distance_left = abs(estimate - left)
                distance_above = abs(estimate - above)
                distance_upper = abs(estimate - upper_left)
                if distance_left <= distance_above and distance_left <= distance_upper:
                    predictor = left
                elif distance_above <= distance_upper:
                    predictor = above
                else:
                    predictor = upper_left
            encoded[index] = (line[index] - predictor) & 0xFF
            reconstructed[index] = line[index]
        raw.append(filter_type)
        raw += encoded
        previous = line

    def chunk(kind: bytes, payload: bytes) -> bytes:
        body = kind + payload
        return (struct.pack(">I", len(payload)) + body
                + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF))

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    path.write_bytes(png)


def self_test() -> int:
    """Runs the whole pipeline on a synthetic photograph with a known residue."""
    residue = 0.12
    print(f"{TOOL}: self-test — a synthetic photograph with a known residue "
          f"of {residue}", file=sys.stderr)
    failures: list[str] = []

    with tempfile.TemporaryDirectory(prefix="residue-self-test-") as temporary:
        workdir = Path(temporary)
        plan = synthetic_plan(residue)
        stage = find_stage(plan, "differential")
        photo = workdir / "glass.png"
        render_synthetic_photo(plan, stage, residue, photo)
        print(f"  wrote the synthetic photograph: {photo} "
              f"({photo.stat().st_size} bytes)", file=sys.stderr)

        # --- the PNG decoder, on the file the test just wrote ---------------
        data = photo.read_bytes()
        width, height, channels, rows = decode_png(data)
        if (width, height, channels) != (900, 1200, 1):
            failures.append(f"the decoder read {width}x{height}x{channels}, "
                            "expected 900x1200x1")
        else:
            print("  the PNG decoder read the picture back: 900x1200 grey",
                  file=sys.stderr)
        luma = luma_rows(rows, channels)

        # --- the whole pipeline ---------------------------------------------
        notes = {"photo": str(photo), "original_size": [width, height],
                 "analysis_size": [width, height], "scale": 1.0,
                 "converted_with_sips": False, "downscaled_with_sips": False,
                 "max_size": DEFAULT_MAX_SIZE}
        result = analyse(luma, width, height, plan, stage, None, notes)
        print_report(result)

        mean = result["summary"]["mean_residue"]
        if mean is None:
            failures.append("no residue was recovered at all")
        elif abs(mean - residue) > 0.02:
            failures.append(f"the recovered mean residue {mean} is further "
                            f"than 0.02 from the injected {residue}")
        else:
            print(f"  the recovered mean residue is {mean:.4f} "
                  f"(injected {residue})", file=sys.stderr)

        if result["verdict"] != "trustworthy":
            failures.append("the verdict is not 'trustworthy': "
                            + "; ".join(result["reasons"]))
        else:
            print("  the verdict is 'trustworthy'", file=sys.stderr)

        if result["rotation"] != 0:
            failures.append(f"the rotation came out as {result['rotation']} "
                            "degrees, expected 0")
        else:
            print("  the rotation came out as 0 degrees", file=sys.stderr)

        crop = result["crop"]
        if crop["source"] != "auto":
            failures.append("the crop was not found automatically")
        else:
            print(f"  the screen was found automatically at x={crop['x']} "
                  f"y={crop['y']} w={crop['w']} h={crop['h']}", file=sys.stderr)

        # --- the model against the photograph --------------------------------
        #
        # The plan carries the model's prediction, and the photograph carries
        # the measurement. They must agree — that is what makes the photograph
        # a **test** of the model and not only a source for it.
        compared = result["summary"]["model_compared"]
        agreeing = result["summary"]["model_agreeing"]
        if compared == 0:
            failures.append("the model was never compared with the photograph")
        elif agreeing != compared:
            failures.append(f"the model agrees with the photograph on "
                            f"{agreeing} of {compared} patches — it should "
                            f"agree on all of them, the photograph was drawn "
                            f"with the model's own prediction")
        else:
            print(f"  the model agrees with the photograph on {agreeing} of "
                  f"{compared} patches (the RMS of the difference is "
                  f"{result['summary']['model_rms_grey']} grey levels)",
                  file=sys.stderr)

        # --- the sips path, when the machine has it ------------------------
        if sips_available():
            small = workdir / "small.png"
            run_sips(["-Z", "800", str(photo), "--out", str(small)],
                     "downscaling the synthetic photograph")
            small_data = small.read_bytes()
            small_width, small_height, small_channels, small_rows = \
                decode_png(small_data)
            if max(small_width, small_height) != 800:
                failures.append(f"`sips` did not downscale the picture "
                                f"({small_width}x{small_height})")
            else:
                print(f"  `sips` downscaled the picture to "
                      f"{small_width}x{small_height} and it still decodes",
                      file=sys.stderr)
        else:
            print("  `sips` is not on PATH — the sips path was not exercised",
                  file=sys.stderr)

    if failures:
        print(f"{TOOL}: self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"  - {failure}", file=sys.stderr)
        return 1
    print(f"{TOOL}: self-test passed", file=sys.stderr)
    return 0


# ------------------------------------------------------------------- the CLI ---


def parse_crop(text: str) -> tuple[int, int, int, int]:
    """--crop X,Y,W,H"""
    parts = text.replace(" ", "").split(",")
    if len(parts) != 4:
        raise argparse.ArgumentTypeError("--crop wants X,Y,W,H")
    try:
        x, y, width, height = (int(part) for part in parts)
    except ValueError:
        raise argparse.ArgumentTypeError(
            "--crop wants four integers: X,Y,W,H") from None
    if width <= 0 or height <= 0:
        raise argparse.ArgumentTypeError("--crop: W and H must be positive")
    return (x, y, width, height)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog=TOOL,
        description="Read the residual image (ghosting) out of a photograph "
                    "of the teXet TB-176FL's E-Ink glass.",
        epilog=(
            "examples:\n"
            "  cargo run -p calibration-plan --quiet > /tmp/plan.json\n"
            "  scripts/residue-from-photo.py --plan /tmp/plan.json \\\n"
            "      --stage differential --photo /tmp/glass.jpg\n"
            "  scripts/residue-from-photo.py --plan /tmp/plan.json \\\n"
            "      --stage differential --photo /tmp/glass.jpg \\\n"
            "      --crop 1210,470,2240,2980 --out /tmp/residue.json\n"
            "  scripts/residue-from-photo.py --self-test\n"
            "\n"
            "the human report goes to stderr; stdout carries the JSON result\n"
            "\n"
            "exit codes: 0 = measured, 1 = the photograph could not be read, "
            "2 = usage error\n"
        ),
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )
    parser.add_argument("--plan", help="the calibration plan JSON "
                                        "(cargo run -p calibration-plan)")
    parser.add_argument("--stage", default=None,
                        help="the stage the photograph was taken in "
                             "(default: the plan's last stage)")
    parser.add_argument("--photo", help="the photograph of the glass")
    parser.add_argument("--crop", type=parse_crop, default=None,
                        metavar="X,Y,W,H",
                        help="the screen's rectangle in the photograph, in "
                             "photograph pixels (default: found automatically)")
    parser.add_argument("--max-size", type=int, default=DEFAULT_MAX_SIZE,
                        help="downscale the photograph so its longest side is "
                             f"at most this many pixels (default: "
                             f"{DEFAULT_MAX_SIZE}; 0 disables)")
    parser.add_argument("--out", default=None,
                        help="also write the JSON result to this file")
    parser.add_argument("--self-test", action="store_true",
                        help="run the built-in synthetic test and exit")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if not args.plan:
        parser.error("--plan is required")
    if not args.photo:
        parser.error("--photo is required (or use --self-test)")
    if args.max_size < 0:
        parser.error("--max-size cannot be negative")

    plan_path = Path(args.plan).expanduser()
    photo_path = Path(args.photo).expanduser()

    try:
        plan = load_plan(plan_path)
        stage = find_stage(plan, args.stage)
        with tempfile.TemporaryDirectory(prefix="residue-from-photo-") as tmp:
            workdir = Path(tmp)
            rows, width, height, notes = prepare_photo(photo_path, workdir,
                                                        args.max_size)
            crop = args.crop
            if crop is not None:
                # The crop is given in the original photograph's pixels.
                scale_x = width / notes["original_size"][0]
                scale_y = height / notes["original_size"][1]
                crop = (int(round(crop[0] * scale_x)),
                        int(round(crop[1] * scale_y)),
                        max(1, int(round(crop[2] * scale_x))),
                        max(1, int(round(crop[3] * scale_y))))
            result = analyse(rows, width, height, plan, stage, crop, notes)
    except ToolError as exc:
        print(f"{TOOL}: {exc}", file=sys.stderr)
        return EXIT_ERROR
    except (OSError, ValueError, KeyError, IndexError) as exc:
        print(f"{TOOL}: the photograph could not be read: {exc!r}",
              file=sys.stderr)
        return EXIT_ERROR

    print_report(result)
    text = json.dumps(result, indent=2)
    print(text)
    if args.out:
        try:
            out_path = Path(args.out).expanduser()
            out_path.parent.mkdir(parents=True, exist_ok=True)
            out_path.write_text(text + "\n", encoding="utf-8")
        except OSError as exc:
            print(f"{TOOL}: cannot write {args.out}: {exc}", file=sys.stderr)
            return EXIT_ERROR
        print(f"{TOOL}: the JSON result was written to {args.out}",
              file=sys.stderr)
    return EXIT_OK


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
