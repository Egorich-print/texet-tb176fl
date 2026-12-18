# v75 vs v76: only offsets 196..203 of each 448-byte record differ.
# Allow even hypothetical reads outside the payload by periodic extension.
from math import gcd
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v21'))
from edges import rectify,root
from PIL import Image,ImageOps
bands=(7,135,261)
for stride in (287,288,289,448):
    period=448//gcd(448,stride)
    # C modulo 448 covers all starting offsets; X only rotates this table.
    hits=[tuple(any(196 <= (c+y//2)%448 < 204 for y in range(start-5,start+21)) for start in bands) for c in range(448)]
    assert max(map(sum,hits))==1
    counts=[max(sum(hits[(c+i*stride)%448][k] for i in range(600)) for c in range(448)) for k in range(3)]
    print(stride,'period',period,'max columns per expanded band',counts,'max bands per column',max(map(sum,hits)))
# At 288, x+7 advances 2016 bytes = 224 modulo 448. At a fixed Y,
# two positions exactly seven columns apart cannot both be active.
assert 7*288%448==224
# Absolute residual after subtracting the mean of outer strips above/below.
# A photographic response is not a digital read; report sensitivity to threshold.
for stage in ('retained','late'):
    def load(v):
        im=Image.open(root/f'v{v}/live/{stage}.png')
        return rectify(ImageOps.expand(im,(0,3,18,0)),(29.5,7.6,716.8,1.4,663.8,840.0,77.3,846.7))
    a,b=map(load,(75,76))
    profiles={}
    for y in (135,261,392,600):
        def contrast(x):
            def avg(j):return sum(a[i*600+x]-b[i*600+x] for i in range(j+3,j+13))/10
            return avg(y)-(avg(y-16)+avg(y+16))/2
        diffs=[contrast(x) for x in range(30,570)]
        profiles[y]=diffs
        for t in (15,30,45):
            on=[abs(z)>t for z in diffs]
            print(stage,y,t,'of 540',sum(on),'same sign at +7',sum(on[i] and on[i+7] and diffs[i]*diffs[i+7]>0 for i in range(533)))
    for t in (15,30,45):
        for y in (261,392,600):
            same=sum(min(abs(u),abs(v))>t and u*v>0 for u,v in zip(profiles[135],profiles[y]))
            print(stage,t,'same X same sign 135 vs',y,same)
