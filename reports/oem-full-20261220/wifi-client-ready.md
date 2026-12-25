# Клиентский Wi-Fi: что означает wlan.driver.status=ok

**WLC1 — повторный вход.** В libhardware_legacy.so, VA ELF Thumb, wifi_load_driver на 2C66 вызывает 2B38. Тот требует точное значение ok у wlan.driver.status и проверяет /proc/modules. Цикл читает fgets с размером 16 и сравнивает первые пять байт каждого фрагмента с «wlan » (включая пробел). Если оба условия выполнены, на 2CA2 возвращается 0 без проверки интерфейса. Это не проверка подключения к сети.

**WLC2 — после загрузки.** При неотрицательном результате 2A00 на 2C7A вызывается 28D8. На каждой попытке заново открывается /proc/net/wireless, выполняются три fgets с размером 1024 в один буфер. Проверяется только третий результат: strstr ищет подстроку wlan0: без привязки к началу. Четвёртая строка не проверяется. Имя задано литералом, не получено из wifi.interface. Наличие ассоциации, сигнала, IP или доступа к сети здесь не проверяется.

**WLC3 — граница ожидания.** Начальное r5=150, декремент перед попыткой (2960). При совпадении переход на 2966 требует r5>0. Первое совпадение на попытках 1…149 успешно, на 150-й — нет. После каждого промаха запрашивается usleep(100000), включая последний промах; ошибка fopen сразу ведёт на отказ. При полном отсутствии совпадений сумма запрошенных задержек 15 с, не гарантия длительности. При совпадении на 150-й — 149 задержек.

**WLC4 — последствия.** Функция 28D8 запрашивает property_set со значениями ok либо failed и не проверяет его результат. При отказе возвращает 0; wifi_load_driver на 2C98 вызывает wifi_unload_driver и возвращает −1 независимо от результата выгрузки. Это отдельная ветвь от [обработки исключения SoftAP](wifi-softap-unload.md). Наблюдений содержимого procfs или свойств книги в момент запуска нет.

## Повтор по локальной копии OEM

Последние строки — модель: первая попытка с совпадением (None — нет), успех проверки и число запросов задержки. ELF не запускается.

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
for p,q in [(0x29cc,0x28f8),(0x29d0,0x28fc),(0x29d4,0x2902),(0x29e8,0x2980),(0x29ec,0x2982),(0x29f8,0x29a0),(0x29fc,0x29a2),(0x2c00,0x2b50),(0x2c04,0x2b62),(0x2c18,0x2bc0+33)]:print(hex(p),z(u(p)+q))
assert u(0x29c0)==100000 and z(u(0x2c00)+0x2b50+19)==b'/proc/modules'
for p,q in [(0x28d8,0x29a6),(0x2b38,0x2be8),(0x2c64,0x2caa)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[p:q],p):
  t=i.op_str
  if i.mnemonic=='blx':
   x=int(t[1:],16);t+=' '+str(rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)])
  print('%x'%i.address,i.mnemonic,t)
def model(first):
 r=150;waits=0
 while r:
  r-=1
  if first==150-r:return r>0,waits
  waits+=1
 return False,waits
for k in range(1,151):assert model(k)==(k<150,k-1)
for k in (1,149,150,None):print(k,model(k))
PY
~~~

~~~text
0x29cc b'/proc/net/wireless'
0x29d0 b'r'
0x29d4 b'wlan0:'
0x29e8 b'wlan.driver.status'
0x29ec b'failed'
0x29f8 b'wlan.driver.status'
0x29fc b'ok'
0x2c00 b'wlan.driver.status'
0x2c04 b'ok'
0x2c18 b'wlan '
28d8 ldr r3, [pc, #0xe8]
28da ldr r2, [pc, #0xec]
28dc add r3, pc
28de push.w {r4, r5, r6, r7, r8, sb, sl, lr}
28e2 sub.w sp, sp, #0x408
28e6 ldr r4, [r3, r2]
28e8 movs r5, #0x96
28ea ldr.w sb, [pc, #0xe0]
28ee ldr.w r8, [pc, #0xe0]
28f2 ldr r3, [r4]
28f4 add sb, pc
28f6 ldr r7, [pc, #0xdc]
28f8 add r8, pc
28fa str.w r3, [sp, #0x404]
28fe add r7, pc
2900 b #0x2960
2902 mov r0, sb
2904 mov r1, r8
2906 blx #0x19ec b'fopen'
290a mov r6, r0
290c cbnz r0, #0x291e
290e ldr r1, [pc, #0xc8]
2910 movs r0, #3
2912 ldr r2, [pc, #0xc8]
2914 add r1, pc
2916 add r2, pc
2918 blx #0x1980 b'__android_log_print'
291c b #0x296a
291e mov.w r1, #0x400
2922 mov r2, r6
2924 add r0, sp, #4
2926 blx #0x1a50 b'fgets'
292a mov.w r1, #0x400
292e mov r2, r6
2930 add r0, sp, #4
2932 blx #0x1a50 b'fgets'
2936 add r0, sp, #4
2938 mov.w r1, #0x400
293c mov r2, r6
293e blx #0x1a50 b'fgets'
2942 mov sl, r0
2944 mov r0, r6
2946 blx #0x19c8 b'fclose'
294a cmp.w sl, #0
294e beq #0x295a
2950 add r0, sp, #4
2952 mov r1, r7
2954 blx #0x1b04 b'strstr'
2958 cbnz r0, #0x2966
295a ldr r0, [pc, #0x64]
295c blx #0x1890 b'usleep'
2960 subs r5, #1
2962 bhs #0x2902
2964 b #0x296a
2966 cmp r5, #0
2968 bgt #0x2988
296a ldr r1, [pc, #0x74]
296c movs r0, #3
296e ldr r2, [pc, #0x74]
2970 add r1, pc
2972 add r2, pc
2974 blx #0x1980 b'__android_log_print'
2978 ldr r0, [pc, #0x6c]
297a ldr r1, [pc, #0x70]
297c add r0, pc
297e add r1, pc
2980 blx #0x18fc b'property_set'
2984 movs r0, #0
2986 b #0x29a6
2988 ldr r1, [pc, #0x64]
298a mov r3, r5
298c ldr r2, [pc, #0x64]
298e movs r0, #3
2990 add r1, pc
2992 add r2, pc
2994 blx #0x1980 b'__android_log_print'
2998 ldr r0, [pc, #0x5c]
299a ldr r1, [pc, #0x60]
299c add r0, pc
299e add r1, pc
29a0 blx #0x18fc b'property_set'
29a4 movs r0, #1
2b38 ldr r3, [pc, #0xbc]
2b3a ldr r2, [pc, #0xc0]
2b3c add r3, pc
2b3e push {r4, r5, r6, r7, lr}
2b40 sub sp, #0x7c
2b42 ldr r6, [r3, r2]
2b44 add r1, sp, #8
2b46 ldr r5, [pc, #0xb8]
2b48 movs r2, #0
2b4a ldr r3, [r6]
2b4c add r5, pc
2b4e mov r0, r5
2b50 str r3, [sp, #0x74]
2b52 blx #0x1a10 b'property_get'
2b56 cmp r0, #0
2b58 beq #0x2be8
2b5a ldr r1, [pc, #0xa8]
2b5c add r0, sp, #8
2b5e add r1, pc
2b60 blx #0x1b10 b'strcmp'
2b64 cmp r0, #0
2b66 bne #0x2be6
2b68 ldr r1, [pc, #0x9c]
2b6a add.w r7, r5, #0x13
2b6e mov r0, r7
2b70 add r1, pc
2b72 blx #0x19ec b'fopen'
2b76 mov r4, r0
2b78 cbnz r0, #0x2bba
2b7a blx #0x1b34 b'__errno'
2b7e ldr r0, [r0]
2b80 blx #0x1b70 b'strerror'
2b84 ldr r1, [pc, #0x84]
2b86 ldr r2, [pc, #0x88]
2b88 mov r3, r7
2b8a add r1, pc
2b8c add r2, pc
2b8e str r0, [sp]
2b90 movs r0, #5
2b92 blx #0x1980 b'__android_log_print'
2b96 ldr r1, [pc, #0x7c]
2b98 mov r0, r5
2b9a add r1, pc
2b9c blx #0x18fc b'property_set'
2ba0 mov r0, r4
2ba2 b #0x2be8
2ba4 add r0, sp, #0x64
2ba6 mov r1, r5
2ba8 movs r2, #5
2baa blx #0x1908 b'strncmp'
2bae cbnz r0, #0x2bc0
2bb0 mov r0, r4
2bb2 blx #0x19c8 b'fclose'
2bb6 movs r0, #1
2bb8 b #0x2be8
2bba ldr r5, [pc, #0x5c]
2bbc add r5, pc
2bbe adds r5, #0x21
2bc0 add r0, sp, #0x64
2bc2 movs r1, #0x10
2bc4 mov r2, r4
2bc6 blx #0x1a50 b'fgets'
2bca mov r7, r0
2bcc cmp r0, #0
2bce bne #0x2ba4
2bd0 mov r0, r4
2bd2 blx #0x19c8 b'fclose'
2bd6 ldr r0, [pc, #0x44]
2bd8 ldr r1, [pc, #0x44]
2bda add r0, pc
2bdc add r1, pc
2bde blx #0x18fc b'property_set'
2be2 mov r0, r7
2be4 b #0x2be8
2be6 movs r0, #0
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
1 (True, 0)
149 (True, 148)
150 (False, 149)
None (False, 150)
~~~
