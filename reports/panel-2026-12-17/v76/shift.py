from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v21'))
from edges import load
xs=[544,464,414,311,235,102,54]
def fit(p,w):
    def steps(d):
        return [(-1)**i*(sum(p[x+d:x+d+w])-sum(p[x+d-w:x+d]))/w for i,x in enumerate(xs)]
    best=max(range(-40,41),key=lambda d:sum(steps(d)))
    return best,[round(v,1) for v in steps(best)],round(sum(steps(0))/7,1)
assert fit([sum(x>=k+25 for k in xs)%2 for x in range(600)],13)[0]==25
for stage in ('retained','late'):
    a,b=[load(f'v{v}/live/{stage}.png') for v in (75,76)]
    for y in (3,60,133,210,262,392):
        p=[sum(a[j*600+i]-b[j*600+i] for j in range(y+3,y+13))/10 for i in range(600)]
        for w in (7,13):print(stage,y,w,*fit(p,w))
