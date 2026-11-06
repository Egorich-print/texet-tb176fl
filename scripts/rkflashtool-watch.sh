#!/usr/bin/env bash
# Wait for the teXet to enter Rockchip MASKROM/LOADER mode over USB, then run
# READ-ONLY vendor commands against it.
#
# Read-only by construction. The destructive set of rkflashtool
# (w,j,P,e,M,B,b) is never invoked — see the canonical table in
# docs/flashing/FLASHING-ROUTES.md; this script contains no such command.
#
#   v  read chip version
#   n  read NAND flash info
#   p  fetch the device's own parameter block
#   r <part>  read one partition
set -u

OUT="${1:-/Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl/research/device/rkflashtool}"
DEADLINE=$(( $(date +%s) + ${2:-1800} ))
mkdir -p "$OUT"

log() { printf '%s  %s\n' "$(date '+%H:%M:%S')" "$*" | tee -a "$OUT/watch.log"; }

log "waiting for a Rockchip device (MASKROM/LOADER) for ${2:-1800}s ..."
while [ "$(date +%s)" -lt "$DEADLINE" ]; do
  out="$(timeout 20 rkflashtool v 2>&1)"
  if ! printf '%s' "$out" | grep -q "cannot open device"; then
    log "DEVICE FOUND — chip version:"
    printf '%s\n' "$out" | tee -a "$OUT/chip-version.txt"
    log "NAND info:"
    timeout 60 rkflashtool n 2>&1 | tee -a "$OUT/nand-info.txt"
    log "device parameter block:"
    timeout 60 rkflashtool p > "$OUT/parameter-block.bin" 2>"$OUT/parameter-block.err"
    ls -la "$OUT/parameter-block.bin" | tee -a "$OUT/watch.log"
    log "small partition reads:"
    for part in parameter misc uboot loader; do
      timeout 120 rkflashtool r "$part" > "$OUT/part-$part.bin" 2>"$OUT/part-$part.err" \
        && log "  $part: $(wc -c < "$OUT/part-$part.bin") bytes" \
        || log "  $part: FAILED ($(tail -1 "$OUT/part-$part.err"))"
    done
    log "done — read-only pass complete"
    exit 0
  fi
  sleep 4
done
log "timeout: no Rockchip device appeared"
exit 1
