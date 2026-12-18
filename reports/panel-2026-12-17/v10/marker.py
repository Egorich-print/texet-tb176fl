#!/usr/bin/env python3
"""Offline panel-pair marker. Run this file with Python 3; writes nothing.

Uses the two layouts in ../../panel-2026-12-16/dsp/test_row_remainder.py
(coordinates are portrait, zero-based; crop to 600 x 800). This is an
address model, not an optical prediction: a null result does not prove OEM
stride (the LUT, slot use, clipping or absent drive can hide the marker).
The two equivalent OEM 0x2C field/major-axis interpretations remain aliased.
"""
import sys
from pathlib import Path

MASK = (range(32, 182), range(360, 410))  # stored OEM rows, not portrait y
WIDTH, ACTIVE = 600, 800
STRIDE, TAIL = 448, 48
WHITE = b'\xff' * (WIDTH * STRIDE)


def frames():
    a = bytearray(WHITE)
    for group in MASK:
        for row in group:
            end = (row + 1) * STRIDE
            a[end - TAIL:end] = bytes(TAIL)
    return bytes(a), WHITE


def main():
    if not __debug__:
        raise SystemExit('Run without -O: assertions are the self-check')
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'tools/kernel-recover'))
    import ddr_model as m

    a, b = frames()
    assert len(a) == len(b) == 268800 and b == WHITE
    for row in range(WIDTH):
        data = a[row * STRIDE:(row + 1) * STRIDE]
        assert data[:400] == b'\xff' * 400
        tone = 0 if row in range(32, 182) or row in range(360, 410) else 255
        assert data[400:] == bytes([tone]) * 48

    linear = m.Layout('lines', 'line', 300)
    oem = m.Layout('pixels', 'line', 448, flip_x=True)
    active = WIDTH * ACTIVE
    for layout in (linear, oem):
        reset, image_a, image_b = (layout.surface(m.Slot(0, m.unpack(raw)))
                                   for raw in (WHITE, a, b))
        assert reset == image_b == b'\x0f' * (600 * 896)
        # CPU slot order (0x24 history, 0x28 current): (reset, A), then (A, B).
        # Each changed coordinate is W->K in the first pair and K->W in the second.
        first = {(p, c) for p, c in zip(reset[:active], image_a[:active])}
        second = {(p, c) for p, c in zip(image_a[:active], image_b[:active])}
        if layout == oem:
            assert first == second == {(15, 15)}
            # Stored rows 32..181 / 360..409 become portrait x in reverse.
            stripe = b'\x0f' * 190 + bytes(50) + b'\x0f' * 178 + bytes(150) + b'\x0f' * 32
            assert image_a[active:] == stripe * 96
            print('448 B: 0 active changes; 19200 extra samples at y=800..895')
        else:
            assert first == {(15, 15), (15, 0)} and second == {(15, 15), (0, 15)}
            # Linear address: y, byte_x = divmod(448*row + byte_in_row, 300).
            counts = [image_a[i:i + WIDTH].count(0) for i in range(0, active, WIDTH)]
            bands = []
            for lo, hi in ((0, 400), (400, 800)):
                rows = [y for y in range(lo, hi) if counts[y]]
                bands.append((min(rows), max(rows), sum(counts[lo:hi])))
            assert bands == [(49, 271, 14400), (538, 612, 4800)]
            # Row 360's tail crosses a linear row boundary: 20 + 28 bytes.
            assert image_a[538*WIDTH + 560:540*WIDTH] == bytes(96) + b'\x0f' * 544
            print('300 B: bands y=49..271 / 538..612; 14400 / 4800 active changes')
    print('PASS: white reset and B, tail-only A; A W->K, B K->W at the same linear coordinates')


if __name__ == '__main__':
    main()
