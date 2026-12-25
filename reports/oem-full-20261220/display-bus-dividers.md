# Шина EBC: два последовательных делителя

**HB1.** В [дереве дисплея](display-clock-tree.md) при выбранном ddr_pll частоты в Гц вычисляются так (W — CRU+54h, P — кэш родителя):

- aclk_lcdc C08EA048 → clksel_recalc_div C043C7FC: A = P // (1 + ((W >> 20) & 31)).
- hclk_lcdc C08EB090 → clksel_recalc_shift C043C82C: H = A >> ((W >> 25) & 3). Поле 3 означает деление на 8, не на 4.
- hclk_ebook C08EBD60: нет собственного пересчёта; __clk_recalc C043D304–D310 копирует частоту родителя H. Это значение в программной модели, не доказательство открытого вентиля.

**HB2.** В load_screen на C059F7C4 ноль в [sp] пропускает блок. Иначе после вызова выбора родителя читается [r5+24h]; если ноль, на C059F7EC подставляется 150000000. Запрос 500 МГц для профиля взят из research/eink/PANEL-NOISE-2026-12-17.md:558, здесь профиль повторно не устанавливался. С P=135000000 в обоих случаях [алгоритм выбора](ebc-clock-divider.md) даёт A=P при выполнении обработчика. В этом блоке нет выбора сдвига H. При A=135 МГц возможны 135, 67,5, 33,75 и 16,875 МГц. Даже совпадение H с результатом другого деления не определяет пару полей.

**HB3.** research/boot/live/factory-boot-20261109.txt:31 указывает DPLL 135 МГц в момент печати, не HCLK дисплея. Снимка W заводского старта в проверенных строках и материалах не установлено. Значение 0230F01C из указанного отчёта относится к v86, не OEM. Ни один вариант H не выбран как фактический. Локальные ID, VA ядра = C0408000 + смещение от IMG+67E40.

## Проверка 32 × 4 комбинаций и двух запросов

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
A,H,E=0xc08ea048,0xc08eb090,0xc08ebd60
assert u(H+12)==A and u(E+12)==H and not u(E+44)
assert all(u(x+36)==0 for x in (A,H,E))
assert [sy[u(x+44)] for x in (A,H)]==['clksel_recalc_div','clksel_recalc_shift']
assert [b[x-v+70:x-v+73].hex() for x in (A,H)]==['541f14','540319']
for x,y in [(0xc043c81c,0xc043c828),(0xc043c848,0xc043c850),(0xc059f7c4,0xc059f7f4)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):print(hex(i.address),i.mnemonic,i.op_str)
P=135000000
for a0 in range(32):
 for h in range(4):
  w=(a0<<20)|(h<<25)|0x7000
  assert (P//(1+((w>>20)&31)))>>((w>>25)&3)==P//((1+a0)*2**h)
for t in (lit(0xc059f7e0),500000000):
 div=next(k for k in range(1,33) if P//k<=t)
 print(t,div,[P//div>>h for h in range(4)])
PY
~~~

~~~text
0xc043c81c and r1, r3, r1, lsr r2
0xc043c820 add r1, r1, #1
0xc043c824 bl #0xc0579f8c
0xc043c848 and r3, r2, r1, lsr r3
0xc043c84c lsr r0, r0, r3
0xc059f7c4 ldr r3, [sp]
0xc059f7c8 cmp r3, #0
0xc059f7cc beq #0xc059f80c
0xc059f7d0 ldr r1, [r4, #0x24]
0xc059f7d4 ldr r0, [r4, #0x20]
0xc059f7d8 bl #0xc043dd74
0xc059f7dc ldr r1, [r5, #0x24]
0xc059f7e0 ldr r3, [pc, #0x7c]
0xc059f7e4 cmp r1, #0
0xc059f7e8 ldr r0, [r4, #0x20]
0xc059f7ec moveq r1, r3
0xc059f7f0 bl #0xc043de68
150000000 1 [135000000, 67500000, 33750000, 16875000]
500000000 1 [135000000, 67500000, 33750000, 16875000]
~~~
