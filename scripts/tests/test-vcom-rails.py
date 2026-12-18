#!/usr/bin/env python3
"""The voltage's rails — the project's own guard against a wrong bias on the glass.

Why this exists
---------------

The panel's **VCOM** is the one number that can hurt the hardware: put a
bias the glass cannot take on it and the panel is damaged. The project
therefore refuses such an image in **two** places, and both refusals have to
hold:

* the **script** (`scripts/build-board-image.sh`) — the early, readable one:
  it refuses before anything is built, and it says why;
* the **kernel** (`firmware/kernel/src/vcom_hw.rs`) — the compile-time one:
  a panel-driving image whose build carries no provenance, or a voltage the
  panel or the chip could not take, **does not compile**.

What must be refused, in both layers:

| the build | why it must be refused |
|---|---|
| a panel image with **no measured** voltage | an unconfirmed bias on the glass is this project's own P1 (`docs/flashing/IRREVERSIBLE-FAILURES.md`) |
| **4700 mV** — inside the chip's range, outside the panel's | the meter read the **rail**, and the rail can hold more than the glass can take (E Ink's ED060 datasheet: VCOM −2.5 … −0.3 V, i.e. 300 … 2500 mV — `E-304`) |
| **1505 mV** — not a whole number of 10 mV steps | the chip's code is the voltage in units of 10 mV; rounding it would put a bias on the glass that nobody measured |
| **0 mV** | the amplifier's range starts at 10 mV |
| **6000 mV** | outside the chip's own range (10 … 5110 mV) |
| a voltage **without** provenance, and provenance **without** a voltage | one of the two says nothing on its own |
| a measurement that does **not say when** it was taken | the provenance of the one number that can hurt the glass must name the day it was read, so it can be traced back to a session (`E-335`) |

What must be **accepted**:

* the **probe** image with no voltage at all — the probe's whole job is to
  measure it, and the glass is never touched;
* the **panel** image with **1500 mV** and a measurement.

No device, no flash and no write: the script's refusals happen before
anything is built, and the kernel's are checked with `cargo check`, which
fails in the const evaluation.

Exit codes: 0 = all checks passed, 1 = a check failed.
"""

from __future__ import annotations

import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
KERNEL = ROOT / "firmware" / "kernel"
BUILD = ROOT / "scripts" / "build-board-image.sh"

FAILURES: list[str] = []


def check(name: str, ok: bool, detail: str = "") -> None:
    if ok:
        print(f"  PASS: {name}")
    else:
        FAILURES.append(f"{name}{': ' + detail if detail else ''}")
        print(f"  FAIL: {name}" + (f" — {detail}" if detail else ""))


# --- the script's refusals ----------------------------------------------------


def script_refuses(env: dict[str, str], needle: str, name: str) -> None:
    """The build script must refuse — and say why."""
    environment = dict(os.environ)
    for key in ("TEXET_VCOM_MV", "TEXET_VCOM_MEASURED", "TEXET_VCOM_SOURCE"):
        environment.pop(key, None)
    for key in ("TEXET_VCOM_HELD", "TEXET_VCOM_SWEEP", "TEXET_REPEAT",
                "TEXET_EXPERIMENTS", "TEXET_DIAG_PATTERN", "TEXET_PANEL_PAIR"):
        environment.pop(key, None)
    environment["BOARD_VARIANT"] = "panel"
    environment.update(env)
    result = subprocess.run(
        # Even a regression that reaches the build must not produce an image.
        ["bash", "-c", 'mkdir() { :; }; cargo() { return 99; }; source "$1"',
         "test-vcom-rails", str(BUILD)],
        capture_output=True,
        text=True,
        timeout=300,
        env=environment,
        cwd=str(ROOT),
    )
    output = result.stdout + result.stderr
    if result.returncode == 0:
        check(name, False, "the build script accepted it")
        return
    check(name, needle.lower() in output.lower(), f"the reason was: {output.strip()[:200]}")


# --- the kernel's refusals ----------------------------------------------------

PANEL_FEATURES = "rk2918,ebc-window,atag-block,panel-hw"
PROBE_FEATURES = "rk2918,ebc-window,atag-block,panel-hw,vcom-probe"


def kernel_check(
    millivolts: str | None,
    measured: str | None,
    features: str,
    source: str | None = None,
) -> tuple[int, str]:
    """What the kernel does with this build-time voltage."""
    environment = dict(os.environ)
    environment.pop("TEXET_VCOM_MV", None)
    environment.pop("TEXET_VCOM_MEASURED", None)
    environment.pop("TEXET_VCOM_SOURCE", None)
    if millivolts is not None:
        environment["TEXET_VCOM_MV"] = millivolts
    if measured is not None:
        environment["TEXET_VCOM_MEASURED"] = measured
    if source is not None:
        environment["TEXET_VCOM_SOURCE"] = source
    result = subprocess.run(
        [
            "cargo", "check", "--lib", "--target", "armv7a-none-eabihf",
            "--features", features,
        ],
        capture_output=True,
        text=True,
        timeout=1800,
        env=environment,
        cwd=str(KERNEL),
    )
    return result.returncode, result.stdout + result.stderr


def kernel_refuses(millivolts: str | None, measured: str | None, needle: str, name: str) -> None:
    status, output = kernel_check(millivolts, measured, PANEL_FEATURES)
    if status == 0:
        check(name, False, "the kernel compiled the panel build")
        return
    check(name, needle.lower() in output.lower(), f"the reason was: {output.strip()[:300]}")


def held_refusals() -> None:
    held = {"BOARD_VARIANT": "ui", "TEXET_VCOM_HELD": "1",
            "TEXET_VCOM_MV": "1730", "TEXET_VCOM_SOURCE": "2026-11-30 test fixture"}
    for key, value in (
        ("TEXET_VCOM_HELD", "0"), ("BOARD_VARIANT", "probe"),
        ("BOARD_VARIANT", "panel"), ("BOARD_VARIANT", "scan"),
        ("TEXET_EXPERIMENTS", "2"), ("TEXET_DIAG_PATTERN", "diag1"),
        ("TEXET_DIAG_PATTERN", "rows"), ("TEXET_DIAG_PATTERN", ""),
        ("TEXET_REPEAT", "2"), ("TEXET_VCOM_SWEEP", ""),
        ("TEXET_VCOM_MV", "1700"), ("TEXET_VCOM_SOURCE", ""),
    ):
        script_refuses({**held, key: value}, "held VCOM requires", f"held rejects {key}={value!r}")
    script_refuses({**held, "TEXET_VCOM_SOURCE": "undated"},
                   "SOURCE must begin", "held rejects an undated source")


def pair_refusals() -> None:
    pair = {"BOARD_VARIANT": "ui", "TEXET_PANEL_PAIR": "1",
            "TEXET_VCOM_MV": "1730", "TEXET_VCOM_SOURCE": "2026-11-30 test fixture"}
    script_refuses(pair, "explicit TEXET_VCOM_HELD=1", "pair requires explicit held VCOM")
    script_refuses({**pair, "TEXET_VCOM_HELD": "0"}, "explicit TEXET_VCOM_HELD=1",
                   "pair rejects disabled held VCOM")
    pair["TEXET_VCOM_HELD"] = "1"
    for value in ("", "0"):
        script_refuses({**pair, "TEXET_PANEL_PAIR": value}, "requires TEXET_PANEL_PAIR=1",
                       f"pair rejects TEXET_PANEL_PAIR={value!r}")
    for key, value in (
        ("BOARD_VARIANT", "probe"), ("TEXET_VCOM_MV", "1700"),
        ("TEXET_VCOM_SOURCE", ""), ("TEXET_EXPERIMENTS", "2"),
        ("TEXET_REPEAT", "2"), ("TEXET_VCOM_SWEEP", ""), ("TEXET_DIAG_PATTERN", "diag1"),
    ):
        script_refuses({**pair, key: value}, "held VCOM requires", f"pair rejects {key}={value!r}")
    script_refuses({**pair, "TEXET_VCOM_SOURCE": "undated"},
                   "SOURCE must begin", "pair rejects an undated source")
    script_refuses({**pair, "TEXET_VCOM_MEASURED": "2026-11-30"},
                   "a voltage has one provenance", "pair rejects conflicting provenance")


def main() -> int:
    held_refusals()
    pair_refusals()
    print("the build script refuses a panel image it must refuse")
    script_refuses({}, "needs a VCOM voltage that can be **traced**", "no voltage at all")
    script_refuses(
        {"TEXET_VCOM_MV": "4700", "TEXET_VCOM_MEASURED": "2026-11-11"},
        "the panel's own range",
        "4700 mV — inside the chip's range, outside the panel's",
    )
    script_refuses(
        {"TEXET_VCOM_MV": "1505", "TEXET_VCOM_MEASURED": "2026-11-11"},
        "whole number of 10 mV steps",
        "1505 mV — not a whole number of steps",
    )
    script_refuses({"TEXET_VCOM_MV": "0", "TEXET_VCOM_MEASURED": "2026-11-11"},
                   "is zero", "0 mV")
    script_refuses({"TEXET_VCOM_MV": "6000", "TEXET_VCOM_MEASURED": "2026-11-11"},
                   "outside the TPS65185's VCOM range", "6000 mV")
    script_refuses({"TEXET_VCOM_MV": "1500"}, "without its provenance",
                    "a voltage without its provenance")
    script_refuses({"TEXET_VCOM_MEASURED": "2026-11-11"}, "a measurement without a voltage",
                    "a measurement without its voltage")
    script_refuses(
        {"TEXET_VCOM_MV": "1500", "TEXET_VCOM_MEASURED": "the owner's multimeter"},
        "must begin with the date",
        "a measurement that does not say when it was taken",
    )

    print("the kernel refuses a panel build it must refuse")
    kernel_refuses(None, None, "needs a VCOM voltage that can be traced", "no voltage at all")
    kernel_refuses("4700", "2026-11-11", "a voltage the panel can take",
                    "4700 mV — inside the chip's range, outside the panel's")
    kernel_refuses("1505", "2026-11-11", "whole number of 10 mV steps",
                    "1505 mV — not a whole number of steps")
    kernel_refuses("0", "2026-11-11", "is zero", "0 mV")
    kernel_refuses("6000", "2026-11-11", "outside the TPS65185's VCOM range", "6000 mV")
    kernel_refuses("1500", None, "needs a VCOM voltage that can be traced",
                    "a voltage without its provenance")
    kernel_refuses(None, "2026-11-11", "a measurement without a voltage",
                    "a measurement without its voltage")

    print("the kernel accepts what it must accept")
    status, output = kernel_check("1500", "2026-11-11, the owner's multimeter",
                                  PANEL_FEATURES)
    check("1500 mV with a measurement compiles", status == 0, output.strip()[:300])
    status, output = kernel_check(
        "1730", None, PANEL_FEATURES,
        "2026-11-30 factory-held VCOM1 register 0xAD",
    )
    check("1730 mV with traced factory provenance compiles", status == 0, output.strip()[:300])
    status, output = kernel_check(None, None, PROBE_FEATURES)
    check("the probe image compiles with no voltage at all", status == 0, output.strip()[:300])

    print()
    if FAILURES:
        print(f"test-vcom-rails: FAILED — {len(FAILURES)} check(s) failed")
        for failure in FAILURES:
            print(f"  - {failure}")
        return 1
    print("test-vcom-rails: all checks passed")
    print("  a panel-driving image is refused without a traceable voltage")
    print("  and with a voltage the glass could not take (both layers)")
    print("  the probe image — whose job is to measure it — still builds")
    return 0


if __name__ == "__main__":
    sys.exit(main())
