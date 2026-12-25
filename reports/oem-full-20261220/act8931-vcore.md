# ACT8931: связь DCDC3 с CPUFreq

Статика оригинала v1.0, boot IMG +0x67E40, 0x517828 байт, SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. VA ARM − C0408000 = индекс в ядре. LE32, kallsyms и Capstone ARM. Продолжение [AV1–AV3](act8931-selectors.md).

**VC1.** По [регистрации платы](power.md) C0426BB8 → C08ED330. Проверены семь пар (id, q) с C08ED2F8, шаг 8. Имя по LE32(q+4), число потребителей по q+54 hex во всех случаях 1. Указатель r по q+58 hex; три слова по r: 0, 0, указатель имени питания.

|id|q|Имя|r|Имя питания|
|---:|---|---|---|---|
|0|C08ED4AC|ACT_LDO1|C08EDB80|act_ldo1|
|1|C08ED510|ACT_LDO2|C08EDB8C|act_ldo2|
|2|C08ED574|ACT_LDO3|C08EDB98|act_ldo3|
|3|C08ED5D8|ACT_LDO4|C08EDBA4|act_ldo4|
|4|C08ED63C|ACT_DCDC1|C08EDBB0|act_dcdc1|
|5|C08ED6A0|ACT_DCDC2|C08EDBBC|act_dcdc2|
|6|C08ED704|ACT_DCDC3|C08EDBC8|vcore|

**VC2.** C08EDBD0 → C0862292 (vcore). Тот же адрес в литералах C0448894 и C0444BBC. В rk29_cpufreq_init C0444A0C инструкция C0444A74 LDR r1,[pc,#0x140] читает C0444BBC, следующая C0444A78 вызывает regulator_get. Так прослеживается запрос имени именно драйвером частоты CPU, а не только наличие строки.

**VC3.** ID 6 → 40/41 → селектор 0C → 900 мВ по AV1–AV3 и [SP2](sram-pmic.md). Это задание для vcore в обоих режимах, не измерение. Для ID 5 → 30/31 → 1C → 1400 мВ имя act_dcdc2 не определяет нагрузку. В проверенном ядре прямые LE32-ссылки на C08633F3 найдены в C044888C и C08EDBC4. Этого недостаточно для вывода о питании DDR. Статика не доказывает успешность regulator_get, обмена с PMIC или разводку платы.
