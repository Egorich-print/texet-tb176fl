from PIL import Image
from statistics import correlation, mean
from pathlib import Path
import sys
p=Path(__file__).resolve().parent
sys.path.insert(0,str(p.parent/'v21'))
from edges import load
im=Image.open(p/'home-expected.pgm')
labels=[(100,14,56,18),(292,50,106,22),(687,94,140,18)]
def ref(src,dst,w,h):
 return [(round(599-(367-x)*1.54),dst+y,int(im.getpixel((28+x,src+y))>=128)) for y in range(h) for x in range(w)]
refs=[ref(*a) for a in labels]
def score(a,r,dx,dy):
 v=[a[x+dx+600*(y+dy)] for x,y,_ in r];t=[k for _,_,k in r]
 return correlation(v,t) if min(v)!=max(v) else 0
for n in ('a','b','retained','late'):
 a=load(p.name+'/live/'+n+'.png')
 # Register once on first word; other words and blocks held out.
 s,dx,dy=max((score(a,refs[0],x,y),x,y) for x in range(-14,15) for y in range(-4,5))
 print(n,dx,dy)
 for i in range(6):print(i,*[round(score(a,r,dx,dy+128*i),3) for r in refs])
