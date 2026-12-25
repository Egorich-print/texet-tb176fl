# Начальный процент батареи: файл, напряжение и GPIO131

Оригинальное ядро, ARM VA C069xxxx → смещение 288000h+xxxx. SHA-256 в проверке. Локальные Evidence IDs. Дополнение к [BF1–3](battery-full.md) и [BS4](battery-smoothing.md).

**BP1. При включении нет ожидания 15 совпадений.** В probe C06930CC–30D8 расчёт по напряжению записывается в +D4h, статус +C0h = 3. При ненулевом get_charge_level статус становится 1. Если заданный вход платы GPIO131 совпадает с активным уровнем 1, C069310C–3118 ставит статус 4 и сразу 100%. Затем 311C вызывает poweron_capacity_check. Это отличается от счётчика периодического status_samples. После сверки 3130–3140 заменяет 0 на 1 в поле процента. Это не нижняя граница во всех режимах.

**BP2. Сверка.** P — процент на входе в функцию, S — слово из /data/bat_last_capacity.dat. C0692C94–2CD8 открывает файл для чтения и запрашивает 4 байта. При ошибке открытия S=−1. Проверка (S−1) unsigned ≤98 оставляет только 1…99, иначе S заменяется на P. При успешном открытии возврат sys_read не проверяется: C0692CD0 сразу подставляет дескриптор для sys_close. Поэтому ошибку или неполное чтение нельзя приравнивать к отсутствующему файлу. На устройстве файл не читался.

| Статус | Правило C0692CF0–2D3C |
|---|---|
| 3, без зарядки | При P>S+50 оставить P, иначе взять min(P,S). |
| 1, зарядка и другие кроме 3,4 | max(P,S). |
| 4, полный | При P>80 поставить 100, иначе не менять P. S не участвует. |

При S=30 и статусе 3 оценка 80 превращается в 30, а 81 остаётся 81. Для статуса 4 порог относится к P на входе в функцию: на описанном пути probe туда уже поступает 100, а не исходная оценка напряжения.

**BP3.** C0692D40–2D44 выставляет +D8h=1 даже без изменения результата. Повторный вызов в timer_work на C06934F8 требует ненулевого +F4h и очищает его перед вызовом. В probe 3138 записывает туда ноль. Источник ненулевого значения не установлен. Значение после сверки не доказывает, что именно его увидит пользователь.

Проверка из корня: выборка инструкций и сравнение двух форм записи правил для P=0…100, S=−1…101 и статусов 1,3,4. Последние две строки — P и результаты по статусам 1,3,4 при S=30. Это модель, не запуск OEM.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
u=lambda x:struct.unpack_from('<I',b,0x288000+x)[0]
assert b[u(0x2d50)-0xc0408000:][:28]==b'/data/bat_last_capacity.dat'+bytes(1)
assert [u(x)&255 for x in (0x2ce0,0x2cfc,0x2d24)]==[98,80,50]
for x,y in [(0x2c8c,0x2d4c),(0x30cc,0x3144),(0x34e4,0x34fc)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x288000+x:0x288000+y],0xc0690000+x):
  if i.mnemonic=='bl' or '#0xd4]' in i.op_str:print(hex(i.address),i.mnemonic,i.op_str)
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
def check(p,s,status):
 if ((s-1)&0xffffffff)>98:s=p
 if status==4:return 100 if p>80 else p
 if status==3:return p if p>s+50 else min(p,s)
 return max(p,s)
for p in range(101):
 for s in range(-1,102):
  for status in (1,3,4):
   expected=p
   if status==4 and p>=81:expected=100
   if status==3 and 1<=s<=99 and 1<=p-s<=50:expected=s
   if status==1 and p<s<=99:expected=s
   assert check(p,s,status)==expected
print(101*103*3)
for p in (80,81):print(p,[check(p,30,k) for k in (1,3,4)])
PY
~~~

~~~text
0xc0692ca4 ldr r4, [r3, #0xd4]
0xc0692ca8 bl #0xc04b5610
0xc0692cb8 bl #0xc07a5e1c
0xc0692ccc bl #0xc04b7c18
0xc0692cd4 bl #0xc04b536c
0xc0692d04 strgt r3, [r2, #0xd4]
0xc0692d18 strge r3, [r2, #0xd4]
0xc0692d1c strlt r4, [r2, #0xd4]
0xc0692d2c strgt r4, [r2, #0xd4]
0xc0692d38 strle r3, [r2, #0xd4]
0xc0692d3c strgt r4, [r2, #0xd4]
0xc06930cc bl #0xc0692bb4
0xc06930d8 str r0, [r4, #0xd4]
0xc06930e0 bl #0xc069287c
0xc0693100 bl #0xc058dc70
0xc0693118 streq r3, [r4, #0xd4]
0xc069311c bl #0xc0692c8c
0xc0693124 ldr r2, [r4, #0xd4]
0xc0693140 streq r3, [r4, #0xd4]
0xc06934f8 bl #0xc0692c8c
31209
80 [80, 30, 80]
81 [81, 81, 100]
~~~
