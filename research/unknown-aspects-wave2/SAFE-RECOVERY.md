# SAFE-RECOVERY — Read-Only Recovery Routes and Scripts (Wave 2)
# teXet TB-176FL

Status: **research-grade, evidence-backed**. No firmware source, device state, or
recovery script was modified to produce this file. This document is a safety
inventory: which recovery routes and helper scripts are **read-only by
construction**, which are **write-capable but intentionally left unrun**, and
which verbs must never be invoked.

Confidence labels follow `research/EVIDENCE-INDEX.md`.

---

## 1. Scope and method

This file answers one question only: **does any route or script this project
uses for recovery actually write to the device?**

Method (all performed on this repository, 2026-11-06):

1. Enumerate every script under `scripts/` and `tools/` that is named for
   recovery, device watching, flashing, or flash reading, plus the routes
   described in `docs/flashing/`.
2. Read each script and classify every device-facing command it issues.
3. Run the repository's own mechanical gate plus a direct verb search.

Commands run and their observed results:

```bash
bash scripts/check-mission-rules.sh
# ==> mission rules: all checks passed
#     PASS: no destructive rkflashtool verb is invoked anywhere

grep -RnE 'rkflashtool[^\n]*\b(w|j|P|e|M|B|b)\b' \
    scripts tools crates firmware
# (no matches)

grep -RnE 'dd .*of=|/dev/(block|mtd|flash)' scripts tools
# only the read-only "dd if=/dev/mtdN ...", and a host-side card image
```

No code was edited. Exit status of `check-mission-rules.sh` was `0`.

---

## 2. Verdict

**All recovery routes and scripts in this repository are either read-only on
the device or are build/host-side operations that stop short of writing to the
device.** The device-facing verbs used are limited to:

* Rockchip LOADER/MASKROM: `l` (list), `v` (chip version), `n` (NAND info),
  `p` (parameter block), `r` (partition/sector read), `i`/`m` where used by
  the tooling (metadata).
* ADB: `cat`, `ls`, `getprop`, `dmesg`, `dd ... if=/dev/mtdN` (read only),
  `exec-out`, `reconnect` / `adb root` (adbd-side, no flash write).
* Host/macOS: `ioreg`, `diskutil`, `adb devices`, `hdiutil` (card image
  construction only), serial port reads.

No script in this repository invokes the destructive half of `rkflashtool`,
`fastboot`, or a raw write to `/dev/block/mtd*` on the target.

---

## 3. Destructive verb discipline (canonical)

Single source of truth: `docs/flashing/FLASHING-ROUTES.md`, section
"destructive verbs — canonical table". Reproduced here so this file stands
alone. **All seven are FORBIDDEN and are never invoked anywhere in the tree.**

| Verb | Meaning | Project policy |
|---|---|---|
| `w` | write a flash partition | **FORBIDDEN** — never invoked |
| `j` | write ID blocks | **FORBIDDEN** — never invoked |
| `P` | write the parameter block | **FORBIDDEN** — never invoked |
| `e` | erase | **FORBIDDEN** — never invoked |
| `M` | write SDRAM | **FORBIDDEN** — never invoked |
| `B` | exec from SDRAM | **FORBIDDEN** — never invoked |
| `b` | reboot | **FORBIDDEN** — never invoked |

Read-only (permitted for collection): `l`, `v`, `n`, `p`, `r`, `i`, `m`.

Entry helpers `l <ddr.bin>` / `L <loader.bin>` *do* push a blob into device
RAM (they enter loader mode). They do not touch flash, but they are treated as
**write-ish to device RAM** and are gated behind explicit human approval. None
of the audited scripts below invoke them.

Additional forbidden-by-policy operations that are *not* single-letter verbs,
but are equally destructive, and which this project never performs:

* vendor updater steps: "Erase IDB", "Upgrade", `teXet FW updater.exe`.
* `rkdeveloptool` upload/flash/update verbs (including `rd` when redirected
  to a write path; the read form `rd` is permitted only into a host file).
* writing a partition via `rkdeveloptool up` / `w` / `cdb` write forms.
* `dd ... of=/dev/block/mtd*` or any `dd` into a device block node.
* flashing the SD-card image to the device (Route C writes **flash + user
  data**); the image is only **built** here, never pushed.
* DDR init blobs chosen for the wrong part; no such blob is loaded from this
  tree (see `IRREVERSIBLE-FAILURES.md` F3).

---

## 4. Read-only verb set and what it permits

| Verb | What it does | Used by |
|---|---|---|
| `v` | read chip version / ID | `device-watch.sh`, `rkflashtool-watch.sh`, `tpl-watchdog.sh`, `rkflashtool-nand-hunt.py` |
| `n` | read NAND geometry and bad-block info | same |
| `p` | fetch the device's **own** parameter block | same |
| `r <part>` | read a partition by name | same |
| `r <sector> <count>` | read a sector range | `rkflashtool-nand-hunt.py`, `scan-flash-waveform.py` |
| `l` | list devices on the bus (no write) | `device-watch.sh` `detect_rkflashtool()` |
| ADB reads | `cat /proc/*`, `dmesg`, `getprop`, `dd if=/dev/mtdN` | `adb-snapshot.py`, `device-watch.sh` |

Every file written by these scripts lands under `research/device/` on the
**host**. None is sent back to the device.

---

## 5. Audited recovery routes

From `docs/flashing/FLASHING-ROUTES.md`.

| Route | Name | Device writes in this project? | Status of evidence | Notes |
|---|---|---|---|---|
| A | official USB on Windows | **FORBIDDEN in this project** (vendor "Erase IDB" + "Upgrade") | `VERIFIED` as vendor docs; transcribed only | Never run. Needs Windows + `rockusb`. |
| B | device's own `RKUpdateService` | none performed; the Java trigger is **not** in the package we have | native code `VERIFIED`; trigger `UNKNOWN` | Attractive only if the SystemUpgrade app is present on the installed system. |
| C | microSD card image | **build only**; the card write (`dd … of=/dev/diskX`) is a deliberate operator step, and flashing overwrites flash + user data | package **built and verified** (sha256 `1804e8b4…4665c`); auto-detection `UNKNOWN` | `tools/make-sdcard-update.sh` only reads the factory image. |
| D | ADB sideload / facts | **read-only collection verified**; sideload / raw writes on partitions are forbidden | `VERIFIED` (adb present on host) | The route this project actually uses for recovery collection. |

Recovery planning (`docs/flashing/RECOVERY-PLAN.md`) is RAM-first: UART
capture → `rkdeveloptool ldr` (RAM load, no flash write) → `rd` read sectors →
only after verified backups, consider flash. Every step before the final
"consider" is read (or RAM-only) and is the only part this safety file covers.

---

## 6. Audited scripts (read-based)

| Script | Device-facing commands | Verdict |
|---|---|---|
| `scripts/device-watch.sh` | `rkflashtool v/n/p/r`, ADB `getprop/cat`, USB probe | read-only |
| `scripts/rkflashtool-watch.sh` | `rkflashtool v/n/p/r` | read-only |
| `scripts/tpl-watchdog.sh` | `rkflashtool v/n/p`, `adb devices/getprop`, USB probe | read-only |
| `scripts/rkflashtool-nand-hunt.py` | `rkflashtool v/n/p`, `r <part>` and `r <sector> <count>` | read-only (partition scan + magic hunt) |
| `scripts/scan-flash-waveform.py` | `rkflashtool r <sector> <count>` only | read-only (bounded chunk scan) |
| `scripts/adb-snapshot.py` | ADB `cat /proc/*`, `dd if=/dev/mtdN` read, `adb root`/`reconnect` | read-only (verification + collection) |
| `scripts/adb-summarize.py` | none (post-processes captures) | host-only |
| `scripts/usb-mode-watch.py` | `ioreg` USB tree read only | read-only |
| `scripts/uart-console-watch.py` / `scripts/uart-console.sh` | serial port reads (`--poke` writes one `\r` to an existing console, documented as optional and harmless) | read-only on the wire; `--poke` is an explicit opt-in |
| `scripts/uart-sweep.py`, `scripts/uart-loopback.py` | serial reads / loopback tests | read-only |
| `scripts/lan-dhcp-watch.py` | network observation | read-only |
| `tools/make-sdcard-update.sh` | reads factory image, builds FAT32 card image on host | host-side build only; does **not** touch the device |
| `tools/firmware-extract/extract_firmware.py` | reads `SRC-IMG` | host-side extraction only |

`rkflashtool l` (list) is used only for presence detection and writes nothing.
None of the above calls `w/j/P/e/M/B/b` or any upload/flash verb.

---

## 7. Scripts that are *not* in scope here

These are not recovery routes but touch the device indirectly; they are
read-only too, but are listed separately to keep the recovery scope honest:

* `tools/macos-tpl-listener/tpl-listener.m` — USB enumeration listener
  (IOKit reads only).
* `scripts/arm-detectors.sh` — static analysis of images.
* `tools/kernel-recover/*.py` — offline analysis of extracted firmware.

They contain no device writes.

---

## 8. Residual risks / unknowns (explicitly not closed)

* Whether the panel or DDR can be damaged by a read path: the read paths do
  not drive rails or clocks, so no damage is expected; this is
  `INFERRED`, not measured.
* Route C's auto-detection and Route B's Java trigger remain `UNKNOWN`; no
  script in this repo exercises them, by design.
* `--poke` in the UART watcher sends a carriage return; it is opt-in and
  targets a console that is already alive. Do not use it as a generic
  "wake" tool.
* Card writing (`sudo dd if=… of=/dev/diskX`) is operator-performed and
  outside repository control; the repo only provides the image and repeatedly
  labels it destructive.

## Cross-ref

* `docs/flashing/FLASHING-ROUTES.md` — routes A–D and the canonical verb table.
* `docs/flashing/RECOVERY-PLAN.md` — RAM-first strategy.
* `docs/flashing/IRREVERSIBLE-FAILURES.md` — permanent-damage modes.
* `scripts/check-mission-rules.sh` — mechanical enforcement of the same rules.
