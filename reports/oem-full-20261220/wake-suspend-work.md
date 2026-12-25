# Повторное снятие блокировки и попытка сна

Статический анализ ядра из OEM IMG, SHA-256 и границы чтения в проверке ниже. Адреса ARM VA, смещение внутри ядра = VA − C0408000. Локальные Evidence IDs.

**WS1. Имя и активность.** В [UR1](wake-unlock-result.md) неизвестное имя даёт −22. Для известного имени важна другая ветвь. При создании записи C04839E0–39EC вызывает wake_lock_init для объекта +0x10 с типом 0. При снятии C0482B34–2B38 проверяет бит 0x200 только в подпрограмме статистики. При его отсутствии переход на C0482CB8, но после возврата в wake_unlock нет аналогичного выхода: C0483108 выделяет тип маской 15, C0483124–3164 очищает 0x600 и переставляет узел в начало списка C08F0AD8. Это выполняется и для уже неактивного корректного узла. Имя из дерева при этом не удаляется. Возврат длины не различает активное и повторное снятие.

**WS2. Решение для типа 0.** C0483170 вызывает has_wake_lock_locked(0). В C0482CCC–2DA4 обход начинается с C0950438. Узел без 0x400 даёт −1 сразу. Для временных блокировок рассматривается знаковая разность срока и текущего счётчика; истёкшие переносятся в неактивные, среди положительных остатков выбирается максимум.

| Результат | Действие wake_unlock |
|---|---|
| −1 | del_timer, без queue_work |
| >0 | mod_timer на текущий счётчик плюс остаток, без queue_work |
| 0 | del_timer, затем queue_work на C04831EC независимо от результата del_timer |

C04831E0–31EC: очередь из [C0950358], объект C08F0AE0, по +0xC лежит C04835F4 (suspend). Результат queue_work не проверяется. Повторный вызов не доказывает появления второй задачи.

**WS3. Что может остановить обработчик.** C04835FC вызывает dwc_vbus_status. В C0674C8C–4C9C нулевой указатель из C11BD6C0 даёт 0, иначе читается байт по +0xA6D. Ненулевой результат ведёт к выходу через C0483610 до GPIO и pm_suspend. Это чтение состояния драйвера, а не измерение напряжения USB.

При нуле C048361C–364C для запроса 1 (standby) и чтения GPIO186 ровно 1 вызывает gpio_direction_output(186,0), затем __gpio_set_value(186,0). Это **до** повторной проверки has_wake_lock(0) на C0483658. При ненулевом результате обработчик выходит, при нуле вызывает sys_sync и pm_suspend со значением из C08F0B20, прочитанным заново после синхронизации. По возвращении из pm_suspend вызывается wake_lock_timeout(C09503A8,100) без проверки успеха перехода. Аргумент 100 — тики, не миллисекунды.

Следствие: вызовы управления GPIO возможны и на пути без pm_suspend. Ни уровень вывода на плате, ни фактический сон, ни существование show_advt_lock этим не установлены. См. [режим 8](gralloc-mode8-wake.md) и [состояния сна](suspend-states.md).

## Воспроизведение из корня проекта

~~~bash
python3 -B - <<'PY'
import sys,hashlib,struct,capstone as c
sys.path.insert(0,'tools/kernel-recover');import recover_factory_kernel as rf
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
a=rf.find_kallsyms_array(b);sy=dict(zip(a['addrs'],a['plain']));v=0xc0408000;u=lambda p:struct.unpack_from('<I',b,p-v)[0]
assert u(0xc08f0aec)==0xc04835f4 and sy[u(0xc08f0aec)]=='suspend'
for lo,hi in [(0xc0482b34,0xc0482b3c),(0xc0482cb8,0xc0482cbc),(0xc0482ccc,0xc0482da8),(0xc04830f8,0xc04831f0),(0xc04835f4,0xc04836b8),(0xc04839e0,0xc04839f0),(0xc0674c8c,0xc0674ca0)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[lo-v:hi-v],lo):
  t=i.op_str
  if i.mnemonic=='bl':print('%08X'%i.address,sy.get(int(t[1:],16),t))
  elif i.address == 0xc0482cb8:print(hex(i.address),i.mnemonic,t)
  # Для полной трассы: print(hex(i.address),i.mnemonic,t)
PY
~~~

~~~text
0xc0482cb8 pop {r0, r1, r2, r3, r4, r5, r6, r7, r8, pc}
C0482CE0 __bug
C0482D38 wake_unlock_stat_locked
C0482D80 printk
C0483100 wake_unlock_stat_locked
C0483120 printk
C0483170 has_wake_lock_locked
C0483194 printk
C04831A8 mod_timer
C04831B4 del_timer
C04831D4 printk
C04831EC queue_work
C04835FC dwc_vbus_status
C048360C printk
C0483618 printk
C048361C get_suspend_state
C048362C __gpio_get_value
C0483640 gpio_direction_output
C048364C __gpio_set_value
C0483658 has_wake_lock
C0483674 print_active_wake_locks
C0483684 sys_sync
C0483698 printk
C04836A4 pm_suspend
C04836B4 wake_lock_timeout
C04839EC wake_lock_init
~~~
