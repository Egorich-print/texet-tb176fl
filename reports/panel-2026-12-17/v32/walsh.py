from pathlib import Path
from statistics import mean
import sys
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load
def scores(v):
 return [round(sum((-1)**((j&k).bit_count())*a for j,a in enumerate(v))/4,1) for k in range(1,8)]
for i in range(1,8):
 assert scores([255*((i&j).bit_count()%2==0) for j in range(8)])==[255*(i==k) for k in range(1,8)]
for ver in (30,32):
 for name in ('retained','late'):
  n=f'v{ver}/live/{name}.png'
  if not (here.parent/n).exists():continue
  x=load(n);print(n)
  for b in range(6):
   v=[mean(x[y*600+i] for y in range(j+5,j+11) for i in range(30,570)) for j in range(b*128,b*128+128,16)]
   print(b+1,scores(v))
