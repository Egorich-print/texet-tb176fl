#!/usr/bin/env bash
#
# Arm every device detector at once.
#
# The detectors are background processes; they survive the closing of a
# terminal (nohup + reparent), but NOT a reboot or a logout that kills the
# user session. Run this once after either, and the whole bring-up battery is
# back up:
#
#   scripts/arm-detectors.sh
#
# What gets armed:
#   tools/macos-tpl-listener/tpl-listener  - USB Task-Port-Layer watcher,
#                                             specialised for the book
#   scripts/tpl-watchdog.sh                - supervises the listener, restarts
#                                             it if it dies, and runs the
#                                             read-only probes when the book
#                                             appears
#   scripts/device-watch.sh                - reacts to a new USB device or to
#                                             ADB-over-TCP on the book's LAN
#                                             address
#   scripts/lan-dhcp-watch.py             - catches the book joining the LAN
#
# Nothing here writes to the device.

set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$ROOT/research/device"
mkdir -p "$OUT"

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*" | tee -a "$OUT/detectors.log"; }

# Build the listener if needed.
if [ ! -x "$ROOT/tools/macos-tpl-listener/tpl-listener" ]; then
    log "building the TPL listener"
    ( cd "$ROOT/tools/macos-tpl-listener" && \
      clang -O2 -framework Foundation -framework IOKit -o tpl-listener tpl-listener.m ) \
      || { log "FATAL: listener build failed"; exit 1; }
fi

# Replace any previous instances so this is idempotent.
pkill -f "tpl-watchdog.sh"      >/dev/null 2>&1
pkill -f "tpl-listener --log"   >/dev/null 2>&1
pkill -f "device-watch.sh"       >/dev/null 2>&1
pkill -f "lan-dhcp-watch.py"     >/dev/null 2>&1
pkill -f "tcpdump -i en0"       >/dev/null 2>&1
sleep 2

nohup "$ROOT/scripts/tpl-watchdog.sh" > "$OUT/tpl-watchdog.out" 2>&1 &
log "armed tpl-watchdog.sh (pid $!)"

nohup "$ROOT/scripts/device-watch.sh" > "$OUT/watcher.out" 2>&1 &
log "armed device-watch.sh (pid $!)"

# The DHCP watcher needs root for tcpdump; use sudo when it is available and
# fall back to running it unprivileged (which then cannot capture).
if command -v sudo >/dev/null 2>&1 && sudo -n true 2>/dev/null; then
    nohup sudo "$ROOT/scripts/lan-dhcp-watch.py" --interface en0 > "$OUT/lan-dhcp.log" 2>&1 &
    log "armed lan-dhcp-watch.py (pid $!, via sudo)"
elif [ "$(id -u)" = "0" ]; then
    nohup "$ROOT/scripts/lan-dhcp-watch.py" --interface en0 > "$OUT/lan-dhcp.log" 2>&1 &
    log "armed lan-dhcp-watch.py (pid $!, as root)"
else
    log "NOTE: lan-dhcp-watch.py needs root for tcpdump; run: sudo scripts/lan-dhcp-watch.py"
fi

# Passive capture of everything on the wire, for the record.
if [ "$(id -u)" = "0" ]; then
    nohup tcpdump -i en0 -n -e -w /tmp/lan.pcap \
        'arp or (udp port 67 or 68) or icmp or (udp port 123) or (udp port 5353) or (tcp port 5555)' \
        > "$OUT/tcpdump.log" 2>&1 &
    log "armed tcpdump (pid $!)"
else
    log "NOTE: the passive tcpdump needs root; run: sudo tcpdump -i en0 -w /tmp/lan.pcap 'arp or udp port 67 or 68 or icmp'"
fi

sleep 6
log "--- status ---"
pgrep -fl "tpl-watchdog|tpl-listener|device-watch.sh|lan-dhcp-watch" | sed 's/^/    /'
