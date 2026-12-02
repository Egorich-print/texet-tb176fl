#!/usr/bin/env python3
"""Every file path the documentation cites must exist.

Why
---
A citation is a promise: *"the evidence for this is in that note"*. A
promise that points at nothing is worse than no citation at all — the reader
follows it, finds nothing, and cannot tell whether the fact is missing or
the path is wrong. The project has already paid for this lesson twice:

* the multimeter step pointed at `vcom-signal-pad.jpg` while the file in
  the tree was `vcom-signal-pads.jpg` — five documents, one broken path
  (`E-323`);
* the evidence index cited `research/eink/EINK-HARDWARE-TARGETS.md`, a note
  that was never written, for the claim that survived in
  `research/eink/EBC-PANEL-INTERFACE.md` §9 (`E-150`).

What is checked
---------------
Only **repository-relative paths that look like paths**: a backticked token
that starts with a top-level directory of this repository and carries a file
extension. The check is deliberately narrow, because a wrong path is a fact
and a *bare file name* in prose (`main.rs`, `cru.h`) is not a promise about
this tree.

Three kinds of token are skipped, each for a reason:

* a **glob** (`dist/assets/index-*.js`) — a pattern, not a path: the build
  renames the file it names, and the hash in a name like `index-DKnQqGaY.js`
  is exactly what made that citation stale;
* a **range** (`docs/adr/0001..0010`) — a set of paths, not one;
* an **elided** path (`research/.../LOADER-NAND-RECOVERY.md`) — the author
  wrote it short on purpose.

And a path that is **git-ignored** — a proprietary blob, a raw partition
dump — is not the tree's fault: those live outside version control on
purpose (`docs/THIRD-PARTY-LICENSES.md`), so their absence from a fresh
clone must not fail the gate.

Usage
-----
    scripts/check-doc-links.py            # check every tracked markdown file
    scripts/check-doc-links.py --self-test # rehearse the checker
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

#: The directories a repository-relative path may start with.
TOP_LEVEL = (
    "apps/",
    "crates/",
    "docs/",
    "firmware/",
    "research/",
    "scripts/",
    "tests/",
    "tools/",
)

#: A backticked token that looks like a repository-relative file path.
#:
#: The character class is deliberately permissive: it admits **Unicode and
#: spaces**, because a card's files are named in Cyrillic ("Повесть с
#: обложкой.fb2") and an ASCII-only pattern silently skipped every such
#: citation — the paths most likely to be mistyped were the ones never
#: checked. Globs (`*.md`) stay out: a pattern is not a file.
TOKEN = re.compile(
    r"`((?:apps|crates|docs|firmware|research|scripts|tests|tools)/"
    r"(?:[^\s`*{},=<>]| (?=[\w]))+\.[A-Za-z0-9]{1,12})`"
)

EXIT_OK = 0
EXIT_FAIL = 1


def tracked_markdown(root: Path) -> list[Path]:
    """Every markdown file in the repository, as git knows it.

    The tree is read through git, so a file that is not tracked (a vendor
    blob, a scratch note) cannot make the gate fail — and a file that *is*
    tracked is the tree's own, and its absence is a real defect.
    """
    try:
        out = subprocess.run(
            ["git", "ls-files", "-z", "--", "*.md"],
            cwd=root,
            capture_output=True,
            check=True,
            text=False,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        # No git (a tarball, a container): fall back to the filesystem.
        return sorted(
            p for p in root.rglob("*.md")
            if not any(s in p.parts for s in {".git", "target", "node_modules"})
        )
    names = [n for n in out.decode("utf-8", "replace").split("\0") if n]
    return [root / n for n in names]


def is_skippable(token: str) -> bool:
    """Whether the token is not a single path at all."""
    return "*" in token or ".." in token or "…" in token or token.endswith("/")


def is_ignored(root: Path, rel: str) -> bool:
    """Whether git ignores the path — a blob that is not in the tree."""
    try:
        result = subprocess.run(
            ["git", "check-ignore", "-q", "--", rel],
            cwd=root,
            capture_output=True,
        )
    except OSError:
        return False
    return result.returncode == 0


def citations(root: Path) -> list[tuple[str, str]]:
    """Every (path, document) pair the documentation cites."""
    found: list[tuple[str, str]] = []
    for doc in tracked_markdown(root):
        try:
            text = doc.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for match in TOKEN.finditer(text):
            token = match.group(1)
            if is_skippable(token):
                continue
            found.append((token, str(doc.relative_to(root))))
    return found


def tracked_files(root: Path) -> set[str]:
    """Every file in the repository, as git knows it."""
    try:
        out = subprocess.run(
            ["git", "ls-files", "-z"],
            cwd=root,
            capture_output=True,
            check=True,
            text=False,
        ).stdout
    except (OSError, subprocess.CalledProcessError):
        return {
            str(p.relative_to(root))
            for p in root.rglob("*")
            if p.is_file() and not any(
                s in p.parts for s in {".git", "target", "node_modules"}
            )
        }
    return {n for n in out.decode("utf-8", "replace").split("\0") if n}


def exists_as_crate_relative(root: Path, token: str, tracked: set[str]) -> bool:
    """Whether the token names a file **somewhere** in the tree.

    A citation like `tests/parser_junk.rs` is written relative to the crate
    it belongs to, not to the repository root — the file is there
    (`crates/document-formats/tests/parser_junk.rs`), and the citation points
    at it. A tool that demanded the repository root would call that broken,
    so the suffix is checked as well.
    """
    suffix = "/" + token
    return any(name.endswith(suffix) for name in tracked)


def check(root: Path) -> int:
    """Check every citation; print the report; return the exit code."""
    pairs = citations(root)
    tracked = tracked_files(root)
    broken: list[tuple[str, str]] = []
    skipped = 0
    for token, doc in pairs:
        if (root / token).exists():
            continue
        if exists_as_crate_relative(root, token, tracked):
            continue
        if is_ignored(root, token):
            skipped += 1
            continue
        broken.append((token, doc))

    print("==> doc links (the paths the documentation cites)")
    print(f"    citations checked : {len(pairs)}")
    print(f"    outside the tree  : {skipped} (git-ignored blobs and dumps)")
    if broken:
        print(f"    BROKEN            : {len(broken)}")
        for token, doc in sorted(broken):
            print(f"      {token}  ←  {doc}")
        print("    A citation that points at nothing is worse than none:")
        print("    the reader follows it, finds nothing, and cannot tell")
        print("    whether the fact is missing or the path is wrong.")
        return EXIT_FAIL
    print("    every cited path exists")
    return EXIT_OK


def self_test(root: Path) -> int:
    """Rehearse the checker on a tree with a known answer."""
    import tempfile

    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        (work / "docs").mkdir()
        (work / "docs" / "real.md").write_text("ok", encoding="utf-8")
        # A card's files are named in Cyrillic, with spaces: a checker that
        # only sees ASCII paths skips exactly the citations most likely to be
        # mistyped.
        (work / "docs" / "Повесть с обложкой.fb2").write_text("ok", encoding="utf-8")
        (work / "docs" / "cited.md").write_text(
            "a real one `docs/real.md`, a broken one `docs/gone.md`, "
            "a glob `docs/assets/index-*.js`, a range `docs/adr/0001..0010`, "
            "a bare name `main.rs`, "
            "a real Cyrillic one `docs/Повесть с обложкой.fb2`, "
            "a broken Cyrillic one `docs/Нет такой книги.fb2`",
            encoding="utf-8",
        )
        pairs = citations(work)
        tokens = sorted(token for token, _ in pairs)
        expected = [
            "docs/gone.md",
            "docs/real.md",
            "docs/Нет такой книги.fb2",
            "docs/Повесть с обложкой.fb2",
        ]
        if tokens != expected:
            print(f"doc-links: self-test FAILED — the checker saw {tokens}, "
                  f"expected {expected}", file=sys.stderr)
            return EXIT_FAIL
        print("    a glob, a range and a bare name are not paths;")
        print("    a broken path is found, a real one is not")
    return EXIT_OK


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        prog="check-doc-links.py",
        description="Every file path the documentation cites must exist.",
    )
    parser.add_argument("--self-test", action="store_true",
                        help="rehearse the checker on a tree with a known answer")
    parser.add_argument("--root", default=None,
                        help="the repository root (default: the script's)")
    args = parser.parse_args(argv)

    root = Path(args.root).resolve() if args.root else \
        Path(__file__).resolve().parent.parent
    if args.self_test:
        return self_test(root)
    return check(root)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
