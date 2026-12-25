from pathlib import Path
from PIL import Image,ImageFilter
from statistics import correlation,pstdev
from itertools import product
root=Path('scratch/panel/m100.rt1toU')
b=Path('reports/panel-2026-12-20/opt-markers-03/marker-400.bin').read_bytes()
assert len(b)==240000

def photo(name):
    p=Image.open(root/name).convert('L').filter(ImageFilter.BoxBlur(3))
    def at(x,y):
        u=x/600;v=y/800;t=v/(.86+.14*v)
        return p.getpixel((round((74+657*u)*(1-t)+(121+568*u)*t),round((46+3*u)*(1-t)+(846-9*u)*t)))
    return [[at(x,y) for x in range(10,600,20)] for y in range(10,800,20)]
w=photo('reset.png')
def normalized(name):
    v=photo(name)
    return [[a/b for a,b in zip(row,r)] for row,r in zip(v,w)]
A=normalized('active.png');L=normalized('late.png')
for m in (A,L):print('row contrast',*[round(pstdev(row),3) for row in m])
# Full 40x30 source grid, first 20 optical rows. Split before search.
def grid(m,lo,hi):return [z for r in m[lo:hi] for z in r]
def fit(m):
    train=grid(m,0,10); best=[]
    for swap,dx,dy in product((False,True),(1,2,4),(1,2,4)):
        W,H=(30,40) if swap else (40,30)
        if 30>dx*W or 20>dy*H:continue
        for sx,sy in product((-1,1),repeat=2):
            for i in range(0,W-(29//dx)):
                for j in range(0,H-(19//dy)):
                    xs=[i+(x if sx>0 else 29-x)//dx for x in range(30)]
                    ys=[j+(y if sy>0 else 19-y)//dy for y in range(20)]
                    z=[b[x*8000+y*10 if swap else y*8000+x*10] for y in ys for x in xs]
                    if min(z[:300])==max(z[:300]):continue
                    r=correlation(train,z[:300]);best.append((abs(r),r,swap,dx,dy,sx,sy,i,j,z))
    for *params,z in sorted(best,reverse=True)[:5]:
        print('fit',params,'test',correlation(grid(m,10,20),z[300:]),'late',correlation(grid(L,10,20),z[300:]))
fit(A)
