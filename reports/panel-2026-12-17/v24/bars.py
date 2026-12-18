from pathlib import Path
from statistics import mean,median
import sys
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load

def matrix(x):
 # Local contrast against the two white gaps, avoiding edges by 3 pixels.
 rows=[mean(x[i+40:i+560]) for i in range(0,len(x),600)]
 def contrast(y):
  return min(mean(rows[y-6:y-3]),mean(rows[y+14:y+17]))-mean(rows[y+3:y+8])
 return [[round(contrast(128*d+8+20*s),1) for s in range(6)] for d in range(6)]
if __name__=='__main__':
 ref=b''.join(bytes([0 if y//148<6 and 8<=y%148<20 else 255])*600 for y in range(800))
 assert matrix(ref)==[[255*(s==d) for s in range(6)] for d in range(6)]
 for name in ['v10/live/b.png','v21/live/retained.png','v22/live/retained.png','v23/live/retained.png','v24/live/retained.png']:
  if (here.parent/name).exists():
   a=matrix(load(name));print(name, 'max off-diagonal',max(a[d][s] for s in range(6) for d in range(6) if s!=d));print(*a,sep=chr(10))
