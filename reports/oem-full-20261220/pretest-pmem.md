# TB-176FL v1.0 — какие устройства нужны pretest и что регистрирует PMEM

**Вывод.** Для [запроса YU12](pretest-capture.md) нужны два успешных открытия. Правила Android называют оба узла, но проверенный экземпляр PMEM даёт другое имя. Подтверждения работающего захвата нет.

## Локальные свидетельства

**PCAM1 — ядро, VA ARM (K = VA − C0408000h).** Указатель на android_pmem в C08ED9E8, поле +50h → C08EDC64. В pmem_probe C05D7358 читается именно это поле, C05D7380 передаёт его в pmem_setup. Имя pmem (C0863526) — суффикс android_pmem. Оно переносится в поле +4 объекта misc, не дополняется суффиксом _cam. База 6D000000h и размер 03000000h переходят в +24h и +2Ch: физический диапазон [6D000000h,70000000h), 48 МиБ по параметрам отображения. Это не размер буфера камеры.

**PCAM2 — журнал.** research/boot/live/factory-boot-20261109.txt:132: [    2.479671] pmem: 1 init.. В IMG формат C087E99E; аргумент %d — pdata+10h, не номер камеры, не число устройств и не статус. Копия в +44h выбирает при ненуле третий аргумент 2 вместо 0 для __arm_ioremap. printk C05D71B0 предшествует misc_register C05D71B8; при ошибке регистрации есть отдельная ветвь. Даже успешная регистрация может отменяться через misc_deregister C05D7318. Архивная строка согласуется с этим путём, не удостоверяет существование узла.

**PCAM3 — Android.** ueventd.rk29board.rc:3–6 задаёт 0660 system:camera для video0…2 и pmem_cam. В init.rk29board.rc:31 написано именно chmod 777 dev/pmem_cam без начальной косой черты. В общем ueventd.rc:35–37 pmem относится к system:graphics, а шаблон pmem_camera* не совпадает с более коротким pmem_cam. Ни chmod, ни правила прав не заменяют драйвер. Порядок фактической установки прав не установлен.

**PCAM4 — границы поиска.** Ни по восстановленным именам V4L2 и video_register, ни по проверенным строкам модулей не найден поставщик видеозахвата. В boot и system среди имён .ko только rk29xxnand_ko.ko и wlan.ko. libcamera_client.so не доказывает наличия сенсора. Проверены записи первого CPIO и обычные файлы system без распаковки вложенных архивов; поиск подстроки pmem_cam также захватывает pmem_camera*. Не исключены динамические имена, ссылки, иные разделы или другое содержимое на книге. Физическая комплектация не определена.

## Повтор из корня проекта без запуска OEM

После инструкций идут счётчики: подстрока, число имён kallsyms и число вхождений в байтах ядра без учёта регистра. Адреса и SHA срезов в команде.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
name=v+b.index(b'android_pmem');print([hex(x) for x in range(v,v+len(b),4) if u(x)==name])
q=u(0xc08ed9e8+80);print(hex(q),b[u(q)-v:u(q)-v+5],[hex(u(q+j)) for j in range(4,24,4)])
x=lit(0xc05d7198);print(hex(x),b[x-v:x-v+16])
for j,k in [(0x7130,0x714c),(0x715c,0x7160),(0x7194,0x71c4),(0x7274,0x7290),(0x7358,0x735c),(0x7380,0x7384)]:
 p=0xc05d0000+j
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:p-v+k-j],p):
  t=ins.op_str;print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
for t in ('camera','v4l2','video_register','videobuf','rk29_cam','pmem_cam','video4linux','video0'):
 print(t,sum(t in n.lower() for n in a['plain']),b.lower().count(t.encode()))
import sys,io,hashlib
from unittest.mock import patch
from pathlib import Path
sys.path[:0]=['tools/kernel-recover','scratch/oem-full-20261220/libindex'];from ext3 import Ext3
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x1053e40);s=f.read(145369088)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(s)=='d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2'
with patch('builtins.open',return_value=io.BytesIO(s)):fs=Ext3('system')
import struct,capstone as c,re,zipfile
import gzip
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x57fe40);r=gzip.decompress(f.read(669120))
assert sha(r)=='0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132'
p=count=0
def check(n,x):
 global count
 count+=1
 if n.endswith('.ko') or 'camera' in n or 'pmem' in n or 'video0' in n:print('path',n)
 for t in (b'pmem_cam',b'/dev/video0',b'video4linux',b'video_register_device'):
  if t in x:print(n,t,x.count(t))
 if n.endswith('.rc'):
  for j,line in enumerate(x.splitlines(),1):
   if b'pmem' in line or b'/dev/video' in line:print(n,j,line)
while True:
 assert r[p:p+6]==b'070701';z=int(r[p+54:p+62],16);k=int(r[p+94:p+102],16);n=r[p+110:p+109+k].decode();p=(p+110+k+3)&~3
 if n=='TRAILER!!!':break
 check(n,r[p:p+z]);p=(p+z+3)&~3
print('boot',count);count=0
def walk(p,i):
 for n,j,t in fs.listdir(i):
  if n in ('.','..'):continue
  q=p+'/'+n
  if t==2:walk(q,j)
  elif t==1:check(q,fs.read(fs.inode(j)))
walk('/system',2);print('system',count)
PY
~~~

~~~text
['0xc08ed9e8', '0xc0908f14']
0xc08edc64 b'pmem\x00' ['0x6d000000', '0x3000000', '0x1', '0x1', '0x0']
0xc087e99e b'<6>%s: %d init\n\x00'
0xc05d7130 ldr r3, [r4, #0x10]
0xc05d7134 str r3, [r7, #0x44]
0xc05d7138 ldr r3, [r4, #0x14]
0xc05d713c str r3, [r7, #0x48]
0xc05d7140 ldr r3, [r4, #4]
0xc05d7144 str r3, [r7, #0x24]
0xc05d7148 ldr r3, [r4, #8]
0xc05d715c str r3, [r7, #0x2c]
0xc05d7194 ldr r3, [r4]
0xc05d7198 ldr r0, [pc, #0x198]
0xc05d719c str r5, [r6, r8]
0xc05d71a0 str r3, [r7, #4]
0xc05d71a4 str r1, [r6, r2, lsl #3]
0xc05d71a8 ldr r1, [r4]
0xc05d71ac ldr r2, [r4, #0x10]
0xc05d71b0 bl printk
0xc05d71b4 mov r0, r7
0xc05d71b8 bl misc_register
0xc05d71bc cmp r0, #0
0xc05d71c0 beq #0xc05d71d0
0xc05d7274 ldr r2, [r6, #0x44]
0xc05d7278 ldr r1, [r6, #0x2c]
0xc05d727c cmp r2, #0
0xc05d7280 movne r2, #2
0xc05d7284 ldrne r0, [r6, #0x24]
0xc05d7288 ldreq r0, [r6, #0x24]
0xc05d728c bl __arm_ioremap
0xc05d7358 ldr r0, [r0, #0x50]
0xc05d7380 b pmem_setup
camera 0 8
v4l2 0 0
video_register 0 0
videobuf 0 0
rk29_cam 0 0
pmem_cam 0 0
video4linux 0 0
video0 0 0
init.rk29board.rc b'pmem_cam' 1
init.rk29board.rc 31 b'    chmod 777 dev/pmem_cam'
init.rk29board.rc 32 b'    chmod 777 /dev/pmem_skype'
path rk29xxnand_ko.ko
ueventd.rc b'pmem_cam' 1
ueventd.rc 35 b'/dev/pmem                 0660   system     graphics'
ueventd.rc 36 b'/dev/pmem_adsp*           0660   system     audio'
ueventd.rc 37 b'/dev/pmem_camera*         0660   system     camera'
ueventd.rk29board.rc b'pmem_cam' 1
ueventd.rk29board.rc b'/dev/video0' 1
ueventd.rk29board.rc 3 b'/dev/video0               0660   system     camera'
ueventd.rk29board.rc 4 b'/dev/video1               0660   system     camera'
ueventd.rk29board.rc 5 b'/dev/video2               0660   system     camera'
ueventd.rk29board.rc 6 b'/dev/pmem_cam             0660   system     camera'
boot 21
path /system/lib/libcamera_client.so
path /system/lib/modules/wlan.ko
/system/bin/pretest b'pmem_cam' 1
/system/bin/pretest b'/dev/video0' 1
system 398
~~~
