#!/usr/bin/env python3
"""Builds the card image the kernel reads its books from.

The product's books live on a FAT32 card (ADR-0016). There is no SD host
driver yet and the slot's presence is unproven (C-09), so the card the
firmware actually reads is an image compiled into the program: this script
writes that image from assets/card/.

    python3 scripts/make-card.py            # write assets/card.img
    python3 scripts/make-card.py --check    # fail if the image would change

The bytes are deterministic — a fixed volume id, zero timestamps, sorted
names — so the image can be committed and this check can be a gate stage. The
image is deliberately small: it does not meet FAT32's official minimum cluster
count, because a test volume does not need 33 MiB to hold one book.
"""

from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "assets" / "card"
OUT = ROOT / "assets" / "card.img"

BYTES_PER_SECTOR = 512
SECTORS_PER_CLUSTER = 1
CLUSTER_BYTES = BYTES_PER_SECTOR * SECTORS_PER_CLUSTER
RESERVED_SECTORS = 32
FAT_COUNT = 2
# The smallest volume this script writes. A bigger tree grows it — see
# choose_total() — so a hundred-book card for the scan benchmark fits.
MIN_SECTORS = 512
VOLUME_ID = 0x20261202
LABEL = b"CARD       "


class Node:
    """A file or a directory of the card."""

    def __init__(self, name: str, is_dir: bool, data: bytes = b"") -> None:
        self.name = name
        self.is_dir = is_dir
        self.data = data
        self.children: list[Node] = []
        self.parent: Node | None = None
        self.cluster = 0
        self.short = b""
        self.clusters = 0

    @property
    def size(self) -> int:
        return len(self.data)


def build_tree() -> Node:
    """Reads assets/card into a tree, sorted, skipping dot-files."""
    files = sorted(p for p in SOURCE.rglob("*") if p.is_file())
    if not files:
        raise SystemExit(f"make-card: {SOURCE} holds no files")
    root = Node("", True)
    for path in files:
        parts = path.relative_to(SOURCE).parts
        if any(part.startswith(".") for part in parts):
            continue
        node = root
        for part in parts[:-1]:
            found = next((c for c in node.children if c.is_dir and c.name == part), None)
            if found is None:
                found = Node(part, True)
                found.parent = node
                node.children.append(found)
            node = found
        leaf = Node(parts[-1], False, path.read_bytes())
        leaf.parent = node
        node.children.append(leaf)
    root.children.sort(key=lambda c: (not c.is_dir, c.name))
    for node in walk(root):
        node.children.sort(key=lambda c: (not c.is_dir, c.name))
    return root


def walk(node: Node):
    """Every node, the root first, then each child's subtree."""
    yield node
    for child in node.children:
        yield from walk(child)


ALLOWED_SHORT = set("$%'-_@~!(){}^#&")


def short_name(name: str, used: set[bytes]) -> bytes:
    """A unique 8.3 name for this name."""
    stem, dot, extension = name.rpartition(".")
    if not dot:
        stem, extension = name, ""

    def clean(text: str) -> str:
        out = []
        for char in text.upper():
            out.append(char if char.isascii() and (char.isalnum() or char in ALLOWED_SHORT) else "_")
        return "".join(out)

    base = (clean(stem)[:8] or "_").ljust(8)
    ext = clean(extension)[:3].ljust(3)
    candidate = (base + ext).encode("ascii")
    if candidate in used:
        for number in range(1, 1000):
            tag = f"~{number}"
            candidate = ((clean(stem)[: 8 - len(tag)] + tag).ljust(8) + ext).encode("ascii")
            if candidate not in used:
                break
        else:
            raise SystemExit(f"make-card: no short name left for {name}")
    used.add(candidate)
    return candidate


def short_checksum(short: bytes) -> int:
    total = 0
    for byte in short:
        total = ((((total & 1) << 7) | (total >> 1)) + byte) & 0xFF
    return total


def lfn_slots(name: str, checksum: int) -> list[bytes]:
    """The long-name slots, highest sequence first, as FAT writes them."""
    encoded = name.encode("utf-16-le")
    units = [encoded[i] | (encoded[i + 1] << 8) for i in range(0, len(encoded), 2)]
    chunks = [units[i : i + 13] for i in range(0, len(units), 13)]
    slots = []
    for position, chunk in enumerate(reversed(chunks)):
        sequence = len(chunks) - position
        entry = bytearray(32)
        entry[0] = sequence | (0x40 if sequence == len(chunks) else 0)
        entry[11] = 0x0F
        entry[13] = checksum
        values = list(chunk)
        if len(values) < 13:
            values.append(0x0000)
            while len(values) < 13:
                values.append(0xFFFF)
        cursor = 0
        for offset, count in ((1, 5), (14, 6), (28, 2)):
            for slot in range(count):
                value = values[cursor] if cursor < len(values) else 0xFFFF
                entry[offset + slot * 2 : offset + slot * 2 + 2] = value.to_bytes(2, "little")
                cursor += 1
        slots.append(bytes(entry))
    return slots


def entry(short: bytes, attributes: int, cluster: int, size: int) -> bytes:
    out = bytearray(32)
    out[0:11] = short
    out[11] = attributes
    out[20:22] = ((cluster >> 16) & 0xFFFF).to_bytes(2, "little")
    out[26:28] = (cluster & 0xFFFF).to_bytes(2, "little")
    out[28:32] = size.to_bytes(4, "little")
    return bytes(out)


def geometry(total: int) -> tuple[int, int, int]:
    """(fat_sectors, data_sector, cluster_count) for a volume of this size.

    The solve is **monotone**: a FAT that is already large enough is
    accepted, rather than insisting on the smallest. Insisting oscillates —
    one more FAT sector moves the data area and can make one sector fewer
    needed again — which is how a hundred-book volume failed to build.
    """
    fat_sectors = 1
    for _ in range(64):
        data_sector = RESERVED_SECTORS + FAT_COUNT * fat_sectors
        clusters = (total - data_sector) // SECTORS_PER_CLUSTER
        if clusters <= 0:
            raise SystemExit("make-card: the volume is too small for its own FAT")
        needed = (clusters + 2) * 4
        wanted = max(1, -(-needed // BYTES_PER_SECTOR))
        if wanted <= fat_sectors:
            return fat_sectors, data_sector, clusters
        fat_sectors = wanted
    raise SystemExit("make-card: the geometry does not settle")


def clusters_needed(tree: Node) -> int:
    """Clusters the tree's data and directories need, sized generously."""
    needed = 0
    for node in walk(tree):
        if node.is_dir:
            # Two entries of its own, and at most two slots per child: one
            # long name and one short one.
            slots = 2 + 2 * len(node.children) + 2
            needed += max(1, -(-(slots * 32) // CLUSTER_BYTES))
        elif node.size:
            needed += max(1, -(-node.size // CLUSTER_BYTES))
    return needed


def choose_total(tree: Node) -> int:
    """The smallest volume that holds this tree."""
    total = MIN_SECTORS
    for _ in range(16):
        _, data_sector, clusters = geometry(total)
        needed = clusters_needed(tree)
        if clusters >= needed + 2:
            return total
        total = data_sector + needed + 10
    raise SystemExit("make-card: the volume does not grow to fit these books")


def book_text(index: int) -> str:
    """One synthetic book: a heading and a few pages of ordinary prose."""
    lines = [
        f"# Книга {index:03}",
        "",
        f"Это книга номер {index} на карте. Её читают, чтобы проверить скан.",
        "",
    ]
    for paragraph in range(20):
        lines.append(
            f"Абзац {paragraph}: обычная проза, которую читатель встретит на странице. "
            "Длинные слова, короткие слова и знаки препинания — всё на месте."
        )
        lines.append("")
    return "\n".join(lines)


def synthetic_tree(books: int) -> Node:
    """A card of books books, spread over directories of ten."""
    root = Node("", True)
    for index in range(books):
        folder_name = f"BOOKS{index // 10:02}"
        folder = next((c for c in root.children if c.is_dir and c.name == folder_name), None)
        if folder is None:
            folder = Node(folder_name, True)
            folder.parent = root
            root.children.append(folder)
        # Every fifth book carries a Cyrillic long name, as a Russian
        # reader's own card would.
        name = f"Книга {index:03}.md" if index % 5 == 0 else f"book-{index:03}.md"
        leaf = Node(name, False, book_text(index).encode("utf-8"))
        leaf.parent = folder
        folder.children.append(leaf)
    for node in walk(root):
        node.children.sort(key=lambda child: (not child.is_dir, child.name))
    return root


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if the image would change")
    parser.add_argument(
        "--books",
        type=int,
        default=0,
        metavar="N",
        help="build a card of N synthetic books instead of assets/card/",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=None,
        metavar="PATH",
        help="write the image here instead of assets/card.img",
    )
    arguments = parser.parse_args()

    out = arguments.out if arguments.out is not None else OUT
    tree = synthetic_tree(arguments.books) if arguments.books else build_tree()
    total = choose_total(tree)
    fat_sectors, data_sector, cluster_count = geometry(total)
    cluster_bytes = CLUSTER_BYTES

    # Short names, and how many clusters each node needs.
    for node in walk(tree):
        used = {child.short for child in node.children if child.short}
        if node.is_dir:
            slots = 2 + sum(1 + (2 if child.name != short_display(child.short) else 0) for child in node.children)
            node.clusters = max(1, -(-(slots * 32) // cluster_bytes))
        else:
            node.clusters = max(1, -(-(node.size) // cluster_bytes)) if node.size else 0
        for child in node.children:
            child.short = short_name(child.name, used)

    # Clusters, in one fixed order: the root first, then the tree.
    cursor = 2
    order = list(walk(tree))
    for node in order:
        node.cluster = cursor if node.is_dir or node.size else 0
        cursor += node.clusters
    if cursor - 2 > cluster_count:
        raise SystemExit(f"make-card: the card needs {cursor - 2} clusters, it has {cluster_count}")

    image = bytearray(total * BYTES_PER_SECTOR)
    fat = [0] * (cluster_count + 2)
    fat[0] = 0x0FFFFFF8
    fat[1] = 0x0FFFFFFF

    def data_offset(cluster: int) -> int:
        return (data_sector + (cluster - 2) * SECTORS_PER_CLUSTER) * BYTES_PER_SECTOR

    for node in order:
        for index in range(node.clusters):
            fat[node.cluster + index] = node.cluster + index + 1 if index + 1 < node.clusters else 0x0FFFFFFF

    for node in order:
        if node.is_dir:
            body = bytearray()
            body += entry((b"." + b" " * 10), 0x10, node.cluster, 0)
            parent = node.parent.cluster if node.parent is not None else 0
            body += entry((b".." + b" " * 9), 0x10, parent, 0)
            for child in node.children:
                checksum = short_checksum(child.short)
                if child.name != short_display(child.short):
                    for slot in lfn_slots(child.name, checksum):
                        body += slot
                attributes = 0x10 if child.is_dir else 0x20
                body += entry(child.short, attributes, child.cluster, 0 if child.is_dir else child.size)
            body += b"\0" * (node.clusters * cluster_bytes - len(body))
            image[data_offset(node.cluster) : data_offset(node.cluster) + len(body)] = body
        elif node.size:
            start = data_offset(node.cluster)
            image[start : start + node.size] = node.data

    # The FAT, twice.
    for copy in range(FAT_COUNT):
        base = (RESERVED_SECTORS + copy * fat_sectors) * BYTES_PER_SECTOR
        for index, value in enumerate(fat):
            image[base + index * 4 : base + index * 4 + 4] = value.to_bytes(4, "little")

    # The boot sector.
    boot = bytearray(BYTES_PER_SECTOR)
    boot[0:3] = b"\xEB\x3C\x90"
    boot[3:11] = b"MSWIN4.1"
    boot[11:13] = BYTES_PER_SECTOR.to_bytes(2, "little")
    boot[13] = SECTORS_PER_CLUSTER
    boot[14:16] = RESERVED_SECTORS.to_bytes(2, "little")
    boot[16] = FAT_COUNT
    boot[21] = 0xF8
    boot[24:26] = (63).to_bytes(2, "little")
    boot[26:28] = (255).to_bytes(2, "little")
    boot[32:36] = total.to_bytes(4, "little")
    boot[36:40] = fat_sectors.to_bytes(4, "little")
    boot[44:48] = tree.cluster.to_bytes(4, "little")
    boot[48:50] = (1).to_bytes(2, "little")
    boot[50:52] = (6).to_bytes(2, "little")
    boot[64] = 0x80
    boot[66] = 0x29
    boot[67:71] = VOLUME_ID.to_bytes(4, "little")
    boot[71:82] = LABEL
    boot[82:90] = b"FAT32   "
    boot[510:512] = b"\x55\xAA"
    image[0:BYTES_PER_SECTOR] = boot
    image[6 * BYTES_PER_SECTOR : 7 * BYTES_PER_SECTOR] = boot

    # The FSInfo sector, so a host that mounts the image is not confused.
    info = bytearray(BYTES_PER_SECTOR)
    info[0:4] = b"RRaA"
    info[0x1E4:0x1E8] = b"rrAa"
    info[0x1E8:0x1EC] = (0xFFFFFFFF).to_bytes(4, "little")
    info[0x1EC:0x1F0] = (0xFFFFFFFF).to_bytes(4, "little")
    info[0x1FE:0x200] = b"\x55\xAA"
    image[BYTES_PER_SECTOR : 2 * BYTES_PER_SECTOR] = info

    bytes_out = bytes(image)
    digest = hashlib.sha256(bytes_out).hexdigest()
    if arguments.check:
        if not out.exists():
            print(f"make-card: {out} is missing", file=sys.stderr)
            return 1
        current = out.read_bytes()
        if current != bytes_out:
            print(
                f"make-card: {out} does not match its sources "
                f"(committed {hashlib.sha256(current).hexdigest()[:12]}, built {digest[:12]})",
                file=sys.stderr,
            )
            return 1
        print(f"make-card: ok ({len(bytes_out)} bytes, sha256 {digest[:12]})")
        return 0

    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(bytes_out)
    books = [node.name for node in order if not node.is_dir]
    shown = ", ".join(books[:3]) + (f", ... {len(books)} in all" if len(books) > 3 else "")
    label = out.relative_to(ROOT) if out.is_relative_to(ROOT) else out
    print(f"wrote {label} ({len(bytes_out)} bytes, sha256 {digest[:12]}, books: {shown})")
    return 0


def short_display(short: bytes) -> str:
    """How a host names the 8.3 entry, so an unnecessary LFN is skipped."""
    base = short[:8].decode("ascii").rstrip()
    ext = short[8:11].decode("ascii").rstrip()
    return f"{base}.{ext}" if ext else base


if __name__ == "__main__":
    raise SystemExit(main())
