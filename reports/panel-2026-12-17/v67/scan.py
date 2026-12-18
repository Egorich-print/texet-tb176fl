from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v55'))
from matrix import load,centers
for stage in ('retained','late'):
    a,b=[load(f'v{v}/live/{stage}.png') for v in (67,66)]
    rows=[[sum(a[i]-b[i] for i in range(y*600+x-16,y*600+x+17))/33 for x in centers] for y in range(800)]
    for indices in (range(8),range(4),range(4,8)):
        p=[sum(r[i]*(-1)**(i//2) for i in indices)/len(indices) for r in rows]
        q=[sum(p[j]-p[j+8] for j in range(y+1,y+5))/4 for y in range(788)]
        if stage=='retained' and len(indices)==8:assert abs(q[4]-49.5)<0.11
        k=max(range(380,411),key=lambda i:abs(q[i]))
        print(stage,indices,'380..410',k,round(q[k],1))
        peaks=[]
        for y in sorted(range(len(q)),key=lambda y:-abs(q[y])):
            if all(abs(y-k)>16 for k in peaks):peaks.append(y)
        print(stage,indices,[(k,round(q[k],1)) for k in peaks[:10]])
