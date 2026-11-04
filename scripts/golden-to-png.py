#!/usr/bin/env python3
"""Turns the golden frames into PNGs, so a human can look at them.

The corpus itself is PGM — the format the panel's frames are in, and the
one the companion displays. PNG is only for looking at.

    python3 scripts/golden-to-png.py tests/golden/*.pgm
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


def write_png(path: Path, width: int, height: int, pixels: bytes) -> None:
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
    path.write_bytes(png)


def main() -> int:
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    for argument in sys.argv[1:]:
        source = Path(argument)
        width, height, pixels = read_pgm(source)
        target = source.with_suffix(".png")
        write_png(target, width, height, pixels)
        print(f"{target}  {width}x{height}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
