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
#   19.5  licensing — every external repository this tree cites is registered
#                      in the references manifest, and every GPL repository in
#                      that manifest is declared in the licence document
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

# --- 19.1: the standing authorisation of the write exists, and is dated -------
#
# The owner lifted the owner-gate on 2026-11-12: the write and its approval are
# the agent's from then on, under a **standing authorisation** — the owner's
# own words, made a file. The agent's approval is accepted only when it names
# that file, so the file has to be there, dated, and say what it authorises.
# ⇒ without it the new path cannot be used at all, and it cannot be used
# *silently* either (E-352).
#
# The write verb itself stays out of the tree (the check above): this
# authorisation says who may write, not how.
AUTHORISATION="research/device/write-authorisation.json"
if python3 - "$AUTHORISATION" <<'PY'
import json
import re
import sys

path = sys.argv[1]
try:
    with open(path, encoding="utf-8") as handle:
        data = json.load(handle)
except Exception as error:  # noqa: BLE001 - the report says what went wrong
    print(f"    (the standing authorisation cannot be read: {error})")
    raise SystemExit(1)

problems = []
for field in ("id", "date", "by", "scope", "conditions"):
    if not data.get(field):
        problems.append(f"it has no {field}")
if not re.match(r"^\d{4}-\d{2}-\d{2}\b", str(data.get("date", ""))):
    problems.append(f"its date is {data.get('date')!r}, not a day")
conditions = data.get("conditions")
if not isinstance(conditions, list) or len(conditions) < 4:
    problems.append("it does not name the four conditions the write rests on")
if problems:
    for problem in problems:
        print(f"    (the standing authorisation: {problem})")
    raise SystemExit(1)
print(f"    ({data.get('id')} of {data.get('date')}, by {data.get('by')})")
PY
then
    pass "the standing authorisation of the write exists, and is dated"
else
    fail "the standing authorisation of the write is missing, undated, or says nothing about what it authorises"
fi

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

# --- 19.5: every external repository this tree cites is registered -----------
#
# Added 2026-11-12 (E-327). Rule 19.4 above only checks that the licence
# *documents* exist — it cannot tell whether the register is **current**. And
# it was not: the public Rockchip RK2918 tree (GPL-2.0) was quoted verbatim
# in a research note and downloaded by two of our own tools, and it was
# registered nowhere. See research/audit/LICENCE-REGISTER-AUDIT.md.
#
# Three checks close that hole:
#
#   (a) every GitHub repository cited in the tracked sources and notes must
#       have a row in research/references/REFERENCES-MANIFEST.md — with the
#       licence read out of that repository's own licence file;
#   (b) every GPL-family repository in that manifest must also be declared
#       in docs/THIRD-PARTY-LICENSES.md;
#   (c) every 40-hex SHA in the tree must be accounted for: a commit of this
#       repository, or a pin (or a declared data digest) in the manifest.
#
# (a) is what closes the hole; (b) keeps the two documents in step, so a
# GPL source cannot sit in the manifest alone either; (c) catches the
# citation that names no repository at all — a bare commit SHA. The RK2918
# tree was cited that way in crates/platform-rk29/src/regs.rs and in
# tools/media/vpu-caps.py, so (a) alone would have missed it.
MANIFEST="research/references/REFERENCES-MANIFEST.md"
LICDOC="docs/THIRD-PARTY-LICENSES.md"
if [ ! -f "$MANIFEST" ]; then
    fail "the references manifest is missing: $MANIFEST"
else
    # (a) the census: every repository cited in the tree, lock files excluded
    #     (they are generated dependency manifests, not citations — the
    #     crates.io dependencies are registered in docs/THIRD-PARTY-LICENSES.md §1).
    cited=""
    shas=""
    while IFS= read -r f; do
        case "$f" in
            *package-lock.json|*/node_modules/*|Cargo.lock|*/Cargo.lock|\
            pnpm-lock.yaml|*/pnpm-lock.yaml|yarn.lock|*/yarn.lock) continue ;;
        esac
        case "$f" in
            *.md|*.rs|*.py|*.sh|*.toml|*.txt|*.json|*.yaml|*.yml) ;;
            *) continue ;;
        esac
        [ -f "$f" ] || continue
        hits=$(grep -ohE 'github\.com/[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+' "$f" 2>/dev/null || true)
        [ -n "$hits" ] && cited="$cited$hits"$'\n'
        # 40-hex tokens, split on every non-hex character so that a longer
        # digest (a SHA-256 is 64) is never mistaken for a SHA-1.
        digest=$(tr -c '0-9a-f' '\n' < "$f" 2>/dev/null \
            | awk 'length($0) == 40 && /^[0-9a-f]+$/')
        [ -n "$digest" ] && shas="$shas$digest"$'\n'
    done < <(git ls-files 2>/dev/null || true)

    repos=$(printf '%s' "$cited" \
        | sed 's|github\.com/||; s/\.git$//; s/\.$//' \
        | grep -E '^[A-Za-z0-9_-]+/[A-Za-z0-9_.-]+$' \
        | sort -u)

    missing=""
    while IFS= read -r repo; do
        [ -z "$repo" ] && continue
        if ! grep -qF "| $repo |" "$MANIFEST"; then
            missing="$missing $repo"
        fi
    done <<< "$repos"

    if [ -n "$missing" ]; then
        fail "external repositories cited in the tree but absent from $MANIFEST:$missing"
    else
        pass "every external repository cited in the tree is registered ($MANIFEST)"
    fi

    # (b) the GPL-family rows must be declared in the licence document too.
    gplmissing=""
    while IFS= read -r repo; do
        [ -z "$repo" ] && continue
        if ! grep -qF "$repo" "$LICDOC"; then
            gplmissing="$gplmissing $repo"
        fi
    done <<< "$(awk -F'|' '{
        r = $2; l = $3
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", r)
        gsub(/^[[:space:]]+|[[:space:]]+$/, "", l)
        if (r ~ /^[A-Za-z0-9_-]+\/[A-Za-z0-9_.-]+$/ && l ~ /GPL/) print r
    }' "$MANIFEST" | sort -u)"

    if [ -n "$gplmissing" ]; then
        fail "GPL repositories in the manifest but not declared in $LICDOC:$gplmissing"
    else
        pass "every GPL repository in the manifest is declared in $LICDOC"
    fi

    # (c) every 40-hex SHA in the tree must be accounted for: a commit of
    #     this repository, or a pin (or a declared data digest) in the
    #     manifest. This is the citation that names no repository at all.
    ours=$(git rev-list --all 2>/dev/null | sort -u)
    unknown=""
    while IFS= read -r sha; do
        [ -z "$sha" ] && continue
        # Feed grep directly: an early match must not SIGPIPE printf under pipefail.
        grep -qxF "$sha" <<< "$ours" && continue
        grep -qF "$sha" "$MANIFEST" && continue
        unknown="$unknown $sha"
    done <<< "$(printf '%s' "$shas" | sort -u)"

    if [ -n "$unknown" ]; then
        fail "40-hex SHA in the tree that is neither a commit of this repository nor registered in $MANIFEST:$unknown"
    else
        pass "every 40-hex SHA in the tree is a commit of this repository or is registered in $MANIFEST"
    fi
fi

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
