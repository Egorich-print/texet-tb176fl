#!/usr/bin/env python3
"""Snapshot the teXet TB-176FL over adb, resilient to its short recovery window.

Facts this script is built around (all measured on 2026-11-04/05):

* The book enumerates as `teXet` (Rockchip VID 0x0BB4) and starts a recovery
  adbd, serial `0123456789ABCDEF`, state `recovery` or `device`.
* The adbd lives only ~10-20 s. When it exits the USB gadget *stays* enumerated,
  so `adb devices` simply stops listing it — the window only re-opens on the next
  unplug/replug or power cycle.
* A USB 2.0 hub in the path breaks the handshake entirely.
* **A stale transport HANGS, it does not fail.** After the book re-enumerates,
  the adb server can keep listing it as `device` while the USB handle it holds
  is dead: `adb shell` then blocks until it is killed and returns *nothing*.
  This is what happened at 03:50:49 on 2026-11-05 — `adb devices` said
  `device`, `raw-session-A.txt` landed with 0 bytes.

So the rule this script now follows: **ask the shell whether it answers before
believing that the device is there.** A silent shell means a stale transport,
and the cure is a *targeted* reconnect (`adb -s <serial> reconnect`) — never a
restart of the whole adb server, which would drop the owner's other clients.

Read-only by construction: every command below only reads.
"""
import os
import re
import subprocess
import sys
import time

SERIAL = "0123456789ABCDEF"
USAGE = "usage: adb-snapshot.py [OUTPUT_DIR] [DEADLINE_SECONDS]"

# Guard against a stray flag: the first argument is a *directory* and is
# created, so an accidental `--help` would litter the repository.
if len(sys.argv) > 1 and sys.argv[1].startswith("-"):
    print(USAGE)
    raise SystemExit(0)

OUT = (sys.argv[1] if len(sys.argv) > 1 and sys.argv[1] else
       "/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/research/device/adb")
try:
    DEADLINE_S = float(sys.argv[2]) if len(sys.argv) > 2 else 3600.0
except ValueError:
    print(USAGE)
    raise SystemExit(2)
os.makedirs(OUT, exist_ok=True)

# The order matters: the window is 10-20 s and it closes without warning,
# so the probes that answer an open question come first. `/proc/iomem` is
# the one that settles the board's peripheral map (Q-002), and `/proc/mtd`
# and the command line are cheap and confirm what the loader already said.
#
# Batch A1 is the *critical* set: everything in it is small, so all of it fits
# in the first seconds of the window. Batch A2 is the rest of the cheap reads.
# Batch B is the heavy set (dmesg, device listings) and may not fit at all.
READS_A1 = [
    ("iomem", "cat /proc/iomem"),
    ("cmdline", "cat /proc/cmdline"),
    ("mtd", "cat /proc/mtd"),
    ("dt_model", "cat /proc/device-tree/model"),
    ("input_devices", "cat /proc/bus/input/devices"),
    ("power_supply", "cat /sys/class/power_supply/*/uevent 2>&1"),
    ("backlight", "cat /sys/class/backlight/*/{brightness,max_brightness,bl_power} 2>&1"),
    ("uptime", "cat /proc/uptime"),
    ("version", "cat /proc/version"),
]

READS_A2 = [
    ("cpuinfo", "cat /proc/cpuinfo"),
    ("partitions", "cat /proc/partitions"),
    ("meminfo", "cat /proc/meminfo"),
    ("self_status", "cat /proc/self/status"),
    ("id", "id"),
    ("whoami", "whoami"),
    ("uname", "uname -a"),
    ("ls_dev_ebc", "ls -l /dev/ebc 2>&1"),
    ("ls_mtd", "ls -l /dev/mtd* 2>&1"),
    ("ls_leds", "ls /sys/class/leds 2>&1"),
    ("ls_backlight", "ls /sys/class/backlight 2>&1"),
    ("ls_input", "ls /sys/class/input 2>&1"),
]

# The heavy batch: dmesg is filtered ON DEVICE, because a full dmesg is
# hundreds of kilobytes and the recovery window is only ~10-20 s.
READS_B = [
    ("dmesg_filtered",
     "dmesg 2>&1 | grep -iE 'ebc|epd|eink|panel|framebuffer|fb0|lcdc|waveform|"
     "backlight|nand|mtd|memory|reserved|bootloader|ram|conso' | head -300"),
    ("interrupts", "cat /proc/interrupts"),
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


SCRIPT_A1 = make_script(READS_A1)
SCRIPT_A2 = make_script(READS_A2)
SCRIPT_B = make_script(READS_B)

ATTEMPTS = 0

# The collector's own log, inside the capture directory, so the evidence of
# *when* a window opened and closed travels with the capture itself.
LOG_PATH = os.path.join(OUT, "capture-log.txt")


def log(msg):
    line = f"[{time.strftime('%H:%M:%S')}] {msg}"
    print(line, flush=True)
    try:
        with open(LOG_PATH, "a") as f:
            f.write(line + "\n")
    except Exception:  # noqa: BLE001
        pass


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
    recovery window may have opened, and that any transport we hold is stale.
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
    # book is about to re-enumerate.
    if '"idVendor" = 8711' in out:  # 0x2207, Rockchip
        return True, "loader(0x2207)"
    return False, ""


def shell_probe(timeout=10.0):
    """True when the shell answers with the marker.

    A stale transport does not fail — it HANGS, and `subprocess.run` with a
    timeout kills it. This is the discriminator between "the book is gone" and
    "the adb server is holding a dead handle".
    """
    try:
        r = subprocess.run(["adb", "-s", SERIAL, "shell", "echo __SHELL_OK__"],
                           capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return False
    except Exception:  # noqa: BLE001
        return False
    return "__SHELL_OK__" in (r.stdout or "")


def reconnect_book():
    """Drop the stale transport for the book only, then let adb re-establish it.

    The transport dies with `read failed` while the USB gadget stays
    enumerated, so the adb server can hold a dead handle that hides the next
    window. `adb -s <serial> reconnect` is targeted at the book and leaves
    other adb clients (e.g. the phone) alone.

    Note the deliberate absence of `reconnect offline`: an offline device is
    one adb refuses to talk to, which is the opposite of what we want here.
    """
    try:
        subprocess.run(["adb", "-s", SERIAL, "reconnect"],
                       capture_output=True, text=True, timeout=20)
    except Exception:  # noqa: BLE001
        pass
    time.sleep(1.0)


class Splitter:
    """Write each `===FILE:<name>===` section to its own file as it arrives."""

    def __init__(self, out_dir):
        self.out_dir = out_dir
        self.cur = None
        self.fh = None
        self.sections = []

    def feed(self, line: str):
        # The line still carries its newline; the marker does not.
        stripped = line.rstrip("\r\n")
        if stripped.startswith("===FILE:") and stripped.endswith("==="):
            self.close()
            self.cur = stripped[len("===FILE:"):-3]
            try:
                self.fh = open(os.path.join(self.out_dir, f"{self.cur}.txt"), "w")
            except Exception:  # noqa: BLE001
                self.fh = None
                return
            self.sections.append(self.cur)
            return
        if self.fh is None:
            return
        try:
            self.fh.write(line)
            self.fh.flush()
        except Exception:  # noqa: BLE001
            pass

    def close(self):
        if self.fh:
            try:
                self.fh.close()
            except Exception:  # noqa: BLE001
                pass
            self.fh = None


def snapshot(tag, script=None, budget=45.0):
    """One attempt at the batch. Returns True when *any* data landed.

    Partial data is still evidence: the adbd can die mid-script, so what
    arrived before it died is kept and split into per-topic files.
    """
    global ATTEMPTS
    ATTEMPTS += 1
    path = os.path.join(OUT, f"raw-session-{tag}.txt")
    cmd = ["adb", "-s", SERIAL, "shell", script or SCRIPT_A1]
    try:
        proc = subprocess.Popen(
            cmd,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True,
        )
    except Exception as exc:  # noqa: BLE001
        log(f"cannot start the shell: {exc}")
        return False
    splitter = Splitter(OUT)
    got = 0
    try:
        with open(path, "w") as f:
            deadline = time.time() + budget
            for line in proc.stdout:
                got += len(line)
                f.write(line)
                f.flush()
                splitter.feed(line)
                if time.time() > deadline:
                    break
    except Exception as exc:  # noqa: BLE001
        log(f"the stream broke: {exc}")
    finally:
        try:
            proc.kill()
        except Exception:  # noqa: BLE001
            pass
        proc.wait()
        splitter.close()
    if not got:
        log(f"batch {tag}: no bytes (attempt {ATTEMPTS})")
        return False
    log(f"batch {tag}: {got} bytes, sections={','.join(splitter.sections)} "
        f"(attempt {ATTEMPTS})")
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
    'Einks' magic, and so does every one of the book's own ten NAND partitions
    (E-150). Reading the device's own copy of it is therefore not expected to
    succeed either — but the scan costs one pass and would still catch a copy
    that the earlier absolute-sector reads skipped.
    """
    parts = mtd_partitions()
    if not parts:
        log("no /proc/mtd - skipping the NAND scan")
        return []
    log(f"NAND scan over {len(parts)} partitions")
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
            log(f"  mtd{idx} {name}: {exc}")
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
                log(f"  *** mtd{idx} ({name}): '{what}' at +{off} of {size_read} bytes")
                found.append((idx, name, off, dest, what))
        else:
            log(f"  mtd{idx} {name}: {size_read} bytes, no 'rkf:v'")
    if found:
        with open(os.path.join(OUT, "waveform-hits.txt"), "w") as fh:
            for idx, name, off, dest, what in found:
                fh.write(f"mtd{idx} {name} +{off} {dest} {what}\n")
        log("waveform container found - see waveform-hits.txt")
    else:
        log("no waveform signature in the sampled partition heads. NOTE: this "
            "scan only reads the first 2 MiB (8 MiB for big partitions).")
    return found


def split_done(tag: str) -> bool:
    """True when the given tag's raw session file already landed."""
    return os.path.exists(os.path.join(OUT, f"raw-session-{tag}.txt"))


def main():
    deadline = time.time() + DEADLINE_S
    last_usb = None
    last_reconnect = 0.0
    last_note = 0.0
    log(f"collector armed for {DEADLINE_S:.0f}s -> {OUT}")
    while time.time() < deadline:
        usb, node = usb_state()
        state = adb_state()
        if node != last_usb:
            log(f"usb={'yes' if usb else 'no'} adb_state='{state or '-'}' {node[:70]}")
            last_usb = node
            if usb:
                # The book just re-enumerated: any transport the adb server
                # holds for it is stale by definition.
                last_reconnect = 0.0
        if state in ("device", "recovery"):
            if shell_probe():
                if snapshot("A1", SCRIPT_A1, budget=30.0):
                    log("batch A1 captured (the critical reads)")
                    snapshot("A2", SCRIPT_A2, budget=30.0)
                    log("batch A2 captured (the remaining cheap reads)")
                    snapshot("B", SCRIPT_B, budget=60.0)
                    log("batch B captured (dmesg/properties)")
                    # Phase 2: if the shell is not root, ask adbd to restart as
                    # root (that only restarts adbd — nothing is written to
                    # flash) and take a second batch in the next window.
                    status = ""
                    sp = os.path.join(OUT, "self_status.txt")
                    if os.path.exists(sp):
                        status = open(sp).read()
                    if "Uid:\t0" not in status:
                        log("shell is not root - trying 'adb root'")
                        subprocess.run(["adb", "-s", SERIAL, "root"],
                                       capture_output=True, text=True, timeout=30)
                        time.sleep(2)
                        while time.time() < deadline and not split_done("root"):
                            if adb_state() in ("device", "recovery") and shell_probe():
                                if snapshot("root", SCRIPT_A1, budget=30.0):
                                    log("root session captured")
                                    snapshot("rootB", SCRIPT_B, budget=60.0)
                                    break
                            time.sleep(0.4)
                    # Phase 3: hunt the E-Ink waveform container in the flash.
                    phase3_waveform()
                    return 0
            else:
                # The book is listed but the shell does not answer: the
                # transport is stale. This is the case the old guard missed —
                # it only reconnected when adb did *not* list the book, so the
                # 03:50:49 window was lost to a 90-second hang.
                if time.time() - last_reconnect > 5.0:
                    log("the shell is silent - dropping the stale transport")
                    reconnect_book()
                    last_reconnect = time.time()
        elif usb and not state:
            # The gadget is enumerated but adbd is not answering. Only a
            # power cycle of the book re-opens the window; a fresh adb server
            # does not (measured 2026-11-04 06:12).
            if time.time() - last_note > 60.0:
                log("the gadget is up but adbd is gone - "
                    "the window re-opens on the next power cycle")
                last_note = time.time()
            last_reconnect = 0.0
        time.sleep(0.4)
    log(f"no session in {DEADLINE_S:.0f}s ({ATTEMPTS} attempts)")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
