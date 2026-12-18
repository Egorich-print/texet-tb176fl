from pathlib import Path
import sys,subprocess
from PIL import Image,ImageStat
p=Path(__file__).resolve().parent/'repeat'
sys.path.insert(0,str(p.parents[3]/'scripts'))
from capture_lines import read_capture
l,c=read_capture(p/'uart.log')
s=[(t,v) for t,v in l[1:-1 if c else None] if v.startswith(('panel:','power-key:'))]
assert any('armed (' in v for t,v in s)
print(*[v for t,v in s if 'mode=1 phases=' in v or 'post-DONE' in v or 'teardown CRU' in v],sep=chr(10))
assert any('crc_cur=0x7B0EC708' in v for t,v in s)
(p/'panel.txt').open('x').write(chr(10).join(f'{t:.3f} {v}' for t,v in s))
reset,=[t for t,v in s if v.startswith("panel: residue: PHOTO reset ")]
b,f=[t for t,v in s if v.startswith(('panel: residue: PHOTO home ','panel: frame done'))]
d=float((p/'uart.start').read_text())-float((p/'video.start').read_text());print(reset,b,f,d);assert reset<b and 9.8<f-b<10.2
for name,t in [('reset',reset+5),('home',b+5),('retained',f+5),('late',f+20)]:
 subprocess.run(['ffmpeg','-v','error','-n','-ss',str(t+d),'-i',str(p/'v86.mp4'),'-vf','crop=800:900:510:180,hflip,vflip','-frames:v','1',str(p/(name+'.png'))],check=True)
 print(name,ImageStat.Stat(Image.open(p/(name+'.png')).convert('L')).mean)
subprocess.run(['ffmpeg','-v','error','-n','-ss',str(b+d-4),'-i',str(p/'v86.mp4'),'-t','20','-an','-c','copy',str(p/'stages.mp4')],check=True)
