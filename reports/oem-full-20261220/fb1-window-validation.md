# FB1: чтение повёрнутых размеров не гарантирует установку окна

**PV1.** В [5001h](fb1-query-size.md) угол берётся из текущего F+A8h. В 4601h после [GET и изменения полей pretest](pretest-fb1-window.md) проверяется запрошенный var+88h. При базе var=F+20h смещения соответствуют друг другу. pretest на рассмотренном пути не меняет угол после GET. При неизменном состоянии и успешном GET это одинаковые значения, а не обязательно свойство Android. Адреса VA ядра ARM, K=VA−C0408000, IMG+67E40. ID локальные.

**PV2.** При вызове fb1_check_var C059DA84–DAB8 для угла 90 либо 270 выдаёт LCDC not support rotate! и сразу переходит на C059DBA0 (−22). Это раньше проверки размеров и выравнивания. В отличие от [WIN0](win0-rotate-result.md), проверки ctx+14h здесь нет. fb_set_var вызывает валидатор по +14h таблицы C0903A30 на C058FD08 и при ошибке обходит применение. Если при сброшенном бите 80h активации все 160 байт совпадают, возможен обход самого валидатора (C058FCC0–FCD8). Не утверждается безусловная ошибка ioctl.

**PV3.** Для углов 0 и 180 при текущем и встроенном профиле 800×600 запрос pretest имеет 16 bpp, окно 640×480 с началом 80,60 и источник 640×480 без смещения. Проверки границ C059DBD8–DC20 проходят. Младшая тетрада var+50h равна 2, LE32[C059DC90] ведёт на C059DD0C. Ширины округляются вверх до кратного 4, высоты до чётного, смещения вниз по тем же границам: здесь изменений нет. Контроль отношения (480<<12)/480=4096 внутри 512…32768. Модель даёт возврат 0 из проверки, не гарантию установки. Портретные 600×480 с xoffset=20 описывают сформированный запрос, но не принятый режим при var.rotate=90/270. Не установлено фактическое исполнение на книге.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
assert sy[u(0xc0903a44)]=='fb1_check_var'
q=lit(0xc059dab0);print(hex(q),b[q-v:q-v+40].split(bytes(1))[0])
assert u(0xc059dc88+2*4)==0xc059dd0c
for x,y in [(0xc058fcc0,0xc058fd14),(0xc058feb8,0xc058fed4),(0xc059da84,0xc059dabc),(0xc059dba0,0xc059dba8),(0xc059dc78,0xc059dc88),(0xc059dd0c,0xc059dd58),(0xc059de00,0xc059de3c)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):print(hex(i.address),i.mnemonic,i.op_str)
for a in (0,90,180,270):
 if a in (90,270):print(a,'early',-22);continue
 w,h,X,Y=640,480,80,60
 assert X+w<=800 and Y+h<=600 and w%4==h%2==0
 ratio=(h<<12)//480;assert 512<=ratio<=32768
 print(a,w,h,ratio,0)
PY
~~~

~~~text
0xc0878f2a b'LCDC not support rotate!\n'
0xc058fcc0 tst r6, #0x80
0xc058fcc4 bne #0xc058fcdc
0xc058fcc8 add r0, r0, #0x20
0xc058fccc mov r2, #0xa0
0xc058fcd0 bl #0xc0580880
0xc058fcd4 subs r5, r0, #0
0xc058fcd8 beq #0xc058fec4
0xc058fcdc ldr r3, [r4, #0x21c]
0xc058fce0 ldr r5, [r3, #0x14]
0xc058fce4 cmp r5, #0
0xc058fce8 bne #0xc058fd00
0xc058fcec mov r0, sb
0xc058fcf0 add r1, r4, #0x20
0xc058fcf4 mov r2, #0xa0
0xc058fcf8 bl #0xc057a2e0
0xc058fcfc b #0xc058fec4
0xc058fd00 mov r0, sb
0xc058fd04 mov r1, r4
0xc058fd08 blx r5
0xc058fd0c subs fp, r0, #0
0xc058fd10 bne #0xc058feb8
0xc058feb8 mov r5, fp
0xc058febc b #0xc058fec4
0xc058fec0 mvn r5, #0x15
0xc058fec4 mov r0, r5
0xc058fec8 add sp, sp, #0x154
0xc058fecc pop {r4, r5, r6, r7, r8, sb, sl, fp, pc}
0xc058fed0 addgt r8, r7, r1, lsl r5
0xc059da84 ldr r1, [r4, #0x88]
0xc059da88 ldr sb, [r4, #0x50]
0xc059da8c ldr r5, [r4, #0x1c]
0xc059da90 ldr r2, [r0, #0x33c]
0xc059da94 mov r3, r0
0xc059da98 movw r0, #0x10e
0xc059da9c cmp r1, r0
0xc059daa0 cmpne r1, #0x5a
0xc059daa4 ldrh r8, [r2, #6]
0xc059daa8 ldrh r7, [r2, #4]
0xc059daac bne #0xc059dabc
0xc059dab0 ldr r0, [pc, #0x384]
0xc059dab4 bl #0xc07a5e1c
0xc059dab8 b #0xc059dba0
0xc059dba0 mvn r0, #0x15
0xc059dba4 b #0xc059de34
0xc059dc78 and r2, sb, #0xf
0xc059dc7c cmp r2, #5
0xc059dc80 ldrls pc, [pc, r2, lsl #2]
0xc059dc84 b #0xc059ddf0
0xc059dd0c ldr ip, [r4, #0xc]
0xc059dd10 add sl, sl, #3
0xc059dd14 ldr r0, [r4]
0xc059dd18 bic sl, sl, #3
0xc059dd1c ldr r1, [r4, #4]
0xc059dd20 add ip, ip, #1
0xc059dd24 ldr r2, [r4, #0x10]
0xc059dd28 add r0, r0, #3
0xc059dd2c ldr r3, [r4, #0x14]
0xc059dd30 add r1, r1, #1
0xc059dd34 bic ip, ip, #1
0xc059dd38 bic r0, r0, #3
0xc059dd3c bic r1, r1, #1
0xc059dd40 bic r2, r2, #3
0xc059dd44 bic r3, r3, #1
0xc059dd48 stm r4, {r0, r1, sl, ip}
0xc059dd4c str r2, [r4, #0x10]
0xc059dd50 str r3, [r4, #0x14]
0xc059dd54 b #0xc059de00
0xc059de00 ldr r3, [r4, #0x88]
0xc059de04 movw r2, #0x10e
0xc059de08 mov r1, r6
0xc059de0c cmp r3, r2
0xc059de10 cmpne r3, #0x5a
0xc059de14 ldrheq r0, [r4]
0xc059de18 ldrhne r0, [r4, #4]
0xc059de1c lsl r0, r0, #0xc
0xc059de20 bl #0xc0579f8c
0xc059de24 sub r0, r0, #0x200
0xc059de28 cmp r0, #0x7e00
0xc059de2c mvnhi r0, #0x15
0xc059de30 movls r0, #0
0xc059de34 add sp, sp, #0x3c
0xc059de38 pop {r4, r5, r6, r7, r8, sb, sl, fp, pc}
0 640 480 4096 0
90 early -22
180 640 480 4096 0
270 early -22
~~~
