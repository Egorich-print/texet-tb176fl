# Bluetooth: запросы libbluedroid и службы init

Локальные Evidence IDs, OEM v1.0. Thumb, адреса внутри libbluedroid.so. Продолжение [BTS](bluetooth-service.md).

**BTN1.** bt_enable (ACD с битом Thumb, код ACC) вызывает A08(1); при отрицательном ответе уходит на B82 (−1). Иначе sleep(1), AF6 property_set, отрицательный результат также ведёт к отказу. Аргументы восстановлены из литералов и PC инструкции ADD + 4. Это запросы init, не подтверждение старта процессов.

**BTN2.** B0C задаёт 1000 попыток. Отрицательный ответ помощника 9C8 на B16 обрывает цикл сразу. B1C ioctl с третьим аргументом 0: при ненулевом результате close, usleep(10000), декремент и повтор. При 1000 промахах запрашивается суммарно 10 секунд пауз сверх исходной секунды, не измерение. Ноль на любой попытке, включая последнюю, ведёт к B62 property_set. При неотрицательном результате возвращается сохранённый ноль ioctl, при отрицательном −1. Отдельной проверки готовности второго процесса здесь нет.

**BTN3.** Ниже — сопоставление имён с загрузочным CPIO и ограниченный поиск по восстановленным именам kallsyms. Строки с # не являются активными объявлениями. Наличие общего rfkill не устанавливает регистрацию Bluetooth-контроллера. Отрицательный поиск не заменяет конфигурацию ядра и не определяет комплектацию платы. Фактический переход Android в bt_enable не проверен.

**BTN4.** AF6 запрашивает ctl.start=hciattach. В init.rk29board.rc:81–86 активное объявление (disabled, oneshot) запускает не одноимённый бинарник, а brcm_patchram_plus для /dev/ttyS2 на 1500000 с /bcm4329_samsung.hcd. Программа есть, файлов .hcd среди 21 записи boot CPIO нет. Другие источники файла во время работы не исключены. На 9D0 socket(31,3,1), B1C ioctl 400448C9h. После успеха B62 запрашивает ctl.start=bluetoothd; в проверенных rc соответствующее объявление только в комментарии init.rc:397. Наличие файла демона не создаёт службу. Имя BCM4329 в конфигурации не идентифицирует установленный чип.

~~~text
kernel 28604 -1
symbols ^hci_ 0 []
symbols ^bt_ 1 ['bt_name']
symbols bluetooth 0 []
symbols rfkill 59 ['rfkill_init', '__initcall_rfkill_init4']
symbols l2cap 0 []
symbols rfcomm 0 []
symbols btusb 0 []
entry 0xacd 248
arg 0xb98 b'ctl.start'
arg 0xb9c b'hciattach'
arg 0xbb8 b'ctl.start'
arg 0xbbc b'bluetoothd'
ioctl 0x400448c9
0x9c8 push {r0, r1, r2, r4, r5, lr}
0x9ca movs r0, #0x1f
0x9cc movs r1, #3
0x9ce movs r2, #1
0x9d0 blx #0x79c b'socket'
0x9d8 blx #0x760 b'__errno'
0x9de blx #0x748 b'strerror'
0x9e4 blx #0x760 b'__errno'
0xa32 blx #0x808 b'open'
0xa3c blx #0x760 b'__errno'
0xa42 blx #0x748 b'strerror'
0xa48 blx #0x760 b'__errno'
0xa62 blx #0x7a8 b'__android_log_print'
0xadc blx #0x784 b'sleep'
0xaea blx #0x7a8 b'__android_log_print'
0xaf6 blx #0x7cc b'property_set'
0xb06 blx #0x7a8 b'__android_log_print'
0xb1c blx #0x73c b'ioctl'
0xb26 blx #0x814 b'close'
0xb2e blx #0x76c b'usleep'
0xb44 blx #0x7a8 b'__android_log_print'
0xb56 blx #0x7a8 b'__android_log_print'
0xb62 blx #0x7cc b'property_set'
0xb72 blx #0x7a8 b'__android_log_print'
0xb7c blx #0x814 b'close'
rc init.goldfish.rc
rc init.rc
match init.rc 168 b'   #mkdir /data/misc/bluetoothd 0770 bluetooth bluetooth'
match init.rc 397 b'#service bluetoothd /system/bin/bluetoothd -n'
match init.rc 401 b'    # let bluetoothd drop uid to bluetooth with the right linux capabilities'
rc init.rk29board.rc
match init.rk29board.rc 74 b'#service hciattach /system/bin/hciattach -n -s 1500000 /dev/ttyS2 bcm4329 1500000 flow'
match init.rk29board.rc 81 b'service hciattach /system/bin/brcm_patchram_plus --patchram /bcm4329_samsung.hcd --baudrate 1500000 --set_pcm --enable_lpm --enable_hci /dev/ttyS2'
rc ueventd.goldfish.rc
rc ueventd.rc
rc ueventd.rk29board.rc
boot 21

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
import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);k=f.read(0x517828)
assert sha(k)=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(k)['plain'];print('kernel',len(a),k.find(b'IKCFG_ST'))
for pat in ['^hci_','^bt_','bluetooth','rfkill','l2cap','rfcomm','btusb']:
 m=[x for x in a if re.search(pat,x,re.I)];print('symbols',pat,len(m),m[:2])
b=fs.read(fs.inode(fs.lookup('lib/libbluedroid.so')));assert sha(b)=='d035d1f3d012adf8093ab4561b48b144f09185dca907451022cc940e46ccee1f'
u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
for j in range(u(sym+16),u(sym+16)+u(sym+20),16):
 if z(st+u(j))==b'bt_enable':print('entry',hex(u(j+4)),u(j+8))
for j,x in [(0xb98,0xaf6),(0xb9c,0xaf8),(0xbb8,0xb62),(0xbbc,0xb64)]:print('arg',hex(j),z(u(j)+x))
print('ioctl',hex(u(0xb8c)))
for l,h in [(0x9c8,0x9fa),(0xa08,0xa70),(0xacc,0xb8a)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):
  t=i.op_str
  if i.mnemonic=='blx' and t.startswith('#'):
   x=int(t[1:],16);t+=' '+str(rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)))
  print(hex(i.address),i.mnemonic,t)
import gzip
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x57fe40);r=gzip.decompress(f.read(669120))
assert sha(r)=='0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132'
p=count=0
def check(n,x):
 global count
 count+=1
 if n.endswith('.hcd'):print('patch',n,len(x),sha(x))
 if n=='init.rk29board.rc':print('options',x.splitlines()[80:87])
 if n.endswith('.rc'):
  print('rc',n)
  for i,line in enumerate(x.splitlines(),1):
   if b'hciattach' in line or b'bluetoothd' in line:print('match',n,i,line)
while True:
 assert r[p:p+6]==b'070701';z=int(r[p+54:p+62],16);k=int(r[p+94:p+102],16);n=r[p+110:p+109+k].decode();p=(p+110+k+3)&~3
 if n=='TRAILER!!!':break
 check(n,r[p:p+z]);p=(p+z+3)&~3
print('boot',count);count=0
for path in ('bin/brcm_patchram_plus','bin/hciattach','bin/bluetoothd'):
 x=fs.read(fs.inode(fs.lookup(path)));print('binary',path,len(x),sha(x))
PY
~~~
