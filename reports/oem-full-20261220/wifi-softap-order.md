# SoftAP: проверка команд до START

**WPR1 — порядок.** В services.jar, NetworkManagementService.startAccessPoint, вызовы doCommand для stop, fwreload и start расположены на 5BBAC, 5BBF6 и 5BC34 (смещения DEX). Все внутри [одного блока обработки исключений](wifi-softap-result.md). Это не три независимые попытки.

**WPR2 — netd, VA Thumb.** Для [кода 3](wifi-netd-dispatch.md) stop идёт через A616 → CE84 → CEB4 → DE0C; DE58 запрашивает STOP. Для fwreload путь A66A → D05C → D090 → E41C; E460 запрашивает WL_FW_RELOAD при допустимом дескрипторе и числе аргументов больше трёх. Оба вызывают [DC7C](wifi-netd-start.md), отрицательный ответ даёт −1 на DE6E или E478 с передачей результата через DEB0 или E4FA. Оба возвращаются к общей проверке A6D4.

**WPR3 — уточнение.** В [56 записях Realtek](wifi-wext-private.md) нет ни STOP, ни WL_FW_RELOAD, ни START. Если для stop выбран этот обработчик и получен этот список, уже STOP не находится. При доставке ответа 400 Java прерывает вызов до fwreload и start. Отсутствие START остаётся свойством таблицы, но не первым препятствием в этой последовательности. Не установлены реальный вызов, выбор интерфейса и ответ на устройстве. Клиентский Wi-Fi не исследуется этим тестом.

## Повтор без запуска OEM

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
names=[z(u(x-V)+y-V) for x,y in [(0xded8,0xde5a),(0xe524,0xe462),(0xddf8,0xdd6e)]]
print(z(u(0xa718-V)+0xa608-V),z(u(0xa724-V)+0xa65c-V),names)
for x,y in [(0xa600,0xa61c),(0xa654,0xa670),(0xceb4,0xcec0),(0xd090,0xd09e),(0xde50,0xde74),(0xdeae,0xdeb2),(0xe458,0xe47e),(0xe4f8,0xe4fc)]:
 for ins in md.disasm(b[x-V:y-V],x):print(hex(ins.address),ins.mnemonic,ins.op_str)
jar=Path('scratch/oem-full-20261220/services.jar');assert sha(jar.read_bytes())=='ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd'
B=zipfile.ZipFile(jar).read('classes.dex');print(sha(B))
with patch.object(Path,'glob',return_value=[jar]):import d
for idx,code in d.D.items():
 if code and d.M[idx].startswith('NetworkManagementService.startAccessPoint:'):
  for x,o,r,t in d.ins(code):
   if x<=0x5bc34 and ('softap' in t or 'doCommand' in t or 0x28<=o<=0x3d):print(hex(x),r,t)
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
T=u(0xc090c800);N=u(0xc090c7f4);assert sy[T]=='rtw_private_args' and T+24*N==min(x for x in sy if x>T)
rows=[b[x+8-v:x+24-v].split(bytes(1))[0] for x in range(T,T+24*N,24)]
print(N,[(n,rows.count(n)) for n in names]);assert not set(names)&set(rows)
PY
~~~

~~~text
b'stop' b'fwreload' [b'STOP', b'WL_FW_RELOAD', b'START']
0xa600 ldr r1, [pc, #0x114]
0xa602 mov r0, r7
0xa604 add r1, pc
0xa606 blx #0xa0ec
0xa60a cbnz r0, #0xa61c
0xa60c ldr r2, [pc, #0x104]
0xa60e ldr r1, [r4, r2]
0xa610 ldr r0, [r1]
0xa612 ldr.w r1, [r8, #8]
0xa616 bl #0xce84
0xa61a b #0xa6d4
0xa654 ldr r1, [pc, #0xcc]
0xa656 mov r0, r7
0xa658 add r1, pc
0xa65a blx #0xa0ec
0xa65e cbnz r0, #0xa670
0xa660 ldr r2, [pc, #0xb0]
0xa662 ldr r1, [r4, r2]
0xa664 mov r2, r8
0xa666 ldr r0, [r1]
0xa668 mov r1, r6
0xa66a bl #0xd05c
0xa66e b #0xa6d4
0xceb4 ldr r0, [r4, #8]
0xceb6 mov r1, r5
0xceb8 pop.w {r4, r5, r6, lr}
0xcebc b.w #0xde0c
0xd090 ldr r0, [r4, #8]
0xd092 mov r1, r6
0xd094 mov r2, r5
0xd096 pop.w {r4, r5, r6, lr}
0xd09a b.w #0xe41c
0xde50 ldr r2, [pc, #0x84]
0xde52 mov r0, r6
0xde54 mov r1, r4
0xde56 add r2, pc
0xde58 bl #0xdc7c
0xde5c subs r7, r0, #0
0xde5e bge #0xde74
0xde60 ldr r1, [pc, #0x78]
0xde62 movs r0, #6
0xde64 ldr r2, [pc, #0x78]
0xde66 add r1, pc
0xde68 add r2, pc
0xde6a blx #0x9e84
0xde6e mov.w r4, #-1
0xde72 b #0xdeae
0xdeae ldr r2, [sp, #0x24]
0xdeb0 mov r0, r4
0xe458 ldr r6, [r7, #8]
0xe45a ldr r2, [pc, #0xc8]
0xe45c mov r1, r6
0xe45e add r2, pc
0xe460 bl #0xdc7c
0xe464 subs.w r8, r0, #0
0xe468 bge #0xe47e
0xe46a ldr r1, [pc, #0xbc]
0xe46c movs r0, #6
0xe46e ldr r2, [pc, #0xbc]
0xe470 add r1, pc
0xe472 add r2, pc
0xe474 blx #0x9e84
0xe478 mov.w r4, #-1
0xe47c b #0xe4f8
0xe4f8 ldr r2, [sp, #0x24]
0xe4fa mov r0, r4
510f6474d7b2ae8a6942597006190b87f5aa1c43ebaeda2ccb3ef14adc6a5f30
0x5bb44 021a 341c 'softap set '
0x5bb82 041a 341f 'softap stop '
0x5bbac 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bbc0 041a 341b 'softap fwreload '
0x5bbf6 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bc0a 041a 341d 'softap start '
0x5bc34 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
56 [(b'STOP', 0), (b'WL_FW_RELOAD', 0), (b'START', 0)]
~~~
