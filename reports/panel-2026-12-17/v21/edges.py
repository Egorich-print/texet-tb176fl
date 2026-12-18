from pathlib import Path
import sys
from statistics import median
from math import sqrt
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'v13'))
import moire as m
from pair import rectify,patterns

def load(name):
    im=m.Image.open(root/name)
    if im.size==(1920,1080): im=im.crop(m.CROP).transpose(m.Image.Transpose.ROTATE_180)
    assert im.size==(700,848)
    return rectify(im,sum(m.CORNERS,()))

def profile(x):
    # Compare signed vertical edges within narrow strips, never across strips.
    channels=[]
    for col in range(30,570,30):
        y=[sum(x[i+col:i+col+30])/30 for i in range(0,len(x),600)]
        channels.append([y[j+2]-y[j-2] for j in range(22,778)])
    return channels

def lag(c,k):
    a=b=t=0
    for y in c:
        for u,v in zip(y,y[k:]):
            t+=u*v;a+=u*u;b+=v*v
    return t/sqrt(a*b) if a*b else 0

def report(name,x):
    c=profile(x);r={k:lag(c,k) for k in range(8,261)}
    best=sorted(r,key=r.get,reverse=True)[:5]
    print(name,[(k,round(r[k],3)) for k in best], '128±2', [round(r[k],3) for k in range(126,131)])
if __name__=='__main__':
    for n in ['v8/live/89.png','v8/live/106.png','v8/live/123.png','v10/live/reset.png','v10/live/a.png','v10/live/b.png']+[f'v{v}/live/retained.png' for v in range(15,21)]: report(n,load(n))
    for i,x in enumerate(patterns()):report('grid'+str(i),x)
    report('Home',m.Image.open(root/'v20/home-expected.pgm').tobytes())
