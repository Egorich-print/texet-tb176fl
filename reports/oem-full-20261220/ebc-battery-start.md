# Проверка напряжения при запуске EBC

Статика оригинального ядра, ARM VA − C0408000 = смещение в ядре. SHA-256 в проверке. Локальные Evidence IDs. Уточнение [P3](power.md) с учётом [BV1–3](battery-average.md).

**EBV1.** В rk29_ebc_probe на C05A47F4 вызван ebc_add_to_dsp_buf_list, на 47F8 — rk29_adc_ebc_battery_check. Следующая инструкция 47FC заменяет r0 адресом ebc_thread; 4808 вызывает kthread_create, результат которого уже проверяется перед wake_up_process. Для прохождения этого участка важен сам возврат из проверки, а не его числовой код. Нельзя считать вызов добавления кадра доказательством запуска потока или показа. В просмотренном ядре найден один прямой ARM-вызов этой проверки, не доказано её выполнение на каждом обновлении.

**EBV2.** C0692E54–2E88 каждый раз вызывает voltage_samples до чтения GPIO0. Результат 1 требует одновременно GPIO0≠0 и знакового среднего +D0h строго ниже 3600 мВ. При ровно 3600 возвращается 0. Ни процент +D4h, ни файл сохранения здесь не сравниваются. При первом положительном результате сохраняются чтения GPIO216 и 191, затем запрашивается 1 для обоих. C06937E4 ведёт сразу на повторную проверку 384C, без вызова задержки между ними. При нулевом повторном результате 3858–3870 запрашивает восстановление обоих значений. Сам voltage_samples вызывает get_charge_level, способный также управлять GPIO216; неизменность реальных уровней не предполагается.

**EBV3.** После второго положительного результата GPIO0 читается ещё раз. Если теперь не 1, цикл 383C–3848 выполняет 1000 вызовов __const_udelay до следующей проверки. Если 1, управление переходит к GPIO132. При чтении ровно 1 запрашивается 0 и вызывается act8931_device_shutdown. Если вызов вернулся или GPIO132 не был равен 1, после 100 вызовов задержки снова читается GPIO132, а не напряжение. В этом цикле нет видимого перехода к созданию потока. Это количества вызовов, не миллисекунды и не доказательство отключения питания.

**EBV4. Модель границы.** При GPIO0=1, без других вызовов, все n значений блока до конца первой проверки равны ADC 737 (3598 мВ), далее поступает 738 (3603 мВ). При n=1 вторая проверка получает 3600, при n=2…14 — ниже 3600, при n=15 начинает новый блок с 3603. Таким образом, даже одинаковая последняя пара отсчётов даёт разные решения. Из-за асинхронного ADC нет гарантии, что ко второй проверке вообще поступит новое значение. Модель не описывает реальные показания книги.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert sy[u(0xc05a49e0)]=='ebc_thread'
for p,q in [(0xc05a47f4,0xc05a481c),(0xc0692e54,0xc0692e8c),(0xc06937a4,0xc0693874)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:q-v],p):
  if i.mnemonic in ('bl','b') and int(i.op_str[1:],16) in sy:print(hex(i.address),sy[int(i.op_str[1:],16)])
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
mv=lambda raw:raw*500000//102400
assert min(x for x in range(1024) if mv(x)>=3600)==738
for n in range(1,16):
 first=[mv(737)]*n;second=(first if n<15 else [])+[mv(738)]
 print(n,sum(first)//n,sum(second)//len(second))
PY
~~~

~~~text
0xc05a47f4 ebc_add_to_dsp_buf_list
0xc05a47f8 rk29_adc_ebc_battery_check
0xc05a4808 kthread_create
0xc05a4818 wake_up_process
0xc0692e60 rk29_adc_battery_voltage_samples
0xc0692e68 __gpio_get_value
0xc06937a8 rk29_adc_battery_get_bat_vol
0xc06937b8 __gpio_get_value
0xc06937c4 __gpio_get_value
0xc06937d4 gpio_direction_output
0xc06937e0 gpio_direction_output
0xc06937ec __gpio_get_value
0xc0693800 __gpio_get_value
0xc0693818 __gpio_set_value
0xc0693820 act8931_device_shutdown
0xc069382c __const_udelay
0xc069383c __const_udelay
0xc069384c rk29_adc_battery_get_bat_vol
0xc0693860 gpio_direction_output
0xc0693870 gpio_direction_output
1 3598 3600
2 3598 3599
3 3598 3599
4 3598 3599
5 3598 3598
6 3598 3598
7 3598 3598
8 3598 3598
9 3598 3598
10 3598 3598
11 3598 3598
12 3598 3598
13 3598 3598
14 3598 3598
15 3598 3603
~~~
