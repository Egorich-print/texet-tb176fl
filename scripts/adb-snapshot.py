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

# The order matters: the window is 10-20 s and it closes without warning,
# so the probes that answer an open question come first. `/proc/iomem` is
# the one that settles the board's peripheral map (Q-002), and `/proc/mtd`
# and the command line are cheap and confirm what the loader already said.
READS_A = [
    ("iomem", "cat /proc/iomem"),
    ("cmdline", "cat /proc/cmdline"),
    ("mtd", "cat /proc/mtd"),
    ("cpuinfo", "cat /proc/cpuinfo"),
    ("dt_model", "cat /proc/device-tree/model"),
    # The three that answer the remaining open questions: the digitiser
    # (Q-006), the frontlight (Q-005) and the battery (Q-007).
    ("input_devices", "cat /proc/bus/input/devices"),
    ("power_supply", "cat /sys/class/power_supply/*/uevent 2>&1"),
    ("backlight", "cat /sys/class/backlight/*/{brightness,max_brightness,bl_power} 2>&1"),
    ("partitions", "cat /proc/partitions"),
    ("meminfo", "cat /proc/meminfo"),
    ("interrupts", "cat /proc/interrupts"),
    ("version", "cat /proc/version"),
    ("uptime", "cat /proc/uptime"),
    ("devices", "cat /proc/devices"),
    ("dt_model", "cat /proc/device-tree/model"),
    ("self_status", "cat /proc/self/status"),
    ("id", "id"),
    ("whoami", "whoami"),
    ("uname", "uname -a"),
    ("ls_dev", "ls -l /dev"),
    ("ls_dev_graphics", "ls -l /dev/graphics"),
    ("ls_dev_ebc", "ls -l /dev/ebc"),
    ("ls_mtd", "ls -l /dev/mtd*"),
    ("ls_leds", "ls /sys/class/leds"),
    ("ls_backlight", "ls /sys/class/backlight"),
    ("ls_input", "ls /sys/class/input"),
    ("ls_root", "ls /"),
]

# The heavy batch: dmesg is filtered ON DEVICE, because a full dmesg is
# hundreds of kilobytes and the recovery window is only ~10-20 s.
READS_B = [
    ("dmesg_filtered",
     "dmesg 2>&1 | grep -iE 'ebc|epd|eink|panel|framebuffer|fb0|lcdc|waveform|"
     "backlight|nand|mtd|memory|reserved|bootloader|ram|conso' | head -300"),
    ("getprop", "getprop"),
    ("ls_system_bin", "ls /system/bin"),
    ("ls_sbin", "ls /sbin"),
    ("ls_etc", "ls /etc"),
    ("ls_storage", "ls /mnt /media /storage"),
    ("df", "df"),
    ("fb_sysfs", "ls /sys/class/graphics 2>&1; cat /sys/class/graphics/fb0/bits_per_pixel "
                 "/sys/class/graphics/fb0/line_length /sys/class/graphics/fb0/xres "
                 "/sys/class/graphics/fb0/yres 2>&1"),
]

def make_script(reads):
    s = "; ".join(f'echo "===FILE:{name}==="; {cmd} 2>&1' for name, cmd in reads)
    return s + '; echo "===FILE:END==="'


SCRIPT_A = make_script(READS_A)
SCRIPT_B = make_script(READS_B)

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


def usb_state():
    """(present, node-id) for the book's USB device.

    The node id changes on every re-enumeration, i.e. every time the book
    reboots or its USB cable is re-plugged — which is the signal that a fresh
    recovery window may have opened.
    """
    try:
        # The device's properties are only shown with the recursive form.
        out = subprocess.run(
            ["ioreg", "-p", "IOUSB", "-w", "0", "-r", "-c", "IOUSBHostDevice"],
            capture_output=True, text=True, timeout=20).stdout
    except Exception:
        return False, ""
    for line in out.splitlines():
        if "teXet@" in line:
            name = re.search(r"teXet@[0-9a-fA-F]+", line)
            node = re.search(r"id 0x[0-9a-fA-F]+", line)
            return True, " ".join(x.group(0) for x in (name, node) if x)
    # The book in LOADER mode (Rockchip VID 0x2207) enumerates under its own
    # name, not as "teXet" — and seeing it is exactly the signal that the
    # book is about to re-enumerate. That is the moment to drop a stale adb
    # transport, so the next window is not hidden behind a dead handle.
    if '"idVendor" = 8711' in out:  # 0x2207, Rockchip
        return True, "loader(0x2207)"
    return False, ""


def reconnect_book():
    """Drop the stale transport for the book only, then let adb re-establish it.

    The transport dies with `read failed` while the USB gadget stays
    enumerated, so the adb server can hold a dead handle that hides the next
    window. `adb -s <serial> reconnect` is targeted at the book and leaves
    other adb clients (e.g. the phone) alone.
    """
    for cmd in (["adb", "-s", SERIAL, "reconnect"],
                ["adb", "-s", SERIAL, "reconnect", "offline"]):
        try:
            subprocess.run(cmd, capture_output=True, text=True, timeout=20)
        except Exception:
            pass
    time.sleep(1.0)


def snapshot(tag, script=None):
    """One attempt at the batch. Returns True when the data landed."""
    global ATTEMPTS
    ATTEMPTS += 1
    # The output is streamed, not collected at the end: the session can die
    # at any moment, and what arrived before it died is still evidence.
    # Waiting for the process to finish would throw it away.
    path = os.path.join(OUT, f"raw-session-{tag}.txt")
    try:
        proc = subprocess.Popen(
            ["adb", "-s", SERIAL, "shell", script or SCRIPT_A],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        )
    except Exception as exc:  # noqa: BLE001
        print(f"[{time.strftime('%H:%M:%S')}] cannot start the shell: {exc}", flush=True)
        return False
    out = ""
    try:
        with open(path, "w") as f:
            deadline = time.time() + 90
            for line in proc.stdout:
                out += line
                f.write(line)
                f.flush()
                if time.time() > deadline:
                    break
    except Exception as exc:  # noqa: BLE001
        print(f"[{time.strftime('%H:%M:%S')}] the stream broke: {exc}", flush=True)
    finally:
        try:
            proc.kill()
        except Exception:  # noqa: BLE001
            pass
        proc.wait()
    if "===FILE:" not in out:
        return False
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



def mtd_partitions():
    """Parse /proc/mtd into [(index, name, size_bytes), ...]."""
    path = os.path.join(OUT, "mtd.txt")
    if not os.path.exists(path):
        return []
    out = []
    for line in open(path, errors="replace"):
        # The real /proc/mtd lines start with "dev: " — matching only "mtd0:"
        # made the parser find nothing and the NAND scan was silently skipped.
        m = re.match(r"(?:dev:\s*)?mtd(\d+):\s*([0-9a-fA-F]+)\s+(\S+)\s+\"(\S+)\"",
                     line.strip())
        if m:
            out.append((int(m.group(1)), m.group(4), int(m.group(2), 16)))
    return out


def phase3_waveform():
    """Look for the vendor waveform container ('rkf:v') in the device's flash.

    The whole factory update image was scanned and contains no 'rkf:v' and no
    'Einks' magic, so the waveform must live in the device's own NAND - most
    likely in the big 'user' partition. Reading it needs access to /dev/mtd*,
    so this runs after the root escalation.
    """
    parts = mtd_partitions()
    if not parts:
        print("no /proc/mtd - skipping the NAND scan", flush=True)
        return []
    print(f"NAND scan over {len(parts)} partitions", flush=True)
    found = []
    for idx, name, size in parts:
        # 2 MiB from the start of each partition; the big 'user' partition gets
        # more, because a header can sit anywhere near its start.
        want = 8 * 1024 * 1024 if size > 64 * 1024 * 1024 else min(size, 2 * 1024 * 1024)
        dest = os.path.join(OUT, f"mtd{idx}-{name}-head.bin")
        try:
            with open(dest, "wb") as fh:
                subprocess.run(
                    ["adb", "-s", SERIAL, "exec-out",
                     f"dd if=/dev/mtd{idx} bs=1024 count={want // 1024} 2>/dev/null"],
                    stdout=fh, stderr=subprocess.DEVNULL, timeout=120)
        except Exception as exc:  # noqa: BLE001
            print(f"  mtd{idx} {name}: {exc}", flush=True)
            continue
        size_read = os.path.getsize(dest)
        blob = open(dest, "rb").read()
        # Two signatures: the container's magic ('rkf:v' at +8 of the file) and
        # the file's own name in a FAT directory ('waveform.rkf').
        hits = []
        if b"rkf:v" in blob:
            hits.append(("rkf:v", blob.find(b"rkf:v")))
        if b"waveform.rkf" in blob:
            hits.append(("waveform.rkf", blob.find(b"waveform.rkf")))
        if hits:
            for what, off in hits:
                print(f"  *** mtd{idx} ({name}): '{what}' at +{off} of {size_read} bytes",
                      flush=True)
                found.append((idx, name, off, dest, what))
        else:
            print(f"  mtd{idx} {name}: {size_read} bytes, no 'rkf:v'", flush=True)
    if found:
        with open(os.path.join(OUT, "waveform-hits.txt"), "w") as fh:
            for idx, name, off, dest, what in found:
                fh.write(f"mtd{idx} {name} +{off} {dest} {what}\n")
        print("waveform container found - see waveform-hits.txt", flush=True)
    else:
        print("no waveform signature in the sampled partition heads. NOTE: this "
              "scan only reads the first 2 MiB (8 MiB for big partitions) - "
              "the file can sit anywhere in the FAT volume. The full scan is "
              "scripts/rkflashtool-nand-hunt.py in Rockchip LOADER mode.",
              flush=True)
    return found


def split_done(tag: str) -> bool:
    """True when the given tag's raw session file already landed."""
    return os.path.exists(os.path.join(OUT, f"raw-session-{tag}.txt"))


def main():
    deadline = time.time() + DEADLINE_S
    last_usb = None
    last_reconnect = 0.0
    while time.time() < deadline:
        usb, node = usb_state()
        state = adb_state()
        if node != last_usb:
            print(f"[{time.strftime('%H:%M:%S')}] usb={'yes' if usb else 'no'} "
                  f"adb_state='{state or '-'}' {node[:70]}", flush=True)
            last_usb = node
            if usb and not state:
                # The book just re-enumerated and adb is not answering: the
                # server may still be holding a dead handle for it. Ask for
                # a targeted rescan.
                #
                # **Only when adb is not answering.** A rescan *drops* the
                # transport, so doing it to a book that is already listed
                # would kill the very window it just opened — which is
                # exactly what happened at 23:53:59.
                reconnect_book()
                state = adb_state()
                last_reconnect = time.time()
        elif usb and not state and time.time() - last_reconnect > 5.0:
            # The gadget is enumerated but adbd is not answering: a rescan of
            # the USB bus is the cheapest way to pick up a freshly started adbd.
            reconnect_book()
            state = adb_state()
            last_reconnect = time.time()
        if state in ("device", "recovery"):
            if snapshot("A", SCRIPT_A):
                print("batch A captured (critical reads)", flush=True)
                snapshot("B", SCRIPT_B)
                print("batch B captured (dmesg/properties)", flush=True)
                # Phase 2: if the shell is not root, ask adbd to restart as root
                # (that only restarts adbd — nothing is written to flash) and
                # take a second batch in the next window.
                status = ""
                sp = os.path.join(OUT, "self_status.txt")
                if os.path.exists(sp):
                    status = open(sp).read()
                if "Uid:\t0" not in status:
                    print("shell is not root — trying 'adb root'", flush=True)
                    subprocess.run(["adb", "-s", SERIAL, "root"],
                                   capture_output=True, text=True, timeout=30)
                    time.sleep(2)
                    while time.time() < deadline and not split_done("root"):
                        if adb_state() in ("device", "recovery"):
                            if snapshot("root", SCRIPT_A):
                                print("root session captured", flush=True)
                                snapshot("rootB", SCRIPT_B)
                                break
                        time.sleep(0.4)
                # Phase 3: hunt the E-Ink waveform container in the device flash.
                phase3_waveform()
                return 0
        time.sleep(0.4)
    print(f"no session in {DEADLINE_S:.0f}s ({ATTEMPTS} attempts)", flush=True)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
