from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v21'))
from edges import load
xs=[544,464,414,311,235,102,54]
def peaks(p,w):
    out=[]
    for i,x in enumerate(xs):
        def step(k):return (-1)**i*(sum(p[k:k+w])-sum(p[k-w:k]))/w
        k=max(range(x-19,x+20),key=step)
        out.append((k,round(step(k),1)))
    return out
assert peaks([sum(x>=k for k in xs)%2 for x in range(600)],7)==[(x,1) for x in xs]
for stage in ('retained','late'):
    a,b=[load(f'v{v}/live/{stage}.png') for v in (75,76)]
    for y in (3,133,262,392):
        p=[sum(a[j*600+i]-b[j*600+i] for j in range(y+3,y+13))/10 for i in range(600)]
        for w in (7,13):print(stage,y,w,peaks(p,w))
