import sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v55'))
from matrix import centers, load, p
from statistics import mean, correlation

def profile(v, stage):
    a = load(f'v{v}/live/{stage}.png')
    return [mean((-1)**i * mean(a[600*y+x-16:600*y+x+17]) for i,x in enumerate(centers)) for y in range(800)]

def contrast(a,y):
    return round(mean(a[y+1:y+5])-mean(a[y+9:y+13]),1)

for stage in ('a','b','retained','late'):
    a,b = [profile(v,stage) for v in (55,56)]
    print(stage,'y v55 v56 v56+8 r0 r8')
    for y in (204,224,234,312,420,528):
        def score(d): return round(correlation(a[y:y+16],b[y+d:y+d+16]),3)
        print(y,contrast(a,y),contrast(b,y),contrast(b,y+8),score(0),score(8))
