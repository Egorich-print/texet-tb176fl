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
        ref=sum(rows[j]-rows[j+8] for j in range(181,185))
        u=ref.conjugate()/abs(ref)
        runs.append([(v*u).real for v in rows])
    print(stage,'offset; median at upper,main,lower; lower min/max')
    for i in range(-4,22):
        lo=[a[212+i] for a in runs]
        print(i,*(round(median(a[y+i] for a in runs),2) for y in (53,180,212)),round(min(lo),2),round(max(lo),2))
# Example 16-byte source blocks, repeat block 5, compensate by skipping 7.
blocks=[4,5,6,7,4,5,5,6]+list(range(8,28))
assert len(blocks)==28
for y in (180,188,192,195):
    print('source',y,'destinations',[32*j+y%32 for j,b in enumerate(blocks) if b==y//32])
