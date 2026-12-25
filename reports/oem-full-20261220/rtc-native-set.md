# AlarmManagerService.set → alarm_ioctl → alarm_start_range

OEM v1.0, Evidence IDs локальные. Адреса hex: ELF libandroid_servers.so (Thumb), затем VA ядра ARM. SHA-256 обоих объектов проверяются ниже. Начало: [Java](rtc-service-set.md).

**RTCN1.** В 6F94–6FC6 для com/android/server/AlarmManagerService передаётся таблица из пяти методов D90C. Запись D924 set (IIJJ)V → 6F19. Код 6F18–6F34 берёт fd из r2, тип из r3, формирует 40086102h OR (тип << 4). После пролога стек сдвинут на 38h. С исходного стека +0 и +8 берутся младшие слова секунд и наносекунд, запись в локальные +18h/+1Ch. В ioctl передаются 8 байт, не два 64-битных числа. Старшие слова участвуют в диагностике. Модель шести значений: 2³¹ секунд → слово 80000000h, 2³² → 0. Это не прогноз поведения RTC в конкретном году.

**RTCN2.** При отрицательном результате 6F38–6F5A вызываются __errno, strerror, __android_log_print с форматом Unable to set alarm to %lld.%09lld: %s. При неотрицательном результате переход сразу к выходу. Метод void, здесь нет повторного ioctl, смены дескриптора, исключения JNI или перехода на Handler. Резерв RTCAS3 относится к другому условию.

**RTCN3.** alarm_ioctl C068BC7C извлекает биты 7:4, C068BC98 очищает их в копии команды. После проверок доступа и состояния C068BDCC–BDE8 база 40086102h попадает в C068BEE8. Копирование 8 Б на C068BF18, при ненулевом результате переход к −14. На успешном пути C068BF68–BF9C устанавливается бит 1<<тип, объект выбирается по C11BDA88h + 28h×тип. В alarm_start_range передают два одинаковых срока (нс, с): r2:r3 и пара на стеке. Отличать эти объекты от [очередей с шагом 68h](rtc-timer-index.md). SET после C068BFDC–BFEC не переходит к ожиданию SET_AND_WAIT.

|Тип Java|ioctl SET|VA объекта|
|---|---|---|
|0 RTC_WAKEUP|40086102|C11BDA88|
|1 RTC|40086112|C11BDAB0|
|2 ELAPSED_REALTIME_WAKEUP|40086122|C11BDAD8|
|3 ELAPSED_REALTIME|40086132|C11BDB00|

Тип сохраняется до выбора объекта. Инициализацию поля типа внутри каждого объекта здесь не проверяли. Постановка в ядре не означает немедленную запись HYM8563: отдельно см. [выбор при suspend](rtc-queues.md). Фактические вызовы и пробуждения не наблюдались.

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
assert z(0x6f9e+u(0x6fcc))==b'com/android/server/AlarmManagerService'
T=0x6fc4+u(0x6fd8);assert T==0xd90c
for j in range(T,T+60,12):print(hex(j),z(u(j)),z(u(j+4)),hex(u(j+8)))
for x in [0x69d4,0x6b04,0x6b9c,0x6d90,0x6e00,0x6cbc]:
 if u(x)==0x46c04778:x+=4
 print(hex(x),rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)))
for l,h in [(0x6f18,0x6f62),(0x6f78,0x6f82),(0x6f94,0x6fca)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):print(hex(i.address),i.mnemonic,i.op_str)
base=u(0x6f64);assert base==0x40086102
print(z(0x6f54+u(0x6f6c)),z(0x6f80+u(0x6f84)))
import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);k=f.read(0x517828)
assert sha(k)=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(k);v=0xc0408000;sy=dict(zip(a['addrs'],a['plain']));u=lambda x:struct.unpack_from('<I',k,x-v)[0]
assert sy[0xc068bc78]=='alarm_ioctl'
assert u(0xc068c328)-2==base and sy[0xc068b934]=='alarm_start_range'
for l,h in [(0xbc78,0xbcb4),(0xbd94,0xbdfc),(0xbee8,0xbfa0),(0xbfdc,0xbff0),(0xc310,0xc328)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[0xc0680000+l-v:0xc0680000+h-v],0xc0680000+l):print(hex(i.address),i.mnemonic,i.op_str)
for tag in range(4):
 cmd=base|(tag<<4);assert (cmd&~240)==base and ((cmd>>4)&15)==tag
 print(tag,hex(cmd),hex(u(0xc068c330)+40*tag))
for sec in (0,1,2**31-1,2**31,2**32-1,2**32):print(sec,struct.pack('<II',sec&0xffffffff,999000000).hex())
PY
~~~
