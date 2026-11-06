# tpl-listener — macOS USB Task-Port-Layer listener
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
> see the canonical table in `docs/flashing/FLASHING-ROUTES.md`
> (`w`,`j`,`P`,`e`,`M`,`B`,`b`).

A "Device Manager for macOS" for the teXet bring-up.

The teXet TB-176FL in Rockchip LOADER/MASKROM mode enumerates on USB but has
**no driver** — the vendor manual literally instructs the user to install a
driver for an "unknown device", and it ships only Windows `rockusb` drivers.
On macOS there is no such kernel driver at all — but the *protocol* is
reachable: `rkflashtool v6.1` (native macOS arm64, libusb 1.0.30) binds the
device without it. The listener therefore stays a detector, and `rkflashtool`
is the tool that does the talking.

This tool registers an IOKit matching notification against the USB plane and
prints **every device the kernel publishes, bound or not** — the macOS
equivalent of Device Manager's "show unknown devices". It does not depend on a
driver, a `/dev` node or a user-space binding existing.

## Build

```bash
clang -O2 -framework Foundation -framework IOKit -o tpl-listener tpl-listener.m
```

## Run

```bash
./tpl-listener                # stream to stdout
./tpl-listener --log FILE     # append to FILE (unattended)
```

## Watching for a specific device

```bash
./tpl-listener --watch 0x2207:0        # Rockchip, any product id
./tpl-listener --watch 0x18d1:4ee2      # one exact VID:PID
./tpl-listener --watch-mac 00:11:7f     # a MAC prefix
./tpl-listener --ignore-serial 48a859ee # exclude a known non-target device
```

A watched device produces a loud banner. `--watch 0x2207:0` means "vendor
0x2207, any product id"; the exit status and the format are otherwise
unchanged.

**Argument order matters less than it looks:** all flags are parsed before
the listener starts, so `--log` may come first.

## What it prints

For each device: the IORegistry path, the name, the vendor/product id, the
USB class/subclass/protocol, the product and vendor strings, the serial number
and the bcdDevice revision. Rockchip's ids are called out explicitly
(`0x2207`), as are the mass-storage/MTP interface (class 8 / proto 80, 98)
and the vendor-specific interface that Rockchip's ADB and loader modes use.

## Limits — read this

* It sees what **macOS's XHCI driver enumerates**. If the Apple stack refuses
  a device at the descriptor level, no user-space listener can see it, because
  the node is never published. The listener therefore answers "is the device
  visible to macOS at all?", which is the question that actually matters here.
* It is a *detector*, not a driver. It cannot claim the device or read from it.

## Related

* `scripts/device-watch.sh` — the surrounding bring-up watcher (runs the
  read-only `rkflashtool` probes the moment a device appears).
* `docs/flashing/FLASHING-ROUTES.md` — why a Mac sees nothing, and the four
  flashing routes.

## The supervisor

`scripts/tpl-watchdog.sh` wraps the listener for the teXet bring-up: it
keeps the listener alive, watches for **the book specifically** (Rockchip
`0x2207`, Google/Android `0x18d1`, and the book's known Wi-Fi MAC prefix
`00:11:7f`, with the operator's phone excluded by USB serial), and the
moment the book appears it runs the read-only probes and writes the evidence
to `research/device/`.
