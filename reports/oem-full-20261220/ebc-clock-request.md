# EBC: запрос частоты dclk_ebook

Локальные Evidence IDs. Адреса ARM VA минус C0408000 дают смещения в ядре. SHA-256 в проверке. Дополнение к [расчёту сканирования](ebc-scan-fields.md).

**EC1.** В rk29_ebc_probe C05A3D34 передаёт вторым аргументом set_epd_info адрес ctx+40h. На C05A54D4–54DC при ненулевом указателе по смещению +50h записывается литерал из C05A54FC: 80 000 000. Поэтому поле ctx+90h задаёт запрос 80 МГц. Это не частота кадров и не измерение на выводах.

**EC2.** C05A3E60–3E70 получает dclk_ebook в ctx+40h. C05A3EAC–3EC4 получает general_pll в ctx+44h и переносит результат в r1. На успешном пути C05A3F08 вызывает clk_set_parent(dclk_ebook,general_pll). В 3F0C возврат заменяется указателем dclk_ebook без проверки. Затем 3F10–3F14 передаёт ctx+90h в clk_set_rate.

**EC3.** Сравнение на 3F18 относится к clk_set_rate. При ненулевом результате и разрешённой диагностике (бит 10h и положительное второе значение) достигается printk на 3F54 со строкой «set ebc dclk_parent faild». Несмотря на текст, это не проверка результата clk_set_parent. И при ошибке частоты данный путь продолжается на 3F58. В этом участке нет обратного чтения частоты. Не установлены реальный родитель, делитель и фактическая частота при работе панели.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def literal(x):
 p=0xc05a0000+x
 return u(p+8+(u(p)&4095))
assert literal(0x54d8)==80000000
for x in (0x3e60,0x3eac,0x3f50):print(hex(x),repr(b[literal(x)-v:][:64].split(bytes(1))[0]))
for x,y in [(0x3d30,0x3d4c),(0x54d4,0x54e0),(0x3f04,0x3f20)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x198000+x:0x198000+y],0xc05a0000+x):
  print(hex(i.address),i.mnemonic,sy[int(i.op_str[1:],16)] if i.mnemonic=='bl' else i.op_str)
PY
~~~

~~~text
0x3e60 b'dclk_ebook'
0x3eac b'general_pll'
0x3f50 b'set ebc dclk_parent faild \n '
0xc05a3d30 add fp, r4, #0x94
0xc05a3d34 add r1, r4, #0x40
0xc05a3d38 mov r0, fp
0xc05a3d3c mov r2, r5
0xc05a3d40 mov r3, r5
0xc05a3d44 str r1, [sp, #0x10]
0xc05a3d48 bl set_epd_info
0xc05a54d4 cmp r1, #0
0xc05a54d8 ldrne r0, [pc, #0x1c]
0xc05a54dc strne r0, [r1, #0x50]
0xc05a3f04 ldr r0, [r4, #0x40]
0xc05a3f08 bl clk_set_parent
0xc05a3f0c ldr r0, [r4, #0x40]
0xc05a3f10 ldr r1, [r4, #0x90]
0xc05a3f14 bl clk_set_rate
0xc05a3f18 cmp r0, #0
0xc05a3f1c beq #0xc05a3f58
~~~
