# IRQ сенсора и standby

Статика оригинала v1.0, ядро +0x67E40, 0x517828 байт, SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. Адреса VA ARM, K = VA − C0408000. Проверка: kallsyms через recover_factory_kernel.find_kallsyms_array, Capstone ARM, аргументы r0–r3 и литералы PC+8.

**TI1.** В probe C0686D78–80 сохраняется IRQ 102 по +54 hex. После успешного input_register_device инструкция C0686D88 (subs sl,r0,#0) оставляет sl=0. В C0686D94 r2=sl, C0686DA0 загружает r1 из C0686E5C = C0687074 inferpoint_ts_isr, C0686DA8 загружает r0 из +54. Поэтому C0686DAC вызывает request_threaded_irq(102, inferpoint_ts_isr, NULL, …). Третий параметр не inferpoint_ts_work.

**TI2.** ISR записывает байт 1 (C0687080), вызывает disable_irq_nosync (C0687084), затем schedule_delayed_work с объектом +14 hex и задержкой 0 (C068708C–98), возвращает 1. Нулевая задержка не означает чтение I²C в самом ISR. См. [опрос](touch-transfer.md).

**TI3.** В [SS3](suspend-states.md) standby вызывает disable_irq(102), а on при старой копии 1 — enable_irq(102). Отдельно pm_irqwake_enable C0484388 и pm_irqwake_disable C04843E0 запрашивают set_irq_wake для 102, 299, 170 соответственно с 1 и 0 (BL C0484394/43A4/43B4 и C04843EC/43FC/440C). Настройка права пробуждения не равна включению обработки IRQ. Из вызовов не следует физическое пробуждение касанием.

**TI4.** Второй номер 292 в SS3 не входит в эту тройку. Константа 192 по C08EC900 рядом с 32 и callback банка не доказывает клиента GPIO192. rk29_gpiolib_to_irq C044157C–88 для ненулевого r0 возвращает r1+0x184, а не r1+100. Нельзя подменять им отдельные жёстко заданные IRQ. [GI1–GI4](gpio-irq-map.md): контроллер сопоставляет IRQ292 с GPIO192; конкретный потребитель не установлен.
