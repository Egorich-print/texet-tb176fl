from pathlib import Path
from statistics import mean
import sys
p=Path(__file__).resolve().parent
sys.path.insert(0,str(p.parent/'v21'))
from edges import load
centers=[round(599-(48*i+24)*1.54) for i in range(8)]
def matrix(a,dy=-1):
 def sample(y,x):return mean(a[600*j+i] for j in range(y+dy+2,y+dy+6) for i in range(x-16,x+17))
 def contrast(y):return mean((-1)**i*(sample(y,x)-sample(y+8,x)) for i,x in enumerate(centers))
 return [[round(contrast(128*b+104-20*k),1) for k in range(6)] for b in range(6)]
if __name__=='__main__':
 a=bytearray([136])*480000
 for k in range(6):
  for y in range(16):
   for x in range(600):a[600*(108*k+104+y)+x]=255*int(((599-x)//(48*1.54))%2==(y//8 ^ (k in (0,5))))
 assert matrix(a,0)==[[255*(k==b)*(-1 if k in (0,5) else 1) for k in range(6)] for b in range(6)]
 for version,n in [(48,'retained')]+[(int(p.name[1:]),s) for s in ('reset','a','b','retained','late')]:
  path=f'v{version}/live/{n}.png'
  if not (p.parent/path).exists():continue
  a=load(path);print(version,n)
  for row in matrix(a):print(*row)
