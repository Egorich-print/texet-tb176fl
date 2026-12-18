from pathlib import Path
from statistics import correlation, pstdev, mean
from PIL import Image,ImageOps,ImageStat
import sys
p=Path(__file__).resolve().parent
sys.path.insert(0,str(p.parent/'v21'))
from edges import rectify
ref=Image.open(p/'home-expected.pgm').convert('L')
boxes=[(23,94,125,124),(23,286,142,316),(23,679,178,709)]
def stripe(im):
    a=im.crop((130,450,670,750)).resize((540,1),Image.Resampling.BOX).tobytes()
    return [a[i]-mean(a[i-20:i+21]) for i in range(20,520)]
def glass(im):
    return Image.frombytes('L',(600,800),rectify(ImageOps.expand(im,(0,20,0,0)),(71,26,754,15,702,850,119,862)))
def ratio(im):
    u,l=[ImageStat.Stat(im.crop((130,y,670,y+300))).mean[0] for y in (90,450)]
    return l/u
def edges(im):
    b=im.tobytes();w=im.width
    return [b[i+2]-t for i,t in enumerate(b) if i%w<w-2]
out=Image.new('L',(1800,800));out.paste(ref)
for i,d in enumerate(['../v86/live','../v86/repeat','../v89/live','../v89/repeat','live']):
    base=Image.open(p/d/'reset.png').convert('L');im=Image.open(p/d/'home.png').convert('L')
    assert base.size==im.size==(800,900)
    g=glass(im)
    if i>=3:out.paste(g,(600*(i-2),0))
    print(i+88,'reset/home sigma, ratio',*[round(x,4) for x in (pstdev(stripe(base)),pstdev(stripe(im)),ratio(im)/ratio(base))])
    for w,left in [(72,320),(72,170),(110,170)]:
        a=edges(ref.crop((320,98,392,121)).resize((w,23)))
        print(w,max((round(correlation(a,edges(g.crop((x,y,x+w,y+23)))),3),x,y) for x in range(left-8,left+9) for y in range(94,108)))
out.save(p/'live/five.png')
