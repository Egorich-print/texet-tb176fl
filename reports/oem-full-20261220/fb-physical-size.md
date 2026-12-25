# Физические размеры в параметрах framebuffer

**FM1.** Обнуление из [FP2](fb-screen-profile.md) касается поля ширины в миллиметрах по ABI Linux fb_var_screeninfo. S=ctx+2B4h. В rk29fb_probe C04164FC–651C для F=[ctx+4] и C04167DC–67FC для F=[ctx] полуслова ctx+2BC и ctx+2BE (S+8 и S+A) расширяются нулями и пишутся словами в F+7C и F+78 соответственно. Разрешение берётся отдельно: например, C04164B8–64CC для F=[ctx+4] пишет F+20 и F+24. Адреса VA ядра, база C0408000, IMG+67E40. ID локальные.

**FM2.** do_fb_ioctl C058FED4, запрос FBIOGET_VSCREENINFO (4600h): C058FF08–FF10 → C058FF78. На успешном пути берётся 160 байт от F+20h. Поэтому F+78 и F+7C соответствуют смещениям 58h (height) и 5Ch (width) в возвращаемой структуре, а не yres и xres. Это стандартный интерфейс framebuffer, не EBC 7003h.

**FM3.** Модель двух перекрывающихся LE32 записей с последующим переносом полей даёт xres=800, yres=600, width=0, height=152. Это не физический замер и не захваченный ответ ядра. Не проверены последующие изменения полей до чтения, использование именно этого ioctl в Android и пересчёт DPI. Из нуля в width не следует нулевая ширина кадра или причина полос.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
for x,y in [(0xc04164fc,0xc0416520),(0xc04167dc,0xc0416800),(0xc058ff08,0xc058ff14),(0xc058ff78,0xc058ffd4)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
S=bytearray(16);struct.pack_into('<4H',S,4,800,600,202,152)
for off,n in [(4,800),(6,600)]:struct.pack_into('<I',S,off,n)
F=bytearray(0xc0)
for src,dst in [(4,32),(6,36),(8,124),(10,120)]:struct.pack_into('<I',F,dst,struct.unpack_from('<H',S,src)[0])
V=F[32:];print(len(V),[struct.unpack_from('<I',V,j)[0] for j in (0,4,92,88)])
PY
~~~

~~~text
0xc04164fc mov r3, #0x2bc
0xc0416500 ldm r2, {r0, r1, r2}
0xc0416504 ldrh ip, [r4, r3]
0xc0416508 ldr r3, [r4, #4]
0xc041650c str ip, [r3, #0x7c]
0xc0416510 movw r3, #0x2be
0xc0416514 ldrh ip, [r4, r3]
0xc0416518 ldr r3, [r4, #4]
0xc041651c str ip, [r3, #0x78]
0xc04167dc mov r1, #0x2bc
0xc04167e0 ldr lr, [r4]
0xc04167e4 ldrh r7, [r4, r1]
0xc04167e8 ldm r2, {r0, r1, r2}
0xc04167ec str r7, [lr, #0x7c]
0xc04167f0 movw lr, #0x2be
0xc04167f4 ldrh r7, [r4, lr]
0xc04167f8 ldr lr, [r4]
0xc04167fc str r7, [lr, #0x78]
0xc058ff08 cmp r1, #0x4600
0xc058ff0c bne #0xc059045c
0xc058ff10 b #0xc058ff78
0xc058ff78 bl lock_fb_info
0xc058ff7c cmp r0, #0
0xc058ff80 beq #0xc05904a0
0xc058ff84 add r5, sp, #4
0xc058ff88 add r1, r4, #0x20
0xc058ff8c mov r2, #0xa0
0xc058ff90 mov r0, r5
0xc058ff94 bl memcpy
0xc058ff98 add r0, r4, #8
0xc058ff9c bl mutex_unlock
0xc058ffa0 mov r2, sp
0xc058ffa4 bic r3, r2, #0x1fc0
0xc058ffa8 bic r3, r3, #0x3f
0xc058ffac ldr r3, [r3, #8]
0xc058ffb0 adds r2, r6, #0xa0
0xc058ffb4 sbcslo r2, r2, r3
0xc058ffb8 movlo r3, #0
0xc058ffbc cmp r3, #0
0xc058ffc0 moveq r0, r6
0xc058ffc4 moveq r1, r5
0xc058ffc8 moveq r2, #0xa0
0xc058ffcc bne #0xc05904a8
0xc058ffd0 b #0xc0590338
160 [800, 600, 0, 152]
~~~
