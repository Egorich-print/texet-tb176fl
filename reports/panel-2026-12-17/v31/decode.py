from pathlib import Path
import sys
from statistics import median
here=Path(__file__).resolve().parent
sys.path.insert(0,str(here.parent/'v21'))
from edges import load

def decode(v):
 if sum(v[9:15])-sum(v[1:7])<120:return None
 code=0
 for j in range(16,64,4):
  delta=v[j]+v[j+1]-v[j+2]-v[j+3]
  if abs(delta)<16:return None
  code=code*2+int(delta>0)
 if code>>8<12 and code%256<150:return code>>8,code%256

def scan(x,s,dy):
 a=[]
 for i in range(20,580):
  v=[sum(x[600*j+i-1:600*j+i+2])/3 for j in range(s*64+dy,s*64+dy+64)]
  z=decode(v)
  if z:a.append((i,*z))
 return a
if __name__=='__main__':
 for s in range(12):
  for g in range(150):
   v=[0]*8+[255]*8
   for c in f'{s:04b}{g:08b}':v+=([0,0,255,255] if c=='0' else [255,255,0,0])
   assert decode(v)==(s,g)
 for ver in (30,31):
  n=f'v{ver}/live/retained.png'
  if not (here.parent/n).exists():continue
  x=load(n);print(n)
  for s in range(12):
   dy,a=max(((k,scan(x,s,k)) for k in range(max(-4,-s*64),5)),key=lambda t:len(t[1]))
   print(s,dy,len(a),a[::max(1,len(a)//5)][:5])
