#!/usr/bin/env python3
"""Checks that the desktop companion's window can actually be launched — and that it shows something.

Two things were true once, and are rules now.

**A package that builds more than one binary** makes `cargo run` refuse to
start: it cannot guess which of them is the app, and it says so and exits.
The gate never noticed, because `cargo build` and `cargo check` happily build
every binary in the package and report success — the companion's window was
broken and the gate was green.

The companion package does build a second binary on purpose: `dump-eink-facts`
is the tool that regenerates the browser's mock dataset out of the board's own
crate. So the Tauri config has to name the app's binary explicitly, and this
check keeps that name honest:

* `tauri.conf.json` names a `mainBinaryName`;
* that name is one of the package's real binary targets;
* that target's source file is present on disk.

**A window that opens empty looks exactly like a window that works.** Without
Tauri's `custom-protocol` feature the shell loads its `devUrl` — the Vite dev
server on port 1420 — so whenever that server is not running the window opens,
shows its title bar and stays **white**: the console looks alive and says
nothing at all. The build the owner runs must **carry its own frontend**, and
this check asks the binary itself:

* the package declares the `custom-protocol` feature, and it turns on
  `tauri/custom-protocol` (the feature that embeds the assets);
* the binary that was built **contains** the frontend it was built with — the
  hashed asset names of `dist/index.html` are in the binary's bytes.

Usage: scripts/check-tauri-launch.py [--self-test]
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG = ROOT / "apps/desktop-companion/src-tauri/tauri.conf.json"
CARGO = ROOT / "apps/desktop-companion/src-tauri/Cargo.toml"
DIST = ROOT / "apps/desktop-companion/dist"
BINARY = ROOT / "target/debug/desktop-companion"
PACKAGE = "desktop-companion"

failures: list[str] = []


def fail(message: str) -> None:
    failures.append(message)
    print(f"FAIL: {message}")


def pass_(message: str) -> None:
    print(f"pass: {message}")


def binary_contains(path: Path, needle: bytes) -> bool:
    """Is the needle somewhere in the file? Read in chunks — the binary is big."""
    overlap = len(needle)
    with path.open("rb") as handle:
        tail = b""
        while True:
            chunk = handle.read(1 << 20)
            if not chunk:
                return False
            if needle in tail + chunk:
                return True
            tail = chunk[-overlap:] if overlap else b""


def carries_frontend(path: Path, assets: list[str]) -> bool:
    """Does the binary carry the frontend it was built with?

    An empty list is **not** a pass: a binary with no frontend to carry is a
    binary whose window will be empty, and "nothing to check" must not read as
    "nothing wrong".
    """
    if not assets:
        return False
    return all(binary_contains(path, asset.encode()) for asset in assets)


def frontend_assets() -> list[str]:
    """The asset names the built frontend refers to."""
    index = DIST / "index.html"
    if not index.is_file():
        return []
    text = index.read_text(encoding="utf-8")
    return sorted(set(re.findall(r"assets/[^\"']+", text)))


def custom_protocol_declared() -> bool:
    """Does the package turn on Tauri's embedded assets?"""
    if not CARGO.is_file():
        return False
    try:
        manifest = tomllib.loads(CARGO.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError):
        return False
    features = manifest.get("features", {})
    entry = features.get("custom-protocol")
    if not entry:
        return False
    return any("tauri/custom-protocol" in item for item in entry)


def self_test() -> int:
    """Proves the embedding check can fail.

    A check that has never refused anything is not known to be able to refuse.
    """
    with tempfile.TemporaryDirectory() as scratch:
        folder = Path(scratch)
        carrying = folder / "carrying.bin"
        carrying.write_bytes(
            b"\x00" * 4096 + b"assets/index-C-YI9JIp.js" + b"\x00" * 4096
        )
        empty = folder / "empty.bin"
        empty.write_bytes(b"\x00" * 8192)

        if not carries_frontend(carrying, ["assets/index-C-YI9JIp.js"]):
            print("FAIL: the check does not see a frontend it should see")
            return 1
        print("pass: a binary that carries the frontend is accepted")

        if carries_frontend(empty, ["assets/index-C-YI9JIp.js"]):
            print("FAIL: the check accepts a binary that carries nothing")
            return 1
        print("pass: a binary without the frontend is refused")

        if carries_frontend(carrying, []):
            print("FAIL: the check accepts a binary with nothing to carry")
            return 1
        print("pass: 'nothing to check' is not read as 'nothing wrong'")

    print("\nall checks passed")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Check the companion's window.")
    parser.add_argument(
        "--self-test", action="store_true", help="prove the check can fail"
    )
    args = parser.parse_args()
    if args.self_test:
        return self_test()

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

    # The window that opens empty. The build must carry its own frontend.
    if custom_protocol_declared():
        pass_("the package turns on tauri's embedded assets (custom-protocol)")
    else:
        fail(
            "the package does not declare the `custom-protocol` feature, so the "
            "shell loads its devUrl — the window opens blank whenever the Vite "
            "dev server is not running, and nothing in it says why"
        )

    assets = frontend_assets()
    if not assets:
        fail(
            f"the built frontend names no assets ({DIST / 'index.html'}) — there is "
            "nothing for the binary to carry"
        )
    elif not BINARY.is_file():
        fail(
            f"the companion's binary is not built: {BINARY}\n"
            "    cargo build -p desktop-companion --features custom-protocol"
        )
    elif not carries_frontend(BINARY, assets):
        missing = [a for a in assets if not binary_contains(BINARY, a.encode())]
        fail(
            "the binary does not carry the frontend it was built with "
            f"(missing: {', '.join(missing)}) — the window would open blank"
        )
    else:
        pass_(f"the binary carries its frontend ({len(assets)} asset(s))")

    if failures:
        print(f"\n{len(failures)} check(s) failed")
        return 1
    print("\nall checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
