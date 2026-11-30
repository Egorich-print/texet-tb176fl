# Porting the reader to another E-Ink device

This repository contains a reusable reader core and **one reference hardware
port**: the teXet TB-176FL with a Rockchip RK2906. It is not a drop-in firmware
for arbitrary readers. A new device needs its own boot contract, memory map,
panel power/refresh path, input drivers and recovery procedure.

The portable part is useful before any hardware works: documents, pagination,
rasterisation, UI state, refresh planning and the panel simulator all run on a
host. Start there, and add hardware only when its behaviour is supported by
evidence.

## 1. Choose the right layer

| Layer | What belongs there | Reference implementation |
|---|---|---|
| Hardware-independent core | framebuffer, dirty regions, refresh scheduling, document model/parsers, layout, rasterisation, UI, reader state | `crates/*`, excluding `platform-rk29` |
| SoC platform | reset/boot primitives, clocks, interrupt controller, MMIO register types, UART, I²C, GPIO, EBC | `crates/platform-rk29` |
| Board | DRAM map, storage layout, pin mux, power rails, keys, touch geometry, loader entry and recovery | `crates/platform-rk29/src/{board,handover}.rs`, `firmware/kernel` |
| Panel | geometry, source-pixel format, refresh-mode mapping, waveform selection, power sequencing | `firmware/drivers` |
| Boot packaging | linker address, image/container format, partition choice, verification and rollback | `firmware/kernel/linker/`, `scripts/build-board-image.sh`, `research/boot/` |

`platform-rk29` is an RK29 implementation, **not** a universal HAL. Its
RK29-local `Bus`, `RegisterBus`, `GrfBus`, `Gpio` and `Delay` traits must not be
presented as stable cross-SoC interfaces. Likewise, the current
`firmware/kernel` contains ARMv7-A/RK29 boot code; another architecture needs
its own entry path rather than conditional register writes scattered through
the reader.

## 2. Reusable public seams

These traits are the current integration points, not a promise of ABI or API
stability:

* `texet_eink_compositor::PanelBackend` — `refresh`, `dims`, `name`, and
  optional `visible_content` for simulators;
* `texet_network_core::NetworkDevice` — link state and bounded frame I/O;
* `texet_media_core::DecoderBackend` — chunk decoding and flush;
* `WaveformSource`, `FrameSink` and `CodeSink` in `firmware/drivers` — the
  RK29 panel driver's waveform and memory-buffer boundaries.

Read their Rust documentation and tests before implementing them. In
particular, a panel backend must honour the exact dirty region and refresh plan;
it must not substitute a full refresh silently. Do not add a new abstraction
until two real implementations or a concrete portability requirement justify
it.

## 3. Safety contract

**Read-only first. Never experiment with panel power or flash writes.**

* Identify the exact board revision and SoC from physical/factory evidence;
  a marketing model or a similar SoC is not enough.
* Never transfer MMIO addresses, GPIO numbers, voltages, partition offsets or
  waveforms from another board without device-specific evidence.
* A synthetic waveform is for host/QEMU tests only. Real glass requires the
  panel's own waveform data, temperature band and mode mapping.
* Establish UART/logging, a loader-entry method and a tested recovery route
  before executing custom code on the device.
* Preserve the factory boot path and take verified backups before any write.
* Prefer RAM-only execution where the platform supports it. Treat every flash
  write as a separate, explicitly authorised operation with a known image hash,
  live preflight, current backup and post-write read-back.
* Do not automate destructive operations in a default build, test or CI job.
  A contributor must be able to clone and test the repository without attached
  hardware changing state.
* Keep credentials, private keys, personal backups and proprietary firmware
  archives out of Git and issue attachments.

The TB-176FL-specific agent permissions and scripts are not a general licence
to write other devices. See `docs/flashing/RECOVERY-PLAN.md` for the reference
port's recovery reasoning.

## 4. Bring-up sequence

### Stage A — identify and recover

1. Open a **New hardware port** issue and copy
   `docs/ports/PORT-TEMPLATE.md` into `docs/ports/<vendor>-<model>.md`.
2. Record the exact product, board revision, SoC/CPU, RAM, storage, panel,
   PMIC/VCOM, touch, wireless and debug interfaces. Mark every fact with
   `VERIFIED`, `CORROBORATED`, `INFERRED` or `UNKNOWN`.
3. Obtain only artefacts you are entitled to use. Store hashes and reproducible
   extraction instructions; do not commit proprietary originals.
4. Document loader entry, factory reset/update and recovery. Practise a
   non-destructive recovery before custom firmware.
5. Capture factory UART/boot logs and read-only hardware state. Keep raw logs
   local when they may contain identifiers or personal data; publish a
   redacted, line-reconstructed transcript and its method.

### Stage B — host model

1. Build the unchanged workspace and run the simulator with your panel's
   dimensions and input geometry.
2. Add fixtures for the device's real formats and orientation. Test Cyrillic
   and other required scripts, long words, malformed documents, empty pages
   and maximum input bounds.
3. Implement refresh policy against `PanelBackend` tests. A simulator must use
   the same compositor and scheduling path as firmware; residual images belong
   in the simulated glass, not in the dirty-region calculation.
4. Add a host fake for every hardware trait. Test timeout, NACK, short transfer,
   unsupported mode, missing waveform and fault-latch behaviour before MMIO.

### Stage C — emulated boot

1. Define the boot handover, linker origin, RAM bounds, exception model and
   UART output in a platform crate.
2. Build a machine model that represents only hardware you intentionally
   implement. A QEMU success proves code-path and linker behaviour, not the
   existence of physical peripherals.
3. Add ordered boot milestones and deterministic failure output. Keep the
   board image separate from the emulator image: a wrong link address can hang
   real hardware without a console message.
4. Run the host suite, portability check and emulator smoke test. Never weaken
   a safety assertion merely to reach a later milestone.

### Stage D — physical boot

1. Start with UART, timer and read-only probes. Confirm the CPU, RAM map and
   loader handover independently.
2. Compare factory and custom-boot GPIO, clock, mux and controller state before
   transactions. Do not force a bus line high/low to “unstick” it.
3. Bring up input and storage read-only. NAND wear, bad blocks, ECC and factory
   metadata require explicit handling; a linear partition dump is not a NAND
   driver.
4. For E-Ink, verify rails, VCOM, temperature, waveform provenance and mode
   mapping before enabling refresh. Record visible output and power-off state.
5. Keep the factory image recoverable and report exactly which image and board
   revision were tested.

### Stage E — flash installation

This is a separate milestone, not the natural last line of a test script.
Require a device-specific recovery plan, exact SHA-256, live read-back
preflight, a current backup and post-write verification. If any condition is
missing, stop at RAM boot or emulator testing.

## 5. Port maturity levels

Use the highest level whose evidence is actually present:

| Level | Meaning |
|---|---|
| `PROPOSED` | Device identified; no implementation yet |
| `RESEARCH` | Boot/recovery and hardware inventory have cited evidence |
| `HOST_TESTED` | Board model/backends and core tests pass on a host |
| `EMULATOR_BOOT` | Reproducible emulator boot reaches defined milestones |
| `HARDWARE_BOOT` | Named image boots on the named physical board revision |
| `PANEL_VERIFIED` | Real panel refresh, waveform, VCOM/power sequencing and recovery are verified |

A `HARDWARE_BOOT` port is not release-ready if panel power or refresh is still
blocked. Do not collapse host, emulator and hardware results into one “works”
label.

## 6. Minimum port checklist

- [ ] Exact model and board revision; photographs/marks or factory identifiers
- [ ] SoC, ISA/ABI, exception/boot handover and linker map
- [ ] RAM origin/size and reserved regions
- [ ] Storage technology, geometry, partitions, ECC/bad-block requirements
- [ ] Panel geometry, pixel format, controller, waveform source and modes
- [ ] Panel rails, PMIC, VCOM, temperature sensing and safe shutdown
- [ ] Touch/keys, orientation, frontlight, wireless and other claimed peripherals
- [ ] UART parameters, loader entry and tested recovery
- [ ] Host fakes and simulator coverage, including failures
- [ ] Emulator command and expected milestone log
- [ ] Hardware evidence with image hashes and board revision
- [ ] Explicit list of unsupported functions and open risks
- [ ] Licence/provenance for every new dependency, font, blob or extracted file

## 7. Send a reviewable change

A first PR should normally contain the port document, evidence index and host
model—not an untested flashable image. Keep boot, SoC, panel and UI changes
separate where possible. Follow `CONTRIBUTING.md`, update
`docs/architecture/MODULE-BOUNDARIES.md` for every new crate, and add the port
to `docs/ports/README.md` without overstating its maturity.

Maintainers can review code and evidence, but cannot promise to acquire, flash
or repair every contributed device. Hardware testing belongs to the contributor
unless explicitly agreed otherwise.
