# Android TB-176FL — пустой ответ rkwifi/chip и путь wlan.ko

**WCT1.** В libhardware_legacy.so (адреса ELF Thumb без младшего бита) check_wifi_chip_type на 34C8 открывает /sys/class/rkwifi/chip с флагами 2. Ошибка открытия ведёт к возврату 3. При успешном открытии обнуляются 64 байта, read запрашивает 10. Если [обработчик ядра](wifi-chip-sysfs.md) вернул ноль байт, CBNZ на 3520 не срабатывает: журнал read failed, close, переход на 3576 и возврат 3. Отрицательный результат read, в отличие от нуля, проходит к сравнениям после close.

**WCT2.** Два strncmp по 7 байт. RTL8188 даёт 0, даже если продолжение EU, а не CU. BCM4329 и неизвестное имя дают 3: при совпадении BCM выполняется дополнительная печать, но затем тот же MOVS r0,#3. Таким образом, 3 не подтверждает Broadcom, а 0 не различает варианты Realtek.

**WCT3.** В wifi_load_driver (2C64) ненулевой результат 2B38 ведёт к возврату 0. При нуле код вычисляет фиксированный путь /system/lib/modules/wlan.ko и передаёт его в 2A00 на 2C7A. Прямого вызова check_wifi_chip_type в теле wifi_load_driver нет. Это не доказывает отсутствия косвенных вызовов или использования проверки другими компонентами. Не установлено, что проверка чипа выполнялась при архивной загрузке. См. [роль модуля](wifi-launcher.md).

## Повтор по локальной копии OEM, без запуска ELF

~~~bash
python3 -B - <<'PY'
import struct,hashlib,capstone as c
b=open('scratch/oem-full-20261220/libhardware_legacy.so','rb').read()
assert hashlib.sha256(b).hexdigest()=='1b4a6d98c586fd0f66e0612136600ebda0a2e7d980c08e1e2f94f0eef2dd15be'
u=lambda p:struct.unpack_from('<I',b,p)[0]
z=lambda p:b[p:b.index(bytes(1),p)]
S=[struct.unpack_from('<10I',b,u(32)+40*i) for i in range(struct.unpack_from('<H',b,48)[0])]
rel={}
for s in S:
 if s[1]!=9:continue
 sym=S[s[6]];st=S[sym[6]][4]
 for k in range(s[4],s[4]+s[5],8):rel[u(k)]=z(st+u(sym[4]+16*(u(k+4)>>8)))
for j in range(sym[4],sym[4]+sym[5],16):
 n=z(st+u(j))
 if n in (b'check_wifi_chip_type',b'wifi_load_driver'):print(n,hex(u(j+4)),u(j+8))
for p,q in [(0x3590,0x34de),(0x35a4,0x352c),(0x35a8,0x3546),(0x35b0,0x3566),(0x2cb0,0x2c74+44)]:print(hex(u(p)+q),z(u(p)+q))
for p,q in [(0x34c8,0x3588),(0x2c64,0x2caa)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[p:q],p):
  t=i.op_str
  if i.mnemonic=='blx':
   x=int(t[1:],16);t+=' '+str(rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)])
  print('%x'%i.address,i.mnemonic,t)
PY
~~~

~~~text
b'check_wifi_chip_type' 0x34c9 240
b'wifi_load_driver' 0x2c65 80
0x45dc b'/sys/class/rkwifi/chip'
0x4612 b'read failed'
0x461e b'RTL8188'
0x4684 b'BCM4329'
0x4056 b'/system/lib/modules/wlan.ko'
34c8 ldr r3, [pc, #0xbc]
34ca movs r1, #2
34cc ldr r2, [pc, #0xbc]
34ce add r3, pc
34d0 push {r4, r5, r6, r7, lr}
34d2 sub sp, #0x4c
34d4 ldr r6, [r3, r2]
34d6 ldr r7, [pc, #0xb8]
34d8 ldr r3, [r6]
34da add r7, pc
34dc mov r0, r7
34de str r3, [sp, #0x44]
34e0 blx #0x186c b'open'
34e4 subs r5, r0, #0
34e6 bge #0x34fa
34e8 ldr r1, [pc, #0xa8]
34ea movs r0, #6
34ec ldr r2, [pc, #0xa8]
34ee mov r3, r7
34f0 add r1, pc
34f2 add r2, pc
34f4 blx #0x1980 b'__android_log_print'
34f8 b #0x3576
34fa ldr r4, [pc, #0xa0]
34fc mov r3, r7
34fe ldr r2, [pc, #0xa0]
3500 movs r0, #3
3502 add r4, pc
3504 mov r1, r4
3506 add r2, pc
3508 blx #0x1980 b'__android_log_print'
350c movs r1, #0
350e movs r2, #0x40
3510 add r0, sp, #4
3512 blx #0x1a8c b'memset'
3516 mov r0, r5
3518 add r1, sp, #4
351a movs r2, #0xa
351c blx #0x1968 b'read'
3520 cbnz r0, #0x3536
3522 ldr r2, [pc, #0x80]
3524 adds r0, #6
3526 mov r1, r4
3528 add r2, pc
352a blx #0x1980 b'__android_log_print'
352e mov r0, r5
3530 blx #0x1a38 b'close'
3534 b #0x3576
3536 mov r0, r5
3538 blx #0x1a38 b'close'
353c ldr r1, [pc, #0x68]
353e add r0, sp, #4
3540 movs r2, #7
3542 add r1, pc
3544 blx #0x1908 b'strncmp'
3548 mov r5, r0
354a cbnz r0, #0x355c
354c ldr r2, [pc, #0x5c]
354e movs r0, #3
3550 mov r1, r4
3552 add r2, pc
3554 blx #0x1980 b'__android_log_print'
3558 mov r0, r5
355a b #0x3578
355c ldr r1, [pc, #0x50]
355e add r0, sp, #4
3560 movs r2, #7
3562 add r1, pc
3564 blx #0x1908 b'strncmp'
3568 cbnz r0, #0x3576
356a ldr r2, [pc, #0x48]
356c adds r0, #3
356e mov r1, r4
3570 add r2, pc
3572 blx #0x1980 b'__android_log_print'
3576 movs r0, #3
3578 ldr r1, [sp, #0x44]
357a ldr r3, [r6]
357c cmp r1, r3
357e beq #0x3584
3580 blx #0x19f8 b'__stack_chk_fail'
3584 add sp, #0x4c
3586 pop {r4, r5, r6, r7, pc}
2c64 push {r3, r4, r5, lr}
2c66 bl #0x2b38
2c6a mov r5, r0
2c6c cbnz r0, #0x2ca2
2c6e ldr r4, [pc, #0x40]
2c70 add r4, pc
2c72 add.w r0, r4, #0x2c
2c76 add.w r1, r4, #0x48
2c7a bl #0x2a00
2c7e cmp r0, #0
2c80 bge #0x2c92
2c82 add.w r0, r4, #0x27
2c86 bl #0x2ad8
2c8a ldr r0, [pc, #0x20]
2c8c blx #0x1890 b'usleep'
2c90 b #0x2c9c
2c92 bl #0x28d8
2c96 cbnz r0, #0x2ca6
2c98 bl #0x2c24
2c9c mov.w r0, #-1
2ca0 pop {r3, r4, r5, pc}
2ca2 movs r0, #0
2ca4 pop {r3, r4, r5, pc}
2ca6 mov r0, r5
2ca8 pop {r3, r4, r5, pc}
~~~
