#!/usr/bin/env python3
"""Checks the companion's frontend for the defect that hid in plain sight.

Why this exists
---------------

The companion's **document picker** — the dropdown in the header that chooses
which of the project's sample documents the console shows — rendered its
options as ``[object Object]`` and bound an **object** as the select's value,
while the rest of the frontend expected a **name**: the selected value is
passed to the backend as a path, and the format is looked up by
``f.name === path``.

Nothing noticed, because the picker is collapsed by default and the option
list is only rendered when it is opened (`E-336`).

The class of defect is narrow and mechanical: **an object interpolated where
a name was meant**, and **a frame without the header its decoder reads**. A
template that renders ``{f}`` for an object prints ``[object Object]``; one
that binds ``value={f}`` puts the object where the code expects a string.
And a mock frame without its PGM header is read by a decoder that throws
"not a binary PGM" — the picture is never drawn, and the preview is a black
rectangle.

So the rule is checked where the frontend is checked at all — on the source,
by the gate, next to the frontend build. It is deliberately narrow: it looks
at the document picker and at the mock frame, because that is where the
defects were, and it cannot prove anything about the rest of the templates.

Usage:
    scripts/check-companion-frontend.py
    scripts/check-companion-frontend.py --self-test
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
APP = ROOT / "apps/desktop-companion/src/App.svelte"

#: The each-block that walks the sample documents.
EACH_BLOCK = re.compile(r"\{#each\s+fixtures\s+as\s+(\w+)\s*\(([^)]*)\)\}", re.DOTALL)
#: An option inside it.
OPTION = re.compile(r"<option\s+value=\{([^}]*)\}\s*>\s*\{([^}]*)\}\s*</option>")
#: The mock's frame generator.
MOCK_PGM = re.compile(r"function\s+mockPgmBase64\s*\([^)]*\)\s*:\s*string\s*\{(.*?)\n\}", re.DOTALL)


def picker_failures(source: str) -> list[str]:
    """What is wrong with the document picker in this source.

    An empty list means the picker binds and renders the **name** — the
    thing the rest of the frontend expects, and the thing a reader can read.
    """
    failures: list[str] = []

    block = EACH_BLOCK.search(source)
    if block is None:
        return [
            "the document picker has no `{#each fixtures as f (...)}` block — "
            "the frontend changed its shape, and this check has to follow it"
        ]
    variable, key = block.group(1), block.group(2).strip()
    if not key.endswith(".name"):
        failures.append(
            f"the picker's each-block is keyed by `{key}` — the key must be the "
            f"document's name, or the list cannot be tracked per document"
        )

    options = OPTION.findall(source)
    if not options:
        failures.append("the document picker has no options at all")
    for value, text in options:
        for what, expression in (("value", value), ("label", text)):
            if not expression.endswith(".name"):
                failures.append(
                    f"the picker's option {what} interpolates `{expression}` — that "
                    f"is the document **object**, so the dropdown shows "
                    f"\"[object Object]\" and the selection is an object where the "
                    f"code expects a name"
                )
    if variable != "f":
        # The check does not depend on the variable's name, but it says so
        # rather than staying silent about it.
        pass
    return failures


def mock_frame_failures(source: str) -> list[str]:
    """What is wrong with the browser's mock frame.

    The decoder (`decodePgm`) reads a **P5 PGM**, header and all — it throws
    "not a binary PGM" without the magic. The native backend's frames carry
    the header; the mock used to be bare pixels, so the browser's E-Ink
    preview was a **black rectangle**: the decoder threw and nothing drew.
    """
    failures: list[str] = []
    function = MOCK_PGM.search(source)
    if function is None:
        return ["the browser's mock frame generator is gone — this check has to follow it"]
    body = function.group(1)
    if '"P5' not in body and "'P5" not in body and "`P5" not in body:
        failures.append(
            "the browser's mock frame carries no PGM header — the decoder reads "
            "it and throws without it, so the preview is a black rectangle"
        )
    if "255" not in body:
        failures.append(
            "the browser's mock frame carries no maximum value — a PGM's header "
            "has to say how bright white is"
        )
    return failures


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()

    if not APP.is_file():
        print(f"check-companion-frontend: the frontend is missing: {APP}",
              file=sys.stderr)
        return 1

    failures = picker_failures(APP.read_text(encoding="utf-8"))
    api = ROOT / "apps/desktop-companion/src/lib/api.ts"
    if api.is_file():
        failures.extend(mock_frame_failures(api.read_text(encoding="utf-8")))
    else:
        failures.append(f"the frontend's API bridge is missing: {api}")

    if failures:
        print("==> companion frontend: FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    - {failure}", file=sys.stderr)
        return 1

    print("==> companion frontend: OK")
    print("    the document picker binds and renders the document's name")
    print("    the browser's mock frame carries the header the decoder reads")
    return 0


def self_test() -> int:
    """The rule, asked of the markup it must refuse and of the one it must accept.

    The broken markup is the one the tree carried: the object interpolated
    where the name was meant.
    """
    broken = """
			<select bind:value={fixture}>
				{#each fixtures as f (f)}
					<option value={f}>{f}</option>
				{/each}
			</select>
"""
    fixed = """
			<select bind:value={fixture}>
				{#each fixtures as f (f.name)}
					<option value={f.name}>{f.name}</option>
				{/each}
			</select>
"""
    failures: list[str] = []

    if not picker_failures(broken):
        failures.append("the broken picker was accepted")
    if picker_failures(fixed):
        failures.append(f"the fixed picker was refused: {picker_failures(fixed)}")
    if not picker_failures("""<select></select>"""):
        failures.append("a picker with no each-block was accepted")

    headerless = """
export function mockPgmBase64(): string {
	const w = 600;
	const h = 800;
	const bytes = new Uint8Array(w * h);
	return btoa(String.fromCharCode(...bytes));
}
"""
    headed = """
export function mockPgmBase64(): string {
	const w = 600;
	const h = 800;
	const header = new TextEncoder().encode(`P5\\n${w} ${h}\\n255\\n`);
	return btoa(String.fromCharCode(...header));
}
"""
    if not mock_frame_failures(headerless):
        failures.append("a mock frame without a PGM header was accepted")
    if mock_frame_failures(headed):
        failures.append(f"the mock frame with a header was refused: {mock_frame_failures(headed)}")

    if failures:
        print("check-companion-frontend: the self-test FAILED", file=sys.stderr)
        for failure in failures:
            print(f"    - {failure}", file=sys.stderr)
        return 1
    print("check-companion-frontend: self-test passed")
    print("    the broken picker is refused and the fixed one is accepted")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
