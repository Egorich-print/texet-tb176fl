#!/usr/bin/env bash
#
# Supervisor for the macOS TPL listener, specialised for the teXet.
#
# What it does:
#   1. keeps the TPL listener alive (restarts it if it dies);
#   2. watches for the BOOK specifically - Rockchip's USB vendor id (0x2207,
#      loader / MASKROM / ADB), Google's Android vendor id (0x18d1), and the
#      book's known Wi-Fi MAC prefix 00:11:7f;
#   3. the moment the book is detected, runs the READ-ONLY probes
#      (rkflashtool v / n / p / r, and ADB if it answers) and records the
#      evidence under research/device/.
#
# The destructive set of rkflashtool is never invoked (canonical table:
# docs/flashing/FLASHING-ROUTES.md — w,j,P,e,M,B,b).
#
# Usage: scripts/tpl-watchdog.sh

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT/research/device"
PROBE_DIR="$OUT_DIR/probes"
LISTENER="$ROOT/tools/macos-tpl-listener/tpl-listener"
LOG="$OUT_DIR/tpl.log"
WATCH_LOG="$OUT_DIR/tpl-watch.log"
INTERVAL="${INTERVAL:-5}"
HEARTBEAT="${HEARTBEAT:-1}"

mkdir -p "$OUT_DIR" "$PROBE_DIR"

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*" | tee -a "$WATCH_LOG"; }

# Build the listener if it is missing.
if [ ! -x "$LISTENER" ]; then
    log "building the TPL listener"
    ( cd "$(dirname "$LISTENER")" && \
      clang -O2 -framework Foundation -framework IOKit -o tpl-listener tpl-listener.m ) || {
        log "FATAL: could not build the listener"; exit 1;
      }
fi

# The watch list. 0x2207 = Rockchip (loader / MASKROM / ADB),
# 0x18d1 = Google (Android ADB / MTP), 00:11:7f = the book's Wi-Fi MAC.
WATCH_ARGS=(--watch 0x2207:0 --watch 0x18d1:0 --watch-mac 00:11:7f)
# The operator's phone is an Android device on the same bus and would
# otherwise trip the 0x18d1 watch on every listener restart. It is excluded
# by its USB serial number; the book is not.
WATCH_ARGS+=(--ignore-serial 48a859ee)

log "watchdog starting"
log "  listener : $LISTENER"
log "  log      : $LOG"
log "  probes   : $PROBE_DIR"

LAST_SIZE=0

while true; do
    # (Re)start the listener if it is not running.
    if ! pgrep -f "tpl-listener --log" >/dev/null 2>&1; then
        log "listener not running - starting it"
        nohup "$LISTENER" --log "$LOG" "${WATCH_ARGS[@]}" >> "$OUT_DIR/tpl-listener.out" 2>&1 &
        sleep 2
        LAST_SIZE=$(wc -c < "$LOG" 2>/dev/null || echo 0)
        continue
    fi

    # React to the book appearing.
    SIZE=$(wc -c < "$LOG" 2>/dev/null || echo 0)
    if [ "$SIZE" -gt "$LAST_SIZE" ]; then
        NEW=$(tail -c $((SIZE - LAST_SIZE)) "$LOG")
        if printf '%s' "$NEW" | grep -q "WATCHED DEVICE DETECTED"; then
            log "=== THE BOOK DETECTED ON USB — running the read-only probes ==="
            printf '%s\n' "$NEW" | grep -E "VID:PID|product|serial|WATCHED" | sed 's/^/    /' | tee -a "$WATCH_LOG"

            if command -v rkflashtool >/dev/null 2>&1; then
                timeout 30 rkflashtool v > "$PROBE_DIR/chip-version.txt" 2>&1
                log "  chip version   -> $PROBE_DIR/chip-version.txt"
                sed 's/^/      /' "$PROBE_DIR/chip-version.txt" | tee -a "$WATCH_LOG"
                timeout 30 rkflashtool n > "$PROBE_DIR/nand-info.txt" 2>&1
                log "  nand info      -> $PROBE_DIR/nand-info.txt"
                sed 's/^/      /' "$PROBE_DIR/nand-info.txt" | tee -a "$WATCH_LOG"
                timeout 30 rkflashtool p > "$PROBE_DIR/device-parameter.bin" 2>&1
                log "  device param   -> $PROBE_DIR/device-parameter.bin ($(wc -c < "$PROBE_DIR/device-parameter.bin") bytes)"
            fi

            if command -v adb >/dev/null 2>&1; then
                adb devices -l 2>&1 | sed 's/^/      /' | tee -a "$WATCH_LOG"
                for s in $(adb devices 2>/dev/null | awk '$2=="device"{print $1}'); do
                    m=$(adb -s "$s" shell getprop ro.product.model 2>/dev/null | tr -d '\r\n')
                    mf=$(adb -s "$s" shell getprop ro.product.manufacturer 2>/dev/null | tr -d '\r\n')
                    case "$mf $m" in
                        *Nothing*|*A065*|*Pong*) continue ;;
                    esac
                    log "  reader over ADB: $s ($mf $m)"
                    "$ROOT/scripts/device-watch.sh" --once >> "$WATCH_LOG" 2>&1 || true
                done
            fi

            log "=== probes finished (read-only; nothing was written) ==="
        fi
        LAST_SIZE=$SIZE
    fi

    # Heartbeat, so an idle watchdog is distinguishable from a dead one.
    if [ -n "${HEARTBEAT:-}" ]; then
        log "watching (tpl bytes: $(wc -c < "$LOG" 2>/dev/null || echo 0), listener pid: $(pgrep -f 'tpl-listener --log' | head -1))"
    fi

    sleep "$INTERVAL"
done
