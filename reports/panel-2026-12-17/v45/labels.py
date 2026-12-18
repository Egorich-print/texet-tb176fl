from PIL import Image
from statistics import correlation, mean
from pathlib import Path
import sys
p=Path(__file__).resolve().parent
sys.path.insert(0,str(p.parent/'v21'))
from edges import load
im=Image.open(p/'home-expected.pgm')
labels=[(100,100,56,18),(292,36,106,22),(687,47,140,18)]
def ref(src,dst,w,h):
 return [(round(599-(367-x)*1.54),dst+y,int(im.getpixel((28+x,src+y))>=128)) for y in range(h) for x in range(w)]
refs=[ref(*a) for a in labels]
def score(a,r,dx,dy):
 v=[a[x+dx+600*(y+dy)] for x,y,_ in r];t=[k for _,_,k in r]
 return correlation(v,t) if min(v)!=max(v) else 0
for n in ('a','b','retained','late'):
 a=load(p.name+'/live/'+n+'.png')
 print(n)
 for i in range(6):
  row=[]
  for r in refs:
   s,dx,dy=max((score(a,r,x,y+128*i),x,y) for x in range(-12,3) for y in range(-4,3))
   light,dark=([a[x+dx+600*(y+dy+128*i)] for x,y,k in r if k==v] for v in (1,0))
   row.append((round(s,2),round(mean(light)-mean(dark),1),dx,dy))
  print(i,row)
