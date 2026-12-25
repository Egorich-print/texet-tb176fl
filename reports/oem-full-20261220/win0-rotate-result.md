# WIN0: отказ по повороту и возврат fb0_set_par

**WR1.** В win0_set_par C059D6C8 sl=F (fb_info), r4=ctx из dev_get_drvdata. При F+A8h (var.rotate) равном 90, 180 или 270 и ненулевом слове ctx+14h ветвь C059D72C–D744 печатает LCDC not support rotate! (C0878F2A), возвращает −22 через DA5C. Оба условия необходимы. Ветка обходит запись регистров окна в этой функции. Адреса VA ARM, база C0408000, IMG+67E40, ID локальные.

**WR2.** На конкретном вызове C059E264 в [fb0_set_par](fb-set-par.md) результат не проверяется. Следом r0=0, [r6+298h]=1, возврат. Поэтому этот отказ сам по себе не запускает [восстановление 160 байт](fb-put-var.md) по ненулевому результату set_par. Не означает успех всей операции ioctl и не обобщается на иные вызовы.

**WR3.** Проверен диапазон C059D6C8…C059DA60 включительно (231 инструкция). В обычном пути записи идут в стек, ctx и область по указателю из ctx+3Ch. Например, D850 → D87C использует эту базу для +2Ch, DA4C → DA58 для +A0h. Прямой записи в F+84h (pixclock) не выявлено. Это не доказательство неизменности параметров при повторном GET. Свойство Android ro.sf.hwrotation=270 не устанавливает значение F+A8h. Исполнение отказа на книге не подтверждено.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
md=c.Cs(c.CS_ARCH_ARM,0)
q=lit(0xc059d738);print(hex(q),b[q-v:q-v+120].split(bytes(1))[0])
for x,y in [(0xc059de54,0xc059de78),(0xc059e244,0xc059e278),(0xc059d6c8,0xc059da64)]:
 ins=list(md.disasm(b[x-v:y-v],x));assert len(ins)*4==y-x
 for i in ins:
  t=i.op_str
  if x==0xc059d6c8 and 0xc059d748<=i.address<0xc059da48 and not (i.mnemonic.startswith('str') or '[sl,' in t or '#0x3c]' in t or i.mnemonic=='bl'):continue
  print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
0xc0878f2a b'LCDC not support rotate!\n'
0xc059de54 push {r3, r4, r5, r6, r7, r8, sb, sl, fp, lr}
0xc059de58 mov r4, r0
0xc059de5c ldr r0, [r0, #0x220]
0xc059de60 bl dev_get_drvdata
0xc059de64 ldr r5, [r4, #0x240]
0xc059de68 ldrh r1, [r4, #0x28]
0xc059de6c ldrh r7, [r4, #0x30]
0xc059de70 ldrh r3, [r4, #0x34]
0xc059de74 ldr r2, [r0, #0x248]
0xc059e244 str r7, [r5, #0x44]
0xc059e248 str r3, [r5, #0x50]
0xc059e24c mov r0, r4
0xc059e250 str r3, [r5, #0x4c]
0xc059e254 ldrh r3, [r8, #4]
0xc059e258 str r3, [r5, #0x54]
0xc059e25c ldrh r3, [r8, #6]
0xc059e260 str r3, [r5, #0x58]
0xc059e264 bl win0_set_par
0xc059e268 mov r3, #1
0xc059e26c mov r0, #0
0xc059e270 str r3, [r6, #0x298]
0xc059e274 pop {r3, r4, r5, r6, r7, r8, sb, sl, fp, pc}
0xc059d6c8 push {r4, r5, r6, r7, r8, sb, sl, fp, lr}
0xc059d6cc mov sl, r0
0xc059d6d0 sub sp, sp, #0x24
0xc059d6d4 ldr r0, [r0, #0x220]
0xc059d6d8 bl dev_get_drvdata
0xc059d6dc ldr r3, [sl, #0xa8]
0xc059d6e0 movw r2, #0x10e
0xc059d6e4 ldr r5, [sl, #0x240]
0xc059d6e8 ldr r7, [sl, #0x20]
0xc059d6ec cmp r3, r2
0xc059d6f0 cmpne r3, #0x5a
0xc059d6f4 ldr sb, [sl, #0x24]
0xc059d6f8 ldr r8, [r0, #0x33c]
0xc059d6fc mov r4, r0
0xc059d700 ldr r0, [sl, #0x28]
0xc059d704 str r0, [sp, #0x18]
0xc059d708 ldr r2, [sl, #0x2c]
0xc059d70c str r2, [sp, #4]
0xc059d710 ldr lr, [r5, #0x4c]
0xc059d714 str lr, [sp, #0x14]
0xc059d718 ldr r0, [r5, #0x50]
0xc059d71c str r0, [sp, #0x10]
0xc059d720 beq #0xc059d72c
0xc059d724 cmp r3, #0xb4
0xc059d728 bne #0xc059d748
0xc059d72c ldr r3, [r4, #0x14]
0xc059d730 cmp r3, #0
0xc059d734 beq #0xc059d748
0xc059d738 ldr r0, [pc, #0x324]
0xc059d73c bl printk
0xc059d740 mvn r0, #0x15
0xc059d744 b #0xc059da5c
0xc059d75c ldr r3, [sl, #0xf0]
0xc059d760 ldr ip, [sl, #0xd0]
0xc059d768 str r3, [sp, #8]
0xc059d770 str ip, [sp, #0xc]
0xc059d774 bl __udivsi3
0xc059d778 str r0, [sp]
0xc059d788 bl __udivsi3
0xc059d7d4 bl __udivsi3
0xc059d7f0 bl __udivsi3
0xc059d804 bl __udivsi3
0xc059d820 str r2, [sp, #0x1c]
0xc059d844 str r2, [sp, #4]
0xc059d850 ldr r8, [r4, #0x3c]
0xc059d860 str r2, [r4, #0x6c]
0xc059d87c str r2, [r8, #0x2c]
0xc059d8a8 str lr, [r4, #0x70]
0xc059d8b4 ldr lr, [r4, #0x3c]
0xc059d8b8 str r7, [lr, #0x30]
0xc059d8c0 ldr r0, [r4, #0x3c]
0xc059d8c8 str r2, [r4, #0x40]
0xc059d8dc str r7, [r4, #0x40]
0xc059d8e4 str r2, [r0]
0xc059d8ec str r3, [r4, #0x68]
0xc059d8f8 ldr r0, [r4, #0x3c]
0xc059d900 str r2, [r4, #0x68]
0xc059d908 str r2, [r0, #0x28]
0xc059d910 str r3, [r4, #0x74]
0xc059d918 ldr r2, [r4, #0x3c]
0xc059d920 str sb, [r4, #0x74]
0xc059d928 str r0, [r2, #0x34]
0xc059d930 ldr r2, [r4, #0x3c]
0xc059d938 str fp, [r4, #0x78]
0xc059d948 str r1, [r4, #0x78]
0xc059d950 str r1, [r2, #0x38]
0xc059d958 ldr r1, [r4, #0x3c]
0xc059d960 str r8, [r4, #0x7c]
0xc059d970 str r2, [r4, #0x7c]
0xc059d978 str r2, [r1, #0x3c]
0xc059d980 str r3, [r4, #0xc8]
0xc059d988 ldr r1, [r4, #0x3c]
0xc059d990 str sl, [r4, #0xc8]
0xc059d998 str r2, [r1, #0x88]
0xc059d9a0 str r3, [r4, #0xcc]
0xc059d9a8 ldr r3, [r4, #0x3c]
0xc059d9b0 str r6, [r4, #0xcc]
0xc059d9b8 str r2, [r3, #0x8c]
0xc059d9d0 ldr r2, [r4, #0x3c]
0xc059d9e4 ldr r2, [r4, #0x3c]
0xc059d9f0 str r3, [r4, #0x44]
0xc059da04 ldr r2, [r4, #0x3c]
0xc059da18 str r3, [r4, #0x44]
0xc059da30 str r3, [r4, #0x44]
0xc059da38 str r3, [r4, #0x44]
0xc059da44 str r3, [r2, #4]
0xc059da48 mov r2, #1
0xc059da4c ldr r3, [r4, #0x3c]
0xc059da50 str r2, [r4, #0xe0]
0xc059da54 ldr r2, [r4, #0xe0]
0xc059da58 str r2, [r3, #0xa0]
0xc059da5c add sp, sp, #0x24
0xc059da60 pop {r4, r5, r6, r7, r8, sb, sl, fp, pc}
~~~
