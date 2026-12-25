# Что сообщает /sys/class/rkwifi/chip в TB-176FL v1.0

**WCH1 — регистрация.** Слот initcall C0424A3C → rkwifi_sysif_init C05EFA20. В research/boot/live/factory-boot-20261109.txt:134 есть «[    2.503982] Rockchip WiFi SYS interface (V1.00) ... .». Но printk C05EFA30 идёт до __class_create C05EFA44. На ветви ошибки создания класса возврат −12. На другой ветви class_create_file C05EFA68 получает атрибут C090A1BC, а его результат заменяется нулём из r4. Даже успешный возврат инициализатора не удостоверяет появление файла.

**WCH2 — чтение.** Класс rkwifi, имя chip. class_attr_show C05CE7EC берёт указатель +0Ch, передаёт буфер и возвращает результат. wifi_chip_read C05EF9E8 состоит из MOV r0,#0 и BX LR: ноль байт, без записи в буфер, не символ «0» и не строка с переводом строки. Если чтение дошло до этого обработчика, отличить RTL8188EU от другого чипа по ответу невозможно.

**WCH3 — запись.** Исходное поле режима 0666, но +10h равно нулю. При обращении к class_attr_store C05CE810 с таким атрибутом MVNEQ r0,#4 даёт −5 (EIO). Это вывод о диспетчере, а не утверждение, что открытие или запись с конкретными правами дойдут до него.

Путь есть в libhardware_legacy.so, но обработка пустого ответа библиотекой здесь не исследована. Основание для [идентификации RTL8188EU](wifi-launcher.md) — USB и архивный журнал, не этот атрибут. Никаких обращений к sysfs устройства не выполнялось.

## Повтор по ядру из IMG, адреса VA ARM

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
z=lambda x:b[x-v:b.index(bytes(1),x-v)]
A=lit(0xc05efa64);assert u(0xc0424a3c)==0xc05efa20
assert z(lit(0xc05efa3c))==b'rkwifi' and z(u(A))==b'chip'
assert [u(A+j) for j in (8,12,16)]==[0o666,0xc05ef9e8,0]
assert (u(u(A+12)),u(u(A+12)+4))==(0xe3a00000,0xe12fff1e)
print(hex(A),z(lit(0xc05efa28)),z(lit(0xc05efa3c)),z(u(A)),oct(u(A+8)))
for x,y in [(0xc05efa20,0xc05efa74),(0xc05ce7ec,0xc05ce838),(0xc05ef9e8,0xc05ef9f0)]:
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=ins.op_str;print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
0xc090a1bc b'Rockchip WiFi SYS interface (V1.00) ... \n' b'rkwifi' b'chip' 0o666
0xc05efa20 push {r4, r5, r6, lr}
0xc05efa24 ldr r5, [pc, #0x48]
0xc05efa28 ldr r0, [pc, #0x48]
0xc05efa2c mov r4, #0
0xc05efa30 bl printk
0xc05efa34 mov r2, r5
0xc05efa38 mov r0, r4
0xc05efa3c ldr r1, [pc, #0x38]
0xc05efa40 str r4, [r2], #4
0xc05efa44 bl __class_create
0xc05efa48 cmn r0, #0x1000
0xc05efa4c str r0, [r5]
0xc05efa50 bls #0xc05efa64
0xc05efa54 ldr r0, [pc, #0x24]
0xc05efa58 bl printk
0xc05efa5c mvn r0, #0xb
0xc05efa60 pop {r4, r5, r6, pc}
0xc05efa64 ldr r1, [pc, #0x18]
0xc05efa68 bl class_create_file
0xc05efa6c mov r0, r4
0xc05efa70 pop {r4, r5, r6, pc}
0xc05ce7ec push {r4, lr}
0xc05ce7f0 ldr r3, [r1, #0xc]
0xc05ce7f4 cmp r3, #0
0xc05ce7f8 mvneq r0, #4
0xc05ce7fc popeq {r4, pc}
0xc05ce800 mov r1, r2
0xc05ce804 ldr r0, [r0, #0x7c]
0xc05ce808 blx r3
0xc05ce80c pop {r4, pc}
0xc05ce810 push {r4, lr}
0xc05ce814 ldr ip, [r1, #0x10]
0xc05ce818 cmp ip, #0
0xc05ce81c mvneq r0, #4
0xc05ce820 popeq {r4, pc}
0xc05ce824 mov r1, r2
0xc05ce828 ldr r0, [r0, #0x7c]
0xc05ce82c mov r2, r3
0xc05ce830 blx ip
0xc05ce834 pop {r4, pc}
0xc05ef9e8 mov r0, #0
0xc05ef9ec bx lr
~~~
