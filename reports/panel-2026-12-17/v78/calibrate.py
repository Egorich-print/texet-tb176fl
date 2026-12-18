from pathlib import Path
from cmath import exp,phase
from math import tau,degrees,cos
import sys
from PIL import Image
p=Path(__file__).resolve().parent
sys.path.insert(0,str(p.parent/'v21'))
from edges import rectify
# Wider rotated crop translates old coordinates by (+20,+6).
xs=range(30,570)
def coeff(row,period,cols=xs):
    m=sum(row[x] for x in cols)/len(cols)
    return 2*sum((row[x]-m)*exp(-1j*tau*x/period) for x in cols)/len(cols)
def angle(z,ref):return round(degrees(phase(z*ref.conjugate())),1)
def wave(d):return [cos(tau*(x-d)/12.5) for x in range(600)]
assert abs(angle(coeff(wave(1.5625),12.5),coeff(wave(0),12.5))+45)<1
from statistics import median
from statistics import linear_regression,mean

def corners(im,frac):
    def fit(vertical,side):
        pts=[]
        for j in (range(35,820,2) if vertical else range(115,660,2)):
            center=round(((49+.057*j,737-.064*j) if vertical else (11-.011*j,850-.011*j))[side])
            def value(i):return im.getpixel((i,j) if vertical else (j,i))
            sign=1-2*side
            outside,inside=[mean(value(center+s*k) for k in range(6,10) if 0<=center+s*k<im.size[0 if vertical else 1]) for s in (-sign,sign)] if vertical or side else (value(0),value(center+8))
            if inside-outside<40:continue
            target=outside+frac*(inside-outside)
            for k in range(-5,6):
                i=center+sign*k
                if i<0:continue
                u,v=value(i),value(i+sign)
                if u<=target<v:
                    pts.append((j+.5,i+.5+sign*(target-u)/(v-u)));break
        assert len(pts)>150
        return linear_regression(*zip(*pts))
    l,r,t,b=[fit(v,s) for v in (True,False) for s in (0,1)]
    def cross(a,c):
        x=(a.intercept+a.slope*c.intercept)/(1-a.slope*c.slope)
        return x,c.slope*x+c.intercept
    return sum([cross(l,t),cross(r,t),cross(r,b),cross(l,b)],())

runs=['v77/live','v78/live','v78/repeat','v78/third']
for stage in ('retained','late'):
    for frac in (.5,.35,.65):
        data=[]
        for run in runs:
            im=Image.open(p.parent/run/(stage+'.png')).convert('L')
            cs=corners(im,frac)
            if frac==.5:print(stage,run,'corners',*[round(x,2) for x in cs])
            a=rectify(im,cs)
            def band(y):
                row=[sum(a[j*600+x]-a[(j+8)*600+x] for j in range(y+1,y+5))/4 for x in range(600)]
                return [coeff(row,12.24,range(x,x+90)) for x in range(30,570,90)]
            data.append([band(y) for y in (52,179,211)])
        for i,j in [(0,1),(1,2),(1,3),(2,3),(0,3)]:
            for y,u,v in zip((52,179,211),data[i],data[j]):
                delta=[angle(b,a) for a,b in zip(u,v)]
                assert all(abs(t)<150 for t in delta)
                x=range(75,600,90)
                slope,offset=linear_regression(x,delta)
                rms=mean((t-offset-slope*k)**2 for k,t in zip(x,delta))**.5
                print(stage,frac,i,j,y,round(slope,4),round(rms,1),round(offset+600*slope,1),round(min(map(abs,v)),1),delta)
