#!/usr/bin/env bash
#
# The repository's single CI entry point (the "native gate").
#
# Runs the full verification gate: formatting, build, tests, clippy with a
# zero-warning policy, the firmware portability gate, the kernel's own unit
# tests and the QEMU boot smoke test, plus the desktop companion (frontend
# + Rust side).
#
# Environment discovery is explicit and reported: the companion needs
# WebKit/Tauri system libraries and pnpm; the smoke test needs
# qemu-system-arm. On a machine without them the affected stage is skipped
# with a loud SKIP line — and the gate then **fails**, because a gate that
# skipped the interesting stage must not report that everything passed. Pass
# `--allow-skips` when the skips are expected (and the output still names
# what was not verified).
#
# Usage: scripts/gate.sh [--allow-skips]

set -uo pipefail

ALLOW_SKIPS=0
for arg in "$@"; do
    case "$arg" in
        --allow-skips) ALLOW_SKIPS=1 ;;
        *) echo "usage: scripts/gate.sh [--allow-skips]" >&2; exit 2 ;;
    esac
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

# Toolchain: resolve the rust-toolchain.toml pin and fetch the bare-metal
# targets if they are missing (Jenkins containers share a rustup home, the
# pin may be newer than the pre-installed ones).
if command -v rustup >/dev/null 2>&1; then
    rustup show >/dev/null 2>&1 || true
    for t in armv7a-none-eabihf armv7a-none-eabi; do
        rustup target list --installed 2>/dev/null | grep -q "^${t}\$" || {
            echo "==> [gate] installing rust target ${t}"
            rustup target add "$t"
        }
    done
fi

FAILED=0
SKIPPED=()

step() {
    local name="$1"; shift
    echo "==> [gate] ${name}"
    if "$@"; then
        echo "==> [gate] PASS: ${name}"
    else
        echo "==> [gate] FAIL: ${name}" >&2
        FAILED=1
    fi
}

# A skipped stage is a stage that did **not** run. It used to print one line
# and the gate still finished with "ALL CHECKS PASSED" — so a machine with
# no qemu could report a green gate without the kernel smoke ever having
# booted. A green gate is not a working system, and a gate that skips the
# interesting part must not say "all".
skip() {
    echo "==> [gate] SKIP: $1 ($2)"
    SKIPPED+=("$1")
}

# Workspace scope: without the Tauri system libraries (bare Linux CI
# containers) desktop-companion cannot compile at all, so it is excluded
# and its stages are skipped. Where the libraries exist (macOS via the
# system WebKit, GitHub Actions via apt) the whole workspace builds.
# Tooling availability (pnpm + the Tauri/WebKit system libraries). This is a
# pre-requisite for building/compiling desktop-companion at all.
companion_tools_ok() {
    command -v pnpm >/dev/null 2>&1 || return 1
    case "$(uname -s)" in
        Darwin) return 0 ;;
        *) pkg-config --exists javascriptcoregtk-4.1 2>/dev/null \
            && pkg-config --exists libsoup-3.0 2>/dev/null ;;
    esac
}

# Companion detection: companion code is only part of the workspace cargo
# scope when its frontend artefact already exists on disk. tauri's
# generate_context!() embeds apps/desktop-companion/dist at compile time,
# so a missing dist/index.html makes cargo build --workspace fail on a
# fresh checkout before the frontend is built.
companion_ok() {
    companion_tools_ok || return 1
    test -f apps/desktop-companion/dist/index.html
}

# Build the companion frontend before any cargo stage that could compile the
# companion: tauri::generate_context! embeds ../dist at compile time, so the
# frontend must exist before cargo runs (mirrors the CI workflow order).
COMPANION="apps/desktop-companion"
if companion_tools_ok; then
    step "companion frontend (pnpm build + svelte-check)" bash -c "cd '$COMPANION' && pnpm install --frozen-lockfile && pnpm build && pnpm exec svelte-check --threshold error"
fi

if companion_ok; then
    WORKSPACE_ARGS=()
else
    WORKSPACE_ARGS=(--exclude desktop-companion)
    skip "desktop companion (excluded from cargo scope)" "pnpm or WebKit/Tauri system libraries not found, or no built frontend (dist/index.html)"
fi

step "cargo fmt --all --check" cargo fmt --all --check
step "cargo build --workspace" cargo build --workspace ${WORKSPACE_ARGS[@]+"${WORKSPACE_ARGS[@]}"}
step "cargo test --workspace" cargo test --workspace ${WORKSPACE_ARGS[@]+"${WORKSPACE_ARGS[@]}"}

# The pictures of the golden frames are **committed**, so a person who looks
# at one is looking at the frame the tests compare against — and not at a
# picture left over from an older run. That only holds if the pictures
# cannot go stale, so the check compares every picture with the one its
# frame would produce and fails when they differ. A picture that does not
# match its frame must not pass the build quietly (E-341).
step "golden frames (the pictures are in step with the frames)" \
    python3 scripts/golden-to-png.py --check tests/golden
# A picture of a screen is committed so a person can look at what the tests
# compare. The manifest pins the frame's hash; nothing pinned the picture —
# and three of them had stayed from an older run (E-382).
step "interface pictures (the committed pictures are their frames)" \
    python3 scripts/check-ui-pictures.py

# clippy: the project policy is zero warnings (docs/HANDOFF.md §4).
CLIPPY_LOG="$(mktemp)"
if cargo clippy --workspace --all-targets ${WORKSPACE_ARGS[@]+"${WORKSPACE_ARGS[@]}"} >"$CLIPPY_LOG" 2>&1; then
    if grep -q "warning:" "$CLIPPY_LOG"; then
        grep "warning:" "$CLIPPY_LOG" | head -5
        echo "==> [gate] FAIL: cargo clippy (warnings present, policy is zero)" >&2
        FAILED=1
    else
        echo "==> [gate] PASS: cargo clippy (0 warnings)"
    fi
else
    cat "$CLIPPY_LOG" | head -30 >&2
    echo "==> [gate] FAIL: cargo clippy (errors)" >&2
    FAILED=1
fi
rm -f "$CLIPPY_LOG"

# The kernel links with `-Map=target/tb176fl-kernel.map` (relative, see
# firmware/kernel/.cargo/config.toml). With an external CARGO_TARGET_DIR
# (the Jenkins container uses one) that directory may not exist when lld
# opens the map file — create it first.
mkdir -p firmware/kernel/target

step "firmware portability (no_std ARMv7-A)" scripts/check-firmware-portability.sh

# The kernel's own unit tests, on the host.
#
# The kernel used to be **built** and never **tested**: the gate had no
# stage for it, and the kernel had no `#[test]` functions at all (audit
# G-05). Its code is now a library plus a binary, so the part that can be
# checked without the device is checked — the panel driver's register
# sequence, the reader's numbers and the shape of the boot trace, the same
# facts the QEMU smoke test checks on the booted kernel, from the other
# end.
step "kernel unit tests (host)" scripts/check-kernel-tests.sh

# The board image itself.
#
# The kernel's own cargo config links the QEMU model, whose ORIGIN is 0. A
# board build without the `board.ld` override is a well-formed image whose
# every absolute address is 16 MiB too low — the stack pointer lands outside
# DRAM and the board hangs with no output at all (`E-266`). Nothing else in
# the gate links the board image, so this stage does, and it refuses an image
# whose layout is not the board's.
#
# The **release** profile, because that is the artifact that goes on the
# device: the dev profile's ELF carries no exception vector table at all
# (`firmware/kernel/src/vectors.rs`), and a board image without one is not a
# board image.
step "board image (link base)" scripts/build-board-image.sh
# QEMU boot smoke test.
if command -v qemu-system-arm >/dev/null 2>&1; then
    step "QEMU boot smoke (12 milestones)" scripts/run-qemu-smoke.sh
else
    skip "QEMU boot smoke" "qemu-system-arm not installed"
fi

# The loader recovery (Q-002): the NAND controller's command set is *derived*
# from the decrypted Rockchip USB loader, not copied from a datasheet, so the
# derivation has to be re-checked on every gate run — the tool fails if the
# decoded dispatch disagrees with the expected command -> access-time table,
# and it refuses wrong input outright.
#
# Two things are needed and neither is in the repository: the OEM firmware
# image (git-ignored, see .gitignore) and the `capstone` package. Where they
# are missing the stage is skipped, loudly, and the gate then says it did not
# verify this — a gate that skipped the interesting stage must not report that
# everything passed.
LOADER_IMG="research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img"
LOADER_PY=""
for cand in python3 /tmp/texet-venv/bin/python3; do
    if command -v "$cand" >/dev/null 2>&1 && "$cand" -c "import capstone" >/dev/null 2>&1; then
        LOADER_PY="$cand"
        break
    fi
done
if [ ! -f "$LOADER_IMG" ]; then
    skip "loader recovery (NAND command set)" "the OEM firmware image is not in the repository"
elif [ -z "$LOADER_PY" ]; then
    skip "loader recovery (NAND command set)" "no python3 with the capstone package"
else
    LOADER_OUT="$(mktemp -d)"
    step "loader recovery (NAND command set)" \
        "$LOADER_PY" tools/kernel-recover/recover_loader.py "$LOADER_IMG" "$LOADER_OUT"
    rm -rf "$LOADER_OUT"
fi

# The board configuration: the RK29 SDK has no device tree, so the board's
# own I2C clients and GPIOs are compiled into the factory kernel — they are
# read out of it, not guessed. The tool re-measures the file -> address
# mapping against the kernel's own symbol table and fails if the decoded
# table disagrees with the expected one. It needs no third party package,
# only the firmware image, which is not in the repository.
if [ ! -f "$LOADER_IMG" ]; then
    skip "board configuration (from the factory kernel)" "the OEM firmware image is not in the repository"
else
    BOARD_OUT="$(mktemp -d)"
    step "board configuration (from the factory kernel)" \
        python3 tools/kernel-recover/recover_board_config.py "$LOADER_IMG" "$BOARD_OUT"
    rm -rf "$BOARD_OUT"
fi

# Desktop companion stages (frontend build + Rust check) run only where the
# dependency set allows it — see companion_ok above.
COMPANION="apps/desktop-companion"
if [ "${#WORKSPACE_ARGS[@]}" -eq 0 ]; then
    step "companion Rust side (cargo check)" cargo check -p desktop-companion
    # The build the owner runs must **carry its own frontend**. Without
    # tauri's `custom-protocol` the shell loads its devUrl — the Vite server
    # on port 1420 — and when that server is down the window opens, shows
    # its title bar and stays white: the console looks alive and says
    # nothing. The window was built that way and the gate was green.
    step "companion build (the window carries its own frontend)" \
        cargo build -p desktop-companion --features custom-protocol
    # The companion's window is a deliverable too. `cargo tauri dev` runs
    # `cargo run` in the package, and a package with two binaries makes that
    # refuse to start — the window never opened and the gate stayed green,
    # because building and checking every binary succeeds. The config has to
    # name the app's binary; this step keeps that name honest — and now also
    # asks the built binary whether it carries the frontend it was built with.
    step "companion launch (the window can start)" python3 scripts/check-tauri-launch.py
    # The companion's browser fallback data is a dump of the project's own
    # sources, so it cannot carry a number the project does not have — as long
    # as it is regenerated when a source moves. Nothing checked that, and the
    # mock of the prepared images went eight images out of date: the browser
    # showed three while the manifest held eleven, and the image the owner had
    # just approved was not among them. The native shell reads the manifest
    # live, so the rot was invisible in the window and visible only in the
    # browser.
    step "companion mocks (the browser's fallback data)" python3 scripts/check-companion-mocks.py --dumps
else
    skip "desktop companion" "pnpm or WebKit/Tauri system libraries not found"
fi

# The prepared-images mock needs no cargo: it is the manifest projected the way
# the backend projects it, so this half of the check runs everywhere — including
# on the machines where the companion itself cannot be built.
step "companion mock (the prepared images)" python3 scripts/check-companion-mocks.py --images

# The frontend's own markup. The document picker rendered the document
# **object** instead of its name, so the dropdown showed "[object Object]"
# and the selection was an object where the code expected a name — and
# nothing noticed, because the picker is collapsed by default. The rule is
# asked of the broken markup in the tool's own self-test, so the check is
# known to be able to fail.
step "companion frontend (the document picker)" bash -c \
    "python3 scripts/check-companion-frontend.py --self-test && python3 scripts/check-companion-frontend.py"

# The E-Ink benchmark suite (mission §10.5) must run and must still measure
# work. The *timings* are the machine's and are never asserted — only that
# the suite runs, that all ten scenarios are present, and that each one
# still changes something and still produces drive codes.
step "E-Ink benchmark suite (10 scenarios)" cargo run --release -q -p eink-bench -- --check

# The product's own hot paths, timed on the host. The ceilings are loose on
# purpose — a host number is not a device number — but a change in the shape
# of the work (a scan that starts reading every book, a page turn that
# re-parses the document) shows up here rather than in front of a reader.
step "product benchmarks (host regression ceilings)" python3 scripts/product-bench.py --check

# The mission's own safety rules (section 19) as a machine check.
step "capture path (fake device)" scripts/tests/test-adb-snapshot.sh
step "mission rules (section 19)" scripts/check-mission-rules.sh

# The boot container the loader boots — the one thing that has to be exactly
# right before a byte is written to the board. The loader checks a SHA-1 over
# the image's own bytes (E-230), so the container builder is held to the
# loader's rules here: a good container passes, it survives a write and a
# read-back, and a single altered byte or a forbidden address makes it fail.
step "boot image container (loader rules)" python3 scripts/tests/test-boot-image.py

# The read-back of a written image is never byte-identical to it: the loader
# does not program an all-zero page, it leaves it erased (E-238), and the
# page at the very end of the transfer comes back as zeros instead (E-263).
# The verifier that decides whether a write landed must know both rules — and
# must still reject a flipped byte, a half-written page and a short read.
step "boot read-back rule (empty pages)" python3 scripts/tests/test-boot-readback.py

# The write preflight's own test — the **last guard** before a byte of
# flash. Its most important check is the layout one: the kernel's stack
# pointer has to be a **board** address, and the fourth write's image (every
# absolute address `0x6000_0000` too low, linked for the QEMU model) would
# have hung the board in silence (`E-266`). A check that has never been seen
# to fire is not a check, so the test builds that image and asks the
# preflight about it: it must refuse.
step "write preflight (the fourth write's image)" python3 scripts/tests/test-write-preflight.py

# Since 2026-11-12 the write and its approval are the **agent's**, under a
# standing authorisation (`research/device/write-authorisation.json`) — the
# owner lifted the owner-gate. What replaced the human checkpoint is a set of
# machine-checked conditions, so the rule that carries them has to be able to
# refuse: an agent's approval with no standing authorisation, an approval
# bound to another hash, a file nobody registered. The self-test asks the rule
# of exactly those states, and of one it must accept, so that it cannot be
# satisfied by refusing everything (`E-352`).
step "the write's approval (the agent's standing authorisation)" \
    python3 scripts/board-write-preflight.py --self-test

# The way **back** to the factory's reader: the board's own `boot` partition,
# dumped on 2026-11-09, is still on this machine (`E-338`), and writing it back
# is the one route to a picture on the glass that does not wait for a
# multimeter. The preflight that guards that write asks the image what it is
# — magic, page size, the kernel's and the ramdisk's addresses against the
# device's own parameter block, the kernel's header, the ramdisk's gzip — and
# its self-test proves it can refuse.
step "factory boot image (the way back to the factory reader)" \
    python3 scripts/factory-boot-preflight.py --self-test

# The factory's own boot images — the thing the restore would write. They
# are checked by the **loader's own rules** (`scripts/make-boot-image.py`),
# so the factory image and our reconstruction meet the same judge. The
# package itself is 162 MB and git-ignored: where it is missing, the rule
# check on the tree's records still runs and the package check says it was
# skipped rather than pretending to have verified it.
step "factory boot images (the loader's own rules, on the factory's own image)" \
    python3 scripts/check-factory-boot-images.py --self-test

# The board's **own** parameter block — where it says its partitions are, and
# at which addresses it wants the kernel and the ramdisk. Every number the
# write uses comes from the repository's copy of that block, and the
# repository also carries a second, disagreeing table (the SDK template's),
# so the block's own CRC is checked and the board's answer is compared with
# the repository's. The block itself comes from the device, so only the
# rules run here.
step "board partitions (the board's own map, checked against the repository's)" \
    python3 scripts/check-board-partitions.py --self-test

# The voltage's rails — the project's own guard against a **wrong bias on the
# glass**. The panel's VCOM is the one number that can hurt the hardware, and
# the refusal lives in **two** places: the build script (the early, readable
# one) and the kernel (a compile-time guard). Both are rehearsed here — no
# voltage at all, a voltage outside the **panel's** range (inside the chip's
# — the case a meter on the rail produces), a voltage that is not a whole
# number of 10 mV steps, zero, and outside the chip's own range — and the
# probe image, whose whole job is to measure it, still builds.
step "voltage rails (a panel image with a wrong bias)" python3 scripts/tests/test-vcom-rails.py

# The board's own linker script — the RAM boot's first deliverable. It must
# place the vector table at the handover address (E-023) inside the board's
# System RAM (E-029d), and it must not have disturbed the QEMU script.
# The payload check hashes the two Rockchip blobs the mask-ROM tool takes
# (E-218); both blobs are proprietary and out of git, so on a machine without
# them it SKIPs instead of failing.
step "board linker script (handover address)" python3 scripts/check-board-linker.py
step "RAM-boot loader payloads (hash-pinned)" python3 scripts/check-loader-payloads.py

# The documentation must agree with the code. It drifted seventeen times
# before this check existed (an independent audit found every one), and it
# drifted again after the last documentation pass — so the claims are now
# machine-checked instead of editorial.
step "card's sample EPUB (regenerates byte for byte)" python3 scripts/make-epub.py --check
step "card's sample FB2 (regenerates byte for byte)" python3 scripts/make-fb2.py --check
step "card image (regenerates byte for byte)" python3 scripts/make-card.py --check
step "documentation agrees with the code" python3 scripts/check-docs.py
step "feature matrix (the matrix matches the tree)" python3 scripts/feature-matrix.py --check
step "documentation index (generated from the tree)" python3 scripts/index-docs.py --check

# A claim is only worth reading if its label and its evidence travel with it.
# The checker refuses an unknown label, a cited path that does not exist, a
# hardware claim with no evidence entry, and a claim last checked before the
# newest release tag — the last one is what makes a release re-open the list.
step "documented claims (label, evidence, date)" bash -c \
    "python3 scripts/check-claims.py --self-test && python3 scripts/check-claims.py"

# Navigation is a graph with a complete generated file inventory. A tracked
# file added, removed or renamed without regenerating it is a documentation
# drift too: the next contributor would have to guess where it went.
step "project graph (complete tracked-file inventory)" python3 scripts/project-inventory.py --check

# Every file path the documentation cites must exist. A citation that points
# at nothing is worse than none: the reader follows it, finds nothing, and
# cannot tell whether the fact is missing or the path is wrong. Two such
# paths survived in the tree until this check existed (the multimeter step's
# photo, and a note the evidence index cited that was never written).
step "the documentation's paths exist" python3 scripts/check-doc-links.py

# The panel measurements and the constants that consume them. A measured
# number and a provenance string that has drifted apart is a number without
# a source — and it would be printed as a measurement. The record
# (research/simulator/panel-measurements.json) is the single place the
# numbers live; this check keeps the Rust constants and the record in step.
step "panel measurements agree with the constants" python3 scripts/check-panel-measurements.py

# The framebuffer reader's own test: the board's display surface was measured
# off the live board (E-353) — 800x600, two frames, the portrait UI turned a
# quarter — and the tool that reads such a dump has to come back with that
# geometry. A reader that measures the pitch or the frame height wrong would
# put a wrong surface into the model's picture of the board.
step "framebuffer geometry reader (a synthetic frame)" python3 scripts/fb0-geometry.py --self-test

# The photograph reader's own test: a synthetic photograph with a **known**
# residue must come back with that residue. The tool is what turns a
# photograph of the glass into the simulator's numbers, so a tool that reads
# the glass wrong would put a wrong number into the model — and nothing
# else would notice.
step "residue reader (a synthetic photograph)" python3 scripts/residue-from-photo.py --self-test

# The waveform balance tool's own test: the drive length it prints is what
# the residual measurement is read against, so a tool that counts the codes
# wrong would put a wrong context into the comparison. The test builds a
# table whose balance is known by construction.
step "waveform balance (a synthetic table)" python3 scripts/waveform-balance.py --self-test

# The filling of a panel measurement, rehearsed: the record's entry and the
# Rust constant with its provenance are the two rewrites a measurement needs,
# and a half-written one is worse than none — so the filling is exercised on
# copies of the real files.
step "panel measurement filling (on copies)" python3 scripts/fill-panel-measurements.py --self-test

# The console's **lines** are longer than the adapter's **chunks**, so a
# search over the raw log finds a number only when it happens to fall inside
# one chunk — and the panel's own price (`per-phase=`) sits at the **end** of
# a ~140-character line. On the board's real capture of 2026-11-11 that
# string appears **zero** times in the raw log, while the number is there,
# whole. Every reader of a capture therefore rebuilds the lines first
# (`scripts/capture_lines.py`), and every reader is rehearsed on a capture
# written the way the adapter writes it.
step "console report (a capture the adapter wrote)" python3 scripts/session-report.py --self-test

# The simulator's own play tool — the document in, the glass's pages out. It
# is what a reader looks at, so a frame that is not a PNG, or not at the
# panel's own geometry, has to fail here rather than in front of the reader.
step "the simulator's pages (a document rendered)" python3 scripts/sim-play.py --self-test

# The JPEG decoder against the **system's** JPEG decoder. Our decoder is
# hand-written, and a hand-written decoder fails in the one way no unit test
# can see: it produces a picture that is *almost* right. It did — the
# decoder's cosine table carried two wrong constants, and the photograph
# still looked like a photograph (E-342). So the picture is compared with
# CoreGraphics' own decoding of the same file, pixel by pixel, on the
# panel's own sixteen levels. Where the system's decoder is not available
# the stage is **skipped loudly**: the JPEG decoder then has no independent
# check on that machine, and the gate must say so rather than report a pass
# it did not earn.
if command -v sips >/dev/null 2>&1; then
    step "JPEG decoder (against the system's own decoder)" \
        python3 scripts/check-jpeg-reference.py --self-test
else
    skip "JPEG decoder (against the system's own decoder)" \
        "macOS's sips is not installed — the JPEG decoder has no independent check on this machine"
fi

step "console decoder (a synthetic capture)" python3 scripts/decode-uart-capture.py --self-test

# The Windows-1251 table against **Python's own codec**. The table used to
# cover only the letters — 65 of the 127 non-ASCII bytes — so every byte of
# the punctuation block (« » „ “ ” – — … № and forty more) arrived as
# U+FFFD. A wrong constant inside a table is invisible to a test that
# compares the table with itself, which is exactly how the JPEG decoder's
# cosine table carried two wrong constants for a whole release (E-342). So
# the table is compared with an implementation nobody here wrote: Python's
# own `cp1251` codec, byte by byte, for all 256 bytes. Where the reference
# or our binary cannot be produced the script says so and fails — it never
# reports a pass it did not earn (E-341).
step "Windows-1251 table (against Python's own codec)" \
    python3 scripts/check-cp1251-reference.py --self-test

# The XML pull-parser against **expat** — the XML parser inside Python,
# reached through `xml.etree.ElementTree`. Our parser is hand-written, and
# a hand-written parser has the failure mode no unit test can see: it is
# wrong in a way that still looks right. It was, twice — CDATA content was
# decoded (the specification says CDATA is literal) and the prolog's
# whitespace was handed out as text — and every test in the crate passed,
# because the tests compared the parser with itself (E-351). So the two
# event streams are compared, event by event, over a corpus of documents.
# Where the reference or our binary cannot be produced the script says so
# and fails — it never reports a pass it did not earn (E-341).
if python3 -c "import xml.etree.ElementTree" >/dev/null 2>&1; then
    step "XML pull-parser (against Python's own expat)" \
        python3 scripts/check-xml-reference.py --self-test
else
    skip "XML pull-parser (against Python's own expat)" \
        "python3 has no xml.etree.ElementTree — the XML parser has no independent check on this machine"
fi

# The meter's reading → the voltage the next image carries. The arithmetic is
# where a slip is invisible — the **sign** (the rail is negative), the chip's
# **10 mV step**, and the **panel's** own band — and a wrong voltage does not
# merely mis-state a measurement: it is compiled into the glass's driver.
step "the meter's reading (the voltage an image carries)" python3 scripts/vcom-from-meter.py --self-test

# The session driver's own test: the extraction of the numbers the board
# prints is the step where a transcription error would poison the model, so
# it is checked against a capture in the **adapter's own format** — and the
# **production path** is what runs, not a lookalike.
step "session driver (a synthetic boot log)" env SELF_TEST=1 bash scripts/session-after-write.sh --image /dev/null

# The VCOM session's branch, read from a capture the way a capture must be
# read: as rebuilt lines. The self-test writes adapter-shaped captures — one
# with the chip's id at the end of a long line — and asks the tool for each
# branch of the queue.
step "VCOM verdict (synthetic captures)" python3 scripts/vcom-verdict.py --self-test

# The refresh timing tool's own test: it is what turns the board's console
# capture into the **price of a phase** — the number the simulator's cost
# model is waiting for. A tool that reads the capture wrong would put a
# plausible-looking number into the model, and nothing else would notice.
# The test builds a capture with a **known** answer, in both of the tool's
# modes: a board that measured the drive, and a board that could not.
step "refresh timing (a synthetic capture)" python3 scripts/refresh-timing.py --self-test

# The hardware-test suite (section 20.5): a test that has not run on the
# device must say so, and must not claim a result without evidence.
step "hardware test suite (12 categories)" python3 scripts/check-hardware-tests.py

# The manifest of the prepared board images. A prepared image is written once
# and cannot be written again, so the manifest that says which image is which
# must not drift from the files — and it must not claim a voltage the image
# does not carry. The check re-hashes the archives that are on this machine.
step "prepared images (the manifest)" python3 scripts/check-prepared-images.py

# The rules the manifest check applies, asked of the states they must
# refuse — a check that has never been seen to fire is not a check.
step "prepared images (the rules)" python3 scripts/check-prepared-images.py --self-test

# The manifest's own commands. The owner's approval is what the write's
# preflight stands on, so it must be recordable by a command and impossible
# to erase by one — the test watches both.
step "prepared images (the commands)" python3 scripts/tests/test-prepared-images.py

# The repository's own release script. Jenkins publishes a release by
# running it (`Jenkinsfile` looks for `scripts/release.sh`), so what a tag
# publishes is decided **here** — and a script that decides it must be
# checked like everything else. The self-test builds nothing and publishes
# nothing: it checks the asset contract (the names, the sums file), so a
# release cannot quietly stop shipping the kernel.
step "release script (the asset contract)" bash scripts/release.sh --self-test

echo
if [ "$FAILED" -ne 0 ]; then
    echo "==> [gate] FAILED" >&2
    exit 1
fi
if [ "${#SKIPPED[@]}" -ne 0 ]; then
    echo "==> [gate] PASSED WITH ${#SKIPPED[@]} SKIPPED STAGE(S) — these were NOT verified:" >&2
    for name in "${SKIPPED[@]}"; do
        echo "==> [gate]   - ${name}" >&2
    done
    if [ "${ALLOW_SKIPS:-0}" = "1" ]; then
        echo "==> [gate] (--allow-skips: the exit code ignores the skips)" >&2
        exit 0
    fi
    echo "==> [gate] install the missing tools, or pass --allow-skips if the skips are expected" >&2
    exit 1
fi
echo "==> [gate] ALL CHECKS PASSED"
exit 0
