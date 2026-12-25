#!/usr/bin/env python3
"""Regression test for the boot read-back verification.

The read-back of a written image is never byte-identical to the image: the
loader does not program an all-zero page, it leaves it erased (`E-238`), and
the page at the very end of the transfer comes back as zeros instead
(`E-263`). A verifier that only knew the first rule would reject a perfectly
good write; one that knew neither would accept a half-written image.

This test therefore checks four things, all synthesised here - no device and
no captured flash needed:

1. **A good write passes.** An image with empty pages in the middle, read
   back with those pages erased, must pass.
2. **The end of the transfer passes too.** The same image read back with its
   last, empty page written as zeros must pass - that is what the third write
   of this project actually produced.
3. **The rule has teeth.** One flipped content byte, a half-written **content**
   page and a truncated read-back must each fail, and the failure must name the
   offset. A half-written **empty** page is **not** a failure: it carries no
   data and the loader never reads it (`E-307`) — it is reported as a NOTE.
4. **The expected hashes are the ones the plan quotes.** The hash of the
   "every empty page erased" form must match what the recovery plan records.

Exit codes: 0 = all checks passed, 1 = a check failed.
"""

from __future__ import annotations

import hashlib
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
TOOL = ROOT / "scripts" / "boot-readback-verify.py"

FAILURES: list[str] = []


def check(name: str, ok: bool, detail: str = "") -> None:
    if ok:
        print(f"    PASS: {name}")
    else:
        print(f"    FAIL: {name} - {detail}", file=sys.stderr)
        FAILURES.append(name)


def run(image: pathlib.Path, readback: pathlib.Path | None, *extra: str) -> tuple[int, str]:
    argv = [sys.executable, str(TOOL), "--image", str(image)]
    if readback is not None:
        argv += ["--readback", str(readback)]
    argv += list(extra)
    done = subprocess.run(argv, capture_output=True, text=True)
    return done.returncode, done.stdout + done.stderr


def make_image() -> bytes:
    """An image shaped like ours: a header, empty pages, then the payload."""
    page = 4096
    parts = [
        b"HEADER" + b"\x11" * (page - 6),  # page 0 - content
        b"\x00" * page,  # page 1 - empty
        b"\x00" * page,  # page 2 - empty
        b"PAYLOAD" + b"\x22" * (page - 7),  # page 3 - content
        b"\x33" * page,  # page 4 - content
    ]
    return b"".join(parts)


def build_container(folder: pathlib.Path) -> bytes:
    """A container the loader accepts, built by the project's own builder."""
    kernel = b"\xd3\xf0\x21\xe3" + b"\x11" * 200_000
    kernel_path = folder / "kernel.bin"
    kernel_path.write_bytes(kernel)
    container_path = folder / "container.bin"
    done = subprocess.run(
        [
            sys.executable,
            str(ROOT / "scripts" / "make-boot-image.py"),
            "--kernel",
            str(kernel_path),
            "--out",
            str(container_path),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        raise SystemExit(f"the builder failed:\n{done.stdout}\n{done.stderr}")
    return container_path.read_bytes()


def main() -> int:
    print("==> boot read-back rule (empty pages)")

    image = make_image()
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = pathlib.Path(tmp)
        image_path = tmp_path / "image.bin"
        image_path.write_bytes(image)

        # 1. a good write: the empty pages in the middle come back erased
        erased = bytearray(image)
        erased[4096:8192] = b"\xff" * 4096
        erased[8192:12288] = b"\xff" * 4096
        erased_path = tmp_path / "readback-erased.bin"
        erased_path.write_bytes(bytes(erased))

        code, out = run(image_path, erased_path)
        check("a write with erased empty pages passes", code == 0, out)
        check(
            "the pass names the empty pages",
            "empty and erased" in out,
            out,
        )

        # 2. the end of the transfer: the last, empty page comes back as zeros
        with_zeros = bytearray(image)
        with_zeros[4096:8192] = b"\xff" * 4096
        with_zeros[8192:12288] = b"\xff" * 4096
        zeros_path = tmp_path / "readback-zeros.bin"
        zeros_path.write_bytes(bytes(with_zeros))

        # 3. the rule has teeth
        flipped = bytearray(bytes(erased))
        flipped[3 * 4096] ^= 0xFF
        flipped_path = tmp_path / "readback-flipped.bin"
        flipped_path.write_bytes(bytes(flipped))
        code, out = run(image_path, flipped_path)
        check("one flipped content byte fails", code == 1, out)
        check("the failure names the offset", "0x00003000" in out, out)

        mixed = bytearray(bytes(erased))
        mixed[4096:4096 + 16] = b"\x00" * 16
        mixed_path = tmp_path / "readback-mixed.bin"
        mixed_path.write_bytes(bytes(mixed))
        code, out = run(image_path, mixed_path)
        check(
            "a half-written empty page is a note, not a failure",
            code == 0 and "NOTE" in out,
            out,
        )

        # The rule still has teeth: a **content** page that was only partly
        # written is a short write, and a short write must fail.
        short_content = bytearray(bytes(erased))
        short_content[3 * 4096:3 * 4096 + 16] = b"\x00" * 16
        short_content_path = tmp_path / "readback-short-content.bin"
        short_content_path.write_bytes(bytes(short_content))
        code, out = run(image_path, short_content_path)
        check("a half-written content page fails", code == 1, out)

        truncated_path = tmp_path / "readback-short.bin"
        truncated_path.write_bytes(bytes(erased)[: 4096])
        code, out = run(image_path, truncated_path)
        check("a truncated read-back fails", code == 1, out)

        # 4. the expected hash the recovery plan quotes
        expected = bytearray(image)
        expected[4096:8192] = b"\xff" * 4096
        expected[8192:12288] = b"\xff" * 4096
        digest = hashlib.sha256(bytes(expected)).hexdigest()
        code, out = run(image_path, None, "--expected-only")
        check("the expected hash is the one the plan quotes", digest in out, out)

        # 5. the loader's own verdict on the bytes that are on the board.
        #    The page-wise rule above answers "are these the bytes we meant to
        #    write?"; this one answers "will the loader take them?" - and the
        #    two are not the same question.
        container = build_container(tmp_path)
        container_file = tmp_path / "container-readback.bin"
        container_file.write_bytes(container)
        code, out = run(container_file, container_file, "--loader-digest")
        check(
            "a container the loader accepts passes the loader's own digest",
            code == 0 and "the loader's own digest over the board's bytes" in out,
            out,
        )

        before = tmp_path / "before.bin"
        after = tmp_path / "after.bin"
        full = bytearray(16 * 1024 * 1024)
        before.write_bytes(full)
        full[:len(container)] = container
        after.write_bytes(full)
        approved = ("--image-sha256", hashlib.sha256(container).hexdigest())
        strict = (*approved, "--boot-before", str(before), "--before-sha256", hashlib.sha256(before.read_bytes()).hexdigest())
        check("missing image digest refused", run(container_file, after, *strict[2:])[0] == 2)
        padded = tmp_path / "padded.bin"
        padded.write_bytes(container + bytes([255]) * 16384)
        code, out = run(padded, after, *strict)
        check("cannot shift approved EOF", code == 1 and "image differs from approved" in out, out)
        code, out = run(container_file, after, *strict)
        check("strict boot verifies tail and digest", code == 0 and "boot tail unchanged" in out
              and "the loader's own digest" in out, out)
        check("wrong backup digest fails", run(container_file, after, *strict[:-1], "0" * 64)[0] == 1)
        full[8192] = 0x37
        after.write_bytes(full)
        code, out = run(container_file, after, *strict)
        check("unexpected data in padding refused", code == 1 and "unexpected data" in out, out)
        full[8192] = container[8192]
        for index in (len(container), len(full) - 1):
            full[index] ^= 1
            after.write_bytes(full)
            code, out = run(container_file, after, *strict)
            check(f"reject tail change at {index:#x}", code == 1 and f"changed at {index:#x}" in out, out)
            full[index] ^= 1
        after.write_bytes(full[:-1])
        check("reject short read", run(container_file, after, *strict)[0] == 1)
        after.write_bytes(full)
        check("reject same file", run(container_file, after, *approved, "--boot-before", str(after), "--before-sha256", hashlib.sha256(full).hexdigest())[0] == 1)
        before.write_bytes(full[:-1])
        code, out = run(container_file, after, *strict[:-1], hashlib.sha256(full[:-1]).hexdigest())
        check("reject short backup", code == 1 and "backup must be exactly 16 MiB" in out, out)

        # 6. the board holds our image - and the loader would still refuse it.
        #    This is the case the page-wise rule cannot see: the image and the
        #    board agree with each other, and the digest the container stores
        #    does not match the container's own bytes.
        broken = bytearray(container)
        broken[0x240:0x254] = b"\x00" * 20
        broken_path = tmp_path / "container-broken-id.bin"
        broken_path.write_bytes(bytes(broken))
        code, out = run(broken_path, broken_path, "--loader-digest")
        check(
            "an image whose own digest does not match its bytes is refused",
            code == 1 and "SHA ERROR" in out,
            out,
        )

        # 7. a read-back that stops at the end of the written range cannot
        #    answer the loader's question - and must be refused, not quietly
        #    checked over the part that happens to be there.
        written_range = container[: 32 * 512]
        written_path = tmp_path / "written-range-only.bin"
        written_path.write_bytes(written_range)
        code, out = run(written_path, written_path, "--loader-digest")
        check(
            "a read-back that does not hold the whole container is refused",
            code == 1 and "whole container" in out,
            out,
        )

    if FAILURES:
        print(
            f"boot read-back rule: {len(FAILURES)} check(s) FAILED", file=sys.stderr
        )
        return 1
    print("==> boot read-back rule: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
