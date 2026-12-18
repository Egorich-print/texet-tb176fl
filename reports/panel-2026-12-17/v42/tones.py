from pathlib import Path
from statistics import mean,correlation
import sys
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'v21'))
from edges import load

def levels(z,scale):
 out=[0]*16
 for i in range(16):
  x=round(599.5-(24*i+12)*scale)
  out[i*7%16]=mean(z[x-7:x+8])
 return out

def score(a):
 return round(correlation(range(16),a,method='ranked'),3) if max(a)>min(a) else 0
for scale in (1,1.54):
 assert levels([int((599-x)/scale/24)*7%16 for x in range(600)],scale)==list(range(16))
for name in ('reset','a','b','retained','late'):
 path=f'{Path(__file__).resolve().parent.name}/live/{name}.png'
 if not (root/path).exists():continue
 a=load(path);print(name,'y rho1 rho1.54 mean(12:16)-mean(0:4) levels[0..15]')
 for y in (12,140,268,396,524,652,770):
  z=[mean(a[600*y+j:600*min(790,y+104):600]) for j in range(600)]
  v=levels(z,1.54)
  print(y,score(levels(z,1)),score(v),round(mean(v[-4:])-mean(v[:4]),2),*[round(q,1) for q in v])
