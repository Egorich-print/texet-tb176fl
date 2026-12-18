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
for stage in ('retained','late'):
    rows=[]
    edges=[]
    for run in ('live','repeat'):
        im=Image.open(p/run/(stage+'.png')).convert('L')
        assert im.size==(760,868)
        def edge(j,x,s):
            c=round(x)
            w=[max(0,s*(im.getpixel((i+1,j))-im.getpixel((i-1,j)))) for i in range(c-6,c+7)]
            return sum((c-6+i)*z for i,z in enumerate(w))/sum(w)
        edges.append([edge(j,x,s) for j in range(35,300) for x,s in [(49+j*.057,1),(737-j*.063,-1)]])
        a=rectify(im,(49.8,10.5,736.4,4.8,683.9,842.9,97.5,849.6))
        rows.append({y:[sum(a[j*600+x]-a[(j+8)*600+x] for j in range(y+1,y+5))/4 for x in range(600)] for y in (20,52,84,147,179,211,243,307,435,563)})
    print(stage,'edge delta medians L/R',*[round(median(b-a for a,b in zip(edges[0][i::2],edges[1][i::2])),3) for i in (0,1)])
    for period in (12.21,12.24,12.27):
        z=[{y:coeff(r,period) for y,r in group.items()} for group in rows]
        print(period,'v78 control max',round(max(abs(z[1][y]) for y in (20,84,147,243,307,435,563)),2))
        for y in (52,179,211):
            print(y,'amp first/repeat, delta, relative to 179 in v78',*[round(abs(t[y]),2) for t in z],angle(z[1][y],z[0][y]),angle(z[1][y],z[1][179]))
            if period==12.24:
                print('sectors', [angle(coeff(rows[1][y],period,c),coeff(rows[0][y],period,c)) for i in range(30,570,90) for c in [range(i,i+90)]])
