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
for stage in ('retained','late'):
    im=Image.open(p/'live'/(stage+'.png'))
    assert im.size==(760,868)
    a=rectify(im,(49.8,10.5,736.4,4.8,683.9,842.9,97.5,849.6))
    def row(y):return [sum(a[j*600+x]-a[(j+8)*600+x] for j in range(y+1,y+5))/4 for x in range(600)]
    rows={y:row(y) for y in (20,52,84,147,179,211,243,307,435,563)}
    for period in (12.5,12.4,12.3,12.24):
        print(stage,period,'y amplitude phase relative to 179')
        z={y:coeff(r,period) for y,r in rows.items()}
        print([(y,round(abs(t),2),angle(t,z[179])) for y,t in z.items()])
    for y in (52,179,211):
        peak=max((abs(coeff(rows[y],i/100)),i/100) for i in range(1000,1501))
        print(y,'peak',round(peak[0],2),peak[1],'sectors (amp, phase)')
        print([(round(abs(z),2),angle(z,coeff(rows[179],12.24,cs))) for x in range(30,570,90) for cs in [range(x,x+90)] for z in [coeff(rows[y],12.24,cs)]])
