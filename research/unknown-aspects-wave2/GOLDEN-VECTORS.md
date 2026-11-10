# Golden Vector Strategy — Touch / EBC / Frame — Wave 2
# teXet TB-176FL

Status: **research + test-strategy document**. No firmware source or hardware was
modified; no code edits are part of this deliverable. This note names what the
repository pins ("golden vectors"), where each kind lives, how it is compared and
re-blessed, and the exact sequences / log lines that a host test or a QEMU boot
must reproduce.

Companions: `docs/research/FONT-AND-GOLDEN.md`, `crates/eink-raster/tests/common/mod.rs`,
`firmware/kernel/src/trace.rs`, `scripts/run-qemu-smoke.sh`,
`research/hardware/TOUCH-PROTOCOL.md`, `research/eink/EBC-FACTORY-DRIVER.md`,
`research/eink/EBC-REFRESH-SEQUENCE.md`.

Confidence labels follow `research/EVIDENCE-INDEX.md`.

---

## 1. Terms used here

- **Golden frame** — an existing `tests/golden/*.pgm` bitmap plus a `.sha256`
  sidecar, compared byte-for-byte at zero pixel tolerance.
- **Golden vector** — the same idea applied to data that is **not** a picture:
  an ordered byte sequence, a register-write list, or an expected console/log
  line. The comparison is exact and (where a sidecar exists) SHA-verified.
- **Golden log line** — one line printed by the kernel/firmware on the UART
  console, treated as a string vector rather than a parsed number.
- Touch rotation `Clockwise` / `CounterClockwise` is still `UNKNOWN`, so any
  touch vector that mentions a panel coordinate is **dual-valued** and both
  candidates must be stored.

General rules (inherited from `crates/eink-raster/tests/common/mod.rs`):

1. Zero tolerance. A differing byte is a real change.
2. A sidecar (`*.sha256`) next to every vector file.
3. `UPDATE_GOLDEN=1 ...` re-blesses. Passing the variable is the only sanctioned
   way to change a golden.
4. The firmware dependency graph stays empty, so hashes are computed by the small
   SHA-256 already in the test common module rather than by a crate.

---

## 2. Touch vectors (CYTOPS, **`i2c-2`**, address `0x71`)

Rule source: `research/hardware/TOUCH-PROTOCOL.md`, `crates/platform-rk29/src/touch.rs`.

### 2.1 Wire-level golden vectors

| Vector name | Bytes on the bus (in order) | Meaning |
|---|---|---|
| `touch-report-read` | `S 0x71, 0x00` (no STOP) `Sr 0x71 <13 bytes> P` | repeated START, one transaction |
| `touch-standby` | `S 0x71, 0x00, 0x02 P` | standby write |
| `touch-report-empty` | `00 00 00 00 …` (13 bytes, status `0x00`) | no fingers; `count() == 0` |
| `touch-report-one` | `xx xx 01 YY YY XX XX 00 00 YY YY XX XX` (status `0x01`) | one finger, second absent |
| `touch-report-two` | as above with status `0x03` | two fingers present |

Canonical ASCII layout of the 13-byte page:

```
byte 0,1  header — IGNORED
byte 2    status (bits 0..3 finger count; bit 1 => second finger)
byte 3-4  finger 0 Y, little-endian
byte 5-6  finger 0 X, little-endian
byte 7-8  finger 0 trailing bytes — IGNORED (pressure slot)
byte 9-10 finger 1 Y, little-endian
byte 11-12 finger 1 X, little-endian
```

Scaling vector (`raw` 11-bit):

```
X_ctrl = (800 * raw_x) >> 11
Y_ctrl = (600 * raw_y) >> 11
```

Boundary vectors that every touch test keeps:

| raw `(x, y)` | scaled `(X_ctrl, Y_ctrl)` |
|---|---|
| `(0, 0)` | `(0, 0)` |
| `(2047, 2047)` | `(799, 599)` |

### 2.2 Seam vectors (host-testable, no hardware)

The seam is `CytopsTouch<H: I2cHal>`. A golden seam vector records the exact
call sequence the factory driver's repeated-START produces:

```
read_report():
  write(CYTTS_I2C_ADDR=0x71, &[CYTTS_PAGE=0x00])
  read (CYTTS_I2C_ADDR=0x71, 13 bytes)
standby():
  write(CYTTS_I2C_ADDR=0x71, &[0x00, 0x02])
```

So a seam golden is the **list of `(addr, bytes-written)` plus the read count**,
not a frame. Current seam golden in code: "wrote the pointer once, consumed one
read" (`crates/platform-rk29/src/touch.rs` test
`the_driver_speaks_the_factory_s_repeated_start`).

### 2.3 Proposed device log vector (future, hardware in hand)

The touch controller does not currently emit a log line (`InputProbe` reports
`skipped:no-touch-driver`). When a real driver lands, the vector to pin is:

```
touch: report status=<st> fingers=<n> x0=<X_ctrl> y0=<Y_ctrl> x1=<X_ctrl> y1=<Y_ctrl> rotation=<Clockwise|CounterClockwise>
```

Empty reports must still print with `fingers=0` and no coordinates, so that a
missing touch is visible on the console rather than silent.

### 2.4 Rotation (UNKNOWN — dual vector)

Both mappings are in-bounds and in code; geometry alone does not decide:

```
Clockwise:        (panel_x, panel_y) = (Y_ctrl, 799 - X_ctrl)
CounterClockwise: (panel_x, panel_y) = (599 - Y_ctrl, X_ctrl)
```

Golden corner vectors (panel corners are `(0,0)`, `(599,0)`, `(0,799)`,
`(599,799)`):

| controller corner `(X_ctrl, Y_ctrl)` | `Clockwise` panel | `CounterClockwise` panel |
|---|---|---|
| `(0, 0)` | `(0, 799)` | `(599, 0)` |
| `(799, 0)` | `(0, 0)` | `(599, 799)` |
| `(0, 599)` | `(599, 799)` | `(0, 0)` |
| `(799, 599)` | `(599, 0)` | `(0, 799)` |

Strategy: store **both** as a single golden with a rotation tag. Never resolve one
into the canonical vector until a device test point is observed; do not delete the
other even when one is chosen, so the regression is bidirectional.

---

## 3. EBC register vectors

Source: `crates/platform-rk29/src/ebc.rs` (`is_factory_sequence`), EBC panel
path `firmware/kernel/src/display.rs::drive_panel`.

### 3.1 Canonical offset sequence (the "EBC vector")

One frame at 22 °C produces exactly **31** writes (it was 28 before the
frame's ending was corrected — `E-269` — and 26 before the factory's
acknowledge was added — `E-270`). The golden offset vector is:

```
0c,10,14,18,1c,50,04,20,2c,30,34,38,50,08,50,24,28,50,24,28,3c,08,00,50,00,3c,3c,3c,3c,3c,50
```

Rules embedded in this vector:

- prefixes `0c..1c` are the five scan parameters, in order;
- `50` (`LINE_COUNT = 0xFFFF`) appears as the factory's repeated "all lines"
  marker;
- border registers `0x40..0x4C` **never appear** (the factory's `ebc_border_set`
  is never called);
- `24` (image address) is written twice: plain (`24`, `28`), then with the
  factory's **addition** (`address + 0xA000_0000` in word 0 and `0` in word 1);
- the image address must satisfy `address & 0xA000_0000 == 0` (addition, not OR);
- the **ending** is the factory's own five writes — `3c` = `0x0000_8028` (the
  whole-page form; the count form is `(count << 9) | 0x28`), then `08` (the
  DSP word), then `00` with **bit 0 clear**, then `50 = 0xFFFF`, then `00`
  again with **bit 0 set** (`research/eink/EBC-FRAME-ENDING.md`);
- the five `3c` after it are the factory's **acknowledge** — the handler
  writes its own shadow to `REG 0x3C` five times
  (`research/eink/wave3/EBC-IRQ.md`);
- the last `50` is the **completion** write, after the frame is done.

Fixed values a golden vector pins beyond offsets:

| register | value |
|---|---|
| `0x0c` (`SCAN_PARAM_1`) | `0x01510014` |
| `0x10` (`SCAN_PARAM_2`) | `0x014f0023` |
| `0x14` (`SCAN_PARAM_3`) | `0x02750004` |
| `0x18` (`SCAN_PARAM_4`) | `0x02610008` |
| `0x1c` (`SCAN_PARAM_5`) | `0x02580320` |
| `0x50` (`LINE_COUNT`) | `0x0000ffff` |
| `0x04` (`SCAN_CTRL`) | `0x00e16403` |
| `0x20` (`WIN_DSP`) | `0x000107c0` (control 0 + fixed flags) |
| `0x2c` (`WIN_DSP_2`) | `0x02580380` |
| `0x30` / `0x34` (`WIN_DSP_3`/`4`) | `0x02580320` |
| `0x38` (`WIN_DSP_5`) | `0x00080024` |
| second `0x24` | `image_address + 0xA000_0000` |
| word after it (`0x28`) | `0x00000000` |

DSP control word depends on the mode family:

| mode group | `DSP_CTRL` value written |
|---|---|
| 0, 9, 11, 12 | `0xC8030000` |
| 1, 5, 8, 10 | `0xD8030000` |
| 2, 3, 6, 7 | `0xF8030000` |

### 3.2 Log golden lines (exact, as printed)

Kernel console, at 22 °C, after a successful boot:

```
panel: 31 writes seq=factory offs=0c,10,14,18,1c,50,04,20,2c,30,34,38,50,08,50,24,28,50,24,28,3c,08,00,50,00,3c,3c,3c,3c,3c,50
panel: geometry=600x800 words=120000 irq=0x00000010 img=ok codes=1200000/10ph win=0x02580320
```

`codes=1200000/10ph` is the drive-code vector size:
`600 * 800 / 4 = 120 000 source words`, times 10 phases at 22 °C
(`crates/eink-simulator`'s vendor phase counts for the synthetic waveform) =
`1 200 000` bytes. The second number (phases) is temperature-dependent and is
itself a golden vector per temperature.

### 3.3 Boot-trace vector (exact, from `trace::boot_trace`)

```
--- tb176fl boot trace ---
heap used: 6491880 bytes
reader: books=1 bytes=2574 pages=3 page=0 toc=4 hits=3 ink=68277
display: mode=Full phases=10 region=600x800+0+0 changed=68277 measured=true
[00] BOOT_ENTER qemu:realview-pb-a8
[01] STACK_READY sp=__stack_top
[02] BSS_READY bss+data=ok
[03] EXCEPTIONS_READY vectors=16,vbar=set
[04] MMIO_READY uart=ok
[05] TIMER_READY pending
[06] MEMORY_READY heap=16M,alloc=ok
[07] STORAGE_PROBE ram-fs=ok,nand=absent
[08] DISPLAY_PROBE plan=measured
[09] INPUT_PROBE skipped:no-touch-driver
[10] NETWORK_PROBE skipped
[11] UI_READY boot-complete
TB176FL_BOOT_OK
```

The smoke gate (`scripts/run-qemu-smoke.sh`) also requires these ordered
milestones and the sentinel `TB176FL_BOOT_OK`; any change to the sequence order
fails the gate.

Touch-related expected line is deliberately `skipped:no-touch-driver`: the
absence of a touch driver is reported honestly rather than claimed as a probe.

---

## 4. Frame vectors (the panel's frame)

The frame side already has golden coverage (`docs/research/FONT-AND-GOLDEN.md`);
the strategy here is only to list what is pinned and at what geometry.

- Geometry: **600 × 800 portrait, 4 bpp** (`Gray4`), i.e. 120 000 source
  words and 60 000 bytes of raster data (two pixels per byte, even x in the
  low nibble).
- Pack vector (`PixelWord`): 4 pixels per 16-bit word, first pixel in the low
  nibble, order `word & 0xF, (word >> 4) & 0xF, (word >> 8) & 0xF,
  (word >> 12) & 0xF` (see `pack_gray4_frame`).
- Golden corpus (`tests/golden/*.pgm` + `.sha256`): `hello`, `epub-sample`,
  `table`, `markdown`, `json`, `csv`, `picture`, `russian`, `ui-home`,
  `ui-settings`, `partial-update`, plus `partial-update-plan` as a text golden
  (`check_golden_text`, exact string match), and `docx-sample`.
- Zero pixel tolerance; sidecar SHA-256 checked first; `UPDATE_GOLDEN=1`
  re-blesses.
- Frame drive codes: one byte per source word per phase, stored in the EBC's
  image buffer. Size vector `codes = words * phases` (1 200 000 bytes at
  22 °C). Because the vendor phase table is a broadcast, the codes are a
  deterministic function of the frame alone — a good candidate for a *new*
  binary golden (`tests/golden/frame-codes-*.bin` + sidecar) once the
  temperature coverage is fixed.

---

## 5. Where the new vectors would live (proposed, not created here)

- `tests/golden/touch-*.bin` — 13-byte report pages and seam transcripts.
- `tests/golden/ebc-frame-*.txt` — register-write transcripts (offset +
  value, comma separated) via `check_golden_text`.
- `tests/golden/frame-codes-*.bin` — drive-code dumps.
- Existing `tests/golden/*.pgm` and `*.txt` keep the frame side.

Naming stays `kebab-case`, one concept per file, so `UPDATE_GOLDEN=1` can
re-bless a class without touching others.

---

## 6. Validation (no code changes involved)

- Host (EBC + golden machinery):
  `cargo test -p texet-eink-raster golden`
  `cargo test -p texet_platform_rk29 ebc`
  `cargo test -p firmware_kernel` (host trace tests)
- Kernel golden (QEMU):
  `bash scripts/run-qemu-smoke.sh` must print the exact `panel:` lines and
  trace of §3.2 / §3.3, exit status 0 (timeout 124 allowed).
- Mission gate: `scripts/check-mission-rules.sh`.

---

## 7. Open blockers (not settled by this note)

1. **Touch part number and rotation sense** (`Q-006`) — zero evidence from
   firmware; both rotation literals stay as candidates (§2.4).
2. **Real touch protocol traffic** cannot be captured without the device; the
   device must be reached through the UART (console) or loader route before the
   touch golden vectors can be validated on hardware.
3. **Per-temperature phase counts** beyond the synthetic waveform used by the
   firmware path are not committed (third-party waveform container).
4. **Drive-code golden** is proposed but not yet committed; the size vector
   (`words * phases`) is the contract to pin it against.
5. **VCOM / TPS65185 voltage values** remain hardware-side and must never be
   treated as golden programming targets (see `TPS65185-REGS.md` safety note).

Until those close, touch and EBC-frame vectors above are *host-side* goldens
over recovered knowledge, not hardware-verified measurements.
