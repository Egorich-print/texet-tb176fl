# SurfaceFlinger: логическая плотность в DisplayHardware::init

**SD1.** В заводском libsurfaceflinger.so (Thumb, VA ELF, локальные ID) 1D668 вызывает property_get для qemu.sf.lcd_density. Если результат не положителен, на 1D678 проверяется ro.sf.lcd_density. Если и он не положителен, после журнала в буфер sp+60h копируется строка 160 из 295BC. Выбор зависит от длины результата, а не от проверки, что число положительное. Например, непустая строка «0» не равнозначна отсутствию свойства.

**SD2.** Только положительная длина первого свойства ведёт через 1D69C (atoi) к записям одного значения float32 в +20h и +1Ch. Обычная ветвь ro и резервная строка обходят эти записи. Для всех трёх путей 1D6B6–1D6E0 преобразует строку через atoi и умножает на float32(1/160), записывая в +28h. Для 160 это 1,0. В этом расчёте нет деления на размеры framebuffer и нет усреднения xdpi/ydpi.

**SD3.** Результат согласуется с [начальной плотностью Java](android-density.md) при отсутствии обоих свойств. В отличие от [расчёта gralloc](gralloc-dpi.md), источник 160 здесь строка, не константа для восстановления миллиметров. Отсутствие свойств в build.prop не исключает других источников. Передача +28h до поля Java Display.mDensity здесь не проверялась. Код не исполнялся на устройстве.

~~~bash
python3 -B - <<'PY'
import struct,hashlib,capstone as c
b=open('scratch/oem-full-20261220/libsurfaceflinger.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
for x in [0x1bb7c,0x1c22c,0x1c3ac]:
 g=x+8+((u(x+4)&255)<<12)+(u(x+8)&4095);print(hex(x),hex(g),rel[g])
for p,q in [(0x1d93c,0x1d66a),(0x1d940,0x1d67a),(0x1d948,0x1d68c),(0x1d94c,0x1d696)]:print(hex(u(p)+q),z(u(p)+q))
f=lambda x:struct.unpack('<f',struct.pack('<f',x))[0]
k=struct.unpack_from('<f',b,0x1d910)[0];assert k==f(1/160)
print([(n,f(k*n)) for n in (120,160,240)])
for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[0x1d660:0x1d6e4],0x1d660):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0x1bb7c 0x2f904 b'property_get'
0x1c22c 0x2fb30 b'atoi'
0x1c3ac 0x2fbb0 b'strcpy'
0x2955d b'qemu.sf.lcd_density'
0x29571 b'ro.sf.lcd_density'
0x29583 b'ro.sf.lcd_density not defined, using 160 dpi by default.'
0x295bc b'160'
[(120, 0.75), (160, 1.0), (240, 1.5)]
0x1d660 ldr r0, [pc, #0x2d8]
0x1d662 movs r2, #0
0x1d664 add r1, sp, #0x60
0x1d666 add r0, pc
0x1d668 blx #0x1bb7c
0x1d66c cmp r0, #0
0x1d66e bgt #0x1d69a
0x1d670 ldr r0, [pc, #0x2cc]
0x1d672 movs r2, #0
0x1d674 add r1, sp, #0x60
0x1d676 add r0, pc
0x1d678 blx #0x1bb7c
0x1d67c cmp r0, #0
0x1d67e bgt #0x1d6b0
0x1d680 ldr r1, [pc, #0x2c0]
0x1d682 movs r0, #5
0x1d684 ldr r2, [pc, #0x2c0]
0x1d686 add r1, pc
0x1d688 add r2, pc
0x1d68a blx #0x1ba3c
0x1d68e ldr r1, [pc, #0x2bc]
0x1d690 add r0, sp, #0x60
0x1d692 add r1, pc
0x1d694 blx #0x1c3ac
0x1d698 b #0x1d6b0
0x1d69a add r0, sp, #0x60
0x1d69c blx #0x1c22c
0x1d6a0 vmov s14, r0
0x1d6a4 vcvt.f32.s32 s15, s14
0x1d6a8 vstr s15, [r4, #0x20]
0x1d6ac vstr s15, [r4, #0x1c]
0x1d6b0 add r0, sp, #0x60
0x1d6b2 mov.w r8, #0
0x1d6b6 blx #0x1c22c
0x1d6ba vldr s0, [pc, #0x254]
0x1d6be ldr r2, [pc, #0x290]
0x1d6c0 add r3, sp, #0x38
0x1d6c2 add r2, pc
0x1d6c4 adds r2, #0x14
0x1d6c6 vmov s2, r0
0x1d6ca ldm.w r2, {r0, r1}
0x1d6ce movs r2, #0
0x1d6d0 vcvt.f32.s32 s1, s2
0x1d6d4 stm.w r3, {r0, r1}
0x1d6d8 mov r0, r5
0x1d6da ldr r1, [sp, #0x50]
0x1d6dc vmul.f32 s0, s1, s0
0x1d6e0 vstr s0, [r4, #0x28]
~~~
