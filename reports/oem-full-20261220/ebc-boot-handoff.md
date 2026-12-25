# От загрузочного кадра EBC к первому запросу буфера

Локальные Evidence IDs. ARM VA минус C0408000 = смещение в ядре, SHA-256 в проверке. Дополнение к [BN3](ebc-boot-once.md).

**BH1.** В probe C05A43AC–43DC таймер ctx+204h получает функцию rk29_ebc_bootup_timer и аргумент ctx. На 43E0–4418 для работы ctx+2BCh записывается ebc_bootup_work_fun, а очередь сохраняется в ctx+2CCh. На успешном пути после создания и пробуждения ebc_thread (4808–4824) probe проверяет support_bootup_ani (константа 1) и сам вызывает rk29_ebc_bootup_timer(ctx) на 4874. Код 3AD8–3AEC при ненулевой очереди вызывает queue_work. Это запрос исполнения, не синхронное копирование кадра.

**BH2.** Независимо от прямого вызова, при входе ebc_thread на 2C94–2CB8 переносит тот же таймер через msecs_to_jiffies(1000). Сам обработчик работы после успешного получения кадра также переносит его через get_bootup_logo_cycle, см. BN3. Это не три показа и не три разных таймера. Порядок исполнения потока и работы из статической трассы не следует. Обязательной паузы 1 с перед первой попыткой нет.

**BH3.** ebc_io_ctl вычитает 7000h и по таблице C05A4CA4 направляет команду 7000h на 4CB4. При включённой поддержке и ненулевой очереди выполняются del_timer (4CD8), boot_ani_deinit (4CDC), destroy_workqueue (4CE8), затем запись нуля в ctx+2CCh (4CF4). Только после этого вызывается ebc_empty_buf_get (4CF8). При нулевой очереди повторная очистка пропускается. 7003h входит в другую ветвь на 50A8. В [gralloc GC3](gralloc-mode-counter.md) запрос 7000h на смещении ELF 4E84 предшествует отправке 7001h на 4EEC.

Итак, уже запрос слота запускает завершение загрузочной анимации, а не успешная передача изображения. Это не доказывает личность первого клиента, отмену уже начатой работы, удаление готового кадра из очереди дисплея или смену изображения на стекле.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
u5=lambda x:u(0xc05a0000+x)
assert [u5(0x4ca4+4*i) for i in range(4)]==[0xc05a4cb4,0xc05a4e0c,0xc05a4fe4,0xc05a50a8]
assert u5(0x49b4)==0xc05a3ad8 and u5(0x49b8)==0xc05a3a04
assert u5(0x2ca4)==0xe3a00ffa and u5(0x5520+8)==0xe3a00001
for x,y in [(0x43ac,0x4424),(0x4808,0x4878),(0x2c94,0x2cbc),(0x3ad8,0x3af0),(0x4cb4,0x4cfc)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x198000+x:0x198000+y],0xc05a0000+x):
  if i.mnemonic in ('bl','b') and int(i.op_str[1:],16) in sy:print(hex(i.address),sy[int(i.op_str[1:],16)])
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0xc05a43bc init_timer_key
0xc05a43dc add_timer
0xc05a4410 __create_workqueue_key
0xc05a4808 kthread_create
0xc05a4818 wake_up_process
0xc05a4858 printk
0xc05a4864 support_bootup_ani
0xc05a4874 rk29_ebc_bootup_timer
0xc05a2c94 support_bootup_ani
0xc05a2cac msecs_to_jiffies
0xc05a2cb8 mod_timer
0xc05a3aec queue_work
0xc05a4cb4 support_bootup_ani
0xc05a4cd8 del_timer
0xc05a4cdc boot_ani_deinit
0xc05a4ce8 destroy_workqueue
0xc05a4cf8 ebc_empty_buf_get
~~~
