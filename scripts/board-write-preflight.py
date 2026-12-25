#!/usr/bin/env python3
"""Check everything about a boot-image write *before* the write happens.

Why this exists
---------------

The write is **one-shot**: the write verb may be used once per approved
image, and the fourth write taught the project what that costs when one thing
is wrong — the image went in perfectly (byte-for-byte read-back), the loader
verified it and jumped, and the board said nothing for ever. The cause was the
image's **link base**: it had been linked with the QEMU model's script, so the
kernel's stack pointer pointed outside DRAM and the first store stalled the CPU
on the bus (`E-266`, `research/boot/BOARD-LINK-BASE.md`).

That class of defect is now caught by the build (`scripts/build-board-image.sh`
and `scripts/ram-boot-image.py --board`). This script checks the **other**
half of the same problem: that the *file about to be written* is the file
that was checked, that it is what the loader will accept, and that the
rollback is on disk.

It **never writes**: it only reads the image and the backup, and prints the
exact commands. The write itself stays a deliberate command, in
`docs/flashing/RECOVERY-PLAN.md`.

**Who approves it.** Until 2026-11-12 the approval was **the owner's alone**.
The owner lifted that gate on 2026-11-12 — the write and its approval are now
the **agent's**, under the standing authorisation in
`research/device/write-authorisation.json`. What replaces the human checkpoint
is not a habit but four machine-checked conditions, all of which must hold: the
file is registered with its exact sha256, a preflight passed against a live
read-back of the board's current bytes, a backup of the partition as it is now
exists with its own sha256, and after the write a read-back plus the loader's
own verification passed. ⇒ the agent's approval is accepted **only** when the
registry entry carries the standing authorisation (by id and day) **and** the
approval is bound to the exact sha256 — a rebuild hashes differently and needs
a new approval (`E-271`). The owner's own approval of a specific image still
stands: the delegation adds a second way in, it does not withdraw the first.

    python3 scripts/board-write-preflight.py \
        --image ~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin \
        --backup ~/backups/2026-11-10-nand-boot-write-board5 \
        --expect-sha256 b632d4a8…

    python3 scripts/board-write-preflight.py --self-test

Exit code 0 = everything checked out; 1 = something is wrong and the write
must not happen; 2 = usage error.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import pathlib
import re
import struct
import sys
import tempfile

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
# approval for each of them (`E-271`).
ROOT = pathlib.Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "research/device/prepared-images.json"

# The standing authorisation the **agent's** approval rests on: the owner's
# words of 2026-11-12, lifted from the owner-gate and made a file (E-352).
AUTHORISATION = ROOT / "research/device/write-authorisation.json"

# The two approvers this project recognises. The owner's own word on a
# specific image still stands; the agent's own approval is accepted **only**
# under the standing authorisation above.
OWNER = "the owner"
AGENT = "the agent"

# A day has to be named, so that a claim can be traced back to the session it
# was made in (`E-335` — the same rule the voltage's provenance obeys).
DAY = re.compile(r"^\d{4}-\d{2}-\d{2}\b")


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


def load_authorisation(path: pathlib.Path = AUTHORISATION) -> dict:
    """The standing authorisation the **agent's** approval rests on.

    It is a file in the repository, not a habit: the owner's words of
    2026-11-12 lifted the owner-gate, and the agent's approval is accepted
    only when it names this authorisation. ⇒ if the file is not there, or is
    not dated, the agent cannot approve a write by itself — and the preflight
    says so rather than accepting an approval that rests on nothing.

    The date has to be a **day** (`E-335`): a decision that cannot be traced
    back to the session it was taken in is a claim without a witness.
    """
    if not path.is_file():
        raise Problem(
            f"the standing authorisation is not in the repository ({path}) — the agent "
            "approves a write under the owner's authorisation of 2026-11-12, and that "
            "authorisation has to be a file before it can carry one"
        )
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        raise Problem(f"the standing authorisation cannot be read: {error}") from error
    if not isinstance(data, dict):
        raise Problem("the standing authorisation is not a record of one")
    for field in ("id", "date", "by", "scope", "conditions"):
        if not data.get(field):
            raise Problem(
                f"the standing authorisation has no {field} — it cannot carry a write "
                "without saying what it authorises"
            )
    if not DAY.match(str(data.get("date", ""))):
        raise Problem(
            f"the standing authorisation's date is {data.get('date')!r}, not a day — it "
            "must begin with YYYY-MM-DD, so that it can be traced back to the session "
            "it was given in (E-335)"
        )
    return data


def check_standing_authorisation(approval: dict, path: pathlib.Path = AUTHORISATION) -> str:
    """The agent's approval must **name** the authorisation it rests on.

    Two ways to be wrong, and they are told apart:

    * the approval names no authorisation at all — the agent approved on its
      own authority, which is not what the owner delegated;
    * the approval names an authorisation that is **not the one on file** —
      a stale id, or a day that is not the authorisation's day.
    """
    reference = approval.get("standing_authorisation")
    if not reference:
        raise Problem(
            "the approval is the agent's but names no standing authorisation — the "
            "agent approves under the owner's authorisation of 2026-11-12, and the "
            "approval has to say which one (its id, and its day)"
        )
    if isinstance(reference, str):
        wanted_id, wanted_date = reference, None
    elif isinstance(reference, dict):
        wanted_id, wanted_date = reference.get("id"), reference.get("date")
    else:
        raise Problem(
            "the approval's standing authorisation is neither a name nor a record of one"
        )
    if not wanted_id:
        raise Problem("the approval's standing authorisation names no id")

    authorisation = load_authorisation(path)
    if wanted_id != authorisation.get("id"):
        raise Problem(
            f"the approval rests on the standing authorisation {wanted_id!r}, and the "
            f"repository holds {authorisation.get('id')!r} — the agent's approval must "
            "rest on the authorisation that is actually on file"
        )
    if wanted_date and wanted_date != authorisation.get("date"):
        raise Problem(
            f"the approval names the standing authorisation of {wanted_date}, and the "
            f"one on file is of {authorisation.get('date')}"
        )
    return f"{authorisation.get('id')} of {authorisation.get('date')}"


def resolve(digest: str, manifest: pathlib.Path) -> tuple[dict, dict]:
    """The register's entry this hash is about, and the approval bound to it.

    The register is `research/device/prepared-images.json`, and an approval is
    bound to a **hash** (`E-271`: the hash changes with the build path, so the
    approved thing is the archived *file*, not the recipe). So the hash is the
    identity to look for, and the refusals are different facts — which is why
    they are told apart here rather than collapsed into one "not approved":

    * the image is **not in the register at all** — it was never prepared;
    * it is in the register, but no approval names **this** hash — nobody
      approved this build;
    * it is in the register and an entry says `approved`, but the approval is
      bound to **another hash** — the image was rebuilt, and a rebuild hashes
      differently (`E-271`).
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

    # The entries this hash is about: either the stamp describes it, or an
    # approval names it.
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
            "and registered, and an approval is bound to its hash (E-271)"
        )

    # An approval on **this** hash.
    exact = [entry for entry in about if approval_of(entry).get("sha256") == digest]
    if exact:
        return exact[0], approval_of(exact[0])

    # No approval names this hash. Two different facts can explain that, and
    # they need different answers.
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
            "was rebuilt, and a rebuild hashes differently (E-271): the approval "
            "covers the archived file, not the recipe"
        )
    raise Problem(
        f"the image (sha256 {digest}) is registered as {ids}, but no approval is bound "
        "to this hash — the approval is for another build of it, and a rebuild "
        "hashes differently (E-271)"
    )


def describe_approval(
    entry: dict,
    approval: dict,
    authorisation: pathlib.Path = AUTHORISATION,
) -> str:
    """The approval's own account: who gave it, and on what it rests.

    Two approvers this project recognises, and no others:

    * **the owner** — the owner's own word on these bytes. It still stands:
      the delegation of 2026-11-12 adds a second way in, it does not withdraw
      the first.
    * **the agent** — accepted **only** under the standing authorisation, and
      **only** bound to the exact hash (`E-271`).

    Anything else carries no write, and the refusal says why.
    """
    who = approval.get("by")
    when = approval.get("date", "an unstated day")
    name = entry.get("id", "?")
    if who == AGENT:
        standing = check_standing_authorisation(approval, authorisation)
        return (
            f"{name} — approved {when} by {who}, under the standing authorisation "
            f"{standing}"
        )
    if who == OWNER:
        return f"{name} — approved {when} by {who}"
    if not who:
        raise Problem(
            f"the approval of {name} names nobody — an approval has to say who gave it"
        )
    raise Problem(
        f"the approval of {name} names {who!r} — the only approvers this project "
        f"recognises are {OWNER!r} (the owner's own word on these bytes) and {AGENT!r} "
        "(under the standing authorisation of 2026-11-12); an approval by anybody "
        "else carries no write"
    )


def check_prepared(
    digest: str,
    manifest: pathlib.Path = MANIFEST,
    authorisation: pathlib.Path = AUTHORISATION,
) -> str:
    """The image must be a **prepared** one, and it must carry a standing approval.

    Every other check here is the image's own account of itself: the loader's
    rules, the kernel's layout, the stamp beside it — the stamp included, since
    it is written by the same build that writes the image. None of them is the
    project's **register** of what may be written. ⇒ an image built a moment
    ago, or one nobody approved, could satisfy every one of them, and the
    rule "the flash is only written from a prepared image" would be a habit
    rather than a mechanism.

    Two questions, and they are separate:

    * **may this be written?** — the entry's status has to be `approved`;
    * **is the approval good?** — the approver has to be one this project
      recognises, and the agent's approval has to rest on the standing
      authorisation (`research/device/write-authorisation.json`) and be bound
      to this exact hash.

    The status matters as much as the hash: `approved` is the only status that
    means "these bytes may go on the board"; `written` says they were written
    once (and are the ones the board holds now), and `superseded` says a later
    image replaced them.
    """
    entry, approval = resolve(digest, manifest)
    status = entry.get("status")
    if status != "approved":
        raise Problem(
            f"the image (sha256 {digest}) is registered as {entry.get('id', '?')} with "
            f"the status {status!r} — only an **approved** image may be written; "
            "'written' says it was written once, 'superseded' says a later image "
            "replaced it, and the approval has to be given again"
        )
    return describe_approval(entry, approval, authorisation)


def check_record(
    digest: str,
    manifest: pathlib.Path = MANIFEST,
    authorisation: pathlib.Path = AUTHORISATION,
) -> str:
    """The **record** of a write that has already happened.

    The other question, and it is a real one: tonight's factory restore was
    written (2026-11-12) by the agent under the standing authorisation, and
    the register says `written`. ⇒ the file on the disk is the one the board
    holds, and the preflight's job is to say whether the **record** of that
    write is complete — the approval is good, the hash is the one that was
    written, and the entry carries the read-back and the loader's own
    verdict.

    This never authorises a write: it checks the record of one that happened.
    """
    entry, approval = resolve(digest, manifest)
    status = entry.get("status")
    if status != "written":
        raise Problem(
            f"the image (sha256 {digest}) is registered as {entry.get('id', '?')} with "
            f"the status {status!r} — the record of a write that happened is registered "
            "as **written**, with the day it was written on"
        )
    described = describe_approval(entry, approval, authorisation)
    write = (entry.get("stamp") or {}).get("write") or {}
    readback = write.get("readback") or {}
    loader_digest = str(write.get("loader_digest", ""))
    if not readback.get("sha256"):
        raise Problem(
            f"the record of {entry.get('id', '?')} carries no read-back — a write that "
            "happened is only on record when the board's own bytes after it are, with "
            "their hash"
        )
    if not loader_digest:
        raise Problem(
            f"the record of {entry.get('id', '?')} carries no loader digest — the "
            "loader computes one over the board's bytes, and it is the verdict the "
            "write is judged by"
        )
    return (
        f"{described} — written {entry.get('written') or 'on an unstated day'}; the "
        f"read-back is {readback.get('sha256')} and the loader's own digest is "
        f"{loader_digest}"
    )


def check_container(path: pathlib.Path) -> dict:
    """The loader's own rules, applied to this exact file."""
    make = load_sibling("make-boot-image.py")
    data = path.read_bytes()
    try:
        checks = make.loader_check(data)
    except make.ContainerError as error:
        # A **prefix** of a container — the factory restore writes one, 2 MiB
        # of the factory's own 16 MiB image — cannot be asked the loader's
        # rules: they are asked of the **reconstructed** container, on the
        # board's own bytes (`scripts/factory-boot-preflight.py --readback`).
        # Before this, the exception escaped and the preflight died with a
        # traceback instead of reporting the file it was asked about.
        raise Problem(
            f"the file is not a whole container — {error}. A prefix of a container "
            "cannot be asked the loader's rules on its own: they are asked of the "
            "reconstructed container, over the board's current bytes "
            "(scripts/factory-boot-preflight.py --readback …)"
        ) from error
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
    candidates = [c for c in backup.glob("*.bin") if c.is_file()]
    if len(candidates) != 1 or candidates[0].stat().st_size != 16 * 1024 * 1024:
        raise Problem("only a single full 16 MiB boot backup covers the partition and its tail")
    if not 0 < sectors <= 32768:
        raise Problem("write outside boot partition")
    return candidates[0]



def usb_tree_says_loader(tree: str) -> str:
    """What a USB tree listing says about the loader — without a device.

    Split out of :func:`loader_enumerated` so that the answer can be asked of
    a **synthetic** tree. The check said "no loader" while the loader was
    answering `rkflashtool n` with a flash id, because the tool it read
    prints nothing at all on this macOS (`E-399`); a detector that has never
    been seen to fire is not a detector.
    """
    if not tree.strip():
        return "unknown (the USB tree came back empty)"
    for needle in ('"idVendor" = 8711', "0x2207", "Rockchip"):
        if needle in tree:
            return f"yes (found {needle!r} in the USB tree)"
    return "no (no 8711/0x2207/Rockchip in the USB tree)"


def loader_enumerated() -> str:
    """Is the board in loader mode right now? (reported, not fatal)

    Read through `ioreg`, **not** `system_profiler`: on macOS 27 the latter
    printed nothing at all for this machine, so this line said "no loader"
    while the loader was answering `rkflashtool n` with a flash id — a check
    that cannot see must not sound sure (`E-399`). `ioreg -p IOUSB` lists
    the device, and the Rockchip vendor id is `0x2207` — the decimal
    `8711` that ioreg prints.
    """
    try:
        import subprocess

        out = subprocess.run(
            ["ioreg", "-p", "IOUSB", "-l", "-w", "0"], capture_output=True, text=True, timeout=20
        ).stdout
    except Exception:  # noqa: BLE001 - the report is best effort
        return "unknown (could not query the USB tree)"
    return usb_tree_says_loader(out)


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
        elif vcom.get("source"):
            # A **traced** voltage — not a meter reading, but a value whose
            # provenance is named (the factory's own held register, read on
            # this board). The kernel accepts it for a panel image
            # (`vcom_hw.rs`), and this preflight accepts the same one.
            lines.append(
                f"  PASS  vcom             {millivolts} mV (code {vcom.get('code')}), "
                f"FROM {vcom.get('source')} — not a measurement of the rail"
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


def self_test() -> int:
    """The rule, asked of the states it must refuse.

    A check that has never been seen to fire is not a check (`E-313`), so
    this asks the approval rule of the states it must refuse — and of one it
    must accept, so that the rule cannot be satisfied by refusing everything:

    * the agent's approval **under** the standing authorisation → accepted;
    * the agent's approval with **no** standing authorisation → refused;
    * the agent's approval under an authorisation that is **not on file** →
      refused;
    * an approval by an **unknown** approver → refused;
    * an approval bound to **another hash** → refused;
    * a file that is **not in the register** → refused;
    * the **owner's** own approval → still accepted (the delegation of
      2026-11-12 adds a second way in, it does not withdraw the first);
    * the repository's own standing authorisation → present and dated.

    No device, no flash, no write: everything is synthesised here.
    """
    failures: list[str] = []

    def check(name: str, ok: bool, detail: str = "") -> None:
        if ok:
            print(f"  PASS: {name}")
        else:
            failures.append(f"{name}{': ' + detail if detail else ''}")
            print(f"  FAIL: {name}" + (f" — {detail}" if detail else ""))

    def expect_refusal(name: str, needle: str, call) -> None:
        try:
            call()
        except Problem as error:
            check(name, needle.lower() in str(error).lower(), f"the reason was: {error}")
            return
        check(name, False, "the rule accepted what it must refuse")

    # The repository's own standing authorisation has to be there, and dated:
    # the agent's approval rests on it, and a file that is not there cannot
    # carry a write.
    try:
        own = load_authorisation()
        check("the repository's own standing authorisation is present and dated", True)
        print(f"        {own.get('id')} of {own.get('date')}")
    except Problem as error:
        check("the repository's own standing authorisation is present and dated", False, str(error))

    with tempfile.TemporaryDirectory() as scratch:
        root = pathlib.Path(scratch)
        authorisation = root / "write-authorisation.json"
        authorisation.write_text(
            json.dumps(
                {
                    "schema": 1,
                    "id": "write-authorisation-2026-11-12",
                    "date": "2026-11-12",
                    "by": AGENT,
                    "authorised_by": OWNER,
                    "scope": "the write of an image into the boot partition, and its approval",
                    "conditions": [
                        "registered with its exact sha256",
                        "a preflight against a live read-back",
                        "a backup of the partition",
                        "a read-back and the loader's own verification",
                    ],
                },
                indent=2,
            ),
            encoding="utf-8",
        )

        good = "b" * 64
        other = "c" * 64

        def register_for(image_id: str, digest: str, approval: dict, status: str = "approved",
                         files: list | None = None) -> pathlib.Path:
            path = root / f"register-{image_id}.json"
            path.write_text(
                json.dumps(
                    {
                        "schema": 1,
                        "status_vocabulary": ["prepared", "approved", "written", "superseded"],
                        "images": [
                            {
                                "id": image_id,
                                "status": status,
                                "approval": approval,
                                "stamp": {
                                    "files": files or [{"name": "our-boot.bin", "sha256": digest}]
                                },
                            }
                        ],
                    },
                    indent=2,
                ),
                encoding="utf-8",
            )
            return path

        standing = {"id": "write-authorisation-2026-11-12", "date": "2026-11-12"}
        agent_approval = {
            "date": "2026-11-12",
            "by": AGENT,
            "sha256": good,
            "standing_authorisation": standing,
            "scope": "the write of this file",
        }

        register = register_for("agent-approved", good, agent_approval)
        try:
            described = check_prepared(good, register, authorisation)
            check(
                "the agent's approval under the standing authorisation is accepted",
                "standing authorisation" in described,
                described,
            )
        except Problem as error:
            check("the agent's approval under the standing authorisation is accepted", False, str(error))

        without = {key: value for key, value in agent_approval.items()
                   if key != "standing_authorisation"}
        register = register_for("agent-without-authorisation", good, without)
        expect_refusal(
            "the agent's approval with no standing authorisation is refused",
            "standing authorisation",
            lambda: check_prepared(good, register, authorisation),
        )

        stale = dict(agent_approval)
        stale["standing_authorisation"] = {"id": "write-authorisation-1999-01-01",
                                           "date": "1999-01-01"}
        register = register_for("agent-other-authorisation", good, stale)
        expect_refusal(
            "the agent's approval under another authorisation is refused",
            "standing authorisation",
            lambda: check_prepared(good, register, authorisation),
        )

        unknown = dict(agent_approval)
        unknown["by"] = "the cat"
        register = register_for("unknown-approver", good, unknown)
        expect_refusal(
            "an approval by an unknown approver is refused",
            "only approvers",
            lambda: check_prepared(good, register, authorisation),
        )

        register = register_for(
            "bound-to-another-hash",
            good,
            {"date": "2026-11-12", "by": OWNER, "sha256": other, "scope": "that file"},
        )
        expect_refusal(
            "an approval bound to another hash is refused",
            "bound to another hash",
            lambda: check_prepared(good, register, authorisation),
        )

        register = register_for(
            "owner-approved",
            good,
            {"date": "2026-11-12", "by": OWNER, "sha256": good, "scope": "the write of this file"},
        )
        try:
            described = check_prepared(good, register, authorisation)
            check("the owner's own approval is still accepted", OWNER in described, described)
        except Problem as error:
            check("the owner's own approval is still accepted", False, str(error))

        register = register_for(
            "unregistered",
            good,
            {"date": "2026-11-12", "by": AGENT, "sha256": good,
             "standing_authorisation": standing, "scope": "the write of this file"},
        )
        expect_refusal(
            "a file that is not in the register is refused",
            "not in the register",
            lambda: check_prepared("f" * 64, register, authorisation),
        )

        # And the standing authorisation itself: an approval that rests on a
        # file that is not there rests on nothing.
        expect_refusal(
            "an agent's approval with no standing authorisation on file is refused",
            "not in the repository",
            lambda: check_prepared(good, register, root / "no-such-authorisation.json"),
        )

        # And the **record** of a write that happened: it has to carry the
        # read-back and the loader's own verdict, or it is not a record.
        written = {
            "schema": 1,
            "status_vocabulary": ["prepared", "approved", "written", "superseded"],
            "images": [
                {
                    "id": "written-one",
                    "status": "written",
                    "written": "2026-11-12",
                    "approval": dict(agent_approval),
                    "stamp": {
                        "files": [{"name": "our-boot.bin", "sha256": good}],
                        "write": {
                            "readback": {"sha256": "d" * 64},
                            "loader_digest": "1c58b3d5fcecb4329b9b1a099be7e45721bf8a68",
                        },
                    },
                }
            ],
        }
        path = root / "register-written.json"
        path.write_text(json.dumps(written, indent=2), encoding="utf-8")
        try:
            described = check_record(good, path, authorisation)
            check("the record of a write that happened is accepted", "written 2026-11-12" in described,
                  described)
        except Problem as error:
            check("the record of a write that happened is accepted", False, str(error))

        without_readback = json.loads(json.dumps(written))
        del without_readback["images"][0]["stamp"]["write"]["readback"]
        path = root / "register-written-no-readback.json"
        path.write_text(json.dumps(without_readback, indent=2), encoding="utf-8")
        expect_refusal(
            "a record without the read-back is refused",
            "read-back",
            lambda: check_record(good, path, authorisation),
        )

    # The loader check reads the USB tree, and it must be able to say
    # **yes**: it said "no" for a whole visit because the tool it read prints
    # nothing here (`E-399`). Both directions are asked of a synthetic tree.
    loader_yes = usb_tree_says_loader('    "idVendor" = 8711\n')
    loader_no = usb_tree_says_loader('    "idVendor" = 6790\n')
    loader_blank = usb_tree_says_loader("  \n")
    check("the loader check accepts a Rockchip vendor id", loader_yes.startswith("yes"), loader_yes)
    check("the loader check refuses a tree without one", loader_no.startswith("no"), loader_no)
    check("the loader check says unknown for an empty tree",
          loader_blank.startswith("unknown"), loader_blank)

    print()
    if failures:
        print(f"board-write-preflight self-test: FAILED — {len(failures)} check(s) failed")
        for failure in failures:
            print(f"  - {failure}")
        return 1
    print("board-write-preflight self-test: all checks passed")
    print("  the agent's approval is accepted only under the standing authorisation,")
    print("  and every way of not having one is refused (E-352).")
    return 0


def check_hold(register: pathlib.Path = MANIFEST) -> None:
    images = json.loads(register.read_text(encoding="utf-8"))["images"]
    if not isinstance(images, list) or not images:
        raise Problem("empty or invalid register")
    for entry in images:
        if re.match(r"^\s*HOLD\b", entry.get("status_note", "")):
            raise Problem(f"HOLD: {entry['id']} — stay in loader")


def capture_live(path: pathlib.Path, original: bytes) -> None:
    """Never accept a caller-supplied dump as evidence of freshness."""
    import subprocess

    check_hold()
    if len(original) != 16 * 1024 * 1024:
        raise Problem("need a full 16 MiB backup")
    try:
        with path.open("xb") as output:
            subprocess.run(["rkflashtool", "r", hex(BOOT_PARTITION_SECTOR), "32768"],
                           stdout=output, timeout=300, check=True)
        if path.read_bytes() != original:
            raise Problem("fresh --live read differs from backup or is incomplete")
    except (OSError, subprocess.SubprocessError) as error:
        raise Problem(f"cannot capture fresh --live at {path}: {error}") from error


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--image", type=pathlib.Path,
                    help="the container to write (the ANDROID! image)")
    ap.add_argument("--backup", type=pathlib.Path,
                    help="the directory holding the pre-write backup")
    ap.add_argument("--expect-sha256", default=None,
                    help="the sha256 the image is supposed to have")
    ap.add_argument("--verify-written", action="store_true",
                    help=("check the RECORD of a write that has already happened "
                          "(the register's status is 'written') instead of asking "
                          "whether a write may go ahead"))
    ap.add_argument("--self-test", action="store_true",
                    help="prove the rule can refuse (no image, no device)")
    ap.add_argument("--check-hold", action="store_true", help="offline interlock only")
    ap.add_argument("--live", type=pathlib.Path, help="new output path for the independent full boot read")
    ap.add_argument("--capture-live", action="store_true", help="explicitly request a fresh loader read")
    args = ap.parse_args()
    if args.check_hold:
        try:
            check_hold()
        except Problem as error:
            print(error, file=sys.stderr)
            return 1
        return 0

    if args.self_test:
        return self_test()

    if not args.image:
        ap.print_help()
        return 2

    print("board-write-preflight:")
    problems: list[str] = []

    if not args.image.is_file():
        print(f"  FAIL  image            {args.image} does not exist")
        return 1

    # The digest is needed twice: for the expected hash, and for the register.
    # The register is asked **even when the expected hash did not match** — a
    # file that is not in the register is a different fact from a file with the
    # wrong hash, and the operator who passed the wrong hash needs to be told
    # both.
    digest = hashlib.sha256(args.image.read_bytes()).hexdigest()
    try:
        check_hash(args.image, args.expect_sha256)
        print(f"  PASS  image sha256     {digest}")
    except Problem as error:
        problems.append(str(error))
        print(f"  FAIL  image sha256     {error}")

    if args.verify_written:
        # The record of a write that happened: the file is the one the board
        # holds, and the register says so — with the read-back and the
        # loader's own verdict. The container's own questions are not asked
        # here: the file on the disk may be a **prefix** of a container (the
        # factory restore's is), and those questions belong to the preflight
        # that asked them against the board's bytes.
        try:
            record = check_record(digest)
            print(f"  PASS  written record   {record}")
        except Problem as error:
            problems.append(str(error))
            print(f"  FAIL  written record   {error}")

        if problems:
            print()
            print("board-write-preflight: FAILED — the record does not hold:")
            for problem in problems:
                print(f"  - {problem}")
            return 1

        print()
        print("board-write-preflight: OK — the write is on record and verified:")
        print("  the file is registered with its exact hash, the approval on it")
        print("  stands, and the record carries the read-back and the loader's")
        print("  own digest. This is NOT a licence to write it again: the bytes")
        print("  are the ones the board holds now.")
        return 0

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
    try:
        check_hold()
    except Problem as error:
        problems.append(str(error))
    if size % 16384:
        problems.append("image must contain whole 16 KiB transfers")
    sectors = (size + 511) // 512
    first = BOOT_PARTITION_SECTOR
    last = first + sectors - 1
    print(f"  ----  write range      sectors {first:#x}..{last:#x} ({sectors} sectors, {size} bytes)")

    if args.backup:
        try:
            backup = check_backup(args.backup, sectors)
            original = backup.read_bytes()
            before_sha = hashlib.sha256(original).hexdigest()
            record = args.backup / "BACKUP.txt"
            if not record.is_file() or f"SHA-256: {before_sha}" not in record.read_text().splitlines():
                raise Problem("backup does not match the recorded SHA-256")
            if not args.live or not args.capture_live:
                raise Problem("need --capture-live and a new --live output path")
            if problems:
                raise Problem("live read skipped: earlier checks failed")
            capture_live(args.live, original)
            print(f"  PASS  backup and live  {backup} --live {args.live} SHA-256: {before_sha}")
        except Problem as error:
            problems.append(str(error))
            print(f"  FAIL  rollback         {error}")
    else:
        problems.append("--backup is mandatory: supply a fresh full boot read-back")

    if not problems:
        print(f"  ----  loader mode      {loader_enumerated()}")

    if problems:
        print()
        print("board-write-preflight: FAILED — the write must not happen:")
        for problem in problems:
            print(f"  - {problem}")
        return 1

    print()
    print("board-write-preflight: OK — the write may go ahead:")
    print("  the image is a **prepared** one, its status is `approved`, and the")
    print("  approval on it stands — the register named above says so, and this")
    print("  script has checked it. Since 2026-11-12 that approval may be the")
    print("  agent's own, under the standing authorisation in")
    print("  research/device/write-authorisation.json (E-352); the owner's own")
    print("  approval of a specific image still stands as well.")
    print("  Follow docs/handoff-qwen/BENCH.md; read all 32768 boot sectors after writing.")
    print(f"  Verify with --loader-digest --boot-before {backup} --before-sha256 {before_sha} --image-sha256 {digest}")

    return 0


if __name__ == "__main__":
    sys.exit(main())
