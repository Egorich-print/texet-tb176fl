# Платформенные устройства teXet TB-176FL: порядок регистрации

OEM v1.0, VA ядра A32. Локальные Evidence IDs. Список статический, не перечень обнаруженной периферии.

**BDL1.** machine_rk29_board_init C040E2C8–D0: r1=17h, r0 из C040E3A8 → C0426AA4. Массив из 23 LE32-указателей, в дескрипторе +0 имя, +4 знаковый ID. Ниже индекс с нуля, VA дескриптора, имя, ID.

~~~text
0 0xc08e6980 rk29_serial 1
1 0xc08e6a40 rk29xx_spim 0
2 0xc08e6b00 rk29xx_spim 1
3 0xc08e6440 rk29-adc -1
4 0xc08ed7a8 rk2906-battery -1
5 0xc08e6500 rk29_i2c 0
6 0xc08e65c0 rk29_i2c 1
7 0xc08e6680 rk29_i2c 2
8 0xc08e6740 rk29_i2c 3
9 0xc08ed868 rk29-keypad -1
10 0xc08e68c0 rk29_sdmmc 0
11 0xc08e6bc0 rk29xxnand -1
12 0xc08ed0b8 rk29-fb 4
13 0xc08ed178 dma_memcpy 4
14 0xc08e6800 rk29_backlight -1
15 0xc08ed928 galcore 0
16 0xc08ed9e8 android_pmem 0
17 0xc08edaa8 vpu_mem 2
18 0xc08e6c80 usb20_otg -1
19 0xc08e6f90 usb20_host -1
20 0xc08e6d40 android_usb -1
21 0xc08e6e10 usb_mass_storage -1
22 0xc08ed238 rk29-ebc 0
~~~

**BDL2.** Здесь нет имени rk29sdk_rfkill из [BTB1](bluetooth-board.md). Регистрация драйвера BCM4329 сама по себе не означает вызов probe. Единственный rk29_serial в массиве имеет ID 1; это не доказательство соответствия конкретному /dev/ttyS*. Отдельные вызовы регистрации I²C (1, 2, 1, 1 записей) идут после массива. Другие пути создания устройств не исключены.

**BDL3.** platform_add_devices C05CF824 вызывает platform_device_register по порядку. Ненулевой ответ на индексе j останавливает проход. C05CF848–868 вызывает platform_device_unregister для j−1…0, возвращает исходный код ошибки через r6. Для всех 23 позиций проверена модель адресов обратного прохода. При отказе на последнем rk29-ebc отменяются предыдущие 22 регистрации; при более раннем отказе до него не доходят. Это ошибка регистрации устройства, не обязательно ошибка probe драйвера. На C040E2D4–E0 плата не проверяет код возврата и переходит к первой регистрации сведений I²C. Фактический отказ не наблюдался.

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
import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);k=f.read(0x517828)
assert sha(k)=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(k);v=0xc0408000;sy=dict(zip(a['addrs'],a['plain']));u=lambda x:struct.unpack_from('<I',k,x-v)[0]
T=u(0xc040e3a8);assert T==0xc0426aa4 and u(0xc040e2c8)==0xe3a01017
names=[]
for j in range(23):
 d=u(T+j*4);name=k[u(d)-v:u(d)-v+40].split(bytes(1))[0].decode();names.append(name)
 print(j,hex(d),name,struct.unpack_from('<i',k,d-v+4)[0])
assert names[-1]=='rk29-ebc' and 'rk29sdk_rfkill' not in names
for j in range(23):
 r4=T+4*(j-1);r5=j;undo=[]
 while True:
  r5-=1;r4-=4
  if r5<0:break
  undo.append(u(r4+4))
 assert undo==[u(T+4*x) for x in reversed(range(j))]
for l,h in [(0xc040e2c8,0xc040e320),(0xc05cf824,0xc05cf884)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~
