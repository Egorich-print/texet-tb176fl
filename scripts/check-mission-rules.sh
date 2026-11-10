#!/usr/bin/env bash
# Mechanical checks for the mission's own safety rules (section 19).
#
# These are the rules that can be checked by reading the repository rather
# than by running hardware:
#
#   19.1  firmware   — the destructive half of rkflashtool is never invoked
#                      automatically; recovery instructions exist
#   19.3  networking — TLS verification is never disabled, no plaintext
#                      credentials, no diagnostic service is opened by default
#   19.4  licensing — the two required licence documents exist
#
# The rest of section 19 (voltages, power sequences, waveforms, safe state)
# is enforced in code — see crates/eink-core, crates/eink-compositor and
# docs/flashing/IRREVERSIBLE-FAILURES.md.
#
# Usage: scripts/check-mission-rules.sh
set -uo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

FAILED=0
pass() { printf '    PASS: %s\n' "$1"; }
fail() { printf '    FAIL: %s\n' "$1" >&2; FAILED=1; }

echo "==> mission rules (section 19)"

# --- 19.1: no destructive flashing command is ever invoked ------------------
#
# The owner authorised **one** exception on 2026-11-09 (see `AGENTS.md`): a
# single RAM boot may use `M` (write a payload into the device's RAM) and `B`
# (jump to it). Neither writes a byte of flash, and a power cycle undoes the
# experiment. The exception is deliberately narrow:
#
# * the four always-forbidden verbs (`w`, `j`, `P`, `e`) stay forbidden
#   **everywhere**;
# * `M` and `B` are allowed **only** in the scripts that implement that one
#   authorised experiment — so a new script that wants to flash the book
#   still cannot slip past this check.
#
# The owner authorised a **second** exception on 2026-11-10: the verb `b`
# (`RESETDEVICE` — a reset of the SoC), which writes no flash byte and
# installs nothing (`research/boot/RESET-VERB-SEMANTICS.md`, `E-258`). It is
# allowed **only** in `scripts/loader-reset.sh`.
FORBIDDEN_VERBS='rkflashtool[^\n]*\b(w|j|P|e)\b'
RESET_VERB='rkflashtool[^\n]*\bb\b'
RESET_FILE='scripts/loader-reset\.sh'
AUTHORISED_VERBS='rkflashtool[^\n]*\b(M|B)\b'
AUTHORISED_FILES='scripts/ram-boot-run\.py|scripts/ram-boot-image\.py'

GREP_ARGS=(--include="*.sh" --include="*.py" --include="*.rs"
           scripts/ tools/ crates/ firmware/)

if grep -rnE "$FORBIDDEN_VERBS" "${GREP_ARGS[@]}" 2>/dev/null \
   | grep -v "check-mission-rules.sh" \
   | grep -vE "^\S+:\s*#|--help|usage" | grep -q .; then
    fail "a destructive rkflashtool verb appears in the tree"
elif grep -rnE "$AUTHORISED_VERBS" "${GREP_ARGS[@]}" 2>/dev/null \
   | grep -v "check-mission-rules.sh" \
   | grep -vE "$AUTHORISED_FILES" \
   | grep -vE "^\S+:\s*#|--help|usage" | grep -q .; then
    fail "the authorised RAM-boot verbs (M, B) appear outside the authorised script"
elif grep -rnE "$RESET_VERB" "${GREP_ARGS[@]}" 2>/dev/null \
   | grep -v "check-mission-rules.sh" \
   | grep -vE "$RESET_FILE" \
   | grep -vE "^\S+:\s*#|--help|usage" | grep -q .; then
    fail "the reset verb (b) appears outside scripts/loader-reset.sh"
else
    pass "no destructive rkflashtool verb is invoked anywhere"
fi

# --- 19.1: recovery instructions exist --------------------------------------
for doc in docs/flashing/RECOVERY-PLAN.md docs/flashing/IRREVERSIBLE-FAILURES.md; do
    if [ -f "$doc" ]; then
        pass "recovery/failure documentation present: $doc"
    else
        fail "missing $doc"
    fi
done

# --- 19.3: TLS verification is never switched off ---------------------------
if grep -rnE "danger_accept_invalid_certs|accept_invalid_certs|verify[[:space:]]*=[[:space:]]*false|no_check_hostname|rustls::danger" \
        --include="*.rs" --include="*.toml" --include="*.ts" --include="*.py" \
        crates/ apps/ scripts/ tools/ 2>/dev/null | grep -q .; then
    fail "TLS verification appears to be disabled somewhere"
else
    pass "TLS verification is never disabled"
fi

# --- 19.3: no plaintext credentials ----------------------------------------
if grep -rniE "(password|passwd|api[_-]?key|secret|token)[[:space:]]*[:=][[:space:]]*\"[^\"]{4,}\"" \
        --include="*.rs" --include="*.py" --include="*.sh" --include="*.ts" \
        crates/ apps/ scripts/ tools/ firmware/ 2>/dev/null | grep -q .; then
    fail "a plaintext credential appears in the tree"
else
    pass "no plaintext credentials"
fi

# --- 19.3: no diagnostic service is opened by default -----------------------
if grep -rnE "TcpListener|\.bind\(|socket\.socket.*bind" \
        --include="*.rs" --include="*.py" --include="*.sh" \
        crates/ apps/desktop-companion/src-tauri/ scripts/ tools/ firmware/ 2>/dev/null \
   | grep -v "check-mission-rules.sh" | grep -q .; then
    fail "a listening socket appears in the runtime/tooling paths"
else
    pass "no diagnostic service is opened by default"
fi

# --- 19.4: the required licence documents exist -----------------------------
for doc in docs/THIRD-PARTY-LICENSES.md docs/LICENSE-DECISION.md; do
    if [ -f "$doc" ]; then
        pass "licence document present: $doc"
    else
        fail "missing $doc"
    fi
done

# --- 19.2: the E-Ink safety rules are enforced in code ----------------------
if grep -rq "NoWaveform" crates/eink-compositor/src/lib.rs \
   && grep -rq "WaveformAvailability" crates/eink-core/src/lib.rs \
   && grep -rq "PanelFaulted" crates/eink-compositor/src/lib.rs; then
    pass "E-Ink guards present (waveform availability + safe state)"
else
    fail "the E-Ink waveform / safe-state guards are missing"
fi

# --- the firmware crates must have no third-party dependencies ---------------
if bash scripts/check-firmware-portability.sh >/dev/null 2>&1; then
    pass "the firmware dependency graph is still empty"
else
    fail "the firmware dependency graph is no longer empty"
fi

if [ "$FAILED" -eq 0 ]; then
    echo "==> mission rules: all checks passed"
    exit 0
fi
echo "==> mission rules: FAILED" >&2
exit 1
