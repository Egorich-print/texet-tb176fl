# Инициализация general_pll на плате TB-176FL

**GP1 — аргумент платы.** В machine_rk29_mapio сразу после rk29_sram_init и перед rk29_iomux_init стоит прямой вызов rk29_clock_init2(288000000, 300000000, 0) на C040E420. Это не обёртка rk29_clock_init C040D810, подставляющая 297000000 и 1 во второй и третий аргументы. Здесь и далее VA ARM, K = VA − C0408000, IMG = K + 67E40. ID локальные.

**GP2 — адресат.** C040D0B0 сохраняет первый аргумент в sl. При совпадении с 288000000 на C040D3E4 переход сразу к D424, минуя резервную загрузку тех же 288 МГц на D420. C040D438–D444 передаёт r0=C08E8748+154h=C08E889C (general_pll), r1=sl в clk_set_rate_nolock. Код далее читает поле частоты объекта +20h, не проверяет возврат вызова. Если значение в кэше уже совпадает, [общая процедура](ebc-clock-divider.md) может пропустить программирование.

**GP3 — ожидание готовности.** При вызове обработчика +30h для 288 МГц C043CE94 выбирает BA hex. C043CEA8–CEE8 очищает CRU+10h[3:2], записывает в CRU+0Ch старое слово OR 8000h, затем 80BAh и BAh с барьерами и задержками. После delay_300us вызывается pll_wait_lock(0). Проверяется бит 25 VA FED080BC до 2 400 000 чтений (не микросекунд). Исчерпание ведёт в printk. После возврата из ожидания C043CEF4–CF0C без проверки результата выставляет поле режима [3:2]=1 и возвращает 0. Поэтому программный успех не гарантирует захват PLL. Нет данных, что тайм-аут действительно случился.

**Следствие.** 288 МГц подтверждены как задание платы независимо от архивной строки research/boot/live/factory-boot-20261109.txt:31. Если этот источник сохранился и выбран в EBC, [запрос 80 МГц](ebc-clock-request.md) даёт расчётные 72 МГц. Состояние при probe и выходной сигнал не измерены.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
g=lit(0xc040d438)+0x154
assert g==0xc08e889c and sy[u(g+48)]=='general_pll_clk_set_rate'
assert lit(0xc040e41c)==lit(0xc040d3dc)==lit(0xc043ce34)==288000000
assert lit(0xc040e418)==300000000 and lit(0xc043cc2c)==2400000
print(hex(g),hex(lit(0xc043cc30)-0xf43),b[lit(0xc043cc4c)-v:][:80].split(bytes(1))[0])
for x,y in [(0xc040e414,0xc040e424),(0xc040d3dc,0xc040d3e8),(0xc040d438,0xc040d454),(0xc043ce34,0xc043ce44),(0xc043ce94,0xc043ce9c),(0xc043cee0,0xc043cf10),(0xc043cc28,0xc043cc58)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
0xc08e889c 0xfed080bc b'<4>clock: %s: wait pll bit 0x%x time out!\n'
0xc040e414 mov r2, #0
0xc040e418 ldr r1, [pc, #0x34]
0xc040e41c ldr r0, [pc, #0x34]
0xc040e420 bl rk29_clock_init2
0xc040d3dc ldr r3, [pc, #0x394]
0xc040d3e0 cmp sl, r3
0xc040d3e4 beq #0xc040d424
0xc040d438 ldr r4, [pc, #0x2d4]
0xc040d43c mov r1, sl
0xc040d440 add r0, r4, #0x154
0xc040d444 bl clk_set_rate_nolock
0xc040d448 ldr r3, [r4, #0x174]
0xc040d44c ldr r2, [pc, #0x2d0]
0xc040d450 mov r0, #0
0xc043ce34 ldr r3, [pc, #0xd4]
0xc043ce38 push {r4, r5, r6, lr}
0xc043ce3c cmp r1, r3
0xc043ce40 beq #0xc043ce94
0xc043ce94 mov r5, #0xba
0xc043ce98 b #0xc043cea8
0xc043cee0 str r5, [r4, #0xc]
0xc043cee4 dsb sy
0xc043cee8 bl delay_300us
0xc043ceec mov r0, #0
0xc043cef0 bl pll_wait_lock
0xc043cef4 ldr r3, [r4, #0x10]
0xc043cef8 bic r3, r3, #0xc
0xc043cefc orr r3, r3, #4
0xc043cf00 str r3, [r4, #0x10]
0xc043cf04 dsb sy
0xc043cf08 mov r0, #0
0xc043cf0c pop {r4, r5, r6, pc}
0xc043cc28 mov r2, #0x2000000
0xc043cc2c ldr r3, [pc, #0x24]
0xc043cc30 ldr r1, [pc, #0x24]
0xc043cc34 lsl r2, r2, r0
0xc043cc38 ldr r0, [r1, #-0xf43]
0xc043cc3c tst r2, r0
0xc043cc40 bxne lr
0xc043cc44 subs r3, r3, #1
0xc043cc48 bne #0xc043cc38
0xc043cc4c ldr r0, [pc, #0xc]
0xc043cc50 ldr r1, [pc, #0xc]
0xc043cc54 b printk
~~~
