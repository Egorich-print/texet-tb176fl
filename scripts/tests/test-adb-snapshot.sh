#!/usr/bin/env bash
#
# The capture collector is the one piece of the bring-up that must work the
# moment the owner power-cycles the book — and it has bitten us once already
# (a `NameError`, and a `/proc/mtd` parser that silently skipped the NAND
# scan because the real lines start with "dev: ").
#
# So the path is tested against a fake `adb` that pretends to be the reader
# in recovery mode. No device, no hardware, no waiting.
#
# Usage: scripts/tests/test-adb-snapshot.sh

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

mkdir -p "$WORK/bin" "$WORK/out"
cp "$ROOT/scripts/tests/fake-adb.py" "$WORK/bin/adb"
chmod +x "$WORK/bin/adb"

PATH="$WORK/bin:$PATH" python3 "$ROOT/scripts/adb-snapshot.py" "$WORK/out" 30 \
    >"$WORK/log" 2>&1 || true

fail=0
for artefact in raw-session-A1.txt raw-session-A2.txt raw-session-B.txt \
                 mtd.txt cpuinfo.txt iomem.txt waveform-hits.txt; do
    if [ ! -s "$WORK/out/$artefact" ]; then
        echo "MISSING: $artefact"
        fail=1
    fi
done

if [ -s "$WORK/out/mtd.txt" ] && ! grep -q '"user"' "$WORK/out/mtd.txt"; then
    echo "the /proc/mtd capture did not survive"
    fail=1
fi

if ! grep -qE "rkf:v|waveform.rkf" "$WORK/out/waveform-hits.txt" 2>/dev/null; then
    echo "the NAND hunt found nothing in the fake flash"
    fail=1
fi

# The collector probes the shell before it takes anything. The fake's shell
# answers, so a *silent* shell in the log means the probe is broken — which
# is exactly how the real capture was lost on 2026-11-05 (the transport was
# stale, the shell hung, and the collector believed the device was there).
if grep -q "the shell is silent" "$WORK/log"; then
    echo "the collector called the transport stale although the shell answered"
    fail=1
fi

if [ "$fail" -ne 0 ]; then
    echo "--- collector log ---"
    cat "$WORK/log"
    echo "FAIL: the capture path is broken"
    exit 1
fi

echo "PASS: the capture path works against the fake device"
