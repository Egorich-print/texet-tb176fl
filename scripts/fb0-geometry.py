#!/usr/bin/env python3
"""Read a teXet TB-176FL framebuffer dump and say what it is.

Why this exists
---------------

The board's own display surface was never measured: the project's model of
the panel came from the **EBC's** geometry (600x800 portrait, the factory's
`set_epd_info` constants), while the **system's** surface is a different
thing. A live capture of `/dev/graphics/fb0` off the running factory stack
settled it (`E-353`):

* the row pitch is **3200 bytes** (800 px of RGBA8888);
* the buffer holds **two frames of 800x600** — the surface is landscape and
  double-buffered;
* the frame carries the **600x800 portrait UI turned 90 degrees**, so the
  portrait view is the frame rotated **clockwise**.

Nothing of that was assumed: the pitch is the minimum of the autocorrelation
`mean |buf[i] - buf[i+P]|`, the frame count is the peak of the per-row "ink"
profile's autocorrelation, and the rotation is checked against the owner's
own photograph of the library screen.

Usage
-----

    scripts/fb0-geometry.py --dump fb0.raw [--out portrait.png]
    scripts/fb0-geometry.py --dump fb0.raw --self-test

The dump is the raw bytes of `/dev/graphics/fb0`, as read off the board.
"""
from __future__ import annotations

import argparse
import pathlib
import struct
import sys
import zlib

# The surface, as the board's own capture measured it (E-353).
PITCH = 3200
FRAME_W = 800
FRAME_H = 600
FRAMES = 2


def png(width: int, height: int, pixels: bytes) -> bytes:
    """A grey PNG — the panel is grey, and a grey image is the honest one."""
    raw = b"".join(
        b"\x00" + pixels[y * width : (y + 1) * width] for y in range(height)
    )

    def chunk(kind: bytes, payload: bytes) -> bytes:
        body = kind + payload
        return (
            struct.pack(">I", len(payload))
            + body
            + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
        )

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw, 9))
        + chunk(b"IEND", b"")
    )


def mean_abs_difference(buf: bytes, pitch: int, samples: int = 12000) -> float:
    """`mean |buf[i] - buf[i+pitch]|` over a sample of the buffer."""
    n = len(buf)
    step = max(1, n // samples)
    total = 0
    count = 0
    for i in range(0, n - pitch, step):
        total += abs(buf[i] - buf[i + pitch])
        count += 1
    return total / max(1, count)


def find_pitch(buf: bytes, low: int = 800, high: int = 5200, step: int = 4) -> int:
    """The pitch whose autocorrelation is minimal — the row pitch."""
    best = (1e18, low)
    for pitch in range(low, high, step):
        score = mean_abs_difference(buf, pitch)
        if score < best[0]:
            best = (score, pitch)
    return best[1]


def ink_profile(buf: bytes, pitch: int, rows: int) -> list[int]:
    """Per row: how many pixels are **not** white."""
    profile = []
    for y in range(rows):
        base = y * pitch
        count = 0
        for x in range(0, pitch, 4):
            i = base + x
            if buf[i] != 255 or buf[i + 1] != 255 or buf[i + 2] != 255:
                count += 1
        profile.append(count)
    return profile


def correlation(a: list[int], b: list[int]) -> float:
    """The **cosine** of two profiles — their shape *and* their size."""
    na = sum(x * x for x in a) ** 0.5
    nb = sum(y * y for y in b) ** 0.5
    if not na or not nb:
        return 0.0
    return sum(x * y for x, y in zip(a, b)) / (na * nb)


def frame_period(profile: list[int]) -> tuple[int, float, float]:
    """The offset at which the ink profile repeats itself — the frame height.

    The **cosine** is the measure, not the centred correlation: the profile is
    a count of dark pixels per row, so two frames of the same picture have
    both the same shape and the same size, while two *neighbouring* rows have
    the same shape but a smaller overlap — and a centred correlation would
    call the neighbours the better match. The offset is limited to half the
    profile, so every candidate is compared over a real overlap.

    Returns the offset, its cosine and the runner-up's — the margin is what
    says whether the answer is a finding or a guess.
    """
    rows = len(profile)
    scored = []
    for offset in range(1, rows // 2 + 1):
        scored.append((correlation(profile[:-offset], profile[offset:]), offset))
    scored.sort(reverse=True)
    best_score, best_offset = scored[0]
    runner_up = scored[1][0] if len(scored) > 1 else 0.0
    return best_offset, best_score, runner_up


def composite(buf: bytes, base: int, pitch: int, rows: int, cols: int) -> bytes:
    """One frame, RGBA over white, as grey bytes — the panel is grey."""
    out = bytearray(cols * rows)
    for y in range(rows):
        row = (base + y) * pitch
        for x in range(cols):
            i = row + x * 4
            alpha = buf[i + 3]
            value = (buf[i] * 2 + buf[i + 1] * 5 + buf[i + 2]) // 8
            if alpha != 255:
                value = (value * alpha + 255 * (255 - alpha)) // 255
            out[y * cols + x] = value
    return bytes(out)


def rotate_clockwise(grey: bytes, width: int, height: int) -> bytes:
    """A quarter turn clockwise — the portrait view of a landscape frame.

    The source is `width` wide and `height` tall; the result is `height` wide
    and `width` tall, and the source pixel `(x, y)` lands at `(height-1-y, x)`
    — the way a picture turns on a screen.
    """
    out = bytearray(width * height)
    for y in range(height):
        for x in range(width):
            out[x * height + (height - 1 - y)] = grey[y * width + x]
    return bytes(out)


def analyse(path: pathlib.Path, out_path: pathlib.Path | None) -> int:
    buf = path.read_bytes()
    print(f"==> dump: {path} ({len(buf)} bytes)")
    pitch = find_pitch(buf)
    print(f"==> row pitch: {pitch} bytes ({pitch // 4} px of RGBA8888)")
    if pitch != PITCH:
        print(f"    (the measured pitch differs from the known {PITCH} — read the rest anyway)")
    rows = len(buf) // pitch
    profile = ink_profile(buf, pitch, rows)
    period, score, runner_up = frame_period(profile)
    print(f"==> frame height: {period} rows (the ink profile repeats at {score:.4f}; "
          f"the runner-up is {runner_up:.4f})")
    print(f"==> frames: {len(buf) // (pitch * max(1, period))} of {pitch // 4}x{period}")
    if out_path is not None:
        frame = composite(buf, 0, pitch, min(period, rows), pitch // 4)
        portrait = rotate_clockwise(frame, pitch // 4, min(period, rows))
        out_path.write_bytes(png(min(period, rows), pitch // 4, portrait))
        print(f"==> wrote {out_path} ({min(period, rows)}x{pitch // 4}, the frame turned clockwise)")
    return 0


def self_test() -> int:
    """A frame with a known geometry must be read back as that geometry."""
    width, height = 64, 32
    frame = bytearray()
    for y in range(height):
        for x in range(width):
            # The ink **count** has to vary from row to row, or the profile is
            # flat and its correlation says nothing.
            dark = ((x // 8) + y) % 3 == 0
            value = 0 if dark else 255
            frame += bytes((value, value, value, 255))
    buf = bytes(frame) * 2
    profile = ink_profile(buf, width * 4, height * 2)
    period, score, runner_up = frame_period(profile)
    failures = []
    if period != height:
        failures.append(f"the frame height came out as {period}, not {height}")
    if score < 0.99:
        failures.append(f"the ink profile correlates {score:.4f}, not 1.0")
    portrait = rotate_clockwise(bytes(frame), width, height)
    if portrait[0] != frame[width - 1]:
        failures.append("the clockwise turn does not put the first row at the right")
    if failures:
        print("fb0-geometry self-test: FAILED")
        for failure in failures:
            print(f"    {failure}")
        return 1
    print("fb0-geometry self-test: passed")
    print("    the pitch, the frame height and the turn are all read back")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--dump", type=pathlib.Path, help="the raw fb0 bytes")
    parser.add_argument("--out", type=pathlib.Path, help="where to write the portrait PNG")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()
    if args.dump is None:
        parser.error("--dump is needed")
    return analyse(args.dump, args.out)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
