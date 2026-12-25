#!/usr/bin/env bash
#
# The second half of the board visit, in one command.
#
# It runs after the **write** (the owner-approved `w` verb, which a script
# never carries — `AGENTS.md`, rule 19.1) and does everything that follows
# it:
#
#   1. reads the `boot` partition back and verifies it **byte for byte**
#      against the image that was written and the pre-write tail; always
#      reads **all** of it and asks the **loader's own rules** whether the
#      bytes on the board are ones the loader will take (the digest covers
#      the kernel and the ramdisk, which reach past the written range);
#   2. starts the console capture, resets the SoC, and waits for the board
#      to boot the image that was just written;
#   3. prints the **numbers** the board said — the clock's own measurement,
#      the refresh's duration and the chip's held voltage code — each with
#      the line it was read from;
#   4. with `--fill`, writes the **price of a phase** into the record from
#      that very capture — no number is typed by hand;
#   5. prints the calibration plan, which is what the photographs are read
#      against.
#
# Nothing here writes flash: the verbs used are `r` (read) and `v` (version),
# plus the `b` (RESETDEVICE) inside `scripts/loader-reset.sh`, which the owner
# authorised on 2026-11-10.
#
# Usage:
#   scripts/session-after-write.sh --image <our-boot.bin> --boot-before <backup.bin>
#                                   [--capture 240] [--fill] [--plan]
#                                   --before-sha256 <backup-sha> --image-sha256 <approved-sha> [--whole-partition]
#
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE=""
BOOT_BEFORE=""
BEFORE_SHA=""
IMAGE_SHA=""
CAPTURE_SECONDS=240
WANT_PLAN=0
WANT_FILL=0
OUT_DIR="${OUT_DIR:-/tmp/tb176}"

while [ $# -gt 0 ]; do
    case "$1" in
        --image) IMAGE="$2"; shift 2 ;;
        --boot-before) BOOT_BEFORE="$2"; shift 2 ;;
        --image-sha256) IMAGE_SHA="$2"; shift 2 ;;
        --before-sha256) BEFORE_SHA="$2"; shift 2 ;;
        --capture) CAPTURE_SECONDS="$2"; shift 2 ;;
        --plan) WANT_PLAN=1; shift ;;
        --fill) WANT_FILL=1; shift ;;
        --whole-partition) shift ;; # Always required; keep legacy flag.
        *) echo "session-after-write: unknown argument '$1'" >&2; exit 2 ;;
    esac
done

# The extraction is the part where a transcription error would poison the
# numbers, so it is testable on its own — and the test uses a capture in the
# **adapter's own format**: the console's lines split into 40-byte chunks, as
# they are on the board.
#
# That detail is the test. The panel's report line is ~140 characters, and
# the word `per-phase=` falls **across** a chunk boundary — so no chunk holds
# it whole, and a synthetic log with one line per line would never show the
# defect this guards against: a search over the raw log finds a number only
# when it happens to fall inside one chunk. On the board's real capture of
# 2026-11-11 that string appears **zero** times in the raw log, while the
# number is there, whole.
#
# So the test runs the **production path**: the same report tool the visit
# uses, on the same kind of capture the visit produces.
self_test() {
    local fake
    local out
    local missing=0
    local check

    # The tool's own rehearsal: the format, the split, and the defect.
    if ! python3 "$ROOT/scripts/session-report.py" --self-test; then
        echo "session-after-write: the report tool's self-test FAILED" >&2
        return 1
    fi

    fake="$(mktemp -t tb176fl-selftest.XXXXXX)"
    if ! python3 "$ROOT/scripts/session-report.py" --write-synthetic "$fake" > /dev/null; then
        echo "session-after-write: the synthetic capture could not be written" >&2
        rm -f "$fake"
        return 1
    fi
    if ! out="$(python3 "$ROOT/scripts/session-report.py" "$fake")"; then
        echo "session-after-write: the synthetic capture could not be read" >&2
        rm -f "$fake"
        return 1
    fi
    rm -f "$fake"

    # The **fill** chain, rehearsed: the capture → the reading → the record.
    # The filling is a **dry run** — the record is not touched — because the
    # point is that the number reaches the constant **without a hand typing
    # it**, and that chain is the last link where one could.
    local capture
    local timing
    capture="$(mktemp -t tb176fl-selftest-capture.XXXXXX)"
    timing="$(mktemp -t tb176fl-selftest-timing.XXXXXX)"
    if python3 "$ROOT/scripts/refresh-timing.py" --write-synthetic "$capture" > /dev/null \
        && python3 "$ROOT/scripts/refresh-timing.py" "$capture" --json "$timing" > /dev/null \
        && python3 "$ROOT/scripts/fill-panel-measurements.py" --id phase_ms \
               --reading "$timing" --dry-run > /dev/null; then
        :
    else
        echo "    MISSING: the capture -> the reading -> the record chain" >&2
        missing=1
    fi
    rm -f "$capture" "$timing"

    for check in 'TB176FL_BOOT_OK' '18000000 Hz' 'TIMER_READY' '150 (1500 mV)' \
                 'vcom-probe:' '635 ms' '11 ms over 54 phases' \
                 'PHOTO A' 'PHOTO B'; do
        if ! grep -qF -- "$check" <<< "$out"; then
            echo "    MISSING in the synthetic capture's report: $check" >&2
            missing=1
        fi
    done
    if [ "$missing" -ne 0 ]; then
        echo "session-after-write: the self-test FAILED" >&2
        return 1
    fi
    echo "    the report reads every number out of a capture the adapter wrote"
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
python3 "$ROOT/scripts/board-write-preflight.py" --check-hold || exit 1
if ! [[ "$IMAGE_SHA" =~ ^[0-9a-f]{64}$ ]]; then
    echo "session-after-write: missing preflight --image-sha256" >&2
    exit 2
fi
if ! [[ "$BEFORE_SHA" =~ ^[0-9a-f]{64}$ ]]; then
    echo "session-after-write: missing preflight --before-sha256" >&2
    exit 2
fi
if [ ! -f "$BOOT_BEFORE" ] || [ "$(wc -c < "$BOOT_BEFORE" | tr -d '[:space:]')" != 16777216 ]; then
    echo "session-after-write: --boot-before requires a full 16 MiB pre-write backup" >&2
    exit 2
fi
# Claim all outputs together, including timing.json and plan.json.
mkdir -m 700 -- "$OUT_DIR" || { echo "session-after-write: use a fresh OUT_DIR" >&2; exit 1; }

LOG="$OUT_DIR/after-write.log"
READBACK="$OUT_DIR/boot-readback.bin"

echo "==> 1. the read-back, byte for byte"
# Never truncate a prior capture or a backup aliased to the output path.
if [ -e "$READBACK" ] || [ -L "$READBACK" ] || [ -e "$LOG" ] || [ -L "$LOG" ] ||
   [ -e "$LOG.bin" ] || [ -L "$LOG.bin" ]; then
    echo "session-after-write: use a fresh OUT_DIR" >&2
    exit 1
fi
if ! (set -C; timeout 300 rkflashtool r 0x8000 32768 > "$READBACK"); then
    echo "session-after-write: read failed; stay in loader" >&2
    exit 1
fi
python3 "$ROOT/scripts/boot-readback-verify.py" --image "$IMAGE" --readback "$READBACK" \
    --loader-digest --boot-before "$BOOT_BEFORE" --before-sha256 "$BEFORE_SHA" --image-sha256 "$IMAGE_SHA" || {
    echo "session-after-write: verification failed; stay in loader" >&2
    exit 1
}

echo "==> 2. the capture, and the reset that boots the new image"
nohup python3 "$ROOT/scripts/uart-capture.py" --out "$LOG" --duration "$CAPTURE_SECONDS" \
    > /dev/null 2>&1 &
CAPTURE_PID=$!
sleep 3
# The reset must be **checked**: a reset that did not happen looks exactly
# like a boot that never came - and the report below would then describe the
# board's previous state. An audit of 2026-11-12 found the exit code of
# `loader-reset.sh` ignored here, while that script itself always exited 0.
if ! bash "$ROOT/scripts/loader-reset.sh"; then
    echo "session-after-write: the reset did NOT happen - the board was not reset" >&2
    exit 1
fi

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

# The numbers the visit needs, read out of the capture's **rebuilt lines**.
#
# The reader is `scripts/session-report.py`, not a `grep` over the log: the
# capture's lines are longer than the adapter's chunks, so a search over the
# raw log finds a number only when it happens to fall inside one chunk — and
# the panel's own price (`per-phase=`) is at the **end** of a ~140-character
# line. On the board's real capture of 2026-11-11 that string appears zero
# times in the raw log, while the number is there, whole.
REPORT="$(python3 "$ROOT/scripts/session-report.py" "$LOG")" || {
    echo "session-after-write: the capture carries no console lines" >&2
    exit 1
}
printf '%s\n' "$REPORT"

# The photograph experiment waits **120 s per photograph**, and the board
# prints the cue *before* it waits — so a capture that is too short keeps the
# first cues and loses the last ones. A photograph whose cue is missing
# cannot be tied to its stage, and its residue would land in the record
# against the **wrong** stage, silently.
if printf '%s\n' "$REPORT" | grep -q "PHOTO " && [ "$CAPTURE_SECONDS" -lt 600 ]; then
    echo "    NOTE: the capture was ${CAPTURE_SECONDS}s, and the photograph" >&2
    echo "    experiment waits 120 s per photograph — the panel image needs" >&2
    echo "    --capture 600" >&2
fi

if [ "$WANT_FILL" -eq 1 ]; then
    echo
    echo "==> 5. the measurement into the record"
    # The price of a phase, from **this** capture — and **no number is
    # typed**. The tool that reads the capture writes the reading, and the
    # tool that fills the record takes it: the number reaches the tree with
    # its provenance, and a slip cannot happen between the console and the
    # constant.
    #
    # A capture with no frame (the probe image, which never drives the
    # panel) has no price to write — that is not a failure, it is the
    # answer, and nothing is filled.
    if python3 "$ROOT/scripts/refresh-timing.py" "$LOG" --json "$OUT_DIR/timing.json"; then
        python3 "$ROOT/scripts/fill-panel-measurements.py" --id phase_ms \
            --reading "$OUT_DIR/timing.json" || {
            echo "session-after-write: the record was NOT filled" >&2
            exit 1
        }
        echo "    the record now carries the price of a phase, with its provenance"
    else
        echo "    this capture has no frame — the price of a phase is not measured"
        echo "    here, and nothing is filled"
    fi
fi

if [ "$WANT_PLAN" -eq 1 ]; then
    echo
    echo "==> 6. the calibration plan (the photographs are read against it)"
    ( cd "$ROOT" && cargo run -p calibration-plan --quiet ) > "$OUT_DIR/plan.json" \
        && echo "    plan: $OUT_DIR/plan.json" \
        || echo "    the plan could not be built" >&2
fi

echo
echo "    capture: $LOG"
exit 0
