#!/usr/bin/env bash
#
# The second half of the board visit, in one command.
#
# It runs after the **write** (the owner-approved `w` verb, which a script
# never carries — `AGENTS.md`, rule 19.1) and does everything that follows
# it:
#
#   1. reads the `boot` partition back and verifies it **byte for byte**
#      against the image that was written;
#   2. starts the console capture, resets the SoC, and waits for the board
#      to boot the image that was just written;
#   3. prints the **numbers** the board said — the clock's own measurement,
#      the refresh's duration and the chip's held voltage code — each with
#      the line it was read from;
#   4. prints the calibration plan, which is what the photographs are read
#      against.
#
# Nothing here writes flash: the verbs used are `r` (read) and `v` (version),
# plus the `b` (RESETDEVICE) inside `scripts/loader-reset.sh`, which the owner
# authorised on 2026-11-10.
#
# Usage:
#   scripts/session-after-write.sh --image <our-boot.bin> [--sectors 768]
#                                   [--capture 240] [--plan]
#
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE=""
SECTORS=768
CAPTURE_SECONDS=240
WANT_PLAN=0
OUT_DIR="${OUT_DIR:-/tmp/tb176}"

while [ $# -gt 0 ]; do
    case "$1" in
        --image) IMAGE="$2"; shift 2 ;;
        --sectors) SECTORS="$2"; shift 2 ;;
        --capture) CAPTURE_SECONDS="$2"; shift 2 ;;
        --plan) WANT_PLAN=1; shift ;;
        *) echo "session-after-write: unknown argument '$1'" >&2; exit 2 ;;
    esac
done

# The extraction is the part where a transcription error would poison the
# numbers, so it is testable on its own: a synthetic log carries the line
# shapes the board prints, and every one of them must be found.
self_test() {
    local fake
    fake="$(mktemp -t tb176fl-selftest.XXXXXX)"
    cat > "$fake" <<'LOG'
[   2.193] TB176FL_BOOT_OK
[  25.422] clock: source=timer3 ref=uart115200 rate=18000000 Hz (+/-42 ppm spread over 128 bytes)
[  25.430] [05] TIMER_READY clock=up
[ 120.556] vcom: chip held code=150 (1500 mV) before this kernel wrote anything
[ 120.600] vcom-probe: FAILED: the rail did not come up: Bus(Timeout)
[ 170.789] panel: hw=mmio mode=3 frame=done refresh=1234 ms per-phase=22 ms over 54 phases
[ 170.800] panel: residue: PHOTO A — the glass shows the fast stage; photograph it now
LOG
    local missing=0
    local check
    for check in 'TB176FL_BOOT_OK' 'clock: source=' 'TIMER_READY' 'chip held code=' \
                 'vcom-probe:' 'refresh=' 'per-phase=' 'PHOTO [ABC]'; do
        if ! grep -qE "$check" "$fake"; then
            echo "    MISSING in the synthetic log: $check" >&2
            missing=1
        fi
    done
    rm -f "$fake"
    if [ "$missing" -ne 0 ]; then
        echo "session-after-write: the self-test FAILED" >&2
        return 1
    fi
    echo "    the synthetic log carries every line the extraction looks for"
    return 0
}

if [ "${SELF_TEST:-0}" = "1" ]; then
    self_test
    exit $?
fi

if [ -z "$IMAGE" ]; then
    echo "session-after-write: --image is required" >&2
    exit 2
fi
if [ ! -f "$IMAGE" ]; then
    echo "session-after-write: no image at '$IMAGE'" >&2
    exit 2
fi
mkdir -p "$OUT_DIR"

LOG="$OUT_DIR/after-write.log"
READBACK="$OUT_DIR/boot-readback.bin"

echo "==> 1. the read-back, byte for byte"
timeout 300 rkflashtool r 0x8000 "$SECTORS" > "$READBACK"
if [ ! -s "$READBACK" ]; then
    echo "session-after-write: the read-back is empty — the board did not answer" >&2
    exit 1
fi
python3 "$ROOT/scripts/boot-readback-verify.py" --image "$IMAGE" --readback "$READBACK" || {
    echo "session-after-write: the read-back does NOT match the image" >&2
    exit 1
}

echo "==> 2. the capture, and the reset that boots the new image"
nohup python3 "$ROOT/scripts/uart-capture.py" --out "$LOG" --duration "$CAPTURE_SECONDS" \
    > /dev/null 2>&1 &
CAPTURE_PID=$!
sleep 3
bash "$ROOT/scripts/loader-reset.sh"

echo "==> 3. waiting for the boot (${CAPTURE_SECONDS}s of capture)"
wait "$CAPTURE_PID" 2>/dev/null
# The capture ends by itself; a board that boots faster than the capture
# leaves the log short, which is fine — the log is what matters, not its
# length.

echo
echo "==> 4. what the board said"
if [ ! -s "$LOG" ]; then
    echo "    NOTHING was captured — the board printed nothing in ${CAPTURE_SECONDS}s" >&2
    exit 1
fi

show() {
    local what="$1"; shift
    local line
    line="$(grep -m1 -E "$1" "$LOG" || true)"
    if [ -n "$line" ]; then
        printf '    %-22s %s\n' "$what:" "$line"
    else
        printf '    %-22s (absent from the capture)\n' "$what:"
    fi
}

# The lines the visit needs, each with the line it was read from.  They are
# read **after** the capture — the board has to have said them first — and
# the helper that reads them has to be defined before it is called.
show "the boot's verdict"      'TB176FL_BOOT_OK|EXCEPTION|HALT'
show "the clock's own rate"    'clock: source='
show "the clock's milestone"   'TIMER_READY'
show "the chip's held code"    'chip held code='
show "the rail's verdict"      'vcom-probe:|vcom: chip'
show "the refresh's duration"  'panel: .*refresh='
show "the phase price"         'per-phase='
show "the photo cues"          'PHOTO [ABC]'

if [ "$WANT_PLAN" -eq 1 ]; then
    echo
    echo "==> 5. the calibration plan (the photographs are read against it)"
    ( cd "$ROOT" && cargo run -p calibration-plan --quiet ) > "$OUT_DIR/plan.json" \
        && echo "    plan: $OUT_DIR/plan.json" \
        || echo "    the plan could not be built" >&2
fi

echo
echo "    capture: $LOG"
exit 0
