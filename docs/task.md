# 20 декабря 2026 · офлайн-реорганизация teXet

Сверить дерево с Git, агрегировать локальные зоны без раскрытия имён, дать Qwen4 старт, факты и карту переносов. Разделить крупные реализации без изменения поведения. Принятие: исходный индекс сохранён, контроль границ и ссылок, производные, полный gate и внешнее ревью. Без стенда, новых сессий, коммита и правок handoff-qwen/next.

## Архив · 13 Dec 2026 · UI and first readable Home · baseline 68589b0

Work offline only. No device access, reset, approval, write, publication or global changes. Use netac-cargo serially, including gate children via PATH. Never replace historical hardware evidence or bless unreviewed goldens.

1. Inventory both host and firmware UI surfaces. Capture before states, classify reproduced layout, type/raster, dirty refresh and driver problems separately. Compare 2–3 Home directions with production renderer; root chooses and documents the system. Implement across screens, edge states and actual input paths.
2. Compare native 600×800 frames pixel by pixel including 4-bit panel packing. Exercise transitions on persistent glass. Review screenshots before updating references. Preserve baseline. Measure heap and image size.
3. Model history/current DDR fetch, orientation, remainder and LUT behavior with discriminating offline fixtures. Review held-VCOM reachability and faults. Only prepare a held, single-pass offline candidate via scripts/build-board-image.sh, SHA, host reference, stop/rollback plan. No authorization implied.
4. Host and both kernel tests, ARM Clippy -D warnings, QEMU, companion, mission and full logged gate, independent review + fixes (max two rounds). Log results and handoff. Only a user-assessed lit, cue-matched photo with ЧАСЫ, НЕДАВНИЕ, БИБЛИОТЕКА can prove readability; hardware remains STOP.

---

# Fixed held VCOM — offline control, 2026-12-12

Plan an opt-in reset → Home control on the Board92 baseline without programming
VCOM. No VCOM1/2 writes or PROG, including on failure. Verify held code and
power-good before drive. Fail closed with cleanup on mismatch, read or settle
error. Keep sweep and probe out. Prove with host tests. No device access.
See target/night-repeat-audit/REPORT.md for the newer stop conditions.

# Task — Board83: turn the proven payload into panel drive

The payload is settled; the glass is not. Board83 packs Home with the vendor's
own tiling read out of `gralloc.rk29board.so` — 600 rows of 448 B, 800 px of
content and 48 B of pad per row, page column `x` at row `599 - x`, low nibble
for an even `y` — and hands it over through the vendor's `0x24` (history) /
`0x28` (pending) pair before the per-mode switch. The host renders the same
frame, packs it with `pack_mode1_payload` and its CRC equals the number the
board prints (`0x259A2CFF` for Home, `0x85240654` for the diagnostic pattern).
A four-quadrant 0/8/15/3 pattern under that same tiling is still a blank field
on the glass in good light, so every tiling the 600 x 448 slot can hold is
spent and VCOM is not the blocker (`docs/MISSION-STATE.md` sections 143–146,
`docs/BOARD83-STATUS.md`). This revision asks exactly one question: **what turns
the image buffer into a panel drive?**

- The three open questions, in the order the evidence supports them. Which of the
  pair the DSP actually displays. How `REG 0x2C = 896 | (600 << 16)` divides lines
  from pixels per line — `info[0xB0]` 896, `info[0xB4]` 600 at `0x199D58` — and
  whether the 96-pixel tail of each 896-pixel line is clocked out or skipped.
  Whether the TPS65185 `ENABLE` word gates a rail the glass needs: our frames run
  at `0x3F` where `power_on` wrote `0xAF`, the factory keeps `0xAF` through its
  frames, and our `finish_vcom_program` toggles GPIO 217 — a power edge that
  clears the part's registers (`E-291`) — with nothing rewriting the mask before
  the frame.
- Answer them from the archive before the board is touched. The binary, the
  userland and the waveform are in `docs/BOARD83-STATUS.md`'s evidence table;
  `docs/EMULATOR-PLAN.md` is the host-only route, and the next board revision is
  chosen by that answer rather than by another tiling.
- When a revision is chosen, change one thing. The delivery chain is not in
  question and stays as it is: one image from `scripts/build-board-image.sh`,
  registration with its exact SHA-256, approval bound to those bytes, a fresh
  full backup, a live read compared equal, a passing `board-write-preflight.py`,
  one hand-typed `w boot` (never a script's unattended action), a full read-back
  with the loader's own digest and all applicable rules, one boot.
- Keep the diagnostic pattern and the UART line that prints the mode, both roles
  and addresses, the stride, and a CRC-32 of each DDR buffer. They are how a
  capture tells two buffers apart without the glass.
- Do not re-open the tiling, the packer, the geometry table, the LUT row or the
  VCOM level: each is measured and closed (sections 139.2, 139.5, 141.3, 146).
  Do not force CRU bits, do not repack OEM, do not use `M`/`B`, `l`/`L`, or
  `e`/`j`/`P`.

## What success is not

- **A frame-done IRQ is not evidence of pixels.** `frame done`, `irq=0x02`,
  `ui: frame=home` and `TB176FL_BOOT_OK` say the EBC finished its schedule. They
  have been green through every revision whose glass never moved. A boot marker
  is not a pass; it is the precondition for looking.
- **A payload CRC proves bytes, not glass.** `crc_cur=0x85240654` matching the
  host byte for byte is exactly why the diagnostic is believed — and that frame
  showed nothing. A matching CRC moves the question further downstream; it never
  answers it.
- **A blank panel in good light is a refutation of the frame path as built, not
  of the pattern.** Say which photograph was exposed well enough to be read, and
  call the rest undetermined.

## Acceptance criteria

- One boot with paired photographs: the reset field, the Home frame, and the
  retained state after `TB176FL_BOOT_OK` — the marker, spelled exactly like
  that — with the front light on and the room's light under control.
- In that retained photograph, **two different labels are legible**, and **one of
  them is at the bottom** of the page.
- The layout and the **orientation** are the page's own: header where the page
  puts it, no quarter turn and no mirror.
- **No band crosses the interface.** A band over the page is a failure even when
  the labels can be guessed.
- The **picture is retained** after `TB176FL_BOOT_OK` — not only painted and lost
  with the frame. The retained state is the one that counts.
- A glare, a reflection or a focus defect that hides the lower half is
  "undetermined": neither success nor refutation, and the photograph is retaken.
- The capture is read as lines (`scripts/capture_lines.py`, then
  `scripts/session-report.py`), never `grep`ped as a raw log: a number lost at a
  chunk boundary reads as absent (`E-314`).
- `bash scripts/gate.sh` passes into its own log, and the host tests of every
  touched crate stay green.
- One board image built by `scripts/build-board-image.sh`, registered and
  approved by exact SHA-256, backed up, preflighted on a live read, written once
  by a hand-typed `w boot`, read back whole with the loader digest and all
  applicable rules.

## Historical — Board78 (superseded)

Board78 tested whether the first paired mode-3 Home should skip the ten
scan/window register rewrites the reset had just programmed. Its criteria —
a recording HAL showing the Home trace minus exactly those ten writes, a
one-shot permission bound to one attempt, the three-way snapshot outcome
(`measured and equal` / `measured and wrong` / `not measurable`), and the four
named reset regressions — are **superseded and were answered**: the skip was
actually taken on the board (`geometry=reused` 202.619 s) and the glass still
showed no page. Geometry is excluded as a variable (section 139.2), so the
experiment is not repeated.

The stride claim in the earlier revision of this file — that the packer had been
moved to "the straight 896 x 300 form" — is also **superseded**: section 143
reads the vendor's producer as 600 rows of 448 B, and an 896 x 300 payload is a
shear in that window, which is what Board80's diagonal stripes were.

The measurements of Board78, Board79, Board80 and Board82 stay where they were
written: `docs/MISSION-STATE.md` sections 138–142.

## 18 Dec 2026 — v91 instrumented probe → v92 Home

Preserve earlier work. Map factory Home → packed pair → EBC → panel with numeric
provenance and gaps. Test competing delivery hypotheses offline and in one
instrumented v91 boot before v92. Only proven readable registers, no electrical,
clock, EEPROM or blind bus probes. Keep all admission checks. Use only confirmed
compatible OEM fixes for v92. Each boot write requires its own live preflight,
backup, hash approval and complete read-back verification. Root operator only.
Compare lit PHOTO home against same-build reference; report shutdown separately.

## 2026-12-20 · OEM FULL after v101 (current)

Inventory all original TB-176FL images and all hardware/software components,
trace their operation with binary evidence and version boundaries. Collect
individual agent findings in reports/oem-full-20261220/. Resolve v101 boot
tail HOLD offline before any new board action. Only confirmed compatible
changes into a fresh real Home board build; test, full gate, independent review,
then if admitted single boot write with all safeguards including tail, camera
and reconstructed UART vs same-build reference. Only lead operates hardware.

---

# Виртуальная читалка для компьютера

Дать один запуск читалки с настоящими кадрами `ReaderApp` размером 600×800. Клик по экрану передаёт координаты приложению. Кнопки вокруг экрана и клавиатура управляют той же сессией. Сценарий приёмки: «Главная» → «Библиотека» → книга → следующая страница → меню → назад. Использовать карту из `assets/card.img` и по возможности принимать локальную книгу при запуске. Проверить кадры, переходы и запуск окна. Сборка и работа виртуальной читалки должны быть доступны без подключения устройства или ARM-эмулятора.
