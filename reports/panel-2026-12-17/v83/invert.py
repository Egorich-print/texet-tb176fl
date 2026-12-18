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

for stage in ('retained','late'):
    def load(v):
        im=Image.open(p.parent/v/'live'/(stage+'.png')).convert('L')
        return rectify(im,corners(im,.5))
    frames=list(map(load,['v82','v83']))
    for period,ys,sign in [(12.24,(41,168,200),-1),(30.6,(73,200,232),1)]:
        for y in ys:
            rows=[[sum(a[j*600+x]-a[(j+8)*600+x] for j in range(y+1,y+5))/4 for x in range(600)] for a in frames]
            u,v=[coeff(r,period) for r in rows]
            errors=[]
            for x in range(30,570,90):
                b,c=[coeff(r,period,range(x,x+90)) for r in rows]
                errors.append(angle(c,sign*b))
            print(stage,period,y,round(abs(u),2),round(abs(v),2),'phase',angle(v,u),'errors',errors)
