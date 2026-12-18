from pathlib import Path
from statistics import mean
import sys
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load

def halves(x,y):
 def contrast(l,r):
  def avg(a,b):return mean(mean(x[j*600+l:j*600+r]) for j in range(y+a,y+b))
  return round(min(avg(-6,-3),avg(14,17))-avg(3,8),1)
 return contrast(40,280),contrast(320,560)
if __name__=='__main__':
 for v in [24,25]:
  n=f'v{v}/live/retained.png'
  if (here.parent/n).exists():
   x=load(n);print(v,[(y,halves(x,y)) for y in (304,324,344,364,452,748)])
