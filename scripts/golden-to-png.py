#!/usr/bin/env python3
"""Turns the golden frames into PNGs, so a human can look at them.

The corpus itself is PGM — the format the panel's frames are in, and the
one the companion displays. PNG is only for looking at.

    python3 scripts/golden-to-png.py tests/golden/*.pgm
    python3 scripts/golden-to-png.py tests/golden

The PNGs are **committed**, so a person who looks at one is looking at the
frame the tests compare against — and not at a picture left over from an
older run. That only holds if the pictures cannot go stale, so the script
can also be asked whether they are:

    python3 scripts/golden-to-png.py --check tests/golden

It then writes nothing, compares every picture with the one its frame
would produce, names the ones that differ (or are missing), and exits
non-zero. That is the gate's stage: a picture that does not match its
frame fails the build instead of quietly misleading the next reader.
"""

import struct
import sys
import zlib
from pathlib import Path


def read_pgm(path: Path) -> tuple[int, int, bytes]:
    data = path.read_bytes()
    fields: list[bytes] = []
    index = 0
    while len(fields) < 4:
        while data[index : index + 1].isspace():
            index += 1
        if data[index : index + 1] == b"#":
            while data[index : index + 1] != b"\n":
                index += 1
            continue
        end = index
        while not data[end : end + 1].isspace():
            end += 1
        fields.append(data[index:end])
        index = end
    index += 1
    width = int(fields[1])
    height = int(fields[2])
    return width, height, data[index : index + width * height]


def build_png(width: int, height: int, pixels: bytes) -> bytes:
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

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(raw, 9))
    png += chunk(b"IEND", b"")
    return png


def write_png(path: Path, width: int, height: int, pixels: bytes) -> None:
    path.write_bytes(build_png(width, height, pixels))


def sources(arguments: list[str]) -> list[Path]:
    """The frames to work on: the files named, and the frames inside the
    directories named."""
    found: list[Path] = []
    for argument in arguments:
        path = Path(argument)
        if path.is_dir():
            found.extend(sorted(path.glob("*.pgm")))
        else:
            found.append(path)
    return found


def main() -> int:
    arguments = sys.argv[1:]
    check = False
    if arguments and arguments[0] == "--check":
        check = True
        arguments = arguments[1:]
    if not arguments:
        print(__doc__)
        return 2

    stale: list[Path] = []
    for source in sources(arguments):
        width, height, pixels = read_pgm(source)
        target = source.with_suffix(".png")
        if check:
            if not target.exists() or target.read_bytes() != build_png(
                width, height, pixels
            ):
                stale.append(target)
                print(f"stale: {target} does not match {source}")
        else:
            write_png(target, width, height, pixels)
            print(f"{target}  {width}x{height}")

    if stale:
        print(
            f"{len(stale)} picture(s) do not match their frame; "
            "run: python3 scripts/golden-to-png.py <the frames>"
        )
        return 1
    if check:
        print("every picture matches its frame")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
