from contextlib import redirect_stdout
from io import StringIO
with redirect_stdout(StringIO()):
    from calibrate import p,Image,corners,rectify,coeff,angle
from statistics import median
for stage in ('retained','late'):
    runs=[]
    for name in ('v77/live','v78/live','v78/repeat','v78/third','v81/live','v80/live'):
        im=Image.open(p.parent/name/(stage+'.png')).convert('L')
        a=rectify(im,corners(im,.5))
        rows=[coeff(a[i:i+600],12.24) for i in range(0,len(a),600)]
        z=[sum(rows[j]-rows[j+8] for j in range(y+1,y+5))/4 for y in range(788)]
        runs.append(z)
    order=sorted(range(788),key=lambda y:-median(abs(z[y]) for z in runs))
    peaks=[]
    print(stage,'y min median max vs179(deg) v80-v81(deg)')
    for y in order:
        if any(abs(y-u)<16 for u in peaks):continue
        peaks.append(y)
        amps=[abs(z[y]) for z in runs]
        print(y,*[round(f(amps),2) for f in (min,median,max)],[angle(z[y],z[179]) for z in runs],angle(runs[-1][y],runs[-2][y]))
        if len(peaks)==12:break
