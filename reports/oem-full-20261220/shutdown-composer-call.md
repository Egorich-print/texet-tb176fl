# Выключение: передача команды композитору

OEM v1.0, Evidence IDs локальные. Продолжение [SDA3](shutdown-activity.md). Адреса DEX — смещения байтов classes.dex каждого JAR, ELF — Thumb в libandroid_servers.so. SHA-256 system и ELF в проверке ниже, JAR выводятся при запуске.

**SFC1.** framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5: PowerManager 25A834–25A83E передаёт int в IPowerManager.startSurfaceFlingerAnimation. Для удалённого Proxy 254BFA пишет int, 254C04–254C10 transact с кодом 23, flags=0 и чтение исключения из ответа. Это не номер команды композитора. Не установлено, что внутри системного процесса используется Proxy, а не локальный объект.

**SFC2.** services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd: 7C5D0–7C5E6 проверка DEVICE_POWER и вызов nativeStartSurfaceFlingerAnimation с тем же аргументом. В ELF запись DA6C (I)V → AFAB. На AFAE аргумент r2 сохраняется в r4, AFB0 вызывает ComposerService::getComposerService через PLT 6A70. AFB4–AFBC: r0=объект, r3=[[r0]+38h], r1=r4, BLX r3. Для 2 и 3 путь один, преобразования нет.

**SFC3.** После возврата AFBE–AFC4 r0 заменяется адресом локального слота и идёт вызов AF78, затем возврат. Отдельной проверки результата виртуального вызова или опроса EBC в этом JNI-методе нет. Нельзя заключить, что вызов неблокирующий: реализация слота +38h и время её возврата не установлены. Ни номер режима EBC, ни файл изображения, ни завершение обновления стекла из этой цепочки не следуют.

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
b=fs.read(fs.inode(fs.lookup('lib/libandroid_servers.so')))
assert sha(b)=='984450f436b24d828ddeffd7051419e9f0417e7a3fdcff226803756a867a2ab8'
u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
j=0xda6c;assert (z(u(j)),z(u(j+4)),u(j+8))==(b'nativeStartSurfaceFlingerAnimation',b'(I)V',0xafab)
x=0x6a70;assert rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)]==b'_ZN7android15ComposerService18getComposerServiceEv'
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0xafaa:0xafc6],0xafaa):print(hex(i.address),i.mnemonic,i.op_str)
for path in ('framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if c and 'startSurfaceFlingerAnimation' in m:
   for x,o,r,t in d.ins(c):print(m,hex(x),r,t)
PY
~~~
