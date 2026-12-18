from statistics import mean
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v26'))
from cut import profile,load

def shape(x):
 for b in range(7):
  z=profile(x,128*b+8)
  controls=round(mean(profile(x,b*128+68)[30:570]),1) if b<6 else None
  print(b,controls,[round(mean(z[j:k]),1) for j,k in [(40,118),(158,233),(273,349),(389,464),(504,560)]])
for path in ['v24/live/retained.png','v34/live/retained.png','v34/live/late.png']:
 if (Path(__file__).resolve().parents[1]/path).is_file():
  print(path);shape(load(path))
