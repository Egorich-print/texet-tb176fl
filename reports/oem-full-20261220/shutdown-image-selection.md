# SurfaceFlinger: выбор изображения выключения и запрос EPD 8

OEM v1.0, Evidence IDs локальные. Адреса hex в libsurfaceflinger.so Thumb, SHA-256 в проверке. [Обработчик сообщения](shutdown-message-wait.md), [ресурсы и build.prop](shutdown-composer-slot.md).

**SFI1.** В 2487C команда в r7. На 248B4–248EE для 2 читается ro.shutdown.with.picture (резерв 0, build.prop содержит 1); при atoi=0 загрузчик и paint пропускаются. Для 3 переход к 248DC без проверки свойства. В обоих разрешённых случаях 248E0 вызывает 2449C с неизменным номером. Для 1 сразу устанавливается признак рисования, без вызова 2449C из этой ветви; для остальных номеров признак сброшен. Поэтому ветвь standby внутри загрузчика не доказывает загрузку этого файла именно при команде 1.

**SFI2.** В 2449C после addDefaultAssets сначала 244B8 → 23DA4 → SkImageDecoder::DecodeFile для /data/misc/advt.png. Ненулевой ответ ведёт к возврату 0 на 2452A, минуя выбор встроенного ресурса. При нуле для 1/2/3 выбираются соответственно images/standby_texet.png, images/shutdown_texet.png, images/nopower__.png. AssetManager::open на 244E6 с аргументом режима 3; null → −19. При ненулевом объекте 24512 вызывает DecodeMemory, не проверяет его результат и после освобождения возвращает 0. Поэтому даже нулевой ответ загрузчика не гарантирует корректную картинку. Существование файла в /data на книге не установлено.

**SFI3.** RSBS/IT LO на 248E4–248EA оставляет 1 только при нулевом результате загрузчика. После общего вызова 23D72 проверка 248F8. При установленном признаке 24922 → 1D394 → FramebufferNativeWindow::paint, далее 24928–2492A → 1D388 → requestEpdMode(8), без проверки результата paint. Затем общий вызов 1D39A на 24932 даже при пропуске paint. Запрос 8 не равен доказанной доставке режима 8 в EBC: см. [подмену в gralloc](gralloc-mode8-wake.md). Вывод на стекло и момент отключения питания не измерены.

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
assert sha(b)=='9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b'
T=0x26d5e+u(0x26d9c)+0x38;assert T==0x2c070 and u(T)==0x24c6f
for l,h in [(0x248b4,0x2493c),(0x2449c,0x24534),(0x23da4,0x23db2),(0x1d388,0x1d39a)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):
  t=i.op_str;x=int(t[1:],16) if t.startswith('#0x') else 0
  if x and u(x)==0x46c04778:x+=4
  print(hex(i.address),i.mnemonic,rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095),t))
names=[z(pc+u(x)) for pc,x in [(0x244b8,0x2453c),(0x244cc,0x24540),(0x244d8,0x24544),(0x244e8,0x24548)]]
assert names==[b'/data/misc/advt.png',b'images/standby_texet.png',b'images/shutdown_texet.png',b'images/nopower__.png']
print(names)
for v in (0,1,2,0xffffffed,0xffffffff):
 r=(1-v)&0xffffffff if v<=1 else 0
 assert bool(r)==(v==0)
print(z(0x248d0+u(0x24958)),z(0x248d2+u(0x2495c)))
PY
~~~
