# Broadcom: ошибка HCD прерывает запуск до открытия UART

OEM /system/bin/brcm_patchram_plus, локальные Evidence IDs. Thumb, адреса ELF VA hex = смещение файла + 8000h на указанных участках. [BTN4](bluetooth-native.md) связывает службу hciattach с параметрами --patchram /bcm4329_samsung.hcd и /dev/ttyS2.

**BTP1.** main 96EC после вызова 95F8 передаёт argc/argv в 8FCC (96FE). На 9014 getopt_long_only получает таблицу A2C4, шаг 16. Для patchram индекс 0, обязательный аргумент, val=0. Через 9026 и 904C–905E вызывается обработчик по [sp+14h+4×индекс] с optarg. Первые 24 байта таблицы обработчиков A020 копируются на стек; запись 8E99 означает Thumb 8E98.

**BTP2.** strrchr на 8E9E ищет последнюю точку. Нет точки → exit(3); суффикс не hcd при strcasecmp → exit(4). Иначе 8EE6 open(путь,0), результат сохраняется в hcdfile_fd. Если −1, 8EF6 получает errno, 8F08 печатает сообщение, 8F0C → 8F0E → 8EDE вызывает exit(5). Пять — статус процесса, не errno. Успешное открытие возвращает 0 обработчику параметров, но не гарантирует корректности содержимого.

**BTP3.** Только после завершения разбора параметров (901C → 90BC) и при optind < argc выполняется 90DC open(argv[optind],0x102) для uart_fd. При отказе открытия HCD этот вызов недостижим. Вывод ограничен данным путём: не утверждается отсутствие любых действий до разбора аргументов. В boot CPIO нет .hcd; доступность файла во время работы, фактический запуск и аппаратная комплектация не установлены. Статус дочернего процесса нельзя приравнивать к результату property_set в libbluedroid.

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
b=fs.read(fs.inode(fs.lookup('bin/brcm_patchram_plus')))
assert sha(b)=='f32112960008d23a2e3fbfbee13209ba2872296bb71e66876735ddb40131f07d'
u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
T=u(0x1118)+0x8fe0;O=u(0x1130)+0x9004;G=u(0x1124)+0x8fee
assert (T,O,G)==(0xa020,0xa2c4,0xa138)
for j in range(6):print(j,hex(u(T-32768+4*j)),z(u(O-32768+16*j)-32768))
assert u(T-32768)==0x8e99 and struct.unpack_from('<4I',b,O-32768)==(0x9a26,1,0,0)
assert z(0x1a26)==b'patchram' and z(u(0xf20)+0xec6)==b'hcd'
assert [rel[G+u(j)] for j in (0x1134,0x115c,0x1164)]==[b'optarg',b'optind',b'uart_fd']
assert rel[u(0xf14)+0x8ea8+u(0xf28)]==b'hcdfile_fd'
print(z(u(0xf2c)+0xf04))
for l,h in [(0x96ec,0x9718),(0x8fcc,0x9062),(0x90bc,0x90ee),(0x8e98,0x8f14)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l-32768:h-32768],l):
  t=i.op_str
  if i.mnemonic=='blx' and t.startswith('#'):
   x=int(t[1:],16);p=x-32768;t+=' '+str(rel[x+8+((u(p+4)&255)<<12)+(u(p+8)&4095)])
  print(hex(i.address),i.mnemonic,t)
PY
~~~

~~~text
0 0x8e99 b'patchram'
1 0x8f99 b'baudrate'
2 0x8e39 b'bd_addr'
3 0x8df1 b'enable_lpm'
4 0x8e09 b'set_pcm'
5 0x8e21 b'enable_hci'
b'file %s could not be opened, error %d\n'
~~~
