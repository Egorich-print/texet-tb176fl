#!/usr/bin/env python3
"""A minimal, read-only ext2/ext3 reader.

Only what this project needs: list a directory, stat a path, and read a file's
bytes. The factory `system` partition is ext2+journal with 1 KiB blocks, a
128-byte inode and classic block maps (no extents), so the reader stays small
and every field it trusts is checked before use.

Usage:
    ext3.py <image> ls <dir>            # list a directory
    ext3.py <image> cat <path>          # write a file to stdout
    ext3.py <image> stat <path>         # size, mode, blocks
"""

from __future__ import annotations

import struct
import sys

ROOT_INO = 2


class Ext3:
    def __init__(self, path: str):
        self.d = open(path, "rb").read()
        sb = self.d[1024:2048]
        if sb[56:58] != b"\x53\xef":
            raise ValueError("no ext2/3 superblock magic")
        # ext2 revision >= 1 superblock layout.
        # s_def_resuid/s_def_resgid are two bytes each, so s_first_ino is at 0x54.
        self.inode_size = struct.unpack_from("<H", sb, 0x58)[0]
        self.block_size = 1024 << struct.unpack_from("<I", sb, 0x18)[0]
        self.blocks_per_group = struct.unpack_from("<I", sb, 0x20)[0]
        self.inodes_per_group = struct.unpack_from("<I", sb, 0x28)[0]
        self.first_data_block = struct.unpack_from("<I", sb, 0x14)[0]
        self.feature_compat = struct.unpack_from("<I", sb, 0x5C)[0]
        self.feature_incompat = struct.unpack_from("<I", sb, 0x60)[0]
        self.feature_ro_compat = struct.unpack_from("<I", sb, 0x64)[0]
        self.rev_level = struct.unpack_from("<I", sb, 0x4C)[0]
        self.volume_name = sb[0x78:0x88].rstrip(b"\x00").decode("utf-8", "replace")
        if self.feature_incompat & 0x40:  # EXTENTS
            raise ValueError("extents are not supported by this reader")
        self.desc_size = struct.unpack_from("<H", sb, 0xFE)[0] if self.rev_level >= 1 else 32
        if self.desc_size == 0:
            self.desc_size = 32
        self.blocks_count = struct.unpack_from("<I", sb, 4)[0]
        self.desc_block_no = struct.unpack_from("<I", sb, 0x5A)[0]
        self.desc_block = self.block(self.desc_block_no)
        self.groups = self._groups()

    # --- low level -------------------------------------------------
    def block(self, n: int) -> bytes:
        off = n * self.block_size
        return self.d[off:off + self.block_size]

    def _groups(self):
        """Read the group descriptor table and return each group's inode table.

        `s_block_group_nr` names the *backup* group descriptor table on a
        1 KiB-block filesystem; the primary one sits right after the
        superblock. Rather than trust either constant, the table is located
        by checking that every descriptor holds plausible block numbers and
        that the inode tables advance.
        """
        n = (self.blocks_count + self.blocks_per_group - 1) // self.blocks_per_group
        per_block = self.block_size // self.desc_size
        candidates = [self.desc_block_no]
        candidates += [b for b in range(1, 8) if b != self.desc_block_no]
        for start in candidates:
            groups = []
            prev = -1
            for g in range(n):
                blk = start + g // per_block
                if blk * self.block_size >= len(self.d):
                    break
                inside = (g % per_block) * self.desc_size
                desc = self.d[blk * self.block_size + inside:blk * self.block_size + inside + self.desc_size]
                if len(desc) < 32:
                    break
                bb, ib, it = struct.unpack_from("<3I", desc, 0)
                if not (1 <= bb < self.blocks_count and 1 <= ib < self.blocks_count
                        and 1 <= it < self.blocks_count):
                    groups = []
                    break
                if it < prev:
                    groups = []
                    break
                prev = it
                groups.append(it)
            if len(groups) == n:
                self.gdt_block = start
                return groups
        raise ValueError("no plausible group descriptor table found")
    def inode(self, ino: int) -> dict:
        group = (ino - 1) // self.inodes_per_group
        idx = (ino - 1) % self.inodes_per_group
        table = self.groups[group]
        byte_off = idx * self.inode_size
        block_no = table + byte_off // self.block_size
        inside = byte_off % self.block_size
        raw = self.d[block_no * self.block_size + inside:block_no * self.block_size + inside + self.inode_size]
        mode = struct.unpack_from("<H", raw, 0)[0]
        size = struct.unpack_from("<I", raw, 4)[0]
        flags = struct.unpack_from("<I", raw, 0x20)[0]
        blocks = struct.unpack_from("<I", raw, 0x1C)[0]
        i_block = raw[0x28:0x28 + 60]
        return dict(ino=ino, mode=mode, size=size, flags=flags, blocks=blocks, i_block=i_block)

    def _block_ptrs(self, ino: dict):
        """Yield the data block numbers of a regular file, in order."""
        b = ino["i_block"]
        direct = list(struct.unpack_from("<12I", b, 0))
        ind = struct.unpack_from("<I", b, 48)[0]
        dind = struct.unpack_from("<I", b, 52)[0]
        tind = struct.unpack_from("<I", b, 56)[0]
        out = list(direct[:12])
        per = self.block_size // 4

        def pointers(block_no: int):
            if not block_no:
                return []
            return list(struct.unpack_from(f"<{per}I", self.block(block_no), 0))

        if ind:
            out += pointers(ind)
        if dind:
            for bno in pointers(dind):
                out += pointers(bno)
        if tind:
            for bno1 in pointers(tind):
                for bno2 in pointers(bno1):
                    out += pointers(bno2)
        return [x for x in out if x]

    def read(self, ino: dict) -> bytes:
        out = bytearray()
        for bno in self._block_ptrs(ino):
            out += self.block(bno)
            if len(out) >= ino["size"]:
                break
        return bytes(out[: ino["size"]])

    # --- directories -----------------------------------------------
    def listdir(self, ino: int):
        data = self.read(self.inode(ino))
        entries = []
        pos = 0
        while pos + 8 <= len(data):
            ino_n = struct.unpack_from("<I", data, pos)[0]
            rec = struct.unpack_from("<H", data, pos + 4)[0]
            name_len = data[pos + 6]
            file_type = data[pos + 7]
            if rec < 8 or name_len == 0 or pos + 8 + name_len > len(data):
                pos += rec
                continue
            name = data[pos + 8:pos + 8 + name_len].decode("utf-8", "replace")
            if ino_n:
                entries.append((name, ino_n, file_type))
            pos += rec
        return entries

    def lookup(self, path: str):
        cur = ROOT_INO
        for part in [p for p in path.strip("/").split("/") if p]:
            hit = None
            for name, ino, ftype in self.listdir(cur):
                if name == part:
                    hit = ino
                    break
            if hit is None:
                raise FileNotFoundError(path)
            cur = hit
        return cur


def main(argv):
    if len(argv) < 3:
        print(__doc__)
        return 2
    fs = Ext3(argv[1])
    cmd = argv[2]
    if cmd == "ls":
        ino = fs.lookup(argv[3]) if len(argv) > 3 else ROOT_INO
        for name, i, ftype in sorted(fs.listdir(ino)):
            kind = {1: "f", 2: "d", 7: "l"}.get(ftype, "?")
            print(f"{kind} {i:6d} {name}")
    elif cmd == "cat":
        ino = fs.lookup(argv[3])
        sys.stdout.buffer.write(fs.read(fs.inode(ino)))
    elif cmd == "stat":
        ino = fs.lookup(argv[3])
        i = fs.inode(ino)
        print(f"ino={i['ino']} mode=0o{i['mode']:o} size={i['size']} blocks={i['blocks']}")
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
