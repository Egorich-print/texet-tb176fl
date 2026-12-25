# Wi-Fi TB-176FL v1.0: запуск Realtek через USB

**WF1 — Android и ELF.** build.prop задаёт wlan0; libhardware_legacy.so содержит путь /system/lib/modules/wlan.ko. Это не трасса конкретного вызова Android. Модуль 2619 Б — обёртка: смещения относительно .text и релокации переходов к rockchip_wifi_init_module и rockchip_wifi_exit_module приведены ниже. Сам драйвер уже в ядре. Пустое depends= не означает автономность.

**WF2 — ядро, VA ARM.** rockchip_wifi_init_module C0646A1C печатает версию, вызывает wifi_activate_usb, rtw_suspend_lock_init, затем usb_register_driver(C090C700,0,…). Проверки статуса активации перед регистрацией нет. На C06578A0 в wifi_gpio_operate ненулевой результат gpio_request приводит к printk, но далее обе ветви сходятся на C06578B4. Следуют gpio_direction_output, __gpio_set_value, gpio_free и возврат 0. Сообщение не объясняет причину отказа и не доказывает физического переключения вывода.

**WF3 — архив, не новое включение.** research/boot/live/factory-boot-20261109.txt:62 упоминает RK29_PIN6_PB2; 299–302 — запуск, Realtek 8188EU 3.31_test и ошибка GPIO; 304–310 — USB 2-1 через usb20_host, high speed, Realtek 802.11n NIC **0BDA:8179**; 312–314 — регистрация rtl8188eu, сообщение efuse и NETDEV_UP для wlan0 с link is not ready. Это свидетельство обнаружения физического USB-устройства в том запуске, не подтверждение связи с точкой доступа. Номер вывода именно неудачного запроса не выведен в строке 302.

## Повтор статической части из корня проекта

~~~bash
python3 -B - <<'PY'
import sys,io,hashlib
from unittest.mock import patch
from pathlib import Path
sys.path[:0]=['tools/kernel-recover','scratch/oem-full-20261220/libindex'];from ext3 import Ext3
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x1053e40);s=f.read(145369088)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(s)=='d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2'
with patch('builtins.open',return_value=io.BytesIO(s)):fs=Ext3('system')
import struct,capstone as c,re,zipfile
get=lambda path:fs.read(fs.inode(fs.lookup(path)))
b=get('lib/modules/wlan.ko');print(len(b),sha(b));assert sha(b)=='4e123a6f1193d2c9a3f68589955c38a8437ee4a035007bb6e832741f4067ae6c'
assert b'wifi.interface=wlan0' in get('build.prop').splitlines() and b'/system/lib/modules/wlan.ko' in get('lib/libhardware_legacy.so')
U=lambda x:struct.unpack_from('<I',b,x)[0]
S=[struct.unpack_from('<10I',b,U(32)+40*j) for j in range(struct.unpack_from('<H',b,48)[0])]
def sec(h):return b[h[4]:h[4]+h[5]]
def st(x,j):return x[j:x.index(bytes(1),j)].decode()
H={st(sec(S[struct.unpack_from('<H',b,50)[0]]),h[0]):h for h in S};sym=sec(H['.symtab']);strings=sec(H['.strtab']);names=[]
for j in range(0,len(sym),16):
 a0,x,z=struct.unpack_from('<III',sym,j);n=st(strings,a0);names.append(n)
 if n in ('init_module','cleanup_module','wifi_launcher_init','wifi_launcher_exit'):print(n,hex(x),z)
for off,t in struct.iter_unpack('<II',sec(H['.rel.text'])):
 if names[t>>8].startswith('rockchip_'):print(hex(off),t&255,names[t>>8],sec(H['.text'])[off:off+4].hex())
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
for x,n in sy.items():
 if n.startswith('__ksymtab_rockchip_wifi_'):print(hex(x),n,hex(u(x)))
for x,y in [(0xc0646a1c,0xc0646a60),(0xc0657808,0xc0657824),(0xc0657898,0xc06578dc)]:
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=ins.op_str;print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
for x in [lit(0xc06578ac),0xc0896648,0xc089668c,u(0xc090c700)]:print(hex(x),b[x-v:x-v+90].split(bytes(1))[0])
print(sy.get(u(0xc090c704)))
PY
~~~

~~~text
2619 4e123a6f1193d2c9a3f68589955c38a8437ee4a035007bb6e832741f4067ae6c
wifi_launcher_exit 0x0 48
wifi_launcher_init 0x30 48
cleanup_module 0x0 48
init_module 0x30 48
0x24 29 rockchip_wifi_exit_module feffffea
0x54 29 rockchip_wifi_init_module feffffea
0xc08a58c8 __ksymtab_rockchip_wifi_exit_module 0xc06469e4
0xc08a58d0 __ksymtab_rockchip_wifi_init_module 0xc0646a1c
0xc08a58d8 __ksymtab_rockchip_wifi_shutdown 0xc0657908
0xc0646a1c push {r4, lr}
0xc0646a20 movw r0, #0x6648
0xc0646a24 movt r0, #0xc089
0xc0646a28 movw r1, #0x668c
0xc0646a2c movt r1, #0xc089
0xc0646a30 bl printk
0xc0646a34 bl wifi_activate_usb
0xc0646a38 bl rtw_suspend_lock_init
0xc0646a3c movw r0, #0xc700
0xc0646a40 movt r0, #0xc090
0xc0646a44 mov r3, #1
0xc0646a48 str r3, [r0, #0x6c]
0xc0646a4c mov r1, #0
0xc0646a50 movw r2, #0x6698
0xc0646a54 movt r2, #0xc089
0xc0646a58 bl usb_register_driver
0xc0646a5c pop {r4, pc}
0xc0657808 push {r4, lr}
0xc065780c mov r0, #5
0xc0657810 bl wifi_turn_on_card
0xc0657814 mov r0, #0x64
0xc0657818 bl msleep
0xc065781c mov r0, #0
0xc0657820 pop {r4, pc}
0xc0657898 ldrh r0, [r4, #0xa]
0xc065789c mov r1, #0
0xc06578a0 bl gpio_request
0xc06578a4 cmp r0, #0
0xc06578a8 beq #0xc06578b4
0xc06578ac ldr r0, [pc, #0x28]
0xc06578b0 bl printk
0xc06578b4 ldrh r0, [r4, #0xa]
0xc06578b8 mov r1, r5
0xc06578bc bl gpio_direction_output
0xc06578c0 ldrh r0, [r4, #0xa]
0xc06578c4 mov r1, r5
0xc06578c8 bl __gpio_set_value
0xc06578cc ldrh r0, [r4, #0xa]
0xc06578d0 bl gpio_free
0xc06578d4 mov r0, #0
0xc06578d8 pop {r4, r5, r6, pc}
0xc0897638 b'Request GPIO for WIFI POWER error!\n'
0xc0896648 b'Realtek 8188EU USB WiFi driver (Powered by Rockchip,Ver %s) init.\n'
0xc089668c b'3.31_test'
0xc08966a0 b'rtl8188eu'
rtw_drv_init
~~~
