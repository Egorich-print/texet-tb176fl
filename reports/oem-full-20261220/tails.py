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
    ff = bytes([255]) * block
    state = 'changed' if a[n:] != b[n:] else 'FF' if a[n:n+block] == ff else 'preserved'
    counts[state] += 1
    changes = []
    if state != 'FF':
        changes = [hex(i) for i in range(n, len(a), block) if a[i:i+block] != b[i:i+block]]
        print(base.name, hex(n), state, changes[:12], len(changes), 'nextFF', b[n:n+block] == ff)
    if base.name == 'v101-marker':
        assert changes == ['0x278000'] and b[n:n+block] == ff
assert sum(counts.values()) == len(pairs) and counts['changed'] == 2
print('candidate pairs', len(pairs), counts)
