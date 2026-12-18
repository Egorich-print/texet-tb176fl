from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v21'))
from edges import rectify,root
from PIL import Image,ImageOps
def project(im):
    assert im.size==(700,848)
    # Extrapolated top-right corner: pad right/top, exclude missing samples from fit.
    return rectify(ImageOps.expand(im,(0,3,18,0)),(29.5,7.6,716.8,1.4,663.8,840.0,77.3,846.7))
def load(name):
    return project(Image.open(root/name))
mask=project(Image.new('L',(700,848),255))
ys=(3,133,262)
valid=[all(mask[j*600+i]==255 for y in ys for j in range(y+3,y+13)) for i in range(600)]
xs=[544,464,414,311,235,102,54]
def fit(p,w):
    def steps(d):
        return [(-1)**i*(sum(p[x+d:x+d+w])-sum(p[x+d-w:x+d]))/w for i,x in enumerate(xs)]
    allowed=[d for d in range(-40,41) if all(all(valid[x+d-w:x+d+w]) for x in xs)]
    assert 0 in allowed
    best=max(allowed,key=lambda d:sum(steps(d)))
    return best,(min(allowed),max(allowed),len(allowed)),[round(v,1) for v in steps(best)],round(sum(steps(0))/7,1)
assert fit([sum(x>=k+25 for k in xs)%2 for x in range(600)],13)[0]==25
for stage in ('retained','late'):
    a,b=[load(f'v{v}/live/{stage}.png') for v in (75,76)]
    profiles=[]
    for y in ys:
        p=[sum(a[j*600+i]-b[j*600+i] for j in range(y+3,y+13))/10 for i in range(600)]
        profiles.append(p)
        for w in (7,13):print(stage,y,w,*fit(p,w))
    for w in (7,13):print(stage,'combined',w,*fit([sum(z)/3 for z in zip(*profiles)],w))

    # Vertical scan at fixed X, no optimisation of X for individual rows.
    for w in (7,13):
        def line(y):
            j=600*y
            if not all(min(mask[j+x-w:j+x+w])==255 for x in xs):return None
            def delta(x):return sum(a[j+x:j+x+w])-sum(b[j+x:j+x+w])
            return sum((-1)**i*(delta(x)-delta(x-w)) for i,x in enumerate(xs))/(7*w)
        rows=list(map(line,range(800)))
        scores={y:sum(rows[y:y+16])/16 for y in range(785) if None not in rows[y:y+16]}
        peaks=[]
        for y in sorted(scores,key=lambda y:-abs(scores[y])):
            if all(abs(y-k)>24 for k in peaks):peaks.append(y)
            if len(peaks)==6:break
        print(stage,w,'vertical',[(y,round(scores[y],1)) for y in peaks],'392',round(scores[392],1))
from statistics import mean
centers=[round(599-(48*i+24)*1.54) for i in range(8)]
for stage in ('retained','late'):
    for ver,run in [(v,'live') for v in range(68,75)]+[(73,'repeat')]:
        a=load(f'v{ver}/{run}/{stage}.png')
        def score(k):
            return mean((-1)**(i//2)*a[600*j+x] for i,c in enumerate(centers) for x in range(c-16,c+17) for j in range(k+1,k+5))
        for y in ((117,246,376) if ver<72 else (125,254,384)):
            u,v,w,z=[score(y+k) for k in (-8,0,8,16)]
            print(stage,ver,run,y,'raw, relative',*[round(t,1) for t in (u,v,w,z,v-u,w-z)])
