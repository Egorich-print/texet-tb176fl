from statistics import correlation,mean
import sys
sys.path.insert(0,'../v21')
from edges import load
for name in ('b','retained','late'):
 a,b=[load(f'v{v}/live/{name}.png') for v in (43,44)]
 for y,w,h in [(14,90,18),(50,167,22),(94,218,18)]:
  def profile(im):
   return [mean(im[x+600*(y-3):x+600*(y+h):600]) for x in range(600)]
  u,v=profile(a),profile(b)
  def score(d):return round(correlation(u[174:174+w],v[174-d:174+w-d]),3)
  print(name,y,max((score(d),d) for d in range(0,171)),score(151),score(98))
