# SurfaceFlinger: ожидание сообщения перед выключением

OEM v1.0, локальные Evidence IDs, hex относительно libsurfaceflinger.so, Thumb. SHA-256 в проверке. Продолжение [SFS2](shutdown-composer-slot.md).

**SFM1.** В 26D4C–26D50 адрес M+18h передан в 1DC9A, где по +8 записывается 1: это M+20h. В 26D7A вызов 241AA с нулевой задержкой. Подпрограмма вызывает 23AAE → 23A6E для очереди композитора +34h. Срок systemTime(1)+задержка сохраняется в M+8, затем 23A30 и 23690, на обычном выходе 23AA8 возвращается 0 независимо от результата этих вызовов.

**SFM2.** При нуле 241BC–241C0 вызывает 1DD02 для M+18h. Пока [M+20h]==1, цикл повторяет 1DC8C → pthread_cond_wait с условием M+1Ch и мьютексом M+18h. Если флаг уже изменился, ждать не нужно. Явного тайм-аута в цикле нет. Обратная операция 1DCC4 сбрасывает флаг и вызывает pthread_cond_broadcast. Кто и в какой точке вызывает её для этого сообщения, ещё не установлено. Условие программное, не бит готовности EBC.

**SFM3.** На 26D54–26D64 адресная точка таблицы M равна 26D5Eh + LE32[26D9Ch] + 38h = 2C070h. Первый слот 24C6F → код 24C6E. Он читает команду M+28h и объект M+24h, вызывает 24C44, записывает ответ в M+2Ch и сам возвращает 1. Внутри 24C44 команда передаётся в 2487C на 24C5E. После возврата r0 заменяется, вызывается 1DD26 и на 24C6A возвращается константа 0. То есть при обычном ходе ноль в M+2Ch не подтверждает успешную отрисовку. В 248B4–248BA есть раздельные переходы для 2 и 3. Для 2 на 248D0 вызывается property_get, ниже выведены его ключ и резерв. Фактическое изображение, завершение аппаратного обновления и время выключения не наблюдались.

~~~text
b'ro.shutdown.with.picture' b'0'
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
assert sha(b)=='9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b'
T=0x26d5e+u(0x26d9c)+0x38;assert T==0x2c070 and u(T)==0x24c6f
for l,h in [(0x26d4c,0x26d94),(0x241aa,0x241c8),(0x23a6e,0x23ab2),(0x1dc8c,0x1dcb0),(0x1dcc4,0x1dce0),(0x1dd02,0x1dd26),(0x24c44,0x24c90),(0x248b4,0x248dc)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):
  t=i.op_str;x=int(t[1:],16) if t.startswith('#0x') else 0
  if x and u(x)==0x46c04778:x+=4
  print(hex(i.address),i.mnemonic,rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095),t))
print(z(0x248d0+u(0x24958)),z(0x248d2+u(0x2495c)))
PY
~~~
