# USB и зарядка: два чтения VBUS и флаг накопителя

Статика оригинального ядра, ARM VA − C0408000 = смещение в ядре. Локальные Evidence IDs. Продолжение [VB2](usb-vbus-suspend.md) и [анализа питания](power.md).

**MC1.** get_msc_connect_flag C067EA4C читает слово C11BD6EC. Ветвь do_set_config C067FDC8–FDDC приводит его к 1, fsg_function_disable C067F02C и F048–F054 к 0. Не путать с соседним байтом +8. usb_get_property C067EA5C–EA74 для номера 4 копирует то же слово в выход и возвращает 0, иначе −22. Это состояние функции накопителя, не измерение VBUS и не подтверждение обмена файлами.

**MC2.** rk29_adc_battery_get_charge_level C069287C–2970. Первое чтение C06928A0 различает только ноль и неноль. При ненуле C06928AC читает MSC. Ненулевой MSC: запрос уровня 2, целевой GPIO216=0, счётчик +DC не меняется. Нулевой MSC: целевой GPIO216=1, счётчик увеличивается. Пока результат ≤4, вызова установки уровня нет. При >4 записывается 6 и вызывается act8931_charge_charge_level_set(4). Поэтому после четырёх опросов без MSC два опроса с MSC не отменяют накопленное: следующий без MSC уже запрашивает 4. При сохранении условий запрос повторяется. Это вызовы, не секунды и не измеренный ток.

**MC3.** Только при первом нуле C0692920 сбрасывает счётчик, C0692924 повторяет чтение. Ровно 2 во втором чтении даёт уровень 4 и возврат 1, иначе уровень 1 и возврат 0. Эта ветвь проверяет GPIO129, а не 216. При неизменном статусе специальный случай 0→2 невозможен. Наличие такого сравнения не доказывает, что изменение между чтениями происходит на устройстве. Статус 2 сам по себе не идентифицирует сетевой адаптер.

Проверка из корня: выборка инструкций и отдельная модель для счётчика 0…6 без сторонних записей. Столбцы модели: MSC, новый счётчик, запрос уровня (None — нет вызова), возврат функции.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert all(u(p)==0xc11bd6ec for p in (0xc067ea58,0xc067ea78,0xc067f070,0xc067fe18))
for p,q in [(0xc067ea4c,0xc067ea58),(0xc067ea5c,0xc067ea78),(0xc067f024,0xc067f068),(0xc067fdc8,0xc067fdf0),(0xc069287c,0xc0692974)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:q-v],p):
  if i.mnemonic=='strne' or '#0xdc' in i.op_str or i.op_str in ('#0xc0674c8c','#0xc067ea4c'):print(hex(i.address),i.mnemonic,i.op_str)
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
def step(n,s,m,t=None):
 if not s:return 0,4 if t==2 else 1,int(t==2)
 if m:return n,2,1
 return (6,4,1) if n+1>4 else (n+1,None,1)
for n in range(7):
 for m in (0,1):assert step(n,1,m)==step(n,2,m)
n=0
for m in [0,0,0,0,1,1,0,0]:
 n,l,r=step(n,2,m);print(m,n,l,r)
assert [step(6,0,0,t) for t in range(3)]==[(0,1,0),(0,1,0),(0,4,1)]
PY
~~~

~~~text
0xc067f054 strne r4, [r3]
0xc067fddc strne r2, [r3]
0xc06928a0 bl #0xc0674c8c
0xc06928ac bl #0xc067ea4c
0xc06928b8 ldr r3, [r5, #0xdc]
0xc06928c0 str r3, [r5, #0xdc]
0xc06928d4 str r3, [r5, #0xdc]
0xc0692920 str r4, [r5, #0xdc]
0xc0692924 bl #0xc0674c8c
0 1 None 1
0 2 None 1
0 3 None 1
0 4 None 1
1 4 2 1
1 4 2 1
0 6 4 1
0 6 4 1
~~~
