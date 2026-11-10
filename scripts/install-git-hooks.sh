#!/usr/bin/env bash
#
# Install the repository's git hooks into `.git/hooks`.
#
# The hooks themselves live in the tree (`scripts/git-hooks/`) so that they
# are reviewed and versioned like any other piece of the mission's tooling —
# a hook that only exists in one clone is a hook that the next clone does not
# have.
#
# Usage:
#   bash scripts/install-git-hooks.sh          # install (idempotent)
#   bash scripts/install-git-hooks.sh --check  # report only, change nothing
#
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SRC="$ROOT/scripts/git-hooks/pre-commit"
DST="$ROOT/.git/hooks/pre-commit"

if [ ! -f "$SRC" ]; then
    echo "install-git-hooks: $SRC is missing" >&2
    exit 1
fi

if [ "${1:-}" = "--check" ]; then
    if [ -f "$DST" ] && cmp -s "$SRC" "$DST"; then
        echo "install-git-hooks: the hook is installed and current"
        exit 0
    fi
    echo "install-git-hooks: the hook is missing or stale ($DST)"
    exit 1
fi

mkdir -p "$ROOT/.git/hooks"
cp "$SRC" "$DST"
chmod +x "$DST"
echo "install-git-hooks: installed $DST"
