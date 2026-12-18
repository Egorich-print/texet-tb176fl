from pathlib import Path
from statistics import mean,correlation
import sys
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'v26'))
from cut import profile,load

def score(a,b):
 p=[int(75<=(599-j)/1.54<150 or 225<=(599-j)/1.54<300) for j in range(30,570)]
 def gap(z):return mean(u for u,k in zip(z,p) if k)-mean(u for u,k in zip(z,p) if not k)
 z=[u-v for u,v in zip(a,b)]
 return round(gap(a),2),round(-gap(b),2),round(correlation(z,p),3) if max(z)!=min(z) else 0
for name in ('retained','late'):
 for v in (30,31,32,33,34,35,36,37,38,39):
  path=f'v{v}/live/{name}.png'
  if not (root/path).exists():continue
  x=load(path)
  print(name,v,[score(*(profile(x,b*128+k)[30:570] for k in (44,104))) for b in range(6)])
