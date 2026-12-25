# SoftAP: как отказ START передаётся от netd к Android

**WNR1 — ELF netd, VA Thumb.** A5E2–A5EE сравнивают второй аргумент с start, а не startap. При равенстве третий аргумент передаётся в [CE04](wifi-netd-dispatch.md) на A5FA. Ненулевой результат, включая [−1 при отсутствии START](wifi-netd-start.md), ведёт через A6D6 к A6F2. В SocketClient::sendMsg передаются 400 и Softap operation failed. При нуле — 200 и Softap operation succeeded. Ноль на A702 после отправки не означает успешной операции. Это протокол netd, не HTTP.

**WNR2 — смещения classes.dex.** NativeDaemonConnector.doCommand для кода 400…599 включительно создаёт NativeDaemonConnectorException (тип 0250h) и бросает его на 59EFA. NetworkManagementService.startAccessPoint формирует softap start на 5BC0A, вызов doCommand на 5BC34 входит в [5BB74,5BD4C). Таблица обработчиков от 5BD78: 01 01 D0 04 85 02, один тип 0250h с адресом 261 кодовая единица от 5BB44, то есть 5BD4E. Здесь создаётся IllegalStateException с исходной причиной и сообщением Error communicating to native daemon to start softap, throw на 5BD60.

**WNR3 — условный итог.** Если предыдущие stop и fwreload прошли, а для start получен и обработан ответ 400, текущий вызов прерывается до последующих set и startap. Другие команды также могут дать исключение: одно сообщение Java не локализует причину. Не проверены доставка по сокету на устройстве, повторные попытки выше этого метода или доступность переключателя в интерфейсе. Вывод не относится к клиентскому Wi-Fi.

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
for j,k in [(0xa710,0xa5ec),(0xa740,0xa6f2),(0xa744,0xa700)]:print(z(u(j-V)+k-V))
for x in [0xa0ec,0x9f50]:print(hex(x),rel[x+8+((u(x-V+4)&255)<<12)+(u(x-V+8)&4095)])
for x,y in [(0xa5e2,0xa600),(0xa6d4,0xa706)]:
 for ins in md.disasm(b[x-V:y-V],x):print(hex(ins.address),ins.mnemonic,ins.op_str)
jar=Path('scratch/oem-full-20261220/services.jar');assert sha(jar.read_bytes())=='ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd'
B=zipfile.ZipFile(jar).read('classes.dex');print(sha(B))
with patch.object(Path,'glob',return_value=[jar]):import d
for j,c0 in d.D.items():
 if not c0 or not d.M[j].startswith(('NetworkManagementService.startAccessPoint:','NativeDaemonConnector.doCommand:')):continue
 print(d.M[j],hex(c0))
 for x,o,r,t in d.ins(c0):
  if 0x59ec0<=x<=0x59ed0 or 0x59ef4<=x<=0x59efa or 0x5bd4c<=x<=0x5bd60 or 'softap' in t or 'doCommand:' in t:print(hex(x),r,t)
base=0x5bb44;assert struct.unpack_from('<I',B,base-4)[0]==274
start,n,off=struct.unpack_from('<IHH',B,base+548);assert off==1
assert B[0x5bd78:0x5bd7e].hex()=='0101d0048502'
assert base+2*start<=0x5bc34<base+2*(start+n) and base+2*(5+128*2)==0x5bd4e
print(hex(base+2*start),hex(base+2*(start+n)),hex(80+128*4),hex(base+522))
PY
~~~

~~~text
b'start'
b'Softap operation succeeded'
b'Softap operation failed'
0xa0ec b'strcmp'
0x9f50 b'_ZN12SocketClient7sendMsgEiPKcb'
0xa5e2 ldr r7, [r3, #4]
0xa5e4 ldr r1, [pc, #0x128]
0xa5e6 mov r0, r7
0xa5e8 add r1, pc
0xa5ea blx #0xa0ec
0xa5ee cbnz r0, #0xa600
0xa5f0 ldr r0, [pc, #0x120]
0xa5f2 ldr.w r1, [r8, #8]
0xa5f6 ldr r3, [r4, r0]
0xa5f8 ldr r0, [r3]
0xa5fa bl #0xce04
0xa5fe b #0xa6d4
0xa6d4 mov r3, r0
0xa6d6 cbnz r0, #0xa6f2
0xa6d8 b #0xa6e8
0xa6da ldr r2, [pc, #0x60]
0xa6dc mov r0, r5
0xa6de mov.w r1, #0x1f4
0xa6e2 add r2, pc
0xa6e4 movs r3, #0
0xa6e6 b #0xa6fe
0xa6e8 ldr r2, [pc, #0x54]
0xa6ea mov r0, r5
0xa6ec movs r1, #0xc8
0xa6ee add r2, pc
0xa6f0 b #0xa6fe
0xa6f2 ldr r2, [pc, #0x50]
0xa6f4 mov r0, r5
0xa6f6 mov.w r1, #0x190
0xa6fa movs r3, #1
0xa6fc add r2, pc
0xa6fe blx #0x9f50
0xa702 movs r0, #0
510f6474d7b2ae8a6942597006190b87f5aa1c43ebaeda2ccb3ef14adc6a5f30
NativeDaemonConnector.doCommand:LL 0x59dc4
0x59ec0 0713 0190 v7=400
0x59ec4 7034 001c lt 59efc
0x59ec8 0713 0257 v7=599
0x59ecc 7036 0018 gt 59efc
0x59ed0 0822 0250 NativeDaemonConnectorException
0x59ef4 4070 0ae6 7e08 NativeDaemonConnectorException.<init>:VILL
0x59efa 0827 
NetworkManagementService.startAccessPoint:VLLL 0x5bb34
0x5bb44 021a 341c 'softap set '
0x5bb82 041a 341f 'softap stop '
0x5bbac 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bbc0 041a 341b 'softap fwreload '
0x5bbf6 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bc0a 041a 341d 'softap start '
0x5bc34 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bc4c 041a 341c 'softap set '
0x5bc8a 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bc94 031a 341e 'softap startap'
0x5bca6 206e 0adf 0032 NativeDaemonConnector.doCommand:LL
0x5bcb8 031a 341c 'softap set '
0x5bd46 206e 0adf 0012 NativeDaemonConnector.doCommand:LL
0x5bd4c a228 goto 5bc90
0x5bd4e 020d 
0x5bd50 2007 
0x5bd52 0222 03a3 IllegalStateException
0x5bd56 031a 0846 'Error communicating to native daemon to start softap'
0x5bd5a 3070 176b 0032 IllegalStateException.<init>:VLL
0x5bd60 0227 
0x5bb74 0x5bd4c 0x250 0x5bd4e
~~~
