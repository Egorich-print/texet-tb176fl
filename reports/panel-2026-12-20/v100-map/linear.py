from pathlib import Path
from statistics import correlation,mean
from PIL import Image,ImageFilter
from itertools import product
b=Path('reports/panel-2026-12-20/opt-markers-03/marker-400.bin').read_bytes()
assert len(b)==240000
# Sample 15 x 20 centres. Hold out alternating rows, also test the late frame.
def read(file):
    p=Image.open(Path('scratch/panel/m100.rt1toU')/file).convert('L').filter(ImageFilter.BoxBlur(5))
    for y in range(10,400,20):
        u=y/800;t=u/(.86+.14*u)
        for x in range(20,600,40):
            v=x/600
            yield p.getpixel((round((74+657*v)*(1-t)+(121+568*v)*t),round((46+3*v)*(1-t)+(846-9*v)*t)))
def norm(file):return [a/w for a,w in zip(read(file),read('reset.png'))]
a=norm('active.png');l=norm('late.png')
def split(v,k):return [x for i,x in enumerate(v) if i//15%2==k]
def search(v):
    tr=split(v,0);best=(-1,)
    for pitch,dx,dy in product([150,160,192,200,224,256,300,320,384,400,448,512,600],(1,-1),(1,-1)):
        for start in range(0,240000-380*pitch-150,400):
            # coarse start at row boundary, paired scanlines
            if start%8000 and start not in (4000,120000):continue
            z=[b[start+(y if dy==1 else 19-y)*20*pitch+10*(x if dx==1 else 14-x)+5] for y in range(20) for x in range(15)]
            train=split(z,0)
            if min(train)==max(train):continue
            r=correlation(tr,train)
            if abs(r)>best[0]:best=(abs(r),r,pitch,dx,dy,start,z)
    *params,z=best
    print(params,'held',correlation(split(v,1),split(z,1)),'late',correlation(split(l,1),split(z,1)))
    return params
assert search([b[y*8000+x*10+5] for y in range(20) for x in range(15)])[0]>.999
search(a)
