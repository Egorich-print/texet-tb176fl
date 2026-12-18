from matrix import centers, load, p
from statistics import mean, correlation

def profile(v, stage):
    a = load(f'v{v}/live/{stage}.png')
    return [mean((-1)**i * mean(a[600*y+x-16:600*y+x+17]) for i,x in enumerate(centers)) for y in range(800)]

def contrast(a,y):
    return round(mean(a[y+1:y+5])-mean(a[y+9:y+13]),1)

for stage in ('a','b','retained','late'):
    a = profile(54,stage)
    print(stage,'v54', [contrast(a,y) for y in (212,224,232,320)], 'rows 226:250', [round(x,1) for x in a[226:250:2]])
    if not (p/'live'/f'{stage}.png').exists(): continue
    b = profile(55,stage)
    for y in (212,232,320,428,536):
        def score(d): return round(correlation(a[y:y+16],b[y+d:y+d+16]),3)
        print(y,contrast(a,y),contrast(b,y-8),contrast(b,y),score(-8),score(0),max((score(d),d) for d in range(-12,5)))
