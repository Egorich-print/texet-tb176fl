# RTL8188EU: от сетевого интерфейса до ответа SIOCGIWPRIV

**WEX1.** В rtw_init_netdev после успешного выделения объекта C06461BC–C06461C4 формируют H=C090C7F0 и записывают H в net_device+AC (смещения hex). Это не просто совпадение имён в ядре: по H+4 читается 16-битное число 56, по H+10 — указатель на rtw_private_args C07E66FC.

**WEX2.** В wext_handle_ioctl C07A1138–C07A1164 для 8B0D и ненулевого поля +AC ядро передаёт iw_handler_get_private в ioctl_standard_call. При нулевом поле ветвь другая. Обработчик C07A0338 читает те же H+4 и H+10. При нуле любого из них возвращает −95. Если вместимость меньше N, записывает требуемые N и возвращает −7 без копирования. Иначе записывает N, копирует N×24 байта через memcpy и возвращает 0.

**WEX3.** Для [запроса netd](wifi-netd-start.md) вместимость 170 записей достаточна. При сохранении этих полей и успешной передаче результата в пользовательское пространство доступны все 56 записей (1344 байта), без фильтрации в обработчике. Точного START нет. Значит, при таком ответе поиск netd вернёт −1 не из-за усечения списка. Проверка не доказывает фактический выбор интерфейса, доставку ответа через общую обёртку или запуск точки доступа. Последние три строки ниже — модель границы в обработчике, не эксперимент с устройством.

## Повтор по IMG, VA ядра ARM

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
imm=lambda x:(u(x)&4095)|((u(x)>>4)&0xf000)
H=imm(0xc06461bc)|(imm(0xc06461c0)<<16);assert H==0xc090c7f0 and u(0xc06461c4)==0xe58830ac
assert imm(0xc07a1138)==0x8b0d and lit(0xc07a1150)==0xc07a0338
N=u(H+4)&65535;T=u(H+16);assert N==56 and sy[T]=='rtw_private_args'
for x,y in [(0xc06461bc,0xc06461c8),(0xc07a1138,0xc07a1168),(0xc07a0338,0xc07a039c)]:
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=ins.op_str;print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
rows=b[T-v:T-v+24*N];assert len(rows)==1344
assert all(rows[j+8:j+24].split(bytes(1))[0]!=b'START' for j in range(0,len(rows),24))
print(hex(H),hex(T),N,hashlib.sha256(rows).hexdigest())
for cap in (55,56,170):print('capacity,rc,length,bytes',cap,-7 if cap<N else 0,N,0 if cap<N else len(rows))
PY
~~~

~~~text
0xc06461bc movw r3, #0xc7f0
0xc06461c0 movt r3, #0xc090
0xc06461c4 str r3, [r8, #0xac]
0xc07a1138 movw r3, #0x8b0d
0xc07a113c cmp r7, r3
0xc07a1140 bne #0xc07a116c
0xc07a1144 ldr r3, [r2, #0xac]
0xc07a1148 cmp r3, #0
0xc07a114c beq #0xc07a116c
0xc07a1150 ldr ip, [pc, #0x154]
0xc07a1154 mov r2, r7
0xc07a1158 mov r1, r4
0xc07a115c add r3, sp, #0xc
0xc07a1160 str ip, [sp]
0xc07a1164 bl ioctl_standard_call
0xc07a0338 push {r4, lr}
0xc07a033c ldr r4, [r0, #0xac]
0xc07a0340 mov r1, r0
0xc07a0344 ldrh ip, [r4, #4]
0xc07a0348 cmp ip, #0
0xc07a034c beq #0xc07a0394
0xc07a0350 ldr r0, [r4, #0x10]
0xc07a0354 cmp r0, #0
0xc07a0358 beq #0xc07a0394
0xc07a035c ldrh r0, [r2, #4]
0xc07a0360 cmp r0, ip
0xc07a0364 strhlo ip, [r2, #4]
0xc07a0368 mvnlo r0, #6
0xc07a036c poplo {r4, pc}
0xc07a0370 strh ip, [r2, #4]
0xc07a0374 mov r2, #0x18
0xc07a0378 ldr r1, [r1, #0xac]
0xc07a037c mov r0, r3
0xc07a0380 mul r2, r2, ip
0xc07a0384 ldr r1, [r1, #0x10]
0xc07a0388 bl memcpy
0xc07a038c mov r0, #0
0xc07a0390 pop {r4, pc}
0xc07a0394 mvn r0, #0x5e
0xc07a0398 pop {r4, pc}
0xc090c7f0 0xc07e66fc 56 e01eba4e9ca56f5ffe0869dbb02444998bb7654df6f9e48629f6724246f68819
capacity,rc,length,bytes 55 -7 56 0
capacity,rc,length,bytes 56 0 56 1344
capacity,rc,length,bytes 170 0 56 1344
~~~
