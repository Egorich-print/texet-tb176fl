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
out=Image.new('L',(1800,800));out.paste(ref)
profiles={}
for i,d in enumerate(['../v89/repeat','live']):
    for stage in ['reset','home','retained']:
        im=Image.open(p/d/(stage+'.png')).convert('L');assert im.size==(800,900)
        v=stripe(im);profiles[d,stage]=v
        if stage=='reset':base=ratio(im)
        print(d,stage,'sigma',round(pstdev(v),3),'lower/upper normalized',round(ratio(im)/base,4))
        if stage=='home':
            g=glass(im);out.paste(g,(600*(i+1),0))
            for box in boxes:
                a=ref.crop(box).tobytes();b=g.crop(box).tobytes()
                print(box,'sd ref,photo,r',round(pstdev(a),2),round(pstdev(b),2),round(correlation(a,b),3))
    print('reset/home,home/retained',*[round(correlation(profiles[d,a],profiles[d,b]),4) for a,b in [('reset','home'),('home','retained')]])
for s in ('reset','home','retained'):
    print(s,'between runs r',round(correlation(profiles['../v89/repeat',s],profiles['live',s]),4))
out.save(p/'live/comparison.png')
