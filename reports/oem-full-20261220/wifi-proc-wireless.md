# Почему Android видит wlan0 при нулевой статистике

**WPRC1 — вывод ядра.** В wireless_dev_seq_show (VA C07A12F8) служебное значение 1 печатает две строки заголовка с версией 22. Для устройства вызывается get_wireless_stats. При ненулевой статистике строка выводится; даже при нулевом указателе статистики ненулевое поле net_device+AC позволяет вывести строку с резервными данными. Пропуск на C07A1338 происходит, если оба указателя нулевые. Начало формата %6s: оставляет перед wlan0 пробел, который не мешает [поиску подстроки](wifi-client-ready.md).

**WPRC2 — Realtek.** По [указателю H](wifi-wext-private.md) C090C7F0 поле +14h ведёт к rtw_get_wireless_stats. При P=[net_device+2E0h] и сброшенном бите 0 слова P+20h код обнуляет P+4166h…4168h. При установленном бите заполняет их из трёх байтов, для среднего использует ((P[1774h]+1)>>1)−95 с записью младшего байта. Обе ветви задают флаги 0Fh и возвращают P+4164h. Поэтому отсутствие ненулевых показателей не препятствует выводу. Для байтов 0,0,0 форматирование с битом 3 вычитает 256 из уровня и шума: −256 в модели не измерение радиосигнала. После печати для обычной статистики очищаются биты 0…2 флагов.

**WPRC3 — модель.** При двух строках заголовка третий короткий фрагмент соответствует первому напечатанному интерфейсу. Если первым идёт wlan1 или p2p0, а wlan0 вторым, проверка Android пропускает wlan0. В модели статус и счётчики приняты нулевыми. Реальный состав, порядок интерфейсов, смысл бита P+20h и состояние ассоциации в момент чтения не установлены. Это не снимок procfs.

## Повтор по IMG

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
z=lambda x:b[x-v:b.index(bytes(1),x-v)]
assert u(0xc090c7f0+20)==0xc0647bb0
for p,q in [(0xc0647bb0,0xc0647c3c),(0xc07a01cc,0xc07a01f8),(0xc07a12f8,0xc07a13fc)]:
 print(sy[p])
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:q-v],p):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
head=z(lit(0xc07a1310))%22;fmt=z(lit(0xc07a13a8));assert head.count(bytes([10]))==2
row=lambda n:fmt%((n,0,0,46,-256,46,-256,46)+(0,)*6)
print(head,row(b'wlan0'))
for names in [(b'wlan0',),(b'wlan0',b'wlan1'),(b'wlan1',b'wlan0'),(b'p2p0',b'wlan0')]:
 lines=(head+b''.join(map(row,names))).splitlines();assert max(map(len,lines))<1023
 print(names,b'wlan0:' in lines[2])
PY
~~~

~~~text
rtw_get_wireless_stats
0xc0647bb0 str r4, [sp, #-4]!
0xc0647bb4 ldr r4, [r0, #0x2e0]
0xc0647bb8 ldr r3, [r4, #0x20]
0xc0647bbc tst r3, #1
0xc0647bc0 bne #0xc0647be4
0xc0647bc4 mov r3, #0
0xc0647bc8 movw r2, #0x4166
0xc0647bcc strb r3, [r4, r2]
0xc0647bd0 movw r2, #0x4167
0xc0647bd4 strb r3, [r4, r2]
0xc0647bd8 movw r2, #0x4168
0xc0647bdc strb r3, [r4, r2]
0xc0647be0 b #0xc0647c20
0xc0647be4 movw r3, #0x1775
0xc0647be8 ldrb r1, [r4, r3]
0xc0647bec movw r3, #0x1776
0xc0647bf0 ldrb r2, [r4, r3]
0xc0647bf4 movw r3, #0x1774
0xc0647bf8 ldrb r0, [r4, r3]
0xc0647bfc add r0, r0, #1
0xc0647c00 lsr r0, r0, #1
0xc0647c04 sub r0, r0, #0x5f
0xc0647c08 movw r3, #0x4167
0xc0647c0c strb r0, [r4, r3]
0xc0647c10 movw r3, #0x4166
0xc0647c14 strb r1, [r4, r3]
0xc0647c18 movw r3, #0x4168
0xc0647c1c strb r2, [r4, r3]
0xc0647c20 mov r2, #0xf
0xc0647c24 movw r3, #0x4169
0xc0647c28 strb r2, [r4, r3]
0xc0647c2c add r0, r4, #0x4100
0xc0647c30 add r0, r0, #0x64
0xc0647c34 ldm sp!, {r4}
0xc0647c38 bx lr
get_wireless_stats
0xc07a01cc push {r4, lr}
0xc07a01d0 ldr r3, [r0, #0xac]
0xc07a01d4 cmp r3, #0
0xc07a01d8 beq #0xc07a01f0
0xc07a01dc ldr r3, [r3, #0x14]
0xc07a01e0 cmp r3, #0
0xc07a01e4 beq #0xc07a01f0
0xc07a01e8 blx r3
0xc07a01ec pop {r4, pc}
0xc07a01f0 mov r0, #0
0xc07a01f4 pop {r4, pc}
wireless_dev_seq_show
0xc07a12f8 cmp r1, #1
0xc07a12fc push {r4, r5, r6, r7, lr}
0xc07a1300 mov r5, r1
0xc07a1304 sub sp, sp, #0x34
0xc07a1308 mov r6, r0
0xc07a130c bne #0xc07a1320
0xc07a1310 ldr r1, [pc, #0xe4]
0xc07a1314 mov r2, #0x16
0xc07a1318 bl seq_printf
0xc07a131c b #0xc07a13f0
0xc07a1320 mov r0, r1
0xc07a1324 bl get_wireless_stats
0xc07a1328 subs r4, r0, #0
0xc07a132c bne #0xc07a1340
0xc07a1330 ldr r3, [r5, #0xac]
0xc07a1334 cmp r3, #0
0xc07a1338 beq #0xc07a13f0
0xc07a133c ldr r4, [pc, #0xbc]
0xc07a1340 ldrb r3, [r4, #5]
0xc07a1344 mov r0, r6
0xc07a1348 ldrb r6, [r4, #2]
0xc07a134c mov r2, r5
0xc07a1350 tst r3, #1
0xc07a1354 ldrb r1, [r4, #4]
0xc07a1358 movne r7, #0x2e
0xc07a135c moveq r7, #0x20
0xc07a1360 ands ip, r3, #8
0xc07a1364 ldrb r5, [r4, #3]
0xc07a1368 movne ip, #0x100
0xc07a136c tst r3, #2
0xc07a1370 movne lr, #0x2e
0xc07a1374 moveq lr, #0x20
0xc07a1378 tst r3, #4
0xc07a137c rsb r5, ip, r5
0xc07a1380 ldrh r3, [r4]
0xc07a1384 rsb ip, ip, r1
0xc07a1388 stm sp, {r6, r7}
0xc07a138c movne r1, #0x2e
0xc07a1390 moveq r1, #0x20
0xc07a1394 str r5, [sp, #8]
0xc07a1398 str r1, [sp, #0x14]
0xc07a139c str lr, [sp, #0xc]
0xc07a13a0 str ip, [sp, #0x10]
0xc07a13a4 ldr ip, [r4, #8]
0xc07a13a8 ldr r1, [pc, #0x54]
0xc07a13ac str ip, [sp, #0x18]
0xc07a13b0 ldr ip, [r4, #0xc]
0xc07a13b4 str ip, [sp, #0x1c]
0xc07a13b8 ldr ip, [r4, #0x10]
0xc07a13bc str ip, [sp, #0x20]
0xc07a13c0 ldr ip, [r4, #0x14]
0xc07a13c4 str ip, [sp, #0x24]
0xc07a13c8 ldr ip, [r4, #0x18]
0xc07a13cc str ip, [sp, #0x28]
0xc07a13d0 ldr ip, [r4, #0x1c]
0xc07a13d4 str ip, [sp, #0x2c]
0xc07a13d8 bl seq_printf
0xc07a13dc ldr r3, [pc, #0x1c]
0xc07a13e0 cmp r4, r3
0xc07a13e4 ldrbne r3, [r4, #5]
0xc07a13e8 bicne r3, r3, #7
0xc07a13ec strbne r3, [r4, #5]
0xc07a13f0 mov r0, #0
0xc07a13f4 add sp, sp, #0x34
0xc07a13f8 pop {r4, r5, r6, r7, pc}
b'Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE\n face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22\n' b' wlan0: 0000    0.  -256.  -256.       0      0      0      0      0        0\n'
(b'wlan0',) True
(b'wlan0', b'wlan1') True
(b'wlan1', b'wlan0') False
(b'p2p0', b'wlan0') False
~~~
