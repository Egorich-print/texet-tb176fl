#!/usr/bin/env python3
"""Generate and check the complete, sorted map of tracked project files.

The human navigation lives in docs/PROJECT-GRAPH.md. This generated companion
answers the complementary question: where does tracked and required files live? Local
build products, proprietary originals, backups and UART captures are
intentionally absent because Git does not track them; docs/PROJECT-GRAPH.md
explains where those live and why.

Usage:
    python3 scripts/project-inventory.py          # regenerate
    python3 scripts/project-inventory.py --check  # fail if the map is stale
"""

from __future__ import annotations

import argparse
import collections
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "docs/PROJECT-INVENTORY.md"

# These files are new together. Including them explicitly lets the generator
# run before `git add`; once committed they also arrive through `git ls-files`.
REQUIRED = (
    "apps/desktop-companion/src-tauri/src/tests.rs",
    "apps/simulator-cli/src/reader.rs",
    "apps/simulator-cli/web/reader.css",
    "apps/simulator-cli/web/reader.html",
    "apps/simulator-cli/web/reader.js",
    "crates/platform-rk29/src/waveform/tests.rs",
    "crates/reader-app/src/tests.rs",
    "docs/EXPERIMENTS.md",
    "docs/handoff-qwen/next/RUN.md",
    "docs/handoff-qwen/next/START.md",
    "docs/handoff-qwen/next/TOOLS.md",
    "firmware/kernel/src/display/geometry.rs",
    "firmware/kernel/src/display/home.rs",
    "firmware/kernel/src/display/refresh.rs",
    "firmware/kernel/src/display/sequence.rs",
    "firmware/kernel/src/display/tests.rs",
    "scripts/local-inventory.py",
    "scripts/virtual-reader.py",
    "docs/PROJECT-GRAPH.md",
    "docs/PROJECT-INVENTORY.md",
    "scripts/project-inventory.py",
)

GROUPS = {
    ".github": "Automation and contribution infrastructure",
    "apps": "Applications",
    "crates": "Portable Rust libraries",
    "docs": "Documentation",
    "firmware": "Firmware",
    "reports": "Experiment reports and archived runs",
    "assets": "Application assets",
    "goose": "Goose integration experiment",
    "research": "Evidence and research",
    "scripts": "Build, verification and device-session tools",
    "tests": "Shared fixtures and golden outputs",
    "tools": "Analysis and extraction tools",
}

KINDS = {
    ".bin": "binary fixture or committed extracted artefact",
    ".c": "C source",
    ".css": "stylesheet",
    ".csv": "CSV fixture or data",
    ".docx": "DOCX fixture",
    ".epub": "EPUB fixture",
    ".err": "recorded diagnostic output",
    ".fb2": "FB2 fixture",
    ".html": "HTML source or fixture",
    ".jpg": "photographic evidence or fixture",
    ".js": "JavaScript source or configuration",
    ".json": "structured data or manifest",
    ".ld": "linker script",
    ".lock": "locked dependency graph",
    ".m": "Objective-C source",
    ".md": "Markdown documentation",
    ".opf": "EPUB package metadata fixture",
    ".out": "recorded command output",
    ".pgm": "golden framebuffer image",
    ".png": "rendered or documentary image",
    ".py": "Python tool or test",
    ".rs": "Rust source or test",
    ".sha256": "SHA-256 integrity record",
    ".sh": "shell automation",
    ".status": "recorded status",
    ".svelte": "Svelte 5 component",
    ".swift": "Swift source",
    ".toml": "build or package configuration",
    ".ts": "TypeScript source",
    ".txt": "text evidence, fixture or record",
    ".xhtml": "XHTML fixture",
    ".xml": "XML source, configuration or fixture",
    ".yaml": "YAML configuration",
    ".yml": "YAML configuration",
}

EXACT_ROLES = {
    "AGENTS.md": "repository-specific agent safety and verification rules",
    "Cargo.lock": "resolved Rust dependency graph",
    "Cargo.toml": "Rust workspace membership, dependencies and profiles",
    "CONTRIBUTING.md": "contribution and review workflow",
    "Jenkinsfile": "Jenkins verification pipeline",
    "LICENSE": "split-licence entry point",
    "PORTING.md": "safe workflow for a new hardware port",
    "README.md": "project entry point and current status",
    "SECURITY.md": "security reporting and hardware-safety policy",
    "docs/PROJECT-GRAPH.md": "human navigation and dependency graph",
    "docs/PROJECT-INVENTORY.md": "generated complete tracked-file inventory",
    "docs/MISSION-STATE.md": "dated engineering history and current hardware state",
    "research/EVIDENCE-INDEX.md": "evidence, confidence labels and open questions",
    "research/device/prepared-images.json": "board-image identity, approval and write registry",
    "rust-toolchain.toml": "pinned Rust toolchain and ARM targets",
    "scripts/gate.sh": "complete local and CI verification entry point",
    "scripts/project-inventory.py": "generator and completeness check for this inventory",
}


def tracked_files() -> list[str]:
    result = subprocess.run(
        ["git", "ls-files", "-z"], cwd=ROOT, check=True, capture_output=True
    )
    files = {item.decode() for item in result.stdout.split(b"\0") if item}
    files.update(REQUIRED)
    return sorted(files)


def group(path: str) -> str:
    parts = path.split("/")
    if parts[0] == "crates" and len(parts) > 1:
        return f"crates / {parts[1]}"
    if parts[0] == "apps" and len(parts) > 1:
        return f"apps / {parts[1]}"
    if parts[0] in ("docs", "research") and len(parts) > 1:
        return f"{parts[0]} / {parts[1]}"
    return GROUPS.get(parts[0], "Root and project policy")


def role(path: str) -> str:
    if path in EXACT_ROLES:
        return EXACT_ROLES[path]
    suffix = pathlib.PurePosixPath(path).suffix.lower()
    return KINDS.get(suffix, "project configuration or source file")


def render(files: list[str]) -> str:
    grouped: dict[str, list[str]] = collections.defaultdict(list)
    for path in files:
        grouped[group(path)].append(path)

    counts = collections.Counter(group(path) for path in files)
    broad = collections.Counter(
        "Root and project policy" if "/" not in path else path.split("/", 1)[0]
        for path in files
    )
    lines = [
        "# Complete project inventory",
        "",
        "This file is generated by `scripts/project-inventory.py`; do not edit its",
        "rows by hand. It lists **tracked and required files**, sorted by subsystem and",
        "then by path. A path's presence records ownership and location, not a",
        "claim that the component is complete or hardware-verified.",
        "",
        "Use [the project graph](PROJECT-GRAPH.md) for task-oriented navigation,",
        "component relationships and the locations of intentionally untracked",
        "artefacts. Regenerate after adding, deleting or renaming a tracked file:",
        "",
        "```sh",
        "python3 scripts/project-inventory.py",
        "python3 scripts/project-inventory.py --check",
        "```",
        "",
        f"**Total: {len(files)} tracked or required files in {len(grouped)} sorted groups.**",
        "",
        "## Top-level totals",
        "",
        "| Area | Files |",
        "|---|---:|",
    ]
    for area in sorted(broad):
        lines.append(f"| `{area}` | {broad[area]} |")

    for name in sorted(grouped):
        paths = grouped[name]
        lines.extend(
            [
                "",
                f"## {name} ({counts[name]})",
                "",
                "| Path | File role |",
                "|---|---|",
            ]
        )
        for path in paths:
            # Inventory is one directory below the repository root.
            lines.append(f"| [`{path}`](../{path}) | {role(path)} |")
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="check without writing")
    args = parser.parse_args()
    files = tracked_files()
    if any(not (ROOT / p).is_file() for p in REQUIRED if ROOT / p != OUTPUT):
        raise SystemExit("project-inventory: missing required file")
    expected = render(files)
    if args.check:
        actual = OUTPUT.read_text() if OUTPUT.is_file() else ""
        if actual != expected:
            print(
                "project-inventory: STALE — run `python3 scripts/project-inventory.py`",
                file=sys.stderr,
            )
            return 1
        print(f"project-inventory: OK — {len(files)} tracked or required files, complete and sorted")
        return 0
    OUTPUT.write_text(expected)
    print(f"project-inventory: wrote {OUTPUT.relative_to(ROOT)} — {len(files)} files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
