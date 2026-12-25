# RTL8188EU: как ядро выбирает имя адаптера

**WNM1.** В ядре параметр 8188eu.ifname указывает на C090C6F4. Оба исходных указателя C090C6F4 и C090C6F8 ведут на wlan%d. В rtw_init_netdev два поля адаптера +30F6h и +3106h получают строки с ограничением 16 байт. В rtw_drv_register_netdev при индексе +4198h равном 0 или 1 выбирается соответственно первое или второе поле исходного адаптера, иначе используется литерал wlan%d. Это исходные значения, не чтение параметров работающего ядра.

**WNM2.** dev_alloc_name C06EF804 для шаблона с %d сопоставляет существующие имена через sscanf и обратное форматирование, отмечает занятые номера и ищет первый свободный бит (C06EF8FC). Сформированное имя проверяется через __dev_get_by_name перед strlcpy. Если wlan0 занят, а wlan1 свободен, кандидат — wlan1. Это нормальный выбор номера, не ошибка. rtw_init_netdev_name на C06464CC не проверяет результат dev_alloc_name, вызывает netif_carrier_off и возвращает 0. На C0646584–88 отдельно проверяется результат register_netdev. Гарантии регистрации нет.

**WNM3.** Архив research/boot/live/factory-boot-20261109.txt:314: [   18.141205] ADDRCONF(NETDEV_UP): wlan0: link is not ready.. Там имя согласуется с [поиском Android](wifi-client-ready.md). Если же адаптер получит wlan1, [проверка третьей строки](wifi-proc-wireless.md) не распознает его по собственному имени. Если в ней уже есть другой wlan0, тест сам по себе не различит устройства. Это условные случаи, не наблюдение конфликта на книге.

## Повтор по IMG, VA ядра ARM

Последние строки — модель для наборов занятых числовых суффиксов без параллельной регистрации.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
z=lambda x:b[x-v:b.index(bytes(1),x-v)]
P=u(0xc08bcc40);print(z(u(0xc08bcc30)),hex(P),z(u(P)),z(u(P+4)),z(0xc0897428))
assert P==0xc090c678+0x7c and u(P)==u(P+4)==0xc0896640 and z(u(P))==b'wlan%d'
for p,q in [(0xc06461dc,0xc06464a4),(0xc06464c4,0xc0646594),(0xc06ef804,0xc06ef970)]:
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:q-v],p):
  t=ins.op_str
  if 0xc06461e4<=ins.address<0xc064646c and not t.startswith('r4,'):continue
  print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
for used in [(),(0,),(1,),(0,1),(0,2)]:print(used,z(u(P))%next(j for j in range(4) if j not in used))
PY
~~~

~~~text
b'8188eu.ifname' 0xc090c6f4 b'wlan%d' b'wlan%d' b'%s'
0xc06461dc movw r4, #0xc678
0xc06461e0 movt r4, #0xc090
0xc064646c movw r5, #0x7428
0xc0646470 movt r5, #0xc089
0xc0646474 add r0, r6, #0x30c0
0xc0646478 add r0, r0, #0x36
0xc064647c mov r1, #0x10
0xc0646480 mov r2, r5
0xc0646484 ldr r3, [r4, #0x7c]
0xc0646488 bl snprintf
0xc064648c add r0, r6, #0x3100
0xc0646490 add r0, r0, #6
0xc0646494 mov r1, #0x10
0xc0646498 mov r2, r5
0xc064649c ldr r3, [r4, #0x80]
0xc06464a0 bl snprintf
0xc06464c4 push {r4, lr}
0xc06464c8 mov r4, r0
0xc06464cc bl dev_alloc_name
0xc06464d0 mov r0, r4
0xc06464d4 bl netif_carrier_off
0xc06464d8 mov r0, #0
0xc06464dc pop {r4, pc}
0xc06464e0 push {r4, r5, r6, r7, r8, sb, sl, fp, lr}
0xc06464e4 sub sp, sp, #0x14
0xc06464e8 ldr sl, [r0, #0x1c]
0xc06464ec ldrb r3, [sl, #0x50]
0xc06464f0 cmp r3, #3
0xc06464f4 bhi #0xc06465d0
0xc06464f8 cmp r3, #0
0xc06464fc ble #0xc06465d0
0xc0646500 mov r6, sl
0xc0646504 mov r7, #0
0xc0646508 movw sb, #0x4198
0xc064650c movw fp, #0x40e8
0xc0646510 add r3, r0, #0x3100
0xc0646514 add r3, r3, #6
0xc0646518 str r3, [sp, #4]
0xc064651c movw r4, #0x6640
0xc0646520 movt r4, #0xc089
0xc0646524 str r4, [sp, #0xc]
0xc0646528 sub r3, r3, #0x10
0xc064652c str r3, [sp, #8]
0xc0646530 ldr r4, [r6, #0x40]
0xc0646534 cmp r4, #0
0xc0646538 beq #0xc06465bc
0xc064653c ldrb r3, [r4, sb]
0xc0646540 cmp r3, #0
0xc0646544 ldreq r8, [sp, #8]
0xc0646548 beq #0xc064655c
0xc064654c cmp r3, #1
0xc0646550 ldr r8, [sp, #4]
0xc0646554 ldr r3, [sp, #0xc]
0xc0646558 movne r8, r3
0xc064655c ldr r5, [r4, fp]
0xc0646560 mov r0, r5
0xc0646564 mov r1, r8
0xc0646568 bl rtw_init_netdev_name
0xc064656c ldr r0, [r5, #0x140]
0xc0646570 add r1, r4, #0x31c0
0xc0646574 add r1, r1, #0x33
0xc0646578 mov r2, #6
0xc064657c bl _rtw_memcpy
0xc0646580 mov r0, r5
0xc0646584 bl register_netdev
0xc0646588 cmp r0, #0
0xc064658c beq #0xc06465bc
0xc0646590 movw r3, #0x4198
0xc06ef804 push {r4, r5, r6, r7, r8, sb, sl, fp, lr}
0xc06ef808 mov r5, r1
0xc06ef80c sub sp, sp, #0x1c
0xc06ef810 mov fp, r0
0xc06ef814 mov r1, #0xf
0xc06ef818 mov r0, r5
0xc06ef81c mov r2, #0x25
0xc06ef820 mov r3, #0
0xc06ef824 str r3, [sp, #0x14]
0xc06ef828 bl strnchr
0xc06ef82c cmp r0, #0
0xc06ef830 beq #0xc06ef910
0xc06ef834 ldrb r3, [r0, #1]
0xc06ef838 cmp r3, #0x64
0xc06ef83c bne #0xc06ef968
0xc06ef840 add r0, r0, #2
0xc06ef844 mov r1, #0x25
0xc06ef848 bl strchr
0xc06ef84c cmp r0, #0
0xc06ef850 bne #0xc06ef968
0xc06ef854 add r0, r0, #0x20
0xc06ef858 bl get_zeroed_page
0xc06ef85c subs r6, r0, #0
0xc06ef860 mvneq r5, #0xb
0xc06ef864 beq #0xc06ef95c
0xc06ef868 ldr r7, [pc, #0x100]
0xc06ef86c add sl, sp, #0x14
0xc06ef870 movw sb, #0x7fff
0xc06ef874 add r8, sp, #4
0xc06ef878 ldr r4, [r7, #0x38]!
0xc06ef87c b #0xc06ef8d0
0xc06ef880 bl sscanf
0xc06ef884 cmp r0, #0
0xc06ef888 beq #0xc06ef8cc
0xc06ef88c ldr r3, [sp, #0x14]
0xc06ef890 cmp r3, sb
0xc06ef894 bhi #0xc06ef8cc
0xc06ef898 mov r2, r5
0xc06ef89c mov r1, #0x10
0xc06ef8a0 mov r0, r8
0xc06ef8a4 bl snprintf
0xc06ef8a8 mov r1, r4
0xc06ef8ac mov r0, r8
0xc06ef8b0 mov r2, #0x10
0xc06ef8b4 bl strncmp
0xc06ef8b8 mov r1, r6
0xc06ef8bc cmp r0, #0
0xc06ef8c0 bne #0xc06ef8cc
0xc06ef8c4 ldr r0, [sp, #0x14]
0xc06ef8c8 bl _set_bit_le
0xc06ef8cc ldr r4, [r4, #0x34]
0xc06ef8d0 sub r4, r4, #0x34
0xc06ef8d4 mov r3, r4
0xc06ef8d8 ldr r2, [r3, #0x34]!
0xc06ef8dc pld [r2]
0xc06ef8e0 cmp r3, r7
0xc06ef8e4 mov r0, r4
0xc06ef8e8 mov r1, r5
0xc06ef8ec mov r2, sl
0xc06ef8f0 bne #0xc06ef880
0xc06ef8f4 mov r1, #0x8000
0xc06ef8f8 mov r0, r6
0xc06ef8fc bl _find_first_zero_bit_le
0xc06ef900 mov r1, #0
0xc06ef904 str r0, [sp, #0x14]
0xc06ef908 mov r0, r6
0xc06ef90c bl free_pages
0xc06ef910 add r4, sp, #4
0xc06ef914 mov r2, r5
0xc06ef918 mov r1, #0x10
0xc06ef91c ldr r3, [sp, #0x14]
0xc06ef920 mov r0, r4
0xc06ef924 bl snprintf
0xc06ef928 ldr r0, [pc, #0x40]
0xc06ef92c mov r1, r4
0xc06ef930 bl __dev_get_by_name
0xc06ef934 cmp r0, #0
0xc06ef938 mvnne r5, #0x16
0xc06ef93c bne #0xc06ef95c
0xc06ef940 ldr r5, [sp, #0x14]
0xc06ef944 cmp r5, #0
0xc06ef948 blt #0xc06ef95c
0xc06ef94c mov r0, fp
0xc06ef950 mov r1, r4
0xc06ef954 mov r2, #0x10
0xc06ef958 bl strlcpy
0xc06ef95c mov r0, r5
0xc06ef960 add sp, sp, #0x1c
0xc06ef964 pop {r4, r5, r6, r7, r8, sb, sl, fp, pc}
0xc06ef968 mvn r5, #0x15
0xc06ef96c b #0xc06ef95c
() b'wlan0'
(0,) b'wlan1'
(1,) b'wlan0'
(0, 1) b'wlan2'
(0, 2) b'wlan1'
~~~
