from pathlib import Path
from statistics import correlation, mean
import sys
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load
ref=load('v29/live/retained.png')
def region(x,b):return [x[j*600+i] for j in range(32+b*128,98+b*128) for i in range(190,410)]
for v in (28,29,30):
 for name in ('retained','late'):
  n=f'v{v}/live/{name}.png'
  if not (here.parent/n).exists():continue
  x=load(n);print(n,[(round(correlation(region(ref,0),region(x,b)),3),round(mean(region(x,b)),1)) for b in range(6)])
  print('upper ink bounds',[(min(xs),max(xs)) if xs else None for b in range(2) for xs in [[i for i in range(100,520) if sum(x[j*600+i]<155 for j in range(32+b*128,98+b*128))>=10]]])
