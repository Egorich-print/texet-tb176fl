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
    images=[load(f'v{v}/live/{stage}.png') for v in (59,60)]
    for name,cs in [('all',centers),('right',centers[:4]),('left',centers[4:])]:
        a,b=[profile(im,cs) for im in images]
        v=diff(a,b)
        print(stage,name,'y,v59,v60,delta59-60,r',[(y,contrast(a,y),contrast(b,y),contrast(v,y),round(correlation(a[y:y+16],b[y:y+16]),3)) for y in (180,184,210,312,342)])
        print('delta r 312 vs 184',round(correlation(v[312:328],v[184:200]),3))
