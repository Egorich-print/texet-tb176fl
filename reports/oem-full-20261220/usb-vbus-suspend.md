# USB: почему снятие usb_pcd не гарантирует сон

Статика оригинального ядра teXet TB-176FL. Локальные Evidence IDs, ARM VA, смещение внутри ядра = VA − C0408000. SHA-256 в проверке. Продолжение [WS3](wake-suspend-work.md).

**VB1. Два независимых условия.** dwc_otg_pcd_init на C067533C–534C сохраняет P в C11BD6C0. C06753F0–53F8 инициализирует блокировку P+AE0 с именем usb_pcd (C0888B4A). Обёртки dwc_otg_msc_lock и dwc_otg_msc_unlock передают именно P+AE0 в wake_lock / wake_unlock. Это не show_advt_lock. dwc_vbus_status на C0674C8C читает не блокировку, а байт S=P[A6D] либо возвращает 0 при отсутствии P. В обработчике suspend C04835FC–3610 любой ненулевой S прерывает попытку сна.

**VB2. Источник состояния.** C06754AC–54D8 устанавливает callback таймера P+A70 на dwc_otg_pcd_check_vbus_timer с аргументом P, callback работы P+AA0 на dwc_phy_reconnect. C06754EC–550C при нулевом бите 0 слова +14h планирует таймер через 1600 тиков. Отдельно dwc_otg_pcd_start_cb на C0674EA8–4EC0 при нулевом бите 0 ставит P[A6C]=1, S=0 и вызывает старт таймера.

На C0675940–597C, обозначая чтение слова скобками, G=[[P+CC]+4], проверяется бит 19 слова [[G+4]] (UBFX 16,8; AND 8). Ниже N=P[A6F], E=P[A6E]. Смещения полей шестнадцатеричные.

- Бит 19 снят: C0675A48–5A5C записывает S=0, при N≠0 также N=0 и вызывает unlock. При P[A6C]=0 или 1 вызывает rk28_usb_suspend и назначает следующий опрос через 50 или 8 тиков соответственно.
- Бит установлен, S=0: C067598C–5994 вызывает lock и ставит S=1. Далее общий путь с S≠0 и N∈{1,2}: C06759B0–59DC выставляет бит 1 управляющего слова, записывает все единицы по смещению +14h и при E≠0 запрашивает повторное подключение. При S≠0, N=0 и E≠0 также запрашивается повторное подключение.
- Запрос на C06759F4–5A08: отложенная работа через 8 тиков, новый опрос через 200. C0675B4C–5B94 заново проверяет бит 19; если он остался установлен, увеличивает N, вызывает dwc_pcd_reset и сбрасывает бит 1. В остальных ветвях без переноса срока исходный интервал опроса 100 тиков. Это сроки таймеров, не измеренные задержки.
- **Бит установлен, S≠0, N=3:** C0675A0C–5A44 вызывает unlock, перечитывает и увеличивает N. При B=[[P+CC]] и ([B+440] & 0xC00)==0xC00, записывает S=2; иначе здесь нет записи в S. На этом пути нет присваивания S=0. Поэтому даже после снятия usb_pcd при отсутствии других изменений обработчик сна остановится на проверке USB.

Значение 2 не отождествляем с зарядным устройством или режимом передачи данных. Не доказаны фактическое состояние кабеля, успех постановки работы, число повторов на книге и запуск сна после отключения. Проверены конкретные ветви, не все возможные записи через другие указатели.

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert b[0xc0888b4a-v:][:8]==b'usb_pcd'+bytes(1)
for x,y in [(0x4c8c,0x4ca0),(0x4e94,0x4ecc),(0x53ec,0x53fc),(0x5484,0x5510),(0x5668,0x5670),(0x56d4,0x56dc),(0x593c,0x5abc),(0x5b4c,0x5b98)]:
 p=0xc0670000+x
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[p-v:p-v+y-x],p):
  t=i.op_str
  if i.mnemonic=='bl':t=sy[int(t[1:],16)]
  if '[pc, #' in t:
   q=u(i.address+8+(u(i.address)&4095));t+=' -> '+sy.get(q,hex(q))
  if i.mnemonic=='bl' or '#0xa6d' in t or i.address in (0xc06754ac,0xc06754c4,0xc0675a3c,0xc06753ec,0xc067549c):print(hex(i.address),i.mnemonic,t)
  # Для полной трассы: print(hex(i.address),i.mnemonic,t)
assert [n for n in range(256) if ((n-1)&255)<=1]==[1,2]
assert all((((x>>16)&255)&8)!=0 for x in [0x80000,0xffffffff])
PY
~~~

~~~text
0xc0674c98 ldrbne r0, [r0, #0xa6d]
0xc0674ebc strb r2, [r0, #0xa6d]
0xc0674ec0 bl dwc_otg_pcd_start_vbus_timer
0xc06753ec mov r1, r5
0xc06753f8 bl wake_lock_init
0xc067549c str r4, [r3, #0x60]
0xc06754a8 bl init_timer_key
0xc06754ac ldr r2, [pc, #0x88] -> dwc_otg_pcd_check_vbus_timer
0xc06754c4 ldr r2, [pc, #0x74] -> dwc_phy_reconnect
0xc06754e0 bl init_timer_key
0xc06754e8 strb r5, [r4, #0xa6d]
0xc067550c bl mod_timer
0xc067566c bl wake_unlock
0xc06756d8 bl wake_lock
0xc0675980 ldrb r3, [r0, #0xa6d]
0xc067598c bl dwc_otg_msc_lock
0xc0675994 strb r3, [r4, #0xa6d]
0xc06759fc bl schedule_delayed_work
0xc0675a18 bl dwc_otg_msc_unlock
0xc0675a3c moveq r3, #2
0xc0675a40 strbeq r3, [r4, #0xa6d]
0xc0675a4c strb r3, [r0, #0xa6d]
0xc0675a5c bl dwc_otg_msc_unlock
0xc0675a6c bl rk28_usb_suspend
0xc0675a88 bl rk28_usb_suspend
0xc0675aa0 bl add_timer
0xc0675b7c bl dwc_pcd_reset
~~~
