#!/usr/bin/env bash
#
# Reset the book — the SoC, and nothing else.
#
# `rkflashtool b` sends the USB command RESETDEVICE (0x000006ff) with the
# reset flag in byte 16. On this board that command is a **SoC reset** and
# nothing more: it writes no flash byte, loads no image and installs nothing.
# What the board does afterwards is the *loader's* own start-up — either the
# RockUsb loader, or the flash-boot path that reads the kernel out of the
# `boot` partition and jumps to it. That is read out of the loader's own
# instructions (`research/boot/RESET-VERB-SEMANTICS.md`, `E-258`).
#
# The verb is authorised by the owner (2026-11-10) **only** here; the
# mission's rules keep every other verb forbidden. See `AGENTS.md`.
#
# It is the hands-free way to re-run the boot after a write: the book drops
# out of our kernel, the loader comes up, and it reads the image we just
# wrote. The alternative — the owner's power-cycle gesture — is exactly as
# good, and this script simply removes the hands from it.
#
# Usage:
#   scripts/loader-reset.sh            # reset the SoC
#   scripts/loader-reset.sh --wait     # reset, then wait for the loader
#
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)" || exit 1
python3 "$ROOT/scripts/board-write-preflight.py" --check-hold || exit 1
WAIT=0
[ "${1:-}" = "--wait" ] && WAIT=1

echo "==> resetting the SoC (RESETDEVICE; no flash is written)"
timeout 30 rkflashtool b
rc=$?
echo "==> rkflashtool b returned $rc"
if [ "$rc" -ne 0 ]; then
    # A reset that did not happen must not look like one that did. An audit
    # of 2026-11-12 found this script printing the code and then exiting 0
    # whatever it was - so a caller that trusted the exit code was told the
    # board had been reset when it had not.
    echo "==> the reset did NOT happen (rkflashtool b returned $rc)" >&2
    exit "$rc"
fi

if [ "$WAIT" -eq 1 ]; then
    # The board re-enumerates as the loader within a few seconds; the USB
    # device disappears while the SoC is down and comes back as
    # 0x2207:0x290a. Only read-only probes are used here.
    echo "==> waiting for the loader to enumerate (read-only probe)"
    for _ in $(seq 1 30); do
        sleep 2
        if ioreg -p IOUSB -l 2>/dev/null | grep -q '"idProduct" = 10506'; then
            echo "==> the loader is up (0x2207:0x290a)"
            timeout 15 rkflashtool v 2>&1 | sed 's/^/    /'
            exit 0
        fi
    done
    echo "==> the loader did not enumerate within 60 s" >&2
    exit 1
fi
