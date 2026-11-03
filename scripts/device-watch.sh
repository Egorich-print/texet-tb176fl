#!/usr/bin/env bash
#
# Unattended device watcher for the teXet TB-176FL.
#
# The owner reported the e-reader connected, but it never enumerated on this
# host: no USB device, no ADB, no LAN host. This script watches for it and, the
# moment a Rockchip device appears, runs the **read-only** probes and stores
# what they return.
#
# It never writes to the device. The destructive half of `rkflashtool`
# (`w`, `j`, `P`, `e`, `M`, `B`, `b`) is never invoked.
#
# Usage:
#   scripts/device-watch.sh --once      # single check, no loop
#   scripts/device-watch.sh             # poll every 20 s (default)
#
# Output: research/device/  (created on first successful detection)

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT/research/device"
LOG="$OUT_DIR/watch.log"
INTERVAL="${INTERVAL:-20}"
ONCE=0
[ "${1:-}" = "--once" ] && ONCE=1

mkdir -p "$OUT_DIR"

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*" | tee -a "$LOG"; }

# --- detection --------------------------------------------------------------
detect_usb() {
    # A Rockchip device shows up with VID 0x2207 in any of its modes.
    ioreg -l -w0 2>/dev/null | grep -qiE '"idVendor" = 8727|2207|0x2207' && return 0
    return 1
}

detect_rkflashtool() {
    command -v rkflashtool >/dev/null 2>&1 || return 1
    # `l` lists devices; it writes nothing.
    rkflashtool l 2>&1 | grep -qiE "found|device" && return 0
    return 1
}

detect_adb() {
    command -v adb >/dev/null 2>&1 || return 1
    adb devices 2>/dev/null | grep -qE "^[^ ]+\s+device" && return 0
    return 1
}

run_probes() {
    log "=== device detected; running READ-ONLY probes ==="

    if command -v rkflashtool >/dev/null 2>&1; then
        # `v` reads the chip version/id. This is the single command that
        # settles RK29xx vs RK2918.
        timeout 30 rkflashtool v > "$OUT_DIR/chip-version.txt" 2>&1
        log "chip version -> $OUT_DIR/chip-version.txt"
        sed 's/^/    /' "$OUT_DIR/chip-version.txt" | tee -a "$LOG"

        # `n` reads the NAND info: type, size, geometry.
        timeout 30 rkflashtool n > "$OUT_DIR/nand-info.txt" 2>&1
        log "nand info    -> $OUT_DIR/nand-info.txt"
        sed 's/^/    /' "$OUT_DIR/nand-info.txt" | tee -a "$LOG"

        # `p` fetches the device's OWN parameter block. Compare it with the
        # factory one (research/factory-firmware/extracted/parameter.txt): a
        # difference means the shipped mtdparts differs from the template.
        timeout 30 rkflashtool p > "$OUT_DIR/device-parameter.bin" 2>&1
        log "device parameter -> $OUT_DIR/device-parameter.bin ($(wc -c < "$OUT_DIR/device-parameter.bin") bytes)"

        # `r` reads a partition by name — read-only.
        for part in parameter system boot kernel recovery; do
            timeout 60 rkflashtool r "$part" > "$OUT_DIR/part-$part.bin" 2>/dev/null
            sz=$(wc -c < "$OUT_DIR/part-$part.bin" 2>/dev/null || echo 0)
            log "partition $part: $sz bytes"
        done
    fi

    if command -v adb >/dev/null 2>&1 && adb devices 2>/dev/null | grep -qE "^[^ ]+\s+device"; then
        log "=== ADB device present; collecting the device's own facts ==="
        {
            echo "# Collected $(date -u +%Y-%m-%dT%H:%M:%SZ) from the running device"
            echo
            echo "## /proc/cpuinfo"
            timeout 20 adb shell cat /proc/cpuinfo 2>&1
            echo
            echo "## /proc/meminfo (first 12 lines)"
            timeout 20 adb shell cat /proc/meminfo 2>&1 | head -12
            echo
            echo "## /proc/mtd"
            timeout 20 adb shell cat /proc/mtd 2>&1
            echo
            echo "## /proc/partitions"
            timeout 20 adb shell cat /proc/partitions 2>&1
            echo
            echo "## /proc/iomem (the register map)"
            timeout 20 adb shell cat /proc/iomem 2>&1
            echo
            echo "## device tree model"
            timeout 20 adb shell cat /proc/device-tree/model 2>&1 | tr -d '\000'
            echo
            echo "## E-Ink / display sysfs"
            timeout 20 adb shell ls -la /sys/class/leds/ /sys/class/backlight/ 2>&1
            echo
            echo "## dmesg (E-Ink / ebc / epd / fb lines)"
            timeout 30 adb shell dmesg 2>&1 | grep -iE "ebc|epd|eink|panel|framebuffer|fb0|lcdc|waveform" | head -120
        } > "$OUT_DIR/device-facts.txt" 2>&1
        log "device facts -> $OUT_DIR/device-facts.txt"
    fi

    log "=== probes complete ==="
    log "NOTE: nothing was written to the device. No flash operation was attempted."
}

while true; do
    if detect_usb || detect_rkflashtool || detect_adb; then
        run_probes
        [ "$ONCE" -eq 1 ] && break
    else
        [ "$ONCE" -eq 1 ] && { log "no Rockchip/ADB device visible"; break; }
    fi
    sleep "$INTERVAL"
done
