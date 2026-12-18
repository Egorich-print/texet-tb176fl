from pathlib import Path
from statistics import correlation,mean,pstdev
from subprocess import check_output,Popen,PIPE
from PIL import Image,ImageStat
p=Path(__file__).resolve().parent/'repeat'
clip=str(p/'stages.mp4')
ts=check_output(['ffprobe','-v','error','-select_streams','v','-show_entries','frame=best_effort_timestamp_time','-of','csv=p=0',clip],text=True)
pts=[float(t.split(',')[0]) for t in ts.splitlines() if t.strip()]
def profile(im):
    row=list(im.crop((130,450,670,750)).resize((540,1),Image.Resampling.BOX).get_flattened_data())
    return [row[i]-sum(row[i-20:i+21])/41 for i in range(20,520)]
ref=profile(Image.open(p/'home.png').convert('L'))
proc=Popen(['ffmpeg','-v','error','-xerror','-i',clip,'-vf','crop=800:900:510:180,hflip,vflip','-pix_fmt','rgb24','-fps_mode','passthrough','-f','rawvideo','-'],stdout=PIPE)
print('frame pts upper lower left_rim right_rim stripe_sd r_home')
rgb=Image.open(p/'home.png').convert('RGB').tobytes()
matches=[]
for i,t in enumerate(pts):
    b=proc.stdout.read(800*900*3)
    im=Image.frombytes('RGB',(800,900),b).convert('L')
    v=profile(im)
    if b==rgb:matches.append((i,t))
    levels=[ImageStat.Stat(im.crop(box)).mean[0] for box in [(130,90,670,390),(130,450,670,750),(25,100,55,600),(767,100,785,600)]]
    print(i,t,*[round(x,3) for x in levels],round(pstdev(v),3),round(correlation(v,ref),4) if pstdev(v) else 'NA')
assert not proc.stdout.read() and proc.wait()==0 and len(matches)==1
print(len(pts),matches,file=__import__('sys').stderr)
