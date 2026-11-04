#!/usr/bin/env bash
#
# The repository's single CI entry point (the "native gate").
#
# Runs the full verification gate: formatting, build, tests, clippy with a
# zero-warning policy, the firmware portability gate and the QEMU boot
# smoke test, plus the desktop companion (frontend + Rust side).
#
# Environment discovery is explicit and reported: the companion needs
# WebKit/Tauri system libraries and pnpm; the smoke test needs
# qemu-system-arm. On a machine without them the affected stage is skipped
# with a loud SKIP line rather than failing — the GitHub Actions runner
# (which installs everything) is the authoritative full pass.
#
# Usage: scripts/gate.sh

set -uo pipefail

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

skip() {
    echo "==> [gate] SKIP: $1 ($2)"
}

# Workspace scope: without the Tauri system libraries (bare Linux CI
# containers) desktop-companion cannot compile at all, so it is excluded
# and its stages are skipped. Where the libraries exist (macOS via the
# system WebKit, GitHub Actions via apt) the whole workspace builds.
companion_ok() {
    command -v pnpm >/dev/null 2>&1 || return 1
    case "$(uname -s)" in
        Darwin) return 0 ;;
        *) pkg-config --exists javascriptcoregtk-4.1 2>/dev/null \
            && pkg-config --exists libsoup-3.0 2>/dev/null ;;
    esac
}
if companion_ok; then
    WORKSPACE_ARGS=()
else
    WORKSPACE_ARGS=(--exclude desktop-companion)
    skip "desktop companion (excluded from cargo scope)" "pnpm or WebKit/Tauri system libraries not found"
fi

step "cargo fmt --all --check" cargo fmt --all --check
step "cargo build --workspace" cargo build --workspace ${WORKSPACE_ARGS[@]+"${WORKSPACE_ARGS[@]}"}
step "cargo test --workspace" cargo test --workspace ${WORKSPACE_ARGS[@]+"${WORKSPACE_ARGS[@]}"}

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
# QEMU boot smoke test.
if command -v qemu-system-arm >/dev/null 2>&1; then
    step "QEMU boot smoke (12 milestones)" scripts/run-qemu-smoke.sh
else
    skip "QEMU boot smoke" "qemu-system-arm not installed"
fi

# Desktop companion stages (frontend build + Rust check) run only where the
# dependency set allows it — see companion_ok above.
COMPANION="apps/desktop-companion"
if [ "${#WORKSPACE_ARGS[@]}" -eq 0 ]; then
    step "companion frontend (pnpm build)" bash -c "cd '$COMPANION' && pnpm install --frozen-lockfile && pnpm build"
    step "companion Rust side (cargo check)" cargo check -p desktop-companion
else
    skip "desktop companion" "pnpm or WebKit/Tauri system libraries not found"
fi

# The E-Ink benchmark suite (mission §10.5) must run and must still measure
# work. The *timings* are the machine's and are never asserted — only that
# the suite runs, that all ten scenarios are present, and that each one
# still changes something and still produces drive codes.
step "E-Ink benchmark suite (10 scenarios)" cargo run --release -q -p eink-bench -- --check

# The mission's own safety rules (section 19) as a machine check.
step "capture path (fake device)" scripts/tests/test-adb-snapshot.sh
step "mission rules (section 19)" scripts/check-mission-rules.sh

# The hardware-test suite (section 20.5): a test that has not run on the
# device must say so, and must not claim a result without evidence.
step "hardware test suite (12 categories)" python3 scripts/check-hardware-tests.py

echo
if [ "$FAILED" -eq 0 ]; then
    echo "==> [gate] ALL CHECKS PASSED"
    exit 0
else
    echo "==> [gate] FAILED" >&2
    exit 1
fi
