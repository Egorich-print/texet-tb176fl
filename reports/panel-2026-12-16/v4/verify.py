from pathlib import Path
import hashlib,json
from PIL import Image
p=Path(__file__).parent
s=json.loads((p/'board/board-image.stamp.json').read_text())
assert s['variant']=='ui' and 'vcom-held' in s['features'].split(',') and s['vcom']['code']==173
for f in s['files']:
 b=(p/'board'/f['name']).read_bytes()
 assert len(b)==f['bytes'] and hashlib.sha256(b).hexdigest()==f['sha256']
 print(f['name'],len(b),f['sha256'])
b=(p/'board/our-boot.bin').read_bytes();k=(p/'board/tb176fl-kernel.bin').read_bytes()
assert b[16384:16384+len(k)]==k
im=Image.open(p/'home-expected.pgm');assert im.size==(600,800)
a=(p/'home-cur.bin').read_bytes();assert len(a)==268800
assert all(im.getpixel((x,y))==17*((a[(599-x)*448+y//2]>>(4*(y%2)))&15) for x in range(600) for y in range(800))
assert all(a[i+400:i+448]==bytes([255])*48 for i in range(0,len(a),448))
im.save(p/'reference.png'); print('480000 px OK; 600 tails OK; same as v3:',a==(p.parent/'v3/home-cur.bin').read_bytes())
