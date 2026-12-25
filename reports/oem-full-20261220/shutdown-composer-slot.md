# Выключение: слот +38h и поиск PNG

OEM v1.0, локальные Evidence IDs. ELF Thumb, адреса hex. Продолжение [JNI](shutdown-composer-call.md).

**SFS1.** В libsurfaceflinger_client.so SHA-256 3886bab94369e84b02cb3f27a025b7fffadfdc4857655832becaf8eacb4d5e93 таблица BpSurfaceComposer 19358, первая адресная точка после трёх слов 19364. Слот +38h → 1939C → 11053. В 11052–110A6 записываются token и int32, затем через +14h вызывается Binder с кодом 12 и flags=0, читается int32 ответа. Код 12 не равен аргументу 2/3 или коду 23 у IPowerManager. Это путь прокси, не доказательство его использования вместо локального вызова.

**SFS2.** В libsurfaceflinger.so SHA-256 9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b таблица SurfaceFlinger 2E770, адресная точка 2E77C, слот 2E7B4 → 26D21. Код 26D20 выделяет 48 Б, сохраняет объект +24h, команду +28h, начальный результат −1 по +2Ch. После вызова 241AA на 26D7A при нуле берётся поле +2Ch, иначе возвращается результат вызова. Семантика ожидания внутри 241AA и диспетчеризация Bn ещё не проверены.

**SFS3.** Строки 29FD6, 29FEF, 2A009, 2A042; далее строка build.prop, SHA-256 framework-res.apk и совпадения по окончаниям имён внутри него (SHA и размеры IHDR). Наличие не доказывает выбор файла для конкретного аргумента, показ или ожидание EBC.

~~~text
[b'images/standby_texet.png', b'images/shutdown_texet.png', b'images/nopower__.png', b'ro.shutdown.with.picture']
[b'ro.shutdown.with.picture=1']
cf4195faf6c46476be826b21ae56b456e681eab204b2ee08b640a52c33edb74d
assets/images/nopower__.png 7c99f82a43366ffd9615125c88f13d477df47c9e029261623c328c8243ecbb91 (800, 600)
assets/images/shutdown_texet.png c5c72adb64b8636f67f69e20054c5b06f01922ad73cf33908277ff4b0bb3bfed (800, 600)
assets/images/standby_texet.png d2876f0fc97bc45da29feb1ad217dcdbd1dde30943e833fb25e40e73373502b4 (800, 600)
~~~

## Воспроизведение из корня проекта
~~~bash
python3 -B - <<'PY'
import sys,io,hashlib
from unittest.mock import patch
from pathlib import Path
sys.path[:0]=['tools/kernel-recover','scratch/oem-full-20261220/libindex'];from ext3 import Ext3
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x1053e40);s=f.read(145369088)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(s)=='d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2'
with patch('builtins.open',return_value=io.BytesIO(s)):fs=Ext3('system')
import struct,capstone as c,re,zipfile
for path,V,l,h,name in [('lib/libsurfaceflinger_client.so',0x19358,0x11052,0x110a8,b'_ZTVN7android17BpSurfaceComposerE'),('lib/libsurfaceflinger.so',0x2e770,0x26d20,0x26d94,b'_ZTVN7android14SurfaceFlingerE')]:
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b))
 u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
 rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
 assert [u(j+4) for j in range(u(sym+16),u(sym+16)+u(sym+20),16) if z(st+u(j))==name]==[V]
 assert u(V+4)==u(V+8)==0 and u(V+12+56)==l+1
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):
  t=i.op_str;x=int(t[1:],16) if t.startswith('#0x') else 0
  if x and u(x)==0x46c04778:x+=4
  print(hex(i.address),i.mnemonic,rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095),t))
print([z(x) for x in (0x29fd6,0x29fef,0x2a009,0x2a042)])
print([l for l in fs.read(fs.inode(fs.lookup('build.prop'))).splitlines() if b'shutdown' in l])
a=fs.read(fs.inode(fs.lookup('framework/framework-res.apk')));print(sha(a))
with zipfile.ZipFile(io.BytesIO(a)) as apk:
 for f in apk.namelist():
  if f.endswith(('standby_texet.png','shutdown_texet.png','nopower__.png')):
   data=apk.read(f);print(f,sha(data),struct.unpack_from('>II',data,16))
PY
~~~
