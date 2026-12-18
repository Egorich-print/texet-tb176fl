from pathlib import Path
import sys
from itertools import permutations
from statistics import mean,correlation
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load, profile, patterns, m
src=patterns()[1]
order=(3,0,5,2,1,4)
b=bytes(src[max(y-7,0)*600+order[x//100]*100+x%100] for y in range(800) for x in range(600))
def crc(frame):
 c=0
 for v in frame:
  c^=v<<24
  for _ in range(8): c=((c<<1)^(0x04c10db7 if c>>31 else 0))&0xffffffff
 return '%08X'%c
raw=bytearray([255])*268800
assert crc(raw)=='43649559'
for x in range(600):
 for y in range(0,800,2):raw[(599-x)*448+y//2]=b[y*600+x]&15|b[(y+1)*600+x]&240
print('B CRC',crc(raw))
def center(a):
 overall=mean(sum(a,[]));cols=list(map(mean,zip(*a)))
 return [v-mean(r)-u+overall for r in a for u,v in zip(cols,r)]
mask=center([[int(src[y*600+x]!=src[(y-1)*600+x]) for x in range(50,600,100)] for y in range(100,800,100)])
def test(name,x):
 c=profile(x)
 def observed(shift):
  return center([[mean(abs(c[x][y+d-22]) for x in range(j*3,j*3+3) for y in range(128+(k+shift)%128,768,128) for d in (-2,-1,0)) for j in range(6)] for k in range(100,800,100)])
 obs=observed(7)
 def score(p,o=obs):return 0 if max(o)==min(o) else correlation(o,[mask[k+j] for k in range(0,42,6) for j in p])
 target=score(order);old=score(range(6),observed(0));rank=sum(score(p)>=target for p in permutations(range(6)))
 print(name,'target',round(target,4),'old',round(old,4),'rank',rank,'/720', 'match',target>old and target>0 and rank<=36)
 return target>old and target>0 and rank<=36
if __name__=='__main__':
 assert test('synthetic',b)
 for n in ('v8/live/123.png','v10/live/b.png','v21/live/retained.png','v22/live/retained.png'):
  if (here.parent/n).exists():test(n,load(n))
