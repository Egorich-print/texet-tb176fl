#!/usr/bin/env python3
"""From the project root: reconcile Git with disk. Emit aggregates only."""
import os
import stat
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path


def zone(path):
    parts = path.parts
    if any(p.startswith(('.env', '.ssh')) or p in ('private', 'secrets', 'keys') for p in parts):
        return 'restricted'
    if set(parts) & {'target', 'dist', 'build', 'node_modules', '.venv', '__pycache__', '.cache'}:
        return 'cache/build'
    if set(parts) & {'backup', 'backups', 'original', 'vendor'} or path.suffix in {'.zip', '.xz', '.gz', '.img', '.7z'}:
        return 'archive/OEM'
    if parts[:2] == ('scratch', 'panel'):
        return 'panel-local'
    if parts[0] in ('apps', 'crates', 'firmware', 'assets', 'goose', 'reports', 'research', 'scratch', 'docs', 'tests', 'tools', 'scripts'):
        return parts[0]
    return 'root/other'


def scan(root):
    folded = set()

    def paths(*flags):
        raw = subprocess.check_output(['git', 'ls-files', '-z', *flags], cwd=root, stderr=subprocess.DEVNULL)
        items = raw.split(bytes(1))
        if '--ignored' in flags:
            folded.update(Path(os.fsdecode(p)) for p in items if p.endswith(b'/'))
        return {Path(os.fsdecode(p)) for p in items if p}

    groups = {'tracked': paths('--cached'), 'untracked': paths('--others', '--exclude-standard'),
              'ignored': paths('--others', '--ignored', '--exclude-standard')}
    index = {p: k for k, paths_in_group in groups.items() for p in paths_in_group}
    sizes, counts, seen = Counter(), Counter(), set()
    errors = links = covered = 0
    found = set()
    pending = [root]
    while pending:
        directory = pending.pop()
        try:
            with os.scandir(directory) as entries:
                for entry in entries:
                    p = Path(entry.path).relative_to(root)
                    if p == Path('.git'):
                        continue
                    try:
                        info = entry.stat(follow_symlinks=False)
                    except OSError:
                        errors += 1
                        continue
                    if stat.S_ISDIR(info.st_mode):
                        if p in folded:
                            found.add(p)
                        pending.append(Path(entry.path))
                        continue
                    seen.add(p)
                    links += stat.S_ISLNK(info.st_mode)
                    if p not in index and any(parent in folded for parent in p.parents):
                        covered += 1
                        index[p] = 'ignored'
                    key = (index.get(p, 'extra'), zone(p))
                    counts[key] += 1
                    sizes[key] += info.st_size
        except OSError:
            errors += 1
    gaps = {f'missing_{k}': len(v - seen - found) for k, v in groups.items()}
    gaps.update(extra=len(seen - index.keys()), overlap=sum(map(len, groups.values())) - len(index) + covered, errors=errors)
    print('class zone entries logical_bytes')
    for key in sorted(counts):
        print(*key, counts[key], sizes[key])
    print('ignored directory markers', len(found), 'descendants', covered)
    print('disk', len(seen), 'bytes', sum(sizes.values()), 'links', links)
    print('git', {k: len(v) for k, v in groups.items()}, gaps)
    return gaps


def fixture():
    Path('scratch').mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir='scratch') as tmp:
        root = Path(tmp)
        subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
        (root / '.gitignore').write_text('*.skip\n')
        (root / 'with space').touch()
        subprocess.run(['git', 'add', '.gitignore', 'with space'], cwd=root, check=True)
        (root / 'broken').symlink_to('absent')
        (root / 'hidden.skip').touch()
        if any(scan(root).values()):
            raise SystemExit('unexpected gap')
        (root / 'with space').rename(root / 'moved')
        gaps = scan(root)
        if gaps.pop('missing_tracked') != 1 or any(gaps.values()):
            raise SystemExit('missing path not detected')


if __name__ == '__main__':
    if sys.argv[1:] == ['--self-test']:
        fixture()
    elif len(sys.argv) == 1:
        sys.exit(int(any(scan(Path.cwd()).values())))
    else:
        sys.exit('usage: local-inventory.py [--self-test]')
