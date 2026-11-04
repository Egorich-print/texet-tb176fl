#!/usr/bin/env python3
"""Snapshot the teXet over adb in a single shot.

The book's recovery adbd accepts a connection only briefly before the link
drops to `offline`. So instead of many round-trips, everything is asked in ONE
`adb shell` invocation with `===MARKER===` separators, and the answer is split
up locally. If the attempt fails, the whole thing is retried the moment the
device re-appears.

Read-only by construction: every command below only reads.
"""
import os
import subprocess
import sys
import time

SERIAL = "0123456789ABCDEF"
OUT = (sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] else
       "/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/research/device/adb")
DEADLINE_S = float(sys.argv[2]) if len(sys.argv) > 2 else 2400.0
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
    ("ls_dev", "ls /dev"),
    ("ls_dev_graphics", "ls /dev/graphics"),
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
    ("uname", "uname -a"),
    ("whoami", "whoami"),
    ("self_status", "cat /proc/self/status"),
    ("ls_mtd", "ls -l /dev/mtd*"),
    ("ls_block", "ls -l /dev/block*"),
    ("ls_sbin_full", "ls -l /sbin"),
    ("ls_dev_full", "ls -l /dev"),
    ("ps", "ps"),
    ("cat_property", "cat /default.prop"),
    ("ls_root_full", "ls -la /"),
    ("self_cmdline", "cat /proc/self/cmdline"),
    ("su_paths", "ls -l /sbin/su /system/bin/su /system/xbin/su /sbin/busybox /system/bin/busybox"),
    ("mount_rw", "mount"),
]

SCRIPT = "; ".join(f'echo "===FILE:{name}==="; {cmd} 2>&1' for name, cmd in READS)
SCRIPT += '; echo "===FILE:END==="'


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


def snapshot(tag):
    """Try one session; write raw-session-<tag>.txt and the split files.
    Returns True when the batch landed."""
    global attempt
    attempt += 1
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
    print(f"[{time.strftime('%H:%M:%S')}] got {len(out)} bytes "
          f"(attempt {attempt}, tag {tag})", flush=True)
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


def main():
    deadline = time.time() + DEADLINE_S
    attempt = 0
    while time.time() < deadline:
        # Do not wait for the state string: the adb server's view lags the
        # device, and a direct `adb shell` either works or fails fast.
        state = adb_state()
        if state not in ("device", "recovery"):
            try:
                probe = subprocess.run(["adb", "-s", SERIAL, "shell", "echo OK"],
                                       capture_output=True, text=True, timeout=15)
                if "OK" not in (probe.stdout or ""):
                    time.sleep(0.25)
                    continue
            except Exception:
                time.sleep(0.25)
                continue
        if snapshot("plain"):
            print("split into per-command files", flush=True)
            # Phase 2: if the shell is not root, ask adbd to restart as root
            # (non-destructive: it only restarts adbd, it does not touch flash)
            # and try again in the next window.
            status = ""
            sp = os.path.join(OUT, "self_status.txt")
            if os.path.exists(sp):
                status = open(sp).read()
            if "Uid:\t0" not in status:
                print("shell is not root — trying 'adb root'", flush=True)
                subprocess.run(["adb", "-s", SERIAL, "root"], capture_output=True,
                               text=True, timeout=30)
                time.sleep(3)
                while time.time() < deadline:
                    if adb_state() in ("device", "recovery"):
                        if snapshot("root"):
                            print("root session captured", flush=True)
                            break
                    time.sleep(0.4)
            return 0
        time.sleep(0.5)
    print(f"no successful session in {DEADLINE_S:.0f}s ({attempt} attempts)", flush=True)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
