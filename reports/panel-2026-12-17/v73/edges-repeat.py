from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v55'))
from matrix import centers,load

def edges(p,y):
    def rise(k):return (sum(p[k:k+4])-sum(p[k-4:k]))/4
    return rise(y),-rise(y+16)
assert edges([0]*8+[1]*16+[0]*8,8)==(1,1)
for stage in ('retained','late'):
    images=[load(f'v{v}/{stage}.png') for v in ('72/live','73/repeat')]
    for side,ids in [('right',range(4)),('left',range(4,8))]:
        profiles=[[sign*sum((-1)**(i//2)*sum(a[600*j+centers[i]-16:600*j+centers[i]+17]) for i in ids)/132 for j in range(800)] for sign,a in zip((1,-1),images)]
        for y in (125,254,384):
            def pairs(k):return [v for p in profiles for v in edges(p,k)]
            def score(k):return min(pairs(k))
            best=max(range(y-4,y+5),key=score)
            outer=max(score(y+i) for i in range(-24,25) if abs(i)>=8)
            print(stage,side,y,'fixed',*[round(v,1) for v in pairs(y)],'best',best,round(score(best),1),'outer',round(outer,1))
