#!/usr/bin/env python3
"""A fake `adb` that pretends to be the teXet TB-176FL in recovery mode.

It exists so the capture path of `scripts/adb-snapshot.py` can be tested
*without* the device: the collector is the one piece of the bring-up that has
to work the moment the owner power-cycles the book, and it has bitten us once
already (a `NameError` that only surfaced when the window opened).

The fake answers:
  * `adb devices`            -> the book, `device` state;
  * `adb -s <serial> shell`  -> the requested `===FILE:<name>===` blocks with
                                plausible bodies (a real `/proc/mtd`, a real
                                `/proc/cpuinfo`, ...);
  * `adb -s <serial> root`   -> "restarting adbd as root";
  * `adb -s <serial> exec-out dd ...` -> a blob with the `rkf:v` container
                                magic, so the NAND hunt finds something;
  * `adb -s <serial> reconnect` -> nothing (success).

Usage: put this directory first on PATH and run the collector as usual.
"""
from __future__ import annotations

import re
import sys

SERIAL = "0123456789ABCDEF"

MTD = """dev: mtd0: 00020000 00010000 "misc"
dev: mtd1: 00040000 00020000 "kernel"
dev: mtd2: 00080000 00040000 "boot"
dev: mtd3: 00080000 00040000 "recovery"
dev: mtd4: 003c0000 01e00000 "backup"
dev: mtd5: 001d0000 00e80000 "cache"
dev: mtd6: 00800000 00400000 "userdata"
dev: mtd7: 00010000 00008000 "kpanic"
dev: mtd8: 00400000 00200000 "system"
dev: mtd9: 1e000000 0f000000 "user"
"""

BODIES = {
    "cmdline": "console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init "
               "initrd=0x62000000,0x800000 mtdparts=rk29xxnand:0x00002000@0x00002000(misc),...\n",
    "cpuinfo": "Processor\t: ARMv7 Processor rev 1 (v7l)\nprocessor\t: 0\n"
               "model name\t: ARMv7 Processor rev 1 (v7l)\nBogoMIPS\t: 958.00\n"
               "Features\t: swp half thumb fastmult vfp edsp neon v5v6 v6k\n",
    "meminfo": "MemTotal:        254048 kB\nMemFree:         180000 kB\n",
    "mtd": MTD,
    "partitions": "major minor  #blocks  name\n"
                  " 81        0    131072 p1\n 81        1    262144 p2\n",
    "iomem": "10104000-10107fff : rockchip-vcodec\n"
             "10114000-10117fff : rk29-ebc\n"
             "6be00000-6befffff : ebc-buf\n",
    "interrupts": "CPU:0\n 47:      12   rk29-ebc\n",
    "version": "Linux version 2.6.32.27 (songhongyang@xrz123-OptiPlex-780) ...",
    "uptime": "12345.67 98765.43\n",
    "devices": "Character devices:\n  4 tty\n 10 misc\n",
    "dt_model": "teXet TB-176FL",
    "self_status": "Name:\tadbd\nUid:\t0\t0\t0\t0\n",
    "id": "uid=0(root) gid=0(root) groups=0(root),1009(system) context=u:r:adbd:s0\n",
    "whoami": "root\n",
    "uname": "Linux localhost 2.6.32.27 #1870 PREEMPT Thu Jan 23 14:02:33 CST 2014\n",
    "ls_dev": "crw-rw-rw- 1 root root 4, 64 Jan  1 1970 tty\n"
              "brw-rw---- 1 root root 90, 0 Jan  1 1970 mtd0\n",
    "ls_dev_graphics": "fb0\n",
    "ls_dev_ebc": "crw-rw-rw- 1 root root 250, 0 Jan  1 1970 ebc\n",
    "ls_mtd": "brw-rw---- 1 root root 90, 0 Jan  1 1970 mtd0\n"
              "brw-rw---- 1 root root 90, 1 Jan  1 1970 mtd1\n",
    "ls_leds": "leds\n",
    "ls_backlight": "backlight\n",
    "ls_input": "event0\n",
    "ls_root": "bin   dev   etc   proc   system   vendor\n",
    "dmesg_filtered": "[    0.000000] rk29-ebc: ebc probe, panel 800x600\n"
                      "[    1.234567] rk29-ebc: lut from nand, 119 phases\n",
    "getprop": "[ro.product.model]: [TB-176FL]\n",
    "ls_system_bin": "app_process  sh  su\n",
    "ls_sbin": "init  ueventd\n",
    "ls_etc": "hosts\n",
    "ls_storage": "/mnt\n/media\n",
    "df": "/dev/block/mtdblock9  3.9G  1.2G  2.7G  31%\n",
    "fb_sysfs": "16\n3200\n800\n600\n",
}


def fake_shell(script: str) -> int:
    """A tiny shell.

    It understands just enough to be faithful:

    * `echo "===FILE:<name>==="` prints the marker **and** that file's body —
      the real device's `cat` is what produces the body;
    * any other `echo` prints its argument. The collector's shell probe is
      exactly that (`echo __SHELL_OK__`), so the fake has to answer it: a
      probe the fake ignores would make the collector believe the transport is
      stale and never take a snapshot.
    """
    out = []
    for part in script.split(";"):
        part = part.strip()
        if not part:
            continue
        marker = re.fullmatch(r'echo\s+"===FILE:(\w+)==="', part)
        if marker:
            name = marker.group(1)
            out.append(f"===FILE:{name}===")
            if name != "END":
                body = BODIES.get(name, f"(fake) {name}\n")
                out.append(body.rstrip("\n"))
            continue
        echoed = re.fullmatch(r'echo\s+(?:"([^"]*)"|(\S+))', part)
        if echoed:
            out.append(echoed.group(1) if echoed.group(1) is not None else echoed.group(2))
            continue
        # Any other command (the `cat`s) produces its body with its marker.
    print("\n".join(out))
    return 0


def main(argv: list[str]) -> int:
    args = argv[1:]
    if not args:
        return 2
    if args[0] == "devices":
        print("List of devices attached")
        print(f"{SERIAL}\tdevice")
        return 0
    if "-s" in args:
        args = args[args.index("-s") + 2:]
    if not args:
        return 2
    verb = args[0]
    if verb == "shell":
        return fake_shell(args[1] if len(args) > 1 else "")
    if verb == "root":
        print("restarting adbd as root")
        return 0
    if verb == "reconnect":
        return 0
    if verb == "exec-out":
        # a NAND read: hand back a blob with the waveform container magic
        blob = bytearray(4096)
        blob[8:13] = b"rkf:v"
        blob[0x1C:0x21] = b"Einks"
        sys.stdout.buffer.write(bytes(blob))
        return 0
    print(f"fake-adb: unhandled {args}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
