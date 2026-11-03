#!/usr/bin/env bash
# Capture the teXet TB-176FL boot console over the board's UART test pads.
#
# The board exposes four gold pads silkscreened TX / RX / 3.3V / GND
# (research/device/TEARDOWN-EVIDENCE.md §2.6). The factory kernel command line
# is `console=ttyS1,115200n8n`, so those pads carry the boot log.
#
# Wiring:  adapter TX -> board RX pad
#           adapter RX -> board TX pad
#           adapter GND -> board GND pad
#           adapter VCC -> NOT connected (the board is powered by its own
#                          battery/charger; the 3.3V pad is an output, do not
#                          feed 5 V into it)
#
# Usage:
#   scripts/uart-console.sh                 # auto-detect a serial port
#   scripts/uart-console.sh /dev/tty.usbserial-0001
#   scripts/uart-console.sh /dev/tty.usbserial-0001 115200
#
# Ctrl-C stops the capture. The log is written to research/device/uart/.
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
outdir="$repo/research/device/uart"
mkdir -p "$outdir"

baud="${2:-115200}"
port="${1:-}"

if [[ -z "$port" ]]; then
  # macOS: /dev/cu.* is the call-out device (correct one for a terminal).
  port="$(ls /dev/cu.usbserial* /dev/cu.SLAB* /dev/cu.usbmodem* 2>/dev/null | head -1 || true)"
  if [[ -z "$port" ]]; then
    echo "no serial port found — plug in the USB-TTL adapter, or pass a device path" >&2
    echo "candidates:" >&2
    ls /dev/cu.* 2>/dev/null | grep -Ei 'usb|serial|modem|slab' >&2 || true
    exit 1
  fi
fi

[[ -e "$port" ]] || { echo "no such device: $port" >&2; exit 1; }

log="$outdir/console-$(date +%Y%m%d-%H%M%S).log"
echo "port   : $port"
echo "baud   : $baud"
echo "log    : $log"
echo "stop   : Ctrl-C"
echo

# Raw settings, no echo, no flow control. 8N1, matching the factory cmdline.
stty -f "$port" "$baud" raw -echo -crtscts 2>/dev/null || {
  echo "stty failed on $port — is the adapter plugged in and readable?" >&2
  exit 1
}

cleanup() { kill "$cat_pid" 2>/dev/null || true; }
trap cleanup EXIT INT TERM

cat "$port" > "$log" &
cat_pid=$!
wait "$cat_pid" || true
