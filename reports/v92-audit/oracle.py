# Offline only, from repository root. Decoder setup from v14/lut/check.py.
from pathlib import Path
from hashlib import sha256
from unittest.mock import patch
from io import BytesIO
import sys, subprocess, struct, mmap
sys.path.insert(0,'tools/kernel-recover')
import recover_kernel, decode_waveform
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:
    m=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
    assert sha256(m).hexdigest()=='1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c'
    b=recover_kernel.find_bootimgs(m)[0]
    off=b['kernel_offset']; kernel=m[off:off+b['kernel_size']]
import unicorn, zip_ref
real_open=open
def local(path,*args,**kwargs):
    if path=='/tmp/texet-work/kernel_0.Image': return BytesIO(kernel)
    return real_open(path,*args,**kwargs)
with patch('builtins.open',local):
    import zip_emu_check as arm
raw=Path('research/eink/artifacts/waveform-tb176fl-board.rkf').read_bytes()
assert sha256(raw).hexdigest()=='e9c3b97d4eb1a9694d1fdf06ce850c4b556842d83d6119893b3f8e971d8ddea7'
kind=b'Einks' if raw[28:33]==b'Einks' else b'OED'
mu=arm.make_uc();arm.emu_zip_init(mu,decode_waveform.deobfuscate_weights(raw,kind))
record=struct.unpack_from('<I',raw,0x2d0+4*7)[0]
assert record==0x4744 and raw[record]==54
ref=arm.emu_zip_decode(mu,raw[record+4:record+4100],54*64)
assert any(ref)
from unicorn.arm_const import UC_ARM_REG_PC, UC_ARM_REG_R0, UC_ARM_REG_SP, UC_ARM_REG_LR
base=0xc0408000
ctx,mmio,stop=0x10000,0x20000,0x18000
u=unicorn.Uc(unicorn.UC_ARCH_ARM,unicorn.UC_MODE_ARM)
u.mem_map(base,0x520000)
u.mem_write(base,kernel)
u.mem_map(0xc095f000,4096)  # BSS debug flags = 0
u.mem_map(ctx,0x12000)
def word(a,v): u.mem_write(a,struct.pack('<I',v))
def read(a): return struct.unpack('<I',u.mem_read(a,4))[0]
assert read(0xc05a3d4c)==0xe59f3bdc
table=read(0xc05a4930)
assert table==0xc0903c94 and read(table+16)==0xc05a1e24 and read(table+20)==0xc05a1e68
# Model successful return of waveform provider, not a Linux boot or hardware.
u.mem_write(0x17000,struct.pack('<II',0xe3a00000,0xe12fff1e))
for off,value in [(0xd8,mmio),(0xdc,0x71),(0x130,0x17000),(0x134,table),(0x170,0x11000),(0x174,0x12000)]: word(ctx+off,value)
word(0x11004,0x6139ba00); word(0x12004,0x6135a000); word(0x1200c,1)
trace=[]
def store(u,access,a,size,v,data):
    assert size==4
    trace.append((a-mmio,v,u.reg_read(UC_ARM_REG_PC)))
u.hook_add(unicorn.UC_HOOK_MEM_WRITE,store,begin=mmio,end=mmio+8191)
def run(pc,arg):
    for r,v in [(UC_ARM_REG_SP,0x1f000),(UC_ARM_REG_LR,stop),(UC_ARM_REG_R0,arg)]:u.reg_write(r,v)
    u.emu_start(pc,stop,count=20000)
    assert u.reg_read(UC_ARM_REG_PC)==stop
from unicorn.arm_const import UC_ARM_REG_R4,UC_ARM_REG_R5
# Real first-descriptor selection, using synthetic valid descriptors in place of kmalloc.
def select(old,pending,init):
    word(ctx+0x1d0,init);word(ctx+0x170,old)
    u.reg_write(UC_ARM_REG_R4,ctx);u.reg_write(UC_ARM_REG_R5,pending)
    u.emu_start(0xc05a45fc,0xc05a4618,count=16)
    assert u.reg_read(UC_ARM_REG_PC)==0xc05a4618
    return read(ctx+0x170),read(ctx+0x174)
assert select(0,0x11000,0)==(0x11000,0x11000)
word(0x1100c,5);word(ctx+0xdc,0)
run(0xc05a2130,ctx)
print('reset',[(hex(o),hex(v)) for o,v,_ in trace]);assert trace[2][1]==trace[3][1]==0x6139ba00
u.reg_write(UC_ARM_REG_R4,ctx);u.emu_start(0xc05a4710,0xc05a476c,count=12)
assert read(ctx+0x1d0)==1 and read(ctx+0x170)==0x11000
assert select(0x11000,0x12000,1)==(0x11000,0x12000)
print('old/next descriptor at submit',hex(read(ctx+0x170)),hex(read(ctx+0x174)))
trace.clear();word(ctx+0xdc,0x71)
run(0xc05a2130,ctx)
word(ctx+4,54); word(ctx+12,0); word(ctx+0x13c,0x14000)
u.mem_write(0x14000,ref)
run(0xc05a27bc,ctx+0x264)
for off,v,pc in trace:
    if off<4096: print(f'{pc:08X} +{off:02X} {v:08X}')
assert [(o,v) for o,v,_ in trace[:5]]==[(8,0xd8030000),(80,65535),(36,0x6139ba00),(40,0x6135a000),(80,65535)]
assert [(o,v) for o,v,_ in trace[5:-5]]==[(4096+i,struct.unpack_from('<I',ref,i)[0]) for i in range(0,3456,4)]
assert [(o,v) for o,v,_ in trace[-5:]]==[(60,0x6c28),(8,0xd0030000),(0,0xd5),(80,65535),(0,0xd5)]
print('writes',len(trace),'LUT',sha256(ref).hexdigest())
