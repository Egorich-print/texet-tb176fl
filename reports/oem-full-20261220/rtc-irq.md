# HYM8563: GPIO3, IRQ103 и возврат probe

OEM v1.0, VA ядра A32. Локальные Evidence IDs. Продолжение [таблицы платы](board-i2c-list.md).

**RTCI1.** В записи rtc_hym8563 (шина 0, адрес 51h) C0426B00+20h хранится 3. C068E5C4–C8 копирует слово в клиент +C8h. hym8563_probe сохраняет клиента в r4, на C07A51F0–F8 использует это поле для gpio_request. При успехе C07A5228–30 прибавляет 64h (100 десятичных) и сохраняет 103 в [r5]. gpio_direction_input получает исходное 3, его результат не проверяется.

**RTCI2.** C07A5240 загружает из C07A5308 адрес C068CAEC hym8563_wakeup_irq в r1. r2=r6=0 после успешного gpio_request, r3=2. На C07A5258 request_threaded_irq(103, hym8563_wakeup_irq, NULL, 2, name, r5). Это основной обработчик, не thread_fn. При неотрицательном результате C07A526C вызывает set_irq_wake(103,1), но игнорирует ответ. Это отдельная настройка, не вывод из перечня IRQ кнопок и сенсора.

**RTCI3.** После регистрации RTC (C07A5030, sl=r0 на C07A5038) ненулевой ответ gpio_request ведёт через printk и gpio_free к C07A5278. Отрицательный ответ request_threaded_irq идёт туда же без видимого gpio_free на этом участке. При ненулевом sl выполняется rtc_device_unregister с предварительным обнулением sl; при нулевом этот вызов пропускается. Затем kfree(r5), возврат sl=0 на C07A5294. Это не относится ко всем ранним отказам probe.

Архив research/boot/live/factory-boot-20261109.txt:186–187 сообщает об использовании часов для alarms и регистрации rtc0, строка 218 — об установке системного времени через 0-0051. Это не доказательство срабатывания IRQ103, успешного set_irq_wake или прохождения ветви отказа. Новых измерений нет.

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
a=rf.find_kallsyms_array(k);v=0xc0408000;sy=dict(zip(a['addrs'],a['plain']));u=lambda x:struct.unpack_from('<I',k,x-v)[0]
x=u(0xc040e3ac);assert x==0xc0426b00 and u(x+0x20)==3
assert sy[u(0xc07a5308)]=='hym8563_wakeup_irq'
assert u(0xc07a522c)==0xe2833064 and u(0xc07a5294)==0xe1a0000a
print('GPIO',u(x+32),'IRQ',u(x+32)+(u(0xc07a522c)&255))
for l,h in [(0xc068e5c4,0xc068e5cc),(0xc07a4f94,0xc07a5058),(0xc07a51f0,0xc07a52a0)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~
