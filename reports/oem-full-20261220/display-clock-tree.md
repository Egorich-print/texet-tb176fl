# Дисплей: разделение шин и DCLK при старте RK29

**CT1.** В блоке C040D438–C040D628 функции rk29_clock_init2 найдено 32 места прямых вызовов настройки родителя или частоты. Ни у одного r0 не указывает на dclk_ebook. Это статический подсчёт, включая условный вызов для uhost, не трасса исполнения. На C040D57C выбирается general_pll для **dclk_lcdc_div**, а не для электронной бумаги. На C040D5BC–D5C4 r1=C08E8748+244h=C08E898C (ddr_pll), r0=C08EA048 (aclk_lcdc), вызов clk_set_parent_nolock. Это индекс 0 из C08EC1C0. Результат не проверяется. Адреса — VA ядра, база C0408000, IMG+67E40. ID локальные.

**CT2.** При успехе последнего выбора дерево по указателям +0C: ddr_pll → aclk_lcdc → hclk_lcdc → hclk_ebook. От aclk_lcdc также зависят aclk_ddr_lcdc и aclk_disp_matrix, от hclk_lcdc — hclk_disp_matrix. У hclk_cpu_display родитель hclk_cpu. Следовательно, [72 МГц для dclk_ebook](ebc-clock-divider.md) нельзя переносить на шину hclk_ebook. Не определены исходные делители шин, возможные последующие изменения и фактические частоты.

**CT3.** Из 146 уникальных адресов объектов таблицы clkdev пять имеют +46h=54h. В CRU+54h их поля по данным +47h/+48h и +4Ah/+4Bh занимают соответственно dclk_lcdc_div [9:0], dclk_lcdc [10], dclk_ebook [17:11], aclk_lcdc [24:18], hclk_lcdc [26:25]. Маски попарно не пересекаются. Это описание полей, не гарантия сохранности при любой записи целого слова. Проверка не охватывает загрузчик, косвенные вызовы и другие участки ядра. [Настройка в самом EBC](ebc-clock-request.md) исследована отдельно.

## Проверка из корня проекта

Для этого участка r0 перед каждым BL формируется литералом или сложением с известной базой r4/r6. После каждого BL локальная переменная адресата сбрасывается.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
def name(x):return b[u(x+8)-v:][:48].split(bytes(1))[0].decode()
cl={u(p+16) for p in range(0xc08e8a40,0xc08e95a8,20)}
print(len(cl));used=0
for x in sorted(cl):
 if b[x-v+70]!=84:continue
 m,s,_,k,h=b[x-v+71:x-v+76];mask=(m<<s)|(k<<h)
 assert not used&mask;used|=mask
 print(hex(x),name(x),hex(mask))
assert used==0x7ffffff
for x in [0xc08eb090,0xc08ebc70,0xc08ebd60,0xc08ebdb0,0xc08ebe00,0xc08ebf90]:print(name(x),name(u(x+12)))
base=lit(0xc040d500);A=lit(0xc040d5c0);T=u(A+76)
assert base==lit(0xc040d438) and u(T)==base+0x244
print(name(A),[name(u(T+4*j)) for j in range(4)],name(base+0x244))
x=None;calls=[]
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x5438:0x562c],0xc040d438):
 t=i.op_str
 if t.startswith('r0, [pc,'):x=lit(i.address)
 if i.mnemonic=='add' and t.startswith(('r0, r4, #','r0, r6, #')):x=base+int(t.split('#')[1],0)
 if i.mnemonic=='bl':
  assert x in cl and x!=0xc08eb040
  calls.append(sy[int(t[1:],16)]);print(hex(i.address),calls[-1],name(x));x=None
print(len(calls),calls.count('clk_set_parent_nolock'),calls.count('clk_set_rate_nolock'))
PY
~~~

~~~text
146
0xc08e884c dclk_lcdc_div 0x3ff
0xc08ea048 aclk_lcdc 0x1fc0000
0xc08eaff0 dclk_lcdc 0x400
0xc08eb040 dclk_ebook 0x3f800
0xc08eb090 hclk_lcdc 0x6000000
hclk_lcdc aclk_lcdc
aclk_ddr_lcdc aclk_lcdc
hclk_ebook hclk_lcdc
aclk_disp_matrix aclk_lcdc
hclk_disp_matrix hclk_lcdc
hclk_cpu_display hclk_cpu
aclk_lcdc ['ddr_pll', 'codec_pll', 'general_pll', 'arm_pll'] ddr_pll
0xc040d444 clk_set_rate_nolock general_pll
0xc040d4a0 clk_set_parent_nolock aclk_periph
0xc040d4ac clk_set_rate_nolock aclk_periph
0xc040d4b8 clk_set_rate_nolock hclk_periph
0xc040d4c8 clk_set_rate_nolock pclk_periph
0xc040d4d4 clk_set_parent_nolock uhost
0xc040d4e0 clk_set_rate_nolock uhost
0xc040d4fc clk_set_parent_nolock uhost
0xc040d510 clk_set_parent_nolock i2s0_div
0xc040d51c clk_set_parent_nolock i2s1_div
0xc040d528 clk_set_parent_nolock spdif_div
0xc040d534 clk_set_parent_nolock spi_src
0xc040d540 clk_set_rate_nolock spi0
0xc040d54c clk_set_rate_nolock spi1
0xc040d558 clk_set_parent_nolock mmc_src
0xc040d564 clk_set_parent_nolock uart01_src
0xc040d570 clk_set_parent_nolock uart23_src
0xc040d57c clk_set_parent_nolock dclk_lcdc_div
0xc040d588 clk_set_parent_nolock mac_ref_div
0xc040d594 clk_set_parent_nolock hsadc_div
0xc040d5a0 clk_set_rate_nolock codec_pll
0xc040d5ac clk_set_parent_nolock gpu
0xc040d5b8 clk_set_rate_nolock gpu
0xc040d5c4 clk_set_parent_nolock aclk_lcdc
0xc040d5d4 clk_set_rate_nolock arm_pll
0xc040d5e0 clk_set_parent_nolock aclk_vepu
0xc040d5ec clk_set_rate_nolock aclk_vepu
0xc040d5f8 clk_set_rate_nolock aclk_ddr_vepu
0xc040d604 clk_set_rate_nolock hclk_vepu
0xc040d610 clk_set_parent_nolock aclk_vdpu
0xc040d61c clk_set_parent_nolock aclk_gpu
0xc040d628 clk_set_rate_nolock aclk_gpu
32 18 14
~~~
