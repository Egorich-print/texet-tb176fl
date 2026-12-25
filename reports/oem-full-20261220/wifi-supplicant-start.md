# Клиентский Wi-Fi: запуск wpa_supplicant

**WPSU1.** В init.rk29board.rc:56–57 объявлена служба /system/bin/wpa_supplicant с -Dwext, -iwlan0 и -c/data/misc/wifi/wpa_supplicant.conf. Это отдельная привязка к wlan0, помимо [проверки драйвера](wifi-client-ready.md).

**WPSU2.** В libhardware_legacy.so (VA Thumb) wifi_start_supplicant на 2E7C читает init.svc.wpa_supplicant. Если уже running, возвращает 0 без повторного запуска. Иначе отрицательный результат помощника 2CB4 ведёт к −1. После успешной подготовки идут wpa_ctrl_cleanup, поиск свойства и сохранение слова +20h (либо 0 при отсутствии записи), затем property_set(ctl.start,wpa_supplicant) на 2EDE. Возврат property_set не проверяется. После sched_yield начинается опрос.

**WPSU3.** До 200 попыток. Для running успех без проверки изменения слова, в том числе на 200-й попытке. Если ответ не running, то stopped вызывает ранний отказ только при отличии слова +20h от исходного. Иначе опрос продолжается; при отсутствии записи повторяется её поиск. За каждую нерешённую попытку запрашивается usleep(100000). Исчерпание даёт −1 (200 задержек, номинально 20 с). В отличие от проверки wlan0 здесь нет дополнительного требования положительного остатка счётчика при совпадении. Это состояние службы, не подтверждение подключения управляющего сокета или сети.

## Повтор без запуска OEM

Последние три строки — модель единичного события на указанной попытке при остальных неопределённых ответах: (номер, статус, изменение слова) → (возврат, число задержек).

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
for p,q in [(0x2f88,0x2e7c+146),(0x2f8c,0x2e8a),(0x2fa4,0x2ed8+170),(0x2fa8,0x2ede),(0x2fb0,0x2ee6),(0x2fb4,0x2f34)]:print(hex(p),z(u(p)+q))
assert u(0x2f7c)==100000
for p,q in [(0x2e54,0x2f7a)]:
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[p:q],p):
  t=i.op_str
  if i.mnemonic=='blx':
   x=int(t[1:],16);t+=' '+str(rel[x+8+((u(x+4)&255)<<12)+(u(x+8)&4095)])
  print('%x'%i.address,i.mnemonic,t)
sha=lambda b:hashlib.sha256(b).hexdigest()
import gzip
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x57fe40);r=gzip.decompress(f.read(669120))
assert sha(r)=='0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132'
p=count=0
def check(n,x):
 if n=='init.rk29board.rc':print(x.splitlines()[55:64])
while True:
 assert r[p:p+6]==b'070701';z=int(r[p+54:p+62],16);k=int(r[p+94:p+102],16);n=r[p+110:p+109+k].decode();p=(p+110+k+3)&~3
 if n=='TRAILER!!!':break
 check(n,r[p:p+z]);p=(p+z+3)&~3
def model(k,status,changed):
 for j in range(1,201):
  if j==k:
   if status=='running':return 0,j-1
   if status=='stopped' and changed:return -1,j-1
 return -1,200
for j in range(1,201):
 assert model(j,'running',False)==(0,j-1)
 assert model(j,'stopped',True)==(-1,j-1)
for case in [(200,'running',False),(1,'stopped',True),(1,'stopped',False)]:print(case,model(*case))
PY
~~~

~~~text
0x2f88 b'init.svc.wpa_supplicant'
0x2f8c b'running'
0x2fa4 b'wpa_supplicant'
0x2fa8 b'ctl.start'
0x2fb0 b'running'
0x2fb4 b'stopped'
2e54 ldr r3, [pc, #0x128]
2e56 movs r1, #0
2e58 ldr r2, [pc, #0x128]
2e5a add r3, pc
2e5c push.w {r4, r5, r6, r7, r8, sb, sl, fp, lr}
2e60 sub sp, #0x64
2e62 ldr r4, [r3, r2]
2e64 mov r0, sp
2e66 movs r2, #0x5c
2e68 mov fp, r4
2e6a ldr r3, [r4]
2e6c str r3, [sp, #0x5c]
2e6e blx #0x1a8c b'memset'
2e72 ldr r0, [pc, #0x114]
2e74 mov r1, sp
2e76 movs r2, #0
2e78 add r0, pc
2e7a adds r0, #0x92
2e7c blx #0x1a10 b'property_get'
2e80 cbz r0, #0x2e9c
2e82 ldr r1, [pc, #0x108]
2e84 mov r0, sp
2e86 add r1, pc
2e88 blx #0x1b10 b'strcmp'
2e8c mov r5, r0
2e8e cbnz r0, #0x2e9c
2e90 ldr r1, [pc, #0xfc]
2e92 movs r0, #3
2e94 ldr r2, [pc, #0xfc]
2e96 add r1, pc
2e98 add r2, pc
2e9a b #0x2f60
2e9c bl #0x2cb4
2ea0 cmp r0, #0
2ea2 bge #0x2eb0
2ea4 ldr r1, [pc, #0xf0]
2ea6 movs r0, #6
2ea8 ldr r2, [pc, #0xf0]
2eaa add r1, pc
2eac add r2, pc
2eae b #0x2f42
2eb0 blx #0x1b7c b'wpa_ctrl_cleanup'
2eb4 ldr r0, [pc, #0xe8]
2eb6 add r0, pc
2eb8 adds r0, #0x92
2eba blx #0x1860 b'__system_property_find'
2ebe mov r4, r0
2ec0 cbz r0, #0x2ec8
2ec2 ldr.w r8, [r0, #0x20]
2ec6 b #0x2eca
2ec8 mov r8, r0
2eca ldr r1, [pc, #0xd8]
2ecc movs r5, #0xc8
2ece ldr r0, [pc, #0xd8]
2ed0 ldr.w sl, [pc, #0xd8]
2ed4 add r1, pc
2ed6 ldr r6, [pc, #0xd8]
2ed8 adds r1, #0xaa
2eda add r0, pc
2edc add sl, pc
2ede blx #0x18fc b'property_set'
2ee2 add r6, pc
2ee4 blx #0x19a4 b'sched_yield'
2ee8 ldr.w sb, [pc, #0xc8]
2eec add.w sl, sl, #0x92
2ef0 b #0x2f52
2ef2 cbnz r4, #0x2efe
2ef4 mov r0, sl
2ef6 blx #0x1860 b'__system_property_find'
2efa mov r4, r0
2efc cbz r0, #0x2f4c
2efe movs r1, #0
2f00 mov r2, sp
2f02 mov r0, r4
2f04 blx #0x1a1c b'__system_property_read'
2f08 mov r0, sp
2f0a mov r1, r6
2f0c blx #0x1b10 b'strcmp'
2f10 mov r7, r0
2f12 cbnz r0, #0x2f26
2f14 ldr r1, [pc, #0xa0]
2f16 movs r0, #3
2f18 ldr r2, [pc, #0xa0]
2f1a mov r5, r7
2f1c add r1, pc
2f1e add r2, pc
2f20 blx #0x1980 b'__android_log_print'
2f24 b #0x2f64
2f26 ldr r0, [r4, #0x20]
2f28 cmp r0, r8
2f2a beq #0x2f4c
2f2c mov r1, sb
2f2e mov r0, sp
2f30 add r1, pc
2f32 blx #0x1b10 b'strcmp'
2f36 cbnz r0, #0x2f4c
2f38 ldr r1, [pc, #0x84]
2f3a adds r0, #6
2f3c ldr r2, [pc, #0x84]
2f3e add r1, pc
2f40 add r2, pc
2f42 blx #0x1980 b'__android_log_print'
2f46 mov.w r5, #-1
2f4a b #0x2f64
2f4c ldr r0, [pc, #0x2c]
2f4e blx #0x1890 b'usleep'
2f52 subs r5, #1
2f54 bhs #0x2ef2
2f56 ldr r1, [pc, #0x70]
2f58 movs r0, #3
2f5a ldr r2, [pc, #0x70]
2f5c add r1, pc
2f5e add r2, pc
2f60 blx #0x1980 b'__android_log_print'
2f64 ldr r1, [sp, #0x5c]
2f66 mov r0, r5
2f68 ldr.w r3, [fp]
2f6c cmp r1, r3
2f6e beq #0x2f74
2f70 blx #0x19f8 b'__stack_chk_fail'
2f74 add sp, #0x64
2f76 pop.w {r4, r5, r6, r7, r8, sb, sl, fp, pc}
[b'service wpa_supplicant /system/bin/wpa_supplicant \\', b'    -Dwext -iwlan0 -c/data/misc/wifi/wpa_supplicant.conf', b'#   we will start as root and wpa_supplicant will switch to user wifi', b'#   after setting up the capabilities required for WEXT', b'#   user wifi', b'#   group wifi inet keystore', b'    socket wpa_wlan0 dgram 660 wifi wifi', b'    disabled', b'    oneshot']
(200, 'running', False) (0, 199)
(1, 'stopped', True) (-1, 0)
(1, 'stopped', False) (-1, 200)
~~~
