from pathlib import Path
from statistics import mean,correlation
import sys
root=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(root/'v21'))
from edges import load
windows=[(40,118),(158,233),(273,349),(389,464),(504,560)]
def contrast(z):
 a,b,c,d,e=[mean(z[i:j]) for i,j in windows]
 return (a+c)/2-b,(c+e)/2-d
def mask(s):return [int(75<=(599-i)/s<150 or 225<=(599-i)/s<300) for i in range(600)]
assert contrast([255*(1-u) for u in mask(1.54)])==(255,255)
for name in ('reset','a','b','retained','late'):
 path=f'{Path(__file__).resolve().parent.name}/live/{name}.png'
 if not (root/path).exists():continue
 x=load(path);print(name)
 for start,stop in [(12,116),(140,244),(268,372),(396,500),(524,628),(652,756),(770,790)]:
  z=[mean(x[j+600*start:600*stop:600]) for j in range(600)]
  print(start,*(round(q,2) for q in contrast(z)),*(round(correlation(z[30:570],mask(s)[30:570]),3) if max(z[30:570])!=min(z[30:570]) else 0 for s in (1,1.54)))
