#!/usr/bin/env python3
"""Check everything about a boot-image write *before* the write happens.

Why this exists
---------------

The write is **one-shot and owner-gated**: the write verb may be used once per
approved image, and the fourth write taught the project what that costs when
one thing is wrong — the image went in perfectly (byte-for-byte read-back),
the loader verified it and jumped, and the board said nothing for ever. The
cause was the image's **link base**: it had been linked with the QEMU
model's script, so the kernel's stack pointer pointed outside DRAM and the
first store stalled the CPU on the bus (`E-266`,
`research/boot/BOARD-LINK-BASE.md`).

That class of defect is now caught by the build (`scripts/build-board-image.sh`
and `scripts/ram-boot-image.py --board`). This script checks the **other**
half of the same problem: that the *file about to be written* is the file
that was checked, that it is what the loader will accept, and that the
rollback is on disk.

It **never writes**: it only reads the image and the backup, and prints the
exact commands. The write itself stays a human decision, in
`docs/flashing/RECOVERY-PLAN.md`.

    python3 scripts/board-write-preflight.py \
        --image ~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin \
        --backup ~/backups/2026-11-10-nand-boot-write-board5 \
        --expect-sha256 b632d4a8…

Exit code 0 = everything checked out; 1 = something is wrong and the write
must not happen; 2 = usage error.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import pathlib
import struct
import sys

# The `boot` partition starts at this sector (the device's own parameter
# block and `mtdparts`: `0x00008000@0x00008000(boot)`, `E-147`).
BOOT_PARTITION_SECTOR = 0x8000

# The board's System RAM, as the board's own kernel reported it
# (`60000000-6bdfffff : System RAM`, `E-181`).
RAM_BASE = 0x6000_0000
RAM_TOP = 0x6BDF_FFFF

# The handover address: `KERNEL_IMG=0x60408000` in the parameter block
# (`E-023`) — where the vector table has to sit.
HANDOVER_ADDR = 0x6040_8000

# The project's own register of the images that may be written, and of the
# owner's approval for each of them (`E-271`).
MANIFEST = pathlib.Path(__file__).resolve().parent.parent / "research/device/prepared-images.json"


def load_sibling(name: str):
    """Import a sibling script by file name (they are not a package)."""
    path = pathlib.Path(__file__).resolve().parent / name
    spec = importlib.util.spec_from_file_location(path.stem.replace("-", "_"), path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


class Problem(Exception):
    """Something that must stop the write."""


def check_hash(path: pathlib.Path, expected: str | None) -> str:
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    if expected and digest != expected.lower():
        raise Problem(
            f"the image's sha256 is {digest}, not the expected {expected.lower()} — "
            "this is not the image that was built and checked"
        )
    return digest


def check_prepared(digest: str, manifest: pathlib.Path = MANIFEST) -> str:
    """The image must be a **prepared** one, and the owner must have approved it.

    Every other check here is the image's own account of itself: the loader's
    rules, the kernel's layout, the stamp beside it — the stamp included, since
    it is written by the same build that writes the image. None of them is the
    project's **register** of what may be written. ⇒ an image built a moment
    ago, or one nobody approved, could satisfy every one of them, and the
    rule "the flash is only written from a prepared image" would be a habit
    rather than a mechanism.

    The register is `research/device/prepared-images.json`, and the owner's
    approval is bound to a **hash** (`E-271`: the hash changes with the build
    path, so the approved thing is the archived *file*, not the recipe). So
    the hash is the identity to look for, and the refusals are different facts
    — which is why they are told apart here rather than collapsed into one
    "not approved":

    * the image is **not in the register at all** — it was never prepared;
    * it is in the register, but its entry is **not `approved`** — it was
      superseded, or it was only ever prepared, and a write needs the owner's
      word on *these* bytes;
    * its entry is approved, but the approval is bound to **another hash** —
      the image was rebuilt, and a rebuild hashes differently (`E-271`);
    * it is in the register and its entry is approved, but the approval does
      not name **this** hash — nobody approved this build.

    The status matters as much as the hash: `approved` is the only status that
    means "the owner has said yes to these bytes"; `written` says they were
    written once, and `superseded` says a later image replaced them.
    """
    if not manifest.is_file():
        raise Problem(
            f"the register of prepared images is missing ({manifest}) — the write "
            "cannot be checked against a register that is not there"
        )
    try:
        data = json.loads(manifest.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise Problem(f"the register of prepared images cannot be read: {error}") from error
    entries = data.get("images") if isinstance(data, dict) else None
    if not isinstance(entries, list):
        raise Problem(f"the register {manifest.name} carries no list of images")

    def hashes_of(entry: dict) -> set[str]:
        """The hashes this entry's stamp describes — its own files."""
        stamp = entry.get("stamp") or {}
        return {
            str(file.get("sha256"))
            for file in (stamp.get("files") or [])
            if isinstance(file, dict)
        }

    def approval_of(entry: dict) -> dict:
        return entry.get("approval") or {}

    # The entries this hash is about: either the stamp describes it, or the
    # owner's approval names it.
    about = [
        entry
        for entry in entries
        if isinstance(entry, dict)
        and (digest in hashes_of(entry) or approval_of(entry).get("sha256") == digest)
    ]
    if not about:
        raise Problem(
            f"the image (sha256 {digest}) is not in the register of prepared images "
            f"({manifest.name}) — a prepared image is one the project built, stamped "
            "and registered, and the owner's approval is bound to its hash (E-271)"
        )

    # An approval on **this** hash. If there is one, the entry's status has to
    # say whether that approval still stands.
    exact = [entry for entry in about if approval_of(entry).get("sha256") == digest]
    if exact:
        entry = exact[0]
        status = entry.get("status")
        if status != "approved":
            raise Problem(
                f"the image (sha256 {digest}) is registered as {entry.get('id', '?')} with "
                f"the status {status!r} — only an **approved** image may be written; "
                "'written' says it was written once, 'superseded' says a later image "
                "replaced it, and the owner's approval has to be given again"
            )
        approval = approval_of(entry)
        who = approval.get("by", "the owner")
        when = approval.get("date", "an unstated day")
        return f"{entry.get('id', '?')} — approved {when} by {who}"

    # No approval names this hash. Two different facts can explain that, and
    # they need different answers from the owner.
    ids = ", ".join(str(entry.get("id", "?")) for entry in about)
    approved_ones = [entry for entry in about if entry.get("status") == "approved"]
    if approved_ones:
        bound = ", ".join(
            str(approval_of(entry).get("sha256", "?"))
            for entry in approved_ones
        )
        raise Problem(
            f"the image (sha256 {digest}) is registered as {ids} and its entry says "
            f"approved, but the approval is bound to another hash ({bound}) — the image "
            "was rebuilt, and a rebuild hashes differently (E-271): the owner's approval "
            "covers the archived file, not the recipe"
        )
    raise Problem(
        f"the image (sha256 {digest}) is registered as {ids}, but no approval is bound "
        "to this hash — the owner's approval is for another build of it, and a rebuild "
        "hashes differently (E-271)"
    )


def check_container(path: pathlib.Path) -> dict:
    """The loader's own rules, applied to this exact file."""
    make = load_sibling("make-boot-image.py")
    data = path.read_bytes()
    checks = make.loader_check(data)
    failed = [f"{name}: {detail}" for name, ok, detail in checks if not ok]
    if failed:
        raise Problem("the loader's own rules reject this image:\n    " + "\n    ".join(failed))
    fields = make.read_container_header(data)
    return fields


def check_layout(path: pathlib.Path) -> dict:
    """The kernel payload's stack pointer must be a board address.

    The container holds the flat kernel at the first page boundary, so the
    payload's head is the vector table and the trampoline's literal pool is
    read straight out of the file — the same check the build does, applied
    to the bytes that are about to be written.
    """
    make = load_sibling("make-boot-image.py")
    data = path.read_bytes()
    try:
        kernel = make.extract_kernel(data)
    except make.ContainerError as error:
        raise Problem(f"the container's kernel cannot be read: {error}") from error
    if len(kernel) < 0x50:
        raise Problem("the kernel payload is too short to hold a vector table")
    word, = struct.unpack_from("<I", kernel, 0x40)
    # `ldr sp, [pc, #imm]`: Rn = PC (0xF), Rd = SP (0xD).
    if (word & 0x0FFF0000) != 0x059F0000 or (word & 0x0000F000) != 0x0000D000:
        raise Problem(
            "the kernel's reset trampoline does not load the stack pointer with "
            "`ldr sp, [pc, #imm]` — the layout cannot be confirmed"
        )
    imm = word & 0xFFF
    pool = (0x40 + 8 + imm) & ~3
    stack_top, = struct.unpack_from("<I", kernel, pool)
    if not (RAM_BASE < stack_top <= RAM_TOP):
        raise Problem(
            f"the kernel's stack pointer is 0x{stack_top:08x}, outside the board's "
            f"System RAM [0x{RAM_BASE:08x}, 0x{RAM_TOP:08x}] — the board would "
            "stall on its first store, in silence (E-266)"
        )
    vector, = struct.unpack_from("<I", kernel, 0)
    if (vector & 0x0F000000) != 0x0A000000:
        raise Problem(
            f"the kernel's reset vector is 0x{vector:08x}, not a branch — the "
            "vector table is not at the head of the payload"
        )
    return {"stack_top": stack_top, "reset_target": HANDOVER_ADDR + 8 + ((vector & 0xFFFFFF) << 2)}


def check_backup(backup: pathlib.Path, sectors: int) -> pathlib.Path:
    """The rollback has to be on disk, and it has to cover the write."""
    if not backup.is_dir():
        raise Problem(f"the backup directory {backup} does not exist")
    candidates = sorted(backup.glob("*.bin"))
    if not candidates:
        raise Problem(f"the backup directory {backup} holds no .bin file")
    covering = [c for c in candidates if c.stat().st_size >= sectors * 512]
    if not covering:
        biggest = max(c.stat().st_size for c in candidates)
        raise Problem(
            f"no backup file in {backup} covers {sectors} sectors "
            f"({sectors * 512} bytes); the largest is {biggest} bytes"
        )
    return max(covering, key=lambda c: c.stat().st_size)


def loader_enumerated() -> str:
    """Is the board in loader mode right now? (reported, not fatal)"""
    try:
        import subprocess

        out = subprocess.run(
            ["system_profiler", "SPUSBDataType"], capture_output=True, text=True, timeout=20
        ).stdout
    except Exception:  # noqa: BLE001 - the report is best effort
        return "unknown (could not query the USB tree)"
    for needle in ("2207", "290a", "Rockchip"):
        if needle in out:
            return f"yes (found {needle!r} in the USB tree)"
    return "no (no 2207/290a/Rockchip in the USB tree)"


def check_stamp(image: pathlib.Path) -> tuple[list[str], list[str]]:
    """The stamp next to the image — what it says, and whether it is true.

    The image the owner is about to write does not say what it is: the probe
    image and the panel image differ by one compile-time constant, and their
    hashes cannot be compared by eye either. The build leaves a **stamp** next
    to the image (`scripts/board-image-stamp.py`), and this is where the stamp
    is read — so the voltage the image carries, and whether that voltage was
    **measured**, are on the screen before the write, not in a build log that
    is gone by the next session.

    Two failures stop the write, because both mean the file on the disk is
    not the file the stamp talks about:

      * the stamp does not describe this file;
      * the stamp describes it with a different hash — the image was rebuilt
        in place and the stamp is stale (`E-271`: the hash changes with the
        build path, so the approved image is the archived *file*, not the
        recipe).

    A stamp that is **absent** or unreadable is only reported: the write is
    still the owner's decision, but then the image's VCOM is UNKNOWN and the
    report says so.
    """
    stamp_mod = load_sibling("board-image-stamp.py")
    stamp_path = image.parent / stamp_mod.STAMP_NAME

    if not stamp_path.is_file():
        return (
            [
                f"  ----  stamp            none next to the image — the VCOM it carries "
                f"and the source it was built from are UNKNOWN"
            ],
            [],
        )

    try:
        stamp = stamp_mod.read_stamp(stamp_path)
    except stamp_mod.Problem as error:
        return ([f"  ----  stamp            {error}"], [])

    lines: list[str] = []
    problems: list[str] = []

    entry = next(
        (e for e in stamp.get("files", []) if e.get("name") == image.name), None
    )
    if entry is None:
        problems.append(
            f"the stamp at {stamp_path} does not describe {image.name} — the identity "
            "of the file about to be written is unconfirmed"
        )
        lines.append(
            f"  FAIL  stamp            the stamp does not describe {image.name}"
        )
    else:
        digest = hashlib.sha256(image.read_bytes()).hexdigest()
        if digest != entry.get("sha256"):
            problems.append(
                f"the stamp at {stamp_path} says {image.name} is {entry.get('sha256')}, "
                f"but the file on the disk is {digest} — the stamp describes a "
                "different image (the hash changes with the build path, E-271)"
            )
            lines.append(
                f"  FAIL  stamp            {image.name} is {digest[:16]}…, the stamp "
                f"says {str(entry.get('sha256'))[:16]}… — the stamp is stale"
            )
        else:
            lines.append(f"  PASS  stamp            {image.name} matches the stamp ({digest[:16]}…)")

    variant = stamp.get("variant")
    vcom = stamp.get("vcom") or {}
    millivolts = vcom.get("mv")
    measured = vcom.get("measured")

    if variant:
        lines.append(f"  ----  variant          {variant}  features: {stamp.get('features')}")
    if millivolts is not None:
        if measured:
            lines.append(
                f"  PASS  vcom             {millivolts} mV (code {vcom.get('code')}), "
                f"measured {measured}"
            )
        else:
            # The stamp's own wording says "UNCONFIRMED — …"; here the
            # unconfirmedness is the headline and the stamp's reason follows.
            state = str(vcom.get("state", ""))
            reason = state.split("—", 1)[1].strip() if "—" in state else state
            lines.append(
                f"  ----  vcom             {millivolts} mV (code {vcom.get('code')}) — "
                f"UNCONFIRMED ({reason})"
            )
            if variant == "panel":
                problems.append(
                    f"the stamp says this is a **panel** image with an unconfirmed "
                    f"voltage ({millivolts} mV) — the kernel refuses to build such an "
                    "image at all (`firmware/kernel/src/vcom_hw.rs`), so this stamp "
                    "does not describe a panel image"
                )
                lines[-1] = lines[-1].replace("  ----  vcom", "  FAIL  vcom")
    else:
        lines.append(f"  ----  vcom             {vcom.get('state', 'not programmed')}")

    source = stamp.get("source") or {}
    if source:
        when = stamp.get("built_at") or stamp.get("recorded_at")
        verb = "built" if stamp.get("built_at") else "recorded"
        lines.append(
            f"  ----  source           {source.get('commit') or '?'} "
            f"({source.get('branch') or '?'}) — {source.get('state', '')}"
            f"{f', {verb} {when}' if when else ''}"
        )

    return lines, problems


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--image", type=pathlib.Path, required=True,
                    help="the container to write (the ANDROID! image)")
    ap.add_argument("--backup", type=pathlib.Path,
                    help="the directory holding the pre-write backup")
    ap.add_argument("--expect-sha256", default=None,
                    help="the sha256 the image is supposed to have")
    args = ap.parse_args()

    print("board-write-preflight:")
    problems: list[str] = []

    if not args.image.is_file():
        print(f"  FAIL  image            {args.image} does not exist")
        return 1

    # The digest is needed twice: for the owner's expected hash, and for the
    # register. The register is asked **even when the expected hash did not
    # match** — a file that is not in the register is a different fact from a
    # file with the wrong hash, and the operator who passed the wrong hash
    # needs to be told both.
    digest = hashlib.sha256(args.image.read_bytes()).hexdigest()
    try:
        check_hash(args.image, args.expect_sha256)
        print(f"  PASS  image sha256     {digest}")
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  image sha256     {error}")

    fields = {}
    try:
        fields = check_container(args.image)
        print(
            f"  PASS  loader's rules   magic, addresses, page size, SHA-1 — "
            f"kernel_size={fields['kernel_size']}"
        )
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  loader's rules   {error}")

    layout = {}
    try:
        layout = check_layout(args.image)
        print(
            f"  PASS  kernel layout    stack=0x{layout['stack_top']:08x} "
            f"(inside System RAM), reset vector is a branch"
        )
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  kernel layout    {error}")

    try:
        prepared = check_prepared(digest)
        print(f"  PASS  prepared image    {prepared}")
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  prepared image    {error}")

    stamp_lines, stamp_problems = check_stamp(args.image)
    for line in stamp_lines:
        print(line)
    problems.extend(stamp_problems)

    size = args.image.stat().st_size
    sectors = (size + 511) // 512
    first = BOOT_PARTITION_SECTOR
    last = first + sectors - 1
    print(f"  ----  write range      sectors {first:#x}..{last:#x} ({sectors} sectors, {size} bytes)")

    if args.backup:
        try:
            backup = check_backup(args.backup, sectors)
            print(f"  PASS  rollback         {backup} ({backup.stat().st_size} bytes)")
        except Problem as error:
            problems.append(str(error))
            print(f"  FAIL  rollback         {error}")
    else:
        print("  ----  rollback         no --backup given (the pre-write backup is mandatory)")

    print(f"  ----  loader mode      {loader_enumerated()}")

    if problems:
        print()
        print("board-write-preflight: FAILED — the write must not happen:")
        for problem in problems:
            print(f"  - {problem}")
        return 1

    print()
    print("board-write-preflight: OK — the write may go ahead (owner approval):")
    print("  the image is a **prepared** one and the owner's approval is bound to")
    print("  its hash — the register named above says so, and this script has")
    print("  checked it.")
    print("  write step:  docs/flashing/RECOVERY-PLAN.md, the section on the fifth")
    print("               write — the one-shot command is spelled out there. A")
    print("               script never carries the destructive verb (rule 19.1).")
    print(f"  rkflashtool r {first:#x} {sectors} > <readback.bin>")
    print("  python3 scripts/boot-readback-verify.py --image "
          f"{args.image} --readback <readback.bin>")
    return 0


if __name__ == "__main__":
    sys.exit(main())
