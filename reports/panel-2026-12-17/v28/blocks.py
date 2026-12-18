from pathlib import Path
import sys
from statistics import mean,correlation
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v26'))
from cut import profile,load

def template(scale):
 return [int(300<=x<375 or 450<=x<525) for x in (600-(599.5-i)/scale for i in range(600))]

def measure(x):
 def score(z):return [round(correlation(z[25:575],template(s)[25:575]),3) for s in (1,1.56)]
 rows=[]
 for b in range(6):
  a,c=[profile(x,b*128+y) for y in (68,108)]
  z=[u-v for u,v in zip(a,c)];rows.append(z)
  print(b,score(z),[round(mean(z[i-30:i+30]),1) for i in (74,190,307,424,541)])
 z=list(map(mean,zip(*rows)));print('mean',score(z))
if __name__=='__main__':
 for v in range(24,29):
  for name in (['retained','late'] if v==28 else ['retained']):
   n=f'v{v}/live/{name}.png'
   if (here.parent/n).exists():print(n);measure(load(n))
