# Bring-up runbook — the physical session, step by step

**Everything below is one owner action plus a few minutes of waiting.** The
machine does the rest: the collectors are already armed and will capture,
decode and summarise without further input.

The goal of the session is to answer the questions that software cannot:
this reader's own copy of the E-Ink waveform, the panel's pixel format as the
running system reports it, and the live `/proc` maps of this board.

---

## 0. Current state (measured 2026-11-04)

The USB side is **already correct** — nothing needs replugging for the
topology:

* the book enumerates on the Mac's **own root hub**, with **no hub in the
  path**: `AppleT8142USBXHCI@03000000` → `teXet@03100000`, as the Rockchip
  ADB gadget (`0bb4:0c02`);
* the Samsung tablet and the FT232R adapter are behind a separate hub
  (`USB2.0 HUB@00100000`) and are not in the book's path;
* the host's adb server finds the tablet but **not** the book: `adb devices`
  lists only the tablet, `adb -s 0123456789ABCDEF get-state` answers
  *"device not found"*, and the same holds after `adb reconnect` and after
  killing and restarting the adb server;
* and, measured **below** the adb client and the adb server, with
  `research/device/probes/adb-handshake/`:

  ```text
  found 0bb4:0c02    bus 3 device 1
  bulk in=0x83 out=0x04
  sent CNXN: -5 bytes written
  the write did not complete — the device is not reading its endpoint
  ```

  The book **does** expose the ADB bulk endpoints, so it is in ADB mode —
  and the very first write to it times out after five seconds. The failure
  is inside the device: its adbd is not servicing its endpoint.

So the gadget enumerates and its adbd does not answer — the failure is on
the **device's** side, and no host-side action reaches it. What is left is
the one thing only a hand can do: **a real power cycle**, so the factory
kernel's adbd comes up with its 10–20 second window.

The raw measurement matters because it rules out the alternatives. "The
device is not in the list" is ambiguous — it could be the cable, the port,
the hub, or the adb server's state. "The device exposes the bulk
endpoints and the first write times out" is not: the cable, the port and
the host's stack are all demonstrably fine, and the dead thing is on the
other end of the wire.

Both collectors are armed and waiting, and both are keyed to the book's own
serial (`0123456789ABCDEF`), so they will not touch the tablet.

## 0.1 TL;DR

**Route A0 — no hands at all (2026-11-08, `E-205`).** If the book is awake
and the root shell is reachable on the UART console, one command does it:

```sh
reboot bootloader
```

The kernel reads the *string*, writes the CRU boot-mode register and resets
the SoC into USB-boot mode; the Mac then sees the Rockchip device and
`rkflashtool` answers. Full mechanism and the live trace:
`research/device/LOADER-ENTRY.md`.

**Route A — the physical one, when the book is not reachable from a shell.**

1. **Turn the book fully off** (hold the power button until the screen dies).
2. **Hold the "enter main menu" button.**
3. **Without letting go, plug the micro-USB into the Mac** (directly, no hub).
4. **Wait 3 seconds. Release the button.**
5. Say so here — the hunt starts on its own.

If that does not enumerate, fall back to route B below.

---

## 1. Route A — Rockchip LOADER mode (preferred)

This is the mode the vendor's own flashing tool uses, and it is the **only**
route that can read the whole NAND: chip version, NAND geometry, the device's
own parameter block and every partition. No time window, no root, no writes.

> **Route A0 is now preferred** (2026-11-08, `E-205`): if the book is awake
> and the root shell is reachable, `reboot bootloader` enters this mode
> without a hand — see `research/device/LOADER-ENTRY.md`. The steps below
> remain the way in when the book is *not* reachable from a shell.
>
> **One trap** (`E-206`): the loader **wedges** if a large read is
> interrupted. Start a loader read once, give it a timeout far larger than
> the transfer needs, and never kill it — the only recovery from a wedged
> loader is a power cycle of the book.

| step | what you do | what you see on the Mac |
|---|---|---|
| 1 | power the book **off** (hold power until the screen is dark) | — |
| 2 | **hold** the "enter main menu" button | — |
| 3 | plug the micro-USB **into the Mac directly** (a USB 2.0 hub breaks the handshake — measured) | `teXet@…` appears in the USB tree |
| 4 | hold ~3 s, release the button | the board re-enumerates as a Rockchip device |
| 5 | tell me | `rkflashtool` answers, and the hunt streams every partition |

The collector is `scripts/rkflashtool-nand-hunt.py`; its log is
`research/device/rkflashtool/hunt.log`. It reads **only** — the verbs it
uses are `v`, `n`, `p` and `r`.

**What the loader actually watches** (`E-250`). The loader's own blob says
which pin and how it is sampled, so the gesture above is not folklore:

| | |
|---|---|
| the pin | **`GPIO4_A0`**, GPIO number **128**, level register **`0x2003C050`** (EXT_PORT = base + `0x50`), mask `0x01` |
| the polarity | **active low** — a press is the bit **cleared** |
| the sampling | the pin is read **100 times** and counts as pressed only **above 80** matches ⇒ the key must be **held**, not tapped |
| the board variant | if GPIO6's EXT_PORT bits 30:28 read `0b010`, the loader would watch `GPIO3_C4` instead — that pin is `smcaddr11_hostdata11`, so it is very unlikely to be the button |

Two things follow that cost time if you do not know them:

* **`recovery_key=%d` never prints on this book.** That line shows the
  *combination* key's number, and the combination list in this book's
  parameter block is empty. The tell is the **text**
  `RECOVERY key is pressed`, followed by `Start RockUsb...` and
  `UsbConnected`.
* **The check runs once, early in the loader's boot**, before the parameter
  block is even parsed. So the key must be down from before the plug and
  stay down for the first seconds after it.

**And it has already worked here**: the 2026-11-09 live capture
(`research/boot/live/our-kernel-boot-20261109.txt:25-28`) shows this very
loader printing `RECOVERY key is pressed` → `Start RockUsb...` →
`UsbConnected`. So if the book does not enumerate, the most likely reason is
that the key was not held long enough, not that it is the wrong key.

**Do not** run the vendor flasher, and do not accept its "Erase IDB" step.
That is the one irreversible operation in this whole project; nothing here
needs it.

## 2. Route B — the recovery adbd (fallback)

If the book does not enter LOADER mode, the factory kernel's adbd can still
answer — but it lives only **10–20 seconds**, so the timing matters.

| step | what you do | what happens |
|---|---|---|
| 1 | hold the power button for **15–20 s** (a real power cycle — a cable replug does *not* restart adbd) | the book is fully unpowered |
| 2 | press power to boot it | the kernel starts |
| 3 | plug the micro-USB in (directly, no hub) | adbd appears in `adb devices` as `0123456789ABCDEF  recovery` |
| 4 | tell me | `scripts/adb-snapshot.py` fires 40 read-only probes, escalates to root if needed, and scans the NAND heads for the waveform |

The capture lands in `research/device/adb/`; `scripts/adb-summarize.py` turns
it into `research/device/adb/SUMMARY.md`.

**Two measured traps** (both cost us a session):
* a **USB 2.0 hub breaks the handshake** — plug the book into the Mac itself;
* **"present on USB" is not "usable"** — after ~20 s the gadget stays
  enumerated while the transport is dead (`read failed`). Only a **power
  cycle** re-opens the window; a fresh adb server does not.

## 3. Route C — the UART pads (optional, and re-wired first)

The console is **UART1 at 115200** (`console=ttyS1,115200n8n` — VERIFIED from
the factory cmdline, `E-027`/`E-101`), on SoC pins `GPIO2a4` (uart1sin) and
`GPIO2a5` (uart1sout). **There is nothing to guess and nothing to sweep.**

What the captures actually show is an *electrical* failure, not a protocol
one (`E-152`):

* the console capture ran **33 minutes at 115200** across several reboots and
  captured **0 bytes**;
* the macOS kernel log names the cause: the USB-TTL adapter left the bus
  three times in that hour with
  `AppleUSBHostPort::terminateDevice: destroying 0x0403/6001/0600 (FT232R USB UART): hardware connection lost`
  (03:22:37, 03:45:51, 03:55:44) — a **physical** disconnect;
* the first of those events is the **same second** the console capture ended.

⇒ The adapter was powered **from the board's own `3.3V` pad**, and a rail
that sags on reboot or on a panel refresh takes the receiver down *exactly
while the console is talking*.

**Rewire before retrying:**

| adapter | to |
|---|---|
| TX | board **RX** pad |
| RX | board **TX** pad |
| GND | board **GND** pad |
| **VCC** | **the Mac's own USB** — *not* the board's `3.3V` pad |

and set the adapter's **VCCIO jumper to 3.3 V**, or its TX pin drives 5 V into
the board's RX pad.

Then:

```bash
scripts/uart-console-watch.py --baud 115200   # survives the adapter's brown-out
```

and power-cycle the book. The watcher reopens the port whenever it
disappears and timestamps every chunk, so the gaps tell the story of the
reboot. A carriage return can be sent with `--poke` (harmless on a console).

**If it still says nothing**, the remaining explanations are the wire, the
pad, or the board not driving that pad — and `scripts/uart-loopback.py`
(short the adapter's TX to its RX, with the board disconnected) is the test
that separates "the book is silent" from "we cannot hear the book".

## 4. What happens automatically

| collector | watches for | writes to |
|---|---|---|
| `scripts/rkflashtool-nand-hunt.py` | a Rockchip LOADER device (VID `0x2207`) | `research/device/rkflashtool/` |
| `scripts/adb-snapshot.py` | the book appearing in `adb devices` | `research/device/adb/` |
| `scripts/uart-console.sh` | the FTDI port | `research/device/uart/` |
| `scripts/tpl-watchdog.sh` + `tpl-listener` | any USB enumeration change | `research/device/tpl.log` |

All four are running now. Nothing needs to be started by hand.

## 5. How to read the result

* `research/device/adb/SUMMARY.md` — the board's own `/proc` data, summarised.
* `research/device/rkflashtool/live-20261109/container-pull-report.json` — the
  container pull's own report: every candidate **validated by the kernel's
  rules** (size field, `Einks` tag, trailing CRC-32), so a hit is proof, not
  a guess. ⇒ **the hunt ran and it found nothing**: the container is not in
  the NAND (`E-150`), and the file with the hits never appeared because there
  were no hits. The negative scan itself is `scripts/scan-flash-waveform.py`.

If the waveform turns up, the mission can compare it against the reference
blob we already validated (`research/eink/artifacts/README.md`) — same
container, possibly a different panel code.

## 6. If something does not work

| symptom | cause | action |
|---|---|---|
| nothing enumerates on the Mac | the book is not in LOADER mode and adbd has expired | power-cycle (route B) |
| the USB tree shows `teXet` but `adb devices` does not | adbd has exited; the gadget is still enumerated | power-cycle; do not wait |
| `adb devices` shows `offline` | the transport died mid-session | power-cycle |
| `rkflashtool: cannot open device` | the book is not in LOADER mode | hold "enter main menu" while plugging |
| `no /proc/mtd` in the adb log | the capture was not root | the collector retries with `adb root`; if it still says that, the window closed early |
| the UART stays silent | the pads are not the console | route C, or skip it — the console is not needed for the capture |

## 7. Never

* **"Erase IDB"** and any other destructive step of the vendor flasher.
* Writing to the NAND (`rkflashtool w`), erasing partitions, or running the
  factory updater on this book.
* Plugging the book through a USB hub.

Everything in this session is read-only. The worst outcome of a failed
attempt is that nothing happened.
