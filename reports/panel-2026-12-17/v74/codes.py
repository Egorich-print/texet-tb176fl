from pathlib import Path
from statistics import mean, correlation
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v55'))
from matrix import centers, load

def scores(samples):
    return [round(mean((-1)**(i//n)*v for i,v in enumerate(samples)),1) for n in (1,2)]
assert scores([1,-1]*4)==[1,0] and scores([1,1,-1,-1]*2)==[0,1]
for stage in ('retained','late'):
    for ver in (72,73,74):
        a=load(f'v{ver}/live/{stage}.png')
        def sample(x,y):return mean(a[j*600+i] for i in range(x-16,x+17) for j in range(y+1,y+5))
        for y in (0,4,8,12,100,117,132,136,180,210,230,246,262,264,359,375,376,391,392,420):
            v=[sample(x,y)-sample(x,y+8) for x in centers]
            print(stage,ver,y,'48/96 all,right,left',scores(v),scores(v[:4]),scores(v[4:]))
