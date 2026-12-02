#!/usr/bin/env python3
"""A deterministic grey PNG, shared by the card's fixture generators.

The card's books each carry a cover; both are the same little picture. Its
deflate stream is **stored** — no compressor, so no zlib version can move a
byte — and every field is written out here rather than by a library.
"""

from __future__ import annotations

import zlib

COVER_WIDTH = 90
COVER_HEIGHT = 120


def cover_pixels() -> bytes:
    """A recognisable cover: a dark frame around a striped panel."""
    rows = bytearray()
    for y in range(COVER_HEIGHT):
        rows.append(0)  # filter: none
        for x in range(COVER_WIDTH):
            border = x < 8 or y < 8 or x >= COVER_WIDTH - 8 or y >= COVER_HEIGHT - 8
            if border:
                rows.append(0x1C)
            else:
                band = ((x + y) // 12) % 2 == 0
                rows.append(0xE0 if band else 0x9A)
    return bytes(rows)


def zlib_stored(data: bytes) -> bytes:
    """A zlib stream of stored blocks: no compressor, no version to differ."""
    out = bytearray(b"\x78\x01")
    offset = 0
    while True:
        chunk = data[offset : offset + 65535]
        offset += len(chunk)
        final = offset >= len(data)
        out.append(0x01 if final else 0x00)
        out += len(chunk).to_bytes(2, "little")
        out += ((~len(chunk)) & 0xFFFF).to_bytes(2, "little")
        out += chunk
        if final:
            break
    out += zlib.adler32(data).to_bytes(4, "big")
    return bytes(out)


def chunk(kind: bytes, body: bytes) -> bytes:
    return (
        len(body).to_bytes(4, "big")
        + kind
        + body
        + zlib.crc32(kind + body).to_bytes(4, "big")
    )


def png() -> bytes:
    """The cover as an 8-bit grey PNG."""
    header = (
        COVER_WIDTH.to_bytes(4, "big")
        + COVER_HEIGHT.to_bytes(4, "big")
        + bytes([8, 0, 0, 0, 0])  # 8-bit grey, deflate, no filter, no interlace
    )
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib_stored(cover_pixels()))
        + chunk(b"IEND", b"")
    )
