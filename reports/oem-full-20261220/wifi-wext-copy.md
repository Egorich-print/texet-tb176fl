# SIOCGIWPRIV: как ядро возвращает список команд в netd

**WXC1 — размер.** В ioctl_standard_call для 8B0Dh описание по VA C07F1284h + 12×13 = C07F1320h. Тип 8, элемент 24 байта, базовое количество 16, флаги 8. Для нечётной команды с ненулевым указателем проверка C07A0E98–0EB0 увеличивает размер до 24×max(16,запрос). При флаге 8 ветвь C07A0F60–0F6C не заменяет переданное число на 16. Для [netd](wifi-netd-start.md) это запрос памяти 4080 Б, а не 384 Б. Отказ выделения даёт −12.

**WXC2 — два копирования.** После [обработчика Realtek](wifi-wext-private.md) при результате 0 длина 56 не превышает исходных 170. C07A0FD4 умножает возвращённую длину на размер элемента. C07A0FF4 вызывает __copy_to_user для 1344 Б. После освобождения временного буфера внешний wext_handle_ioctl для неотрицательного результата и нечётного номера отдельно копирует структуру 32 Б (C07A1264), включая новую длину. Ошибка второй копии может дать −14, даже если первая прошла. Эти 32 Б не являются дополнительной записью списка.

**WXC3 — уточнение границы.** При вместимости 55 обработчик записывает 56 в структуру ядра и возвращает −7. Тогда ни данные, ни заголовок с исправленной длиной по этому пути не копируются. Это не возврат требуемой длины приложению. Для 170 при успехе обеих копий нет усечения до 16, следовательно отсутствие START в проверенном списке не объясняется этим полем. Фактический системный вызов не наблюдался.

## Повтор из корня проекта

Последние строки — модель для ненулевого доступного буфера, успешного выделения и исправных копирований: вместимость, запрос памяти в байтах, результат ядра, байты списка, байты заголовка.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
x=lit(0xc07a0d00)+12*(0x8b0d-0x8b00)
f=struct.unpack_from('<BxHHHI',b,x-v);assert f==(8,24,0,16,8);print(hex(x),f)
N=u(0xc090c7f4)&65535;assert N==56
for lo,hi in [(0xcd8,0xce8),(0xcfc,0xd20),(0xd6c,0xd88),(0xe20,0xe58),(0xe90,0xed8),(0xf60,0xfc0),(0xfc4,0xfd8),(0xfec,0x1004),(0x104c,0x1058),(0x10ac,0x10c4),(0x1224,0x1234),(0x1258,0x1278)]:
 a0=0xc07a0000+lo
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[a0-v:a0-v+hi-lo],a0):
  t=ins.op_str;print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
for cap in (15,16,17,55,56,170):
 alloc=f[1]*max(f[3],cap);ok=cap>=N
 print(cap,alloc,0 if ok else -7,N*f[1] if ok else 0,32 if ok else 0)
PY
~~~

~~~text
0xc07f1320 (8, 24, 0, 16, 8)
0xc07a0cd8 mov r7, r2
0xc07a0cdc sub r2, r2, #0x8b00
0xc07a0ce0 sub sp, sp, #0x3c
0xc07a0ce4 cmp r2, #0x36
0xc07a0cfc mov r3, #0xc
0xc07a0d00 ldr r2, [pc, #0x3ac]
0xc07a0d04 mul r3, r3, r7
0xc07a0d08 sub r3, r3, #0x68000
0xc07a0d0c sub r3, r3, #0x400
0xc07a0d10 add r6, r2, r3
0xc07a0d14 ldrb r3, [r2, r3]
0xc07a0d18 cmp r3, #8
0xc07a0d1c beq #0xc07a0d6c
0xc07a0d6c sub r3, r7, #0x8b00
0xc07a0d70 ldrh r1, [r6, #6]
0xc07a0d74 sub r3, r3, #0x1a
0xc07a0d78 ldrh r2, [r6, #2]
0xc07a0d7c cmp r3, #3
0xc07a0d80 mul r4, r1, r2
0xc07a0d84 bhi #0xc07a0e20
0xc07a0e20 mov r3, #0
0xc07a0e24 b #0xc07a0e2c
0xc07a0e28 mov r3, #1
0xc07a0e2c ldrh sb, [r5, #0x14]
0xc07a0e30 uxth r3, r3
0xc07a0e34 str r3, [sp, #8]
0xc07a0e38 ands r3, r7, #1
0xc07a0e3c ldr ip, [sp, #8]
0xc07a0e40 str r3, [sp, #4]
0xc07a0e44 rsb sb, ip, sb
0xc07a0e48 ldr r3, [r5, #0x10]
0xc07a0e4c uxth sb, sb
0xc07a0e50 strh sb, [r5, #0x14]
0xc07a0e54 bne #0xc07a0e90
0xc07a0e90 cmp r3, #0
0xc07a0e94 beq #0xc07a10ac
0xc07a0e98 ldr r3, [r6, #8]
0xc07a0e9c tst r3, #8
0xc07a0ea0 beq #0xc07a0eb4
0xc07a0ea4 ldrh r3, [r6, #6]
0xc07a0ea8 cmp sb, r3
0xc07a0eac ldrhgt r4, [r6, #2]
0xc07a0eb0 mulgt r4, r4, sb
0xc07a0eb4 mov r0, r4
0xc07a0eb8 movw r1, #0x80d0
0xc07a0ebc bl __kmalloc
0xc07a0ec0 subs sl, r0, #0
0xc07a0ec4 mvneq r4, #0xb
0xc07a0ec8 beq #0xc07a10a0
0xc07a0ecc ldr r1, [sp, #4]
0xc07a0ed0 cmp r1, #0
0xc07a0ed4 bne #0xc07a0f60
0xc07a0f60 ldr r3, [r6, #8]
0xc07a0f64 tst r3, #8
0xc07a0f68 ldrheq r1, [r6, #6]
0xc07a0f6c strheq r1, [r5, #0x14]
0xc07a0f70 add fp, r5, #0x10
0xc07a0f74 ldr r1, [sp, #0xc]
0xc07a0f78 mov r2, fp
0xc07a0f7c mov r0, r8
0xc07a0f80 mov r3, sl
0xc07a0f84 ldr ip, [sp, #0x60]
0xc07a0f88 blx ip
0xc07a0f8c ldrh r2, [r5, #0x14]
0xc07a0f90 ldr r1, [sp, #8]
0xc07a0f94 add r2, r1, r2
0xc07a0f98 uxth r2, r2
0xc07a0f9c strh r2, [r5, #0x14]
0xc07a0fa0 subs r4, r0, #0
0xc07a0fa4 bne #0xc07a1004
0xc07a0fa8 ldr r3, [sp, #4]
0xc07a0fac cmp r3, #0
0xc07a0fb0 beq #0xc07a1004
0xc07a0fb4 cmp sb, r2
0xc07a0fb8 mvnlt r4, #6
0xc07a0fbc blt #0xc07a1050
0xc07a0fc4 ldrh r1, [r6, #2]
0xc07a0fc8 bic r3, ip, #0x1fc0
0xc07a0fcc ldr r0, [r5, #0x10]
0xc07a0fd0 bic r3, r3, #0x3f
0xc07a0fd4 mul r2, r1, r2
0xc07a0fec bne #0xc07a0ffc
0xc07a0ff0 mov r1, sl
0xc07a0ff4 bl __copy_to_user
0xc07a0ff8 mov r2, r0
0xc07a0ffc cmp r2, #0
0xc07a1000 bne #0xc07a104c
0xc07a104c mvn r4, #0xd
0xc07a1050 mov r0, sl
0xc07a1054 bl kfree
0xc07a10ac mvn r4, #0xd
0xc07a10b0 b #0xc07a10a0
0xc07a10b4 rsbsgt r1, pc, r4, lsl #5
0xc07a10b8 push {r0, r1, r2, r3, r4, r5, r6, r7, r8, lr}
0xc07a10bc ands r6, r2, #1
0xc07a10c0 mov r7, r2
0xc07a1224 cmp r7, #0
0xc07a1228 blt #0xc07a1274
0xc07a122c cmp r6, #0
0xc07a1230 beq #0xc07a1274
0xc07a1258 mov r0, r5
0xc07a125c mov r1, r4
0xc07a1260 mov r2, #0x20
0xc07a1264 bl __copy_to_user
0xc07a1268 cmp r0, #0
0xc07a126c beq #0xc07a1274
0xc07a1270 mvn r7, #0xd
0xc07a1274 mov r0, r7
15 384 -7 0 0
16 384 -7 0 0
17 408 -7 0 0
55 1320 -7 0 0
56 1344 0 1344 32
170 4080 0 1344 32
~~~
