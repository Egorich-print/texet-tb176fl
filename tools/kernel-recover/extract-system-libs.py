#!/usr/bin/env python3
"""Extract the factory userland's E-Ink libraries from `system.img` and name them.

The factory `system` partition is an ext2+journal filesystem whose root **is**
`/system`, so the Android userland lives at `/lib`, `/framework` and `/app`
*inside* the image — not one level deeper. `ext3.py` (next door) reads one
file at a time; this script walks `/lib` in a single pass, writes out the
libraries the E-Ink chain is made of, and prints each one's identity (size,
SHA-256) together with the strings the chain's claims are read from.

The blob itself is proprietary and git-ignored
(`research/factory-firmware/extracted/carved/`); this script only reads it.

Usage:
    extract-system-libs.py <system.img> [--out DIR] [--all] [--quiet]

    --out DIR   where to write the extracted files (default: a temporary
                directory that is printed and then removed)
    --all       extract every file under /lib, not just the E-Ink chain
    --quiet     print the identity table only, no strings

Nothing here flashes, writes to a device or touches the network: it is a
read-only reader plus a file copy.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ext3 import Ext3  # noqa: E402

#: The libraries the E-Ink chain is made of, and what each one contributes.
CHAIN = {
    "lib/libsurfaceflinger.so": "the server side: onTransact, the vendor codes, the layer mode field",
    "lib/libui.so": "FramebufferNativeWindow::requestEpdMode and the four vendor hooks",
    "lib/libsurfaceflinger_client.so": "the client proxy for the 'display' service",
    "lib/libandroid_servers.so": "android::sEpdDevice and the EpdService native part",
    "lib/hw/gralloc.rk29board.so": "the /dev/ebc owner: the 56-byte EBC descriptor and its mode field",
    "lib/hw/epd.rk29board.so": "the EPD HWC stub: fb0 ioctls 0x6004/0x6005/0x6006",
    "lib/hw/copybit.rk29board.so": "FullScreenSubDityFlag",
}

#: Strings whose owner decides which library really carries a claim.
MARKERS = (
    "/dev/ebc",
    "/dev/graphics/fb0",
    "newA2Region",
    "fb_setA2Region",
    "FullScreenSubDityFlag",
    "EpdHalStub",
    "ebc_fd",
    "GET_EBC_BUFFER",
    "SET_EBC_SEND_BUFFER",
    "requestEpdMode",
    "sEpdDevice",
    "EpdService",
)


def walk(ext: Ext3, path: str, dest: str) -> list[str]:
    """Copy every file under `path` into `dest`; return the paths written."""
    written: list[str] = []
    ino = ext.lookup(path)
    for name, child, ftype in ext.listdir(ino):
        if name in (".", ".."):
            continue
        child_path = path.rstrip("/") + "/" + name
        out = os.path.join(dest, name)
        if ftype == 2:  # directory
            os.makedirs(out, exist_ok=True)
            written.extend(walk(ext, child_path, out))
        else:
            os.makedirs(os.path.dirname(out), exist_ok=True)
            with open(out, "wb") as fh:
                fh.write(ext.read(ext.inode(child)))
            written.append(child_path)
    return written


def strings_of(path: str) -> list[str]:
    """The printable runs of `path`, ASCII only — enough to place a claim."""
    data = open(path, "rb").read()
    out: list[str] = []
    run = bytearray()
    for byte in data:
        if 0x20 <= byte < 0x7F:
            run.append(byte)
        else:
            if len(run) >= 5:
                out.append(run.decode("ascii"))
            run = bytearray()
    if len(run) >= 5:
        out.append(run.decode("ascii"))
    return out


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("image", help="the factory system.img (git-ignored blob)")
    ap.add_argument("--out", help="directory to write the extracted files into")
    ap.add_argument("--all", action="store_true", help="extract every file under /lib")
    ap.add_argument("--quiet", action="store_true", help="identity table only")
    args = ap.parse_args(argv)

    if not os.path.exists(args.image):
        print(f"no such image: {args.image}", file=sys.stderr)
        return 2

    ext = Ext3(args.image)
    tmp = None
    if args.out:
        out = args.out
        os.makedirs(out, exist_ok=True)
    else:
        tmp = tempfile.mkdtemp(prefix="tb176-syslib-")
        out = tmp

    try:
        wanted = sorted(CHAIN) if not args.all else None
        print(f"image: {args.image}")
        print(f"volume: {ext.volume_name!r}  block size: {ext.block_size}  "
              f"blocks: {ext.blocks_count}")
        print()

        if wanted is None:
            names = walk(ext, "/lib", out)
            print(f"extracted {len(names)} files under /lib into {out}")
            print()
            for rel in sorted(CHAIN):
                path = os.path.join(out, rel.split("/", 1)[1])
                if not os.path.exists(path):
                    continue
                report(path, rel, args.quiet)
            return 0

        for rel in wanted:
            try:
                ino = ext.lookup("/" + rel)
            except FileNotFoundError:
                print(f"  {rel:36s} — absent from this image")
                continue
            data = ext.read(ext.inode(ino))
            path = os.path.join(out, rel.split("/", 1)[1])
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "wb") as fh:
                fh.write(data)
            report(path, rel, args.quiet)
    finally:
        if tmp:
            shutil.rmtree(tmp, ignore_errors=True)

    return 0


def report(path: str, rel: str, quiet: bool) -> None:
    """Print one library's identity, its role and the markers it carries."""
    data = open(path, "rb").read()
    digest = hashlib.sha256(data).hexdigest()
    print(f"{rel}")
    print(f"    size   {len(data)}")
    print(f"    sha256 {digest}")
    print(f"    role   {CHAIN.get(rel, '')}")
    if not quiet:
        # A marker is usually a substring of a longer run (a mangled symbol
        # name, a path inside a message), so match on the joined text.
        blob = "\n".join(strings_of(path))
        hits = sorted(m for m in MARKERS if m in blob)
        if hits:
            print("    markers " + ", ".join(hits))
    print()


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
