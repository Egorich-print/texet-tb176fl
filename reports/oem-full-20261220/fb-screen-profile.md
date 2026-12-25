# Профиль framebuffer и два вызова load_screen

**FP1.** В rk29fb_probe C04162C4 профиль S=ctx+2B4h. Вызов set_lcd_info C04162E8 задаёт полуслова S+4,+6,+8,+A = 800,600,202,152 и слова S+0C=65000000, S+24=500000000. C0416308 сохраняет S по ctx+33C. Это источник запроса 500 МГц из [HB2](display-bus-dividers.md), не показание частотомера. Адреса VA ARM, база C0408000, IMG+67E40. ID локальные.

**FP2.** Между этим вызовом и сохранением указателя C0416300 вызывает set_epd_info(0,0,S+4,S+6). Первые два нуля исключают запись параметров EBC и 80 МГц. C05A54E8 и C05A54F4 — STRNE, не STRH. При обычной семантике невыровненной записи LE32 первое слово 800 временно обнуляет высоту, второе 600 восстанавливает её и обнуляет полуслово S+8 (202 → 0). S+A остаётся 152. Перекрытие не касается частот. Это модель сразу после двух записей, не наблюдение состояния при последующем чтении. Назначение поля +8 и влияние на приложения не установлены.

**FP3.** Два прямых безусловных A32 B/BL по выровненным словам ядра: rk29fb_probe C04169D0 с r1=1 и FB_Switch_Screen C05A044C с r1=0. В load_screen C059F22C флаг сохраняется на стеке, C059F240 берёт текущий профиль. При достижении C059F7B0 запрашивается частота из +0C для объекта ctx+1C. Затем нулевой флаг пропускает выбор родителя и настройку ctx+20. Для ненулевого флага используется +24 профиля либо 150 МГц при нуле. Не исключены косвенные вызовы, замена профиля и ранние выходы. Не смешивать с отдельным [запросом dclk_ebook](ebc-clock-request.md).

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
assert (lit(0xc059af34),lit(0xc059af78))==(65000000,500000000)
L=0xc059f224
hits=[p for p in range(v,v+len(b),4) if u(p)>>24 in (234,235) and p+8+((u(p)&0xffffff)<<2)-((u(p)&0x800000)<<3)==L]
assert hits==[0xc04169d0,0xc05a044c]
for x,y in [(0xc04162c4,0xc04162c8),(0xc04162e0,0xc041630c),(0xc059af30,0xc059af5c),(0xc059af74,0xc059af8c),(0xc05a54d4,0xc05a54fc),(0xc04169b4,0xc04169d4),(0xc05a0444,0xc05a0450),(L,L+32),(0xc059f7a8,0xc059f7b4),(0xc059f7c4,0xc059f7f4)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=i.op_str;print(hex(i.address),i.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
q=bytearray(40);struct.pack_into('<4HI',q,4,800,600,202,152,65000000);struct.pack_into('<I',q,36,500000000)
for off,n in [(4,800),(6,600)]:
 struct.pack_into('<I',q,off,n);print(struct.unpack_from('<4HI',q,4),struct.unpack_from('<I',q,36)[0])
PY
~~~

~~~text
0xc04162c4 add r6, r4, #0x2b4
0xc04162e0 mov r0, r6
0xc04162e4 ldr r1, [sb, #8]
0xc04162e8 bl set_lcd_info
0xc04162ec mov r0, #0
0xc04162f0 add r3, r4, #0x2b8
0xc04162f4 mov r1, r0
0xc04162f8 add r3, r3, #2
0xc04162fc add r2, r4, #0x2b8
0xc0416300 bl set_epd_info
0xc0416304 mov r3, #0x2b4
0xc0416308 str r6, [r4, #0x33c]
0xc059af30 mov r3, #0x21
0xc059af34 ldr ip, [pc, #0x90]
0xc059af38 strh r3, [r0, #2]
0xc059af3c mov r3, #0x320
0xc059af40 strh r3, [r0, #4]
0xc059af44 mov r3, #0x258
0xc059af48 strh r3, [r0, #6]
0xc059af4c mov r3, #0xca
0xc059af50 strh r3, [r0, #8]
0xc059af54 mov r3, #0x98
0xc059af58 strh r3, [r0, #0xa]
0xc059af74 mov r1, #1
0xc059af78 ldr r3, [pc, #0x50]
0xc059af7c mov r2, #0xa
0xc059af80 str ip, [r0, #0xc]
0xc059af84 strh r2, [r0, #0x1a]
0xc059af88 str r3, [r0, #0x24]
0xc05a54d4 cmp r1, #0
0xc05a54d8 ldrne r0, [pc, #0x1c]
0xc05a54dc strne r0, [r1, #0x50]
0xc05a54e0 cmp r2, #0
0xc05a54e4 movne r1, #0x320
0xc05a54e8 strne r1, [r2]
0xc05a54ec cmp r3, #0
0xc05a54f0 movne r2, #0x258
0xc05a54f4 strne r2, [r3]
0xc05a54f8 pop {r4, r5, r6, pc}
0xc04169b4 mov r3, #1
0xc04169b8 mov r1, r3
0xc04169bc str r5, [r2, #0x448]
0xc04169c0 mov r2, #0
0xc04169c4 str r3, [r4, #0x290]
0xc04169c8 strb r2, [r4, #0x28c]
0xc04169cc ldr r0, [r4, #4]
0xc04169d0 bl load_screen
0xc05a0444 mov r1, #0
0xc05a0448 ldr r0, [r4, #4]
0xc05a044c bl load_screen
0xc059f224 push {r0, r1, r2, r4, r5, r6, r7, r8, sb, sl, fp, lr}
0xc059f228 ldr r0, [r0, #0x220]
0xc059f22c str r1, [sp]
0xc059f230 bl dev_get_drvdata
0xc059f234 ldr r3, [pc, #0x5f0]
0xc059f238 ldr r3, [r3, #0x448]
0xc059f23c cmp r3, #0
0xc059f240 ldr r5, [r0, #0x33c]
0xc059f7a8 ldr r0, [r4, #0x1c]
0xc059f7ac ldr r1, [r5, #0xc]
0xc059f7b0 bl clk_set_rate
0xc059f7c4 ldr r3, [sp]
0xc059f7c8 cmp r3, #0
0xc059f7cc beq #0xc059f80c
0xc059f7d0 ldr r1, [r4, #0x24]
0xc059f7d4 ldr r0, [r4, #0x20]
0xc059f7d8 bl clk_set_parent
0xc059f7dc ldr r1, [r5, #0x24]
0xc059f7e0 ldr r3, [pc, #0x7c]
0xc059f7e4 cmp r1, #0
0xc059f7e8 ldr r0, [r4, #0x20]
0xc059f7ec moveq r1, r3
0xc059f7f0 bl clk_set_rate
(800, 0, 202, 152, 65000000) 500000000
(800, 600, 0, 152, 65000000) 500000000
~~~
