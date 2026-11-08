#!/usr/bin/env python3
"""Pull THIS board's own E-Ink waveform container out of the loader.

Why
---
The container is not in any MTD partition: the loader stages it into its own
SDRAM at `WAV_ADDR = 0x6BE00000` before jumping to the kernel (`E-202`,
`E-203`).  Two read-only doors reach it (`E-208`):

* **`m <addr> <512>`** — the loader's SDRAM.  The first 512 bytes at
  `0x6BE00000` are the container's header (`size = 0x9714`, magic `rkf:`,
  vendor tag `Einks` at `+0x1C`).  **Only a 512-byte read works**: 1024 and
  2048 hang the loader, so the size is fixed, not a tunable.
* **`i <offset> <pages>`** — the ID-block door, i.e. the NAND side.  One read
  of 32 pages returns 16896 bytes (528 bytes per raw NAND page, spare area
  included) and starts with the *same* header, so the NAND-side copy is
  captured as well.

Both are read-only.  Only the verbs `v`, `m` and `i` are used; the
destructive verbs (`w`, `j`, `P`, `e`, `M`, `B`, `b`) stay forbidden and
nothing is ever written to the device.

What it writes
--------------
Per chunk: the raw bytes, a SHA-256 per read, and a JSON report.  The raw
container bytes are **not** committed to git — the report carries the
SHA-256 and the decoded facts, and the vendor blob stays out of the repo.

Usage
-----
    scripts/loader-container-pull.py [--wait 120] [--base 0x6be00000]
                                     [--count 20] [--idb-offset 0x7fe000]
                                     [--idb-pages 32]
                                     [--out research/device/rkflashtool/live-YYYYMMDD]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import struct
import subprocess
import sys
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "tools" / "kernel-recover"))
from validate_lut_blob import crc32_vendor  # noqa: E402

RKFLASHTOOL = "rkflashtool"

MAX_SIZE = 0x40000
TAG_OFFSET = 0x1C
HEADER_CHECKSUM = 5429
PANEL_CODE_OFFSET = 0x2C
PANEL_CODE_LENGTH = 0x30

# The size the loader itself prints: `wav = 9714` (E-194).
EXPECTED_SIZE = 9714


def rel_to_repo(path: Path) -> str:
    """A path relative to the repo when it is inside it, absolute otherwise."""
    try:
        return str(path.resolve().relative_to(REPO))
    except ValueError:
        return str(path)


def run(argv: list[str], timeout: float) -> dict:
    """One rkflashtool invocation.  The payload is on stdout, the answers on
    stderr — a readiness check that looks at stdout never succeeds."""
    started = time.time()
    try:
        proc = subprocess.run(argv, capture_output=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"argv": argv, "rc": "timeout", "seconds": round(time.time() - started, 1)}
    except OSError as exc:
        return {"argv": argv, "rc": "error", "error": str(exc)}
    out = proc.stdout
    return {
        "argv": argv,
        "rc": proc.returncode,
        "seconds": round(time.time() - started, 2),
        "bytes": len(out),
        "sha256": hashlib.sha256(out).hexdigest(),
        "stderr": proc.stderr.decode("latin-1", "replace").strip().splitlines()[-4:],
        "_data": out,
    }


def wait_for_loader(seconds: float) -> bool:
    """A loader that *answers* is a loader that works."""
    deadline = time.time() + seconds
    while time.time() < deadline:
        probe = run([RKFLASHTOOL, "v"], 25.0)
        if probe.get("rc") == 0 and b"chip version" in (probe.get("_data") or b"") + \
                " ".join(probe.get("stderr", [])).encode("latin-1", "replace"):
            return True
        time.sleep(2.0)
    return False


def kernel_rule(data: bytes, start: int = 0) -> dict:
    """The kernel's own rule (`epd_lut_analying`) on a candidate container."""
    out: dict = {"ok": False, "why": ""}
    if len(data) - start < 0x24:
        out["why"] = "too short"
        return out
    size = struct.unpack_from("<I", data, start)[0]
    out["size_field"] = size
    out["magic_at_8"] = data[start + 8:start + 13].decode("ascii", "replace")
    out["magic_at_1c"] = data[start + TAG_OFFSET:start + TAG_OFFSET + 8].decode("ascii", "replace")
    if size > MAX_SIZE:
        out["why"] = f"size field {size:#x} exceeds the kernel limit {MAX_SIZE:#x}"
        return out
    if size < 0x24:
        out["why"] = f"size field {size:#x} is smaller than the header"
        return out
    tag = data[start + TAG_OFFSET:start + TAG_OFFSET + 5]
    if tag[:5] != b"Einks" and tag[:3] != b"OED":
        out["why"] = f"no 'Einks'/'OED' at +{TAG_OFFSET:#x}"
        return out
    out["kind"] = "Einks" if tag[:5] == b"Einks" else "OED"
    checksum = 100 * data[start + 13] + 10 * data[start + 15] + data[start + 17]
    out["header_checksum"] = checksum
    out["header_checksum_ok"] = checksum == HEADER_CHECKSUM
    if len(data) - start < size + 4:
        out["why"] = f"blob is shorter than size+4 ({size + 4} needed)"
        return out
    stored = struct.unpack_from("<I", data, start + size)[0]
    computed = crc32_vendor(data[start:start + size])
    out["crc_stored"] = f"{stored:#010x}"
    out["crc_computed"] = f"{computed:#010x}"
    out["crc_ok"] = stored == computed
    out["ok"] = out["crc_ok"]
    out["why"] = ("size, tag and the trailing CRC-32 agree with the kernel"
                  if out["ok"] else "the trailing CRC-32 does not match")
    return out


def deinterleave(raw: bytes, data_bytes: int = 512, spare_bytes: int = 16) -> bytes:
    """Strip the NAND spare area: the payload lives in the page's data part."""
    stride = data_bytes + spare_bytes
    out = bytearray()
    for at in range(0, len(raw) - stride + 1, stride):
        out += raw[at:at + data_bytes]
    return bytes(out)


def panel_code(blob: bytes) -> str:
    raw = blob[PANEL_CODE_OFFSET:PANEL_CODE_OFFSET + PANEL_CODE_LENGTH]
    return "".join(chr(b) if 32 <= b < 127 else "." for b in raw)


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--wait", type=float, default=120.0,
                    help="seconds to wait for the loader to answer")
    ap.add_argument("--base", type=lambda v: int(v, 0), default=0x6BE00000,
                    help="SDRAM address of the staged container")
    ap.add_argument("--mem-chunks", type=int, default=20,
                    help="how many 512-byte 'm' reads to take (20 x 512 = 10240); "
                         "0 skips them — every 'm' read carries a wedge risk")
    ap.add_argument("--idb-offset", type=lambda v: int(v, 0), default=0x7FE000,
                    help="ID-block offset for the NAND-side read")
    ap.add_argument("--idb-pages", type=int, default=32,
                    help="how many raw NAND pages to read through 'i'")
    ap.add_argument("--out", type=Path, default=None,
                    help="output directory (default: research/device/rkflashtool/live-<date>)")
    args = ap.parse_args(argv)

    out_dir = args.out or (REPO / "research" / "device" / "rkflashtool" /
                            ("live-" + time.strftime("%Y%m%d")))
    out_dir.mkdir(parents=True, exist_ok=True)

    if not wait_for_loader(args.wait):
        print("the device did not answer as a Rockchip loader", file=sys.stderr)
        return 1

    report: dict = {
        "at": time.strftime("%Y-%m-%dT%H:%M:%S%z"),
        "base": args.base,
        "reads": [],
    }

    # --- the NAND side ----------------------------------------------------
    # Do this FIRST: it is a single transfer that was measured to work (32
    # pages), and it carries the whole 9714-byte container if the block holds
    # the payload in its data area.  The `m` chain below is the fallback, and
    # every `m` read carries a wedge risk.
    idb = run([RKFLASHTOOL, "i", str(args.idb_offset), str(args.idb_pages)], 120.0)
    idb_data = idb.pop("_data", b"")
    report["idb"] = {**idb, "offset": hex(args.idb_offset), "pages": args.idb_pages}
    print(json.dumps(report["idb"]), flush=True)
    if idb.get("rc") == 0 and idb_data:
        (out_dir / f"idb-{args.idb_offset:08x}.bin").write_bytes(idb_data)
        plain = deinterleave(idb_data)
        (out_dir / "idb-datastream.bin").write_bytes(plain)
        report["idb_datastream_bytes"] = len(plain)
        report["idb_rule_raw"] = kernel_rule(idb_data, 0) if len(idb_data) >= 0x24 else {}
        report["idb_rule_plain"] = kernel_rule(plain, 0) if len(plain) >= 0x24 else {}
        if len(plain) > PANEL_CODE_OFFSET:
            report["idb_panel_code"] = panel_code(plain)

    if args.mem_chunks <= 0:
        report_path = out_dir / "container-pull-report.json"
        report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
        print(json.dumps({k: v for k, v in report.items() if k != "reads"}, indent=2,
                         ensure_ascii=False))
        print(f"\n=== report: {rel_to_repo(report_path)}")
        return 0

    # --- the loader's own SDRAM -------------------------------------------
    mem = bytearray()
    for index in range(args.mem_chunks):
        addr = args.base + index * 512
        entry = run([RKFLASHTOOL, "m", hex(addr), "512"], 40.0)
        data = entry.pop("_data", b"")
        report["reads"].append({**entry, "addr": hex(addr), "index": index})
        print(json.dumps(report["reads"][-1]), flush=True)
        if entry.get("rc") != 0:
            print(f"read failed at {addr:#x}: the loader may be wedged "
                  f"(it recovers only by a power cycle)", file=sys.stderr)
            break
        (out_dir / f"m-{addr:08x}.bin").write_bytes(data)
        mem += data

    mem_blob = bytes(mem)
    (out_dir / "container-mem-raw.bin").write_bytes(mem_blob)
    report["mem_bytes"] = len(mem_blob)
    report["mem_sha256"] = hashlib.sha256(mem_blob).hexdigest()
    report["mem_header_hex"] = mem_blob[:64].hex()
    report["mem_rule"] = kernel_rule(mem_blob, 0) if len(mem_blob) >= 0x24 else {"why": "short"}
    if len(mem_blob) > PANEL_CODE_OFFSET:
        report["mem_panel_code"] = panel_code(mem_blob)

    report_path = out_dir / "container-pull-report.json"
    report_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n")
    print(json.dumps({k: v for k, v in report.items() if k != "reads"}, indent=2,
                     ensure_ascii=False))
    print(f"\n=== report: {rel_to_repo(report_path)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
