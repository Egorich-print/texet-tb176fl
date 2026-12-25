# SurfaceFlinger → запись дисплея 0 → DisplayInfo

**SR1.** В readyToRun (libsurfaceflinger.so, Thumb, VA ELF) B берётся из поля +11C объекта SurfaceFlinger. 25ACE–25AD4 устанавливает бит 0 первого байта B до заполнения метрик. В 25AE2 memset обнуляет 32 байта R=B+20h. По R+0/+2 записываются два полуслова, по +4 байт формата, по +5 ноль. Нулевой байт здесь не отменяет отдельного свойства ro.sf.hwrotation. ID локальные.

**SR2.** Четыре коротких метода читают слова DisplayHardware (D). Записи совпадают с адресацией [клиента для id=0](client-display-info.md), затем с [JNI](display-jni-density.md). Все смещения hex.

| D | Метод | STR | B | R | DisplayInfo | Java |
|---|---|---|---|---|---|---|
| 24 | 1D334 | 25B1E | 28 | 08 | 2C | mRefreshRate |
| 28 | 1D330 | 25B2A | 2C | 0C | 30 | mDensity |
| 1C | 1D328 | 25B0A | 30 | 10 | 34 | mDpiX |
| 20 | 1D32C | 25B14 | 34 | 14 | 38 | mDpiY |

**SR3.** Копирование завершается до [сигнала готовности](framebuffer-start.md) 25C4A. При отсутствии обоих [свойств плотности](surface-density.md) D+28h получает 1,0. Если клиент читает эту запись без последующих изменений и успешно получает формат, [Display.getMetrics](android-density.md) выдаёт densityDpi=160. Здесь нет усреднения осевых DPI. Совпадение раскладки не проверяет фактическое отображение общей памяти в двух процессах, момент чтения, свойства на устройстве или масштаб конкретного приложения. Бит 0 сам по себе не подтверждает завершение записи.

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
x=0x1bec4;g=x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)
print(hex(g),rel[g]);assert rel[g]==b'memset'
m=c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB)
for a,e in [(0x1d328,0x1d338),(0x25a04,0x25b2e),(0x25c46,0x25c4e)]:
 for i in m.disasm(b[a:e],a):
  if not 0x25a04<=i.address<0x25ac8:print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0x2fa18 b'memset'
0x1d328 ldr r0, [r0, #0x1c]
0x1d32a bx lr
0x1d32c ldr r0, [r0, #0x20]
0x1d32e bx lr
0x1d330 ldr r0, [r0, #0x28]
0x1d332 bx lr
0x1d334 ldr r0, [r0, #0x24]
0x1d336 bx lr
0x25ac8 ldr.w r0, [r4, #0x11c]
0x25acc movs r2, #0x20
0x25ace ldrb r1, [r0]
0x25ad0 orr r8, r1, #1
0x25ad4 strb.w r8, [r0]
0x25ad8 ldr.w r8, [r4, #0x11c]
0x25adc movs r1, #0
0x25ade add.w r0, r8, #0x20
0x25ae2 blx #0x1bec4
0x25ae6 mov r0, r5
0x25ae8 bl #0x2471e
0x25aec strh.w r0, [r8, #0x20]
0x25af0 mov r0, r5
0x25af2 bl #0x24722
0x25af6 movs r5, #0
0x25af8 strb.w sl, [r8, #0x24]
0x25afc strb.w r5, [r8, #0x25]
0x25b00 strh.w r0, [r8, #0x22]
0x25b04 mov r0, sb
0x25b06 bl #0x1d328
0x25b0a str.w r0, [r8, #0x30]
0x25b0e mov r0, sb
0x25b10 bl #0x1d32c
0x25b14 str.w r0, [r8, #0x34]
0x25b18 mov r0, sb
0x25b1a bl #0x1d334
0x25b1e str.w r0, [r8, #0x28]
0x25b22 mov r0, sb
0x25b24 bl #0x1d330
0x25b28 movs r1, #4
0x25b2a str.w r0, [r8, #0x2c]
0x25c46 add.w r0, r4, #0x2c4
0x25c4a bl #0x1dcc4
~~~
