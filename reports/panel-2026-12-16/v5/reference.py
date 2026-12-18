from pathlib import Path
import sys
p=Path(__file__).resolve().parent
sys.path.insert(0,str(p.parent/'optical'))
from pair import patterns
for name,r in zip(('white','pair-a','pair-b'),(bytes([255])*480000,*patterns())):
    assert len(r)==480000 and set(r)<={0,255}
    data=bytearray([255])*268800
    for i,c in enumerate(r):
        y,x=divmod(i,600)
        if not c:
            data[(599-x)*448+y//2] &= 15 if y%2 else 240
    print(name,len(data))
    (p/(name+'.bin')).write_bytes(data)
    (p/(name+'.pgm')).write_bytes(b'P5\n600 800\n255\n'+r)
