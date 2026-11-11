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
#   scripts/uart-console.sh                       # auto-detect a serial port
#   scripts/uart-console.sh /dev/cu.usbserial-0001
#   scripts/uart-console.sh /dev/cu.usbserial-0001 115200
#
# Notes:
# * Use the /dev/cu.* (callout) node. The /dev/tty.* (dial-in) node blocks in
#   open() until carrier detect, which a UART never asserts.
# * On macOS `stty` refuses to change the baud rate of an FTDI node (it stays
#   at the 9600 default), so the port is configured through termios instead.
#
# Ctrl-C stops the capture. Logs go to research/device/uart/ (git-ignored).
set -euo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
outdir="$repo/research/device/uart"
mkdir -p "$outdir"

baud="${2:-115200}"
port="${1:-}"

if [[ -z "$port" ]]; then
  port="$(ls /dev/cu.usbserial* /dev/cu.wchusbserial* /dev/cu.SLAB* /dev/cu.usbmodem* 2>/dev/null | head -1 || true)"
  if [[ -z "$port" ]]; then
    echo "no serial port found — plug in the USB-TTL adapter, or pass a device path" >&2
    echo "candidates:" >&2
    ls /dev/cu.* 2>/dev/null | grep -Ei 'usb|serial|modem|slab|wch' >&2 || true
    exit 1
  fi
fi

[[ -e "$port" ]] || { echo "no such device: $port" >&2; exit 1; }
case "$port" in
  /dev/tty.*) echo "use the callout node (${port/tty./cu.}) — the dial-in node blocks on carrier detect" >&2; exit 1 ;;
esac

log="$outdir/console-$(date +%Y%m%d-%H%M%S).log"
echo "port : $port"
echo "baud : $baud"
echo "log  : $log"
echo "stop : Ctrl-C"

python3 - "$port" "$baud" "$log" <<'PY'
import fcntl, os, select, struct, sys, termios, time

# macOS cannot set a non-standard line speed through termios (there is no
# B1500000), but the Apple serial driver takes one through IOSSIOSerialSpeed.
# The Rockchip's Bluetooth chip (BCM4329) talks HCI at 1 500 000 baud, so if
# the test pads happen to carry the Bluetooth UART, that is the speed to see.
IOSSIOSerialSpeed = 0x80045402
CUSTOM_BAUDS = (1500000, 921600, 460800, 250000)

port, baud, logpath = sys.argv[1], int(sys.argv[2]), sys.argv[3]
fd = os.open(port, os.O_RDWR | os.O_NOCTTY)
# The adapter's DTR is the relay's control line, and the driver asserts it
# on open: an asserted DTR is a held power button (`scripts/console_lines.py`).
fcntl.ioctl(fd, termios.TIOCMBIC, struct.pack('i', termios.TIOCM_DTR | termios.TIOCM_RTS))
a = termios.tcgetattr(fd)
a[0] = 0                      # iflag: raw
a[1] = 0                      # oflag: raw
a[2] = termios.CS8 | termios.CREAD | termios.CLOCAL
a[3] = 0                      # lflag: raw
# A speed termios does not know (1 500 000 baud and friends) is set through
# the driver below; start from a known one.
known = getattr(termios, f"B{baud}", None)
if known is not None:
    a[4] = known
    a[5] = known
a[6][termios.VMIN] = 0
a[6][termios.VTIME] = 0
termios.tcsetattr(fd, termios.TCSANOW, a)

# If the requested speed is not one termios knows, set it through the driver.
if not hasattr(termios, f"B{baud}"):
    for candidate in CUSTOM_BAUDS:
        if candidate == baud:
            fcntl.ioctl(fd, IOSSIOSerialSpeed, struct.pack("i", baud))
            print(f"custom line speed set through IOSSIOSerialSpeed: {baud}", flush=True)
            break
else:
    a = termios.tcgetattr(fd)
    a[4] = getattr(termios, f"B{baud}")
    a[5] = a[4]
    termios.tcsetattr(fd, termios.TCSANOW, a)

log = open(logpath, "ab", buffering=0)
log.write(f"\n===== capture start {time.strftime('%H:%M:%S')} {port} {baud} =====\n".encode())
print(f"listening on {port} @ {baud}", flush=True)
try:
    while True:
        r, _, _ = select.select([fd], [], [], 0.3)
        if not r:
            continue
        data = os.read(fd, 4096)
        if not data:
            continue
        log.write(data)
        log.write(b"\n")
        sys.stdout.write(data.decode("latin-1"))
        sys.stdout.flush()
except KeyboardInterrupt:
    pass
finally:
    log.write(f"\n===== capture end {time.strftime('%H:%M:%S')} =====\n".encode())
    log.close()
    os.close(fd)
PY
