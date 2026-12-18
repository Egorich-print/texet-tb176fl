"""Offline only: replay v18 inputs; no device access or register writes."""
from pathlib import Path
import re

log = (Path(__file__).resolve().parents[1] / 'v18/live/panel.txt').read_text()
def field(key):
    value, = re.findall(re.escape(key) + r'0x([0-9A-F]{8})', log)
    return int(value, 16)

initial = field('CLKGATE3 initial=')
late = field('late=')
selector = field('sel=')
mode = field('mode=0x00000041->')
dpll = field('DPLL_CON=')
mask = 0x01F00000
expected = (0x10564, 0x45, 0x0230F01C)
assert (dpll, mode, selector) == expected
assert selector >> 18 & 3 == 0
rate = 24000000 * (1 + (dpll >> 3 & 127)) // (1 + (dpll >> 10 & 31)) >> (dpll >> 1 & 3)
# OEM 0x192f88, 0x1977f0, 0x34854: first rate not exceeding the request.
div = next(i for i in range(1,33) if rate // i <= 500000000)
trial = (selector & ~mask) | ((div-1) << 20)
assert rate == 135000000 and trial == 0x0200F01C
assert (trial ^ selector) & ~mask == 0
print(f'v18 ACLK {rate // 4} Hz; hypothetical {rate // div} Hz; DCLK fields unchanged')
print(f'initial gates {initial:#010x}; late {late:#010x}; missing {0x2003c7 & ~late:#010x}')
# ACLK LCDC, DDR LCDC, HCLK LCDC, IPP (id 0x63), HCLK ebook, display matrix.
consumers = 0x34f
assert initial & consumers == 0
print('BLOCK: active-low gates do not establish idle consumers on entry')
for bit in range(32):
    for i in range(3):
        sample = list(expected)
        sample[i] ^= 1 << bit
        assert tuple(sample) != expected
    readback = trial ^ (1 << bit)
    assert readback != trial
    restored = (readback & ~mask) | (selector & mask)
    assert (restored & mask) == (selector & mask)
    assert (restored ^ readback) & ~mask == 0
    assert (restored == selector) == bool(mask & (1 << bit))
print('96 input mutations; 32 readback mutations; field-only restoration checked')
