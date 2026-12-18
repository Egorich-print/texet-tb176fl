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
    images=[load(f'{v}/{stage}.png') for v in ('v62/live/capture','v63/live')]
    for name,cs in [('all',centers),('right',centers[:4]),('left',centers[4:])]:
        a,b=[profile(im,cs) for im in images]
        v=diff(b,a)
        print(stage,name,'y,v62,v63,r',[(y,contrast(a,y),contrast(b,y),round(correlation(a[y:y+16],b[y:y+16]),3)) for y in (104,180,210,232,360)])
        print('delta r232:360',round(correlation(v[232:248],v[360:376]),3),'v63 ±1',[[contrast(b,y+j) for j in (-1,0,1)] for y in (210,232,360)])
