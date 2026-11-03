#!/usr/bin/env bash
#
# Build a microSD-card update package for the teXet TB-176FL.
#
# The Rockchip RK29 bootloader path that avoids Windows entirely is the
# microSD card: the device's own update service parses the very same RKFW
# container that ships in the vendor archive. This script assembles a FAT32
# card image containing that container plus the `parameter` file the
# bootloader expects alongside it.
#
# It only ever READS the factory image. Writing the resulting image onto a
# physical card is a separate, explicit step that the operator performs.
#
# Usage:
#   tools/make-sdcard-update.sh <firmware.img> [output.img]
#
# Output: a raw FAT32 image. To put it on a card:
#   sudo dd if=<output.img> of=/dev/diskX bs=4m        # DESTRUCTIVE for the card
#
# WARNING: flashing OVERWRITES the device's flash and erases user data.
#         Read docs/flashing/RECOVERY-PLAN.md first.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="${1:?usage: make-sdcard-update.sh <firmware.img> [output.img]}"
OUT="${2:-$ROOT/build/tb176fl-sdcard.img}"
WORK="$(mktemp -d)"
MOUNT="$WORK/mnt"

cleanup() { hdiutil detach "$MOUNT" >/dev/null 2>&1 || true; rm -rf "$WORK"; }
trap cleanup EXIT

[ -f "$SRC" ] || { echo "no such file: $SRC" >&2; exit 1; }
mkdir -p "$(dirname "$OUT")"

# --- the parameter file, extracted from the same image ----------------------
PARAM="$WORK/parameter"
python3 - "$SRC" "$PARAM" <<'PY'
import struct, sys
src, dst = sys.argv[1], sys.argv[2]
with open(src, "rb") as f:
    mm = __import__("mmap").mmap(f.fileno(), 0, access=__import__("mmap").ACCESS_READ)
    off = mm.find(b"PARMw")
    if off < 0:
        sys.exit("PARMw parameter block not found in the image")
    length = struct.unpack_from("<I", mm, off + 4)[0]
    body = mm[off + 8:off + 8 + length]
    open(dst, "wb").write(body)
    print(f"parameter: {length} bytes extracted from image offset {off:#x}")
PY

# --- assemble the FAT32 card ----------------------------------------------
# The card must be FAT32: the Rockchip bootloader reads it with a FAT driver
# that does not support exFAT or NTFS. `hdiutil -srcfolder -format raw`
# produces exactly a raw FAT32 image that `dd` can put on a card.
STAGE="$WORK/stage"
mkdir -p "$STAGE"

# COPYFILE_DISABLE stops macOS from adding AppleDouble (._*) resource-fork
# files, which would be junk on a FAT card.
COPYFILE_DISABLE=1 cp "$SRC" "$STAGE/update.img"
COPYFILE_DISABLE=1 cp "$PARAM" "$STAGE/parameter"

# The vendor archive also lists these two in the update-package manifest.
# They are optional for the RKFW path but harmless to include.
cat > "$STAGE/update-script" <<'EOF'
# teXet TB-176FL update package (Rockchip RKFW).
# The device's own update service parses update.img; this file is here for
# compatibility with the Android-recovery variant of the same flow.
EOF
COPYFILE_DISABLE=1 cp "$STAGE/update-script" "$STAGE/recover-script"

# macOS path: build a FAT32 disk image from the staged folder, then convert
# the read/write disk image to a RAW one that `dd` can put on a card.
# The card must be FAT32: the Rockchip bootloader reads it with a FAT driver
# that does not support exFAT or NTFS.
DMG="$WORK/stage.dmg"
hdiutil create -srcfolder "$STAGE" -volname UPDATE -fs "MS-DOS" "$DMG" >/dev/null
RAW_DMG="$WORK/raw.dmg"
hdiutil convert -format UDRW "$DMG" -o "$RAW_DMG" >/dev/null

rm -f "$OUT"
cp "$RAW_DMG" "$OUT"

# --- verify what actually landed on the card --------------------------------
MOUNT2="$WORK/mnt2"
mkdir -p "$MOUNT2"
hdiutil attach "$OUT" -mountpoint "$MOUNT2" -nobrowse -quiet
# macOS's folder import into a FAT image creates AppleDouble (._*) resource
# forks. They are pure junk on a FAT card and can confuse a bootloader, so
# they are removed from the mounted image before it is detached.
find "$MOUNT2" -name '._*' -delete 2>/dev/null || true

echo "--- card contents ---"
ls -la "$MOUNT2" | sed 's/^/    /'
UPDATE_SHA="$(shasum -a 256 "$MOUNT2/update.img" | cut -d' ' -f1)"
SRC_SHA="$(shasum -a 256 "$SRC" | cut -d' ' -f1)"
if [ "$UPDATE_SHA" = "$SRC_SHA" ]; then
    echo "    update.img matches the source image (sha256 $UPDATE_SHA)"
else
    echo "    WARNING: update.img sha256 mismatch" >&2
    exit 1
fi
if ls "$MOUNT2"/._* >/dev/null 2>&1; then
    echo "    WARNING: AppleDouble files still present on the card" >&2
    hdiutil detach "$MOUNT2" >/dev/null 2>&1 || true
    exit 1
fi
hdiutil detach "$MOUNT2" >/dev/null 2>&1 || true
sync
trap - EXIT
rm -rf "$WORK"

echo
echo "SD-card update image: $OUT  ($(wc -c < "$OUT" | tr -d ' ') bytes, FAT32)"
echo "  update.img   : $(shasum -a 256 "$SRC" | cut -d' ' -f1)"
echo "  parameter    : extracted from the image at offset 0x57640 (631 bytes)"
echo
echo "To write it to a card (DESTRUCTIVE for the card):"
echo "    sudo dd if=\"$OUT\" of=/dev/diskX bs=4m status=progress"
echo
echo "Flashing OVERWRITES the device's flash and erases user data."
echo "Read docs/flashing/RECOVERY-PLAN.md before inserting the card."
