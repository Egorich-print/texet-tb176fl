# Known Limitations

Stated plainly, with the reason for each. Nothing here is a surprise: it is
the honest boundary between what has been built and what has been *proven*.

---

## 1. Nothing has run on the physical device

The teXet TB-176FL was not available during this work. Consequently:

| Claim | Actual status |
|---|---|
| "The kernel boots" | **QEMU-verified only** — on QEMU's `realview-pb-a8` (ARM Cortex-A8). It has not executed on teXet silicon. |
| "The E-Ink driver works" | There is **no E-Ink driver**. The panel interface was recovered from the factory ROM; the controller protocol is still unknown. |
| "Touch works" | No touch driver. |
| "Wi-Fi works" | No network driver. The controller was identified but no bare-metal driver exists. |
| "Storage works" | No NAND driver. |

`qemu-verified` and `hardware-required` are used consistently throughout the
repository to keep this distinction visible.

---

## 2. The RK2918 has no verified register map

The factory image does **not** contain the peripheral base addresses, and
there is no physical device to read them from. Consequences:

* `firmware/kernel`'s `rk2918` feature is **off by default** and compiles
  only.
* The RK2918 UART base (`0x11000000`) comes from public documentation, not
  from this device — it is labelled `PROVISIONAL` in the source.
* No driver in this repository writes to any RK2918 register.

Writing drivers against guessed addresses is exactly how a device gets
bricked, so this is a deliberate wall, not an oversight.

---

## 3. The E-Ink panel is still a black box

Recovered from the factory ROM (`VERIFIED`):

* the panel is driven through `/dev/graphics/fb0`;
* an "EPD mode" extension exists (`requestEpdMode(int)` ioctl);
* a partial-write path exists (`"write partial (%d of %d)"`);
* the frontlight is a sysfs LED (`/sys/class/leds/lcd-backlight/brightness`).

**Not** recovered (`UNKNOWN`):

* the panel part number and controller type;
* the controller register map and command protocol;
* the waveform/LUT format and how waveforms are selected;
* the temperature-compensation mechanism;
* which refresh modes the panel really implements and their timings;
* the meaning of `WAV_ADDR = 0x6be00000` in practice.

The refresh *scheduler* in `crates/eink-core` uses the generic vocabulary of
this panel class (`Full`, `Partial`, `FastMono`, and the
`Full`/`Partial`/`Fast` waveform profiles). Those names describe intent, not
a confirmed teXet capability.

---

## 4. The ghosting model is artificial

`crates/eink-simulator` models residual image with three hand-tuned
coefficients (`partial_residue`, `fast_residue`, `full_residue`). It exists
so the scheduler can be exercised — ghosting accumulates, a full refresh
clears it — and it is **not** a physical simulation. Its timings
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
| EPUB | **Stubbed.** `parse()` returns `ParseError::Unsupported`. Needs a ZIP reader (including DEFLATE), an OPF reader and an XHTML pull-parser. |
| PDF, FB2, HTML, RTF, DOC, DOCX, ODT, CSV, XLS, XLSX | Not implemented. The IR and renderer interfaces exist for them; the parsers do not. |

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
* Hardware video decode is **unconfirmed** for this SoC; see
  `research/media/H264-VPU.md`.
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
firmware code. Whether it can actually start on this machine depends on
Tauri's system dependencies (WebKit); see
`apps/desktop-companion/README.md` for the exact state.

---

## 10. Things that are deliberately not built yet

To keep the first vertical slice honest, the following were *not* added
because nothing depends on them yet: a scheduler, a VFS, IPC, a widget
toolkit, a font cache, a full TCP stack, a GPU driver.

Adding them before there is a working path would have produced architecture
without evidence.
