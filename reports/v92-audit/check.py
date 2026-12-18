"""Run from repo root: python3 -B reports/v92-audit/check.py v91p|v92"""
from pathlib import Path
import sys, re, json, hashlib
v=sys.argv[1];assert v in ('v91p','v92')
p=Path('reports/panel-2026-12-17')/v
board=p/('final-board' if v=='v91p' else 'board')
stamp=json.loads((board/'board-image.stamp.json').read_text())
assert stamp['variant']=='ui' and stamp['features']=='rk2918,ebc-window,atag-block,panel-hw,ui-frame,vcom-held'
assert stamp['vcom']['code']==173 and stamp['vcom']['mv']==1730 and stamp['vcom']['measured'] is None
for f in stamp['files']:
    data=(board/f['name']).read_bytes()
    assert len(data)==f['bytes'] and hashlib.sha256(data).hexdigest()==f['sha256']
    print(f['name'],len(data),f['sha256'])
for f in ('home-prev.bin','home-cur.bin','home-expected.pgm'):
    assert (p/f).read_bytes()==(p.parent/'v91'/f).read_bytes()
assert b'probe TPS' in (board/'tb176fl-kernel.bin').read_bytes()
if '--build' in sys.argv:sys.exit(0)
s=(p/'live/panel.txt').read_text()
assert s.count('Some([AD, 00, FA])')==3 and s.count('DMA before')==4
assert s.count('actual=0x0230F01C programmed=0x0230F01C')==4
assert '0x7B0EC708' in s and 'pair_match=true' in s
prev,cur=map(lambda x:int(x,16),re.search(r'home mode=1 .*prev=0x([A-F0-9]+) cur=0x([A-F0-9]+)',s).groups())
assert (prev-cur if v=='v91p' else cur-prev)==0x41a00 and min(prev,cur)%4096==0
rows=[l for l in s.splitlines() if ' regs=[' in l and 'panel: probe ' in l];assert len(rows)==8
for i,l in enumerate(rows):
    page=i//2;after=i%2;count=[64,64,29,54][page];irq=((count & 63)<<9)|0x28
    assert ('ack' if after else 'pre') in l and ('home' if page==3 else 'reset') in l
    w=[int(a,16) for a in l.split('regs=[')[1].strip(']').split(', ')];assert len(w)==16
    expected=[0xe16403,337<<16|20,335<<16|35,629<<16|4,609<<16|8,600<<16|800,0x107c0,0x2580380,0x2580320,0x2580320,0x80024]
    if i==0:
        print('before first GO',l);assert w[9:11]==[0,0] and w[1]==expected[0]
        continue
    assert [w[1],*w[3:9],*w[11:15]]==expected,(l,expected)
    assert w[9:11]==[prev,prev if v=='v92' and i<7 else cur],l
    print(page,'ack' if after else 'pre',' '.join('%02X:%08X'%(j*4,w[j]) for j in (0,1,2,9,10,15)))
    if after:
        assert w[0]==[253,253,113,213][page] and w[2]==(0xd8030000 if page<2 else 0xd0030000) and w[15]==irq,l
        assert 'irq=Some(%X)'%(irq|2) in l
        ns=int(re.search(r'ns=Some[(]([0-9]+)[)]',l)[1]);model=count*4*337*629/72e6*1e9
        print('wait ns',ns,'model',round(model),'delta %',round((ns/model-1)*100,4))
        assert abs(ns/model-1)<.01
assert 'PHOTO home' in s and 'panel: frame done' in s and 'power-key: armed' in s
print('Register and duration checks only. Not a FIFO or optical verdict.')
