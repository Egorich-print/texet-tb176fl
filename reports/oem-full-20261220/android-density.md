# Логическая плотность Android: начальные и экранные метрики

**DM1.** В /system/build.prop нет даже подстроки density без учёта регистра. В classes.dex заводского framework.jar статический инициализатор DisplayMetrics (2C0A84–2C0A90) сохраняет DENSITY_DEVICE. В getDeviceDensity (2C0ABC–2C0AD8) сначала читается ro.sf.lcd_density с резервом 160, затем qemu.sf.lcd_density с предыдущим результатом как резервом. Таким образом, приоритет у qemu, хотя его строка загружается первой. Это не свидетельство работы эмулятора. ID локальные, адреса — байтовые смещения DEX.

**DM2.** setToDefaults (2C0B38–2C0B76) берёт densityDpi из DENSITY_DEVICE, density и scaledDensity из деления на 160, обе осевые плотности из того же целого. Если оба свойства отсутствуют, исходно 160, 1,0 и 160 по обеим осям. Это не результат чтения физического размера панели.

**DM3.** Display.getMetrics (с 2C4910) заполняет объект иначе: density из mDensity, densityDpi усечением mDensity × 160 + 0,5, scaledDensity из density, xdpi и ydpi отдельно из mDpiX/Y. Константы high16 4320 и 3F00 — float32 160 и 0,5. Значит [расчёт gralloc](gralloc-dpi.md) сам по себе не доказывает масштаб интерфейса. Не установлены значения свойств из других источников, фактическое заполнение mDensity в нативном коде и последующие поправки совместимости приложений.

## Проверка из корня проекта

Сравнение локального JAR с ext3 побайтно. Вывод до 28 инструкций каждого метода; APK и Android не запускаются.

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
b=fs.read(fs.inode(fs.lookup('build.prop')));print('build.prop',sha(b),b.lower().count(b'density'))
j=Path('scratch/oem-full-20261220/framework.jar');assert j.read_bytes()==fs.read(fs.inode(fs.lookup('framework/framework.jar')))
assert sha(j.read_bytes())=='4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5'
with patch.object(Path,'glob',return_value=[j]):import d
print('DEX',sha(d.d))
for i,c in d.D.items():
 if c and d.M[i].split(':')[0] in ('DisplayMetrics.getDeviceDensity','DisplayMetrics.<clinit>','DisplayMetrics.setToDefaults','Display.getMetrics'):
  print(d.M[i]);rows=list(d.ins(c))
  for p,o,r,t in rows[:28]:print(hex(p),r,t)
PY
~~~

~~~text
build.prop 6878b6000874c330104e429f30446eca636e729b0686d66ff7d3723e9d4ae142 0
DEX 1474f96009e7935d60496ca05615b23cc801d4319a0fa665ff405eedfa7e5d54
DisplayMetrics.<clinit>:V
0x2c0a84 0071 5aff 0000 DisplayMetrics.getDeviceDensity:I
0x2c0a8a 000a 
0x2c0a8c 0067 4291 sput DisplayMetrics.DENSITY_DEVICE
0x2c0a90 000e 
DisplayMetrics.getDeviceDensity:I
0x2c0abc 001a da62 'qemu.sf.lcd_density'
0x2c0ac0 011a e0dd 'ro.sf.lcd_density'
0x2c0ac4 0213 00a0 v2=160
0x2c0ac8 2071 472b 0021 SystemProperties.getInt:ILI
0x2c0ace 010a 
0x2c0ad0 2071 472b 0010 SystemProperties.getInt:ILI
0x2c0ad6 000a 
0x2c0ad8 000f 
DisplayMetrics.setToDefaults:V
0x2c0b38 0012 v0=0
0x2c0b3a 2059 429a iput DisplayMetrics.widthPixels
0x2c0b3e 2059 4298 iput DisplayMetrics.heightPixels
0x2c0b42 0060 4291 sget DisplayMetrics.DENSITY_DEVICE
0x2c0b46 0082 
0x2c0b48 0115 4320 
0x2c0b4c 10c9 
0x2c0b4e 2059 4296 iput DisplayMetrics.density
0x2c0b52 0060 4291 sget DisplayMetrics.DENSITY_DEVICE
0x2c0b56 2059 4297 iput DisplayMetrics.densityDpi
0x2c0b5a 2052 4296 iget DisplayMetrics.density
0x2c0b5e 2059 4299 iput DisplayMetrics.scaledDensity
0x2c0b62 0060 4291 sget DisplayMetrics.DENSITY_DEVICE
0x2c0b66 0082 
0x2c0b68 2059 429b iput DisplayMetrics.xdpi
0x2c0b6c 0060 4291 sget DisplayMetrics.DENSITY_DEVICE
0x2c0b70 0082 
0x2c0b72 2059 429c iput DisplayMetrics.ydpi
0x2c0b76 000e 
Display.getMetrics:VL
0x2c4910 106e 5c67 0002 Display.getWidth:I
0x2c4916 000a 
0x2c4918 3059 429a iput DisplayMetrics.widthPixels
0x2c491c 106e 5c5f 0002 Display.getHeight:I
0x2c4922 000a 
0x2c4924 3059 4298 iput DisplayMetrics.heightPixels
0x2c4928 2052 433e iget Display.mDensity
0x2c492c 3059 4296 iput DisplayMetrics.density
0x2c4930 2052 433e iget Display.mDensity
0x2c4934 0115 4320 
0x2c4938 10c8 
0x2c493a 0115 3f00 
0x2c493e 10c6 
0x2c4940 0087 
0x2c4942 3059 4297 iput DisplayMetrics.densityDpi
0x2c4946 3052 4296 iget DisplayMetrics.density
0x2c494a 3059 4299 iput DisplayMetrics.scaledDensity
0x2c494e 2052 4340 iget Display.mDpiX
0x2c4952 3059 429b iput DisplayMetrics.xdpi
0x2c4956 2052 4341 iget Display.mDpiY
0x2c495a 3059 429c iput DisplayMetrics.ydpi
0x2c495e 000e
~~~
