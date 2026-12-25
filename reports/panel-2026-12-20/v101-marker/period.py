from PIL import Image,ImageFilter
from pathlib import Path
from statistics import mean
from math import pi
from cmath import exp
import sys
root=Path(sys.argv[1])
def field(name):
    p=Image.open(root/name).convert('L').filter(ImageFilter.BoxBlur(2))
    def at(x,y):
        u=x/600;v=y/800;t=v/(.86+.14*v)
        return p.getpixel((round((74+657*u)*(1-t)+(121+568*u)*t),round((46+3*u)*(1-t)+(846-9*u)*t)))
    return [[at(x,y) for x in range(10,590,2)] for y in range(10,790,2)]
def power(row):
    m=mean(row)
    def test(period):
        z=sum((v-m)*exp(4j*pi*i/period) for i,v in enumerate(row))
        return round(abs(z)/len(row),4),period
    return max(map(test,range(8,66))), max(map(test,range(37,42))), max(map(test,range(47,52)))
for f in ['reset.png','active.png','late.png']:
    a=field(f)
    for i in [0,100,200,290]:
        area=a[i:i+100]
        for axis,lines in [('x',list(zip(*area))),('y',area)]:
            v=[mean(abs(x-y) for x,y in zip(r,s)) for r,s in zip(lines,lines[2:])]
            print(f,i,axis,round(mean(v),2),power(v))
