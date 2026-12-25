# Автовыключение: подтверждение и запрос к SurfaceFlinger

OEM v1.0, Evidence IDs локальные. Адреса hex в classes.dex своего JAR. SHA-256 обоих JAR и раздела system проверяются ниже.

**SDA1 — services.jar.** При создании [таймера](auto-shutdown-receiver.md) между Intent для ShutdownActivity и PendingIntent.getActivity (30866–308A4) нет установки KEY_CONFIRM или SHUTDOWN_REASON. В onCreate 7E0D2–7E0E8 резерв android.intent.extra.KEY_CONFIRM равен false, 7E120–7E134 читает android.intent.extra.SHUTDOWN_REASON. Handler.post на 7E180 не проверяет результат. ShutdownActivity$1.run передаёт mConfirm и mShutdownReason в ShutdownThread.shutdown на 7E05C, затем вызывает finish. Завершение Activity не означает завершения работы системы.

**SDA2 — framework.jar.** 35090C–350910 сохраняет причину в статическом поле и передаёт boolean в двухаргументный shutdown. При sIsStarted возврат (3507E2–3507FA); иначе false на 35080C ведёт к beginShutdownSequence (3508DE), минуя диалог подтверждения. Для true найден AlertDialog.show на 3508D0. В beginShutdownSequence повторная проверка sIsStarted, на пути запуска start в 35068C. На 350BF8–350C00 run передаёт mReboot и mRebootReason в rebootOrShutdown. Это не доказательство завершения всех промежуточных операций.

**SDA3 — framework.jar.** При mReboot=false переход 350714 → 350776. Только ненулевая ссылка mShutdownReason с точным совпадением строки nopower выбирает PowerManager.startSurfaceFlingerAnimation(3) на 35079C. При null или несовпадении вызов с 2 на 3507AE. Обе ветви при нормальном возврате сходятся на 35074E → Power.shutdown 35075C. При mReboot=true отдельно Power.reboot 350748. Причина выключения отличается от причины перезагрузки.

Вывод для доставленного без дополнительных параметров исходного Intent при отсутствии параллельного изменения статических полей и обычном выключении: без диалога подтверждения, запрос 2. Не проверены реальная доставка, содержимое изображения, ожидание завершения EBC или физическое снятие питания. Номера 2/3 здесь не идентифицированы с режимами EBC.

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
for path in ('framework/framework.jar','framework/services.jar'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b));sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if c and m.startswith(('ShutdownActivity','ShutdownThread.','AlarmManagerService.<init>:')):
   for x,o,r,t in d.ins(c):
    if m.startswith('ShutdownActivity') or 0x30866<=x<=0x308ac or 0x350710<=x<=0x350916 or 0x3504dc<=x<=0x350502 or x in (0x35068c,0x350bf8,0x350bfc,0x350c00):print(m,hex(x),r,t)
 if path=='framework/framework.jar':
  assert sha(b)=='4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5'
  for x,y in [(0x35080c,0x3508de),(0x350714,0x350776),(0x35077a,0x3507a4),(0x35078e,0x3507a4)]:
   assert d.d[x]==0x38 and x+2*struct.unpack_from('<h',d.d,x+2)[0]==y
  for x,val in [(0x35079a,3),(0x3507ac,2)]:assert d.d[x:x+2]==bytes((18,val*16+2))
  for x in (0x3507a2,0x3507b4):assert d.d[x]==40 and x+2*struct.unpack_from('b',d.d,x+1)[0]==0x35074e
 else:
  assert sha(b)=='ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd'
  assert d.d[0x7e0de:0x7e0e0]==bytes((18,3))
PY
~~~
