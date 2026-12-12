#!/usr/bin/env python3
"""Offline Stage 2: 4-bpp address hypotheses, not a DSP or optical emulator."""
from dataclasses import dataclass
from hashlib import sha256
from itertools import product
from pathlib import Path

from validate_lut_blob import crc32_vendor

ROOT = Path(__file__).resolve().parents[2]

EVIDENCE = ROOT / 'research/device/board83-evidence'
REG_2C = 0x02580380
ACTIVE = 800
SLOT = 268800
OEM_LINES, OEM_PX, OEM_STRIDE = 600, 896, 448
Q = ((130, 180), (430, 180), (130, 610), (430, 610))  # TL, TR, BL, BR
MISS = 16  # out-of-slot, never wrap, read adjacent memory, or substitute white


@dataclass(frozen=True)
class Layout:
    low_is: str
    major: str
    stride: int
    flip_x: bool = False
    flip_y: bool = False

    @property
    def axes(self):  # logical dimensions: (lines, pixels)
        low, high = REG_2C & 0xFFFF, REG_2C >> 16
        return (low, high) if self.low_is == 'lines' else (high, low)

    @property
    def memory(self):  # advancing axis count, inner axis extent, inner is portrait x
        lines, pixels = self.axes
        outer, inner = (lines, pixels) if self.major == 'line' else (pixels, lines)
        return outer, inner, inner == min(lines, pixels)

    def address(self, outer, inner, base):
        """Storage axes to absolute byte address and low-first nibble shift."""
        return base + outer * self.stride + inner // 2, 4 * (inner & 1)

    def surface(self, unpacked, base):
        """Write fetched nibbles to portrait-normalized axes, without cropping."""
        w, h = sorted(self.axes)
        outer, inner, inner_x = self.memory
        screen = bytearray(w * h)
        for row in range(outer):
            addr, shift = self.address(row, 0, base)
            start = 2 * (addr - base) + shift // 4
            stripe = unpacked[start:start + inner].ljust(inner, bytes([MISS]))
            if inner_x:
                y = h - 1 - row if self.flip_y else row
                screen[y*w:(y+1)*w] = stripe[::-1] if self.flip_x else stripe
            else:
                x = w - 1 - row if self.flip_x else row
                screen[x::w] = stripe[::-1] if self.flip_y else stripe
        return bytes(screen)

    def __str__(self):
        return (f'low={self.low_is:6} {self.major:5}-major {self.stride} '
                f'x{"-" if self.flip_x else "+"}y{"-" if self.flip_y else "+"}')


def unpack(data):
    nibbles = bytearray(2 * len(data))
    nibbles[::2] = bytes(b & 15 for b in data)
    nibbles[1::2] = bytes(b >> 4 for b in data)
    return bytes(nibbles)


def archived(name, tag, digest, expected):
    data = (EVIDENCE / name).read_bytes()
    assert len(data) == SLOT and sha256(data).hexdigest() == digest, name
    assert crc32_vendor(data) == expected, name
    # Reconstructed Board83 console lines, captured with these exact CRCs.
    # Use the recorded pair as input; raw serial logs are not distributed.
    prev, cur = {'diag': (0x6137C748, 0x613BE148),
                 'home': (0x6137C4E8, 0x613BDEE8)}[tag]
    assert cur - prev == SLOT
    print(f'{tag}: {len(data)} B, sha256={digest}, CRC=0x{expected:08X}; '
          f'archived 0x24(prev)=0x{prev:08X}, 0x28(cur)=0x{cur:08X}')
    return unpack(data), prev, cur


def expected_diag(x, y):
    # Spec: ebc.rs:328–343, :383–406; §145. No address formula here.
    if x < 4 or x >= 596 or y < 4 or y >= 796:
        return 9
    if 40 <= x < 140 and 40 <= y < 140:
        return 15
    if 460 <= x < 560 and 660 <= y < 760:
        return 0
    if x < 300 and 450 <= y <= 750 and (y - 450) % 50 < 2:
        return 6
    return ((0, 8), (15, 3))[y >= 400][x >= 300]


def probe(tail_marker):
    # Split pattern in portrait coordinates;
    # A and B have identical active data. B changes only OEM row remainder.
    def grey(x, y):
        if y >= ACTIVE:
            phase = (y - ACTIVE) % (OEM_PX - ACTIVE)
            return 0 if tail_marker and (phase < 16 or 32 <= phase < 64) else 15
        if 242 <= x < 304 and y < 142:
            return 15
        return 0 if x < 74 or 170 <= x < 304 or 425 <= x < 570 else 15

    return bytes(grey(x, y) | (grey(x, y + 1) << 4)
                 for x in reversed(range(OEM_LINES)) for y in range(0, OEM_PX, 2))


def cuts(pixels):
    return [i for i in range(1, len(pixels)) if pixels[i] != pixels[i - 1]]


def main():
    print('Offline Stage 2 | 4-bpp nibble addresses, not waveforms, bus bursts or optics')
    diag, base_prev, base_cur = archived('diag-payload.bin', 'diag',
        '490a90f69551fec1821cb6410e4ce4e8564dde308b1d6e91c531f0260d5da945', 0x85240654)
    home, _, base_home = archived('payload.bin', 'home',
        '7729186b2deab14d42aa25abb1799f7227ed28dbef7fc3fc3195bb5cd566b038', 0x259A2CFF)
    white = b'\xff' * SLOT
    assert crc32_vendor(white) == 0x43649559
    prev = unpack(white)
    w, h = sorted((REG_2C & 0xFFFF, REG_2C >> 16))
    crop = w * ACTIVE
    expected = bytes(expected_diag(x, y) for y in range(ACTIVE) for x in range(w))
    a, b = probe(False), probe(True)
    assert len(a) == len(b) == SLOT
    changed_bytes = [i for i, (va, vb) in enumerate(zip(a, b)) if va != vb]
    assert len(changed_bytes) == 14400 and all(i % OEM_STRIDE >= 400 for i in changed_bytes)
    a, b = unpack(a), unpack(b)
    print('Producer evidence: DSP-CONSUMES-WHAT.md §§1–3: kernel 0x199D58 writes low=896/high=600;')
    print('0x199FE4 uses low value as inner extent, 0x199FF4 outer uses info+0x98 (=600, not +0xB4).')
    print('gralloc 0x1EDC steps 448 B; 600 rows, 400 B written + 48 B unwritten per row (ebc.rs:257–282).')
    print('These roles describe the CPU producer/transform; hardware register field roles are not observed.')
    print(f'Model: low-first 4 bpp; portrait axes normalized to short x/long y => {w}x{h};')
    print('x/y flips are about the full extent; visible hypothesis crops to the first 800 y rows.')
    print('Probe B vs A: same unequal bars/top notch; only pad changes, dark at y=800..815 and 832..863.')
    print('a=one full slot without alias/gap/OOB; b=OEM stride; c=OEM half roles (not DSP);')
    print('d=exact active diag (quadrants, markers, rules, border); Q samples are TL/TR/BL/BR.')
    print('candidate                         P×L      rowB  end+1 unique  a b c d  Q           diag_miss  B-A vis/tail')

    images, probes, survivors, bounded = {}, {}, [], []
    for low, major, stride, fx, fy in product(('pixels', 'lines'), ('line', 'pixel'),
                                               (448, 300), (False, True), (False, True)):
        c = Layout(low, major, stride, fx, fy)
        lines, pixels = c.axes
        outer, inner, _ = c.memory
        row_bytes = (inner + 1) // 2
        end = (outer - 1) * stride + row_bytes
        unique = (outer - 1) * min(stride, row_bytes) + row_bytes
        surface = c.surface(diag, base_cur)
        visible = surface[:crop]
        images[c] = surface
        mismatch = sum(x != y for x, y in zip(visible, expected))
        va, vb = c.surface(a, base_cur), c.surface(b, base_cur)
        probes[c] = va, vb
        diff_vis = sum(x != y for x, y in zip(va[:crop], vb[:crop]))
        diff_tail = sum(x != y for x, y in zip(va[crop:], vb[crop:]))
        checks = end == unique == SLOT and stride == row_bytes, stride == OEM_STRIDE, (
            lines, pixels) == (OEM_LINES, OEM_PX), mismatch == 0
        if checks[0]:
            bounded.append(c)
        if all(checks):
            survivors.append(c)
        corners = '/'.join(str(visible[y*w+x]) for x, y in Q)
        flags = ' '.join('+' if ok else '-' for ok in checks)
        print(f'{c} {pixels:3}x{lines:<3} {row_bytes:5} {end:6} {unique:6}  {flags}  '
              f'{corners:11} {mismatch:9}  {diff_vis:6}/{diff_tail:<6}')
        assert len(surface) == w * h and (MISS in surface) == (end > SLOT)
        for x, y in (*Q, (0, 0), (w - 1, h - 1), (12, 801)):
            mx, my = (w - 1 - x if fx else x), (h - 1 - y if fy else y)
            row, pixel = (my, mx) if c.memory[2] else (mx, my)
            addr, shift = c.address(row, pixel, base_cur)
            offset = 2 * (addr - base_cur) + shift // 4
            assert surface[y*w+x] == (diag[offset] if offset < len(diag) else MISS), c

    oem = Layout('pixels', 'line', 448, True)
    linear = Layout('lines', 'line', 300)
    assert len(images) == 32 and len(bounded) == 16
    assert survivors == [oem], survivors  # regression of producer model only
    assert oem.address(0, 0, base_cur) == (base_cur, 0)
    assert oem.address(0, 1, base_cur) == (base_cur, 4)
    assert oem.address(0, 800, base_cur) == (base_cur + 400, 0)
    assert oem.address(599, 895, base_cur) == (base_cur + SLOT - 1, 4)
    assert linear.address(1, 0, base_cur) == (base_cur + 300, 0)
    raw_home = (EVIDENCE / 'frame-gray4.bin').read_bytes()
    assert len(raw_home) == crop // 2 and oem.surface(home, base_home)[:crop] == unpack(raw_home)
    assert all(c.surface(prev, base_prev) == b'\x0f' * (w * h) for c in bounded)
    for c, surface in images.items():
        twin = Layout('lines' if c.low_is == 'pixels' else 'pixels',
                      'pixel' if c.major == 'line' else 'line', c.stride, c.flip_x, c.flip_y)
        assert c != twin and c.memory == twin.memory and surface == images[twin]

    av, bv = probes[oem]
    al, bl = probes[linear]
    assert av[:crop] == bv[:crop] and sum(x != y for x, y in zip(av, bv)) == 28800
    assert cuts(av[100::w]) == [] and cuts(bv[100::w]) == [800, 816, 832, 864]
    assert cuts(bv[300::w][:ACTIVE]) == [142]
    assert cuts(bv[70*w:71*w]) == [74, 170, 242, 425, 570]
    assert cuts(bv[400*w:401*w]) == [74, 170, 304, 425, 570]
    assert [al[y*w+300] for y in (100, 350, 600)] == [0, 15, 0]
    assert al[:crop] != bl[:crop]

    print(f'Producer (all four criteria): {len(survivors)} survivor: {survivors[0]}.')
    print('Swapping both the half roles and major axis is an exact address alias in this model;')
    print('no byte pattern separates such a pair without independent scan/axis evidence.')
    print('Home: OEM active decode is pixel-exact to archived frame-gray4.bin.')
    print('Current-only OEM: vertical bars; x cuts at y=70/400:',
          cuts(bv[70*w:71*w]), cuts(bv[400*w:401*w]))
    print('Current-only OEM B: at x=100, y cuts:', cuts(bv[100::w]),
          '(A and B identical over y=0..799; extra bands only if remainder delivered).')
    linear_y = cuts(bl[300::w][:ACTIVE])
    linear_x = cuts(bl[400*w:401*w])
    print('Current-only linear B: x=300 active y cuts (first 16 / total):', linear_y[:16], len(linear_y),
          '; y=400 x cuts:', linear_x, '; visible B-A pixels:', sum(x != y for x, y in zip(al[:crop], bl[:crop])))
    print('Previous-only (logged 0x24, all FF): uniform nibbles, no bars or B-A change.')
    print('DSP Q1/Q2: NEEDS-SILICON. CRC/diag validate bytes and the producer, not fetching,')
    print('pair semantics, clipping, or drive. Archive §145 has no visible quadrants to discriminate.')
    print('A nonuniform B-A signal inside the active field would refute a pure OEM crop/current-only')
    print('prediction; a null extraction on the glass does not distinguish clipping, previous-only,')
    print('or absent drive. Model cannot equate logical pad samples with glass or DMA bus transactions.')
    print('SELF-TEST PASS')


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Run without -O: assertions are the offline self-test')
    main()
