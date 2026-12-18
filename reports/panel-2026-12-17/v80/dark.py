from contextlib import redirect_stdout
from io import StringIO
from subprocess import check_output
with redirect_stdout(StringIO()):
    from calibrate import p,Image,corners,rectify,coeff,angle,mean
for version in (81,80):
    root=p.parent/f'v{version}/live'
    im=Image.open(root/'retained.png').convert('L')
    cs=corners(im,.5)
    def read(im):
        a=rectify(im,cs)
        def band(y):
            return coeff([sum(a[600*j+x]-a[600*(j+8)+x] for j in range(y+1,y+5))/4 for x in range(600)],12.24)
        return [band(y) for y in (52,179,211,20,90,120,145,245,275,305,335,365)]
    ref=read(im)
    for t in (3,5,7,9,16):
        b=check_output(['ffmpeg','-v','error','-ss',str(t),'-i',str(root/'stages.mp4'),'-t','1.5','-vf','crop=760:868:530:212,hflip,vflip,extractplanes=y','-fps_mode','passthrough','-f','rawvideo','-'])
        n=760*868
        assert len(b)%n==0 and len(b)//n>=15
        frames=[Image.frombytes('L',(760,868),b[i:i+n]) for i in range(0,len(b),n)]
        level=mean(sum(k*v for k,v in enumerate(f.histogram()))/n for f in frames)
        assert (level<40)==(t<16)
        gain=8 if t<16 else 1
        lut=[min(255,max(0,(k-8)*gain)) for k in range(256)]
        z=[sum(u)/len(frames)/gain for u in zip(*(read(f.point(lut)) for f in frames))]
        print(version,t,len(frames),round(level,2),'amp',*[round(abs(a),4) for a in z[:3]],'max control',round(max(map(abs,z[3:])),4),'vs retained deg',*[angle(a,r) for a,r in zip(z[:3],ref)])
