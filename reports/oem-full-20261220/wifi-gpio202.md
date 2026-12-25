# TB-176FL — GPIO202 в ранней инициализации и питании Wi-Fi

**WG1.** В machine_rk29_board_init (VA ядра C040E320–E358) запрашивается 0xCA = 202 = 6×32 + 8 + 2, RK29_PIN6_PB2. Отрицательный ответ gpio_request уводит на C040E380. Иначе gpio_direction_output(202,1), затем __gpio_get_value(202) → printk. В research/boot/live/factory-boot-20261109.txt:62 напечатано .[    0.089072] --shy 8188 wifi  RK29_PIN6_PB2 init  1--.. Единица — возвращённое чтением значение, не код запроса. В этом фрагменте освобождения вывода нет.

**WG2.** Оба пути [драйвера](wifi-launcher.md) собирают адрес C090CDFC. Поле +0 равно 1 (обычный GPIO), +2 равно 0 (пропуск настройки mux), +Ah равно 202, +Ch равно 0. На C065786C–7878 при аргументе 1 берётся +Ch, иначе 1 минус +Ch. Таким образом, программно включение активно низким уровнем. Название wifi_turn_on_rtl8192c_card не меняет USB-идентификацию RTL8188EU.

| Путь | Запрос GPIO202 | Вызовы msleep, мс |
|---|---:|---|
| wifi_activate_usb → wifi_turn_on_card → wifi_turn_on_rtl8192c_card | 0 | 1000 при ненулевом первом поле, затем 100 во внешней функции |
| wifi_deactivate_usb → wifi_turn_off_card | 1 | 5, затем 100 во внешней функции |
| rockchip_wifi_shutdown → wifi_turn_off_card | 1 | 5 внутри выключения, без внешнего вызова на 100 |

**WG3.** Повторный запрос того же вывода согласуется с ошибкой на строке 302 архива. Код не печатает errno и не доказывает непрерывное владение GPIO между двумя вызовами. Даже после ошибки следуют попытки установки направления, записи и gpio_free. Задержки — аргументы функций, не измерения. Реальный уровень на контакте модуля и устройство цепи питания не установлены.

## Повтор из корня проекта, только чтение OEM

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
def lit(p):return u(p+8+(u(p)&4095))
def imm(p):return (u(p)&4095)|((u(p)>>4)&0xf000)
def ptr(p):return imm(p)|(imm(p+4)<<16)
D=ptr(0xc0657924);assert D==ptr(0xc06578e4)==0xc090cdfc
fields=struct.unpack_from('<HHIHHH',b,D-v);print(hex(D),fields);assert fields==(1,0,0,0,202,0)
assert fields[4]==6*32+8+2==(u(0xc040e320)&255)
for p in (0xc040e324,0xc040e354,0xc06578ac):
 x=lit(p);print(hex(x),b[x-v:x-v+90].split(bytes(1))[0])
for x,y in [(0xc040e320,0xc040e35c),(0xc0657808,0xc065783c),(0xc065783c,0xc06578dc),(0xc06578e0,0xc0657968)]:
 for ins in c.Cs(c.CS_ARCH_ARM,0).disasm(b[x-v:y-v],x):
  t=ins.op_str;print(hex(ins.address),ins.mnemonic,sy.get(int(t[1:],16),t) if t.startswith('#0x') else t)
PY
~~~

~~~text
0xc090cdfc (1, 0, 0, 0, 202, 0)
0xc0863225 b'GPIO_WIFI_POWER'
0xc0863266 b'--shy 8188 wifi  RK29_PIN6_PB2 init  %d--\n'
0xc0897638 b'Request GPIO for WIFI POWER error!\n'
0xc040e320 mov r0, #0xca
0xc040e324 ldr r1, [pc, #0x94]
0xc040e328 bl gpio_request
0xc040e32c cmp r0, #0
0xc040e330 movlt r2, #0xca
0xc040e334 ldrlt r0, [pc, #0x88]
0xc040e338 blt #0xc040e380
0xc040e33c mov r1, #1
0xc040e340 mov r0, #0xca
0xc040e344 bl gpio_direction_output
0xc040e348 mov r0, #0xca
0xc040e34c bl __gpio_get_value
0xc040e350 mov r1, r0
0xc040e354 ldr r0, [pc, #0x6c]
0xc040e358 bl printk
0xc0657808 push {r4, lr}
0xc065780c mov r0, #5
0xc0657810 bl wifi_turn_on_card
0xc0657814 mov r0, #0x64
0xc0657818 bl msleep
0xc065781c mov r0, #0
0xc0657820 pop {r4, pc}
0xc0657824 push {r4, lr}
0xc0657828 bl wifi_turn_off_card
0xc065782c mov r0, #0x64
0xc0657830 bl msleep
0xc0657834 mov r0, #0
0xc0657838 pop {r4, pc}
0xc065783c push {r4, r5, r6, lr}
0xc0657840 mov r4, r0
0xc0657844 mov r5, r1
0xc0657848 ldrh r3, [r0]
0xc065784c cmp r3, #0
0xc0657850 beq #0xc06578d4
0xc0657854 ldrh r3, [r0, #2]
0xc0657858 cmp r3, #1
0xc065785c bne #0xc065786c
0xc0657860 ldr r0, [r0, #4]
0xc0657864 ldrh r1, [r4, #8]
0xc0657868 bl rk29_mux_api_set
0xc065786c cmp r5, #1
0xc0657870 ldrheq r5, [r4, #0xc]
0xc0657874 ldrhne r5, [r4, #0xc]
0xc0657878 rsbne r5, r5, #1
0xc065787c ldrh r3, [r4]
0xc0657880 cmp r3, #2
0xc0657884 bne #0xc0657898
0xc0657888 ldrb r0, [r4, #0xa]
0xc065788c uxtb r1, r5
0xc0657890 bl wifi_extgpio_operation
0xc0657894 b #0xc06578d4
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
0xc06578e0 push {r4, lr}
0xc06578e4 movw r0, #0xcdfc
0xc06578e8 movt r0, #0xc090
0xc06578ec mov r1, #0
0xc06578f0 bl wifi_gpio_operate
0xc06578f4 mov r0, #5
0xc06578f8 bl msleep
0xc06578fc bl wifi_turn_off_callback
0xc0657900 mov r0, #0
0xc0657904 pop {r4, pc}
0xc0657908 push {r4, lr}
0xc065790c movw r0, #0x765c
0xc0657910 movt r0, #0xc089
0xc0657914 bl printk
0xc0657918 bl wifi_turn_off_card
0xc065791c pop {r4, pc}
0xc0657920 push {r4, lr}
0xc0657924 movw r4, #0xcdfc
0xc0657928 movt r4, #0xc090
0xc065792c mov r0, r4
0xc0657930 mov r1, #1
0xc0657934 bl wifi_gpio_operate
0xc0657938 ldrh r3, [r4]
0xc065793c cmp r3, #0
0xc0657940 beq #0xc065794c
0xc0657944 mov r0, #0x3e8
0xc0657948 bl msleep
0xc065794c mov r0, #0
0xc0657950 pop {r4, pc}
0xc0657954 push {r4, lr}
0xc0657958 bl wifi_turn_on_callback
0xc065795c bl wifi_turn_on_rtl8192c_card
0xc0657960 mov r0, #0
0xc0657964 pop {r4, pc}
~~~
