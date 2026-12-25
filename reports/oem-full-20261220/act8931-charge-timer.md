# ACT8931: от запроса зарядки до двух GPIO

Статика оригинального ядра, ARM VA − C0408000 = смещение в ядре. Локальные Evidence IDs. Продолжение [MC2](usb-msc-charge.md) и [P3](power.md).

**CL1.** act8931_charge_charge_level_set C05AD8A0–D934 возвращает 0 даже при нулевом указателе из C095F578. Для существующего объекта таблица D8C0 оставляет 0…4 без изменения, прочие аргументы заменяет на 1. Запрос записывается в +50h. Сравнение идёт с сохранённым +54h, а не с предыдущим запросом. При различии +4Ch получает 1, mod_timer для +14h вызывается со сроком от текущего счётчика через msecs_to_jiffies(1000). При равенстве функция не отменяет прежний таймер и не очищает флаг.

**CL2.** C05ADBF8–DC34: +0Ch = 1000 мс, +10h = ~0xB0000000 = 0x4FFFFFFF мс. Второе значение служит для начального срока и переноса после обработки, не для обычной задержки изменения. C05ADBD8 также вызывает проверку уровня непосредственно при инициализации. Callback C05ADC78–DCD4 при флаге не равном 1 выходит; иначе очищает флаг, вызывает проверку и переносит таймер по +10h.

**CL3.** act8931_charge_check_charge_level C05ADA2C–DAC4 при равенстве пропускает оба выхода. Иначе вызывает gpio_direction_output сначала для GPIO216, затем GPIO191: 0 и 1 → (0,0), 2 → (0,1), 3 → (1,0), 4 → (1,1). Поэтому переход 0→1 вызывает обе операции даже при одинаковой целевой паре. Первый результат замещается аргументами второго вызова, второй не проверяется. На DAB8–DABC код заново читает +50h и копирует в +54h, возвращает 0. Сохранённое значение не является подтверждением с выводов. В этих функциях нет прямой записи регистра тока по I²C. Драйвер батареи отдельно управляет GPIO216; задержку пары нельзя переносить на все изменения GPIO216.

**Модель.** Старт +54h=1, запросы через 500 мс начиная с нуля, без иных записей или раннего callback. Три запроса 4 переносят срок до 2000 мс от начала. Для 4→1 остаётся срок 1000 мс, но сравнение при обработке пропускает GPIO. Для 4→2 срок 1500 мс и применяется запрос 2 без промежуточного 4 этим обработчиком. Это иллюстрация, а не измеренный период опроса или доказательство ошибки на книге.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert [u(u(0xc05ad8c0+4*j)) for j in range(5)]==[0xe3a03000+j for j in range(5)]
assert [u(0xc05ada54+4*j) for j in range(4)]==[0xc05ada64+12*j for j in range(4)]
for x,y in [(0xd8a0,0xd8c0),(0xd8d4,0xd938),(0xda2c,0xda54),(0xda64,0xdac8),(0xdbd0,0xdc44),(0xdc78,0xdcd8)]:
 p=0xc05a0000+x
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:p-v+y-x],p):
  if i.mnemonic=='bl' or i.address in [0xc05adab8,0xc05adabc,0xc05adc0c]:print(hex(i.address),i.mnemonic,i.op_str)
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
for seq in [(4,4,4),(4,1),(4,2)]:
 saved=1;due=None
 for t,want in enumerate(seq):
  if want!=saved:due=500*t+1000
 print(seq,due,'skip' if want==saved else want)
PY
~~~

~~~text
0xc05ad920 bl #0xc045b1f4
0xc05ad92c bl #0xc0460f74
0xc05ada90 bl #0xc058e3e8
0xc05adaa8 bl #0xc058e3e8
0xc05adab4 bl #0xc058e3e8
0xc05adab8 ldr r3, [r4, #0x50]
0xc05adabc str r3, [r4, #0x54]
0xc05adbd8 bl #0xc05ada2c
0xc05adc0c mvn ip, #0xb0000000
0xc05adc18 bl #0xc04607c0
0xc05adc28 bl #0xc045b1f4
0xc05adc34 bl #0xc0460f74
0xc05adc9c bl #0xc05ada2c
0xc05adcac bl #0xc045b1f4
0xc05adcb8 bl #0xc0460f74
(4, 4, 4) 2000 4
(4, 1) 1000 skip
(4, 2) 1500 2
~~~
