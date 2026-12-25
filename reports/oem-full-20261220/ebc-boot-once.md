# Загрузочные кадры EBC: однократный выбор

Локальные Evidence IDs. ARM VA − C0408000 = смещение в ядре. SHA-256 в проверке. Предпосылки: [две записи ресурса](ebc-boot-resource.md) успешно загружены в исходном порядке, нет сторонних изменений списка.

**BN1.** Обе ветви [ранней обработки](ebc-early-frames.md) сходятся на C05A456C. boot_ani_low_power_frame_rm C05A8A18–8AE0 ищет с конца списка запись с полем +10h=1, вызывает boot_ani_remove_frame, уменьшает число +7Ch и выходит после первого совпадения. C05A8974–8A00 освобождает распакованные данные и запись и переходит к buf_list_remove. Из [0,1] остаётся [0], даже если предупреждение не запрашивали. Это список источников, а не очередь дескрипторов EBC.

**BN2.** Начальный индекс +78h равен 0 (8E34–8E3C, 8EF4). boot_ani_next_frame C05A8AFC–8BC0 под семафором сравнивает его с количеством. is_bootup_ani_loop на 5518 возвращает 0. Поэтому при наличии кадра после boot_ani_get_frame (8B60) запись удаляется и количество уменьшается даже при ошибке получения. При пустом списке следующая попытка возвращает −1 без обращения к кадру.

**BN3.** ebc_bootup_work_fun C05A3A48–3AB4 запрашивает свободный слот. При −1 возвращает слот через ebc_buf_release без переноса таймера. При успехе вызывает добавление в очередь и при нулевом +38h ставит 1 и вызывает пробуждение. Результат добавления не проверяется. get_bootup_logo_cycle (5510) возвращает 1000, затем msecs_to_jiffies и mod_timer для ctx+204h. Это задержка следующей попытки, не длительность показа и не повтор кадра. Первый запуск обработчика, реальное исполнение и видимость на панели этой проверкой не установлены.

Проверка из корня: выборка ARM и модель. Последние строки: запрос предупреждения, успех получения обычного кадра, тип выбранной записи, остаток, действие обработчика.

~~~bash
python3 -B - <<'PY'
import hashlib,struct,capstone as c
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x67e40);b=f.read(0x517828)
assert hashlib.sha256(b).hexdigest()=='8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c'
u=lambda a:struct.unpack_from('<I',b,a-0xc0408000)[0]
r=u(0xc042f864);types=[u(r+u(r+16)+68*i+16) for i in range(u(r+12))]
assert types==[0,1] and u(0xc05a5518)==0xe3a00000
for x,y in [(0x3a48,0x3ab8),(0x5510,0x5520),(0x8a94,0x8ae4),(0x8afc,0x8bc4)]:
 for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x198000+x:0x198000+y],0xc05a0000+x):
  if i.mnemonic=='bl' or x==0x5510:print(hex(i.address),i.mnemonic,i.op_str)
  # Для полной трассы: print(hex(i.address),i.mnemonic,i.op_str)
for low in (False,True):
 for ok in (False,True):
  frames=types.copy();frames.pop(1);selected=frames.pop(0)
  print(low,ok,selected,len(frames),'timer' if ok else 'release')
PY
~~~

~~~text
0xc05a3a48 bl #0xc05a7e1c
0xc05a3a58 bl #0xc05a8afc
0xc05a3a74 bl #0xc05a8178
0xc05a3a94 bl #0xc0453334
0xc05a3aa0 bl #0xc05a5510
0xc05a3aa4 bl #0xc045b1f4
0xc05a5510 mov r0, #0x3e8
0xc05a5514 bx lr
0xc05a5518 mov r0, #0
0xc05a551c bx lr
0xc05a8ab8 bl #0xc05a8974
0xc05a8b10 bl #0xc04707d4
0xc05a8b34 bl #0xc05a5518
0xc05a8b60 bl #0xc05a8644
0xc05a8b70 bl #0xc05a5518
0xc05a8b98 bl #0xc05a8974
0xc05a8bb8 bl #0xc04705b8
False False 0 0 release
False True 0 0 timer
True False 0 0 release
True True 0 0 timer
~~~
