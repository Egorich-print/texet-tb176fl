# netd: как пустой ответ rkwifi/chip меняет выбор обработчика точки доступа

**WND1.** В обычных файлах system и записях APK/JAR имя check_wifi_chip_type обнаружено в libhardware_legacy.so и /system/bin/netd. В netd это импорт: PLT 9D80 → GOT 11350. В начале инициализации объекта CDC0 вызов CDD0 сохраняет результат по +0Ch на CDD4. Объекты +4 и +8 инициализируются через D6B4 и DC24 соответственно. Здесь и далее VA ELF Thumb; файловое смещение = VA − 8000h. Поиск имён не исключает непрямые обращения.

**WND2.** В семи таблицах TBB по шесть элементов: 0/1 выбирают объект +4, 3/4/5 выбирают +8, значение 2 ведёт на третий адрес. Цель = адрес таблицы + удвоенный байт. Для CE36 при 0 переход CE3C → D7C8; при 3 переход CE4A → DD20. На первой ветви при неотрицательном слове объекта +1018h достижим D80E → PLT 9D2C → wifi_load_ap_driver. Вторая ветвь уходит в другую функцию, а не на этот участок кода. Это не исключает дальнейших косвенных вызовов.

**WND3.** Если [ядро вернуло пустой ответ](wifi-chip-sysfs.md), [проверка в библиотеке](wifi-chip-android.md) возвращает 3 и netd выбирает +8. Префикс RTL8188 дал бы 0 и +4. Это выбор программного пути, не идентификация аппаратуры. Не доказаны запуск точки доступа, успешность альтернативного пути или применение этого выбора для обычного клиентского Wi-Fi. OEM-код не запускался.

## Повтор по IMG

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
def check(n,b):
 for x in [b'check_wifi_chip_type',b'wifi_load_driver',b'wifi_load_ap_driver',b'/sys/class/rkwifi/chip']:
  if x in b:print(n,x,hex(b.index(x)))
def walk(p,i):
 for n,j,t in fs.listdir(i):
  if n in ('.','..'):continue
  q=p+'/'+n
  if t==2:walk(q,j)
  elif t==1:
   b=fs.read(fs.inode(j));check(q,b)
   if n.endswith(('.apk','.jar')):
    with zipfile.ZipFile(io.BytesIO(b)) as z:
     for m in z.infolist():check(q+'!'+m.filename,z.read(m))
walk('',2)
b=fs.read(fs.inode(fs.lookup('bin/netd')));assert sha(b)=='6e3be20003979f5cc82bd1223e4efa60b7b9dcd4747a62e8336c1376137db87a'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
V=0x8000;md=c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB)
for x in [0x9d80,0x9d2c]:
 g=x+8+((u(x-V+4)&255)<<12)+(u(x-V+8)&4095);print(hex(x),hex(g),rel[g])
for x in [0xce36,0xcea2,0xcf00,0xcf5c,0xcfb8,0xd014,0xd07c]:
 assert next(md.disasm(b[x-V-4:x-V],x-4)).mnemonic=='tbb'
 t=[x+2*j for j in b[x-V:x-V+6]];print(hex(x),[hex(j) for j in t]);assert t[0]==t[1] and t[3]==t[4]==t[5] and len(set(t))==3
 for k,off in [(0,4),(3,8)]:
  y=t[k];ins=next(md.disasm(b[y-V:y-V+4],y));assert ins.mnemonic=='ldr' and ins.op_str.endswith('[r4, #%d]'%off),(hex(y),ins.op_str)
for x,y in [(0xcdc0,0xcdfa),(0xce2c,0xce36),(0xce3c,0xce58),(0xd7e2,0xd812),(0xdd20,0xdd40)]:
 for ins in md.disasm(b[x-V:y-V],x):print(hex(ins.address),ins.mnemonic,ins.op_str)
PY
~~~

~~~text
/lib/libandroid_runtime.so b'wifi_load_driver' 0x167ff
/lib/libhardware_legacy.so b'check_wifi_chip_type' 0x1396
/lib/libhardware_legacy.so b'wifi_load_driver' 0x11b1
/lib/libhardware_legacy.so b'wifi_load_ap_driver' 0x144c
/lib/libhardware_legacy.so b'/sys/class/rkwifi/chip' 0x45dc
/bin/netd b'check_wifi_chip_type' 0x1416
/bin/netd b'wifi_load_ap_driver' 0x14c5
0x9d80 0x11350 b'check_wifi_chip_type'
0x9d2c 0x11334 b'wifi_load_ap_driver'
0xce36 ['0xce3c', '0xce3c', '0xce58', '0xce4a', '0xce4a', '0xce4a']
0xcea2 ['0xcea8', '0xcea8', '0xcec0', '0xceb4', '0xceb4', '0xceb4']
0xcf00 ['0xcf06', '0xcf06', '0xcf1a', '0xcf10', '0xcf10', '0xcf10']
0xcf5c ['0xcf62', '0xcf62', '0xcf76', '0xcf6c', '0xcf6c', '0xcf6c']
0xcfb8 ['0xcfbe', '0xcfbe', '0xcfd2', '0xcfc8', '0xcfc8', '0xcfc8']
0xd014 ['0xd01a', '0xd01a', '0xd036', '0xd028', '0xd028', '0xd028']
0xd07c ['0xd082', '0xd082', '0xd09e', '0xd090', '0xd090', '0xd090']
0xcdc0 push {r3, r4, r5, lr}
0xcdc2 mov r4, r0
0xcdc4 ldr r3, [pc, #0x34]
0xcdc6 ldr r2, [pc, #0x38]
0xcdc8 add r3, pc
0xcdca ldr r3, [r3, r2]
0xcdcc adds r3, #8
0xcdce str r3, [r0]
0xcdd0 blx #0x9d80
0xcdd4 str r0, [r4, #0xc]
0xcdd6 movw r0, #0x101c
0xcdda blx #0xa14c
0xcdde mov r5, r0
0xcde0 bl #0xd6b4
0xcde4 str r5, [r4, #4]
0xcde6 movw r0, #0x101c
0xcdea blx #0xa14c
0xcdee mov r5, r0
0xcdf0 bl #0xdc24
0xcdf4 str r5, [r4, #8]
0xcdf6 mov r0, r4
0xcdf8 pop {r3, r4, r5, pc}
0xce2c ldr r3, [r4, #0xc]
0xce2e cmp r3, #5
0xce30 bhi #0xce58
0xce32 tbb [pc, r3]
0xce3c ldr r0, [r4, #4]
0xce3e mov r1, r5
0xce40 add sp, #8
0xce42 pop.w {r4, r5, r6, lr}
0xce46 b.w #0xd7c8
0xce4a ldr r0, [r4, #8]
0xce4c mov r1, r5
0xce4e add sp, #8
0xce50 pop.w {r4, r5, r6, lr}
0xce54 b.w #0xdd20
0xd7e2 ldr r3, [r6, #0x18]
0xd7e4 cmp r3, #0
0xd7e6 bge #0xd7fa
0xd7e8 ldr r2, [pc, #0x44]
0xd7ea mov r1, r4
0xd7ec movs r0, #6
0xd7ee mov.w r4, #-1
0xd7f2 add r2, pc
0xd7f4 blx #0x9e84
0xd7f8 b #0xd824
0xd7fa cbz r5, #0xd800
0xd7fc ldrb r0, [r5]
0xd7fe cbnz r0, #0xd80e
0xd800 ldr r1, [pc, #0x30]
0xd802 movs r0, #3
0xd804 ldr r2, [pc, #0x30]
0xd806 add r1, pc
0xd808 add r2, pc
0xd80a blx #0x9e84
0xd80e blx #0x9d2c
0xdd20 ldr r3, [pc, #0xbc]
0xdd22 ldr r2, [pc, #0xc0]
0xdd24 add r3, pc
0xdd26 push {r4, r5, r6, r7, lr}
0xdd28 mov r6, r0
0xdd2a ldr r5, [r3, r2]
0xdd2c add.w r0, r0, #0x1000
0xdd30 mov r4, r1
0xdd32 sub sp, #0x2c
0xdd34 ldr r3, [r0, #0x18]
0xdd36 ldr r1, [r5]
0xdd38 cmp r3, #0
0xdd3a str r1, [sp, #0x24]
0xdd3c bge #0xdd4a
0xdd3e ldr r1, [pc, #0xa8]
~~~
