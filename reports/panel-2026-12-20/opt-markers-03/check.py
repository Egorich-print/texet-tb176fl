from PIL import Image
from pathlib import Path
from statistics import correlation
import sys
sys.path.insert(0,'tools/kernel-recover')
from validate_lut_blob import crc32_vendor
p=Path('scratch/panel/opt97.F9bX5F')
v=Path('reports/panel-2026-12-17/v92')
# Approximate side edges from the photographs; no top-corner extrapolation.
def profile(path,y,old=False):
    im=Image.open(path).convert('L')
    rows=[]
    for t in range(y,y+100,3):
        a,b=(54+.062*t,733-.057*t) if old else (94+.020*t,800-.089*t)
        rows.append(im.crop((round(a),t,round(b),t+1)).resize((600,1)).tobytes())
    z=[sum(c) for c in zip(*rows)]
    return [z[i]-z[i-4] for i in range(4,600)]
def score(a,b,k):return correlation(a[60:536],b[60+k:536+k])
for name,src,old in [('held',p/'held.png',False),('before',p/'p140.png',False),('reset',p/'reset.png',False),('v92',v/'live/home.png',True)]:
    pairs=[(profile(p/'active.png',y),profile(src,y,old)) for y in (420,610)]
    r,k=max((score(*pairs[0],k),k) for k in range(-20,21))
    print(name,'lag',k,'fit',round(r,3),'test',round(score(*pairs[1],k),3))
    if name=='held':assert score(*pairs[1],k)>.8
raw=(v/'home-cur.bin').read_bytes()
compact=b''.join(raw[i:i+400] for i in range(0,len(raw),448))
assert len(compact)==240000 and crc32_vendor(compact)==0xe13e742d
# Diagnostic only. 30x40 cells, 20 pixels per side. 16-bit index mixer.
def cell(x,y):
    n=(x+40*y+1)*40503 & 65535
    n=((n^(n>>7))*25173)&65535
    return 255 if n&32768 else 0
payload=bytes(cell(x//20,y//20) for y in range(600) for x in range(0,800,2))
print('marker bytes',len(payload),'vendor CRC',hex(crc32_vendor(payload)))
assert len(payload)==240000
# Unique neighbourhoods even with unknown quarter turns and reflection.
def patches(buf,step):
    cells=[[buf[y*step+x] for x in range(5,400,10)] for y in range(10,530,20)]
    return [tuple(tuple(row[x:x+8]) for row in cells[y:y+8]) for y in range(19) for x in range(33)]
def orientations(a):
    for _ in range(4):
        yield a;yield a[::-1];a=tuple(zip(*a[::-1]))
ref=patches(payload,400)
lookup={a for block in ref for a in orientations(block)}
assert len(lookup)==8*len(ref)
for step in (400,448):
    # never sample past the common complete prefix of both models
    hits=sum(a in lookup for a in patches(payload,step))
    print('step',step,'exact patch hits',hits,'/',len(ref))
    assert hits==(len(ref) if step==400 else 0)

# Test both templates, including a one-cell error per observed window.
def bits(a):
    return int(''.join('1' if v else '0' for row in a for v in row),2)
models={s:{bits(o) for b in patches(payload,s) for o in orientations(b)} for s in (400,448)}
for s in models:
    other=models[848-s]
    margin=min((a^b).bit_count() for a in map(bits,patches(payload,s)) for b in other)
    print('step',s,'minimum inter-model distance',margin)
    assert margin>2
assert crc32_vendor(payload)==0x684b0a26
out=Path(__file__).with_name('marker-400.bin')
if not out.exists():out.write_bytes(payload)
assert out.read_bytes()==payload
