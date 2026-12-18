from pathlib import Path
from subprocess import check_output
from PIL import Image
from hashlib import sha256
root=Path(__file__).resolve().parents[1]
import sys
sys.path.insert(0,str(root/'v21'))
from edges import load,profile,lag
for v in ('v7/live.3z4v7h','v9/live'):
    p=root/v
    clip=str(p/'stages.mp4')
    pts=list(map(float,check_output(['ffprobe','-v','error','-select_streams','v','-show_entries','frame=best_effort_timestamp_time','-of','default=nk=1:nw=1',clip]).split()))
    ff=['ffmpeg','-v','error','-xerror','-i',clip]
    hashes=[s.split(',')[-1].strip() for s in check_output(ff+['-pix_fmt','rgb24','-fps_mode','passthrough','-f','framehash','-hash','sha256','-'],text=True).splitlines() if not s.startswith('#')]
    assert len(pts)==len(hashes)
    print(v,len(pts))
    for name in ('reset','home'):
        h=sha256(Image.open(p/(name+'.png')).convert('RGB').tobytes()).hexdigest()
        assert hashes.count(h)==1
        print(name,h,[(i,pts[i]) for i,z in enumerate(hashes) if z==h])
    raw=check_output(ff+['-vf','crop=380:600:720:340,scale=1:1:flags=area,format=gray','-fps_mode','passthrough','-f','rawvideo','-'])
    assert len(raw)==len(pts)
    print('changes',[(round(pts[i],3),raw[i-1],raw[i]) for i in range(1,len(raw)) if abs(raw[i]-raw[i-1])>=12][:50])
    for name in ('reset','home','reference'):
        a=load(v+'/'+name+'.png') if name!='reference' else Image.open(p.parent/'home-expected.pgm').convert('L').tobytes()
        assert len(a)==480000
        channels=profile(a)
        peak=max(range(115,142),key=lambda k:lag(channels,k))
        print(name,'peak',peak,'r',round(lag(channels,peak),4),'lags 96,128,160',*[round(lag(channels,k),4) for k in (96,128,160)])
