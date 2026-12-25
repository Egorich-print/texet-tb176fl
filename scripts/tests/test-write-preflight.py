#!/usr/bin/env python3
"""Regression test for the write preflight — the last guard before a write.

Why this exists
---------------

The preflight (`scripts/board-write-preflight.py`) is the last thing between
a **wrong image** and the board's flash. Its most important check is the
**layout** one: the kernel's stack pointer has to be a **board** address.

That is not a hypothetical. The fourth write put an image linked for the
QEMU model into the flash — every absolute address `0x6000_0000` too low —
the loader verified it, jumped to it, and the board said nothing, for ever:
the stack pointer pointed outside DRAM, the first store stalled the CPU on
the bus, and no exception and no output came out of it (`E-266`,
`research/boot/BOARD-LINK-BASE.md`).

A check that has never been seen to fire is not a check. This test therefore
builds the two images and asks the preflight about them:

1. **the good one** — a payload linked for the board (stack pointer
   `0x614681c0`) — must pass the loader's rules and the layout check;
2. **the one that bricked the fourth write** — the same payload linked for
   the QEMU model (stack pointer `0x0105d480`) — must be **refused**, with
   the reason;
3. a payload whose reset vector is not a branch — refused;
4. the **sha256** the owner approved — a different file is refused;
5. the **stamp** — a stale one (the image was rebuilt in place, `E-271`) is
   refused;
6. the **rollback** — a backup that does not cover the write is refused.

No device, no flash, no write: everything is synthesised here.

Exit codes: 0 = all checks passed, 1 = a check failed.
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import pathlib
import struct
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]


def load(path: pathlib.Path, name: str):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:  # pragma: no cover - a broken tree
        print(f"FAIL: cannot load {path}", file=sys.stderr)
        sys.exit(1)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


mbi = load(ROOT / "scripts" / "make-boot-image.py", "make_boot_image")
pre = load(ROOT / "scripts" / "board-write-preflight.py", "board_write_preflight")
stamp_mod = load(ROOT / "scripts" / "board-image-stamp.py", "board_image_stamp")

FAILURES: list[str] = []


def check(name: str, ok: bool, detail: str = "") -> None:
    if ok:
        print(f"  PASS: {name}")
    else:
        FAILURES.append(f"{name}{': ' + detail if detail else ''}")
        print(f"  FAIL: {name}" + (f" — {detail}" if detail else ""))


def expect_problem(name: str, reason: str, call) -> None:
    """The call must **refuse**, and the reason must say why."""
    try:
        call()
    except pre.Problem as error:
        check(name, reason.lower() in str(error).lower(), f"the reason was: {error}")
        return
    check(name, False, "the check accepted what it must refuse")


# --- the synthetic kernel payload --------------------------------------------


def kernel_payload(stack_top: int, vector: int = 0xEA00_0000 | 0x40) -> bytes:
    """A flat kernel payload with the shape the preflight reads.

    The vector table is at the head (the reset entry is a **branch**), and
    the trampoline at `0x40` loads the stack pointer with `ldr sp, [pc, #imm]`
    — the literal pool follows the instruction, and the preflight reads the
    stack pointer out of it.
    """
    payload = bytearray(0x200)
    struct.pack_into("<I", payload, 0x00, vector)
    imm = 0x08
    struct.pack_into("<I", payload, 0x40, 0x059F_D000 | imm)
    pool = (0x40 + 8 + imm) & ~3
    struct.pack_into("<I", payload, pool, stack_top)
    return bytes(payload)


def container(kernel: bytes) -> bytes:
    """The loader's container around a flat kernel."""
    header = bytearray(
        mbi.build_header(len(kernel), 0, mbi.PAGE_SIZE, "tb176fl", "console=ttyS1,115200n8n")
    )
    digest = mbi.loader_digest(bytes(header), kernel, b"")
    header[0x240:0x254] = digest
    image = bytearray(header)
    kernel_at, ramdisk_at = mbi.payload_offsets(len(kernel), mbi.PAGE_SIZE)
    image += b"\x00" * (kernel_at - len(image))
    image += kernel
    image += b"\x00" * (ramdisk_at - len(image))
    image += b"\x00" * (mbi.align_up(len(image), mbi.PAGE_SIZE) - len(image))
    return bytes(image)


# The board's own stack pointer (`scripts/build-board-image.sh` names it) and
# the QEMU model's — the fourth write's image.
BOARD_STACK = 0x6146_81C0
MODEL_STACK = 0x0105_D480


def main() -> int:
    from unittest.mock import patch

    with tempfile.TemporaryDirectory() as folder:
        live = pathlib.Path(folder) / "live.bin"
        original = bytes(16 * 1024 * 1024)
        live.write_bytes(original)
        with patch.object(pre, "check_hold") as hold, patch.object(subprocess, "run") as read:
            try:
                pre.capture_live(live, original)
            except pre.Problem:
                check("archive refused before read", not read.called and live.read_bytes() == original)
            else:
                check("archive refused", False)
            live.unlink()
            read.side_effect = lambda cmd, **kw: kw["stdout"].write(original)
            pre.capture_live(live, original)
            check("fresh boot read", hold.called and live.read_bytes() == original
                  and read.call_args.args[0] == ["rkflashtool", "r", "0x8000", "32768"])
            live.unlink()
            read.side_effect = lambda cmd, **kw: kw["stdout"].write(b"short")
            try:
                pre.capture_live(live, original)
            except pre.Problem as error:
                check("short live refused", "incomplete" in str(error))
            else:
                check("short live refused", False)
        root = pathlib.Path(folder)

        good = root / "good.bin"
        good.write_bytes(container(kernel_payload(BOARD_STACK)))

        print("the preflight accepts an image linked for the board")
        try:
            fields = pre.check_container(good)
            check("the loader's rules accept it", True)
        except pre.Problem as error:
            check("the loader's rules accept it", False, str(error))
            fields = {}
        try:
            layout = pre.check_layout(good)
            check(
                "the layout check reads the stack pointer",
                layout["stack_top"] == BOARD_STACK,
                f"stack_top={layout['stack_top']:#010x}",
            )
        except pre.Problem as error:
            check("the layout check reads the stack pointer", False, str(error))

        print("the preflight refuses the image that bricked the fourth write")
        model = root / "model.bin"
        model.write_bytes(container(kernel_payload(MODEL_STACK)))
        expect_problem(
            "a QEMU-linked image is refused",
            "outside the board's System RAM",
            lambda: pre.check_layout(model),
        )

        print("the preflight refuses a payload whose vector table is not a branch")
        broken = root / "broken.bin"
        broken.write_bytes(container(kernel_payload(BOARD_STACK, vector=0xE1A0_D000)))
        expect_problem(
            "a payload without a branch is refused",
            "not a branch",
            lambda: pre.check_layout(broken),
        )

        print("the preflight refuses a file that is not the approved one")
        digest = hashlib.sha256(good.read_bytes()).hexdigest()
        expect_problem(
            "a wrong sha256 is refused",
            "not the expected",
            lambda: pre.check_hash(good, "0" * 64),
        )
        check(
            "the right sha256 is accepted",
            pre.check_hash(good, digest) == digest,
        )

        print("the preflight refuses a stale stamp")
        stamp = {
            "schema": stamp_mod.STAMP_SCHEMA,
            "kind": "build",
            "variant": "probe",
            "features": "rk2918",
            "vcom": stamp_mod.vcom_state(None, None),
            "source": {},
            "files": [
                {
                    "name": good.name,
                    "bytes": good.stat().st_size,
                    "sha256": "0" * 64,
                }
            ],
        }
        (root / stamp_mod.STAMP_NAME).write_text(json.dumps(stamp), encoding="utf-8")
        _, problems = pre.check_stamp(good)
        check(
            "a stale stamp is a problem",
            any("stale" in problem or "different image" in problem for problem in problems),
            "; ".join(problems),
        )

        stamp["files"][0]["sha256"] = digest
        (root / stamp_mod.STAMP_NAME).write_text(json.dumps(stamp), encoding="utf-8")
        _, problems = pre.check_stamp(good)
        check("a matching stamp is not a problem", not problems, "; ".join(problems))

        print("the preflight refuses a rollback that does not cover the write")
        sectors = (good.stat().st_size + 511) // 512
        backup = root / "backup"
        backup.mkdir()
        (backup / "sector8000-300-part.bin").write_bytes(b"\x00" * 512)
        expect_problem(
            "a short backup is refused",
            "covers",
            lambda: pre.check_backup(backup, sectors),
        )
        candidate = backup / "sector8000-300-part.bin"
        candidate.write_bytes(bytes(sectors * 512))
        expect_problem("an image-sized backup misses the tail", "covers",
                       lambda: pre.check_backup(backup, sectors))
        candidate.write_bytes(bytes(16 * 1024 * 1024))
        check("a full backup is accepted", pre.check_backup(backup, sectors) == candidate)
        expect_problem("oversized transfer refused", "outside",
                       lambda: pre.check_backup(backup, 32769))
        (backup / "ambiguous.bin").write_bytes(bytes(512))
        expect_problem("ambiguous backup refused", "single",
                       lambda: pre.check_backup(backup, sectors))


        held = root / "hold.json"
        held.write_text('{"images":[{"status_note":"press and hold"}]}')
        pre.check_hold(held)
        held.write_text('{"images":[{"id":"v101","status_note":"HOLD in loader"}]}')
        expect_problem("active HOLD blocks admission", "HOLD: v101", lambda: pre.check_hold(held))

        print("the preflight asks the register of prepared images")
        # A register with the four states the preflight must tell apart: an
        # approved image, one that is only prepared, one whose entry says
        # approved but whose approval names another hash (the rebuild), and one
        # that was superseded. The hash is the identity (E-271).
        register = root / "prepared-images.json"
        register.write_text(
            json.dumps(
                {
                    "schema": 1,
                    "status_vocabulary": ["prepared", "approved", "written", "superseded"],
                    "images": [
                        {
                            "id": "approved-one",
                            "status": "approved",
                            "approval": {
                                "date": "2026-11-12",
                                "by": "the owner",
                                "sha256": digest,
                                "scope": "the write of this file",
                            },
                            "stamp": {"files": [{"name": good.name, "sha256": digest}]},
                        },
                        {
                            "id": "registered-but-not-approved",
                            "status": "prepared",
                            "stamp": {
                                "files": [
                                    {"name": "other.bin", "sha256": "a" * 64},
                                ]
                            },
                        },
                        {
                            "id": "approved-for-another-build",
                            "status": "approved",
                            "approval": {
                                "date": "2026-11-12",
                                "by": "the owner",
                                "sha256": "c" * 64,
                                "scope": "the write of that file",
                            },
                            "stamp": {"files": [{"name": "rebuilt.bin", "sha256": "e" * 64}]},
                        },
                        {
                            "id": "superseded-one",
                            "status": "superseded",
                            "approval": {
                                "date": "2026-11-11",
                                "by": "the owner",
                                "sha256": "d" * 64,
                                "scope": "the write of that file",
                            },
                            "stamp": {"files": [{"name": "old.bin", "sha256": "d" * 64}]},
                        },
                    ],
                }
            ),
            encoding="utf-8",
        )
        check(
            "an approved image is accepted",
            "approved-one" in pre.check_prepared(digest, register),
        )
        expect_problem(
            "an image that is not in the register is refused",
            "not in the register",
            lambda: pre.check_prepared("b" * 64, register),
        )
        expect_problem(
            "a registered image with no approval for this hash is refused",
            "no approval is bound to this hash",
            lambda: pre.check_prepared("a" * 64, register),
        )
        expect_problem(
            "an approved entry whose approval names another hash is refused",
            "bound to another hash",
            lambda: pre.check_prepared("e" * 64, register),
        )
        expect_problem(
            "a superseded image is refused, even with an approval on file",
            "superseded",
            lambda: pre.check_prepared("d" * 64, register),
        )
        expect_problem(
            "a missing register is refused",
            "missing",
            lambda: pre.check_prepared(digest, root / "no-such-register.json"),
        )

        print("and the register is asked even when the expected hash is wrong")
        # The two facts are different: a file with the wrong hash is not the
        # approved one, and a file that is not in the register was never
        # prepared. The operator who passed the wrong hash needs to be told
        # both — so the register is asked whatever the hash check said.
        ran = subprocess.run(
            [sys.executable, str(ROOT / "scripts" / "board-write-preflight.py"),
             "--image", str(good), "--expect-sha256", "0" * 64],
            capture_output=True, text=True, cwd=str(ROOT), timeout=120,
        )
        check(
            "the run fails",
            ran.returncode != 0,
            f"returncode={ran.returncode}",
        )
        check(
            "it names the wrong hash",
            "FAIL  image sha256" in ran.stdout,
            ran.stdout.strip()[-300:],
        )
        check(
            "and it asks the register anyway",
            "FAIL  prepared image" in ran.stdout,
            ran.stdout.strip()[-300:],
        )

    print()
    if FAILURES:
        print(f"test-write-preflight: FAILED — {len(FAILURES)} check(s) failed")
        for failure in FAILURES:
            print(f"  - {failure}")
        return 1
    print("test-write-preflight: all checks passed")
    print("  the preflight refuses the image that bricked the fourth write (E-266)")
    print("  the preflight accepts a board-linked image, and the write's own rails")
    return 0


if __name__ == "__main__":
    sys.exit(main())
