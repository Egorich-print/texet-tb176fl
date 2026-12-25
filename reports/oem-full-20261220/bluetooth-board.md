# BCM4329: что делает обработчик блокировки

OEM v1.0, VA ядра A32. Локальные Evidence IDs. Продолжение [BTR](bluetooth-rfkill.md).

**BTB1 — регистрация драйвера, а не устройства.** Слот C042489C → bcm4329_mod_init C040E460 → platform_driver_register(C08EDCE0). Первое слово — probe C07A3908; +14h — имя rk29sdk_rfkill. В образе одна такая строка и один прямой LE32-указатель на неё, в самом драйвере. Второй статический дескриптор устройства по этому признаку не найден; динамическая регистрация не исключена. Привязка и запуск probe на книге не доказаны.

**BTB2 — запросы GPIO.** В probe C07A3918 сначала вызывается bcm4329_set_block(NULL,1). Слот C07A9774 в bcm4329_rfk_ops указывает на тот же код C0448BB0. Обе ветви запрашивают rk29_mux_api_set("gpio5d6_sdmmc1pwren_name",0). D ниже — 20 вызовов __const_udelay с аргументом 066665B0h, не измеренная длительность. Второй цикл при снятии блокировки начинает с FFFFFFFFh+15h по модулю 2³² = 20.

| Аргумент блокировки | Чтение C0930880 | Последовательность __gpio_set_value и пауз |
|---|---|---|
| 0 | нет | 190=1, 212=0, D, 212=1, D |
| 1 | ноль | 190=0, D, 212=0, D |
| 1 | ненулевое | 212=0, D; нет вызова записи 190 |

В конце C0448C8C–9C сохраняется аргумент XOR 1 по C0930884, возврат 0. Это не контроль напряжений, направления линий или успеха переключения.

**BTB3 — граница связи с Wi-Fi.** Диагностика на ненулевой ветви говорит, что питание используется Wi-Fi. Второй прямой указатель на C0930880 по C040E3BC загружается на C040E318 как r0 для spi_register_board_info при r1=0, а не как запись флага. Источник ненулевого значения не установлен. Не отождествлять GPIO190 с [GPIO202 Realtek](wifi-gpio202.md); общая физическая линия питания не доказана.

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
assert u(0xc042489c)==0xc040e460
D=u(0xc040e484);assert D==0xc08edce0 and u(D)==0xc07a3908 and u(0xc07a9774)==0xc0448bb0
assert k.count(b'rk29sdk_rfkill')==1
for x in [u(D+20),0xc0930880,0xc0930884]:print(hex(x),[hex(v+i.start()) for i in re.finditer(re.escape(struct.pack('<I',x)),k)])
for j in [D+20,*range(0xc0448ca0,0xc0448cbc,4)]:
 x=u(j);print(hex(j),hex(x),k[x-v:x-v+70].split(bytes(1))[0] if v<=x<v+len(k) else '')
for l,h in [(0xc040e314,0xc040e32c),(0xc040e460,0xc040e484),(0xc07a3908,0xc07a391c),(0xc0448bb0,0xc0448ca0)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(k[l-v:h-v],l):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
0xc0863601 ['0xc08edcf4']
0xc0930880 ['0xc040e3bc', '0xc0448cac']
0xc0930884 ['0xc0448cb8']
0xc08edcf4 0xc0863601 b'rk29sdk_rfkill'
0xc0448ca0 0xc0860c05 b'gpio5d6_sdmmc1pwren_name'
0xc0448ca4 0x66665b0 
0xc0448ca8 0xc086355b b'<6>bt turn on power\n'
0xc0448cac 0xc0930880 
0xc0448cb0 0xc0863586 b"<6>bt shouldn't shut off power, wifi is using it!\n"
0xc0448cb4 0xc0863570 b'<6>bt shut off power\n'
0xc0448cb8 0xc0930884 
~~~
