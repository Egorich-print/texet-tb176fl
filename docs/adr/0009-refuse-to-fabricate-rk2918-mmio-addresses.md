# ADR-0009: Refuse to fabricate Rockchip RK2918 MMIO addresses

## Status

Accepted.

## Context

The RK2918 peripheral base addresses could not be recovered from the
factory firmware image, and there is no physical device to read them from
(`E-048`, `research/hardware/SOC-REGISTER-MAP.md`,
`docs/hardware/HARDWARE-UNKNOWNS.md`). Only the UART base `0x11000000` is
known from public Rockchip documentation and is labelled `PROVISIONAL`
(`E-049`). The `firmware/kernel` `rk2918` cargo feature compiles it but is
off by default and is never executed. Writing a driver against an address
that is only a guess is how a device gets bricked with no diagnostic.

## Decision

No RK2918 MMIO register is written in this repository until its base is
confirmed against the physical device. The provisional UART constant stays
compile-only behind `rk2918`. All other peripheral access is absent:
there is no E-Ink controller driver, no touch, no NAND, no Wi-Fi, no I2C
and no SPI driver. Timings and addresses that cannot be confirmed carry
the labels `PROVISIONAL`, `UNKNOWN`, `INFERRED`, `HYPOTHESIS` or
`BLOCKED_HARDWARE`.

## Consequences

Positive:
- No firmware exists here that can damage the device it is flashed to.
- The honest state (`hardware-required`) is visible in every layer.
- The QEMU target exercises only what is verified.

Negative / cost:
- Real drivers cannot be written yet; product features that need them are
  deferred (E-Ink refresh, storage, networking, input).
- Public-document values such as `0x11000000` cannot be relied on and are
  not used to drive hardware.
- A RAM-boot bring-up phase must precede any flash write (M9 plan).

## Alternatives considered

1. Use the factory Android userspace as a testbed and copy its MMIO
   usage directly. Rejected as a substitute for confirmation: the factory
   driver code is proprietary, it is not committed, and its registers are
   still only as trustworthy as the documentation that backs them. It informs
   a future probe plan, it is not proof.
2. Probe MMIO by brute-force writes. Rejected: unsafe and likely to brick
   or damage the device; that is exactly the outcome this ADR prevents.
3. Treat public Rockchip docs as verified. Rejected: they have not been
   confirmed against this device and may differ by silicon revision; they
   remain `PROVISIONAL`.
 4. Label guessed addresses "experimental" and ship them. Rejected:
   "experimental" does not remove the risk of bricking; only verified
   addresses may drive hardware.
