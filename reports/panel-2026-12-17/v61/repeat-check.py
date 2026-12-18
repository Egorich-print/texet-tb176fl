from pathlib import Path
from statistics import mean, correlation
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v55'))
from matrix import centers, load

def profile(a,cs):
    return [mean((-1)**i*mean(a[y*600+x-16:y*600+x+17]) for i,x in enumerate(cs)) for y in range(800)]
def contrast(p,y):
    return round(mean(p[y+1:y+5])-mean(p[y+9:y+13]),1)
def diff(a,b):
    return [x-y for x,y in zip(a,b)]
for stage in ('retained','late'):
    images=[load(f'v{v}/live/{stage}.png') for v in range(58,62)]+[load(f'v61/repeat/{stage}.png')]
    for name,cs in [('all',centers),('right',centers[:4]),('left',centers[4:])]:
        a,b,c,d,e=[profile(im,cs) for im in images]
        pred=diff(a,diff(b,c))
        print(stage,name,'y,predicted,first,repeat,change,residual',[(y,contrast(pred,y),contrast(d,y),contrast(e,y),contrast(diff(e,d),y),contrast(diff(e,pred),y)) for y in (180,184,210,312)])
