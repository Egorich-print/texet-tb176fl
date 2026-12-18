from pathlib import Path
import sys
from statistics import mean,correlation
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v22'))
from check import b,profile,load

def compare(a,z):
 def vec(x):
  c=profile(x)
  # Drop common horizontal edges; keep signed, position-specific transitions.
  return [[v-mean(row) for v in row] for row in zip(*c)]
 u,v=vec(a),vec(z)
 def r(d,lo=64,hi=690):
  return correlation(sum(u[lo:hi],[]),sum(v[lo+d:hi+d],[]))
 scores={k:r(k) for k in range(-63,65)}
 print('top',sorted(scores.items(),key=lambda i:-i[1])[:4], 'fixed',scores[0],'moved',scores[19])
 print('blocks',[(j,round(r(0,j,j+100),3),round(r(19,j,j+100),3)) for j in range(35,636,100) if any(any(t) for t in u[j:j+100]) and all(any(any(t) for t in v[j+d:j+d+100]) for d in [0,19])])
 return max(scores,key=scores.get)
if __name__=='__main__':
 assert compare(b,b[:600]*19+b[:-19*600])==19
 assert compare(b,b)==0
 if (here/'live/retained.png').exists():print('physical best',compare(load('v22/live/retained.png'),load('v23/live/retained.png')))
