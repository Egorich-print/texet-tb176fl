#!/usr/bin/env bash
#
# QEMU smoke test for the bare-metal kernel.
#
# Builds the kernel for ARMv7-A and runs it on QEMU's `realview-pb-a8`
# machine (ARM Cortex-A8 — the same core family as the RK2918's).
#
# The test asserts that:
#   1. the kernel links and produces an ARM ELF,
#   2. it boots and prints every boot milestone in order,
#   3. the run ends with the TB176FL_BOOT_OK sentinel,
#   4. and — when this board's own waveform container is on this machine —
#      the kernel that reads the **EBC window** boots with it, and the panel
#      is then driven with the board's **own** phase tables.
#
# What this does NOT prove: anything about the real teXet panel, the touch
# controller, Wi-Fi or the NAND flash. Those remain HARDWARE REQUIRED.
#
# Usage: scripts/run-qemu-smoke.sh [--keep]

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
KERNEL_DIR="$ROOT/firmware/kernel"
# Resolve the kernel's (own workspace) target directory through cargo
# metadata so an externally set CARGO_TARGET_DIR (e.g. Jenkins) is honoured
# instead of assuming firmware/kernel/target.
TARGET_DIR="$(cd "$KERNEL_DIR" && cargo metadata --format-version 1 --no-deps 2>/dev/null \
    | python3 -c 'import sys, json; print(json.load(sys.stdin)["target_directory"])')"
ELF="$TARGET_DIR/armv7a-none-eabihf/release/tb176fl-kernel"
MACHINE="realview-pb-a8"
TIMEOUT_S="${TIMEOUT_S:-10}"
LOG="$(mktemp -t tb176fl-qemu.XXXXXX)"

cleanup() { rm -f "$LOG"; }
trap cleanup EXIT

echo "==> Building kernel for armv7a-none-eabihf"
# The kernel is its own workspace, so it builds into firmware/kernel/target.
rm -f "$ELF"
( cd "$KERNEL_DIR" && cargo build --release --target armv7a-none-eabihf )

if [ ! -f "$ELF" ]; then
    echo "FAIL: kernel ELF not produced at $ELF" >&2
    exit 1
fi

echo "==> Kernel artifact"
echo "    path   : $ELF"
echo "    size   : $(wc -c < "$ELF" | tr -d ' ') bytes"
echo "    type   : $(file -b "$ELF")"

echo "==> Running on QEMU ($MACHINE), ${TIMEOUT_S}s budget"
# The kernel never returns, so the run is bounded by a timeout; 124 is the
# expected exit status and is not an error.
set +e
timeout "$TIMEOUT_S" qemu-system-arm \
    -M "$MACHINE" \
    -m 128 \
    -nographic \
    -kernel "$ELF" \
    > "$LOG" 2>&1
QEMU_STATUS=$?
set -e

cat "$LOG"

if [ "$QEMU_STATUS" -ne 0 ] && [ "$QEMU_STATUS" -ne 124 ]; then
    echo "FAIL: qemu exited with status $QEMU_STATUS" >&2
    exit 1
fi

if ! grep -q "TB176FL_BOOT_OK" "$LOG"; then
    echo "FAIL: TB176FL_BOOT_OK sentinel not found" >&2
    exit 1
fi

# Every milestone must be present, in order.
EXPECTED=(
    BOOT_ENTER STACK_READY BSS_READY EXCEPTIONS_READY MMIO_READY TIMER_READY
    MEMORY_READY STORAGE_PROBE DISPLAY_PROBE INPUT_PROBE NETWORK_PROBE UI_READY
)
PREV=-1
for m in "${EXPECTED[@]}"; do
    LINE="$(grep -n "$m" "$LOG" | head -1 || true)"
    if [ -z "$LINE" ]; then
        echo "FAIL: milestone $m missing from the boot trace" >&2
        exit 1
    fi
    IDX="$(printf '%s' "$LINE" | sed -n 's/^\([0-9]*\):.*/\1/p')"
    if [ "$IDX" -le "$PREV" ]; then
        echo "FAIL: milestone $m is out of order" >&2
        exit 1
    fi
    PREV="$IDX"
done

# The clock's own verdict must agree with the milestone it produced.
#
# The rate is **measured** against the console's bit rate, and a build that
# cannot measure it says so: `rate=UNKNOWN`, and the milestone says the
# nominal spin remains. A build that *can* measure it says `clock=up`. The
# pair is the invariant — a disagreement would mean the kernel's delays are
# not what it says they are, and every duration the console reports would
# then be a measurement of a guess (E-295).
CLOCK_VERDICT="$(grep -m1 'clock: source=' "$LOG" || true)"
if [ -z "$CLOCK_VERDICT" ]; then
    echo "FAIL: the clock printed no verdict at all" >&2
    exit 1
fi
if printf '%s' "$CLOCK_VERDICT" | grep -q 'rate=UNKNOWN'; then
    if ! grep -q 'clock=down:the nominal spin remains' "$LOG"; then
        echo "FAIL: the clock could not measure the rate, but the milestone does not say so" >&2
        exit 1
    fi
else
    if ! grep -q 'clock=up' "$LOG"; then
        echo "FAIL: the clock measured a rate, but the milestone does not say the clock is up" >&2
        exit 1
    fi
fi

# The display milestone must have driven the real panel driver, and the
# register sequence must be the expected one, register by register: the scan
# block 0x0C..0x1C, the line count, the scan control, the window/DSP block,
# the line count; then the DSP control, the line count, the **one** address
# pair of the mode-3 image path, the frame's closing ending — the factory's
# own five writes: the control word, the DSP word, the top control word with
# bit 0 clear, the line count and the top control word again with bit 0 set
# (E-269, research/eink/EBC-FRAME-ENDING.md) — then the factory's acknowledge,
# five more writes to REG 0x3C (E-270, research/eink/wave3/EBC-IRQ.md), and
# the completion write. The factory does **not** clear the border registers —
# its ebc_border_set is never called.
#
# Mode 3 writes the pair **once**: the factory's mode-3 branch points 0x24 at
# the previous 4-bpp payload and 0x28 at the current one and starts the frame
# with its ending, with no second pair and no frame-start address (report
# §15). The 31-write form belongs to the transform's path (mode 9).
EXPECTED_SEQ="0c,10,14,18,1c,50,04,20,2c,30,34,38,50,08,50,24,28,50,3c,08,00,50,00,3c,3c,3c,3c,3c,50"
SEQ="$(grep -o 'panel: [0-9]* writes seq=[a-zA-Z]* offs=[0-9a-f,]*' "$LOG" | head -1 || true)"
if [ -z "$SEQ" ]; then
    echo "FAIL: the panel milestone did not report a register sequence" >&2
    exit 1
fi
if ! printf '%s' "$SEQ" | grep -q "seq=factory"; then
    echo "FAIL: the panel sequence is not the factory's: $SEQ" >&2
    exit 1
fi
if ! printf '%s' "$SEQ" | grep -q "offs=$EXPECTED_SEQ"; then
    echo "FAIL: the panel wrote the wrong registers: $SEQ" >&2
    echo "      expected offs=$EXPECTED_SEQ" >&2
    exit 1
fi
# The EBC's image address has to satisfy the factory's constraint (the two
# high bits clear), because the factory *adds* the frame-start flag to it.
if ! grep -q "img=ok" "$LOG"; then
    echo "FAIL: the EBC image address does not satisfy the factory's constraint" >&2
    exit 1
fi
# The window register must carry the factory's own word for this board: the
# low half is the number of scan lines (800) and the high half the pixels per
# line (600) -> 0x0258_0320.
if ! grep -q "win=0x02580320" "$LOG"; then
    echo "FAIL: the window register does not carry the factory's word" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

# The full refresh's **prediction** must cover every pixel of the picture.
# A pixel the board's own table leaves alone keeps its tone - ghost included
# - so a refresh that changes little is predicted to move few pixels, and the
# image came out half-drawn when that prediction was not checked (E-282).
# The number is in the boot log for exactly this. It is the **mask
# prediction**, not a measurement of the glass (MISSION-STATE §135: board70
# printed 480000/480000 and moved no ink) - the glass observation is the
# photograph's, and the PHOTO cues below ask for it.
MOVED="$(grep -o 'panel: moved=[0-9]*/[0-9]*' "$LOG" | head -1 || true)"
if [ -z "$MOVED" ]; then
    echo "FAIL: the panel milestone did not report how many pixels it moved" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi
if ! printf '%s' "$MOVED" | grep -q "moved=480000/480000"; then
    echo "FAIL: the panel did not move the whole picture: $MOVED" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

# The **differential** refresh must move *less* than the full one, and
# exactly the residual ladder. It carries the page's previous tone, so a
# pixel that did not change is not moved (E-281, E-282) - that is what makes
# it differential, and what lets the glass keep its residual. If this
# number ever equals the full one, the lane array went back to carrying the
# opposite extreme and the residual measurement would measure nothing.
DIFF_MOVED="$(grep -o 'panel: residue: stage=differential mode=partial moved=[0-9]*/[0-9]*' "$LOG" | head -1 || true)"
if [ -z "$DIFF_MOVED" ]; then
    echo "FAIL: the differential refresh did not report how many pixels it moved" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi
if ! printf '%s' "$DIFF_MOVED" | grep -q "moved=112000/480000"; then
    echo "FAIL: the differential refresh did not move exactly the residual ladder: $DIFF_MOVED" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

# The **fast monochrome** stage must move **only** the two patches the
# board's two-level waveform can move: black out of white and white out of
# black (E-280, E-282). A grey patch asked for a grey is not driven at all,
# so the stage moves the clean ladder's black and white patches and nothing
# else - 2 x 140 x 95 = 26600 pixels.
FAST_MOVED="$(grep -o 'panel: residue: stage=fast mode=fast_mono moved=[0-9]*/[0-9]*' "$LOG" | head -1 || true)"
if [ -z "$FAST_MOVED" ]; then
    echo "FAIL: the fast monochrome stage did not report how many pixels it moved" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi
if ! printf '%s' "$FAST_MOVED" | grep -q "moved=26600/480000"; then
    echo "FAIL: the fast monochrome stage moved more than the two-level waveform can move: $FAST_MOVED" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

# The **full** stage's prediction must cover every pixel: it carries the
# opposite extreme of every target, and that is the only drive that cleans
# the glass.
FULL_MOVED="$(grep -o 'panel: residue: stage=full mode=full moved=[0-9]*/[0-9]*' "$LOG" | head -1 || true)"
if [ -z "$FULL_MOVED" ]; then
    echo "FAIL: the full stage did not report how many pixels it moved" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi
if ! printf '%s' "$FULL_MOVED" | grep -q "moved=480000/480000"; then
    echo "FAIL: the full stage did not move the whole picture: $FULL_MOVED" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

# The **cue to photograph** must be on the console - three of them, one per
# photograph, and the last one must name the stage the glass is showing. The
# photograph is the measurement (E-298), so a boot that never says
# "photograph it now" has told the owner nothing to do. PHOTO is an
# **invitation**: without the photograph the observation of the glass stays
# unknown, whatever the moved= prediction said (§135).
PHOTO_LINES=""
for PHOTO in A B C; do
    if ! grep -q "PHOTO $PHOTO —" "$LOG"; then
        echo "FAIL: the console did not ask for photograph $PHOTO" >&2
        grep -o "panel: .*" "$LOG" >&2 || true
        exit 1
    fi
    PHOTO_LINES="${PHOTO_LINES}$(grep -o "panel: residue: PHOTO $PHOTO —.*" "$LOG" | head -1) | "
done
if ! grep -q "the glass keeps the differential stage" "$LOG"; then
    echo "FAIL: the console does not say what the glass keeps" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

# The reader must have drawn a **book**, not a placeholder, and the book must
# have come **off the card**: the store holds the card's three books, it put them there,
# it was parsed into more than one page, its outline has entries, the find
# path found the probe word, and the frame carries ink. A boot that says "the
# interface drew" but nothing about a book would pass the milestones above
# while the reader was quietly broken.
if ! grep -q "reader: books=3 card=3 " "$LOG"; then
    echo "FAIL: the reader did not report a book on the shelf that came off the card" >&2
    grep -o "reader: .*" "$LOG" >&2 || true
    exit 1
fi
READER_LINE="$(grep -o 'reader: .*' "$LOG" | head -1 || true)"
if ! printf '%s' "$READER_LINE" | grep -qE 'pages=[2-9][0-9]*'; then
    echo "FAIL: the book was not paginated into more than one page: $READER_LINE" >&2
    exit 1
fi
if ! printf '%s' "$READER_LINE" | grep -qE 'toc=[1-9][0-9]*'; then
    echo "FAIL: the book has no outline: $READER_LINE" >&2
    exit 1
fi
if ! printf '%s' "$READER_LINE" | grep -qE 'hits=[1-9][0-9]*'; then
    echo "FAIL: the find path did not find the probe word: $READER_LINE" >&2
    exit 1
fi
if ! printf '%s' "$READER_LINE" | grep -qE 'ink=[1-9][0-9]*'; then
    echo "FAIL: the drawn frame carries no ink: $READER_LINE" >&2
    exit 1
fi
# The reader's memory must have been written to the card and read back from
# the **remounted** bytes: the same generation on both sides, and the bookmark
# it took before saving still in it.
if ! printf '%s' "$READER_LINE" | grep -qE 'state=[1-9][0-9]*/[1-9][0-9]*'; then
    echo "FAIL: the state was not saved to the card and read back: $READER_LINE" >&2
    exit 1
fi
if ! printf '%s' "$READER_LINE" | grep -q 'state=\([0-9]*\)/\1'; then
    echo "FAIL: the read-back generation is not the one that was written: $READER_LINE" >&2
    exit 1
fi
if ! printf '%s' "$READER_LINE" | grep -qE 'marks=[1-9][0-9]*'; then
    echo "FAIL: the read-back state lost its bookmark: $READER_LINE" >&2
    exit 1
fi
# The storage milestone must say what is actually there: a RAM store that
# works, and a NAND driver that does not exist yet.
if ! grep -q "STORAGE_PROBE ram-fs=ok,nand=absent" "$LOG"; then
    echo "FAIL: the storage milestone does not report the RAM store honestly" >&2
    grep -o "STORAGE_PROBE.*" "$LOG" >&2 || true
    exit 1
fi

# The host-side transformation must have produced the drive codes: one byte
# per source word, per phase. The words are the **window's**, not the frame's:
# 600x896/4 = 134400 per phase, because the EBC scans the 896-row window the
# `0x2C` register names while the panel has 800 lines. The full refresh reads
# the `0xD1` GC16 row, whose count at 22 °C is 54 phases (`E-280`), so the
# buffer is 134400 x 54 = 7 257 600 bytes.
if ! grep -q "codes=7257600/54ph" "$LOG"; then
    echo "FAIL: the drive codes are missing or the wrong size" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

echo "==> PASS: kernel booted, all 12 milestones emitted in order, sentinel present."
echo "==> PASS: the real panel driver wrote the factory's register sequence."
echo "    ($SEQ)"
echo "==> PASS: the differential refresh moved only the residual ladder."
echo "    $DIFF_MOVED"
echo "==> PASS: the fast monochrome stage moved only the black and white patches."
echo "    $FAST_MOVED"
echo "==> PASS: the full stage moved the whole picture."
echo "    $FULL_MOVED"
echo "==> PASS: the console asked for the three photographs."
echo "    $PHOTO_LINES"
echo "==> PASS: the reader parsed a book, paginated it and drew it on the panel."
echo "    ($READER_LINE)"
echo "    (qemu-verified only. Hardware behaviour is still NOT RUN — HARDWARE REQUIRED.)"

# --- the board's own container, in the model's memory ------------------------
#
# The loader stages this board's **complete** waveform container into the EBC
# window before it hands over to the kernel (`E-210`), so a kernel needs no
# NAND reader to get the panel's own waveform. That path is the one thing the
# first boot above cannot check: the container is a third-party binary and is
# **not committed** — its SHA-256 and the fetch command live in
# `research/eink/artifacts/README.md`.
#
# When the artefact IS on this machine, the smoke runs a second boot with the
# container preloaded into the model's memory at the window's stand-in address
# (`0x0400_0000` — the model's RAM starts at zero, so the board's
# `0x6BE00000` is not addressable there) and checks that the panel is then
# driven with the board's **own** phase tables. The bytes are the real ones;
# only the address is a stand-in.
CONTAINER="$ROOT/research/eink/artifacts/waveform-tb176fl-board.rkf"
WINDOW_STAND_IN="0x04000000"
LOG_WINDOW="$(mktemp -t tb176fl-qemu-window.XXXXXX)"

if [ ! -f "$CONTAINER" ]; then
    echo "==> SKIP: this board's waveform container is not on this machine."
    echo "    The EBC-window path stays unexercised; the fetch command is in"
    echo "    research/eink/artifacts/README.md."
    rm -f "$LOG_WINDOW"
else
    echo "==> Building the kernel that reads the EBC window (ebc-window + qemu)"
    ( cd "$KERNEL_DIR" && cargo build --release --target armv7a-none-eabihf --features ebc-window,qemu )
    echo "==> Running on QEMU ($MACHINE) with the container in the window"
    set +e
    timeout "$TIMEOUT_S" qemu-system-arm \
        -M "$MACHINE" \
        -m 128 \
        -nographic \
        -kernel "$ELF" \
        -device loader,file="$CONTAINER",addr="$WINDOW_STAND_IN",force-raw=on \
        > "$LOG_WINDOW" 2>&1
    WINDOW_STATUS=$?
    set -e
    cat "$LOG_WINDOW"

    if [ "$WINDOW_STATUS" -ne 0 ] && [ "$WINDOW_STATUS" -ne 124 ]; then
        echo "FAIL: qemu exited with status $WINDOW_STATUS on the window boot" >&2
        rm -f "$LOG_WINDOW"
        exit 1
    fi
    if ! grep -q "TB176FL_BOOT_OK" "$LOG_WINDOW"; then
        echo "FAIL: the window boot did not reach TB176FL_BOOT_OK" >&2
        rm -f "$LOG_WINDOW"
        exit 1
    fi
    # The whole point of this boot: the panel was driven with the **board's
    # own** waveform, read out of the window the loader stages it in.
    if ! grep -q "waveform=container" "$LOG_WINDOW"; then
        echo "FAIL: the panel was not driven with the container from the window" >&2
        grep -o "panel: .*" "$LOG_WINDOW" >&2 || true
        rm -f "$LOG_WINDOW"
        exit 1
    fi
    # ...and with it, the factory's register sequence is still the factory's.
    WINDOW_SEQ="$(grep -o 'panel: [0-9]* writes seq=[a-zA-Z]* offs=[0-9a-f,]*' "$LOG_WINDOW" | head -1 || true)"
    if ! printf '%s' "$WINDOW_SEQ" | grep -q "offs=$EXPECTED_SEQ"; then
        echo "FAIL: the window boot wrote the wrong registers: $WINDOW_SEQ" >&2
        rm -f "$LOG_WINDOW"
        exit 1
    fi
    if ! grep -q "codes=7257600/54ph" "$LOG_WINDOW"; then
        echo "FAIL: the window boot produced no drive codes" >&2
        rm -f "$LOG_WINDOW"
        exit 1
    fi
    echo "==> PASS: the kernel read the EBC window and drove the panel with the"
    echo "    board's own waveform container."
    echo "    ($WINDOW_SEQ)"
    echo "    (the container is real; the window's address is a stand-in for the"
    echo "     model. The board's own address is 0x6BE00000 — E-210.)"
    rm -f "$LOG_WINDOW"
fi
