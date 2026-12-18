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
        bands=[]
        for y in (53,180,212):
            row=[sum(a[j*600+x]-a[(j+8)*600+x] for j in range(y+1,y+5))/4 for x in range(600)]
            bands.append([coeff(row,12.24,range(x,x+90)) for x in range(30,570,90)])
        for i in (0,2):
            phases=[angle(u,v) for u,v in zip(bands[i],bands[1])]
            print(stage,name,(53,180,212)[i],round(min(map(abs,bands[i])),1),phases)
            runs.append(phases)
    for i in (0,1):
        vals=sum(runs[i::2],[])
        assert len(vals)==36
        print(stage,(53,212)[i],'median, extrema, within 22.5 deg:',median(vals),min(vals),max(vals),sum(abs(v)<22.5 for v in vals))
