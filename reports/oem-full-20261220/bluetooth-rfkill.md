# Bluetooth: rfkill до запуска hciattach

OEM v1.0, локальные Evidence IDs. Thumb — VA libbluedroid.so, A32 — VA ядра. Уточнение [BTN](bluetooth-native.md): поиск по слову bluetooth не охватывает имя bcm4329_rfkill_probe.

**BTR1.** В ядре C07A3908 bcm4329_rfkill_probe. C07A3920 задаёт r2=2, C07A3930 вызывает rfkill_alloc; при ненулевом указателе далее C07A3964 вызывает rfkill_register. Это единственные найденные прямые A32 B/BL к этим двум функциям в данном образе (не косвенные вызовы). Наличие probe не доказывает привязку к платформенному устройству, успешную регистрацию или наличие контроллера.

**BTR2.** В библиотеке кэш номера 1160h первоначально −1. Тогда A22 вызывает 820: от номера 0 открывает /sys/class/rfkill/rfkill%d/type. Отказ open на 84C завершает поиск с −1. После успешного открытия читает до 16 Б и закрывает файл. Если прочитано ≤8, включая ошибку, либо первые 9 байтов не bluetooth, переходит к следующему номеру (8BE). Поэтому недоступный type у номера 0 не позволит найти номер 1, а короткое чтение позволит продолжить поиск. При совпадении кэширует номер, формирует путь state в слоте 1170h. Результат asprintf не проверяется. При сохранённом номере A20 пропускает поиск.

**BTR3.** ACC передаёт 1 в A08. На A0E–A14 формируется один ASCII-байт (31h для включения, 30h для выключения). Ошибка поиска, открытия state на запись или отрицательный write дают −1. На A74 даже нулевой результат write попадает на AAA с итогом 0. На AD6 при отрицательном ответе ветвь B82 минует sleep и ctl.start=hciattach. Неотрицательный ответ сам по себе не подтверждает переключения питания. Данные sysfs работающей книги не читались.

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
assert u(0x1160)==0xffffffff
assert [u(j)+x for j,x in [(0x8ec,0x8b0),(0x8f0,0x8b2),(0xab4,0xa1c),(0xab8,0xa32)]]==[0x1160,0x1170]*2
for j,x in [(0x8dc,0x83a),(0x8e0,0x83c),(0x8f4,0x8b8)]:print(z(u(j)+x))
for l,h in [(0x820,0x8d4),(0xa08,0xab4),(0xacc,0xafa)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:h],l):
  t=i.op_str
  if i.mnemonic=='blx' and t.startswith('#'):
   x=int(t[1:],16);t+=' '+str(rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)))
  print(hex(i.address),i.mnemonic,t)
a=rf.find_kallsyms_array(k);v=0xc0408000;sy=dict(zip(a['addrs'],a['plain']))
assert sy[0xc07a3908]=='bcm4329_rfkill_probe'
for L,n in sy.items():
 if n not in ('rfkill_alloc','rfkill_register'):continue
 print(n,hex(L),[hex(v+j*4) for j,(w,) in enumerate(struct.iter_unpack('<I',k)) if (w>>25)&7==5 and w>>28!=15 and v+4*j+8+((w&0xffffff)<<2)-((w&0x800000)<<3)==L])
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[0x39b908:0x39b96c],0xc07a3908):
 t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
b'/sys/class/rfkill/rfkill%d/type'
b'bluetooth'
b'/sys/class/rfkill/rfkill%d/state'
rfkill_register 0xc07a21f4 ['0xc07a3964']
rfkill_alloc 0xc07a25fc ['0xc07a3930']
0xc07a3918 bl bcm4329_set_block
0xc07a3930 bl rfkill_alloc
0xc07a394c bl printk
0xc07a395c bl rfkill_set_states
0xc07a3964 bl rfkill_register
~~~
