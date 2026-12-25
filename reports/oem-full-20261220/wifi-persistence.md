# Wi-Fi после потери supplicant: что переживает перезапуск

Статический анализ OEM v1.0, локальные Evidence IDs. Адреса — байтовые смещения hex внутри соответствующего classes.dex. Предыстория: [WLO](wifi-supplicant-lost.md), [отказ SoftAP](wifi-softap-order.md).

**WSV1. Запрос с сохранением.** В framework.jar после неожиданной потери связи (231BEE) WifiManager на 22F500 передаёт boolean в IWifiManager. В services.jar при пройденной проверке разрешения и наличии обработчика WifiService.setWifiEnabled на 8D362/8D36C передаёт false, **persist=true**, uid. В sendEnableMessage 8B32C–8B350 получается what=1, arg1=1, arg2=uid. Таблица 89DE0 от 89BA2 ведёт на 89C8C; 89C9E через 8A1DC вызывает setWifiEnabledBlocking(false,true,uid). Возврат не читается: 89CA4–89CB8 обнуляет ссылку mWifiWatchdogService (8A22C) и отпускает WakeLock. Это не подтверждение отключения.

**WSV2. Условная запись.** При выключении целевой код 1 (8B716). Уже 1 → true без записи, 4 → false без записи. Для 0/2/3 при обычном ходе 8B790 → 8B75E задаёт 0; далее 8B7EA–8B864. После неудачного stopSupplicant всё равно следуют resetConnections(true) и unloadDriver. Если хотя бы один из stopSupplicant и unloadDriver вернул false, выставляется состояние 4, общий флаг ошибки v1 не даёт перейти к сохранению. При двух успехах и persist=true: 8B85E → 8B7D6 → 8B7DA → persistWifiEnabled(false), 8AC72 → 8AC6A Settings.Secure.putInt(wifi_on,0), затем 8B7E0 задаёт состояние 1. Boolean записи отброшен. Это только данный путь, не запрет записи другими обработчиками.

**WSV3. Решение при старте.** ConnectivityService.<init> 3DB44 → WifiService.startWifi 8D42C–8D49E. Если isAirplaneModeOn() истинно, запрос false без чтения этих ключей. Иначе при wifi_on == 1 запрос true без проверки второго ключа. Только при отрицательном ответе getPersistedWifiEnabled (8A784–8A7C0) вызывается testAndClearWifiSavedState (8B984–8B9C4): при wifi_saved_state == 1 запрашивает запись туда 0 и возвращает true по прочитанному значению, не по результату записи. Иначе false. Обработчик 8A7B0 при исключении чтения wifi_on запрашивает 0 и возвращает false. На 8D48C вызывается setWifiEnabled с итогом. Следовательно, даже успешная запись wifi_on=0 не исключает запроса включения.

**WSV4. Источник второго ключа.** Settings.apk, WifiApEnabler.onPreferenceChange 53AD0–53B76. При включении точки доступа и клиентском состоянии 2 либо 3: 53B12 setWifiEnabled(false), 53B1C putInt(wifi_saved_state,1), лишь затем 53B26 setWifiApEnabled(null,true). Результат первого вызова не проверяется. При false от API точки доступа ветвь 53B68 возвращается к 53B3C: при включении флаг здесь не очищается. При выключении точки доступа и прочитанной единице 53B56 запрашивает включение клиента, 53B60 — сброс флага, даже если API точки доступа вернул false. Отказ API и последующая асинхронная ошибка netd — разные события. Потеря supplicant сама по себе не доказывает наличия этого флага.

Не установлены доступность переключателя пользователю, фактическое исполнение, порядок асинхронных действий, содержимое базы и успешность включения на книге. Последние восемь строк ниже — модель двоичных входов, не запуск Android.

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
for path in ('framework/framework.jar','framework/services.jar','app/Settings.apk'):
 b=fs.read(fs.inode(fs.lookup(path)));print(path,sha(b))
 sys.modules.pop('d',None)
 with patch.object(Path,'glob',return_value=[io.BytesIO(b)]):import d
 for i,c in d.D.items():
  m=d.M[i]
  if not c or not m.startswith(('WifiManager.setWifiEnabled:', 'WifiService.', 'WifiService$WifiHandler.', 'WifiApEnabler.onPreferenceChange:', 'ConnectivityService.<init>')):continue
  for x,o,r,t in d.ins(c):
   if m.startswith(('WifiManager.setWifiEnabled:', 'WifiApEnabler.onPreferenceChange:', 'WifiService.startWifi:', 'WifiService.getPersistedWifiEnabled:', 'WifiService.testAndClearWifiSavedState:', 'WifiService.persistWifiEnabled:', 'WifiService.setWifiEnabled:', 'WifiService.sendEnableMessage:', 'WifiService.setWifiEnabledBlocking:')) or x in (0x3db44,0x8a1dc,0x8a22c) or 0x89b98<=x<=0x89ba2 or 0x89c8c<=x<=0x89cc4:print(m,hex(x),r,t)
 if path.endswith('services.jar'):
  B=zipfile.ZipFile(io.BytesIO(b)).read('classes.dex')
  tag,count,key,a1,a2=struct.unpack_from('<HHiii',B,0x89de0)
  assert (tag,key,0x89ba2+2*a2)==(256,0,0x89c8c)
from itertools import product
for air,on,saved in product(range(2),repeat=3):
 check=not air and not on
 print(air,on,saved,'request',int(not air and (on or saved)),'clear',int(check and saved))
PY
~~~

~~~text
framework/framework.jar 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5
framework/services.jar ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd
app/Settings.apk 776c67d1169b7582b56f3c4e6e4671b13ec2e08abaf0fcd61628262d7a56061b
0 0 0 request 0 clear 0
0 0 1 request 1 clear 1
0 1 0 request 1 clear 0
0 1 1 request 1 clear 0
1 0 0 request 0 clear 0
1 0 1 request 0 clear 0
1 1 0 request 0 clear 0
1 1 1 request 0 clear 0
~~~
