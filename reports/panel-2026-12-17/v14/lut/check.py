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
print('OEM decode SHA256:',sha256(ref).hexdigest(),flush=True)
subprocess.run(['netac-cargo','run','--offline','--manifest-path',str(Path(__file__).with_name('Cargo.toml'))],input=ref,check=True)
