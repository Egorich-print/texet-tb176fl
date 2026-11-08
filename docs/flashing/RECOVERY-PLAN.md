# Recovery plan — TB-176FL

## Strategy: RAM-only first
Prefer non-destructive steps before any flash write:
1. Connect UART (ttyS1, 115200 8N1). TX = GPIO2a5 (`uart1sout`),
   RX = GPIO2a4 (`uart1sin`). Capture boot log. Confirm partition layout via
   `/proc/mtd`, `cat /proc/cmdline`, `dmesg`.
2. Use `rkdeveloptool ldr <loader>` to load the USB plug into RAM only — boots loader, no flash write. Collect device info, chip ID, flash size.
3. Optionally `rkdeveloptool rd` to read sectors / download partitions to host for backup (no writes).
4. Only if backup images captured and verified: consider `up`/flash commands — each is **DESTRUCTIVE / NOT VERIFIED ON DEVICE**, requires explicit human approval. The destructive verb set (`w`,`j`,`P`,`e`,`M`,`B`,`b`) is defined once in `FLASHING-ROUTES.md` (canonical table); none of them is ever run here.

## Brick scenarios
- Corrupt kernel/boot: boot into recovery partition; UART shows init failure → reflash kernel via LOADER/MASKROM path (official).
- Corrupt IDB/loader: device in MASKROM; the vendor reflash is
  "LOADER → Erase IDB → MASKROM → Upgrade" — **vendor-only, DO NOT RUN in
  this project** (see `FLASHING-ROUTES.md` Route A).
- Total brick: MASKROM; full reflash with factory .img.

## Evidence checklist (live device)
- UART boot log, `cat /proc/mtd`, `cat /proc/cmdline`, `dmesg`, `ls /dev/block`, flash chip ID (rkdeveloptool), bad-block count, sha256 of read-back partitions.

---

## Recovering a wedged loader (2026-11-09)

**Symptom.** The Rockchip device still enumerates (`2207:290a`), but
`rkflashtool v` times out (`rc=124`) and the loader answers nothing else.
**Cause:** an oversized or interrupted loader read — `m` accepts **only a
512-byte** read, and 1024/2048-byte reads hang the loader (`E-208`).

**There is no software way out of that state.** The loader is wedged, so
Android is not running, so `reboot bootloader` (`E-205`) is unavailable — the
only recovery is a **power cycle of the book**. (This is why every loader read
in this project is a separate short invocation, and why a long transfer is
never interrupted.)

### The automated option: a 5 V relay on the power button

A Tongling **JQC-3FF-S-Z** relay turns the power cycle into a software step.
The wiring that works:

| | |
|---|---|
| Coil | `S` / `+` / `-`: `+` from the CH341A adapter's **5 V** pin (the Mac's USB powers it), `-` to GND |
| Coil drive | **through a transistor** (S8050 / 2N2222 / 2N7002) — the CH340's I/O drives ~10 mA, the coil wants **70–90 mA**. Never connect the coil straight to an adapter pin |
| Flyback | a **diode across the coil** (1N4148 or 1N4007, cathode to `+`) — without it the back-EMF spikes back into the adapter |
| Control signal | the adapter's **DTR** line (the console uses TX/RX, so DTR/RTS are free) → 1–4.7 kΩ to the transistor's base. `termios` can toggle DTR without any new driver; a CH341A **GPIO** works too, if the module breaks the pins out |
| Contacts | **COM + NO** across the **power button's two pads** — closing the contact *is* a button press. (COM + NC would be closed while idle, i.e. a permanently held button) |
| Cycle | close for ~15 s (the factory's "hold to power off" → forced off), release ~3 s, close ~1 s (power on) |

**Why the button and not the battery.** Cutting the battery lead would work
mechanically, but it can cut power while the kernel is writing to NAND — and
that is the one thing this project must never do. The **loader** never
writes, so a forced power-off *while the loader is wedged* is safe; a forced
power-off while Android is running is not. The relay contacts (10 A) are
far above the button's current, and the coil at 5 V draws ~90 mA from the
Mac's USB — well inside the budget.

**Caveat.** This is the owner's hardware and their call: the relay is
**optional**, and every loader question so far was answered without it.

## See also

* [`FLASHING-ROUTES.md`](FLASHING-ROUTES.md) — the four ways to flash this
  device, which one the vendor documents, and how the book is brought into
  MASKROM/LOADER mode so that `rkflashtool` (libusb, native macOS) can see it.
  Diagnostic verbs and the destructive set live in its canonical table.
* `tools/make-sdcard-update.sh` — builds the FAT32 SD-card update image.
* `scripts/device-watch.sh` — watches for the device and runs the read-only
  probes (`rkflashtool v` / `n` / `p`) the moment it appears.
