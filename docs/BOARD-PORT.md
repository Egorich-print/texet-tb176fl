# Porting the firmware to another book

This is the short, practical guide for putting this firmware on a different
e-ink reader. It is written from the port that was actually done (the teXet
TB-176FL, RK2906) including the parts that cost the most time.

## 1. What a port is, and what it is not

It is **not** a rewrite. The kernel's seams are already generic:

| seam | trait | what a board supplies |
|---|---|---|
| console | `uart::Uart` | a UART at a known base, or the model's PL011 |
| time | `clock::Counter` | a free-running counter and its rate |
| panel controller | `ebc::EbcHal` | the controller's register block |
| panel power path | `vcom_hw::PowerPath` | the power lines, in the factory's order |
| bias / PMIC | `vcom::VcomRail` | the part's writes and reads |
| drawing | `eink_core::PanelBackend` | the refresh plan the glass accepts |

What a board changes is its **numbers**, and they live in exactly one place:
`firmware/kernel/src/board.rs`. Add a `pub const` of `Board` there and point the
kernel at it. Every field is a **reference** to the constant that already owns
the number, so a port adds a board rather than copying a tree.

## 2. The numbers a port must supply

* the glass — width and height (they must match the window word the driver
  programs; a host test pins this on the TB-176FL);
* the EBC's register block (base and size);
* the timer the clock measures against;
* where the loader stages the waveform container, if it stages one;
* the panel's power, CABC and VCOM-control pins, **with their polarity**.

## 3. The order, which is not optional

The factory's own order, measured on this board and asserted by host tests:

```
board power state → rail power edge → settle → rail on (ENABLE 0x20 → 0xAF)
→ VCOM program → [rails asserted again] → panel power lines up
→ [rails asserted again] → settle → frame → rail down → panel power down
```

Three things about that sequence were learned the hard way:

1. **The rail's registers can be cleared by a power edge.** On the TB-176FL the
   VCOM program itself drives the enable line, the TPS65185 clears its
   rail-enable mask, and the rails go down *after* a successful program. The
   fix is to write the mask again and **read the part back** (`power_good`
   `0xFA` is the factory's good value) before the frame. A mask that was written
   is not a rail that is up.
2. **`ACTIVE` is self-clearing.** Writing it starts the power-up sequence; the
   part clears the bit when the sequence is done. `0xAF` is the *command*,
   `0x3F` is the healthy word afterwards — do not read `0xAF` back and call a
   missing `ACTIVE` a fault.
3. **A frame started inside the rails' ramp is a streaked picture.** The TB-176FL
   proved it: 12 ms after `power_good` rose the glass came out half-erased. Hold
   the rails for the factory's own gap before the first frame.

## 4. The waveform container

The mode id decides which table the controller stamps into its own memory, and
the tables differ per mode: on this board mode 3 is the 54-phase, sixteen-level
one and mode 2 is a two-level table that cannot show grey at all. Print the
fingerprint before the frame (`panel: waveform=… phases=…`) and compare it with
the container file on the host:

```text
cargo run -p texet-platform-rk29 --example waveform-report -- <container.rkf>
```

A container from another device is **not** evidence about yours: the project's
own `waveform-rk2906-oem.rkf` comes from a public tools package and describes a
different panel, which is why it differs from the board's.

## 5. What a port should read before trusting a green log

Every "success" in this stack is a claim about a bus, not about the glass:

* the codes are computed **host-side** — read the buffer after the fill;
* the image address is checked against RAM — read the register the chip was
  given and compare it with the buffer's own address;
* `frame=done` means the controller finished, not that the panel moved;
* the only proof of the panel is a **photograph with light on it**.

## 6. Build and write

A board image is built **only** by `scripts/build-board-image.sh`; the kernel's
own cargo config links the QEMU model's addresses, and a build without the
board's linker script produces a well-formed image that hangs in silence. The
write itself is a deliberate command, never a script's unattended step — see
`docs/flashing/RECOVERY-PLAN.md` and the standing authorisation in
`research/device/write-authorisation.json`.
