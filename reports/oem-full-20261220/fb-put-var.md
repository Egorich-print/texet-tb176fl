# Между двумя чтениями FBIOGET_VSCREENINFO

**FV1.** В gralloc.rk29board.so (VA ELF) между 557C и 5620 выполняется FBIOPUT_VSCREENINFO: 55D4 задаёт 4601h, 55F0 вызывает ioctl для var=sp+50h. 16 записей слов в 5588–55EC включают 32 bpp, yres_virtual=2×yres и нулевые смещения. Ни одна не меняет диапазон var+58h…+7Fh, включая размеры в мм, pixclock и интервалы. После возврата −1 переход на 5A64, при недостаточной виртуальной высоте на 5A38; второй GET не безусловен.

**FV2.** В ядре (VA, база C0408000) ветвь 4601h с C058FFD4 вызывает __copy_from_user и fb_set_var на C059003C. В показанных участках fb0_check_var и fb1_check_var прямые записи через r4 затрагивают геометрию, формат и другие поля до +50h включительно, но не +64h. Например, fb1_check_var C059DDA4–DDA8 способен изменить xres и yres, поэтому неизменность pixclock сама по себе не сохраняет знаменатель [FR2](android-refresh-rate.md).

**FV3.** На пути применения C058FDB4–FDD4 сохраняются прежние 160 байт F+20h на стеке и копируется новая структура. При наличии callback из таблицы +18h и его ненулевом результате C058FE08 восстанавливает прежние 160 байт. Это восстановление структуры, не гарантия отката аппаратных регистров. Не доказаны фактическое выполнение callback, отсутствие побочных записей в других функциях и содержимое второго GET. 0,022 Гц остаётся условным расчётом. ID локальные.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
md=c.Cs(c.CS_ARCH_ARM,0)
for x,y in [(0xc059da70,0xc059de54),(0xc059e294,0xc059e41c),(0xc058fdb4,0xc058fe0c)]:
 for i in md.disasm(b[x-v:y-v],x):
  if x==0xc058fdb4 or (i.mnemonic.startswith(('str','stm')) and '[sp' not in i.op_str):print(hex(i.address),i.mnemonic,i.op_str)
import capstone as c,struct,hashlib
b=open('scratch/oem-full-20261220/gralloc.rk29board.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445'
off=[]
for i in md.disasm(b[0x5588:0x5614],0x5588):
 print(hex(i.address),i.mnemonic,i.op_str)
 if i.mnemonic=='str':off.append(int(i.op_str.split('#')[1][:-1],16)-0x50)
assert len(off)==16 and not set(off).intersection(range(0x58,0x80,4))
print(sorted(map(hex,off)))
PY
~~~

~~~text
0xc059dca8 strne r3, [r4, #0x18]
0xc059dcc4 str sl, [r4, #8]
0xc059dcd0 str r2, [r4]
0xc059dcd4 str r3, [r4, #0x10]
0xc059dcf4 str sl, [r4, #8]
0xc059dd00 str r2, [r4]
0xc059dd04 str r3, [r4, #0x10]
0xc059dd48 stm r4, {r0, r1, sl, ip}
0xc059dd4c str r2, [r4, #0x10]
0xc059dd50 str r3, [r4, #0x14]
0xc059dd98 str sl, [r4, #8]
0xc059dda0 str lr, [r4, #0xc]
0xc059dda4 str ip, [r4]
0xc059dda8 str r0, [r4, #4]
0xc059ddac str r1, [r4, #0x10]
0xc059ddb0 str r2, [r4, #0x14]
0xc059ddd4 str sl, [r4, #8]
0xc059dddc str r1, [r4]
0xc059dde0 str r2, [r4, #0x10]
0xc059dde8 str r3, [r4, #0x50]
0xc059e3c8 strne r3, [r4, #0x18]
0xc059e3dc strne r3, [r4, #0x18]
0xc059e408 str r1, [r4, #8]
0xc059e40c str r2, [r4]
0xc059e410 str r3, [r4, #0x10]
0xc058fdb4 add r7, r4, #0x20
0xc058fdb8 mov r2, #0xa0
0xc058fdbc mov r1, r7
0xc058fdc0 mov r0, sp
0xc058fdc4 bl #0xc057a2e0
0xc058fdc8 mov r0, r7
0xc058fdcc mov r1, sb
0xc058fdd0 mov r2, #0xa0
0xc058fdd4 bl #0xc057a2e0
0xc058fdd8 ldr r3, [r4, #0x21c]
0xc058fddc mov r8, sp
0xc058fde0 ldr r3, [r3, #0x18]
0xc058fde4 cmp r3, #0
0xc058fde8 beq #0xc058fe1c
0xc058fdec mov r0, r4
0xc058fdf0 blx r3
0xc058fdf4 subs r5, r0, #0
0xc058fdf8 beq #0xc058fe1c
0xc058fdfc mov r1, sp
0xc058fe00 mov r0, r7
0xc058fe04 mov r2, #0xa0
0xc058fe08 bl #0xc057a2e0
0x5588 ldr ip, [sp, #0x54]
0x558c mov r0, #0
0x5590 mov r2, #8
0x5594 str r0, [sp, #0xdc]
0x5598 str r0, [sp, #0xe0]
0x559c mov r1, #0x18
0x55a0 str r0, [sp, #0xe4]
0x55a4 mov r3, #0x20
0x55a8 str r0, [sp, #0x60]
0x55ac mov lr, #0x10
0x55b0 str r0, [sp, #0x64]
0x55b4 str r0, [sp, #0xa4]
0x55b8 str r0, [sp, #0x70]
0x55bc str r2, [sp, #0x74]
0x55c0 str r2, [sp, #0x7c]
0x55c4 str r2, [sp, #0x80]
0x55c8 str r2, [sp, #0x8c]
0x55cc add r2, sp, #0x50
0x55d0 str r1, [sp, #0x94]
0x55d4 movw r1, #0x4601
0x55d8 str r0, [sp, #0x98]
0x55dc mov r0, r7
0x55e0 str r3, [sp, #0x68]
0x55e4 lsl r3, ip, #1
0x55e8 str lr, [sp, #0x88]
0x55ec str r3, [sp, #0x5c]
0x55f0 bl #0x1b5c
0x55f4 cmn r0, #1
0x55f8 movne fp, #1
0x55fc beq #0x5a64
0x5600 ldr r2, [sp, #0x54]
0x5604 ldr r0, [sp, #0x5c]
0x5608 lsl ip, r2, #1
0x560c cmp r0, ip
0x5610 blo #0x5a38
['0x10', '0x14', '0x18', '0x20', '0x24', '0x2c', '0x30', '0x38', '0x3c', '0x44', '0x48', '0x54', '0x8c', '0x90', '0x94', '0xc']
~~~
