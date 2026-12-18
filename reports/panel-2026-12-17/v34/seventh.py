from pathlib import Path
from statistics import mean,correlation
import sys
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v26'))
from cut import load,profile
for v in (28,30,31,32,33,34):
 for name in (['retained','late'] if v==34 else ['retained']):
  path=f'v{v}/live/{name}.png'
  if not (here.parent/path).exists():continue
  x=load(path);print(v,name)
  for b in range(7):
   z=profile(x,128*b+8)[30:570]
   out=[]
   for s in (1,1.54):
    p=[int(75<=i<150 or 225<=i<300) for i in ((599-j)/s for j in range(30,570))]
    out.append((round(correlation(z,p),3),round(mean(a for a,k in zip(z,p) if k)-mean(a for a,k in zip(z,p) if not k),1)))
   print(b,out)
