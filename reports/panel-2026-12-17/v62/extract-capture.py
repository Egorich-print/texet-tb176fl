from pathlib import Path
import sys,subprocess
from PIL import Image,ImageStat
p=Path(__file__).resolve().parent/'live'/'capture'
sys.path.insert(0,str(p.parents[4]/'scripts'))
from capture_lines import read_capture
l,c=read_capture(p/'uart.log')
s=[(t,v) for t,v in l[1:-1 if c else None] if v.startswith(('panel:','power-key:'))]
assert any('armed (' in v for t,v in s)
print(*[v for t,v in s if 'mode=1 phases=' in v or 'post-DONE' in v or 'teardown CRU' in v],sep=chr(10))
assert any('crc_cur=0x6C39B23C' in v for t,v in s)
(p/'panel.txt').open('x').write(chr(10).join(f'{t:.3f} {v}' for t,v in s))
reset,=[t for t,v in s if v.startswith("panel: residue: PHOTO reset ")]
a,b,f=[t for t,v in s if v.startswith(('panel: residue: PHOTO pair-a ','panel: residue: PHOTO pair-b ','panel: frame done'))]
d=float((p/'uart.start').read_text())-float((p/'video.start').read_text());print(a,b,f,d)
for name,t in [('reset',reset+5),('a',a+5),('b',b+5),('retained',f+5),('late',f+20)]:
 subprocess.run(['ffmpeg','-v','error','-n','-ss',str(t+d),'-i',str(p/'v62.mp4'),'-vf','crop=700:848:570:226,hflip,vflip','-frames:v','1',str(p/(name+'.png'))],check=True)
 print(name,ImageStat.Stat(Image.open(p/(name+'.png')).convert('L')).mean)
subprocess.run(['ffmpeg','-v','error','-n','-ss',str(b+d-2),'-i',str(p/'v62.mp4'),'-t','20','-an','-c','copy',str(p/'stages.mp4')],check=True)
