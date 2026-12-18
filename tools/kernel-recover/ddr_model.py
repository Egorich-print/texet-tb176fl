#!/usr/bin/env python3
"""Offline Stage 2: 4-bpp address hypotheses, not a DSP or optical emulator."""
from dataclasses import dataclass, replace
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
PHASE_BYTES, PAGE_BYTES = 64, 4096


@dataclass(frozen=True)
class Slot:
    base: int
    nibbles: bytes

    def __post_init__(self):
        if len(self.nibbles) != 2 * SLOT:
            raise ValueError('expected one unpacked image slot')

    def fetch(self, addr, shift, count=1):
        start = 2 * (addr - self.base) + shift // 4
        before = min(count, max(0, -start))
        data = bytes([MISS]) * before + self.nibbles[max(0, start):max(0, start + count)]
        return data.ljust(count, bytes([MISS]))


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

    def surface(self, slot):
        """Write fetched nibbles to portrait-normalized axes, without cropping."""
        w, h = sorted(self.axes)
        outer, inner, inner_x = self.memory
        screen = bytearray(w * h)
        for row in range(outer):
            addr, shift = self.address(row, 0, slot.base)
            stripe = slot.fetch(addr, shift, inner)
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
    return prev, Slot(cur, unpack(data))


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


def pair_checks(oem, linear, base24, base28, width, crop):
    # firmware/drivers/src/lib.rs:597: the OEM pair assigns history to 0x24
    # and pending/current to 0x28. This is a CPU write, not a DSP observation.
    raw = [bytearray([fill]) * SLOT for fill in (0x65, 0xA9)]
    for offset, p, c in ((0, 0x00, 0xF0), (1, 0xFF, 0xF0),
                         (399, 0xB4, 0xE2), (400, 0x2D, 0xB7), (447, 0xC8, 0x53),
                         (448, 0x31, 0xD6), (SLOT - 448, 0xE2, 0x47),
                         (SLOT - 1, 0x96, 0xAF)):
        raw[0][offset], raw[1][offset] = p, c
    registers = (base24, base28)
    slots = {base: Slot(base, unpack(data)) for base, data in zip(registers, raw)}

    def read_pair(layout, bases=registers, memory=slots):
        return tuple(layout.surface(memory[base]) for base in bases)

    def sample(pair, x, y):
        return tuple(image[y * width + x] for image in pair)

    pair = read_pair(oem)
    swapped = read_pair(oem, registers[::-1])
    assert swapped == pair[::-1]
    points = [(599, y) for y in (0, 1, 2, 3, 799, 800, 895)] + [(598, 0), (0, 0), (0, 895)]
    expected = [(0, 0), (0, 15), (15, 0), (15, 15), (11, 14), (13, 7), (12, 5),
                (1, 6), (2, 7), (9, 10)]
    assert [sample(pair, *xy) for xy in points] == expected
    assert [sample(swapped, *xy) for xy in points] == [pc[::-1] for pc in expected]
    assert sample(read_pair(replace(oem, flip_x=False)), 599, 0) == (2, 7)
    assert sample(read_pair(replace(oem, flip_y=True)), 599, 0) == (12, 5)
    assert sample(read_pair(replace(oem, flip_x=False, flip_y=True)), 599, 0) == (9, 10)
    assert sample(read_pair(linear), 0, 1) == (5, 9)  # 300 B step, not the next OEM row
    assert read_pair(replace(oem, low_is='lines', major='pixel')) == pair

    # Even though the physical slots are adjacent, an overrun of 0x24 may not
    # read 0x28. Check both edges and an overlong traversal in both planes.
    assert base28 == base24 + SLOT
    assert slots[base24].fetch(base28 - 1, 4, 3) == bytes([9, MISS, MISS])
    assert slots[base28].fetch(base28 - 1, 4, 3) == bytes([MISS, 0, 15])
    assert sample(read_pair(replace(linear, stride=448)), 0, 600) == (MISS, MISS)

    # DSP-CONSUMES-WHAT.md §§2–3: per physical line 400 active bytes, 48 extra.
    # Change either slot's remainder alone, never its active data.
    for role, base in enumerate(registers):
        tail = bytearray(raw[role])
        for start in range(ACTIVE // 2, SLOT, OEM_STRIDE):
            tail[start:start + 48] = bytes(b ^ 0xFF for b in tail[start:start + 48])
        altered = {**slots, base: Slot(base, unpack(tail))}
        changed = read_pair(oem, memory=altered)
        assert changed[1 - role] == pair[1 - role]
        assert changed[role][:crop] == pair[role][:crop]
        assert sum(a != b for a, b in zip(changed[role][crop:], pair[role][crop:])) == 57600
        for layout, expected_leak in ((linear, 51360), (replace(oem, flip_y=True), 57600)):
            a, b = read_pair(layout)[role], read_pair(layout, memory=altered)[role]
            assert sum(x != y for x, y in zip(a[:crop], b[:crop])) == expected_leak

    identical = {**slots, base28: replace(slots[base24], base=base28)}
    assert read_pair(oem, memory=identical) == read_pair(oem, registers[::-1], identical)
    print('Pair model 0x24/0x28: distinct history/current, exact active/extra and reversed samples;')
    print('either remainder-only change leaks 0 / 51360 / 57600 active samples (OEM / 300 B / y-flip).')
    print('Equal slots hide a base swap; an out-of-slot fetch stays MISS even across adjacent slots.')
    return ([sample(pair, *xy) for xy in points[:4]],
            [sample(swapped, *xy) for xy in points[:4]])


def pair_code(phase, previous, current):
    # waveform.rs:1335: 16 LE u32 words, 16 two-bit fields per word. For
    # this ordered-pair hypothesis, current selects the word, history the field.
    if not (0 <= previous < 16 and 0 <= current < 16):
        return MISS
    offset = current * 4
    word = int.from_bytes(phase[offset:offset + 4], 'little')
    return (word >> (2 * previous)) & 3


def pack_codes(phase, pairs):
    codes = [pair_code(phase, p, c) for p, c in pairs]
    return None if MISS in codes else sum(code << (2 * i) for i, code in enumerate(codes))


def stage_pages(table, aperture):
    # dspram.rs:366: copy each page to the head; leave the suffix alone.
    # drivers/src/lib.rs:633: even a full final page uses the count ending.
    if not table or len(table) % PHASE_BYTES or len(aperture) != PAGE_BYTES:
        raise ValueError('expected full phases and a 4096-byte aperture')
    for start in range(0, len(table), PAGE_BYTES):
        page = table[start:start + PAGE_BYTES]
        aperture[:len(page)] = page
        ending = 'mode-group' if len(table) - start > PAGE_BYTES else 'count'
        yield start, len(page) // PHASE_BYTES, ending


def lut_checks(pairs, swapped):
    # Phase 0 of BOARD_MODE2_TABLE (waveform_vectors.rs:9–26, slot 6, 22 C).
    phase = bytearray(PHASE_BYTES)
    phase[3], phase[60] = 0x80, 0x01  # current=0/history=15 and current=15/history=0
    assert [pair_code(phase, *pc) for pc in pairs] == [0, 1, 2, 0]
    assert pack_codes(phase, pairs) == 0x24 and pack_codes(phase, swapped) == 0x18
    assert pack_codes(phase, [(MISS, 0)]) is None and pack_codes(phase, [(0, MISS)]) is None
    assert pack_codes(bytes(PHASE_BYTES), pairs) == pack_codes(bytes(PHASE_BYTES), swapped) == 0
    # If both ordering choices are reversed (bases and the LUT axes), the
    # predictions agree. A zero LUT likewise cannot distinguish a base swap.
    transposed = b''.join(sum(pair_code(phase, c, p) << (2 * p) for p in range(16))
                          .to_bytes(4, 'little') for c in range(16))
    assert pack_codes(transposed, swapped) == 0x24

    # Synthetic 65-phase table: the final short page must replace phase 0 in
    # the aperture, not replay it, append to it, or clear the following phases.
    first = bytes(phase) + b''.join(bytes([i]) * PHASE_BYTES for i in range(1, 64))
    tail = phase.copy()
    tail[3], tail[60] = 0x40, 0x02
    aperture = bytearray([0xA5]) * PAGE_BYTES
    pages = stage_pages(first + tail, aperture)
    assert next(pages) == (0, 64, 'mode-group') and aperture == first
    assert pack_codes(aperture[-PHASE_BYTES:], pairs) == 0x0F
    assert next(pages) == (4096, 1, 'count') and list(pages) == []
    assert aperture[:PHASE_BYTES] == tail and aperture[PHASE_BYTES:] == first[PHASE_BYTES:]
    assert pack_codes(aperture[:PHASE_BYTES], pairs) == 0x18
    assert list(stage_pages(first, aperture)) == [(0, 64, 'count')]
    print('Mode 2 phase 0 (22 C): P=FF00 C=F0F0 -> 0x24, swapped -> 0x18; not proof of mode 1.')
    print('A base swap plus LUT transpose aliases; a zero table hides ordering.')
    print('Synthetic staging: 64 mode-group + 1 count; final 4032 B unchanged; exact 64 ends by count.')


def main():
    print('Offline Stage 2 | 4-bpp nibble addresses, not waveforms, bus bursts or optics')
    base_prev, diag = archived('diag-payload.bin', 'diag',
        '490a90f69551fec1821cb6410e4ce4e8564dde308b1d6e91c531f0260d5da945', 0x85240654)
    _, home = archived('payload.bin', 'home',
        '7729186b2deab14d42aa25abb1799f7227ed28dbef7fc3fc3195bb5cd566b038', 0x259A2CFF)
    white = b'\xff' * SLOT
    assert crc32_vendor(white) == 0x43649559
    prev, base_cur = Slot(base_prev, unpack(white)), diag.base
    w, h = sorted((REG_2C & 0xFFFF, REG_2C >> 16))
    crop = w * ACTIVE
    expected = bytes(expected_diag(x, y) for y in range(ACTIVE) for x in range(w))
    a, b = probe(False), probe(True)
    assert len(a) == len(b) == SLOT
    changed_bytes = [i for i, (va, vb) in enumerate(zip(a, b)) if va != vb]
    assert len(changed_bytes) == 14400 and all(i % OEM_STRIDE >= 400 for i in changed_bytes)
    a, b = (Slot(base_cur, unpack(data)) for data in (a, b))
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
        surface = c.surface(diag)
        visible = surface[:crop]
        images[c] = surface
        mismatch = sum(x != y for x, y in zip(visible, expected))
        va, vb = c.surface(a), c.surface(b)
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
            assert surface[y*w+x] == (diag.nibbles[offset] if 0 <= offset < 2 * SLOT else MISS), c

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
    assert len(raw_home) == crop // 2 and oem.surface(home)[:crop] == unpack(raw_home)
    assert all(c.surface(prev) == b'\x0f' * (w * h) for c in bounded)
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
    lut_checks(*pair_checks(oem, linear, base_prev, base_cur, w, crop))
    print('SELF-TEST PASS')


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Run without -O: assertions are the offline self-test')
    main()
