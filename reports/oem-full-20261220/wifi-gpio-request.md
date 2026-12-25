# GPIO202 — что происходит после повторного запроса Wi-Fi

**WRQ1.** В [раннем старте и драйвере](wifi-gpio202.md) номер один и тот же. Обе функции gpiolib используют VA C095A000 + 12×202 = C095A978 (расчёт адреса оперативных данных, не чтение RAM). Поля: +0 контроллер, +4 флаги, +8 метка. В [таблице банков](gpio-irq-map.md) банк 6 начинается с GPIO192 и содержит 32 линии. В исходной записи +8, +C, +10 нулевые: нет владельца-модуля и специальных callback запроса и освобождения. Выводы ниже предполагают зарегистрированный контроллер и неизменные поля.

**WRQ2.** gpio_request читает старые флаги и записывает их с битом 0. Если бит уже был установлен, C058EABC ведёт к C058EAE4, минуя замену метки. MVN #15 даёт −16 (EBUSY), результат через r6 → r0. У свободной линии с нулевым callback результат 0. Не путать с −22 на C058EB9C, например при отсутствии контроллера.

**WRQ3.** В wifi_gpio_operate после ошибки всё равно вызывается gpio_free(202) на C06578D0. При занятой линии gpio_free не сравнивает метку с инициатором освобождения. Для банка 6 переход с C058E8F4 на C058E968 обходит callback, очищаются метка и бит 0. Здесь нет команды вернуть высокий уровень или сделать линию входом. Это не измерение уровня.

**Модель без вмешательства других клиентов.** Если ранняя заявка GPIO_WIFI_POWER сохранилась, первая попытка Wi-Fi получает −16, затем освобождает прежнюю заявку. Если линия уже свободна, запрос получает 0 и освобождает свою заявку. В обоих вариантах следующий запрос начинается со свободной линии. Проверка 256 комбинаций младшего байта относится к маске занятости, не моделирует работу контроллера или изменения прочих флагов при настройке направления. Строка 302 factory-boot-20261109.txt не содержит errno; исторический −16 остаётся гипотезой.

## Повтор статического анализа и модели

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
B=0xc08ec6bc+6*0x58;D=lit(0xc058ea10)+12*202
assert lit(0xc058e8c8)==lit(0xc058ea10)==0xc095a000
assert [u(B+j) for j in (8,12,16,52,56)]==[0,0,0,192,32]
print(hex(B),hex(D),sy[u(B+28)],sy[u(B+32)])
for x,y in [(0xe8c4,0xe8f8),(0xe968,0xe994),(0xea04,0xea34),(0xeaa0,0xeaf4),(0xeb9c,0xeba0),(0xebdc,0xebe4)]:
 x+=0xc0580000;y+=0xc0580000
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):print(hex(ins.address),ins.mnemonic,ins.op_str)
assert u(0xc058eae8)==0xe3e0600f
for flags in range(256):
 requested=flags|1;rc=-16 if flags&1 else 0
 freed=requested&~1
 assert freed==flags&254 and not freed&1
 if flags<2:print('old, rc, requested, freed:',flags,rc,requested,freed)
PY
~~~

~~~text
0xc08ec8cc 0xc095a978 rk29_gpiolib_direction_output rk29_gpiolib_set
0xc058e8c4 mov r6, #0xc
0xc058e8c8 ldr r7, [pc, #0x104]
0xc058e8cc mul r6, r6, r0
0xc058e8d0 add r5, r7, r6
0xc058e8d4 ldr r4, [r7, r6]
0xc058e8d8 cmp r4, #0
0xc058e8dc beq #0xc058e994
0xc058e8e0 ldr r3, [r5, #4]
0xc058e8e4 tst r3, #1
0xc058e8e8 beq #0xc058e994
0xc058e8ec ldr r3, [r4, #0x10]
0xc058e8f0 cmp r3, #0
0xc058e8f4 beq #0xc058e968
0xc058e968 ldr r3, [r7, r6]
0xc058e96c mov r2, #0
0xc058e970 str r2, [r5, #8]
0xc058e974 ldr r0, [r3, #8]
0xc058e978 bl #0xc047ec4c
0xc058e97c mrs r3, apsr
0xc058e980 cpsid i
0xc058e984 ldr r2, [r5, #4]
0xc058e988 bic r2, r2, #1
0xc058e98c str r2, [r5, #4]
0xc058e990 msr cpsr_c, r3
0xc058ea04 cmp r6, #0x140
0xc058ea08 bhs #0xc058eb9c
0xc058ea0c mov r2, #0xc
0xc058ea10 ldr r1, [pc, #0x1cc]
0xc058ea14 mul r2, r2, r6
0xc058ea18 add r5, r1, r2
0xc058ea1c ldr r4, [r1, r2]
0xc058ea20 cmp r4, #0
0xc058ea24 beq #0xc058eb9c
0xc058ea28 ldr r2, [r4, #8]
0xc058ea2c cmp r2, #0
0xc058ea30 beq #0xc058eaa0
0xc058eaa0 mrs r2, apsr
0xc058eaa4 cpsid i
0xc058eaa8 ldr r3, [r5, #4]
0xc058eaac orr r1, r3, #1
0xc058eab0 str r1, [r5, #4]
0xc058eab4 msr cpsr_c, r2
0xc058eab8 tst r3, #1
0xc058eabc bne #0xc058eae4
0xc058eac0 ldr r3, [pc, #0x120]
0xc058eac4 cmp r8, #0
0xc058eac8 moveq r8, r3
0xc058eacc str r8, [r5, #8]
0xc058ead0 ldr r3, [r4, #0xc]
0xc058ead4 cmp r3, #0
0xc058ead8 moveq r6, r3
0xc058eadc bne #0xc058eaf4
0xc058eae0 b #0xc058eba0
0xc058eae4 ldr r0, [r4, #8]
0xc058eae8 mvn r6, #0xf
0xc058eaec bl #0xc047ec4c
0xc058eaf0 b #0xc058eba0
0xc058eb9c mvn r6, #0x15
0xc058ebdc mov r0, r6
0xc058ebe0 pop {r4, r5, r6, r7, r8, sb, sl, pc}
old, rc, requested, freed: 0 0 1 0
old, rc, requested, freed: 1 -16 1 0
~~~
