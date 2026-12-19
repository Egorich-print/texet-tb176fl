#!/usr/bin/env bash
#
# Build the image the TB-176FL's loader can boot.
#
# # Why this script exists
#
# The kernel's own `firmware/kernel/.cargo/config.toml` links it with
# `linker/qemu.ld` — the **QEMU model's** linker script, whose ORIGIN is
# 0. That is right for the model and wrong for the board, and nothing about
# it fails loudly: a board build without the `board.ld` override produces a
# perfectly well-formed ELF in which **every absolute address is 16 MiB too
# low**. The stack pointer becomes 0x0105d480 instead of 0x614681c0, the
# first store of the return address lands outside DRAM, and the CPU stalls on
# the bus with no exception and no output at all.
#
# That is exactly what the fourth write did: the loader verified the image's
# SHA-1, jumped to 0x60408000, and the board said nothing, forever
# (`E-266`, `research/boot/BOARD-LINK-BASE.md`).
#
# So the board image is built **here**, and only here:
#
#   * the link base is the board's, always;
#   * `scripts/ram-boot-image.py --board` refuses an image whose layout is
#     not the board's — the vector table at the handover address, the stack
#     and the 16 MiB heap inside the board's System RAM, and the literal the
#     CPU actually loads into SP;
#   * `scripts/make-boot-image.py --verify` applies the **loader's own**
#     rules to the container that wraps the kernel.
#
# Usage:
#   scripts/build-board-image.sh              # the probe image (default)
#   OUT_DIR=~/somewhere scripts/build-board-image.sh
#
# This script never talks to the device. Writing the image is a separate,
# owner-approved step (`docs/flashing/RECOVERY-PLAN.md`).
#
# # The three variants
#
# `BOARD_VARIANT` picks what the image does with the panel:
#
#   BOARD_VARIANT=probe  (the **default**) — the **fifth** image: the VCOM
#       probe *replaces* the panel drive. The rail comes up, the VCOM code is
#       programmed, the chip is read back, the rail is held up for a
#       measurement and taken down again — and the **panel is never
#       touched**. The voltage is the project's own **unconfirmed** default
#       (4700 mV), because the probe's whole job is to *measure* the
#       voltage.
#
#   BOARD_VARIANT=panel — the **sixth** image: the panel is driven for real.
#       It may only be built with a **measured** voltage. The build is
#       refused here without `TEXET_VCOM_MV` and `TEXET_VCOM_MEASURED`,
#       and the **kernel** refuses the same build — a panel-driving image
#       cannot be built with an unconfirmed voltage at all
#       (`firmware/kernel/src/vcom_hw.rs`).
#
#   BOARD_VARIANT=scan  — the **scan** image: the probe image **plus** the
#       **I²C bus scan** (`firmware/kernel/src/i2c_scan.rs`). The scan asks
#       each of the four I²C controllers the question the single probe could
#       not separate: does the controller complete an **address phase** at
#       all, and does the **chip** answer it (`E-309`). The glass is still
#       **not** excited — the scan image carries the probe, and the probe
#       replaces the panel drive — and the scan writes **no register** of any
#       chip: its probe is the address phase and a STOP, nothing else.
#
#       ⚠ The scan's last step gives the TPS65185 the factory's own **power
#       edge**, and that **clears the chip's registers** — so the voltage
#       the factory programmed must be read **before** this image runs.
#
# The voltage is a **build-time** input: the kernel reads it from the
# environment while it is compiled (`option_env!`), so the measurement the
# owner took is a constant in the image and there is nothing to configure on
# the device.
#
#   TEXET_VCOM_MV=1500 TEXET_VCOM_MEASURED=2026-11-10 \
#     BOARD_VARIANT=panel scripts/build-board-image.sh
#
# # The image's SHA-256 depends on **where the repository sits**
#
# The kernel is its own cargo workspace, and its path dependencies
# (`../crates/…`) live **outside** that workspace's root, so rustc records
# their **absolute** source paths in the panic-location strings — and those
# strings are in the release ELF, and the ELF is in the image. The same
# commit therefore hashes **differently** in two checkouts:
#
#   /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl  →  b632d4a8…837c3
#   /tmp/any-other-path                                      →  32f3e7d4…7710c
#
# Both are correct images; they are simply different bytes. So an approved
# image is bound to the path it was built at: **write the archived file, do
# not rebuild it somewhere else** (`E-271`).
#
# # The image's SHA-256 depends on **which commit** it was built from
#
# The same is true of the commit: the kernel links the host crates, and any
# change in them changes the release ELF and the image. A rebuild from a
# newer commit therefore hashes **differently** — and that is not a defect:
# the prepared image in the manifest is an artefact of **its** commit (the
# stamp says which), and it is the file the owner approved.
#
# ⇒ **write the archived file.** Do not rebuild an approved image "to be
# sure" — the rebuild is a *different* image and needs its own approval. If
# the code changed, build a **new** image (a new id, a new stamp, a new
# entry in the manifest) and say so.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# --- the variant -----------------------------------------------------------
#
# The refusal happens **here**, before anything is built: a build that is
# going to be refused must not build half an image first.

# The features that make the image a **board** image: the real panel
# registers, the board's console, the ATAG block the loader hands over and
# the EBC window the waveform lives in.
BASE_FEATURES="rk2918,ebc-window,atag-block,panel-hw"

BOARD_VARIANT="${BOARD_VARIANT:-probe}"
case "$BOARD_VARIANT" in
    probe)
        # The VCOM probe: it replaces the panel drive, so the glass is not
        # excited and the rail can be measured.
        FEATURES="$BASE_FEATURES,vcom-probe"
        VARIANT_REASON="the VCOM probe replaces the panel drive — the rail is measured and the glass is NOT touched"
        ;;
    panel)
        # The panel drive: the glass is excited, so the voltage must be a
        # measured one.
        FEATURES="$BASE_FEATURES"
        VARIANT_REASON="the panel is driven for real — the glass is excited"
        ;;
    scan)
        # The **I²C bus scan**: the probe image plus the scan. The glass is
        # still not excited (the probe replaces the panel drive), and the
        # scan itself writes no register of any chip.
        FEATURES="$BASE_FEATURES,vcom-probe,i2c-scan"
        VARIANT_REASON="the I²C bus scan runs after the probe — four controllers, one question each"
        ;;
    ui)
        FEATURES="$BASE_FEATURES,ui-frame"
        VARIANT_REASON="the Home frame is driven and held for the photograph — the calibration is skipped"
        ;;
    *)
        echo "build-board-image: unknown BOARD_VARIANT '${BOARD_VARIANT}' — it is 'probe', 'panel', 'scan' or 'ui'" >&2
        exit 2
        ;;
esac

# Extra features requested by the environment (e.g. `EXTRA_FEATURES=ui-autoadvance`
# for the transition tour). Only features that cannot touch the voltage or
# variant refusals are accepted; anything else is refused, so EXTRA_FEATURES
# cannot bypass the guards above.
if [ -n "${EXTRA_FEATURES:-}" ]; then
    OLD_IFS="$IFS"; IFS=','
    for f in $EXTRA_FEATURES; do
        case "$f" in
            ui-autoadvance) FEATURES="$FEATURES,$f" ;;
            *) echo "build-board-image: EXTRA_FEATURES '$f' is not an accepted tour feature (only 'ui-autoadvance')" >&2; exit 2 ;;
        esac
    done
    IFS="$OLD_IFS"
    VARIANT_REASON="$VARIANT_REASON + extra: ${EXTRA_FEATURES}"
fi

DRIVES_PANEL=no
case "$BOARD_VARIANT" in
    panel|ui) DRIVES_PANEL=yes ;;
esac

# --- the voltage -----------------------------------------------------------
#
# The millivolts the kernel programs, and the measurement they came from.
VCOM_MV="${TEXET_VCOM_MV:-}"
VCOM_MEASURED="${TEXET_VCOM_MEASURED:-}"
VCOM_SOURCE="${TEXET_VCOM_SOURCE:-}"

# A malformed opt-in must not silently select the programming path.
if [ "${TEXET_PANEL_PAIR+x}" = x ] &&
   { [ "$TEXET_PANEL_PAIR" != 1 ] || [ "${TEXET_VCOM_HELD:-}" != 1 ]; }; then
    echo "build-board-image: panel pair requires TEXET_PANEL_PAIR=1 and explicit TEXET_VCOM_HELD=1" >&2
    exit 2
fi
if [ "${TEXET_VCOM_HELD+x}" = x ]; then
    if [ "$TEXET_VCOM_HELD" != 1 ] || [ "$BOARD_VARIANT" != ui ] ||
       [ "$VCOM_MV" != 1730 ] || [ -z "$VCOM_SOURCE" ] ||
       [ "${TEXET_REPEAT-1}" != 1 ] || [ "${TEXET_VCOM_SWEEP+x}" = x ] ||
       [ "${TEXET_EXPERIMENTS-1}" != 1 ] || [ "${TEXET_DIAG_PATTERN+x}" = x ]; then
        echo "build-board-image: held VCOM requires TEXET_VCOM_HELD=1, ui, 1730 mV with dated TEXET_VCOM_SOURCE, one Home pass, no diagnostic pattern and no sweep" >&2
        exit 2
    fi
    if [ "${TEXET_PANEL_PAIR:-}" = 1 ]; then
        FEATURES="$FEATURES,panel-pair"
        VARIANT_REASON="one reset → pair-a → pair-b; check held VCOM code 173 without programming"
        export TEXET_PHOTO_PAUSE_MS=10000
    else
        FEATURES="$FEATURES,vcom-held"
        VARIANT_REASON="one reset and Home; check held VCOM code 173 without programming"
    fi
fi

# A voltage and its **provenance** always come together: one without the
# other says nothing, and the kernel refuses the build (`vcom_hw.rs`).
#
# There are **two** kinds of provenance, and they are not the same thing:
#
#   * `TEXET_VCOM_MEASURED` — a **meter reading of the rail**;
#   * `TEXET_VCOM_SOURCE` — the number came from somewhere else, and the
#     note says where. The factory's **own held register** is one of those:
#     on 2026-11-30 the chip's VCOM1 read 0xAD through the factory's working
#     I2C stack (code 173 → 1730 mV), the voltage the factory itself puts
#     on this panel. It is **not** a measurement of the rail — the note says
#     so, and the stamp says so.
#
# A number has **one** provenance: both set is refused, because calling a
# register read "measured" would be a lie the console would repeat.
if [ -n "$VCOM_MV" ] && [ -z "$VCOM_MEASURED" ] && [ -z "$VCOM_SOURCE" ]; then
    echo "build-board-image: TEXET_VCOM_MV is set but neither TEXET_VCOM_MEASURED nor TEXET_VCOM_SOURCE is: a voltage without its provenance is not a number anyone can trace" >&2
    exit 2
fi
if [ -z "$VCOM_MV" ] && { [ -n "$VCOM_MEASURED" ] || [ -n "$VCOM_SOURCE" ]; }; then
    echo "build-board-image: a VCOM provenance is set but TEXET_VCOM_MV is not: a measurement without a voltage says nothing" >&2
    exit 2
fi
if [ -n "$VCOM_MEASURED" ] && [ -n "$VCOM_SOURCE" ]; then
    echo "build-board-image: TEXET_VCOM_MEASURED and TEXET_VCOM_SOURCE are both set: a voltage has one provenance" >&2
    exit 2
fi

# A measurement must **say when it was taken**.
#
# The voltage is the one number that can hurt the glass, and its provenance
# is the only thing that says *whose* measurement it is and *when*. A string
# that says "measured" — or "rehearsal", or "test" — names no session and no
# day, so it cannot be traced back to the meter reading it claims to be. The
# provenance therefore has to **begin with the date** (YYYY-MM-DD), and the
# note follows it. `scripts/vcom-from-meter.py` writes exactly that, and
# `scripts/check-prepared-images.py` refuses a panel image whose measurement
# does not (`E-335`).
if [ -n "$VCOM_MEASURED" ]; then
    case "$VCOM_MEASURED" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]*) ;;
        *)
            echo "build-board-image: TEXET_VCOM_MEASURED must begin with the date of the measurement (YYYY-MM-DD), and the note may follow: '${VCOM_MEASURED}'" >&2
            echo "  a measurement that does not say when it was taken cannot be traced back to a session — and this is the one number that can hurt the glass." >&2
            exit 2
            ;;
    esac
fi

# A **source** must say when it was read, for the same reason: the number is
# the one that can hurt the glass, and the date is what makes it traceable
# back to the session that produced it.
if [ -n "$VCOM_SOURCE" ]; then
    case "$VCOM_SOURCE" in
        [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]*) ;;
        *)
            echo "build-board-image: TEXET_VCOM_SOURCE must begin with the date the number was read (YYYY-MM-DD), and the note may follow: '${VCOM_SOURCE}'" >&2
            echo "  a number without a session cannot be traced back to the reading it claims to be — and this is the one number that can hurt the glass." >&2
            exit 2
            ;;
    esac
fi

if [ "$DRIVES_PANEL" = "yes" ] && [ -z "$VCOM_MV" ]; then
    cat >&2 <<'EOF'
build-board-image: BOARD_VARIANT=panel needs a VCOM voltage that can be **traced**.

  TEXET_VCOM_MV        the voltage in millivolts — a whole number of the
                       chip's 10 mV steps, inside its range (10 … 5110 mV)
                       AND inside the **panel's** own range (300 … 2500 mV:
                       E Ink's ED060 datasheet states VCOM as −2.5 … −0.3 V)
  TEXET_VCOM_MEASURED  the **meter reading** it came from — a date, a note
  TEXET_VCOM_SOURCE    or, instead of a measurement, **where the number came
                       from** — a date, a note (e.g. the factory's own held
                       register, read on this board). Exactly one of the two.

  For example:

    TEXET_VCOM_MV=1500 TEXET_VCOM_MEASURED=2026-11-10 \
      BOARD_VARIANT=panel scripts/build-board-image.sh

The probe image (BOARD_VARIANT=probe, the default) needs neither: measuring
the voltage is its whole job.
EOF
    exit 2
fi

# The chip's code is the voltage in units of 10 mV, so the value must be a
# whole number of those steps, and inside the part's range. The kernel
# refuses the build if one of these is broken (`vcom_hw.rs`); this is the
# early, readable refusal.
check_vcom_mv() {
    local millivolts="$1"
    case "$millivolts" in
        ''|*[!0-9]*)
            echo "build-board-image: TEXET_VCOM_MV must be a whole number of millivolts (digits only): '${millivolts}'" >&2
            return 1
            ;;
    esac
    if [ "${#millivolts}" -gt 6 ]; then
        echo "build-board-image: TEXET_VCOM_MV is outside the TPS65185's VCOM range (10 … 5110 mV): '${millivolts}'" >&2
        return 1
    fi
    local value=$((10#$millivolts))
    if [ "$value" -eq 0 ]; then
        echo "build-board-image: TEXET_VCOM_MV is zero: the TPS65185's VCOM amplifier spans 10 … 5110 mV" >&2
        return 1
    fi
    if [ $((value % 10)) -ne 0 ]; then
        echo "build-board-image: TEXET_VCOM_MV must be a whole number of 10 mV steps — the chip's code is the voltage in units of 10 mV: '${millivolts}'" >&2
        return 1
    fi
    if [ "$value" -lt 10 ] || [ "$value" -gt 5110 ]; then
        echo "build-board-image: TEXET_VCOM_MV is outside the TPS65185's VCOM range (10 … 5110 mV): '${millivolts}'" >&2
        return 1
    fi
    return 0
}

VCOM_VALUE=""
if [ -n "$VCOM_MV" ]; then
    check_vcom_mv "$VCOM_MV" || exit 2
    VCOM_VALUE=$((10#$VCOM_MV))
fi

# The **panel's** own range — a different question from the chip's.
#
# The chip's amplifier spans 10 … 5110 mV, but the **glass** takes far less:
# E Ink's ED060 datasheet states the common voltage (and the border supply) as
# −2.5 … −0.3 V, i.e. **300 … 2500 mV in magnitude**. A panel-driving image
# puts this number on the glass, so "the chip can hold it" is not enough — it
# must be a voltage the panel can take. The kernel refuses the same build
# (`vcom_hw.rs`); this is the early, readable refusal.
PANEL_VCOM_MV_MIN=300
PANEL_VCOM_MV_MAX=2500
if [ "$DRIVES_PANEL" = "yes" ] && [ -n "$VCOM_VALUE" ]; then
    if [ "$VCOM_VALUE" -lt "$PANEL_VCOM_MV_MIN" ] || [ "$VCOM_VALUE" -gt "$PANEL_VCOM_MV_MAX" ]; then
        echo "build-board-image: the panel's own range is ${PANEL_VCOM_MV_MIN} … ${PANEL_VCOM_MV_MAX} mV (E Ink's ED060 datasheet: VCOM −2.5 … −0.3 V) and this build carries ${VCOM_VALUE} mV — the chip could hold it, the glass could not" >&2
        exit 2
    fi
fi

# The kernel's own default — read out of its source, so the log cannot
# name a voltage the kernel does not program.
DEFAULT_MV="$(sed -n 's/^pub const VCOM_MV_DEFAULT: u16 = \([0-9][0-9]*\);/\1/p' \
    "$ROOT/firmware/kernel/src/vcom_hw.rs")"
if [ -z "$DEFAULT_MV" ]; then
    echo "build-board-image: cannot read VCOM_MV_DEFAULT out of the kernel's source" >&2
    exit 1
fi

# The kernel sees the measurement: the environment is what it reads while it
# is compiled. An **empty** variable is not the same thing as an absent one,
# so a build without a measurement must see no variable at all.
if [ -n "$VCOM_MV" ]; then
    export TEXET_VCOM_MV="$VCOM_MV"
    # Only the provenance that is actually there is exported: an exported
    # **empty** variable is a set variable, and the kernel reads it as one
    # (`option_env!` cannot tell an empty string from a value).
    if [ -n "$VCOM_MEASURED" ]; then
        export TEXET_VCOM_MEASURED="$VCOM_MEASURED"
    else
        unset TEXET_VCOM_MEASURED
    fi
    if [ -n "$VCOM_SOURCE" ]; then
        export TEXET_VCOM_SOURCE="$VCOM_SOURCE"
    else
        unset TEXET_VCOM_SOURCE
    fi
else
    unset TEXET_VCOM_MV TEXET_VCOM_MEASURED TEXET_VCOM_SOURCE
fi

cd "$ROOT/firmware/kernel"

OUT_DIR="${OUT_DIR:-/tmp/ram-boot}"
mkdir -p "$OUT_DIR"

# The board's ELF gets its **own target directory**. It must: the QEMU smoke
# test builds the *same* target in release with `linker/qemu.ld`, and the two
# artifacts used to fight over one path — the smoke test's build replaced the
# board's ELF, the gate's linker check then found a QEMU-linked ELF where it
# expected the board's, and it reported a SKIP instead of a failure. That is
# how a board image linked for the QEMU model reached the device with a green
# gate (`E-266`).
BOARD_TARGET_DIR="$ROOT/firmware/kernel/target/board"
mkdir -p "$BOARD_TARGET_DIR"

# The link base. `RUSTFLAGS` **replaces** the `rustflags` in
# `.cargo/config.toml` — it does not add to them — so the board's linker
# script and the map file are both named here.
export RUSTFLAGS="-C link-arg=-Tlinker/board.ld -C link-arg=-Map=$BOARD_TARGET_DIR/tb176fl-kernel.map"
export CARGO_TARGET_DIR="$BOARD_TARGET_DIR"

echo "==> board image: variant ${BOARD_VARIANT} — ${VARIANT_REASON}"
echo "==> board image: features ${FEATURES}"
if [ -n "$VCOM_VALUE" ]; then
    if [ -n "$VCOM_SOURCE" ]; then
        echo "==> board image: VCOM ${VCOM_VALUE} mV (code $((VCOM_VALUE / 10))), FROM ${VCOM_SOURCE} — not a measurement of the rail"
    else
        echo "==> board image: VCOM ${VCOM_VALUE} mV (code $((VCOM_VALUE / 10))), measured ${VCOM_MEASURED}"
    fi
else
    echo "==> board image: VCOM ${DEFAULT_MV} mV (code $((DEFAULT_MV / 10))), UNCONFIRMED — the project's own default, not a factory value"
fi

echo "==> board image: building the kernel (release)"
cargo build --release --target armv7a-none-eabihf --features "$FEATURES"

ELF="$BOARD_TARGET_DIR/armv7a-none-eabihf/release/tb176fl-kernel"
if [ ! -f "$ELF" ]; then
    echo "build-board-image: no ELF at ${ELF}" >&2
    exit 1
fi

echo "==> board image: the flat kernel (with the board's layout check)"
python3 "$ROOT/scripts/ram-boot-image.py" "$ELF" --board \
    --out "$OUT_DIR/tb176fl-kernel.bin"

echo "==> board image: the loader's container"
python3 "$ROOT/scripts/make-boot-image.py" \
    --kernel "$OUT_DIR/tb176fl-kernel.bin" \
    --out "$OUT_DIR/our-boot.bin"

echo "==> board image: the loader's own rules"
python3 "$ROOT/scripts/make-boot-image.py" --verify "$OUT_DIR/our-boot.bin"

SECTORS=$(( ( $(wc -c < "$OUT_DIR/our-boot.bin") + 511 ) / 512 ))

# --- the stamp ---------------------------------------------------------------
#
# The file alone does not say what it is: the probe image and the panel image
# differ by one compile-time constant, and the hash cannot tell them apart
# (it changes with the build path). So the build leaves a stamp next to the
# image — the variant, the VCOM and whether that voltage was **measured**,
# the source it was built from, and the hashes of the files it describes.
# `scripts/board-image-stamp.py verify` re-checks it before any write.
STAMP_ARGS=(
    --variant "$BOARD_VARIANT"
    --features "$FEATURES"
    --file our-boot.bin
    --file tb176fl-kernel.bin
)
if [ -n "$VCOM_VALUE" ]; then
    STAMP_ARGS+=(--vcom-mv "$VCOM_VALUE" --vcom-measured "$VCOM_MEASURED" --vcom-source "$VCOM_SOURCE")
else
    # A **probe** image has no measured voltage — that is the whole point of
    # it — but it still **programs** one: the kernel's own default, which the
    # stamp names so that the console can say what the image puts on the
    # rail before it goes on the device. No `--vcom-measured`: this voltage
    # is the project's own, not a measurement.
    STAMP_ARGS+=(--vcom-mv "$DEFAULT_MV")
fi
python3 "$ROOT/scripts/board-image-stamp.py" write "$OUT_DIR" "${STAMP_ARGS[@]}"

echo
echo "image:   $OUT_DIR/our-boot.bin"
echo "stamp:   $OUT_DIR/board-image.stamp.json"
echo "kernel:  $OUT_DIR/tb176fl-kernel.bin"
echo "sectors: ${SECTORS} (512 bytes each, starting at the boot partition)"
echo "sha256:  $(shasum -a 256 "$OUT_DIR/our-boot.bin" | cut -d' ' -f1)"
