from pathlib import Path
from statistics import mean
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v55'))
from matrix import centers,load
for stage in ('retained','late'):
    for ver in (71,72):
        a=load(f'v{ver}/live/{stage}.png')
        for y in (117,125,246,254,376,384):
            def score(k):
                return mean((-1)**(i//2)*a[600*j+x] for i,c in enumerate(centers) for x in range(c-16,c+17) for j in range(k+1,k+5))
            values=[score(y+k) for k in (-8,0,8,16)]
            if stage=='retained' and ver==71 and y==376:assert abs(values[1]-values[2]-10.7)<0.06
            print(stage,ver,y,'before first second after',*[round(v,1) for v in values])
