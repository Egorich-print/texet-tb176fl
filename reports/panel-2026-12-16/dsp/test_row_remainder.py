"""Run from repo root: python3 -B reports/panel-2026-12-16/dsp/test_row_remainder.py

CPU contract: firmware/drivers/src/lib.rs:599-607, crates/platform-rk29/src/ebc.rs:276.
DSP-CONSUMES-WHAT §§2,5: 600 rows (+0x98, not proven +0xB4), 448 B each.
EMULATOR-PLAN §2: last 48 B of a row, not frame ending. Coordinates are
zero-based portrait samples before cropping y>=800. No claim about DSP field
order, clocked pixels, LUT or glass. Only the CRC inputs are archived frames.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'tools/kernel-recover'))
import ddr_model as m


def test_row_remainder():
    if not __debug__:
        raise RuntimeError('Assertions required; disable Python optimization')
    history, diag = m.archived('diag-payload.bin', 'diag',
        '490a90f69551fec1821cb6410e4ce4e8564dde308b1d6e91c531f0260d5da945', 0x85240654)
    m.archived('payload.bin', 'home',
        '7729186b2deab14d42aa25abb1799f7227ed28dbef7fc3fc3195bb5cd566b038', 0x259A2CFF)
    assert (history, diag.base) == (0x6137C748, 0x613BE148)
    oem = m.Layout('pixels', 'line', 448, flip_x=True)
    assert oem.surface(diag)[:480000] == bytes(
        m.expected_diag(x, y) for y in range(800) for x in range(600))

    # Synthetic A = zero in both slots. B tags row 0 in history, row 1 in current.
    # Literal offsets and coordinates are independent of Layout.address().
    for reg, base, start, tag, x, left, y in (
        (0x24, history,   400, 0x21, 599, 200, 1),
        (0x28, diag.base, 848, 0x43, 598, 496, 2),
    ):
        raw = bytearray(268800)
        raw[start:start + 48] = bytes([tag]) * 48
        slot = m.Slot(base, m.unpack(raw))
        stripe = bytes([1, 2] if reg == 0x24 else [3, 4]) * 48
        golden = bytearray(600 * 896)
        golden[800 * 600 + x::600] = stripe
        assert oem.surface(slot) == golden, reg
        assert m.Layout('lines', 'pixel', 448, flip_x=True).surface(slot) == golden
        linear = bytearray(600 * 896)
        linear[y * 600 + left:y * 600 + left + 96] = stripe
        assert m.Layout('lines', 'line', 300).surface(slot) == linear, reg
        print(f'0x{reg:X} +{start}..{start+47}: OEM ({x},800..895); '
              f'300 B ({left}..{left+95},{y}); low/high={stripe[0]}/{stripe[1]}')


if __name__ == '__main__':
    test_row_remainder()
    print('PASS: 0 vs 96 active samples per slot; 0x2C alias unresolved')
