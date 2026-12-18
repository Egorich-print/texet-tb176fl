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
    images=[load(f'v{v}/live/{stage}.png') for v in (56,57,58,59)]
    for name,cs in [('all',centers),('right',centers[:4]),('left',centers[4:])]:
        a,b,c,d=[profile(im,cs) for im in images]
        u,v=diff(a,b),diff(d,c)
        print(stage,name,'y,v58,v59,delta',[(y,contrast(c,y),contrast(d,y),contrast(v,y)) for y in (180,184,210,242,312)])
        print('y,delta56-57,delta59-58,r-32,r0',[(y,contrast(u,y),contrast(v,y-32),round(correlation(u[y:y+16],v[y-32:y-16]),3),round(correlation(u[y:y+16],v[y:y+16]),3)) for y in (212,242)])
        if name=='all':
            print('r across 64 rows',[(s,round(correlation(u[200:264],v[200+s:264+s]),3)) for s in (-32,0)])
