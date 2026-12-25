# Android: RTC не равен обычной клавише пробуждения

Продолжение [событий ядра](wake-events.md). Статика OEM v1.0; адреса ниже — hex от начала соответствующего classes.dex, не VA. Локальные ID WP1–WP4. Из system (offset 0x1053e40, 145369088 байт, SHA-256 d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2) прочитаны framework/*.jar через Ext3, копии сверены побайтно. SHA-256 JAR / DEX:

- android.policy.jar: 88e831a7c78622b038bc7c46fd386043b7c8963f5929ad15d17276df221c97f5 / 7901d406216e636c4069c896baffe7d61e7670052f4c8a7aa4e47d299ac42faf
- framework.jar: 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5 / 1474f96009e7935d60496ca05615b23cc801d4319a0fa665ff405eedfa7e5d54
- services.jar: ece832fbd2db0864ff0078b2609aac4ba6e3a70d46da8568bd51263200f75bfd / 510f6474d7b2ae8a6942597006190b87f5aa1c43ebaeda2ccb3ef14adc6a5f30

**WP1.** В services InputManager$Callbacks.interceptKeyBeforeQueueing 47d3a → WindowManagerService$InputMonitor 90aaa → mPolicy. В android.policy PhoneWindowManager.interceptKeyBeforeQueueing после проверки 150 сравнивает v27 с 149 (17594–1759e). При равенстве получает сервис power, вызывает PowerManager.pokeSystem (175ca), возвращает 0 (175d0 → 17592). Ни v28 (down), ни v30 (screenOn) не проверены до возврата. Если обе половины события доходят до метода, обе запрашивают pokeSystem; бит 1 передачи приложению не выставляется.

**WP2.** framework PowerManager.pokeSystem 25a70c–25a716 вызывает mService.pokeSystem. Для удалённого интерфейса Proxy 254772–254778 транзакция 22, Stub.onTransact 25526e вызывает pokeSystem. Это не доказательство межпроцессного перехода: возможен локальный интерфейс.

**WP3.** services PowerManagerService.pokeSystem 7c04e вызывает wake, игнорируя результат. В wake сначала resetIdle(true) 7a954–7a958, затем проверка mNeedNativeWake 7a95e–7a970. Только при true флаг сбрасывается 7a97e и вызывается Power.wake 7a982. Установки true есть в idle 79990 и standby 7a564. Два последовательных запроса без повторной установки флага не означают два вызова Power.wake. Это не гарантия включения света или обновления E-Ink.

**WP4.** Для 148 нет раннего выхода RTC. В android.policy результат v21 изначально 1; v18 = (flags & 3) != 0, флаг 0x01000000 принудительно ставит v30=1 (1767a–176b8). Для flags=2 без других битов и кода 148:

- Экран включён: результат 1, в том числе при показанном Keyguard (176da). Это разрешение на следующую стадию, не доказательство доставки.
- Экран выключен, Keyguard.isShowing=false: результат 2 и для down, и для up (177ee → 17830–17844: OR 2, AND -2). Проверки down на этом пути нет.
- Экран выключен, Keyguard.isShowing=true: результат 0; только down вызывает onWakeKeyWhenKeyguardShowingTq (17768–1778c). В sparse-switch d748 код 148 не исключён, поэтому d74e возвращает true и dddc вызывает wakeWhenReadyLocked.

Проверка: scratch/oem-full-20261220/libindex/d.py, подстановка каждого JAR вместо xrzReader через patch.object(Path,'glob',return_value=[path]) при импорте, list(d.ins(code_off)) по указанным методам; маски по словам 06dd 031d, 15de 0215, 15dd fe15. 148 не входит в isMediaKey (16220–1625c), не совпадает с 5/24/25 в конце метода. Требуется отдельная проверка нативного потребителя битов, фактических входных flags и реализации Power.wake. Запуска системы не было.
