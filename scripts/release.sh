#!/usr/bin/env bash
#
# The repository's own release script — what a tag publishes.
#
# # Why this script exists
#
# Jenkins can publish a release by itself: its "base asset set" is every
# executable in the workspace's release directory, plus a `SHA256SUMS`.
# That set is generic, and for **this** repository it is wrong in two ways:
#
#   * it publishes **no kernel at all** — `firmware/kernel` is a workspace of
#     its own and is not in the root's `default-members`, so a root
#     `cargo build --release` never builds it;
#   * the kernel that the old GitHub Actions workflow *did* publish was
#     built with the **QEMU model's** linker script
#     (`firmware/kernel/.cargo/config.toml` → `linker/qemu.ld`, whose ORIGIN
#     is 0x00000000). Every absolute address in that ELF is 16 MiB too low
#     for this board: the stack pointer lands outside DRAM, the first store
#     stalls the CPU on the bus, and the board hangs **in silence**
#     (`E-266`, `research/boot/BOARD-LINK-BASE.md`).
#
# So the repository publishes its own assets, through the hook Jenkins
# already provides for exactly this purpose: the `Jenkinsfile` looks for
# `scripts/release.sh` and runs it with the tag as its argument. The
# repository decides the **composition and the names** of the assets; that
# is the whole point of the hook.
#
# # What it publishes
#
#   tb176fl-sim-<os>-<arch>   the host simulator (the panel's compositor, the
#                             document engine and the fonts, on a dev machine)
#   tb176fl-kernel-armv7a.elf  the bare-metal kernel for ARMv7-A, **linked for
#                             the board** (ORIGIN 0x60408000, `board.ld`)
#   tb176fl-boot-image.bin     the loader's container around that kernel — the
#                             file the `boot` partition takes
#   board-image.stamp.json     what that image is: its variant, its features,
#                             the VCOM voltage it carries and whether that
#                             voltage was **measured**
#   SHA256SUMS                 the sums of the four files above
#
# # The kernel is the board's, and it is checked before it is published
#
# The image is built by `scripts/build-board-image.sh` and by nothing else:
# the link base is the board's; `scripts/ram-boot-image.py --board` refuses an
# image whose layout is not the board's (the vector table at the handover
# address, the stack and the 16 MiB heap inside the board's System RAM); and
# `scripts/make-boot-image.py --verify` applies the **loader's own** nine
# rules to the container. A build that fails any of those does not reach the
# release.
#
# # The voltage, and why the release may ship the probe instead of the panel
#
# A **panel-driving** image may only be built with a **measured** VCOM
# voltage — the kernel refuses the build otherwise, and so does
# `scripts/build-board-image.sh`. That voltage has never been measured: it
# exists only on the hardware (`research/eink/VCOM-MEASURED-VOLTAGE.md`,
# `research/eink/vcom-provenance.json`, `BLOCKED_HARDWARE`).
#
# So the variant is decided by what the environment carries:
#
#   TEXET_VCOM_MV=1500 TEXET_VCOM_MEASURED=2026-11-24 \
#     scripts/release.sh v0.3.0        →  the **panel** variant
#   scripts/release.sh v0.3.0          →  the **probe** variant
#
# And the release notes say which one it is, in as many words. A reader who
# downloads a probe image and writes it to a board gets a book that measures
# the VCOM rail and never touches the glass — which is exactly what that
# image is for.
#
# # What it does not do
#
# It writes nothing to a board. The file it publishes,
# `tb176fl-boot-image.bin`, is a **download**, not an approval: writing it
# still needs the project's own machinery — a live read-back, a backup with
# its own hash, and the owner's approval for that exact sha256 (`E-271`,
# `E-352`, `research/device/write-authorisation.json`).
#
# The image's bytes also depend on **where** the repository sits (the kernel
# links the host crates and their panic-location strings carry absolute
# paths), so a build in another directory is a **different** image with a
# different hash. The release publishes what this build produced; it is not
# an entry in the prepared-images registry and does not claim to be.
#
# # Usage
#
#   scripts/release.sh <tag>            build, stage and publish
#   scripts/release.sh <tag> --dry-run  build and stage, publish nothing
#   scripts/release.sh --self-test      check the asset contract, build nothing
#
# # What it needs
#
#   GH_TOKEN (or GITHUB_TOKEN)  — to publish; `gh` also accepts its own
#                                   stored credentials
#   gh, cargo, python3          — the tools
#   GH_REPO                      — optional; taken from `GIT_URL` or `origin`

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

# --- the small helpers ------------------------------------------------------

die() {
    echo "release: $*" >&2
    exit 2
}

note() {
    echo "==> release: $*"
}

usage() {
    sed -n '/^# # Usage/,/^# # What it needs/p' "${BASH_SOURCE[0]}" \
        | sed 's/^# //; s/^# //' \
        | sed '/^What it needs$/d'
}

# The digest of a file, in the format `sha256sum -c` reads.
sha256_line() {
    local file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$file"
    else
        shasum -a 256 "$file"
    fi
}

# `owner/repo`, from the environment, from `GIT_URL`, or from `origin`.
resolve_repo() {
    if [ -n "${GH_REPO:-}" ]; then
        echo "$GH_REPO"
        return 0
    fi
    local url="${GIT_URL:-}"
    if [ -z "$url" ]; then
        url="$(git remote get-url origin 2>/dev/null || true)"
    fi
    local rest=""
    case "$url" in
        https://github.com/*/*) rest="${url#https://github.com/}" ;;
        http://github.com/*/*)  rest="${url#http://github.com/}" ;;
        git@github.com:*/*)     rest="${url#git@github.com:}" ;;
        *) return 1 ;;
    esac
    rest="${rest%.git}"
    echo "${rest%%/*}/${rest#*/}"
}

# The public names of the assets. One place, so the script and its own
# self-test cannot drift apart.
asset_names() {
    cat <<EOF
tb176fl-sim-${HOST_OS}-${HOST_ARCH}
tb176fl-kernel-armv7a.elf
tb176fl-boot-image.bin
board-image.stamp.json
EOF
}

# --- the host ----------------------------------------------------------------

HOST_OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "$(uname -m)" in
    x86_64|amd64) HOST_ARCH="x86_64" ;;
    aarch64|arm64) HOST_ARCH="arm64" ;;
    *) HOST_ARCH="$(uname -m)" ;;
esac

# --- the arguments -----------------------------------------------------------

MODE="publish"
TAG=""
for arg in "$@"; do
    case "$arg" in
        --self-test) MODE="self-test" ;;
        --dry-run)   MODE="dry-run" ;;
        --help|-h)   usage; exit 0 ;;
        -*)          die "unknown option '$arg'" ;;
        *)           TAG="$arg" ;;
    esac
done

if [ -z "$TAG" ]; then
    TAG="${TAG_NAME:-${GIT_TAG:-}}"
fi

# --- the self-test -----------------------------------------------------------
#
# The contract, checked without a build and without a network: the asset
# names, the sums file, and the notes. It needs no tag — it publishes
# nothing.
if [ "$MODE" = "self-test" ]; then
    WORK="$(mktemp -d)"
    trap 'rm -rf "$WORK"' EXIT
    STAGE="$WORK/stage"
    mkdir -p "$STAGE"
    while IFS= read -r name; do
        printf 'placeholder for %s\n' "$name" > "$STAGE/$name"
    done < <(asset_names)
    ( cd "$STAGE" && for name in $(asset_names); do sha256_line "$name"; done > SHA256SUMS )
    LINES="$(wc -l < "$STAGE/SHA256SUMS" | tr -d ' ')"
    [ "$LINES" = "4" ] || die "the sums file covers $LINES files, not 4"
    for name in $(asset_names); do
        [ -f "$STAGE/$name" ] || die "the asset '$name' is missing"
    done
    echo "release: the asset contract holds — $(asset_names | wc -l | tr -d ' ') assets, the sums file covers them"
    exit 0
fi

[ -n "$TAG" ] || die "no tag: give it as an argument, or let the environment carry it (TAG_NAME)"

# --- the repository ----------------------------------------------------------

git rev-parse --git-dir >/dev/null 2>&1 || die "this is not a git repository"

# The published bytes must be the **committed** bytes. A modified tracked
# file, or an untracked source that cargo would pick up, would make the
# release say one thing and contain another.
if ! git diff --quiet HEAD --; then
    die "the tree differs from HEAD — the release publishes the committed bytes, and these are not them"
fi

# An untracked file **inside the built crates** changes the build; one
# anywhere else does not. The first is refused; the second is only said —
# a stray note in the workspace is not a reason to fail a release.
UNTRACKED="$(git status --porcelain --untracked-files=all | sed -n 's/^?? //p' || true)"
IN_CRATES="$(printf '%s\n' "$UNTRACKED" | grep -E '^(crates|apps|firmware)/' || true)"
if [ -n "$IN_CRATES" ]; then
    die "untracked files in the built crates — cargo would compile them, and the release publishes the committed bytes:
${IN_CRATES}"
fi
STRAY="$(printf '%s\n' "$UNTRACKED" | grep -v -E '^(crates|apps|firmware)/' || true)"
if [ -n "$STRAY" ]; then
    note "untracked files outside the built crates (they do not change the build):"
    printf '%s\n' "$STRAY" | head -5 | sed 's/^/    /'
fi

git rev-parse -q --verify "refs/tags/$TAG" >/dev/null 2>&1 \
    || die "the tag '$TAG' does not exist in this checkout"
TAG_COMMIT="$(git rev-parse "$TAG^{commit}")"
HEAD_COMMIT="$(git rev-parse HEAD)"
if [ "$TAG_COMMIT" != "$HEAD_COMMIT" ]; then
    die "the tag '$TAG' points at ${TAG_COMMIT:0:8} but HEAD is ${HEAD_COMMIT:0:8} — the assets would not be the tagged code"
fi

REPO="$(resolve_repo || true)"
[ -n "$REPO" ] || die "cannot tell which repository this is: set GH_REPO, or GIT_URL"

# --- the tools ---------------------------------------------------------------

command -v cargo >/dev/null 2>&1 || die "cargo is not installed"
command -v python3 >/dev/null 2>&1 || die "python3 is not installed"
command -v gh >/dev/null 2>&1 || die "gh is not installed"

if [ "$MODE" = "publish" ]; then
    if [ -z "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ]; then
        gh auth status >/dev/null 2>&1 \
            || die "no token: set GH_TOKEN (Jenkins has one), or run 'gh auth login'"
    fi
fi

# --- the build ---------------------------------------------------------------

# A release is a verified repository state, not only a correctly named set of
# files. Run the same complete host, kernel, UI and QEMU gate as CI before any
# release artifact is built; no failed or timed-out gate may be published.
note "running the complete repository gate"
bash "$ROOT/scripts/gate.sh"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
STAGE="$WORK/stage"
IMAGE_DIR="$WORK/image"
mkdir -p "$STAGE" "$IMAGE_DIR"

note "the tag: $TAG (${TAG_COMMIT:0:8}) — $REPO"

note "building the host simulator (release)"
cargo build --release -p simulator-cli
SIM_BIN="${CARGO_TARGET_DIR:-$ROOT/target}/release/tb176fl-sim"
[ -x "$SIM_BIN" ] || die "no simulator binary at $SIM_BIN"

# The variant: the panel one when the voltage was measured, the probe one
# otherwise. `scripts/build-board-image.sh` refuses the panel build without
# a measured voltage, so this cannot publish an image the glass would not
# take.
if [ -n "${TEXET_VCOM_MV:-}" ] && [ -n "${TEXET_VCOM_MEASURED:-}" ]; then
    VARIANT="panel"
else
    VARIANT="probe"
fi
note "building the board image (variant $VARIANT)"
OUT_DIR="$IMAGE_DIR" BOARD_VARIANT="$VARIANT" "$ROOT/scripts/build-board-image.sh"

KERNEL_ELF="$ROOT/firmware/kernel/target/board/armv7a-none-eabihf/release/tb176fl-kernel"
[ -f "$KERNEL_ELF" ] || die "no board kernel ELF at $KERNEL_ELF"
[ -f "$IMAGE_DIR/our-boot.bin" ] || die "no container at $IMAGE_DIR/our-boot.bin"
[ -f "$IMAGE_DIR/board-image.stamp.json" ] || die "no stamp at $IMAGE_DIR/board-image.stamp.json"

# --- the assets --------------------------------------------------------------

cp "$SIM_BIN"        "$STAGE/tb176fl-sim-${HOST_OS}-${HOST_ARCH}"
cp "$KERNEL_ELF"     "$STAGE/tb176fl-kernel-armv7a.elf"
cp "$IMAGE_DIR/our-boot.bin"          "$STAGE/tb176fl-boot-image.bin"
cp "$IMAGE_DIR/board-image.stamp.json" "$STAGE/board-image.stamp.json"

( cd "$STAGE" && for name in $(asset_names); do sha256_line "$name"; done > SHA256SUMS )

note "the assets:"
( cd "$STAGE" && ls -la | sed 's/^/    /' )
echo
cat "$STAGE/SHA256SUMS" | sed 's/^/    /'

# --- the notes ---------------------------------------------------------------
#
# The notes say what the release is, and — more importantly — what it is
# not: a probe image that never touches the glass, and a file that is a
# download and not an approval to write.
NOTES="$WORK/RELEASE-NOTES.md"
if [ "$VARIANT" = "panel" ]; then
    VARIANT_PARAGRAPH="This release ships the **panel** variant: the panel is driven for
real, and the VCOM voltage the image carries is a **measured** one
(${TEXET_VCOM_MV} mV, measured ${TEXET_VCOM_MEASURED}). The exact values, the
variant and the file hashes are in \`board-image.stamp.json\`."
else
    VARIANT_PARAGRAPH="This release ships the **probe** variant: the VCOM probe replaces the
panel drive, so the glass is **never excited** — the rail comes up, the
voltage is programmed, the chip is read back, and the rail is taken down
again. That is what the probe is for, and it is what this repository can
build: the factory's own VCOM voltage has never been measured, because it
exists only on the hardware (\`research/eink/VCOM-MEASURED-VOLTAGE.md\`,
\`BLOCKED_HARDWARE\`). A panel-driving image may only be built with a
measured voltage, and this build has none — so it ships the probe, and says
so. The exact variant, the features and the file hashes are in
\`board-image.stamp.json\`."
fi

cat > "$NOTES" <<EOF
## What is in this release

| File | What it is |
|---|---|
| \`tb176fl-sim-${HOST_OS}-${HOST_ARCH}\` | the host simulator: the panel's own compositor, the document engine and the fonts |
| \`tb176fl-kernel-armv7a.elf\` | the bare-metal kernel for ARMv7-A, **linked for this board** (ORIGIN \`0x60408000\`) |
| \`tb176fl-boot-image.bin\` | the loader's container around that kernel — the file the \`boot\` partition takes |
| \`board-image.stamp.json\` | what that image is: variant, features, VCOM voltage, whether it was measured, and the file hashes |
| \`SHA256SUMS\` | the sums of the four files above |

${VARIANT_PARAGRAPH}

## Two things worth saying plainly

* **The kernel here is a board image.** Its link base is the board's
  (\`firmware/kernel/linker/board.ld\`, ORIGIN \`0x60408000\`). A kernel
  linked for the QEMU model has every absolute address 16 MiB too low: the
  stack pointer lands outside DRAM, the first store stalls the CPU on the
  bus, and the board hangs **in silence** (\`E-266\`,
  \`research/boot/BOARD-LINK-BASE.md\`). The image was checked for that
  before it was published (\`scripts/ram-boot-image.py --board\`) and against
  the **loader's own** nine rules (\`scripts/make-boot-image.py --verify\`).
* **Downloading \`tb176fl-boot-image.bin\` is not permission to write it.**
  Writing an image to a board needs this project's own machinery: a live
  read-back of the partition, a backup with its own hash, and the owner's
  approval for that exact sha256 (\`E-271\`, \`E-352\`,
  \`research/device/write-authorisation.json\`). This release is a download.

The image's bytes also depend on **where** the repository was built — the
kernel links the host crates, and their panic-location strings carry
absolute paths — so a rebuild elsewhere is a different image with a
different hash. What is published here is what this build produced.
EOF

TITLE="teXet TB-176FL $TAG"

# --- the publication ---------------------------------------------------------

if [ "$MODE" = "dry-run" ]; then
    note "dry run — nothing is published"
    echo
    echo "the release would be:"
    echo "    title: $TITLE"
    echo "    notes: $NOTES"
    echo
    echo "    gh release create '$TAG' $STAGE/* --verify-tag --generate-notes \\"
    echo "        --notes-file '$NOTES' --title '$TITLE' --repo '$REPO'"
    exit 0
fi

if gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
    if [ "${TEXET_RELEASE_REPUBLISH:-0}" != "1" ]; then
        die "the release '$TAG' already exists in $REPO — replacing its assets would change what a published version means. Re-run with TEXET_RELEASE_REPUBLISH=1 if that is what you want."
    fi
    note "replacing the assets of the existing release '$TAG'"
    gh release upload "$TAG" "$STAGE"/* --clobber --repo "$REPO"
    gh release edit "$TAG" --notes-file "$NOTES" --title "$TITLE" --repo "$REPO"
else
    note "publishing $TAG to $REPO"
    gh release create "$TAG" "$STAGE"/* \
        --verify-tag \
        --generate-notes \
        --notes-file "$NOTES" \
        --title "$TITLE" \
        --repo "$REPO"
fi

note "the release is published: https://github.com/$REPO/releases/tag/$TAG"
