#!/usr/bin/env bash
#
# The first half of a board visit: a fresh, complete, hashed backup.
#
# Why this exists
# ---------------
#
# Twice on 2026-12-04 the manual sequence went wrong in the same place — the
# backup. Once a read was cut short and left 8 419 961 bytes of a
# 16 777 216-byte partition, and the file looked like a backup because it was
# named like one; once an old directory was reused without anybody noticing
# which image it belonged to. A backup that is not the whole partition is not
# a rollback, and the preflight only asks whether *some* .bin covers the
# write — it cannot tell a short read from a partition that is genuinely
# smaller.
#
# So the read, its expected size and its hash are one command, and a short
# read is refused here rather than discovered later.
#
# What it runs
# ------------
#
#   rkflashtool v          the loader's own version line, into version.log
#   rkflashtool r boot     the whole boot partition, into boot-part.bin
#
# Both are read-only. **The write is not here**: AGENTS.md rule 19.1 keeps the
# destructive verb out of every script in this tree — the write stays a
# deliberate command, spelled out in docs/flashing/RECOVERY-PLAN.md.
#
# Usage
# -----
#
#   scripts/board-pre-write-backup.sh --out ~/backups/2026-12-05-board31/backup
#   scripts/board-pre-write-backup.sh --out /tmp/x --dry-run
#
# Exit codes: 0 = a complete backup with its hash; 1 = the read failed, was
# short, or the directory already holds a backup and --force was not given;
# 2 = usage.

set -uo pipefail

OUT=""
DRY=0
FORCE=0

# The boot partition's extent, as the loader's own parameter block gives it:
# 0x8000 sectors of 512 bytes, i.e. 16 MiB (E-008b; the same extent the
# preflight derives from the image it is about to write).
BOOT_PARTITION_SECTORS=32768
SECTOR_BYTES=512

usage() {
    echo "usage: board-pre-write-backup.sh --out DIR [--dry-run] [--force]" >&2
    echo "  reads the whole boot partition (16 MiB), refuses a short read," >&2
    echo "  and writes DIR/{boot-part.bin,read.log,version.log,BACKUP.txt}" >&2
    exit 2
}

while [ $# -gt 0 ]; do
    case "$1" in
        --out) OUT="$2"; shift 2 ;;
        --dry-run) DRY=1; shift ;;
        --force) FORCE=1; shift ;;
        *) echo "board-pre-write-backup: unknown argument '$1'" >&2; usage ;;
    esac
done

[ -n "$OUT" ] || usage

EXPECTED=$((BOOT_PARTITION_SECTORS * SECTOR_BYTES))

if [ "$DRY" = 1 ]; then
    echo "board-pre-write-backup (dry run):"
    echo "  mkdir -p $OUT"
    echo "  rkflashtool v > $OUT/version.log"
    echo "  rkflashtool r boot > $OUT/boot-part.bin 2> $OUT/read.log"
    echo "  # refuses a short read: $EXPECTED bytes expected"
    echo "  shasum -a 256 $OUT/boot-part.bin"
    exit 0
fi

mkdir -p "$OUT" || exit 1

if [ -e "$OUT/boot-part.bin" ] && [ "$FORCE" -ne 1 ]; then
    echo "board-pre-write-backup: $OUT/boot-part.bin already exists — a backup is not overwritten without --force" >&2
    exit 1
fi

if ! rkflashtool v > "$OUT/version.log" 2>&1; then
    echo "board-pre-write-backup: the loader did not answer — is the book in Rockchip loader?" >&2
    cat "$OUT/version.log" >&2
    exit 1
fi

if ! rkflashtool r boot > "$OUT/boot-part.bin" 2> "$OUT/read.log"; then
    echo "board-pre-write-backup: the read failed" >&2
    tail -3 "$OUT/read.log" >&2
    exit 1
fi

SIZE=$(stat -f %z "$OUT/boot-part.bin" 2>/dev/null || stat -c %s "$OUT/boot-part.bin" 2>/dev/null || echo 0)
if [ "$SIZE" -ne "$EXPECTED" ]; then
    echo "board-pre-write-backup: REFUSED — $SIZE bytes, and the boot partition is $EXPECTED." >&2
    echo "  a short read is not a rollback; re-run with --force once the loader is answering." >&2
    exit 1
fi

HASH=$(shasum -a 256 "$OUT/boot-part.bin" | awk '{print $1}')
{
    echo "Boot partition backup"
    echo "Date: $(date '+%Y-%m-%d %H:%M:%S %z')"
    echo "Bytes: $SIZE"
    echo "SHA-256: $HASH"
    echo "Loader: $(tail -2 "$OUT/version.log" | tr '\n' ' ')"
} > "$OUT/BACKUP.txt"

echo "board-pre-write-backup: OK"
echo "  file   $OUT/boot-part.bin"
echo "  bytes  $SIZE"
echo "  sha256 $HASH"
echo "  next: python3 scripts/board-write-preflight.py --image <image> --backup $OUT --expect-sha256 <sha>"
exit 0
