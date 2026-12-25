# EBC: операция border и её вызовы

Локальные Evidence IDs. ARM VA минус C0408000 = смещение в ядре. SHA-256 в проверке. Продолжение [DC1](ebc-dsp-control.md).

**BO1.** В таблице C0903C94 по +8 лежит C05A1DD4 (ebc_border_set). Функция загружает 0 в r2, переносит его в r0 для возврата, затем последовательно обнуляет слова ctx+11C,120,124,128 и через чтение этих слов пишет по смещениям 40,44,48,4C от базы [ctx+D8]. В самой функции нет записи в +08 или +50. Это описание кода при вызове, не наблюдение значений контроллера.

**BO2.** На C05A4060–4080 probe вызывает через ctx+134h поля +0 и +4 (ebc_panel_scan_set и ebc_win_dsp_set), вторую функцию с r1=0. В диапазоне [C05A1C00,C05A5470) среди безусловных ARM LDR pc с базовым регистром встречаются смещения 0,4,C,10,14, но не 8. Отдельно проверены все выровненные слова ядра на прямые A32 B/BL к началу функции. Нет основания включать четыре нулевые записи в обязательный порядок инициализации. Поиск не исключает загрузку указателя в другой регистр с последующим BLX, иные способы вызова или записи из другого кода. Физическое состояние рамки неизвестно.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
v=0xc0408000;target=0xc05a1dd4
assert struct.unpack_from('<I',b,0xc0903c9c-v)[0]==target
calls=[v+4*j for j,(w,) in enumerate(struct.iter_unpack('<I',b)) if w>>28!=15 and w&0x0e000000==0x0a000000 and (w&0xffffff)==((target-v-4*j-8)//4)&0xffffff]
print('B/BL',calls)
md=c.Cs(c.CS_ARCH_ARM,0);md.skipdata=True
for i in md.disasm(b[0x199c00:0x19d470],0xc05a1c00):
 if (target<=i.address<0xc05a1e24 and i.mnemonic=='str') or (i.mnemonic=='ldr' and i.op_str.startswith('pc, [')):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
B/BL []
0xc05a1de0 str r2, [r3, #0x11c]
0xc05a1dec str ip, [r1, #0x40]
0xc05a1df0 str r2, [r3, #0x120]
0xc05a1dfc str ip, [r1, #0x44]
0xc05a1e00 str r2, [r3, #0x124]
0xc05a1e0c str ip, [r1, #0x48]
0xc05a1e10 str r2, [r3, #0x128]
0xc05a1e1c str r2, [r3, #0x4c]
0xc05a21a4 ldr pc, [ip, #0x10]
0xc05a21c4 ldr pc, [r3, #0x14]
0xc05a2758 ldr pc, [r3, #0xc]
0xc05a288c ldr pc, [r3, #0xc]
0xc05a2f9c ldr pc, [r3, #0xc]
0xc05a3240 ldr pc, [r3, #0xc]
0xc05a406c ldr pc, [r3]
0xc05a4080 ldr pc, [r3, #4]
0xc05a462c ldr pc, [r3, #0xc]
0xc05a4790 ldr pc, [r3, #0xc]
~~~
