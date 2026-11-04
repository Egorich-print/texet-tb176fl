# Live device evidence — first contact with the physical teXet TB-176FL

**Date:** 2026-11-03 · **Status:** `VERIFIED` (observed directly on the wire)

> ⚠️ **Update 2026-11-03, 21:15 — the device currently has NO IP address, and
> that invalidates the "no open port" reading as a statement about the device.**
> After the 2026-11-03 power-on the reader keeps re-sending DHCP **REQUEST**
> packets (`0.0.0.0:68 → 255.255.255.255:67`, `Requested-IP 192.168.1.6`,
> `Server-ID 0.0.0.0`) every ~1–2 minutes — at 18:07, 18:19, 19:12, 21:01,
> 21:02 and 21:12 MSK — and **no DHCP server answers**: not a single OFFER or
> ACK appears in the capture, although the same router (192.168.1.1,
> "TomatoUSB") did answer at 17:44 when the lease was first obtained.
> Consequences:
> * the reader is **alive and running its userland** (`dhcpcd 4.0.15` is a
>   userspace daemon, so the SDK/Android userland *is* up) — it just cannot get
>   an address;
> * it does **not** answer ARP for `192.168.1.6` and does **not** answer ICMP
>   any more — it no longer owns that address, so the earlier "full 65 535-port
>   scan found nothing" result was measured against a host that could not
>   answer. It remains true that *no port was open at 17:44–18:00*, but it is
>   **not** evidence that the device has no services;
> * the LAN route is therefore blocked by the **absence of a lease**, not by the
>   device's service set. The owner's decision (2026-11-03, 21:12): do not build
>   a local DHCP server; the UART console takes priority.
>
> A local DHCP server (root, UDP/67) would settle it in one command — the
> script was written and then withdrawn at the owner's request.

This is the first data ever collected from the actual device rather than from
the factory firmware image. Everything here was observed on the local
network; **no write operation was performed on the device**.

---

## 0. USB / ADB route — OPENED 2026-11-04

The USB port of the book is **data-capable**, and the device reaches a state
where a shell is reachable over adb. This supersedes the earlier assumption
that the port was charge-only.

**Descriptors seen on the wire (macOS `ioreg -p IOUSB`):**

```
USB Product Name : teXet
USB Vendor Name  : RockChip
idVendor         : 2996  (0x0BB4 — Rockchip's Android/recovery gadget VID)
USB Serial Number: 4013000001
```

> Note: **0x0BB4, not 0x2207.** `rkflashtool` matches the MASKROM/LOADER
> interfaces (VID 0x2207, PIDs 0x330a/0x330c/0x330d/0x330e/0x330f/0x3507/0x350a),
> so it reports `cannot open device` for this device — the book is in
> **recovery/adbd** mode, not in MASKROM/LOADER mode. The Windows `rockusb`
> driver would likewise not bind it. The workable route on macOS is **adb**.

**`adb devices` on the book:**

```
0123456789ABCDEF       recovery
```

The Rockchip recovery adbd reports the generic serial `0123456789ABCDEF`; the
owner's phone (`R9WN91MEFDJ`, Samsung SM_T295) is never touched by any script
in this repository.

**What worked, what did not:**

| condition | result |
|---|---|
| book behind a **USB 2.0 hub** | enumerates, adbd starts, handshake never completes → state `offline`, device flaps on/off. Rockchip recovery through a hub is unreliable — **plug the book directly into the Mac** |
| book **direct** on a Mac port | adb reaches the `recovery` state and **accepts commands** — the shell is `/system/bin/sh`; `id` → `id: not found`, `cat /proc/cmdline` → `Permission denied` |
| ~10–20 s later | the link drops to `offline`; `adb kill-server/start-server` and `adb reconnect` do **not** recover it — the device's adbd has exited its window |
| recovery | re-enter by unplugging/replugging USB while holding the "enter main menu" button; each replug opens a fresh window |

**Consequences for the mission:**

* the earlier "the device exposes no data service" statement applies to the
  **LAN**, and only while the device had no DHCP lease; the USB/adb route was
  not open at that time and is open now;
* `scripts/adb-snapshot.py` performs the read-only snapshot in **one** `adb
  shell` invocation (30 reads split by `===MARKER===` lines), because the window
  is short enough that per-command round-trips lose data;
* the recovery shell is minimal and `/proc` reads are **denied** for it, so the
  snapshot may need a root-capable path (recovery adbd normally runs as root —
  the denial above may be the shell's own uid).

### 0.2 "Present on USB" is not "usable" — the transport-level diagnosis

When the recovery adbd has exited, the book still shows up in the USB tree
(`teXet@03100000`, VID `0x0BB4`, PID `0x0C02`, `bcdDevice = 0x0222` = ADB
interface v2.2) and the TPL listener logs it as attached — but **no command
works**. The adb server's own trace says exactly why:

```
usb_osx.cpp:294 Found vid=0bb4 pid=0c02 serial=0123456789ABCDEF
usb_osx.cpp:322 Add usb device 0123456789ABCDEF
usb_osx.cpp:323 reported max packet size for 0123456789ABCDEF is 512
transport.cpp:1222 0123456789ABCDEF: connection terminated: read failed
```

The endpoint exists, the device is added, and the **bulk read fails ~100 ms
later** — the gadget is still enumerated but nothing services it, because
`adbd` is gone. The server then retries the device every second, and the
`adb devices` list simply does not contain it.

Two consequences worth remembering:

* `ioreg` showing `teXet` (or the TPL listener logging it) proves only that the
  USB gadget is enumerated — **not** that the device is reachable. The earlier
  "the book never enumerated" conclusion was wrong in *both* directions: it did
  enumerate, and its presence in the tree says nothing about usability.
* the only way to re-open the window is a **physical replug** (or a power
  cycle) — `adb kill-server` / `adb reconnect` / a fresh server do not help,
  because the peer, not the host, is gone.

**macOS specifics worth remembering:**

* `stty` silently refuses to change the baud rate of an FTDI node (it stays at
  the 9600 FTDI default) — configure the port through `termios` instead;
* `/dev/tty.*` (dial-in) **blocks in `open()`** waiting for carrier detect,
  which a UART never asserts — always use `/dev/cu.*` (callout).

### 0.3 The second USB mode — Rockchip **LOADER** — and what it buys us

The book has **two** distinct USB personalities, and only one of them is
currently on the bus:

| mode | USB identity | who speaks to it | state on 2026-11-04 |
|---|---|---|---|
| Android/recovery gadget | VID `0x0BB4`, PID `0x0C02`, `bcdDevice 0x0222` | `adb` | enumerated, **adbd dead** |
| Rockchip LOADER (a.k.a. "MASKROM/LOADER") | VID `0x2207`, PID `0x330x` | `rkflashtool`, the vendor's `rockusb` driver | **not present** — the book is not in that mode |

The vendor's own flashing manual describes how to reach the second mode
(`research/boot/FLASHING-PROCEDURE.md`, p.2–3): *power off → hold the "enter
main menu" button → plug micro-USB → release*. The Windows tool then reports
**"Device in LOADER mode"**. The factory archive's `Driver/` folder is the
Rockchip `rockusb` driver, and `config.ini` leaves `RKUSB_VID/PID` empty so
the Rockchip defaults (0x2207 / 0x330x) apply.

**`rkflashtool v6.1` speaks exactly that protocol**, so in LOADER mode it can
read the chip version, the NAND geometry, the device's own parameter block and
any partition — with **no short adbd window, no root and no writes**. The
manual's next step ("Erase IDB") belongs to the *destructive* reflow and is
**not** needed and **not** performed here: `scripts/rkflashtool-nand-hunt.py`
only ever invokes the version, NAND-info, parameter-fetch and partition-read
verbs.

**Measurement (2026-11-04, 06:12 MSK) — the adb peer is genuinely gone:**

```
adb kill-server ; adb start-server ; adb devices
List of devices attached
R9WN91MEFDJ            device usb:1310720X product:gtoser model:SM_T295 device:gto
```

The book stays enumerated in the USB tree (`teXet@03100000 id 0x100017123`)
but a **fresh adb server** does not list it. That closes the question left open
in §0.2: the missing half is on the *device* side (adbd exited), not in the
host's adb state, so no amount of host-side restarting helps — only a power
cycle of the book reopens the window.

**Tooling built for this route:**

* `scripts/rkflashtool-nand-hunt.py` — waits for a LOADER device, then reads
  the chip version, the NAND info and the parameter block, decodes the device's
  own `mtdparts`, streams **every** partition looking for the waveform
  container magic (`rkf:v`, plus the `Einks`/`OED` tags at +0x1C), keeps an
  8 MiB head of each partition as evidence, and pulls a 1 MiB window around any
  hit straight out of flash.
* `scripts/adb-snapshot.py` — the adb route, hardened: it now asks for a
  **targeted USB rescan** (`adb -s <serial> reconnect`) whenever the book's USB
  node id changes, and every 5 s while the gadget is enumerated but adbd is
  silent. Two bugs were fixed in the process: the collector crashed with
  `NameError: attempt` (an older revision used a different counter name), and
  the root-escalation step was gated on "any session file exists" — which was
  always true after batch A, so the root capture could never run.

**Sector units.** The factory `mtdparts` are in **512-byte sectors** — the
offset/size chain is exact (`0x2000` misc, `0x4000` kernel, `0x8000` boot,
`0x8000` recovery, `0x78000` backup, `0x3a000` cache, `0x100000` userdata,
`0x2000` kpanic, `0x80000` system, `-` user from `0x24c000`), leaving ≈1.15 GiB
used and the FAT volume `TB-176FL` (`DISKVOLUME=TB-176FL` in `config.ini`) as
the remainder of the 4 GB NAND. The hunter measures the size it actually reads
against that table and reports a mismatch rather than assuming the unit.

### 0.1 Why the device shows up as "teXet" — and who owns the UARTs

Recovered from the **initramds carved out of the factory image**
(`research/factory-firmware/extracted/carved/ramdisk_0.cpio.gz` = the recovery
image, `ramdisk_1.cpio.gz` = the Android boot image):

* `ramdisk_1/default.prop` — the device's own identity:

  ```
  ro.product.model=TB-176FL        ro.product.brand=teXet
  ro.product.name=TB-176FL         ro.product.device=TB-176FL
  ro.product.manufacturer=Gajah    ro.product.board=2.011.002.002
  ro.product.usbfactory=teXet      ro.board.platform=rk29
  ro.product.cpu.abi=armeabi-v7a   ro.product.locale.language=ru
  ro.product.locale.region=RU
  ```

  `ro.product.usbfactory=teXet` is exactly why the USB gadget announces itself
  as `teXet` on the wire — the Rockchip Android VID `0x0BB4` with the OEM's
  product string. `ro.board.platform=rk29` and `armeabi-v7a` confirm the
  platform and ARM ISA from the device's side.

* `ramdisk_0/init.rk29board.rc` — **who owns the UARTs on this platform**:

  ```
  chmod 0660 /dev/ttyS0     chown bluetooth bluetooth /dev/ttyS0
  chmod 0660 /dev/ttyS2     chown bluetooth bluetooth /dev/ttyS2
  service hciattach ... --baudrate 1500000 /dev/ttyS2   # BCM4329 Bluetooth
  ```

  **UART0 and UART2 belong to the Bluetooth chip** (BCM4329, HCI at
  1 500 000 baud). `ttyS1` is the one UART that nothing claims — and `ttyS1` is
  what the loader passes as `console=ttyS1,115200n8n`.

  This makes the silence on the test pads explicable in a new way: the pads sit
  in the RF corner of the board next to `ANT`/`EARF` and the coax pigtail,
  i.e. where a **Bluetooth module's UART** would be routed, not necessarily
  where the SoC console is. Two candidate readings remain, and the evidence
  does not yet choose between them:

  | hypothesis | how it would be settled |
  |---|---|
  | the pads carry the **Bluetooth UART** (UART0/UART2), not the console | BT traffic would appear on the line once Bluetooth is powered; the *console* would be on a UART with no pads |
  | the pads carry the **console** (UART1) but the running build has no `console=` | a boot log would appear on a reboot; the loader's cmdline says `ttyS1`, and the recovery image does not override it |

  The recovery image's own init does **not** set a console, so the console comes
  from the loader's cmdline alone (`PARMw`: `console=ttyS1,115200n8n`).

* What the recovery shell can do: `system/bin` is empty in the ramdisk — the
  binaries come from the mounted `system` partition. The recovery `/sbin`
  holds only `adbd`, `ueventd`, `e2fsck`, `mke2fs`, `resize2fs`; `/system/bin/sh`
  exists but `id` does **not** (`/system/bin/sh: id: not found`), and
  `/proc/cmdline` reads are refused for that shell. That is why the snapshot
  script asks for `/proc/self/status` (to learn the uid) and treats every
  probe as optional.

---

## 1. How the device was found

*(First contact, 2026-11-03:)* the device did **not** enumerate on USB — the book
was in charge-only USB mode, so the USB route was blocked by **the device's USB
state**, not by the host. **Superseded 2026-11-04 — see §0: the port is
data-capable and the book does enumerate.** (For completeness: the *kernel
driver* `rockusb` is Windows-only, but `rkflashtool v6.1` (libusb, native
macOS) can bind a device in MASKROM/LOADER mode — this book instead presents
the Android/recovery gadget at VID 0x0BB4, which `rkflashtool` does not match,
so adb is the route that works here.)

On the LAN it was found by parsing the DHCP exchange on the wire
(`scripts/lan-dhcp-watch.py`):

```
17:44:06.990218 00:11:7f:8d:9a:9f > ff:ff:ff:ff:ff:ff, BOOTP/DHCP
      Client-Ethernet-Address 00:11:7f:8d:9a:9f
      DHCP-Message (53): Discover
      Vendor-Class (60): "dhcpcd 4.0.15"
      Hostname (12): "73a3d6a386d84dcd"

17:44:06.993694 00:11:7f:8d:9a:9f > ff:ff:ff:ff:ff:ff, BOOTP/DHCP
      DHCP-Message (53): Request
      Requested-IP (50): 192.168.1.6
      Server-ID (54): 192.168.1.1
```

The owner toggled the book's Wi-Fi; the DISCOVER/REQUEST pair is exactly that
moment, and the REQUEST carries the address the router offered.

---

## 2. Identity

| Property | Value | Note |
|---|---|---|
| Wi-Fi MAC | `00:11:7f:8d:9a:9f` | OUI `00:11:7f` = *Neotune Information Technology* — an OEM SoC vendor, consistent with a Rockchip-based Android e-reader |
| IPv4 | `192.168.1.6/24` | DHCP, server `192.168.1.1` (TomatoUSB) |
| DHCP client | `dhcpcd 4.0.15` | the **BSD dhcpcd**, used by the Rockchip SDK userland and by Android 4.x — *not* by Android 12+ (netd/udhcpc) |
| DHCP hostname | `73a3d6a386d84dcd` | a random hex string, i.e. Android's fallback name when the model is unset |
| Requested options | Subnet-Mask, Classless-Static-Route, Static-Route, Default-Gateway, Domain-Name-Server, BR, Lease-Time, RN, RB | no DHCP option 119 (classless static route) request — typical of a small embedded userland |
| ICMP | answers ping | 25–1359 ms, average ≈ 477 ms — the long tail is the Wi-Fi power-save behaviour of an e-paper device |

---

## 3. What it does and does not expose

A **full TCP scan of all 65 535 ports** on `192.168.1.6` found **nothing
open**. Specifically:

| Probe | Result |
|---|---|
| TCP 5555 (ADB over network) | `RST` — connection **refused**; adbd is not listening |
| TCP 1–65535 | no open port |
| mDNS / NSD (`_adb-tls-connect`, `_http`, `_android-metadata`, …) | nothing advertised |
| ICMP echo | answers |

The book's **own** traffic, over the whole capture, is only:

```
  2  BOOTP   (the DHCP exchange)
  9  ARP
 12  ICMP    (replies to my pings)
```

**No NTP, no mDNS, no TCP of its own.**

### What that implies

Two readings, and the evidence does not yet choose between them:

1. **The book is not running a complete Android userspace.** `dhcpcd` plus a
   random hostname plus zero background traffic is what a *Rockchip SDK
   userland* looks like — the bootloader with its own Wi-Fi stack, or an
   early boot stage. If the screen shows the "Внимание" dialog, the boot
   may be stalled or interrupted somewhere before the Android userspace is
   up.
2. **Android is up but its services are quiet** — an e-reader with no
   accounts, no sync and no running app would not chatter much, though it
   would normally still do NTP and mDNS.

Reading (1) fits the observed traffic better.

---

## 4. Consequences for the project

* The device's Wi-Fi works and it is on the same L2 segment as the Mac, so
  **the LAN is a usable transport** — but this Android build exposes no
  service on it. ADB-over-network would have to be enabled by the owner
  (`setprop service.adb.tcp.port 5555` requires a shell, which requires
  ADB, which is the thing we do not have yet).
* **The USB route is open (2026-11-04)** — see §0. The book must be in
  recovery mode (hold "enter main menu" while plugging USB) and plugged
  **directly** into the Mac: through a USB 2.0 hub the adb handshake never
  completes and the device flaps. The window is ~10-20 s per plug-in.
* **The `00:11:7f` MAC is new evidence about the hardware line**: it is an
  OEM SoC vendor rather than Rockchip's own OUI, which is what a
  white-label e-reader built on a Rockchip reference design would show. It
  does not identify the SoC, but it is consistent with the RK29xx
  identification and with the board model `rk29sdk`.

---

## 5. Reproduction

```bash
# Capture the exchange (root):
sudo tcpdump -i en0 -n -e -A 'udp port 67 or udp port 68'

# Or use the watcher, which parses it:
sudo scripts/lan-dhcp-watch.py --interface en0

# Then:
ping 192.168.1.6
nc -z -G 2 192.168.1.6 5555     # -> refused
```

The four background detectors stay armed: the USB TPL listener, the device
watcher, the passive capture and the DHCP watcher. If the book switches to a
USB data mode or enables ADB over the network, they will pick it up and run
the read-only probes automatically.

## 6. Still missing

Nothing here resolves the four long-open questions — the exact SoC, the
physical NAND part, the real DRAM size and the register map. All four need
either ADB (a `/proc/iomem` read) or the Rockchip loader's `v`/`n`/`p`
commands. Both need a *data* USB connection.
