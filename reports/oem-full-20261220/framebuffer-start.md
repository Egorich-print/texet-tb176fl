# teXet TB-176FL • от readyToRun до публикации угла • 20.12.2026

На штатном пути через заводской Gralloc попытка установить ro.sf.hwrotation предшествует [сигналу готовности](display-input-start.md). Сигнал не удостоверяет успех установки. Статический анализ ELF32 по динамическим символам, PLT/GOT и Capstone. Адреса — hex внутри каждого файла, у Thumb снят бит 0.

1. S = libsurfaceflinger.so SHA-256 9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b. SurfaceFlinger.readyToRun (25a04) в 25a3a вызывает DisplayHardwareC1 (1d9a0), тот в 1d9b4 — DisplayHardware.init (1d49c). В 1d4be через PLT 1bfa0 вызывается FramebufferNativeWindowC1. Только позже в readyToRun выполняется сигнал 25c46–25c4a. Не путать открытие из конструктора с последующим hw_get_module в S:1d4e8.
2. U = libui.so SHA-256 28e6c8ecebedd849a79628c891093465daac0bc7b4f22847f3cc8e67ac2e30e5. Конструктор 1ea0c в 1ea56 вызывает hw_get_module с именем gralloc. Через указатель +0x14 модуля и первый элемент таблицы методов выполняет open для fb0 (1ea66–1ea6e), затем gpu0 (1ea8c–1ea96). Ветка ошибки framebuffer содержит вызов журнала 1ea84.
3. G = lib/hw/gralloc.rk29board.so SHA-256 523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445. В system/lib/hw это единственное имя с gralloc. HMI 7240 → поле +14 hex → 723c → 2a50. Сравнение с gpu0 в 2a6c; при несовпадении переход 2a88 → fb_device_open 5b48, сравнение с fb0 в 5b7c. На пути [инициализации EBC](display.md) следуют open /dev/ebc 5bdc, ioctl 7003 в 5c04, mmap в 5c48, форматирование угла 5c70 и property_set 5c88. Условные переходы 5bf0, 5c0c, 5c18, 5c54 не позволяют считать вызов безусловным. В 5c90 r0 заменяется на 0xc4 без проверки результата property_set.

## Что остаётся неизвестным

В build.prop ro.board.platform=rk29, ro.product.board=2.011.002.002. Одно имя модуля в system/lib/hw не доказывает выбор rk29board загрузчиком HAL. Путь выше условен относительно выбора модуля и прохождения проверок EBC. Для [сенсора](touch-rotation.md) важен действительный результат property_get, не сам вызов property_set. Исполнение, состояние сервиса свойств и физическое обновление панели не наблюдались.
