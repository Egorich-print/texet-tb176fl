#!/usr/bin/env python3
"""The meter's reading → the image's voltage. One command, no arithmetic.

Why this tool exists
--------------------

The visit's most valuable output is a number read off a multimeter: the
rail's voltage. And that number then goes into a **build-time constant** of
the next image — so a transcription error does not merely mis-state a
measurement, it **bakes a wrong voltage into the glass's driver**.

There are three ways to get it wrong, and all three are silent:

* the **sign**. The rail is **negative** — E Ink's ED060 states VCOM as
  −2.5 … −0.3 V — so the meter reads about **−1.50 V**, and the number the
  chip programs is the **magnitude**, `1500`, not `-1500`;
* the **step**. The chip's code is the voltage in units of **10 mV**, so
  −1.487 V is code **149** — `1490 mV` — and the build refuses anything that
  is not a whole number of those steps;
* the **band**. The chip's amplifier reaches 5110 mV; the **glass** takes
  300 … 2500 mV. A reading outside that band is a true reading of the rail
  and **not** a voltage this panel may be driven with.

⇒ this tool does the three of them and prints the **exact command line** to
run. The arithmetic is the part where a slip is invisible, so it must not be
done by hand at the visit.

Usage
-----

    scripts/vcom-from-meter.py -1.487
    scripts/vcom-from-meter.py "-1.487 V" --date 2026-11-12
    scripts/vcom-from-meter.py --self-test

Exit codes
----------

    0  the reading is inside the panel's band; the build command is printed
    1  the reading cannot become a panel image (and why)
    2  usage error
"""

from __future__ import annotations

import argparse
import datetime
import math
import re
import sys

# The chip's own step: its code is the voltage in units of 10 mV.
STEP_MV = 10
# The chip's own range (`firmware/kernel/src/vcom_hw.rs`).
CHIP_MIN_MV = 10
CHIP_MAX_MV = 5110
# The **panel's** own range: E Ink's ED060 states VCOM as −2.5 … −0.3 V,
# i.e. a magnitude of 300 … 2500 mV (E-304).
PANEL_MIN_MV = 300
PANEL_MAX_MV = 2500

# A reading: an optional sign, a number, an optional unit. The Unicode
# minus is accepted, because a meter and a keyboard both produce it.
READING = re.compile(
    r"^\s*(?P<sign>[-+−]?)\s*"
    r"(?P<number>[0-9]+(?:[.,][0-9]+)?)\s*"
    r"(?P<unit>[mMvV]{1,2})?\s*$"
)


def parse_reading(text: str) -> tuple[float, bool, bool]:
    """The reading in millivolts, and whether it was negative and in volts.

    A bare number is read as **volts** — that is what a meter shows — and
    the tool says so, because a unit read wrongly is a number read wrongly.
    """
    match = READING.match(text)
    if not match:
        raise ValueError(f"cannot read {text!r} as a voltage")
    number = float(match.group("number").replace(",", "."))
    unit = (match.group("unit") or "V").lower()
    # The unit says what the number is: "mV" is already millivolts, "V" is
    # volts and must be scaled. A bare number is read as volts.
    millivolts = number if unit.startswith("m") else number * 1000.0
    sign = match.group("sign")
    negative = sign in ("-", "−")
    if sign == "+":
        negative = False
    if negative:
        millivolts = -millivolts
    return millivolts, negative, not unit.startswith("m")


def round_to_step(millivolts: float) -> int:
    """The voltage the chip can actually program — its 10 mV step."""
    return int(math.floor(millivolts / STEP_MV + 0.5) * STEP_MV)


def explain(text: str, date: datetime.date | None = None, note: str | None = None) -> int:
    """Read the meter, and say what the next image must carry."""
    try:
        millivolts, negative, was_volts = parse_reading(text)
    except ValueError as error:
        print(f"vcom-from-meter: {error}", file=sys.stderr)
        return 2

    magnitude = abs(millivolts)
    stepped = round_to_step(magnitude)

    print("==> the reading")
    if was_volts:
        shown = f"{millivolts / 1000:.3f} V  (= {millivolts:.0f} mV)"
    else:
        shown = f"{millivolts:.0f} mV"
    print(f"    the meter read     {shown}")
    if negative:
        print("    the sign           negative — as it should be: the rail is negative")
    else:
        print("    the sign           POSITIVE — the rail is negative, so the probes")
        print("                      are reversed or the meter is set differently. The")
        print("                      magnitude is the same either way; check the wiring.")
    print(f"    the chip's step    {STEP_MV} mV (its code is the voltage in these units)")

    if stepped != int(round(magnitude)):
        error_mv = stepped - magnitude
        print(f"    the magnitude      {magnitude:.0f} mV -> {stepped} mV (code "
              f"{stepped // STEP_MV}), rounded to the chip's step ({error_mv:+.0f} mV)")
    else:
        print(f"    the magnitude      {stepped} mV (code {stepped // STEP_MV}) — "
              f"already a whole step")

    print(f"    the chip's range   {CHIP_MIN_MV} … {CHIP_MAX_MV} mV")
    print(f"    the panel's band   {PANEL_MIN_MV} … {PANEL_MAX_MV} mV "
          f"(E Ink's ED060: VCOM −2.5 … −0.3 V)")

    if magnitude < 0.5:
        print()
        print("vcom-from-meter: the meter read zero — the rail is not up, or the",
              file=sys.stderr)
        print("    probes are not on the VCOM and GND pads. Nothing can be built",
              file=sys.stderr)
        return 1

    if stepped < CHIP_MIN_MV or stepped > CHIP_MAX_MV:
        print()
        print(f"vcom-from-meter: {stepped} mV is outside the TPS65185's VCOM range "
              f"({CHIP_MIN_MV} … {CHIP_MAX_MV} mV) — the chip could not hold it",
              file=sys.stderr)
        return 1

    if stepped < PANEL_MIN_MV or stepped > PANEL_MAX_MV:
        print()
        print(f"vcom-from-meter: the panel's own range is {PANEL_MIN_MV} … "
              f"{PANEL_MAX_MV} mV (E Ink's ED060 datasheet: VCOM −2.5 … −0.3 V) and "
              f"this reading is {stepped} mV", file=sys.stderr)
        print("    — the chip could hold it, the glass could not. A panel image "
              "carrying it", file=sys.stderr)
        print("    is refused by the build script and by the kernel, and it should "
              "be.", file=sys.stderr)
        return 1

    # The measurement's **provenance**: the day it was taken, and the note.
    # The date comes first and is always there — the voltage is the one
    # number that can hurt the glass, and a provenance that names no day
    # cannot be traced back to the meter reading it claims to be. The build
    # script refuses a measurement without a date, and so does the manifest
    # check (`E-335`).
    measured = (date if date else datetime.date.today()).isoformat()
    if note:
        measured = f"{measured}, {note}"

    print()
    print("==> the build command")
    print(f"    TEXET_VCOM_MV={stepped} \\")
    print(f"    TEXET_VCOM_MEASURED=\"{measured}\" \\")
    print("    BOARD_VARIANT=panel bash scripts/build-board-image.sh")
    print()
    print("    (the voltage is a build-time constant: it is compiled into the image,")
    print("     and nothing on the device configures it afterwards)")
    return 0


def self_test() -> int:
    """The tool's own rehearsal — readings with a **known** answer."""
    cases = [
        # (the reading, the voltage in millivolts, the code, or None to refuse)
        ("-1.487", 1490, 149),
        ("-1.487 V", 1490, 149),
        ("-1487 mV", 1490, 149),
        ("1.5 V", 1500, 150),
        ("-1.5", 1500, 150),
        ("−1,487 V", 1490, 149),
        ("-2.5 V", 2500, 250),
        ("-0.3 V", 300, 30),
        # Refused: outside the panel's band, outside the chip's range, zero.
        ("-0.25 V", None, None),
        ("-2.6 V", None, None),
        ("-3.0 V", None, None),
        ("0", None, None),
    ]
    failures: list[str] = []
    for text, expected_mv, expected_code in cases:
        try:
            millivolts, _negative, _volts = parse_reading(text)
        except ValueError:
            failures.append(f"{text!r}: cannot be read at all")
            continue
        stepped = round_to_step(abs(millivolts))
        if expected_mv is None:
            if not (PANEL_MIN_MV <= stepped <= PANEL_MAX_MV):
                continue
            failures.append(f"{text!r}: {stepped} mV is inside the panel's band "
                            f"and should have been refused")
            continue
        if stepped != expected_mv:
            failures.append(f"{text!r}: got {stepped} mV, expected {expected_mv}")
        if stepped // STEP_MV != expected_code:
            failures.append(f"{text!r}: got code {stepped // STEP_MV}, "
                            f"expected {expected_code}")

    # The refusals themselves: the tool must refuse, and say why. Its
    # commentary is not wanted here — the rehearsal's own verdict is the
    # output.
    import contextlib
    import io

    for text in ("-0.25 V", "-3.0 V", "0"):
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            refused = explain(text)
        if refused == 0:
            failures.append(f"{text!r}: the tool did not refuse it")

    # The **provenance** the command carries: it always names the day the
    # measurement was taken, because the build script refuses a measurement
    # without one (`E-335`).
    day = datetime.date(2026, 11, 12)
    with contextlib.redirect_stdout(io.StringIO()) as out:
        explain("-1.487", day, "the owner's multimeter")
    command = out.getvalue()
    if 'TEXET_VCOM_MEASURED="2026-11-12, the owner\'s multimeter"' not in command:
        failures.append("the build command does not carry the date and the note")
    if "TEXET_VCOM_MV=1490" not in command:
        failures.append("the build command does not carry the voltage")

    with contextlib.redirect_stdout(io.StringIO()) as out:
        explain("-1.487")
    if datetime.date.today().isoformat() not in out.getvalue():
        failures.append("a measurement without a date does not carry today's")

    # A day that is not a day is refused, not printed.
    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
        status = main(["-1.487", "--date", "12.11.2026"])
    if status == 0:
        failures.append("a date that is not YYYY-MM-DD was accepted")

    if failures:
        print("vcom-from-meter: the self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    {failure}", file=sys.stderr)
        return 1

    print("vcom-from-meter: self-test passed")
    print("    the sign, the step and the band are all handled")
    print("    and a reading the glass could not take is refused, with the reason")
    return 0


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="vcom-from-meter.py",
        description="Turn a multimeter's reading into the voltage the next image "
                    "must carry.",
    )
    parser.add_argument("reading", nargs="?", help="what the meter reads "
                                                    "(e.g. -1.487, -1.487 V, -1487 mV)")
    parser.add_argument("--date", default=None, help="the day of the measurement "
                                                     "(YYYY-MM-DD; today by default)")
    parser.add_argument("--note", default=None, help="a note about the measurement")
    parser.add_argument("--self-test", action="store_true",
                        help="rehearse the tool on readings with a known answer")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()

    if args.reading is None:
        parser.error("a reading is needed (or --self-test)")

    # The measurement's day. It is part of the provenance the build carries,
    # so it has to be a day and not a word: the build script refuses a
    # measurement that does not begin with one (`E-335`).
    day: datetime.date | None = None
    if args.date:
        try:
            day = datetime.date.fromisoformat(args.date)
        except ValueError:
            print(f"vcom-from-meter: the date must be a day (YYYY-MM-DD): '{args.date}'",
                  file=sys.stderr)
            print("  the measurement's provenance names the day it was taken — it is "
                  "the only\n  thing that ties this number to the meter reading it "
                  "claims to be.", file=sys.stderr)
            return 2

    return explain(args.reading, day, args.note)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
