# EBC: выбор слова +08h по режиму кадра

Локальные Evidence IDs. ARM VA минус C0408000 = смещение в ядре. Дополнение к [карте дисплея](display.md).

**DC1.** В таблице C0903C94 функция +04h — ebc_win_dsp_set C05A1D20. Она формирует +2C из ctx+B0/B4 (02580380), +30 и +34 из ctx+94/98 (02580320). В отличие от неё, ebc_register_update C05A2130 на 21A4 вызывает через ctx+134h функцию таблицы +10h (C0903CA4 → ebc_dsp_ctl_set C05A1E24). Затем 21C4 через +14h вызывает установку адресов изображений. Эти два вызова не программируют размеры окна.

**DC2.** C05A2134–219C читает режим текущего дескриптора +0Ch. При 0…12 тестирует один бит в масках 0522, 1A01 и CC. Вторая маска образована как 1+1A00. Первоначальная проверка полного покрытия не прошла: 4 не входит ни в одну маску и попадает на 218C, как беззнаковые значения выше 12. C05A1E24–1E60 объединяет C0030000 с r1,r2,r3, заменяет тень ctx+E4 и пишет в +08, затем FFFF в +50. Старое слово +08 здесь не подмешивается.

| Режимы на входе | +08 |
|---|---|
| 0, 9, 11, 12 | C8030000 |
| 1, 5, 8, 10 | D8030000 |
| 4 и вне таблицы | D8030000 |
| 2, 3, 6, 7 | F8030000 |

**DC3.** Для [ранних кадров](ebc-early-frames.md) режимы 5 и 1 совпадают по этому слову, хотя LUT различны. Режим 3 и его возможная [подмена на 6](ebc-part-mode.md) также совпадают. Поэтому одно значение +08 не идентифицирует режим или тип LUT. Это расчёт записи в данной функции, не итоговое чтение контроллера и не измерение DMA.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
assert struct.unpack_from('<I',b,0xc0903ca4-0xc0408000)[0]==0xc05a1e24
for x,y in [(0x1e24,0x1e68),(0x2130,0x21a8)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x198000+x:0x198000+y],0xc05a0000+x):
  if i.mnemonic in ('orr','movw','movne','tst'):print(hex(i.address),i.mnemonic,i.op_str)
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
for m in range(13):
 bit=1<<m
 hits=[mask for mask in (0x522,0x1a01,0xcc) if bit&mask]
 assert len(hits)==int(m!=4)
 val=0xc8030000 | {0x522:0x10000000,0x1a01:0,0xcc:0x30000000,None:0x10000000}[next(iter(hits),None)]
 print(m,hex(val))
PY
~~~

~~~text
0xc05a1e24 orr r1, r1, #0xc0000000
0xc05a1e2c orr r1, r1, #0x30000
0xc05a1e30 orr r1, r1, r2
0xc05a1e38 orr r1, r1, r3
0xc05a1e50 movw r3, #0xffff
0xc05a214c movw r1, #0x522
0xc05a2170 movne r2, r1
0xc05a217c tst r3, #0xcc
0xc05a2180 movne r1, #0x20000000
0 0xc8030000
1 0xd8030000
2 0xf8030000
3 0xf8030000
4 0xd8030000
5 0xd8030000
6 0xf8030000
7 0xf8030000
8 0xd8030000
9 0xc8030000
10 0xd8030000
11 0xc8030000
12 0xc8030000
~~~
