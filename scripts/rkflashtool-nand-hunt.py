#!/usr/bin/env python3
"""Read-only NAND capture from a teXet TB-176FL in Rockchip LOADER/MASKROM mode.

Why this route exists
---------------------
The adb route (`scripts/adb-snapshot.py`) needs the recovery adbd, which lives
only ~10-20 s and only reopens after the book is *power-cycled*. The vendor's
own flashing tool uses a different USB mode: power off -> hold "enter main
menu" -> plug micro-USB -> the board enumerates as a Rockchip LOADER device
(VID 0x2207). In that mode the USB loader is already running, so rkflashtool
can read the chip version, the NAND geometry, the parameter block and any
partition - no short window, no root, no writes.

Safety
------
Read-only by construction. Only the version, NAND-info, parameter-fetch and
partition-read verbs are used. Nothing is written to flash, no partition is
erased, and the ID block is left alone - the vendor's "Erase IDB" step is NOT
needed and NOT performed (see research/boot/FLASHING-PROCEDURE.md).

Usage
-----
    scripts/rkflashtool-nand-hunt.py [outdir] [deadline_s]

The script waits for the device for `deadline_s` seconds, then captures.
"""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(REPO, "tools/kernel-recover"))
from validate_lut_blob import validate as validate_lut  # noqa: E402

OUT = (sys.argv[1] if len(sys.argv) > 1 and sys.argv[1]
       else os.path.join(REPO, "research/device/rkflashtool"))
DEADLINE_S = float(sys.argv[2]) if len(sys.argv) > 2 else 3600.0

MAGICS = (b"rkf:v", b"Einks", b"OED")
CHUNK = 1 << 20
KEEP_FULL_LIMIT = 64 << 20      # store the whole partition up to this size
KEEP_HEAD = 8 << 20              # otherwise store only the first 8 MiB
WAVE_WINDOW = 0x40008            # the vendor blob: u32 size + header + payload

os.makedirs(OUT, exist_ok=True)
LOG = os.path.join(OUT, "hunt.log")


def log(msg: str) -> None:
    line = f"{time.strftime('%H:%M:%S')} {msg}"
    print(line, flush=True)
    with open(LOG, "a") as fh:
        fh.write(line + "\n")


def run(cmd: list[str], timeout: float = 120, stdout=None) -> tuple[int, bytes, bytes]:
    try:
        p = subprocess.run(cmd, stdout=stdout if stdout is not None else subprocess.PIPE,
                           stderr=subprocess.PIPE, timeout=timeout)
        return p.returncode, (p.stdout or b""), (p.stderr or b"")
    except subprocess.TimeoutExpired:
        return -1, b"", b"timeout"
    except Exception as exc:  # noqa: BLE001
        return -1, b"", str(exc).encode()


# --- device detection -------------------------------------------------------

def loader_usb_seen() -> str:
    """A one-line summary of the Rockchip-class USB devices on the bus.

    The loader mode is Rockchip VID 0x2207. The book also shows up as an
    ADB gadget (VID 0x0BB4) - that is a different mode and rkflashtool
    cannot talk to it, so the two are reported separately.
    """
    try:
        out = subprocess.run(["ioreg", "-p", "IOUSB", "-w", "0"],
                             capture_output=True, text=True, timeout=20).stdout
    except Exception:  # noqa: BLE001
        return ""
    found = []
    for line in out.splitlines():
        if "RockChip" in line or "Rockchip" in line or "rockchip" in line:
            tag = "LOADER(0x2207)" if "2207" in line else "other(ADB 0x0BB4?)"
            found.append(f"{tag} {line.strip()[:110]}")
    return " | ".join(found)


def device_present() -> bool:
    """True when the loader answers the chip-version query."""
    rc, out, err = run(["rkflashtool", "v"], timeout=30)
    blob = (out + err).decode("utf-8", "replace")
    if "cannot open device" in blob:
        return False
    if rc != 0 and "fatal" in blob:
        return False
    return True


def wait_for_device() -> bool:
    log(f"waiting for a Rockchip LOADER/MASKROM device for {DEADLINE_S:.0f}s ...")
    deadline = time.time() + DEADLINE_S
    last = None
    while time.time() < deadline:
        usb = loader_usb_seen()
        if usb and usb != last:
            log(f"usb: {usb}")
            last = usb
        if device_present():
            log("device answered - LOADER/MASKROM mode is live")
            return True
        time.sleep(3)
    log("timeout: no loader device appeared")
    return False


# --- vendor reads ------------------------------------------------------------

def chip_version() -> str:
    rc, out, err = run(["rkflashtool", "v"], timeout=60)
    text = (out + err).decode("utf-8", "replace")
    with open(os.path.join(OUT, "chip-version.txt"), "w") as fh:
        fh.write(text)
    return text


def nand_info() -> str:
    rc, out, err = run(["rkflashtool", "n"], timeout=120)
    text = (out + err).decode("utf-8", "replace")
    with open(os.path.join(OUT, "nand-info.txt"), "w") as fh:
        fh.write(text)
    return text


def parameter_block() -> bytes:
    dest = os.path.join(OUT, "parameter-block.bin")
    rc, out, err = run(["rkflashtool", "p"], timeout=120)
    with open(dest, "wb") as fh:
        fh.write(out)
    with open(os.path.join(OUT, "parameter-block.err"), "wb") as fh:
        fh.write(err)
    return out


# --- parameter block decoding ------------------------------------------------

def decode_parameter(blob: bytes) -> dict:
    """Decode the 'PARMw' block exactly like tools/firmware-extract does."""
    import importlib.util
    spec = importlib.util.spec_from_file_location(
        "extract_firmware",
        os.path.join(REPO, "tools/firmware-extract/extract_firmware.py"))
    mod = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(mod)
    except Exception as exc:  # noqa: BLE001
        log(f"parameter decoder unavailable: {exc}")
        return {}

    import mmap
    path = os.path.join(OUT, "parameter-block.bin")
    if not os.path.exists(path) or os.path.getsize(path) == 0:
        return {}
    with open(path, "rb") as fh:
        with mmap.mmap(fh.fileno(), 0, access=mmap.ACCESS_READ) as mm:
            found = mod.parse_parameter_block(mm)
            if not found:
                return {}
            params, off = found
            parts = mod.parse_mtdparts(params)
    with open(os.path.join(OUT, "parameter-decoded.txt"), "w") as fh:
        for key, val in sorted(params.items()):
            fh.write(f"{key}={val}\n")
    with open(os.path.join(OUT, "device-partitions.json"), "w") as fh:
        json.dump({"params": params, "parts": parts}, fh, indent=2)
    log(f"device parameter block decoded at +0x{off:x}, {len(parts)} partitions")
    return {"params": params, "parts": parts}


def partition_names(info: dict) -> list[str]:
    names = []
    for part in info.get("parts", []):
        name = part.get("name")
        if name and name not in names:
            names.append(name)
    return names


# --- partition scanning ------------------------------------------------------

def scan_partition(name: str, expect_bytes: int | None) -> list[tuple[int, bytes]]:
    """Stream one partition and look for the waveform container magic.

    The partition is not stored in full (the 'user' partition is ~2.8 GiB);
    only a head copy is kept as evidence.
    """
    head = os.path.join(OUT, f"part-{name}-head.bin")
    hits: list[tuple[int, bytes]] = []
    total = 0
    tail = b""
    tail_len = max(len(m) for m in MAGICS) - 1
    cmd = ["rkflashtool", "r", name]
    try:
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    except Exception as exc:  # noqa: BLE001
        log(f"  {name}: cannot start reader ({exc})")
        return hits
    try:
        with open(head, "wb") as headfh:
            while True:
                chunk = proc.stdout.read(CHUNK)
                if not chunk:
                    break
                if total < KEEP_HEAD:
                    headfh.write(chunk[: KEEP_HEAD - total])
                buf = tail + chunk
                base = total - len(tail)
                for magic in MAGICS:
                    idx = buf.find(magic)
                    while idx >= 0:
                        hits.append((base + idx, magic))
                        idx = buf.find(magic, idx + 1)
                tail = buf[-tail_len:] if tail_len else b""
                total += len(chunk)
                if total % (64 << 20) < CHUNK:
                    log(f"  {name}: {total >> 20} MiB scanned"
                        + (f", {len(hits)} hit(s)" if hits else ""))
        proc.wait(timeout=600)
    except Exception as exc:  # noqa: BLE001
        log(f"  {name}: read stopped ({exc})")
    err = b""
    try:
        err = proc.stderr.read() or b""
    except Exception:  # noqa: BLE001
        pass
    if err:
        with open(os.path.join(OUT, f"part-{name}.err"), "wb") as fh:
            fh.write(err)
    if expect_bytes is not None and total != expect_bytes:
        log(f"  {name}: NOTE - read {total} bytes, partition table says {expect_bytes}"
            " (sector unit is probably not 512 B)")
    log(f"  {name}: {total} bytes scanned, {len(hits)} magic hit(s)")
    return hits


def pull_window(partition: str, rel_offset: int, part_offset_sectors: int,
                sector_bytes: int) -> tuple[str | None, bytes]:
    """Read a window around a hit straight out of flash and store it."""
    abs_sector = part_offset_sectors + (rel_offset // sector_bytes)
    n_sectors = max(1, WAVE_WINDOW // sector_bytes)
    dest = os.path.join(OUT, f"waveform-{partition}-{rel_offset}.bin")
    rc, out, err = run(["rkflashtool", "r", str(abs_sector), str(n_sectors)],
                       timeout=300)
    if rc != 0 or not out:
        with open(os.path.join(OUT, f"waveform-{partition}-{rel_offset}.err"), "wb") as fh:
            fh.write(err)
        log(f"  window read around {rel_offset} failed: "
            f"{(err or b'').decode('utf-8', 'replace').strip()[:120]}")
        return None, b""
    with open(dest, "wb") as fh:
        fh.write(out)
    log(f"  window saved: {dest} ({len(out)} bytes)")
    return dest, out


# --- main --------------------------------------------------------------------

def main() -> int:
    if not wait_for_device():
        return 1

    log("--- chip version ---")
    log(chip_version().strip())
    log("--- NAND info ---")
    log(nand_info().strip())
    log("--- parameter block ---")
    parameter_block()
    info = decode_parameter(parameter_block())
    names = partition_names(info)
    if not names:
        names = ["misc", "kernel", "boot", "recovery", "system", "user"]
        log(f"no partition table decoded - falling back to {names}")

    sector_bytes = 512
    parts_by_name = {p.get("name"): p for p in info.get("parts", []) if p.get("name")}

    hits: list[dict] = []
    for name in names:
        part = parts_by_name.get(name, {})
        size_sectors = part.get("size_sectors")
        offset_sectors = part.get("offset_sectors", 0)
        expect = (size_sectors * sector_bytes
                  if isinstance(size_sectors, int) else None)
        log(f"--- partition {name} (offset {offset_sectors} sectors) ---")
        found = scan_partition(name, expect)
        for rel, magic in found:
            # The blob the kernel analyses starts with a u32 size, then 4
            # unknown bytes, then 'rkf:v' at +8 and 'Einks'/'OED' at +0x1C.
            # So the candidate blob begins 8 bytes before 'rkf:v' and 0x1C
            # before 'Einks'/'OED'.
            base = rel - 8 if magic == b"rkf:v" else rel - 0x1C
            entry = {"partition": name, "hit_offset": rel, "magic": magic.decode(),
                     "blob_base": base,
                     "absolute_sector": offset_sectors + base // sector_bytes}
            log(f"  *** {name}: '{magic.decode()}' at +{rel} "
                f"(blob base +{base}, flash sector {entry['absolute_sector']})")
            path, blob = pull_window(name, base, offset_sectors, sector_bytes)
            entry["blob"] = path
            if blob:
                verdict = validate_lut(blob)
                entry["validated"] = verdict
                log(f"      vendor rules: {'ACCEPTED' if verdict['ok'] else 'rejected'}"
                    f" - {verdict['why']}")
            hits.append(entry)

    with open(os.path.join(OUT, "waveform-hits.json"), "w") as fh:
        json.dump(hits, fh, indent=2)
    log(f"done - {len(hits)} hit(s) recorded in waveform-hits.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
