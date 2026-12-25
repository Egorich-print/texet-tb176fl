# teXet TB-176FL • запуск SurfaceFlinger и ввода • 20.12.2026

В штатной ветви system_init создание SurfaceFlinger предшествует вызову SystemServer.init2. Внутри SurfaceFlinger найдено ожидание программной готовности. Это не ожидание первого кадра на E-Ink и не подтверждение успешной установки ro.sf.hwrotation.

## Свидетельства OEM

Проверен SHA-256 system d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2. Смещения hex в соответствующем ELF или распакованном DEX, Thumb без бита 0. Статический анализ Capstone, ELF32 и DEX.

1. libsystem_server.so SHA-256 dcb69138bd9159485ae71751f5e43a6034c6faec3a13b8e61e7c9bc441aed63b. system_init 17f0: property_get для system_init.startsurfaceflinger (1876), сравнение с «1» (187e); при несовпадении 1882 обходит вызов 1884 → 1770 → 171c. В этой ветви выделяется объект размером 0x350, 173e вызывает конструктор SurfaceFlinger. Далее 18c8 AndroidRuntime.callStatic с аргументами com/android/server/SystemServer и init2. Порядок условный: при обходе создание в этом месте не выполняется.
2. libsurfaceflinger.so SHA-256 9df604ba79ee7f64630ac54cf851209a2f18f87396e61b5a6dd41e1e4aacf01b. onFirstRef (23e90) после виртуального вызова 23ea6 передаёт this+0x2c4 в 1dd02. Цикл 1dd12–1dd1a ждёт, пока поле по +8 равно 1. В конце readyToRun (25a04) по 25c46–25c4a тот же адрес передаётся в 1dcc4: значение по +8 сбрасывается в 0 и вызывается оповещение (1dcd0–1dcd2). После этого в readyToRun ещё есть вызов 25c52, поэтому сигнал не означает завершения всех действий.
3. framework/services.jar SHA-256 ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd. SystemServer.main → init1 (7efac); init2 создаёт ServerThread (7eefe), его run вызывает WindowManagerService.main (7d570). В конструкторе WindowManagerService вызовы конструктора InputManager (94936) и start (94970); InputManager.start → nativeStart (481a2).

## Граница вывода

В build.prop (SHA-256 6878b6000874c330104e429f30446eca636e729b0686d66ff7d3723e9d4ae142) нет строки hwrotation. [Gralloc](display.md) содержит установку свойства, а [TouchInputMapper](touch-rotation.md) читает его. Барьер объясняет возможность подготовки дисплея до ввода, но ещё не доказана непрерывная цепочка от readyToRun до успешного property_set перед снятием барьера. Не проверены фактическая ветвь на книге, момент чтения и доступность свойства при старте. Устройство не использовалось.
