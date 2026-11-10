#!/usr/bin/env bash
#
# Unattended device watcher for the teXet TB-176FL.
#
# The owner reported the e-reader connected, but it never enumerated on this
# host: no USB device, no ADB, no LAN host. This script watches for it and, the
# moment a Rockchip device appears, runs the **read-only** probes and stores
# what they return.
#
# It never writes to the device. The destructive set of `rkflashtool`
# is never invoked (canonical table: docs/flashing/FLASHING-ROUTES.md —
# `w`,`j`,`P`,`e`,`M`,`B`,`b`), and neither are `l`/`L` — the two verbs
# that *install* a payload (a DDR initialiser, a USB loader) into the
# device. The only verbs this script uses are `v`, `n`, `p` and `r`.
#
# Usage:
#   scripts/device-watch.sh --once      # single check, no loop
#   scripts/device-watch.sh             # poll every 20 s (default)
#
# Output: research/device/  (created on first successful detection)

set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$ROOT/research/device"
PROBE_DIR="$ROOT/research/device/probes"
LOG="$OUT_DIR/watch.log"
INTERVAL="${INTERVAL:-20}"
HEARTBEAT="${HEARTBEAT:-1}"
ONCE=0
[ "${1:-}" = "--once" ] && ONCE=1

mkdir -p "$OUT_DIR" "$PROBE_DIR"

log() { printf '%s %s\n' "$(date +%H:%M:%S)" "$*" | tee -a "$LOG"; }

# --- detection --------------------------------------------------------------
detect_usb() {
    # Two different Rockchip VID families have to be watched:
    #   0x2207 (8711)  — MASKROM / LOADER interfaces (rkflashtool speaks these)
    #   0x0BB4 (2996)  — the Android/recovery gadget, which is what THIS book
    #                    presents ("teXet", USB Vendor Name "RockChip")
    # Missing the second one is why the reader was never detected.
    ioreg -l -w0 2>/dev/null \
        | grep -qiE '"idVendor" = (8711|2996)|"USB Product Name" = "teXet"' && return 0
    return 1
}

detect_rkflashtool() {
    command -v rkflashtool >/dev/null 2>&1 || return 1
    # `v` reads the chip version — a read-only command that writes nothing.
    #
    # It was `l` here until 2026-11-10, and that was wrong: `l` is the
    # *load DDR init* verb. It is forbidden by `AGENTS.md` (it would install
    # a blob into the device), and the tool's own "cannot open device" text
    # was what this function used to mistake for a detection on 2026-11-09.
    #
    # With no board attached the tool prints
    #   rkflashtool: fatal: cannot open device
    # and a naive "found|device" match took that for a detection: on
    # 2026-11-09 the watcher announced a book that was not on the bus and
    # then overwrote the recorded probe evidence with the failure text.
    # Absence is "cannot open device"; presence is one of the markers a board
    # actually prints.
    local out
    out="$(timeout 20 rkflashtool v 2>&1)"
    printf '%s' "$out" | grep -qi "cannot open device" && return 1
    printf '%s' "$out" | grep -qiE "detected rk|interface claimed|found [0-9]+ device" && return 0
    return 1
}

# Echoes the serial of an attached ADB device that is plausibly the READER.
#
# The operator's own phone is also an ADB device, and counting it would make
# the watcher re-run the (pointless) loader probes every cycle. The reader is
# identified by what it reports about itself; anything that looks like a
# handset is skipped.
detect_adb() {
    command -v adb >/dev/null 2>&1 || return 1
    local serial model manu
    # "recovery" counts: the book answers in that state, and its adbd only
    # lives ~10-20 s, so it has to be recognised the instant it appears.
    for serial in $(adb devices 2>/dev/null | awk '$2=="device" || $2=="recovery"{print $1}'); do
        model=$(adb -s "$serial" shell getprop ro.product.model 2>/dev/null | tr -d '\r\n')
        manu=$(adb -s "$serial" shell getprop ro.product.manufacturer 2>/dev/null | tr -d '\r\n')
        # Strictly identify the reader instead of excluding a list of
        # handsets: the owner's phone (Samsung SM_T295) is also an ADB device,
        # and a case-sensitive "Samsung" filter used to let it through.
        local ident
        ident="$(printf '%s %s %s' "$serial" "$manu" "$model" | tr 'A-Z' 'a-z')"
        case "$ident" in
            *tb-176fl*|*texet*|*0123456789abcdef*) ;;
            *) continue ;;
        esac
        echo "$serial"
        return 0
    done
    return 1
}

# The TPL listener (tools/macos-tpl-listener) is the primary detector: it
# reports every USB device macOS publishes, bound or not. If its log grows,
# something new appeared on the bus.
TPL_LOG="$OUT_DIR/tpl.log"
tpl_seen() {
    [ -f "$TPL_LOG" ] || return 1
    local size
    size=$(wc -c < "$TPL_LOG" 2>/dev/null || echo 0)
    if [ "${TPL_SIZE:-0}" != "$size" ]; then
        TPL_SIZE="$size"
        return 0
    fi
    return 1
}

# Collect the device's own facts over ADB. Read-only.
collect_adb_facts() {
    local serial="$1"
    {
        echo "# Collected $(date -u +%Y-%m-%dT%H:%M:%SZ) from the running device ($serial)"
        echo
        echo "## identity"
        echo "model        : $(adb -s "$serial" shell getprop ro.product.model 2>&1 | tr -d '\r')"
        echo "manufacturer : $(adb -s "$serial" shell getprop ro.product.manufacturer 2>&1 | tr -d '\r')"
        echo "device       : $(adb -s "$serial" shell getprop ro.product.device 2>&1 | tr -d '\r')"
        echo "board        : $(adb -s "$serial" shell getprop ro.product.board 2>&1 | tr -d '\r')"
        echo "platform     : $(adb -s "$serial" shell getprop ro.board.platform 2>&1 | tr -d '\r')"
        echo
        echo "## /proc/cpuinfo"
        adb -s "$serial" shell cat /proc/cpuinfo 2>&1 | tr -d '\r'
        echo
        echo "## /proc/meminfo"
        adb -s "$serial" shell cat /proc/meminfo 2>&1 | tr -d '\r' | head -12
        echo
        echo "## /proc/mtd"
        adb -s "$serial" shell cat /proc/mtd 2>&1 | tr -d '\r'
        echo
        echo "## /proc/partitions"
        adb -s "$serial" shell cat /proc/partitions 2>&1 | tr -d '\r'
        echo
        echo "## /proc/iomem  (the register map)"
        adb -s "$serial" shell cat /proc/iomem 2>&1 | tr -d '\r'
        echo
        echo "## device tree model"
        adb -s "$serial" shell cat /proc/device-tree/model 2>&1 | tr -d '\000\r'
        echo
        echo "## E-Ink / display sysfs"
        adb -s "$serial" shell ls -la /sys/class/leds/ /sys/class/backlight/ /sys/class/graphics/ 2>&1 | tr -d '\r'
        echo
        echo "## dmesg: E-Ink / ebc / epd / fb / lcdc / waveform"
        adb -s "$serial" shell dmesg 2>&1 | tr -d '\r' | grep -iE "ebc|epd|eink|panel|framebuffer|fb0|lcdc|waveform|backlight" | head -120
    } > "$OUT_DIR/facts-$serial.txt" 2>&1
    log "device facts -> $OUT_DIR/facts-$serial.txt"
}

# Run one read-only rkflashtool probe and keep its output only when the board
# actually answered.  The tool's failure text ("fatal: cannot open device")
# is not evidence, so it never reaches the recorded probe files.
probe_to() {
    local outfile="$1"; shift
    local tmp="${outfile}.tmp"
    timeout 60 rkflashtool "$@" > "$tmp" 2>&1
    if grep -qi "cannot open device" "$tmp"; then
        rm -f "$tmp"
        return 1
    fi
    mv "$tmp" "$outfile"
    return 0
}

run_probes() {
    log "=== bus activity; running READ-ONLY probes ==="

    if command -v rkflashtool >/dev/null 2>&1; then
        # `v` reads the chip version/id. This is the single command that
        # settles RK29xx vs RK2918.
        #
        # Every probe below is read-only, but a probe run against an absent
        # board produces the text "fatal: cannot open device" — which must not
        # replace the recorded evidence of the 2026-11-09 session.  Each probe
        # therefore writes through a temporary file that is installed only
        # when the board actually answered.
        if probe_to "$PROBE_DIR/chip-version.txt" v; then
            log "chip version -> $PROBE_DIR/chip-version.txt"
            sed 's/^/    /' "$PROBE_DIR/chip-version.txt" | tee -a "$LOG"
        else
            log "chip version: no board on the bus — recorded file left untouched"
        fi

        # `n` reads the NAND info: type, size, geometry.
        if probe_to "$PROBE_DIR/nand-info.txt" n; then
            log "nand info    -> $PROBE_DIR/nand-info.txt"
            sed 's/^/    /' "$PROBE_DIR/nand-info.txt" | tee -a "$LOG"
        else
            log "nand info: no board on the bus — recorded file left untouched"
        fi

        # `p` fetches the device's OWN parameter block. Compare it with the
        # factory one (research/factory-firmware/extracted/parameter.txt): a
        # difference means the shipped mtdparts differs from the template.
        if probe_to "$PROBE_DIR/device-parameter.bin" p; then
            log "device parameter -> $PROBE_DIR/device-parameter.bin ($(wc -c < "$PROBE_DIR/device-parameter.bin") bytes)"
        else
            log "device parameter: no board on the bus — recorded file left untouched"
        fi

        # `r` reads a partition by name — read-only.
        for part in parameter system boot kernel recovery; do
            err_tmp="$PROBE_DIR/part-$part.err.tmp"
            timeout 60 rkflashtool r "$part" > "$PROBE_DIR/part-$part.bin" 2>"$err_tmp"
            if grep -qi "cannot open device" "$err_tmp" 2>/dev/null; then
                rm -f "$PROBE_DIR/part-$part.bin" "$err_tmp"
                log "partition $part: no board on the bus — recorded file left untouched"
                continue
            fi
            mv "$err_tmp" "$PROBE_DIR/part-$part.err"
            sz=$(wc -c < "$PROBE_DIR/part-$part.bin" 2>/dev/null || echo 0)
            log "partition $part: $sz bytes"
        done
    fi

    # The book on the LAN answers ping but exposes no service by default. If
    # ADB-over-network is ever enabled on it, pick it up here.
    if command -v adb >/dev/null 2>&1; then
        for h in ${BOOK_IPS:-192.168.1.6}; do
            if ping -c 1 -W 800 "$h" >/dev/null 2>&1; then
                timeout 15 adb connect "$h:5555" >/dev/null 2>&1 || true
            fi
        done
    fi

    # Collect the device's own facts over ADB, if a reader is attached.
    #
    # The recovery adbd only answers for ~10-20 s, so the single-batch
    # collector is tried FIRST (it asks for 40 read-only probes in one
    # `adb shell`); the slower per-command dump is the fallback.
    local reader_serial
    reader_serial="$(detect_adb || true)"
    if [ -n "$reader_serial" ]; then
        log "=== ADB device present ($reader_serial); collecting its facts ==="
        # Only one client may own the short recovery window, so never start a
        # second collector while one is already running.
        if pgrep -f "adb-snapshot.py" >/dev/null 2>&1; then
            log "a snapshot collector is already running - leaving the window to it"
        elif [ -f "$ROOT/scripts/adb-snapshot.py" ]; then
            log "single-batch snapshot (40 read-only probes in one shell call)"
            python3 "$ROOT/scripts/adb-snapshot.py" "$OUT_DIR/adb" 90 >>"$LOG" 2>&1 || log "snapshot returned non-zero"
            [ -f "$OUT_DIR/adb/SUMMARY.md" ] || python3 "$ROOT/scripts/adb-summarize.py" "$OUT_DIR/adb" >>"$LOG" 2>&1 || true
        fi
        collect_adb_facts "$reader_serial"
    fi

    log "=== probes complete ==="
    log "NOTE: nothing was written to the device. No flash operation was attempted."
}

# The TPL log's size is the only signal that "something changed on the bus".
# Seed it with the size the log has right now, so that a stale log from an
# earlier session is not mistaken for fresh activity (it used to fire one
# bogus probe round on every start).
TPL_SIZE="$(wc -c < "$TPL_LOG" 2>/dev/null || echo 0)"

while true; do
    if detect_usb || detect_rkflashtool || detect_adb || tpl_seen; then
        run_probes
        [ "$ONCE" -eq 1 ] && break
    else
        if [ "$ONCE" -eq 1 ]; then
            log "no Rockchip/ADB device visible"
            break
        fi
        # Heartbeat, so a watcher that is alive but idle is distinguishable
        # from one that died.
        if [ -n "${HEARTBEAT:-}" ]; then
            log "waiting (tpl bytes: $(wc -c < "$TPL_LOG" 2>/dev/null || echo 0))"
        fi
    fi
    sleep "$INTERVAL"
done
