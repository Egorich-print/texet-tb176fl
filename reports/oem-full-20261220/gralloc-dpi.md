# Gralloc: замена физических размеров и DPI

**GD1.** В [открытии fb0](framebuffer-start.md) G:5D10 вызывает 54B0. В этом участке есть два ioctl 4600h (557C, 5620). После второго успешного чтения структура лежит с sp+50h; width в sp+ACh и height в sp+A8h соответствуют [FM2](fb-physical-size.md). На 5694–56A8 обе проверки знаковые. Если хотя бы один размер ≤0, переход на 59E4 заменяет оба в локальной структуре. Адреса — ELF VA gralloc.rk29board.so, ID локальные.

**GD2.** Константы 5A8C и 5A94: float32 25,4 и 160. Для каждой оси с n пикселями расчёт миллиметров: усечение n×25,4/160+0,5. На 5A34 возврат к 56C0. Далее DPI=n×25,4/мм. При 800×600 и входе 0×152 получаются 127×95 мм и примерно 160×160,42 DPI. С положительными 202×152 результат около 100,59×100,26 DPI. Это сравнение двух входов, а не наблюдение двух запусков.

**GD3.** На 57E8–57EC s16/s17 сохраняются в модуле +1B4/+1B8. На успешном пути 5D44–5D74 значения попадают в framebuffer_device_t +58/+5C (xdpi/ydpi). Резервный расчёт не измеряет панель. Не доказано, что второй ioctl действительно возвращает исходные поля probe, что это итоговая логическая плотность Android или что приложения используют эти значения напрямую.

## Проверка с округлением float32 из корня проекта

~~~bash
python3 -B - <<'PY'
import capstone as c,struct,hashlib
b=open('scratch/oem-full-20261220/gralloc.rk29board.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445'
for x,y in [(0x5614,0x5630),(0x5684,0x56cc),(0x59e4,0x5a38),(0x5750,0x5760),(0x57e8,0x57f0),(0x5d44,0x5d78)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x:y],x):print(hex(i.address),i.mnemonic,i.op_str)
f=lambda x:struct.unpack('<f',struct.pack('<f',x))[0]
k,_,base=struct.unpack_from('<3f',b,0x5a8c);assert (k,base)==(f(25.4),160)
for pair in [(0,152),(202,152),(202,0),(-1,152)]:
 px=[800,600];mm=list(pair) if min(pair)>0 else [int(f(f(f(n*k)/base)+0.5)) for n in px]
 print(pair,mm,[f(f(n*k)/m) for n,m in zip(px,mm)])
PY
~~~

~~~text
0x5614 mov r0, r7
0x5618 mov r1, #0x4600
0x561c add r2, sp, #0x50
0x5620 bl #0x1b5c
0x5624 cmn r0, #1
0x5628 beq #0x59d4
0x562c ldr r1, [sp, #0x54]
0x5684 ldr lr, [sp, #0xac]
0x5688 movw r3, #0xea60
0x568c cmp r0, #0
0x5690 moveq r0, r3
0x5694 cmp lr, #0
0x5698 str r0, [sp, #0x4c]
0x569c ble #0x59e4
0x56a0 ldr sb, [sp, #0xa8]
0x56a4 cmp sb, #0
0x56a8 ble #0x59e4
0x56ac vldr s11, [sp, #0x34]
0x56b0 vmov ip, s11
0x56b4 vmov s10, sl
0x56b8 vcvt.f32.u32 s14, s11
0x56bc vcvt.f32.u32 s13, s10
0x56c0 vldr s12, [pc, #0x3c4]
0x56c4 vmul.f32 s17, s13, s12
0x56c8 vmov s0, lr
0x59e4 vmov s14, sl
0x59e8 vldr s7, [pc, #0x9c]
0x59ec vldr s8, [sp, #0x34]
0x59f0 vldr s5, [pc, #0x9c]
0x59f4 vcvt.f32.u32 s13, s14
0x59f8 ldr ip, [sp, #0x34]
0x59fc vcvt.f32.u32 s14, s8
0x5a00 vmul.f32 s6, s13, s7
0x5a04 vmul.f32 s3, s14, s7
0x5a08 vdiv.f32 s4, s6, s5
0x5a0c vdiv.f32 s3, s3, s5
0x5a10 vmov.f32 s2, #5.000000e-01
0x5a14 vadd.f32 s1, s4, s2
0x5a18 vadd.f32 s0, s3, s2
0x5a1c vcvt.u32.f32 s12, s1
0x5a20 vcvt.u32.f32 s15, s0
0x5a24 vmov lr, s12
0x5a28 vstr s12, [sp, #0xac]
0x5a2c vmov sb, s15
0x5a30 vstr s15, [sp, #0xa8]
0x5a34 b #0x56c0
0x5750 vdiv.f32 s16, s17, s11
0x5754 str ip, [sp, #0x2c]
0x5758 vcvt.f32.u32 s15, s10
0x575c vdiv.f32 s17, s18, s15
0x57e8 vstr s16, [r6, #0x1b4]
0x57ec vstr s17, [r6, #0x1b8]
0x5d44 ldr ip, [r6, #0x1b4]
0x5d48 str r1, [r4, #0x44]
0x5d4c str r2, [r4, #0x54]
0x5d50 ldr r1, [r6, #0x1bc]
0x5d54 ldr r2, [r7, #0x34]
0x5d58 str r3, [r4, #0x48]
0x5d5c mov r3, #1
0x5d60 str sl, [r4, #0x40]
0x5d64 str r0, [r4, #0x50]
0x5d68 ldr r0, [r6, #0x1b8]
0x5d6c str ip, [r4, #0x58]
0x5d70 str r1, [r4, #0x60]
0x5d74 str r0, [r4, #0x5c]
(0, 152) [127, 95] [160.0, 160.42105102539062]
(202, 152) [202, 152] [100.59406280517578, 100.2631607055664]
(202, 0) [127, 95] [160.0, 160.42105102539062]
(-1, 152) [127, 95] [160.0, 160.42105102539062]
~~~
