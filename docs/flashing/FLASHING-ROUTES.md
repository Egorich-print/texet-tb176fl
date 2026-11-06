# Flashing routes for the teXet TB-176FL
> ✅ **Correction (2026-11-03, 21:35): macOS *can* talk to the Rockchip loader —
> the missing-driver blocker is refuted.** `rkflashtool v6.1` is installed on this
> host as a **native macOS arm64 binary linked against libusb 1.0.30**
> (`/opt/homebrew/bin/rkflashtool`, `otool -L` → `libusb-1.0.0.dylib`). It binds
> the device through libusb and does **not** need the Windows `rockusb` kernel
> driver. Run without a device it reports `rkflashtool: fatal: cannot open
> device` — the tool works, there was simply nothing in MASKROM/LOADER mode.
> `scripts/rkflashtool-watch.sh` polls for the device and then runs **read-only**
> commands only (`v` chip version, `n` NAND info, `p` parameter block,
> `r <part>` partition reads). The destructive set is never invoked —
> see the canonical destructive-verbs table in this file
> (`w`,`j`,`P`,`e`,`M`,`B`,`b`).

**Short answer: no, flashing is not SD-card-only — and on a Mac the SD card
is in fact the *most* practical route.**

The vendor's official procedure is USB-on-Windows. But the device carries its
own Rockchip flasher, and the SD-card path is real. This page compares the
routes, states exactly what is proven for each, and says why macOS currently
sees nothing when the book is plugged in.

---

## 1. What the official manual actually says (VENDOR-ONLY — DO NOT RUN)

Extracted from `Обновление ПО_teXet_TB-176FL.pdf` (6 pages, the vendor's own
update guide). Translated and condensed. **Vendor steps below are transcribed
for documentation only — this project does not run `teXet FW updater.exe`, does
not install the `rockusb` driver, and does not click “Erase IDB” / “Upgrade”.**
Vendor flashing is forbidden as a project operation (see `IRREVERSIBLE-FAILURES.md`).

| Step | Instruction |
|---|---|
| 1 | Extract the vendor archive (WinRAR). |
| 2 | Run **`teXet FW updater.exe`** as administrator. It auto-loads the firmware file. |
| 3 | **Power the book off.** |
| 4 | **Press and HOLD the "enter main menu" button on the case.** |
| 5 | **Connect the book to the PC**; *then* release the button. |
| 6 | Windows finds an unknown device — install the driver from `Driver\x86\win7` (or the matching one). |
| 7 | The tool reports the device has entered **LOADER** mode → press **"Стереть IDB"** (Erase IDB). |
| 8 | Wait for the device to switch to **MASKROM** → press **"Обновить"** (Update). |
| 9 | Wait several minutes. Do not press buttons, do not disconnect the microUSB. |
| 10 | "УСПЕШНО" → disconnect → the book boots all the updates → choose a menu language. |

Two details in step 4–5 matter enormously for what I observed:

* **The book must be in LOADER mode**, which is entered by *holding a physical
  button* while plugging USB in. A book that is merely powered on and plugged
  in will present itself as a USB *mass-storage / MTP* device (or nothing at
  all), not as a Rockchip loader.
* **The device needs a driver on the host.** The vendor ships only Windows
  `rockusb` drivers.

---

## 2. Why macOS shows nothing

That is almost certainly the explanation for the empty USB bus I measured:

| Probe | Result on this Mac |
|---|---|
| `ioreg -p IOUSB` (root) | only `Netac MobileDataStar` — the Netac SSD's own bridge |
| `rkflashtool l` (Rockchip's own tool, libusb) | `cannot open device` |
| `adb devices` | empty |
| `/dev/tty.usb*`, `/dev/cu.usb*` | none |
| IOKit log | **no enumeration attempt at all** — nothing even tried |

On macOS there is **no `rockusb` driver**, and Apple's stack does not bind the
Rockchip loader itself — but **libusb does**: `rkflashtool v6.1` is installed
here as a native macOS arm64 binary linked against libusb 1.0.30, and it speaks
the same protocol. So a book in LOADER/MASKROM mode connected to this Mac is
*present
on the wire but invisible to the OS* — which is exactly consistent with the
manual's instruction to install a driver for an "unknown device".

**This is the most likely reason your connected book did not appear.** It does
not, by itself, prove the book was in the right mode.

### Getting a mac to see it

1. Put the book in **LOADER** mode: power off, hold the "enter main menu"
   button, plug USB in, release.
2. Check `ioreg -p IOUSB -w0` and `rkflashtool l`.
3. If it still does not appear, try the other USB port/cable — **many of the
   cables that ship with e-readers are charge-only** (no data lines), which
   produces exactly this symptom: power, but no device on the bus.
4. `scripts/device-watch.sh` does all of this automatically and runs the
   read-only probes the moment something shows up.

---

## 3. The four routes

### Route A — official USB on Windows *(documented by the vendor — VENDOR-ONLY, DO NOT RUN in this project)*

```
LOADER (hold button + plug in) → Erase IDB → wait for MASKROM → Update   [VENDOR FLOW — DO NOT RUN]
```

> ⚠️ **DO NOT RUN.** “Erase IDB” + “Upgrade” is the vendor's full low-level
> reflash. Recorded here as documentation only; the project never executes it.

Needs the Windows tool and the `rockusb` driver. **The only route the vendor
documents.** Also the only route with a *documented* sequence.

### Route B — the device's own RKFW flasher *(native code `VERIFIED`, trigger `UNKNOWN`)*

The system image contains **`librockchip_update_jni.so`**, the native half of
Rockchip's on-device updater:

* Java target class: **`android/rockchip/update/service/RKUpdateService`**
* Source file: `android_rockchip_update_UpdateService.cpp`
* It parses an **RKFW** header (the literal string `RKFW` is in the binary),
  reports `"Image file path : '%s'."`, `"Image version : '%s'."`, and parses
  the per-entry name/version.

So the device contains a flasher that reads **exactly the container we have**
(`teXet_TB-176FL_firmware_v1.0.img` *is* an RKFW image). The file path is
supplied from Java.

**What is *not* proven:** the Java front-end is **not in this update
package's system image** — there is no `Landroid/rockchip/update/...` DEX
string, no `SystemUpgrade` activity and no `PackageParser` in the image. The
launcher for that service therefore lives on the *installed* system (which
this update may replace), not in the package we have.

**Consequence:** if the book is running a system that includes the Rockchip
"SystemUpgrade" app, it can flash an RKFW image **by itself, from a file the
user points it at** — with no PC at all. That is the most attractive route if
it is present, and it is exactly the mechanism the SD-card route relies on.

### Route C — microSD card *(package built and verified; auto-detection `UNKNOWN`)*

The update-package manifest embedded in the image (`RKAF` at `0x2ae40`) lists
precisely the file set of an SD-card update package:

```
parameter      ../tools/parameter
misc           Image/misc.img
boot           Image/boot.img
recovery       Image/recovery.img
system         Image/system.img
backup         SELF
update.img     SELF
update-script
recover-script
```

The `recovery` partition also exists in the NAND layout, and the Rockchip
Android recovery supports updating from a card.

**The card image is built and verified by `tools/make-sdcard-update.sh`** —
see §4.

**What is *not* proven:** that the *bootloader* (as opposed to the recovery
or the on-device service) auto-detects `update.img` on the card at power-on.
The factory image contains no string suggesting a bootloader SD-update path
(the `/mnt/sdcard` hits are the Android media service, and `rockchip_update`
is the Android side). So the SD route depends on **which** of Route B or the
recovery is doing the flashing.

### Route D — ADB *(no Rockchip driver needed; macOS has ADB natively)*

If the book is running Android normally, it enumerates as an ordinary ADB
device — which macOS supports with no extra driver. From there:

* `adb sideload update.zip` (needs the recovery), or
* **Project-forbidden:** writing partitions directly (`dd` to `/dev/block/mtd*`)
  is never done. The on-device route is **read-only collection only** — no
  destructive flash of `/dev/block/mtd*`.

This is the route that needs **nothing Windows-specific**, and it is also how
the read-only facts the project wants (`/proc/iomem`, `/proc/mtd`,
`/proc/meminfo`) can be collected.

---

## 4. The SD-card image, built and verified

```bash
tools/make-sdcard-update.sh \
    research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img \
    build/tb176fl-sdcard.img
```

Produces a **189 300 224-byte raw FAT32** image containing:

| File | Size | Provenance |
|---|---|---|
| `update.img` | 162 494 052 | the factory image, byte-identical (sha256 `1804e8b4…4665c`) |
| `parameter` | 631 | extracted from the image at offset `0x57640` |
| `update-script` | 192 | compatibility stub |
| `recover-script` | 192 | compatibility stub |

Verified by mounting the produced image and re-hashing `update.img`. No
AppleDouble junk (macOS's FAT folder import adds `._*` resource forks; the
builder removes them and refuses to finish if any remain).

### Putting it on a card

> ⚠️ **DESTRUCTIVE for the card** — and flashing **OVERWRITES the device's
> flash and erases user data**. Read
> [`RECOVERY-PLAN.md`](RECOVERY-PLAN.md) first, and prefer Route D's read-only
> collection before you flash anything.

```bash
# 1. Identify the card (NOT the device's internal disk!)
diskutil list

# 2. Write the image
sudo dd if=build/tb176fl-sdcard.img of=/dev/diskX bs=4m status=progress

# 3. Eject cleanly
diskutil eject /dev/diskX
```

Then: insert the card in the book, power on, and let the device's own
update path run.

---

## 5. Recommended order of attack

1. **Collect first, flash never.** Get the book into ADB (Route D) and pull
   `/proc/iomem`, `/proc/mtd`, `/proc/cpuinfo`, the DT model and the E-Ink
   `dmesg`. That single step resolves the **RK29xx vs RK2918** question (the
   chip id), the **NAND part**, the **DRAM size** and the **register map** —
   four items that three separate sessions have failed to settle from
   software alone. `scripts/device-watch.sh` automates exactly this.
2. **Then choose a flashing route** based on what the device turns out to
   support (Route B if the SystemUpgrade app is present, Route D via ADB,
   Route C with the card image above, Route A if you have a Windows box).
3. **Never flash before the RAM-boot path works.** See
   [`RECOVERY-PLAN.md`](RECOVERY-PLAN.md).

---

## 6. Status summary

| Route | Requires | Status of the evidence |
|---|---|---|
| A — USB + Windows tool | Windows PC, vendor driver, hold-button entry | `VERIFIED` (the vendor's own manual) |
| B — the device's own flasher | the book, an RKFW file | native code `VERIFIED`; the Java trigger is **not in this package** |
| C — microSD card | a FAT32 card, the built image | the package is **built and verified**; auto-detection is `UNKNOWN` |
| D — ADB | a Mac/PC with adb, the book in Android mode | `VERIFIED` (adb is on this host); `update.zip`/raw-write steps untested |
| — USB from macOS | a `rockusb` driver for macOS | **does not exist** — this is why the bus looked empty |

---

## 7. Cross-ref

- UART pins (fixed): console `ttyS1` (115200n8n); TX = GPIO2a5
  (`uart1sout`), RX = GPIO2a4 (`uart1sin`). See
  `docs/development/HARDWARE-BRINGUP.md`.
- `IRREVERSIBLE-FAILURES.md` — what can permanently damage this device (panel,
  flash, loader) and how the project avoids each case.
- `RECOVERY-PLAN.md` — the recoverable paths, in order.
- `research/factory-firmware/extracted/PARTITION-MAP.md` — the partition map
  the factory image carries, and how it differs from the device's own.

---

## Destructive verbs — canonical table (single source of truth)

The destructive half of `rkflashtool` is **one** list, defined here. Every
other document and script references this table instead of restating it.

| Verb | Meaning | Project policy |
|---|---|---|
| `w` | write a flash partition | **FORBIDDEN** — never invoked |
| `j` | write ID blocks | **FORBIDDEN** — never invoked |
| `P` | write the parameter block | **FORBIDDEN** — never invoked |
| `e` | erase | **FORBIDDEN** — never invoked |
| `M` | write SDRAM | **FORBIDDEN** — never invoked |
| `B` | exec from SDRAM | **FORBIDDEN** — never invoked |
| `b` | reboot | **FORBIDDEN** — never invoked |

Read-only verbs (permitted for collection): `l`, `v`, `n`, `p`, `r`, `i`, `m`.
Entry helpers `l <ddr.bin>` / `L <loader.bin>` enter loader mode; treat as
write-ish to device RAM and gate behind human approval even though they do not
touch flash. See `docs/flashing/IRREVERSIBLE-FAILURES.md`.
