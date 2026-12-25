# От объекта SET до маски waitForAlarm

OEM v1.0, локальные Evidence IDs. VA ядра ARM, смещения ELF libandroid_servers.so Thumb и байтовые смещения classes.dex services.jar (SHA-256 ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd). Хеши ядра, ELF и system в проверках ниже.

**RTCWM1.** После нулевого misc_register в alarm_dev_init C041AE78–AEC8 идут пять alarm_init(B+40i,i,alarm_triggered), B=C11BDA88, i=0…4. В C068A8F4 и A8FC сохраняются callback +20h и тип +0Ch. Это закрывает пробел [RTCN3](rtc-native-set.md): в alarm_start_range C068B934–B97C именно этот индекс выбирает [очередь](rtc-timer-index.md) C11BD828+104i. Пятый объект C11BDB28 есть, хотя у [Java](rtc-service-set.md) четыре списка. В alarm_timer_triggered есть переход через +20h на C068B330.

**RTCWM2.** alarm_triggered C068C35C–C3E8 вычисляет m=1<<i. При отсутствии бита в E=[B+110h] не публикует событие. Иначе запрашивает wake_lock_timeout для B+C8h (имя alarm, не alarm_rtc) на 500 тиков, записывает P=[B+114h] OR m, снимает m из E и вызывает __wake_up(C0911140,…). Модель проверяет 5×32×32=5120 сочетаний типа и младших пяти битов двух масок. Два разрешённых типа 0 и 2 до чтения при исходном P=0 дают 5, не число событий. Без повторной постановки второй callback того же типа не добавит бит.

**RTCWM3.** WAIT 6101h (C068BDBC–BDC8): на C068C090 при P≠0 минует сон, иначе prepare_to_wait, повторное чтение, при отсутствии сигнала и события schedule. При штатном получении C068C160–C16C забирает P в r4, ставит [B+118h]=1, очищает P. Возврат через C068C268 и C068C31C. В JNI D930 waitForAlarm (I)I → 6ED0: ioctl 6101h, неотрицательный ответ без изменения, отрицательный при errno=4 повторяется, прочие ошибки журналируются и превращаются в 0. В AlarmThread.run 2FB00 через access$100 (309C4) результат попадает в v21; 2FB12–2FB1A первым проверяется бит 10000h, не один из пяти младших. Происхождение старшего бита и дальнейшая доставка здесь не проверялись. Пробуждение ожидающего потока не доказывает аппаратный выход из сна.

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
for l,h in [(0x6ed0,0x6f0e)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):print(hex(i.address),i.mnemonic,i.op_str)
base=u(0x6f64);assert base==0x40086102
print(z(0x6f54+u(0x6f6c)),z(0x6f80+u(0x6f84)))
import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);k=f.read(0x517828)
assert sha(k)=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(k);v=0xc0408000;sy=dict(zip(a['addrs'],a['plain']));u=lambda x:struct.unpack_from('<I',k,x-v)[0]
assert sy[0xc068bc78]=='alarm_ioctl'
B=u(0xc041aed0);assert B==0xc11bda88 and sy[u(0xc041aed4)]=='alarm_triggered'
assert B+200==u(0xc041aed8) and k[u(0xc041aedc)-v:][:6]==b'alarm'+bytes(1)
for l,h in [(0xc041ae78,0xc041aecc),(0xc068a8f0,0xc068a908),(0xc068b934,0xc068b984),(0xc068b318,0xc068b334),(0xc068c35c,0xc068c3ec),(0xc068bdbc,0xc068bdcc),(0xc068c08c,0xc068c170),(0xc068c268,0xc068c284),(0xc068c31c,0xc068c328)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
count=0
for tag in range(5):
 bit=1<<tag;print(tag,hex(B+40*tag),hex(0xc11bd828+104*tag))
 for enabled in range(32):
  for pending in range(32):
   e,p=enabled,pending
   if e&bit:e,p=e&~bit,p|bit
   assert (e,p)==(enabled&~bit,pending|(enabled&bit)) and not e&bit
   count+=1
print(count)
for path in ('framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('AlarmManagerService$AlarmThread.run:', 'AlarmManagerService.access$100:')):
   for x,o,r,t in d.ins(c):
    if x<c+72:print(hex(x),r,t)
PY
~~~
