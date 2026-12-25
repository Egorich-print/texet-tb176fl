# Display.init: передача плотности через JNI

**JD1.** В libandroid_runtime.so (ELF VA, Thumb, локальные ID) register_android_view_Display 55930 регистрирует 8 методов из 955D0. nativeClassInit 5565C получает ID полей. Строка таблицы 955E8 связывает init с 558B5 (код 558B4). В 558C4 вызывается SurfaceComposerClient::getDisplayInfo с номером дисплея и указателем sp+4. PLT 309C8 → GOT 91BD4.

**JD2.** При результате ≥0 (558CA) четыре вызова обёртки SetFloatField 558A8 (JNI +1BC) переносят значения без пересчёта:

| DisplayInfo | Стек | Поле Java | Вызов |
|---|---|---|---|
| +2C | +30 | mRefreshRate | 558FA |
| +30 | +34 | mDensity | 55906 |
| +34 | +38 | mDpiX | 55912 |
| +38 | +3C | mDpiY | 5591E |

Смещения hex. [Display.getMetrics](android-density.md) использует эти поля раздельно. При mDensity=1,0 получается densityDpi=160 даже при другом mDpiY. Передача от [SurfaceFlinger](surface-density.md) до заполнения самой структуры клиентом здесь не прослежена.

**JD3.** Отрицательный возврат: 558CC–558E0 загружает java/lang/IllegalArgumentException, вызывает обёртку ThrowNew (47AEC, JNI +38) с нулевым указателем сообщения и переходит к выходу. Запись перечисленных полей пропускается, резервные 160 DPI в этой ветви не назначаются. Не наблюдение ошибки на книге.

~~~bash
python3 -B - <<'PY'
import struct,hashlib,capstone as c
b=open('scratch/oem-full-20261220/libandroid_runtime.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='e62ccec1637a22d2435fb0b6c4a3eb06fc53bca59c0877f83c82073b808ae426'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
x=0x309c8;print(rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)])
print(z(u(0x55928)+0x558d4))
assert u(0x556d4)+0x55676==u(0x5592c)+0x558ee
for j in range(4):print(hex(0x2c+j*4),z(u(0x556e0+j*4)+0x55692+j*16))
for x,y in [(0x55688,0x556ca),(0x558a8,0x55926),(0x47aec,0x47af6)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[x:y],x):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
b'_ZN7android21SurfaceComposerClient14getDisplayInfoEiPNS_11DisplayInfoE'
b'java/lang/IllegalArgumentException'
0x2c b'mRefreshRate'
0x30 b'mDensity'
0x34 b'mDpiX'
0x38 b'mDpiY'
0x55688 ldr r2, [pc, #0x54]
0x5568a mov r1, r6
0x5568c mov r3, r5
0x5568e add r2, pc
0x55690 str r0, [r4, #4]
0x55692 mov r0, r7
0x55694 bl #0x47b82
0x55698 ldr r2, [pc, #0x48]
0x5569a mov r1, r6
0x5569c mov r3, r5
0x5569e add r2, pc
0x556a0 str r0, [r4, #8]
0x556a2 mov r0, r7
0x556a4 bl #0x47b82
0x556a8 ldr r2, [pc, #0x3c]
0x556aa mov r1, r6
0x556ac mov r3, r5
0x556ae add r2, pc
0x556b0 str r0, [r4, #0xc]
0x556b2 mov r0, r7
0x556b4 bl #0x47b82
0x556b8 ldr r2, [pc, #0x30]
0x556ba mov r1, r6
0x556bc mov r3, r5
0x556be add r2, pc
0x556c0 str r0, [r4, #0x10]
0x556c2 mov r0, r7
0x556c4 bl #0x47b82
0x556c8 str r0, [r4, #0x14]
0x558a8 push {r4, lr}
0x558aa ldr r4, [r0]
0x558ac ldr.w r4, [r4, #0x1bc]
0x558b0 blx r4
0x558b2 pop {r4, pc}
0x558b4 push {r4, r5, r6, lr}
0x558b6 sub sp, #0x40
0x558b8 mov r5, r0
0x558ba mov r6, r1
0x558bc mov r0, r2
0x558be add r1, sp, #4
0x558c0 movs r3, #0x20
0x558c2 str r3, [sp, #0xc]
0x558c4 blx #0x309c8
0x558c8 cmp r0, #0
0x558ca bge #0x558e2
0x558cc ldr r1, [pc, #0x58]
0x558ce mov r0, r5
0x558d0 add r1, pc
0x558d2 bl #0x4618c
0x558d6 movs r2, #0
0x558d8 mov r1, r0
0x558da mov r0, r5
0x558dc bl #0x47aec
0x558e0 b #0x55922
0x558e2 ldr r4, [pc, #0x48]
0x558e4 mov r0, r5
0x558e6 mov r1, r6
0x558e8 ldr r3, [sp, #0x10]
0x558ea add r4, pc
0x558ec ldr r2, [r4, #4]
0x558ee bl #0x47dc0
0x558f2 mov r0, r5
0x558f4 mov r1, r6
0x558f6 ldr r2, [r4, #8]
0x558f8 ldr r3, [sp, #0x30]
0x558fa bl #0x558a8
0x558fe mov r0, r5
0x55900 mov r1, r6
0x55902 ldr r2, [r4, #0xc]
0x55904 ldr r3, [sp, #0x34]
0x55906 bl #0x558a8
0x5590a mov r0, r5
0x5590c mov r1, r6
0x5590e ldr r2, [r4, #0x10]
0x55910 ldr r3, [sp, #0x38]
0x55912 bl #0x558a8
0x55916 mov r0, r5
0x55918 mov r1, r6
0x5591a ldr r2, [r4, #0x14]
0x5591c ldr r3, [sp, #0x3c]
0x5591e bl #0x558a8
0x55922 add sp, #0x40
0x55924 pop {r4, r5, r6, pc}
0x47aec push {r3, lr}
0x47aee ldr r3, [r0]
0x47af0 ldr r3, [r3, #0x38]
0x47af2 blx r3
0x47af4 pop {r3, pc}
~~~
