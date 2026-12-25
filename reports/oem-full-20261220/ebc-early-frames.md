# EBC: ранний запуск до проверки батареи и рабочего потока

Уточнение [EBV1](ebc-battery-start.md). ARM VA минус C0408000 даёт смещение в ядре. Локальные Evidence IDs. Наличие раннего пути не доказывает обновления панели.

**ES1.** В rk29_ebc_probe обе функции C05A5520 и 5528 возвращают 1 (is_need_show_lowpower_pic и support_bootup_ani). На пути после boot_ani_init с результатом не −1 C05A44DC–4504 получает дескриптор, задаёт режим 5 и вызывает добавление в очередь. Затем 4508 отдельно вызывает rk29_adc_battery_get_bat_vol (GPIO0≠0 и среднее <3600 мВ). Это раньше защитной проверки 47F8 и не её сохранённый результат.

**ES2.** При положительном результате 4520–455C берёт ещё один слот. boot_ani_get_low_power_frame (8880–8958) ищет с конца списка +74h запись с полем +10h=1. При совпадении вызывает C05A8644, на успехе записывает режим 3. При отсутствии совпадения возвращает −1. Вызывающий код 4534–455C не проверяет возврат, выставляет флаг sp+14h и записывает режим **1** поверх поля +0Ch перед добавлением. Следовательно, флаг подтверждает выбор ветви, а не получение изображения. На другом пути флаг равен нулю. Далее 456C вызывает boot_ani_low_power_frame_rm.

**ES3.** Цикл 45A0 получает дескриптор и при ненулевых нём и поле +4 включает тактирование, назначает текущий буфер и вызывает ebc_register_update на 4634. При нулевом результате 4650 напрямую вызывает ebc_frame_start. Далее возможное ожидание C0903C60 (включая выход по сигналу), удаление из очереди на 470C, условный возврат предыдущего буфера и повтор. При ошибке обновления регистров переход к удалению без запуска. Это не обработка потоком Android и не работа ещё не созданного ebc_thread.

**ES4.** При выходе из цикла и ненулевом флаге 4794–47F4 получает слот, заполняет FF по длине +10h при ненулевой длине, задаёт режим **3** и пытается добавить его в очередь. При нулевом флаге этот этап пропускается. Обе ветви сходятся на 47F8; только после возврата из защиты следует создание ebc_thread. Поэтому поздняя заливка не является ни первым кадром, ни самой картинкой предупреждения. Успех постановки, исходные пиксели предупреждения и фактический показ не установлены.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
u5=lambda x:u(0xc05a0000+x)
assert [u5(x) for x in (0x5520,0x5528)]==[0xe3a00001]*2
assert [u5(x)&255 for x in (0x44e4,0x453c,0x47e4)]==[5,1,3]
for x,y in [(0x4488,0x4570),(0x45a0,0x4654),(0x4708,0x481c),(0x8880,0x895c)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x198000+x:0x198000+y],0xc05a0000+x):
  if i.mnemonic=='bl':print(hex(i.address),sy.get(int(i.op_str[1:],16),i.op_str))
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~

~~~text
0xc05a4488 support_bootup_ani
0xc05a4494 boot_ani_init
0xc05a44d0 printk
0xc05a44dc ebc_empty_buf_get
0xc05a4504 ebc_add_to_dsp_buf_list
0xc05a4508 rk29_adc_battery_get_bat_vol
0xc05a4514 is_need_show_lowpower_pic
0xc05a4520 ebc_empty_buf_get
0xc05a4530 boot_ani_get_low_power_frame
0xc05a455c ebc_add_to_dsp_buf_list
0xc05a456c boot_ani_low_power_frame_rm
0xc05a45a0 ebc_dsp_buf_get
0xc05a45c8 msecs_to_jiffies
0xc05a45d8 mod_timer
0xc05a45f8 ebc_clocks_enable
0xc05a4634 ebc_register_update
0xc05a4650 ebc_frame_start
0xc05a470c ebc_remove_from_dsp_buf_list
0xc05a4748 printk
0xc05a4758 printk
0xc05a4760 ebc_buf_release
0xc05a47a0 is_need_show_lowpower_pic
0xc05a47ac ebc_empty_buf_get
0xc05a47c8 memset
0xc05a47f4 ebc_add_to_dsp_buf_list
0xc05a47f8 rk29_adc_ebc_battery_check
0xc05a4808 kthread_create
0xc05a4818 wake_up_process
0xc05a88c8 buf_list_get
0xc05a88f4 printk
0xc05a8904 printk
0xc05a8930 boot_ani_get_frame
~~~
