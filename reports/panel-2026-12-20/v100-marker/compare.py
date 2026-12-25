from PIL import Image,ImageStat
from pathlib import Path
from statistics import correlation
root=Path('scratch/panel/m100.rt1toU')
b=Path('reports/panel-2026-12-20/opt-markers-03/marker-400.bin').read_bytes()
def sample(name):
    im=Image.open(root/name).convert('L')
    def cell(x,y):
        u=(x+.5)/30; v=(y+.5)/40
        t=v/(.86+.14*v)
        a=round((74+657*u)*(1-t)+(121+568*u)*t)
        h=round((46+3*u)*(1-t)+(846-9*u)*t)
        return ImageStat.Stat(im.crop((a-3,h-3,a+4,h+4))).mean[0]
    return [[cell(x,y) for x in range(30)] for y in range(40)]
w=sample('reset.png')
for file in ('active.png','late.png'):
    z=sample(file)
    for step in (400,448):
        scores=[]
        for fx in (0,1):
            for fy in (0,1):
                values=[];expected=[]
                for i in range(26):
                    for j in range(40):
                        x=29-i if fx else i;y=39-j if fy else j
                        values.append(z[y][x]/w[y][x]);expected.append(b[(20*i+10)*step+10*j+5])
                scores.append(round(correlation(values,expected),4))
        print(file,step,scores)
        for start in (0,20):
            scores=[]
            for fx in (0,1):
                for fy in (0,1):
                    pairs=[]
                    for i in range(26):
                        for y in range(start,start+20):
                            x=29-i if fx else i
                            j=39-y if fy else y
                            pairs.append((z[y][x]/w[y][x],b[(20*i+10)*step+10*j+5]))
                    scores.append(round(correlation(*zip(*pairs)),4))
            print('half',start,scores)
