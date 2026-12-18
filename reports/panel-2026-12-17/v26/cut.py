from pathlib import Path
from statistics import mean
import sys
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load

def profile(x,y):
 def avg(i,a,b):return mean(x[j*600+i] for j in range(y+a,y+b))
 return [(avg(i,-6,-3)+avg(i,14,17))/2-avg(i,3,8) for i in range(600)]
def cut(a):
 # Least squares split with at least 60 pixels of support on either side.
 p=[0.0]
 for u in a:p.append(p[-1]+u)
 def delta(i):return (p[580]-p[i])/(580-i)-(p[i]-p[20])/(i-20)
 k=max(range(80,521),key=lambda i:delta(i)**2*(580-i)*(i-20))
 return k, round(delta(k),1)
if __name__=='__main__':
 for k in (130,195,280,450):assert cut([0]*k+[10]*(600-k))==(k,10)
 for v in (24,25,26):
  n=f'v{v}/live/retained.png'
  if not (here.parent/n).exists():continue
  x=load(n);a,b=[profile(x,y) for y in (324,364)];print(v,cut(a),cut(b),cut([u-w for u,w in zip(a,b)]))
  for y in (304,324,344,364,452,748):
   z=profile(x,y);print(y,[round(mean(z[i:i+50]),1) for i in range(0,600,50)])
