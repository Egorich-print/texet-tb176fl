from pathlib import Path
import sys
from statistics import mean
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v26'))
from cut import profile,load

pred=(132,249,366,483)
def steps(z):
 def jump(i):return mean(z[i+4:i+40])-mean(z[i-40:i-4])
 out=[]
 for n,p in enumerate(pred):
  sign=(-1)**n
  k=max(range(p-32,p+33),key=lambda i:sign*jump(i))
  out.append((k,round(jump(k),1),round(jump(p),1)))
 return out

def measure(x):
 a,b,c,d=[profile(x,y) for y in (324,364,304,344)]
 for label,z in [('324',a),('-364',[-u for u in b]),('difference',[u-v for u,v in zip(a,b)]),('control',[u-v for u,v in zip(c,d)])]:
  print(label,steps(z))
  print('fixed central means', [round(mean(z[i-30:i+30]),1) for i in (74,190,307,424,541)])
if __name__=='__main__':
 z=[10*sum(i>=k for k in pred)%20 for i in range(600)]
 assert [u[2] for u in steps(z)]==[10,-10,10,-10]
 for v in range(24,28):
  n=f'v{v}/live/retained.png'
  if (here.parent/n).exists():print(v);measure(load(n))
