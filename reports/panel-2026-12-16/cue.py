"""Local camera only; watches a NEW uart-capture file. No serial or loader access."""
from pathlib import Path
import sys, subprocess, time
sys.path.insert(0, 'scripts')
from capture_lines import read_capture

out=Path(sys.argv[1])
out.mkdir()
log=out/'uart.log'
mock=sys.argv[2:]==['--synthetic']
def snap(name):
    start=time.time()
    subprocess.run(['ffmpeg','-nostdin','-loglevel','error','-f','avfoundation','-framerate','30','-video_size','1920x1080','-i','Full HD webcam:none','-ss','2','-frames:v','1',str(out/(name+'.png'))],timeout=9,check=True)
    print(name,start,time.time(),flush=True)

def cues():
    lines,cut=read_capture(log)
    return [(t,s) for t,s in (lines[:-1] if cut else lines)[1:] if s.startswith('panel: residue: PHOTO ')]

snap('before')
if mock:
    with log.open('x') as f:
        for i,b in enumerate([b'test\n' + b'panel: residue: PHO',b'TO home ',b'synthetic\n']):
            f.write(f'[{i:9.3f}s] '+b.hex(' ')+' | ...|\n'); f.flush()
            assert bool(cues()) == (i==2)
end=time.monotonic()+240
seen=[]
while time.monotonic()<end:
    if log.exists():
        for t,line in cues():
            name=line.split()[3]
            if name in seen: continue
            if not mock and name!=['reset','home'][len(seen)]: raise SystemExit('unexpected cue')
            print('synthetic' if mock else 'live',t,line,time.time(),flush=True)
            snap(name); seen.append(name)
            if name=='home':
                time.sleep(2); snap('stable'); sys.exit(0)
    time.sleep(.1)
raise SystemExit('missing cues')
