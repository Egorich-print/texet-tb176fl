# dclk_ebook: делитель и обратное чтение

При частоте родителя 288 МГц и [запросе 80 МГц](ebc-clock-request.md) обработчик выбирает **÷4, то есть 72 МГц**. 288 МГц — условие из реконструированной строки research/boot/live/factory-boot-20261109.txt:31, не измерение при probe. Адреса ниже — VA заводского ARM-ядра, база C0408000, IMG+67E40. ID локальные.

**ED1. Источник.** Пара C08E8FEC указывает на имя и объект C08EB040. При нулевом +3C обработчик clk_set_parent_nolock (C043D744–D7A0) ищет указатель в таблице C08EC1B0 по +4C. Индекс general_pll равен 2; поле CRU+54h [12:11]. Если родитель уже совпадает, C043D6FC пропускает запись. Вызов из EBC не проверяет успех смены.

**ED2. Деление.** clk_set_rate → C043DEDC → clk_set_rate_nolock. При совпадении запроса с кэшем +20h на C043D4C0 сразу успех. Иначе после проверок C043D504 вызывает +30h, здесь clksel_set_rate_div C043C854. Из родителя по +0C берётся частота +20h. Для d=1…32 беззнаковое целое P//d сравнивается с запросом: BHI продолжает поиск, берётся первый результат не выше запроса, не ближайший. При исчерпании возврат −2. Для 288 МГц последовательность 288, 144, 96, 72. Записывается d−1=3 в [17:13]. Вместе с индексом 2 это **(слово & 0x3F800) == 0x7000** по VA FED00054 при успешной настройке обоих полей, не значение всего регистра. Это две отдельные операции чтения и изменения слова.

**ED3. Что проверяет ядро.** После STR и DSB обработчик сохраняет частное в +20h. На успехе C043D514 вызывает __clk_recalc: при сброшенном бите 1 поля +24h (в образе ноль) C043D2EC–D2FC вызывает +2C и сохраняет результат. clksel_recalc_div C043C7FC читает регистр заново и делит кэш родителя на 1+((слово>>13)&31). Нет сравнения с 80 МГц, перепроверки выбора PLL этим обработчиком или измерения сигнала. В самом probe отдельного чтения по-прежнему нет. Из расчёта не следует физическая длительность фазы панели.

## Воспроизведение из корня проекта

Модель проверяет для каждого из 32 делителей точный порог и запрос на 1 Гц ниже. Дизассемблирование не исполняет OEM-код.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
q=u(0xc08e8ff0);assert q==0xc08eb040 and u(q+8)==u(0xc08e8fec)==0xc08615e0
assert u(q+0x24)==u(q+0x3c)==0
assert [sy[u(q+i)] for i in (44,48)]==['clksel_recalc_div','clksel_set_rate_div']
o,m,s,_,k,h=b[q-v+70:q-v+76];assert (o,m,s,k,h)==(84,31,13,3,11)
names=[b[u(u(u(q+76)+4*i)+8)-v:][:20].split(bytes(1))[0] for i in range(k+1)]
print(names);j=names.index(b'general_pll');assert j==2
for x,y in [(0xc868,0xc8c4),(0xc814,0xc828),(0xd770,0xd790),(0xd500,0xd520)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0xc0430000+x-v:0xc0430000+y-v],0xc0430000+x):print(hex(i.address),i.mnemonic,i.op_str)
P=288000000
def div(t):return next((d for d in range(1,m+2) if P//d<=t),None)
for d in range(1,33):assert div(P//d)==d and div(P//d-1)==(d+1 if d<32 else None)
d=div(80000000);mask=(m<<s)|(k<<h);fields=((d-1)<<s)|(j<<h)
print(d,P//d,hex(0xfed00000+o),hex(mask),hex(fields))
assert (d,mask,fields)==(4,0x3f800,0x7000)
PY
~~~

~~~text
[b'codec_pll', b'ddr_pll', b'general_pll', b'arm_pll']
0xc043c868 ldr r3, [r4, #0xc]
0xc043c86c add r6, r5, #1
0xc043c870 mov r1, r6
0xc043c874 ldr r0, [r3, #0x20]
0xc043c878 bl #0xc0579f8c
0xc043c87c cmp r0, r8
0xc043c880 bhi #0xc043c8b0
0xc043c884 ldrb r3, [r4, #0x46]
0xc043c888 ldrb r2, [r4, #0x48]
0xc043c88c sub r3, r3, #0x1300000
0xc043c890 ldr r1, [r3]
0xc043c894 bic r7, r1, r7, lsl r2
0xc043c898 orr r5, r7, r5, lsl r2
0xc043c89c str r5, [r3]
0xc043c8a0 dsb sy
0xc043c8a4 str r0, [r4, #0x20]
0xc043c8a8 mov r0, #0
0xc043c8ac pop {r4, r5, r6, r7, r8, pc}
0xc043c8b0 cmp r6, r7
0xc043c8b4 mov r5, r6
0xc043c8b8 bls #0xc043c868
0xc043c8bc mvn r0, #1
0xc043c8c0 pop {r4, r5, r6, r7, r8, pc}
0xc043c814 ldr r1, [r1]
0xc043c818 ldr r0, [ip, #0x20]
0xc043c81c and r1, r3, r1, lsr r2
0xc043c820 add r1, r1, #1
0xc043c824 bl #0xc0579f8c
0xc043d770 ldrb r1, [r4, #0x46]
0xc043d774 ldrb r0, [r4, #0x4b]
0xc043d778 sub r1, r1, #0x1300000
0xc043d77c ldr ip, [r1]
0xc043d780 bic r2, ip, r2, lsl r0
0xc043d784 orr r3, r2, r3, lsl r0
0xc043d788 str r3, [r1]
0xc043d78c dsb sy
0xc043d500 mov lr, pc
0xc043d504 ldr pc, [r4, #0x30]
0xc043d508 subs r5, r0, #0
0xc043d50c bne #0xc043d520
0xc043d510 mov r0, r4
0xc043d514 bl #0xc043d2d8
0xc043d518 mov r0, r4
0xc043d51c bl #0xc043d318
4 72000000 0xfed00054 0x3f800 0x7000
~~~
