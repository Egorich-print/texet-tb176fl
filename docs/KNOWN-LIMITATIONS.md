# Known Limitations

Stated plainly, with the reason for each. Nothing here is a surprise: it is
the honest boundary between what has been built and what has been *proven*.

---

## 1. Nothing has run on the physical device

The teXet TB-176FL has **not executed any of our code**. The device itself *was*
inspected — the owner disassembled it on 2026-11-03 and the teardown photographs
settled the SoC, NAND, DRAM size, Wi-Fi part and board identity
(`research/device/TEARDOWN-EVIDENCE.md`) — but it exposes no data service on the
LAN (no open TCP ports, ADB refused) and macOS has no Rockchip USB driver, so
nothing has been deployed to it. Consequently:

| Claim | Actual status |
|---|---|
| "The kernel boots" | **QEMU-verified only** — on QEMU's `realview-pb-a8` (ARM Cortex-A8). It has not executed on teXet silicon. |
| "The E-Ink driver works" | There is **no bare-metal E-Ink driver running on hardware**. MISSION-002 (2026-10-31) recovered the factory kernel's EBC driver — ABI, modes, registers, waveform container — and built the verified-only `texet-platform-rk29` HAL with a simulation backend; see `research/eink/EPD-ABI-AND-MODES.md`. What does not exist yet is the driver *execution* on teXet silicon. |
| "Touch works" | No touch driver. |
| "Wi-Fi works" | No network driver. The controller was identified but no bare-metal driver exists. |
| "Storage works" | No NAND driver. |

`qemu-verified` and `hardware-required` are used consistently throughout the
repository to keep this distinction visible.

---

## 2. The register map is RK2918-flavoured; this board is an RK2906

*Update 2026-11-03 (teardown):* the SoC's top mark reads **RK2906**, and the
factory kernel's GPU is Vivante Galcore (RK2906's GC800) rather than RK2918's
Mali-400. RK2906 and RK2918 are **different dies**. So the peripheral map that
was extracted from the public RK2918 tree
(`research/rk29-reference/RK2918-PERIPHERAL-MAP.md`) is correct for that tree
and **unconfirmed for this board** — it must be re-derived from an RK2906 source
before use. The EBC entries remain the strongest evidence, because they were
cross-checked against the factory kernel's *own* board data (a device-side fact).

The write rules are unchanged:

* `firmware/kernel`'s `rk2918` feature is **off by default** and compiles only.
* The RK29 UART base (`0x11000000`) comes from public documentation, not from
  this device — it is labelled `PROVISIONAL` in the source. The board's console
  is in any case **UART1** (`console=ttyS1,115200n8n`) on the `TX/RX/3.3V/GND`
  test pads, not UART0.
* No driver in this repository writes to any RK29 register.

Writing drivers against guessed addresses is exactly how a device gets
bricked, so this is a deliberate wall, not an oversight. **The wall now has a
door:** one 3.3 V USB-TTL adapter on those four pads yields `/proc/iomem`,
`/proc/mtd` and `dmesg` from the device itself, which converts most of this
section into measured fact.

---

## 3. The E-Ink panel is still a black box

Recovered from the factory ROM (`VERIFIED`):

* the panel is driven through `/dev/graphics/fb0`;
* an "EPD mode" extension exists (`requestEpdMode(int)` ioctl);
* a partial-write path exists (`"write partial (%d of %d)"`);
* the frontlight is a sysfs LED (`/sys/class/leds/lcd-backlight/brightness`).

Recovered since 2026-10-31 (MISSION-002, `VERIFIED` — see
`research/eink/EPD-ABI-AND-MODES.md`): the EBC register block
(`0x10114000`, IRQ 47), the ioctl ABI (`0x7000–0x7003`), the 13-mode
dispatch, the waveform container (per-mode temperature tables, records,
16-level × u32 phase tables), the temperature source (TPS65185), and
`WAV_ADDR` = the EBC waveform buffer.

**Still** open (`UNKNOWN` / `BLOCKED_HARDWARE`):

* the panel part number;
* the **timings** of the 13 refresh modes — their *names* are now known
  (`EPD_AUTO` … `EPD_A2`, `CORROBORATED` by Rockchip's public `ebc-dev` ABI,
  `E-097`), but the names were not read off this device;
* the waveform *contents* (needs a device dump of `0x6BE00000`);
* the vendor `zip` record compression (needed to reconstruct waveforms);
* the exact userspace call sites of `requestEpdMode`.

The refresh *scheduler* in `crates/eink-core` uses the generic vocabulary of
this panel class (`Full`, `Partial`, `FastMono`, and the
`Full`/`Partial`/`Fast` waveform profiles). Those names describe intent, not
a confirmed teXet capability.

---

## 4. The ghosting model is artificial

*Updated 2026-10-31 (MISSION-002 P3):* the residue model is now a
phase-count curve, `residue = floor + span / phases`, derived from the
recovered waveform structure (phases × 16 grey levels) and calibrated on
the two points the old hand-tuned model carried. It exists so the scheduler
can be exercised — ghosting accumulates, a full refresh clears it — and it
is **not** a physical simulation; per-mode phase counts remain
`BLOCKED_HARDWARE`. Its timings
(`full_refresh_ms = 1200`, `partial_refresh_ms = 180`, `fast_refresh_ms = 90`)
are placeholders with the right order of magnitude for this panel class, not
measurements. Do not quote them as panel characteristics.

---

## 5. Document format coverage

| Format | State |
|---|---|
| TXT | Working |
| Markdown | Working — a deliberate CommonMark subset (headings, paragraphs, lists, fenced code, quotes, rules, inline emphasis/strong/code/link) |
| JSON | Working — a minimal parser with an explicit nesting limit; the block mapping is simple and documented |
| EPUB | **Working (2026-10-31)** — a bounded pipeline in `crates/document-formats/src/epub/`: ZIP reader (stored + raw-DEFLATE, pinned against zlib reference vectors), minimal XML pull-parser, OPF (title/creator/language/manifest/spine) and an XHTML subset (headings, paragraphs, lists, quotes, em/strong/code, img/hr) → DocumentIR. Not supported: DRM, CSS, images rendering, NCX/nav page lists, exotic XHTML. Verified against a real deflate-compressed fixture. |
| FB2 | **Working** — an XML parser with `windows-1251` decoding, nested sections and the paragraph/emphasis model → DocumentIR. Not supported: binary attachments, exotic entities. |
| PDF, HTML, RTF, DOC, DOCX, ODT, CSV, XLS, XLSX | Not implemented. The IR and renderer interfaces exist for them; the parsers do not. |

Fixed-layout formats (PDF) are deliberately *not* routed through the reflowable
DocumentIR — see ADR 0003. Their renderer does not exist yet.

---

## 6. Typography

The only font is a 3×5 bitmap font written for the preview
(`apps/simulator-cli/src/font.rs`). It exists to prove the pipeline, not to
be readable at length. A real reader needs an embedded subset of a proper
typeface plus a shaping story, and the metrics have to come from the same
font the rasteriser uses — the paginator's `TextMeasurer` interface already
anticipates that.

Pagination currently uses a fixed-advance measurer in the CLI, so line breaks
in the preview are approximate.

---

## 7. Media

* `crates/media-core` defines the pipeline and a mock backend. **No decoder
  is implemented.**
* Hardware video decode is **confirmed at source level** (2026-10-31): the
  RK29xx VCODEC window holds Hantro VEPU/VDPU cores with H.264/VP8 decode;
  see `research/media/RK29-VPU-REVERSE.md`. No bare-metal decoder exists.
* Software AV1/H.264 on a single Cortex-A8 is not assumed to be feasible in
  real time; the honest assessment and the reduced-mode options are in
  `research/media/AV1-FEASIBILITY.md`.
* The `PlaybackPolicy` defaults are deliberately pessimistic (2 fps, frame
  dropping, 400 ms minimum panel interval).

---

## 8. Networking

* `crates/network-core` provides the device trait, a loopback device and the
  capability/tiling logic. **There is no TCP/IP stack and no Wi-Fi driver.**
* The streaming protocol (`crates/streaming-protocol`) is a wire format with
  an encoder, a decoder and validation — it has been exercised host-side
  only.
* The full-screen frame at 4 bits per pixel is 240 KiB, which exceeds the
  per-message payload budget, so frames must be **tiled**. The tiling helper
  exists and is tested; the sender does not exist yet.

---

## 9. The desktop companion

Tauri v2 + Svelte 5 (runes) + TypeScript. It is a development console: it
calls the same domain crates as the firmware and must never be imported by
firmware code.

The **native shell runs** — it was launched and screenshotted on 2026-11-04
(`BACKEND: LIVE`, the 600×800 preview drawing a real page through the real
paginator, rasteriser and scheduler). Getting there took fixing three
things that had never been exercised: there was no binary target at all, the
bundle identifier carried a space, and the backend resolved the repository
root one directory too high, so the native shell offered no documents and
drew a blank panel while the browser (which serves the mock) looked fine.
That last one is now pinned by a test.

What is *still* unverified is the console's own behaviour on hardware: it
simulates the panel, so every timing it reports is the scheduler's
placeholder policy, not the panel's. See
`apps/desktop-companion/README.md` for the exact state.

---

## 10. Things that are deliberately not built yet

To keep the first vertical slice honest, the following were *not* added
because nothing depends on them yet: a scheduler, a VFS, IPC, a widget
toolkit, a font cache, a full TCP stack, a GPU driver.

Adding them before there is a working path would have produced architecture
without evidence.
