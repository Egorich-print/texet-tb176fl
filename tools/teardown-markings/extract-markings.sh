#!/usr/bin/env bash
# Re-derive the chip markings from the stored teardown photos.
#
# The photos are the primary evidence; this script only reproduces the crops that
# were used to read the markings (rotation + local contrast stretch). Every
# marking transcribed in research/device/TEARDOWN-EVIDENCE.md can be checked
# with it.
#
# Requires: ImageMagick 7 (`magick`). Run from anywhere:
#     tools/teardown-markings/extract-markings.sh [output-dir]
#
# Output: <output-dir>/*.png  (default: research/device/teardown/markings)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
src="$repo/research/device/teardown"
out="${1:-$src/markings}"

command -v magick >/dev/null 2>&1 || { echo "magick (ImageMagick 7) is required" >&2; exit 1; }
mkdir -p "$out"

# name | crop geometry (WxH+X+Y) | rotation | scale %
crop() {
  local file="$1" name="$2" geom="$3" rot="$4" scale="$5"
  magick "$src/$file" -crop "$geom" +repage -colorspace Gray -rotate "$rot" \
        -resize "${scale}%" -contrast-stretch 1%x1% -unsharp 0x2+2.5+0 -quality 92 "$out/$name.jpg"
  echo "  $name.jpg"
}

echo "writing markings to $out"
# photo1 — SoC top mark, NAND top mark, the square BGA next to the SoC
crop photo1-soc-nand.jpg soc-marking   340x260+470+370   0   400
crop photo1-soc-nand.jpg nand-full     70x190+30+260    90  900
crop photo1-soc-nand.jpg nand-head     70x90+32+262     90  1400
crop photo1-soc-nand.jpg dram-marking  340x120+630+840  180 600
# photo2 — the whole board (stored landscape, displayed portrait)
magick "$src/photo2-board-full.jpg" -rotate -90 "$out/board-portrait.jpg"
echo "  board-portrait.jpg"
crop photo2-board-full.jpg board-silkscreen 145x170+255+590 90 700
crop photo2-board-full.jpg board-rf-module   150x185+195+400 0  600
crop photo2-board-full.jpg board-touch-fpc   270x170+270+130 0  500
# photo3 — the Wi-Fi daughterboard
crop photo3-wifi-module.jpg wifi-rtl8188eus 270x270+520+660 0  400
crop photo3-wifi-module.jpg wifi-ant-earf   430x200+690+1080 0 400
echo "done"
