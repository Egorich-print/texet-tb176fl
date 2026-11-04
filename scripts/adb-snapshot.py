#!/usr/bin/env python3
"""Snapshot the teXet TB-176FL over adb, resilient to its short recovery window.

Facts this script is built around (all measured on 2026-11-04):

* The book enumerates as `teXet` (Rockchip VID 0x0BB4) and starts a recovery
  adbd, serial `0123456789ABCDEF`, state `recovery`.
* The adbd lives only ~10-20 s. When it exits the USB gadget *stays* enumerated,
  so `adb devices` simply stops listing it — the window only reopens on the next
  unplug/replug.
* A USB 2.0 hub in the path breaks the handshake entirely.

So: watch the USB tree for the device, and the instant the shell answers, ask
for everything in ONE `adb shell` invocation (round-trips lose the window).

Read-only by construction: every command below only reads.
"""
import os
import re
import subprocess
import sys
import time

SERIAL = "0123456789ABCDEF"
OUT = (sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] else
       "/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/research/device/adb")
DEADLINE_S = float(sys.argv[2]) if len(sys.argv) > 2 else 3600.0
os.makedirs(OUT, exist_ok=True)

READS = [
    ("cmdline", "cat /proc/cmdline"),
    ("cpuinfo", "cat /proc/cpuinfo"),
    ("meminfo", "cat /proc/meminfo"),
    ("mtd", "cat /proc/mtd"),
    ("partitions", "cat /proc/partitions"),
    ("iomem", "cat /proc/iomem"),
    ("interrupts", "cat /proc/interrupts"),
    ("version", "cat /proc/version"),
    ("uptime", "cat /proc/uptime"),
    ("mounts", "cat /proc/mounts"),
    ("devices", "cat /proc/devices"),
    ("dt_model", "cat /proc/device-tree/model"),
    ("dmesg", "dmesg"),
    ("getprop", "getprop"),
    ("ls_root", "ls /"),
    ("ls_dev", "ls -l /dev"),
    ("ls_dev_graphics", "ls -l /dev/graphics"),
    ("ls_dev_ebc", "ls -l /dev/ebc"),
    ("ls_system_bin", "ls /system/bin"),
    ("ls_sbin", "ls /sbin"),
    ("ls_etc", "ls /etc"),
    ("ls_leds", "ls /sys/class/leds"),
    ("ls_backlight", "ls /sys/class/backlight"),
    ("ls_input", "ls /sys/class/input"),
    ("ls_storage", "ls /mnt /media /storage"),
    ("df", "df"),
    ("id", "id"),
    ("whoami", "whoami"),
    ("uname", "uname -a"),
    ("self_status", "cat /proc/self/status"),
    ("ls_mtd", "ls -l /dev/mtd*"),
    ("ls_block", "ls -l /dev/block*"),
    ("ps", "ps"),
    ("ls_root_full", "ls -la /"),
]

SCRIPT = "; ".join(f'echo "===FILE:{name}==="; {cmd} 2>&1' for name, cmd in READS)
SCRIPT += '; echo "===FILE:END==="'

ATTEMPTS = 0


def adb_state():
    try:
        out = subprocess.run(["adb", "devices"], capture_output=True, text=True,
                             timeout=20).stdout
    except Exception:
        return ""
    for line in out.splitlines()[1:]:
        parts = line.split()
        if parts and parts[0] == SERIAL:
            return parts[1] if len(parts) > 1 else ""
    return ""


def usb_present():
    try:
        out = subprocess.run(["ioreg", "-p", "IOUSB", "-w", "0"],
                             capture_output=True, text=True, timeout=20).stdout
    except Exception:
        return False
    return "teXet" in out


def snapshot(tag):
    """One attempt at the batch. Returns True when the data landed."""
    global ATTEMPTS
    ATTEMPTS += 1
    try:
        r = subprocess.run(["adb", "-s", SERIAL, "shell", SCRIPT],
                           capture_output=True, text=True, timeout=90)
    except subprocess.TimeoutExpired:
        return False
    out = (r.stdout or "") + (r.stderr or "")
    if "===FILE:" not in out:
        return False
    with open(os.path.join(OUT, f"raw-session-{tag}.txt"), "w") as f:
        f.write(out)
    print(f"[{time.strftime('%H:%M:%S')}] captured {len(out)} bytes "
          f"(attempt {ATTEMPTS}, tag {tag})", flush=True)
    cur = None
    buf = []
    for line in out.splitlines():
        if line.startswith("===FILE:") and line.endswith("==="):
            if cur is not None:
                with open(os.path.join(OUT, f"{cur}.txt"), "w") as f:
                    f.write("\n".join(buf))
            cur = line[len("===FILE:"):-3]
            buf = []
        else:
            buf.append(line)
    if cur is not None:
        with open(os.path.join(OUT, f"{cur}.txt"), "w") as f:
            f.write("\n".join(buf))
    return True


def split_done():
    return any(f.startswith("raw-session-") for f in os.listdir(OUT))


def main():
    deadline = time.time() + DEADLINE_S
    last_usb = None
    while time.time() < deadline:
        usb = usb_present()
        state = adb_state()
        if usb != last_usb:
            print(f"[{time.strftime('%H:%M:%S')}] usb={'yes' if usb else 'no'} "
                  f"adb_state='{state or '-'}'", flush=True)
            last_usb = usb
        if state in ("device", "recovery"):
            if snapshot("plain"):
                print("split into per-command files", flush=True)
                # Phase 2: if the shell is not root, ask adbd to restart as root
                # (that only restarts adbd — nothing is written to flash) and
                # take a second batch in the next window.
                status = ""
                sp = os.path.join(OUT, "self_status.txt")
                if os.path.exists(sp):
                    status = open(sp).read()
                if "Uid:\\t0" not in status:
                    print("shell is not root — trying 'adb root'", flush=True)
                    subprocess.run(["adb", "-s", SERIAL, "root"],
                                   capture_output=True, text=True, timeout=30)
                    time.sleep(2)
                    while time.time() < deadline and not split_done():
                        if adb_state() in ("device", "recovery"):
                            if snapshot("root"):
                                print("root session captured", flush=True)
                                break
                        time.sleep(0.4)
                return 0
        time.sleep(0.4)
    print(f"no session in {DEADLINE_S:.0f}s ({ATTEMPTS} attempts)", flush=True)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
