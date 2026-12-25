# FB1: размер и адреса для формата 2

**PF1.** В [запросе pretest](pretest-fb1-window.md) 16 bpp не определяют расход памяти. В fb1_set_par C059EBFC–EC28 младшая тетрада var+50h равна 2, LE32[C059EC38] → C059ECB8. Для виртуальной ширины W и высоты H поле F+ECh получает W, приватный код +5Ch равен 3. C059ED38–ED40 задаёт F+D4h = W×H + 2×floor(W×H/4). Для 640×480 это 307200 + 153600 = **460800 байт**, в отличие от 614400 для упакованных 16 бит. VA ядра, база C0408000, ID локальные.

**PF2.** Для смещений x,y источника P=[F+240h], P+44h получает W×y+x, P+48h — W×floor(y/2)+x. fb1_pan_display C059FEA8 вызывает C059FE1C с F. В область по указателю [ctx+3Ch] на +2Ch и +30h идут соответственно [F+D0h]+[P+44h] и [F+F0h]+[P+48h]. Для [допустимой геометрии](fb1-window-validation.md) 640×480 без обрезки обе прибавки нулевые.

**PF3.** Шаг 640, второй адрес pretest на 307200 байт дальше и половинная вертикальная адресация согласуются с двухплоскостным YUV 4:2:0. Порядок компонент не установлен. В показанном пути базами служат поля F+D0h/F+F0h, а не напрямую var+98h/+9Ch (F+B8h/+BCh). Перенос значений между ними не доказан. Размер расчётный, не измерение выделенной памяти или подтверждение вывода.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
assert u(0xc059ec38)==0xc059ecb8 and sy[u(0xc0903a58)]=='fb1_pan_display'
for x,y in [(0xc059ebd4,0xc059ebec),(0xc059ecb8,0xc059ecdc),(0xc059ecfc,0xc059ed04),(0xc059ed20,0xc059ed48),(0xc059fe2c,0xc059fe68),(0xc059fea8,0xc059feb8)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):print(hex(i.address),i.mnemonic,i.op_str)
n=640*480;assert n==0x4b000
print(n,2*(n>>2),n+2*(n>>2),2*n)
PY
~~~

~~~text
0xc059ebd4 add r1, r4, #0x28
0xc059ebd8 ldm r1, {r1, r3, fp}
0xc059ebdc ldr r2, [r4, #0x34]
0xc059ebe0 ldr r6, [r4, #0x70]
0xc059ebe4 ldr r8, [r4, #0x3c]
0xc059ebe8 ldr ip, [r0, #0x33c]
0xc059ecb8 lsr r0, r2, #1
0xc059ecbc str r1, [r4, #0xec]
0xc059ecc0 mul lr, r1, r3
0xc059ecc4 mov ip, #3
0xc059ecc8 mla r0, r1, r0, fp
0xc059eccc mla r1, r1, r2, fp
0xc059ecd0 lsr r2, lr, #2
0xc059ecd4 str r0, [r5, #0x48]
0xc059ecd8 b #0xc059ecfc
0xc059ecfc str r1, [r5, #0x44]
0xc059ed00 b #0xc059ed20
0xc059ed20 ldr lr, [r4, #0xec]
0xc059ed24 ubfx r0, r6, #8, #0xc
0xc059ed28 mov r1, sb
0xc059ed2c lsr r6, r6, #0x14
0xc059ed30 mul r0, sl, r0
0xc059ed34 ldr fp, [pc, #0x128]
0xc059ed38 mul r3, lr, r3
0xc059ed3c add r3, r3, r2, lsl #1
0xc059ed40 str r3, [r4, #0xd4]
0xc059ed44 str ip, [r5, #0x5c]
0xc059fe2c ldr r2, [r4, #0x240]
0xc059fe30 ldr ip, [r4, #0xf0]
0xc059fe34 ldr r1, [r4, #0xd0]
0xc059fe38 ldr lr, [r2, #0x44]
0xc059fe3c ldr r2, [r2, #0x48]
0xc059fe40 add r1, lr, r1
0xc059fe44 add r2, r2, ip
0xc059fe48 str r1, [r0, #0x6c]
0xc059fe4c ldr r1, [r0, #0x3c]
0xc059fe50 ldr ip, [r0, #0x6c]
0xc059fe54 str ip, [r1, #0x2c]
0xc059fe58 str r2, [r0, #0x70]
0xc059fe5c ldr r2, [r0, #0x3c]
0xc059fe60 ldr r1, [r0, #0x70]
0xc059fe64 str r1, [r2, #0x30]
0xc059fea8 push {r4, lr}
0xc059feac ldr r4, [r1, #0x240]
0xc059feb0 mov r0, r1
0xc059feb4 bl #0xc059fe1c
307200 153600 460800 614400
~~~
