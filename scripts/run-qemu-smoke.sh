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
#   3. the run ends with the TB176FL_BOOT_OK sentinel.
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

# The display milestone must have driven the real panel driver, and the
# register sequence must be the factory's, register by register: the scan
# block 0x0C..0x1C, the line count, the scan control, the window/DSP block,
# the line count; then the DSP control, the line count, the image address
# pair, the line count, the address with the start flag, and the control
# words that end the frame. The factory does **not** clear the border
# registers — its ebc_border_set is never called.
EXPECTED_SEQ="0c,10,14,18,1c,50,04,20,2c,30,34,38,50,08,50,24,28,50,24,28,3c,08,00,50,00,3c,00,50"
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

# The reader must have drawn a **book**, not a placeholder: the store holds
# one book, it was parsed into more than one page, its outline has entries,
# the find path found the probe word, and the frame carries ink. A boot that
# says "the interface drew" but nothing about a book would pass the
# milestones above while the reader was quietly broken.
if ! grep -q "reader: books=1 " "$LOG"; then
    echo "FAIL: the reader did not report a book on the shelf" >&2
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
# The storage milestone must say what is actually there: a RAM store that
# works, and a NAND driver that does not exist yet.
if ! grep -q "STORAGE_PROBE ram-fs=ok,nand=absent" "$LOG"; then
    echo "FAIL: the storage milestone does not report the RAM store honestly" >&2
    grep -o "STORAGE_PROBE.*" "$LOG" >&2 || true
    exit 1
fi

# The host-side transformation must have produced the drive codes: one byte
# per source word, per phase — 600x800/4 = 120000 bytes per phase.
if ! grep -q "codes=1200000/" "$LOG"; then
    echo "FAIL: the drive codes are missing or the wrong size" >&2
    grep -o "panel: .*" "$LOG" >&2 || true
    exit 1
fi

echo "==> PASS: kernel booted, all 12 milestones emitted in order, sentinel present."
echo "==> PASS: the real panel driver wrote the factory's register sequence."
echo "    ($SEQ)"
echo "==> PASS: the reader parsed a book, paginated it and drew it on the panel."
echo "    ($READER_LINE)"
echo "    (qemu-verified only. Hardware behaviour is still NOT RUN — HARDWARE REQUIRED.)"
