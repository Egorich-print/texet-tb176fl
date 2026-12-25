# Bluetooth: регистрация Android и меню

Локальные Evidence IDs, OEM v1.0, адреса — байтовые смещения hex в classes.dex.

**BTS1.** services.jar, ServerThread.run: 7D344–7D368 пустое ro.factorytest даёт v37=0, непустое разбирается Integer.parseInt на 7DA40. На 7D5A4–7D5C4 при v37=1 вызывается addService("bluetooth", null), что не доказывает регистрацию. Для остальных значений 7DAA6–7DAB4 проверяет SystemProperties.getBoolean("ro.service.bt.enabled", false). При false переход на 7D5CA минует оба объекта. При true 7DAC6–7DB0A создаёт BluetoothService, вызывает addService, initAfterRegistration и создаёт и передаёт bluetooth_a2dp. Только далее 7DB1A–7DB2C читает Secure.bluetooth_on с резервом 0: при значении >0 вызывает enable без проверки результата. Сохранённое включение не заменяет разрешение регистрации.

**BTS2.** Settings.apk WirelessSettings.onCreate: 33B28–33B5E получает toggle_bluetooth в v0 и bt_settings в v1. На 33C6C–33C78 проверяет ServiceManager.getService("bluetooth"). Ненулевой объект пропускает удаление. При null оба пункта передаются removePreference на 33C84 и 33C92 без проверки результата. Проверяется доступность службы, не состояние радио.

**BTS3.** init.rc:394 — условие запуска действий, не присвоение свойства. Блок приведён ниже. В build.prop точного ключа нет. Поиск по сырым файлам не распаковывает вложенные архивы; DEX выше разобраны отдельно. Состав system включает нативные программы и библиотеку, но сам по себе не подтверждает запуск. Если свойство не задано иным источником и нет другого поставщика службы, штатный путь пропустит регистрацию и запросит удаление обоих пунктов. Реальное значение свойства, вид экрана и физическое наличие контроллера не установлены.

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
for path in ('app/Settings.apk','framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('ServerThread.run:', 'WirelessSettings.onCreate:')):
   for x,o,r,t in d.ins(c):
    if any(l<=x<=h for l,h in [(0x33b28,0x33b5e),(0x33c6c,0x33c92),(0x7d344,0x7d368),(0x7da40,0x7da52),(0x7d5a4,0x7d5ca),(0x7daa6,0x7db32)]):print(hex(x),r,t)
import gzip
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x57fe40);r=gzip.decompress(f.read(669120))
assert sha(r)=='0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132'
p=count=0
def check(n,x):
 global count
 count+=1
 if b'ro.service.bt.enabled' in x:print('key',n,x.count(b'ro.service.bt.enabled'))
 if n=='init.rc':
  for i,line in enumerate(x.splitlines(),1):
   if i>=394:
    if i>394 and line and not line.startswith((b' ',bytes([9]),b'#')):break
    print('rc',i,line.decode())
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
  elif t==1:
   x=fs.read(fs.inode(j));check(q,x)
   if n in ('bluetoothd','hciattach','libbluedroid.so'):print('file',q,sha(x))
walk('',2);print('system',count)
PY
~~~

~~~text
app/Settings.apk 776c67d1169b7582b56f3c4e6e4671b13ec2e08abaf0fcd61628262d7a56061b
framework/framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
framework/services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd
key init.rc 1
rc 394 on property:ro.service.bt.enabled=true
rc 395     start dbus
rc 396 
rc 397 #service bluetoothd /system/bin/bluetoothd -n
rc 398 #    socket bluetooth stream 660 bluetooth bluetooth
rc 399 #    socket dbus_bluetooth stream 660 bluetooth bluetooth
rc 400     # init.rc does not yet support applying capabilities, so run as root and
rc 401     # let bluetoothd drop uid to bluetooth with the right linux capabilities
rc 402 #   group bluetooth net_bt_admin misc
rc 403 #   disabled
rc 404 
rc 405 #service hfag /system/bin/sdptool add --channel=10 HFAG
rc 406 #    user bluetooth
rc 407 #    group bluetooth net_bt_admin
rc 408 #    disabled
rc 409 #    oneshot
rc 410 
rc 411 #service hsag /system/bin/sdptool add --channel=11 HSAG
rc 412 #    user bluetooth
rc 413 #    group bluetooth net_bt_admin
rc 414 #    disabled
rc 415 #    oneshot
rc 416 
rc 417 #service opush /system/bin/sdptool add --channel=12 OPUSH
rc 418 #    user bluetooth
rc 419 #    group bluetooth net_bt_admin
rc 420 #    disabled
rc 421 #    oneshot
rc 422 
rc 423 #service pbap /system/bin/sdptool add --channel=19 PBAP
rc 424 #    user bluetooth
rc 425 #    group bluetooth net_bt_admin
rc 426 #    disabled
rc 427 #    oneshot
rc 428 
boot 21
file /lib/libbluedroid.so d035d1f3d012adf8093ab4561b48b144f09185dca907451022cc940e46ccee1f
file /bin/bluetoothd 1822dcd75950dcb4cbf7f80469155ae063777e872e480e66ee5a70b4fd8aa9a1
file /bin/hciattach 12c18dab0d294b7fc64a9f85475cf0d0bd0d01d4e769cdcd68fac7209ac7bb4b
system 398
~~~
