# Live device evidence — first contact with the physical teXet TB-176FL

**Date:** 2026-11-03 · **Status:** `VERIFIED` (observed directly on the wire)

This is the first data ever collected from the actual device rather than from
the factory firmware image. Everything here was observed on the local
network; **no write operation was performed on the device**.

---

## 1. How the device was found

The device never enumerated on USB — macOS has no `rockusb` driver for the
Rockchip loader, and the book was in charge-only USB mode. It was found on the
**LAN** instead, by parsing the DHCP exchange on the wire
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
* The USB route remains the only way to a shell, and it needs the book to
  leave charge-only mode so that macOS enumerates a data interface.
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
