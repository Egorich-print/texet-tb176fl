# fb_set_var: адресаты set_par и две разные базы +84h

**FA1.** В [пути применения](fb-put-var.md) F+21Ch указывает на таблицу операций. В rk29fb_probe C04165D0/6604 устанавливают C09039D8 для F=[ctx+4], а C04168E4/6900 — C0903A30 для F=[ctx]. Поле таблицы +18h даёт соответственно fb0_set_par C059DE54 и fb1_set_par C059EBAC. Сопоставлены также +14h и +28h. Адреса VA ARM, база C0408000, IMG+67E40. ID локальные.

**FA2.** В fb0_set_par C059E034–E038 получает ctx через dev_get_drvdata([F+220h]). C059E03C–E054 вычисляет r8 как слово [F+D0h] плюс слово по смещению +44h от указателя [F+240h]. C059E0AC сохраняет результат в **ctx+84h**, C059E0BC читает его обратно. Это не запись по **F+84h**, где [лежит pixclock](android-refresh-rate.md). Указатель профиля на E078 также читается от ctx+33Ch.

**FA3.** Проверка непосредственных смещений +84h и +64h в линейном дизассемблировании обоих обработчиков не выявила прямой записи pixclock. Она не исключает вычисленных адресов, копирования блоками, побочных эффектов вызываемых функций (включая win0_set_par) и изменений до повторного GET. Поэтому нельзя считать 0,022 Гц установленным значением Android.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
for j,x in enumerate((0xc04165d0,0xc04168e4)):
 t=lit(x);names=[sy[u(t+k)] for k in (20,24,40)]
 assert names==['fb%d_%s'%(j,s) for s in ('check_var','set_par','pan_display')]
 print(hex(t),names,hex(u(t+24)))
md=c.Cs(c.CS_ARCH_ARM,0)
for x,y in [(0xc0416600,0xc0416608),(0xc04168fc,0xc0416904),(0xc059e034,0xc059e0c0)]:
 for i in md.disasm(b[x-v:y-v],x):print(hex(i.address),i.mnemonic,i.op_str)
assert sy[0xc05cde00]=='dev_get_drvdata'
for x,y in [(0xc059de54,0xc059e294),(0xc059ebac,0xc059ee70)]:
 print(sy[x],[(hex(i.address),i.mnemonic,i.op_str) for i in md.disasm(b[x-v:y-v],x) if '#0x84]' in i.op_str or '#0x64]' in i.op_str])
PY
~~~

~~~text
0xc09039d8 ['fb0_check_var', 'fb0_set_par', 'fb0_pan_display'] 0xc059de54
0xc0903a30 ['fb1_check_var', 'fb1_set_par', 'fb1_pan_display'] 0xc059ebac
0xc0416600 ldr r3, [r4, #4]
0xc0416604 str r2, [r3, #0x21c]
0xc04168fc ldr r2, [r4]
0xc0416900 str ip, [r2, #0x21c]
0xc059e034 ldr r0, [r4, #0x220]
0xc059e038 bl #0xc05cde00
0xc059e03c ldr r3, [r4, #0x240]
0xc059e040 ldr r1, [r4, #0xd0]
0xc059e044 ldrh fp, [r4, #0x28]
0xc059e048 ldr r8, [r3, #0x44]
0xc059e04c ldrh r5, [r3, #0x4c]
0xc059e050 ldrh r7, [r3, #0x50]
0xc059e054 add r8, r8, r1
0xc059e058 ldr r2, [r0, #0x40]
0xc059e05c ldr r4, [r0, #0x3c]
0xc059e060 bic r2, r2, #0x400
0xc059e064 bic r2, r2, #4
0xc059e068 str r2, [r0, #0x40]
0xc059e06c ldr ip, [r3, #0x5c]
0xc059e070 ldr r1, [r0, #0x40]
0xc059e074 and ip, ip, #1
0xc059e078 ldr r2, [r0, #0x33c]
0xc059e07c orr r1, r1, #0x400
0xc059e080 orr r1, r1, ip, lsl #2
0xc059e084 str r1, [r0, #0x40]
0xc059e088 ldr sl, [r0, #0x40]
0xc059e08c ldr ip, [pc, #0x1f8]
0xc059e090 ldr r1, [pc, #0x1f8]
0xc059e094 str sl, [r4]
0xc059e098 ldrh sl, [r2, #0x16]
0xc059e09c ldrh sb, [r2, #0x1a]
0xc059e0a0 ldrh r4, [r2, #0x14]
0xc059e0a4 ldrh r2, [r2, #0x10]
0xc059e0a8 add sl, sb, sl
0xc059e0ac str r8, [r0, #0x84]
0xc059e0b0 add r7, r7, sl
0xc059e0b4 ldr r8, [r0, #0x3c]
0xc059e0b8 add r4, r4, r2
0xc059e0bc ldr sl, [r0, #0x84]
fb0_set_par [('0xc059e0ac', 'str', 'r8, [r0, #0x84]'), ('0xc059e0bc', 'ldr', 'sl, [r0, #0x84]')]
fb1_set_par []
~~~
