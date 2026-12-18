"""Offline only. Run at project root with Python 3 and Unicorn."""
from hashlib import sha256
from struct import pack, unpack_from
from unicorn import Uc, UC_ARCH_ARM, UC_MODE_ARM, UC_HOOK_CODE
from unicorn.arm_const import UC_ARM_REG_SP, UC_ARM_REG_LR, UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R2, UC_ARM_REG_PC

with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:
    f.seek(425536)
    k = f.read(5339176)
assert sha256(k).hexdigest() == '8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
base = 0xc0408000
print('TPS descriptor', unpack_from('<iii', k, 0xc07de92c-base))
u = Uc(UC_ARCH_ARM, UC_MODE_ARM)
u.mem_map(base, 0x520000)
u.mem_write(base, k)
u.mem_map(0x10000, 0x10000)
u.mem_write(0x10094, pack('<I', 0x11000))
u.reg_write(UC_ARM_REG_SP, 0x1f000)

def call(pc, arg):
    u.reg_write(UC_ARM_REG_LR, 0x12000)
    u.reg_write(UC_ARM_REG_R0, 0x10000)
    u.reg_write(UC_ARM_REG_R1, arg & 0xffffffff)
    u.emu_start(pc, 0x12000, count=3000)
    assert u.reg_read(UC_ARM_REG_PC) == 0x12000

def sink(u, address, size, data):
    out.append((u.reg_read(UC_ARM_REG_R1), u.reg_read(UC_ARM_REG_R2)))
    u.reg_write(UC_ARM_REG_R0, 0)
    u.reg_write(UC_ARM_REG_PC, u.reg_read(UC_ARM_REG_LR))

out = []
u.hook_add(UC_HOOK_CODE, sink, begin=0xc05abeb4, end=0xc05abeb4)
for i in range(512):
    call(0xc05abc90, -10*i)
    assert u.mem_read(0x1100b, 2) == pack('<H', i)
assert not out
call(0xc05abc90, -1730)
print('512/512, -1730 ->', u.mem_read(0x1100b, 2).hex())
for flag in (0, 1):
    for val in range(256):
        out.clear()
        u.mem_write(0x11008, bytes([0xaf]))
        call(0xc05abcc8, val)
        call(0xc05abf60, flag)
        assert out == [(1, 47+16*flag)] + ([(4, val)] if val and not flag else [])
print('512/512 switch cases, 255 conditional reg04, 0 reg03')
