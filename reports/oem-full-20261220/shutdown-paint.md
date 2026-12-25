# FramebufferNativeWindow: белый фон, Skia и запрос режима

OEM v1.0, Evidence IDs локальные. Адреса hex в ELF: libui.so Thumb, gralloc.rk29board.so ARM. SHA-256 в проверках. Вход: [SFI3](shutdown-image-selection.md).

**SFP1.** paint 1E850 (264 Б). На 1E86C–1E878 индекс W+9Ch выбирает указатель из W+78h+4i, затем берётся поле +3Ch. Для назначения D=[W+70h] задаёт ширину, высоту и формат по +44h/+48h/+54h. В SkBitmap::setConfig на 1E8A0 аргумент rowBytes=0, setPixels на 1E8AC получает указатель из поля +20h выбранной структуры. После создания SkCanvas вызывается drawColor(FFFFFFFFh,3) на 1E8C0. Проверка указателя источника позже: при null переход сразу к освобождению объектов на 1E938. При успешной заливке это белый фон без картинки, а не сохранение прежних пикселей. Фактический null не наблюдался.

**SFP2.** Оба преобразования формата используют таблицу 2E81C: входы 4…9 → конфигурации Skia 4,6,6,5,6,2; иначе 6. При ненулевом источнике второй setConfig 1E918 также получает rowBytes=0. В 1E934 drawBitmapRect получает полный целочисленный прямоугольник источника (0,0,w,h) и вещественный прямоугольник назначения (0,0,W,H), без отдельного SkPaint. Сам метод не задаёт поворот. Для 800×600 → 800×600 масштаб 1:1 только при таких фактических размерах. Нулевой аргумент шага не означает нулевую длину строки и не задаёт 448 Б: это ещё не упакованный буфер EBC.

**SFP3.** Отдельный requestEpdMode 1E768 загружает D, затем callback [D+98h], при наличии вызывает с r0=D и неизменённым r1 (для SFI3 это 8), иначе возвращает −38. В gralloc fb_device_open на 5CF4 запись r3 в +98h. Тело callback и применение режима в конкретном кадре здесь не установлены. Ни paint, ни запрос сами по себе не доказывают обновления панели.

## Воспроизведение из корня проекта
~~~bash
python3 -B - <<'PY'
import sys,io,hashlib
from unittest.mock import patch
from pathlib import Path
sys.path[:0]=['tools/kernel-recover','scratch/oem-full-20261220/libindex'];from ext3 import Ext3
with open('research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img','rb') as f:f.seek(0x1053e40);s=f.read(145369088)
sha=lambda x:hashlib.sha256(x).hexdigest()
assert sha(s)=='d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2'
with patch('builtins.open',return_value=io.BytesIO(s)):fs=Ext3('system')
import struct,capstone as c,re,zipfile
b=fs.read(fs.inode(fs.lookup('lib/libui.so')))
assert sha(b)=='28e6c8ecebedd849a79628c891093465daac0bc7b4f22847f3cc8e67ac2e30e5'
u=lambda j:struct.unpack_from('<I',b,j)[0];z=lambda j:b[j:].split(bytes(1))[0];H=list(range(u(32),len(b)-39,40));sym=next(j for j in H if u(j+4)==11);st=u(H[u(sym+24)]+16)
rel={u(j):z(st+u(u(sym+16)+16*(u(j+4)>>8))) for h in H if u(h+4)==9 for j in range(u(h+16),u(h+16)+u(h+20),8)}
assert 0x1e890+u(0x1e950)==0x1e908+u(0x1e954)==0x2e81c
assert struct.unpack_from('<6I',b,0x2e81c)==(4,6,6,5,6,2)
for j in range(u(sym+16),u(sym+16)+u(sym+20),16):
 n=z(st+u(j))
 if b'FramebufferNativeWindow' not in n or not (b'paint' in n or b'Epd' in n):continue
 l=u(j+4)&~1;print(n,hex(l),u(j+8))
 for i in c.Cs(c.CS_ARCH_ARM,c.CS_MODE_THUMB).disasm(b[l:l+u(j+8)],l):
  t=i.op_str;x=int(t[1:],16) if i.mnemonic=='blx' and t.startswith('#0x') else 0
  print(hex(i.address),i.mnemonic,rel.get(x+8+((u(x+4)&255)<<12)+(u(x+8)&4095),t))
b=fs.read(fs.inode(fs.lookup('lib/hw/gralloc.rk29board.so')))
assert sha(b)=='523f0e89b4dc7d978b65d20cd265441783aa6a0c66f7da527d5f8c59eded2445'
for i in c.Cs(c.CS_ARCH_ARM,0).disasm(b[0x5ca0:0x5cf8],0x5ca0):print(hex(i.address),i.mnemonic,i.op_str)
PY
~~~
