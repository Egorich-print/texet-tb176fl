# Полный заряд: GPIO131 и прямое присваивание 99 и 100%

Статика оригинального ядра, ARM VA − C0408000 = смещение в ядре. SHA-256 в проверке. Локальные Evidence IDs. Дополнение к [сглаживанию](battery-smoothing.md).

**BF1.** Драйвер C0911898 (probe C0692E90) и устройство C08ED7A8 ссылаются на одну строку rk2906-battery C08634FB. Probe на C0692E9C читает поле устройства +50h = C08EDBD4 и на 2ED0 сохраняет указатель в +6Ch объекта. status_samples C0692980, 29D8–29E0, 2A98–2AA4 берёт GPIO из +10h (131), сравнивает результат __gpio_get_value с +1Ch (1). Альтернативная ветвь с номером −1 не соответствует исходным данным этой платы. В [BS3](battery-smoothing.md) используется та же пара полей.

**BF2.** При нулевом результате get_charge_level C06929C4–29D4 сбрасывает счётчик +70h и ставит статус 3. При ненулевом результате и несовпадении GPIO C0692AA8–2ADC сбрасывает счётчик, ставит статус 1 и при необходимости запрашивает GPIO129=0. При совпадении C0692AE0–2AF8 увеличивает счётчик и заменяет значения >14 на 16. Старт с нуля:

- Первое совпадение: статус 1, процент P (+D4h) здесь не меняется.
- Со второго по четырнадцатое: беззнаковое (n−2)≤12 на 2AFC–2B14. Статус 1, P=99 независимо от прежнего P. Эта запись сама не выставляет флаг +D8h.
- Пятнадцатое и далее: n=16. Если P>94 и статус ещё не 4, на 2B38–2B4C устанавливаются статус 4, P=100 и флаг +D8h=1. При уже установленном статусе 4 повторной записи P в этой ветви нет. При P≤94 остаётся статус 1. Ветвь полного заряда запрашивает GPIO129=1 при чтении нуля.

**BF3.** Модель изолирует status_samples при постоянном питании и чтении 1, без других записей P. Для всех 101 начальных процентов на втором вызове получается 99, на пятнадцатом 100. Это не 15 секунд: [после resume](battery-poll-count.md) возможны многократные вызовы внутри одной работы. Внешние записи P, публикация уведомления и отрисовка не моделируются. Условие GPIO не доказывает физическую полноту заряда, назначение контакта на схеме или видимое состояние светодиода.

Вывод: адрес данных, GPIO и активный уровень; выборка ARM; затем вызов, счётчик, статус, P для начальных 50%.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert u(0xc0911898)==0xc0692e90
s=u(0xc08ed7a8);assert s==u(0xc09118ac) and b[s-v:].split(bytes(1))[0]==b'rk2906-battery'
d=u(0xc08ed7a8+0x50);print(hex(d),u(d+16),u(d+28))
assert (d,u(d+16),u(d+28))==(0xc08edbd4,131,1)
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x28a978:0x28abb0],0xc0692978):
 if '#0x70]' in i.op_str or '#0xd4]' in i.op_str or i.address in (0xc0692aa0,0xc0692b24):print(hex(i.address),i.mnemonic,i.op_str)
 # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
assert [n for n in range(17) if ((n-2)&0xffffffff)<=12]==list(range(2,15))
for start in range(101):
 n=0;p=start;status=1
 for k in range(1,17):
  n=n+1 if n<14 else 16
  if 2<=n<=14:status,p=1,99
  elif n>14 and p>94:
   if status!=4:status,p=4,100
  else:status=1
  assert p==(start if k==1 else 99 if k<15 else 100)
  if start==50 and k in (1,2,14,15,16):print(k,n,status,p)
PY
~~~

~~~text
0xc08edbd4 131 1
0xc06929c8 streq r5, [r4, #0x70]
0xc06929e4 ldr r3, [r4, #0xd4]
0xc0692a7c str r3, [r4, #0xd4]
0xc0692aa0 cmp r0, r3
0xc0692ab0 str r6, [r4, #0x70]
0xc0692ae0 ldr r3, [r4, #0x70]
0xc0692ae8 str r3, [r4, #0x70]
0xc0692af4 strgt r3, [r4, #0x70]
0xc0692af8 ldr r3, [r4, #0x70]
0xc0692b10 strls r3, [r4, #0xd4]
0xc0692b20 ldr r3, [r4, #0xd4]
0xc0692b24 cmp r3, #0x5e
0xc0692b44 str r3, [r4, #0xd4]
1 1 1 50
2 2 1 99
14 14 1 99
15 16 4 100
16 16 4 100
~~~
