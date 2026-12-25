# Подключение к wpa_supplicant после запуска службы

**WPC1 — два свойства.** wifi_connect_to_supplicant (libhardware_legacy.so, VA Thumb 3080) заново проверяет точное init.svc.wpa_supplicant=running. Отсутствие или несовпадение сразу даёт −1. В отличие от [запуска службы](wifi-supplicant-start.md), затем требуется отдельное свойство wpa_supplicant.interface: strncmp на 30EC сравнивает только первые 5 байт с ready. Декремент до опроса и требование положительного остатка на 3100–3102 означают, что успех возможен на проверках 1…149. На 150-й даже совпадение даёт отказ. Полное отсутствие совпадений — 150 запросов usleep(100000), номинально 15 с.

**WPC2 — адрес.** На 313A читается wifi.interface с резервом wlan0. При access(/data/system/wpa_supplicant,0)==0 используется формат %s/%s с этим каталогом и именем интерфейса. Иначе в wpa_ctrl_open передаётся только имя. Это аргумент библиотеки, не доказанный фактический адрес сокета. После отказа открытия повторного выбора адреса внутри этой функции нет.

**WPC3 — каналы.** Два вызова wpa_ctrl_open с одним аргументом на 316C и 3196 сохраняют результаты по 5378h и 537Ch. При отказе первого возврат −1, при отказе второго первый закрывается и его поле обнуляется. После двух успешных открытий запрашивается ещё 100 мс, затем wpa_ctrl_attach только для второго канала. При ненулевом результате закрываются второй и первый, оба поля обнуляются, возврат −1. При успехе результат 0. Это подключение к службе, не доказательство ассоциации с точкой доступа. Источник свойства ready и фактические состояния на книге не установлены.

## Повтор без запуска ELF

Последние строки — модель первого совпадения (None — нет): допуск к открытию каналов, число задержек до него или отказа, без отдельной задержки перед attach.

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
for p,q in [(0x3238,0x30ac+146),(0x323c,0x30ba),(0x3240,0x30c8+185),(0x3244,0x30ce),(0x3240,0x30c8+210),(0x3264,0x313a),(0x3268,0x313c),(0x326c,0x3156)]:print(hex(p),z(u(p)+q))
assert u(0x322c)==100000 and u(0x3270)+0x3174==0x531c
for p,q in [(0x3080,0x322c)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[p:q],p):
  t=i.op_str
  if i.mnemonic=='blx':
   x=int(t[1:],16);t+=' '+str(rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)])
  print('%x'%i.address,i.mnemonic,t)
def poll(first):
 r=150;waits=0
 while r:
  r-=1
  if first==150-r:return r>0,waits
  waits+=1
 return False,waits
for k in range(1,151):assert poll(k)==(k<150,k-1)
for k in (1,149,150,None):print(k,poll(k))
PY
~~~

~~~text
0x3238 b'init.svc.wpa_supplicant'
0x323c b'running'
0x3240 b'wpa_supplicant.interface'
0x3244 b'ready'
0x3240 b'/data/system/wpa_supplicant'
0x3264 b'wifi.interface'
0x3268 b'wlan0'
0x326c b'%s/%s'
3080 ldr r3, [pc, #0x1ac]
3082 movs r1, #0
3084 ldr r2, [pc, #0x1ac]
3086 add r3, pc
3088 push.w {r4, r5, r6, r7, r8, sb, sl, lr}
308c sub sp, #0x168
308e ldr r4, [r3, r2]
3090 add.w r8, sp, #0x108
3094 movs r2, #0x5c
3096 mov r0, r8
3098 mov sl, r4
309a ldr r3, [r4]
309c str r3, [sp, #0x164]
309e blx #0x1a8c b'memset'
30a2 ldr r0, [pc, #0x194]
30a4 mov r1, r8
30a6 movs r2, #0
30a8 add r0, pc
30aa adds r0, #0x92
30ac blx #0x1a10 b'property_get'
30b0 cbz r0, #0x30ce
30b2 ldr r1, [pc, #0x188]
30b4 mov r0, r8
30b6 add r1, pc
30b8 blx #0x1b10 b'strcmp'
30bc cbnz r0, #0x30ce
30be ldr r4, [pc, #0x180]
30c0 movs r6, #0x96
30c2 ldr r7, [pc, #0x180]
30c4 add r4, pc
30c6 add.w sb, r4, #0xb9
30ca add r7, pc
30cc b #0x30fa
30ce ldr r1, [pc, #0x178]
30d0 movs r0, #6
30d2 ldr r2, [pc, #0x178]
30d4 add r1, pc
30d6 add r2, pc
30d8 b #0x310e
30da mov r0, sb
30dc mov r1, r8
30de movs r2, #0
30e0 blx #0x1a10 b'property_get'
30e4 cbz r0, #0x30f4
30e6 mov r0, r8
30e8 mov r1, r7
30ea movs r2, #5
30ec blx #0x1908 b'strncmp'
30f0 mov r5, r0
30f2 cbz r0, #0x3100
30f4 ldr r0, [pc, #0x134]
30f6 blx #0x1890 b'usleep'
30fa subs r6, #1
30fc bhs #0x30da
30fe b #0x3104
3100 cmp r6, #0
3102 bgt #0x311a
3104 ldr r1, [pc, #0x148]
3106 movs r0, #3
3108 ldr r2, [pc, #0x148]
310a add r1, pc
310c add r2, pc
310e add r3, sp, #0x108
3110 blx #0x1980 b'__android_log_print'
3114 mov.w r0, #-1
3118 b #0x3218
311a ldr r1, [pc, #0x13c]
311c mov r3, r6
311e ldr r2, [pc, #0x13c]
3120 movs r0, #3
3122 add r1, pc
3124 ldr r6, [pc, #0x138]
3126 add r2, pc
3128 adds r4, #0xd2
312a blx #0x1980 b'__android_log_print'
312e ldr r0, [pc, #0x134]
3130 ldr r2, [pc, #0x134]
3132 add r6, pc
3134 mov r1, r6
3136 add r0, pc
3138 add r2, pc
313a blx #0x1a10 b'property_get'
313e mov r0, r4
3140 mov r1, r5
3142 blx #0x198c b'access'
3146 cbnz r0, #0x315c
3148 ldr r2, [pc, #0x120]
314a add r0, sp, #8
314c mov.w r1, #0x100
3150 mov r3, r4
3152 add r2, pc
3154 str r6, [sp]
3156 blx #0x1950 b'snprintf'
315a b #0x3168
315c add r0, sp, #8
315e mov r1, r6
3160 mov.w r2, #0x100
3164 blx #0x1884 b'strlcpy'
3168 add r0, sp, #8
316a ldr r4, [pc, #0x104]
316c blx #0x1a04 b'wpa_ctrl_open'
3170 add r4, pc
3172 str r0, [r4, #0x5c]
3174 cbnz r0, #0x3194
3176 blx #0x1b34 b'__errno'
317a ldr r0, [r0]
317c blx #0x1b70 b'strerror'
3180 ldr r1, [pc, #0xf0]
3182 ldr r2, [pc, #0xf4]
3184 add r3, sp, #8
3186 add r1, pc
3188 add r2, pc
318a str r0, [sp]
318c movs r0, #6
318e blx #0x1980 b'__android_log_print'
3192 b #0x3114
3194 add r0, sp, #8
3196 blx #0x1a04 b'wpa_ctrl_open'
319a mov r5, r0
319c str r0, [r4, #0x60]
319e cbnz r0, #0x31c6
31a0 blx #0x1b34 b'__errno'
31a4 ldr r0, [r0]
31a6 blx #0x1b70 b'strerror'
31aa ldr r1, [pc, #0xd0]
31ac ldr r2, [pc, #0xd0]
31ae add r3, sp, #8
31b0 add r1, pc
31b2 add r2, pc
31b4 str r0, [sp]
31b6 movs r0, #6
31b8 blx #0x1980 b'__android_log_print'
31bc ldr r0, [r4, #0x5c]
31be blx #0x19b0 b'wpa_ctrl_close'
31c2 str r5, [r4, #0x5c]
31c4 b #0x3114
31c6 ldr r0, [pc, #0x64]
31c8 blx #0x1890 b'usleep'
31cc ldr r0, [r4, #0x60]
31ce blx #0x1b40 b'wpa_ctrl_attach'
31d2 mov r5, r0
31d4 cbz r0, #0x3206
31d6 blx #0x1b34 b'__errno'
31da ldr r0, [r0]
31dc blx #0x1b70 b'strerror'
31e0 ldr r1, [pc, #0xa0]
31e2 ldr r2, [pc, #0xa4]
31e4 add r3, sp, #8
31e6 add r1, pc
31e8 add r2, pc
31ea str r0, [sp]
31ec movs r0, #6
31ee blx #0x1980 b'__android_log_print'
31f2 ldr r0, [r4, #0x60]
31f4 blx #0x19b0 b'wpa_ctrl_close'
31f8 ldr r0, [r4, #0x5c]
31fa blx #0x19b0 b'wpa_ctrl_close'
31fe movs r0, #0
3200 str r0, [r4, #0x60]
3202 str r0, [r4, #0x5c]
3204 b #0x3114
3206 ldr r1, [pc, #0x84]
3208 movs r0, #3
320a ldr r2, [pc, #0x84]
320c add r3, sp, #8
320e add r1, pc
3210 add r2, pc
3212 blx #0x1980 b'__android_log_print'
3216 mov r0, r5
3218 ldr r1, [sp, #0x164]
321a ldr.w r3, [sl]
321e cmp r1, r3
3220 beq #0x3226
3222 blx #0x19f8 b'__stack_chk_fail'
3226 add sp, #0x168
3228 pop.w {r4, r5, r6, r7, r8, sb, sl, pc}
1 (True, 0)
149 (True, 148)
150 (False, 149)
None (False, 150)
~~~
