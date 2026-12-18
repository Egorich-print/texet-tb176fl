from pathlib import Path
import sys
from statistics import mean
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'v21'))
from edges import load
# v31: sync black 0..7, white 8..15 repeated every 64 pixels except padding.
# Test continuous, integer byte stride. A sync pair on every row needs phase stability.
def sync(x,y):
 return sum(x[600*(y+k)+i] for i in range(20,580) for k in (9,10,11,12,13,14))-sum(x[600*(y+k)+i] for i in range(20,580) for k in (1,2,3,4,5,6))
for name in ('retained','late'):
 x=load('v31/live/'+name+'.png')
 for y in (64,128,192,256,320,384,512,640):
  k=max(range(-4,5),key=lambda j:sync(x,y+j));j=y+k
  v=[sum(x[600*(j+t)+i]-x[600*(j+t-8)+i] for t in range(9,15))/6 for i in range(20,580)]
  print(name,y,k,round(mean(v),1),sum(a>40 for a in v))
# Expected sync contrast including every Manchester bit for all starting offsets.
row=bytearray()
for i in range(600):
 for h in range(12):
  row+=bytes(4)+bytes([255])*4
  for bit in f'{h:04b}{i//4:08b}':row+=bytes([0,255] if bit=='0' else [255,0])
 row+=bytes([255])*64
for pitch in (256,*range(285,297),300,320,448):
 # Train on first sync at y=64. Average over central 560 columns.
 a=[sum(row[pitch*i+off] for i in range(20,580))/560 for off in range(640)]
 def delta(o):return mean(a[o+5:o+7])-mean(a[o+1:o+3])
 off=max(range(448),key=delta)
 print(pitch,round(448/pitch,3),off,[round(delta(off+j*32),1) for j in range(6)])
