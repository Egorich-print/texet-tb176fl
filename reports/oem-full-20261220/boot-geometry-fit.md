# Границы стирания: различимость по 86 архивным парам · 21.12.2026

BG1. Берём валидированные пары [tails.py](tails.py). Модель: выровненные блоки, от EOF до конца последнего затронутого блока FF, дальше исходные данные. Сравнение каждого байта за EOF. Начало boot в байтах 0x1000000. Вывод — размер и число совпадений, не вероятности.

~~~text
16 KiB 84
32 KiB 85
64 KiB 86
128 KiB 86
256 KiB 86
512 KiB 86
1024 KiB 86
2048 KiB 86
4096 KiB 86
8192 KiB 0
~~~

BG2. Совпадение всех пар не устанавливает физическую геометрию: FF поверх FF невидимы. [Flash Info](../../research/device/rkflashtool/nand-info.txt) сообщает 1024KB, но это не непосредственное чтение U [из FlashBoot](rockusb.md). Для v102 при EOF 0x278000 модель 1 МиБ заканчивается на 0x300000, 2 МиБ на 0x400000, ровно перед [заводскими байтами](boot-reconstruction.md). Модель не покрывает переназначение, отказ или прерывание питания. HOLD не снят.

~~~bash
python3 -B - <<'PY'
"""Offline only. Run at project root, no device access."""
from pathlib import Path
from collections import Counter
from runpy import run_path
from hashlib import sha256
import json
rules = run_path('scripts/boot-readback-verify.py')
verify = rules['verify']
registry = json.loads(Path('research/device/prepared-images.json').read_text())['images']
probe = next(x for x in registry if x['id'] == 'panel-v91p-home')

pairs = [(p.parent, p.parents[1]) for p in Path('reports').glob('panel-*/*/live*/after.bin')]
for v, folder in [(100, 'm100.rt1toU'), (101, 'm101.4orsgs')]:
    pairs.append((Path('scratch/panel') / folder, Path(f'reports/panel-2026-12-20/v{v}-marker')))
counts = Counter()
block = 16384
for live, base in sorted(pairs):
    before, after, image = live/'backup/boot-part.bin', live/'after.bin', base/'board/our-boot.bin'
    if base.name == 'v91p':
        image = Path(probe['archive']) / 'our-boot.bin'
        assert sha256(image.read_bytes()).hexdigest() == probe['approval']['sha256']
    if not all(p.is_file() for p in (before, after, image)):
        print('missing', live)
        continue
    a, b, img = (p.read_bytes() for p in (before, after, image))
    n = len(img)
    if len(a) != 2**24 or len(b) != len(a) or not n or verify(img, b[:n], 4096, 1)[0]:
        print('exclude', live, len(a), len(b), n, b.startswith(img))
        continue
    assert 'SHA-256: ' + sha256(a).hexdigest() in (before.parent/'BACKUP.txt').read_text().splitlines()
    assert rules['check_loader_digest'](b, 0)[0], live
    assert a[0x400000:] == b[0x400000:] and a[0x400000] != 255, live
    for k in range(14,24):
        u=1<<k
        end=((0x1000000+n+u-1)//u)*u-0x1000000
        if b[n:end]==bytes([255])*(end-n) and b[end:]==a[end:]: counts[k]+=1
    counts['total']+=1
assert counts['total']==86
for k in range(14,24):print(1<<(k-10),'KiB',counts[k])
PY
~~~
