# Кто устанавливает wpa_supplicant.interface и что означает ready

**WPRD1.** В /system/bin/wpa_supplicant из ext3 заводского IMG два вызова property_set через PLT B404, GOT 4EC68. На 334DC запрашивается wpa_supplicant.interface=ready, на 33508 — значение outof (именно так, не пустая строка). VA ELF Thumb; для исследованного кода файловое смещение = VA − 8000h. Возвраты обоих вызовов не проверяются.

**WPRD2.** Если вызов 31038 на 334B0 вернул ноль, 334BA задаёт r5=−1 и 334C0 ведёт на 334D0. Эта ветвь тоже проходит через запрос ready и вызов с текстом WPA_SUPP startup is complete. Только затем 334EA проверяет r5. При ненулевом значении пропускается вызов 31180, после 311E4 на 334FC запрашивается outof. При нулевом r5 вызов 31180 выполняется, и после его возврата путь также идёт через 311E4 к outof. Это не гарантия сброса при любом выходе или принудительном завершении.

**WPRD3.** Для [клиента Android](wifi-supplicant-connect.md) ready — условие перехода к попытке открытия каналов, не подтверждение успешной инициализации. Даже сообщение о завершении запуска не различает две ветви. Неизвестно, были ли записи приняты, попало ли чтение клиента в промежуток между ними и выполнялась ли ветвь ошибки на книге. Состояние init.svc.wpa_supplicant проверяется отдельно.

## Повтор из корня проекта без запуска OEM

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
b=fs.read(fs.inode(fs.lookup('bin/wpa_supplicant')));assert sha(b)=='fbb827e413c1f3da709f164b17829d52b7707e10fee35e1f70467a18b33c2b79'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
V=0x8000;md=c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB)
x=0xb404;g=x+8+((u(x-V+4)&255)<<12)+(u(x-V+8)&4095);assert rel[g]==b'property_set';print(hex(g),rel[g])
for j,k in [(0x33560,0x334dc),(0x33564,0x334de),(0x33568,0x334e8),(0x3356c,0x33508),(0x33570,0x3350a)]:print(hex(u(j-V)+k),z(u(j-V)+k-V))
for i in md.disasm(b[0x334ac-V:0x33512-V],0x334ac):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0x4ec68 b'property_set'
0x49e0b b'wpa_supplicant.interface'
0x4a2a2 b'ready'
0x4a2a8 b'WPA_SUPP startup is complete.'
0x49e0b b'wpa_supplicant.interface'
0x4a2c6 b'outof'
0x334ac mov r1, r6
0x334ae mov r0, r8
0x334b0 bl #0x31038
0x334b4 adds r6, #0x18
0x334b6 cmp r0, #0
0x334b8 ite eq
0x334ba moveq.w r5, #-1
0x334be movne r5, #0
0x334c0 cbnz r5, #0x334d0
0x334c2 add.w sb, sb, #1
0x334c6 cmp sb, r7
0x334c8 blt #0x3348e
0x334ca b #0x334d4
0x334cc movs r5, #0
0x334ce b #0x334d4
0x334d0 mov.w r5, #-1
0x334d4 ldr r0, [pc, #0x88]
0x334d6 ldr r1, [pc, #0x8c]
0x334d8 add r0, pc
0x334da add r1, pc
0x334dc blx #0xb404
0x334e0 ldr r1, [pc, #0x84]
0x334e2 movs r0, #2
0x334e4 add r1, pc
0x334e6 bl #0xd4f8
0x334ea cbnz r5, #0x334f6
0x334ec mov r0, r8
0x334ee bl #0x31180
0x334f2 mov r5, r0
0x334f4 b #0x334fa
0x334f6 mov.w r5, #-1
0x334fa mov r0, r8
0x334fc bl #0x311e4
0x33500 ldr r0, [pc, #0x68]
0x33502 ldr r1, [pc, #0x6c]
0x33504 add r0, pc
0x33506 add r1, pc
0x33508 blx #0xb404
0x3350c b #0x33512
0x3350e mov.w r5, #-1
~~~
