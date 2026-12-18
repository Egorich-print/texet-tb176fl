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
    images=[load(f'{v}/{stage}.png') for v in ('v61/live','v61/repeat','v62/live/capture')]
    for name,cs in [('all',centers),('right',centers[:4]),('left',centers[4:])]:
        a,b,c=[profile(im,cs) for im in images]
        print(stage,name,'y,v61,repeat,v62(-1,0,+1)',[(y,contrast(a,y),contrast(b,y),[contrast(c,y+j) for j in (-1,0,1)]) for y in (180,184,210,232,312,360)])
        print('r232:360',round(correlation(c[232:248],c[360:376]),3))
