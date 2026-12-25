# WIN0: откуда берётся условие отказа по повороту

**WO1.** В [таблице FB1](fb-set-par.md) C0903A30 поля +4/+8 указывают на fb1_open и fb1_release. При создании контекста rk29fb_probe обнуляет 340h байт (C04162C8). В fb1_open C05A02F8 записывает 1 в ctx+14h **до** проверки первого слова приватной области FB1. При ненулевом слове C05A0318 возвращает −13 без локального сброса ctx+14h. Если слово нулевое, записывает туда 1 и вызывает fb0_set_par, fb0_pan_display, win0_blank(4,…). Это флаг, не доказанный счётчик открытий. VA ARM, база C0408000, IMG+67E40. ID локальные.

**WO2.** При закрытии C05A01AC проверяет ctx+298h: ненулевое значение обходит участок ожидания. В общей части C05A0260 очищает ctx+14h до вызовов fb0_set_par и fb0_pan_display. Поэтому при неизменных прочих условиях [проверка WIN0](win0-rotate-result.md) может различать открытие и закрытие FB1. Вызов win0_set_par из fb0_set_par при этом не безусловен.

**WO3.** Оба вызова framebuffer_alloc запрашивают 84h дополнительных байт; при этом выделяется 250h+84h с флагами 80D0h. В __kmalloc C04B4518–4520 применяет маску из C08F91B4. C04B4580 проверяет бит 15 уже после маскирования. Если бит сохранён, при успешном выделении и ненулевом размере объекта вызывается __memzero. Это объясняет условный исходный ноль F+A8h (var.rotate) при выделении, не значение при регистрации или при открытии. Среди [16 записей gralloc](fb-put-var.md) нет var+88h. Для угла 0 даже активный ctx+14h не вызывает отказ по повороту. Ни открытие FB1, ни значение угла на работающей книге этим не установлены.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
print('initial mask',hex(u(lit(0xc04b4518))))
md=c.Cs(c.CS_ARCH_ARM,0)
assert [sy[u(0xc0903a30+j)] for j in (4,8)]==['fb1_open','fb1_release']
for x,y in [(0xc04162c0,0xc04162cc),(0xc0416400,0xc0416408),(0xc04166dc,0xc04166e8),(0xc059205c,0xc059209c),(0xc04b44d4,0xc04b4524),(0xc04b4580,0xc04b45ac),(0xc05a02d0,0xc05a0360),(0xc05a0194,0xc05a01bc),(0xc05a0248,0xc05a0284)]:
 for i in md.disasm(b[x-v:y-v],x):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
initial mask 0x3fff2f
0xc04162c0 mov r1, #0x340
0xc04162c4 add r6, r4, #0x2b4
0xc04162c8 bl __memzero
0xc0416400 mov r0, #0x84
0xc0416404 bl framebuffer_alloc
0xc04166dc mov r0, #0x84
0xc04166e0 mov r1, r8
0xc04166e4 bl framebuffer_alloc
0xc059205c cmp r0, #0
0xc0592060 push {r4, r5, r6, lr}
0xc0592064 moveq r5, #0x24c
0xc0592068 movne r5, #0x250
0xc059206c mov r4, r0
0xc0592070 mov r6, r1
0xc0592074 add r0, r5, r0
0xc0592078 movw r1, #0x80d0
0xc059207c bl __kmalloc
0xc0592080 cmp r0, #0
0xc0592084 popeq {r4, r5, r6, pc}
0xc0592088 cmp r4, #0
0xc059208c str r6, [r0, #0x220]
0xc0592090 addne r5, r0, r5
0xc0592094 strne r5, [r0, #0x240]
0xc0592098 pop {r4, r5, r6, pc}
0xc04b44d4 cmp r0, #0
0xc04b44d8 push {r4, r5, r6, r7, r8, lr}
0xc04b44dc ldrne r3, [pc, #0xd0]
0xc04b44e0 moveq r4, #0x10
0xc04b44e4 bne #0xc04b44f0
0xc04b44e8 b #0xc04b4510
0xc04b44ec add r3, r3, #0xc
0xc04b44f0 ldr r2, [r3]
0xc04b44f4 cmp r0, r2
0xc04b44f8 bhi #0xc04b44ec
0xc04b44fc tst r1, #1
0xc04b4500 ldrne r4, [r3, #8]
0xc04b4504 ldreq r4, [r3, #4]
0xc04b4508 cmp r4, #0x10
0xc04b450c bhi #0xc04b4518
0xc04b4510 mov r5, r4
0xc04b4514 b #0xc04b45ac
0xc04b4518 ldr r3, [pc, #0x98]
0xc04b451c ldr r7, [r3]
0xc04b4520 and r7, r1, r7
0xc04b4580 ubfx r7, r7, #0xf, #1
0xc04b4584 cmp r5, #0
0xc04b4588 moveq r7, #0
0xc04b458c andne r7, r7, #1
0xc04b4590 cmp r7, #0
0xc04b4594 beq #0xc04b45ac
0xc04b4598 ldr r1, [r4, #0x10]
0xc04b459c cmp r1, #0
0xc04b45a0 beq #0xc04b45ac
0xc04b45a4 mov r0, r5
0xc04b45a8 bl __memzero
0xc05a02d0 push {r4, r5, r6, lr}
0xc05a02d4 mov r6, r0
0xc05a02d8 ldr r0, [r0, #0x220]
0xc05a02dc bl dev_get_drvdata
0xc05a02e0 ldr r3, [r6, #0x240]
0xc05a02e4 mov r1, #0
0xc05a02e8 mov r2, #1
0xc05a02ec strb r1, [r3, #0x81]
0xc05a02f0 strb r1, [r3, #0x80]
0xc05a02f4 ldr r1, [pc, #0x64]
0xc05a02f8 str r2, [r0, #0x14]
0xc05a02fc mov r5, r0
0xc05a0300 str r2, [r1, #0x44c]
0xc05a0304 ldr r4, [r3]
0xc05a0308 cmp r4, #0
0xc05a030c beq #0xc05a0320
0xc05a0310 ldr r0, [pc, #0x4c]
0xc05a0314 bl printk
0xc05a0318 mvn r0, #0xc
0xc05a031c pop {r4, r5, r6, pc}
0xc05a0320 str r2, [r3]
0xc05a0324 ldr r0, [r0, #4]
0xc05a0328 bl fb0_set_par
0xc05a032c ldr r0, [r5, #4]
0xc05a0330 mov r1, r0
0xc05a0334 add r0, r0, #0x20
0xc05a0338 bl fb0_pan_display
0xc05a033c mov r1, r6
0xc05a0340 mov r0, #4
0xc05a0344 bl win0_blank
0xc05a0348 ldr r2, [r5, #0x33c]
0xc05a034c mov r1, #3
0xc05a0350 ldr r0, [pc, #0x10]
0xc05a0354 bl blocking_notifier_call_chain
0xc05a0358 mov r0, r4
0xc05a035c pop {r4, r5, r6, pc}
0xc05a0194 push {r4, r5, r6, r7, r8, sb, sl, fp, lr}
0xc05a0198 mov r4, r0
0xc05a019c sub sp, sp, #0x1c
0xc05a01a0 ldr r0, [r0, #0x220]
0xc05a01a4 bl dev_get_drvdata
0xc05a01a8 ldr r6, [r4, #0x240]
0xc05a01ac ldr r1, [r0, #0x298]
0xc05a01b0 mov r5, r0
0xc05a01b4 cmp r1, #0
0xc05a01b8 bne #0xc05a0248
0xc05a0248 ldr r3, [r6]
0xc05a024c cmp r3, #0
0xc05a0250 beq #0xc05a02b8
0xc05a0254 mov r7, #0
0xc05a0258 sub r3, r3, #1
0xc05a025c str r3, [r6]
0xc05a0260 str r7, [r5, #0x14]
0xc05a0264 strb r7, [r6, #0x81]
0xc05a0268 strb r7, [r6, #0x80]
0xc05a026c ldr r0, [r5, #4]
0xc05a0270 bl fb0_set_par
0xc05a0274 ldr r0, [r5, #4]
0xc05a0278 mov r1, r0
0xc05a027c add r0, r0, #0x20
0xc05a0280 bl fb0_pan_display
~~~
