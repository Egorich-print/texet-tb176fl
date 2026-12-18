from pathlib import Path
from statistics import median
from subprocess import check_output
root=Path(__file__).resolve().parents[1]
for v in (21,55,73,75,76):
    p=str(root/f'v{v}/live/stages.mp4')
    pts=list(map(float,check_output(['ffprobe','-v','error','-select_streams','v','-show_entries','frame=best_effort_timestamp_time','-of','default=nk=1:nw=1',p]).split()))
    raw=check_output(['ffmpeg','-v','error','-xerror','-i',p,'-vf','scale=96:54:flags=area,format=gray','-fps_mode','passthrough','-f','rawvideo','-'])
    assert len(raw)==len(pts)*96*54
    def box(i,x0,x1):
        return sum(sum(raw[i*5184+j*96+x0:i*5184+j*96+x1]) for j in range(17,47))/(30*(x1-x0))
    rows=[(t,box(i,36,55),box(i,6,20),box(i,74,88)) for i,t in enumerate(pts)]
    k=max(range(1,len(rows)),key=lambda i:rows[i][1]-rows[i-1][1])
    print(v,'largest rise clip PTS, glass, left, right')
    for r in rows[k-2:k+4]:print(*(round(x,3) for x in r))
    for a,b in [(-3,-1),(2,4)]:
        sample=[r for r in rows if a<=r[0]-pts[k]<b]
        if sample:print(a,b,len(sample),*[round(median(z),2) for z in list(zip(*sample))[1:]])
