#!/usr/bin/env python3
"""Checks that the desktop companion's window can actually be launched.

`cargo tauri dev` runs `cargo run` inside the companion's package. A package
that builds **more than one** binary makes `cargo run` refuse to start: it
cannot guess which of them is the app, and it says so and exits. The gate
never noticed, because `cargo build` and `cargo check` happily build every
binary in the package and report success — the companion's window was broken
and the gate was green.

The companion package does build a second binary on purpose: `dump-eink-facts`
is the tool that regenerates the browser's mock dataset out of the board's own
crate. So the Tauri config has to name the app's binary explicitly, and this
check keeps that name honest:

* `tauri.conf.json` names a `mainBinaryName`;
* that name is one of the package's real binary targets;
* that target's source file is present on disk.

Usage: scripts/check-tauri-launch.py
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG = ROOT / "apps/desktop-companion/src-tauri/tauri.conf.json"
PACKAGE = "desktop-companion"

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)
    print(f"FAIL: {message}")


def pass_(message: str) -> None:
    print(f"pass: {message}")


def main() -> int:
    if not CONFIG.is_file():
        fail(f"the companion's Tauri config is missing: {CONFIG}")
        return 1

    config = json.loads(CONFIG.read_text(encoding="utf-8"))
    main_binary = config.get("mainBinaryName")

    if not main_binary:
        fail(
            "tauri.conf.json does not name a mainBinaryName, so `cargo tauri dev` "
            "cannot choose between the package's binaries and the window never opens"
        )
    else:
        pass_(f"the config names the app's binary: {main_binary}")

    try:
        raw = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    except (OSError, subprocess.CalledProcessError) as error:
        fail(f"cargo metadata could not be read: {error}")
        return 1

    packages = json.loads(raw).get("packages", [])
    package = next((p for p in packages if p.get("name") == PACKAGE), None)
    if package is None:
        fail(f"the workspace has no package named {PACKAGE}")
        return 1

    binaries = [t for t in package.get("targets", []) if "bin" in t.get("kind", [])]
    names = sorted(t["name"] for t in binaries)
    pass_(f"the package builds {len(binaries)} binary/binaries: {', '.join(names)}")

    if main_binary:
        target = next((t for t in binaries if t["name"] == main_binary), None)
        if target is None:
            fail(
                f"mainBinaryName '{main_binary}' is not a binary of the package "
                f"({', '.join(names)}) — the window still would not start"
            )
        else:
            source = Path(target["src_path"])
            if not source.is_file():
                fail(f"the binary's source file is missing: {source}")
            else:
                pass_(f"the app's binary exists on disk: {source.name}")

    if len(binaries) > 1 and not main_binary:
        fail(
            "the package builds several binaries and does not say which one is the "
            "app — this is exactly the state that stopped the window from opening"
        )

    if failures:
        print(f"\n{len(failures)} check(s) failed")
        return 1
    print("\nall checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
