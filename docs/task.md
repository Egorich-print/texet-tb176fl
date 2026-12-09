# Task — Board72's negative result, a trustworthy UART, and the 0x28 question

**Updated:** 2026-12-09
**Status:** open — the next image is not built, and nothing in this brief authorises a write.
**Record:** `reports/board50-2026-12-07/REPORT.md` §§13–14;
`research/device/prepared-images.json` (`board72-pre-rail-scan`).

This is the current engineering brief: what the last visit settled, what it did
not, and the smallest evidence-bound next step. It is a work order for a plan,
not a plan — nothing here changes code or touches the board by itself.

## 1. Where the board stands

| Fact | How it is known |
|---|---|
| `board72-pre-rail-scan` is on `boot`, written once on 2026-12-09 | preflight against a live read-back PASS; a full 16 MiB backup; post-write read-back PASS over all 660 image pages; the loader's digest `6341edd4…` and all eight of its rules accept the image; the 14 073 856 bytes beyond the image are byte-identical to the backup |
| the image is `dc634477…` | the registered sha256 the approval is bound to |
| EBC register `0x04` is written **at power-on, before the TPS65185 rail** | the one change this image carries, built by `scripts/build-board-image.sh`; the frame's own scan-control write is skipped for this image (`firmware/kernel/src/panel_hw.rs`) |
| the rail was good around the frame | `power_good=0xFA` before the frame and after the settle |
| the controller finished the frame with the factory's table | `frame=done`, 637 ms, `crc=0x0aac1d35`, 54 phases — the same controller result as Board71 |
| the scan word did not move | `pre-rail scan=0x00E16403` at 76.161 s, before the first post-power-on rail snapshot at 76.878 s, and the same value read back after the frame |
| the GDOE/SDOE mux fields read 0/0 | a read-only measurement; it does **not** name the peripheral that drives those pads (`E-253`) |
| the boot completed | the capture covers the Home photo cue, the hold, and `TB176FL_BOOT_OK` at 328.018 s |
| the photograph is **negative** | the owner's 2026-12-09 04:40 photo (supplied inline, not stored in the tree) shows the same Android USB-connection screen, dark left edge and vertical streaks as `research/device/panel/board71-glass-20261207.png`; the verdict is "nothing new versus board71" |

The visual result is therefore **negative**: no visible improvement. It is *not*
proof that zero ink moved — a photograph resolves contrast, not bytes, and a
change below its resolution looks exactly like this. `PHOTO home` is a log cue,
not a reading (`E-407`), and `moved=480000/480000` is a mask prediction
withdrawn as evidence (§13).

## 2. What Board72 excludes — and what it leaves

- **Moving the scan write before the rail did not help on its own.** Board72
  skips the per-frame rewrite; pre-rail and end-of-frame read-backs both show
  `0x00E16403`. This says what the bus returned, not what the glass drew.
- **The output enables (candidate 2) are still a measurement.** GDOE and SDOE
  read function 0, and 0 is GPIO by the factory's own mux table (`E-253`);
  which peripheral would drive those pads is unknown. This is not a licence to
  write them.
- **Register `0x28` (candidate 3) is untouched by this run.**

## 3. The next question: what the factory puts in 0x28

The factory's own 28-register table records row 16 as a **runtime pointer**,
`0x28 = *(ebc_info+0x174)+4`, written by `ebc_image_addr_set` (file `0x199E8C`);
this tree writes `0x00000000` (`firmware/drivers/src/lib.rs`). The factory
clears it on another frame-start path. Resolve the mode-3 ordering and compare
DMA buffer indexing before inferring a required nonzero write. The note
calls the value "the factory's buffer-queue descriptor" and leaves its relation
to the image buffer **unsettled**
(`research/eink/wave3/EBC-REGISTER-VALUES.md` §2 row 16, §5 question 3). Two
neighbours are equally unmodelled: the run-time chunk count and the `dc`
shadow (§5 question 1), and the DSP RAM aperture (§5 question 4).

Evidence-bound means, in this order:

1. Recover the descriptor from the factory kernel already in the tree
   (`research/device/rkflashtool/kernel-from-device.bin`), writing down each
   offset and each pointer's provenance **before** an image is built.
2. Only when the pointer's origin and the `+0x24` word's meaning are recorded
   may an image **read** `0x28` and the descriptor at run time and print them
   beside the frame.
3. A **write** to `0x28` needs a value whose source is the board's own buffer
   and whose meaning is established. A copied pointer or a guessed constant is
   not allowed; if that is not established, the visit is read-only.

Two measurements come first, and both are read-only:

- Read `0x28` and, if it points into RAM, the descriptor it names, then compare
  that with the factory dump's post-bring-up state: is the pointer ours to
  supply, or is it filled by the factory's own boot path?
- Finish the output-enable measurement with `iomux::read_function` against the
  pads the **factory's** table names, not this tree's names: `gdoe=Some(0)`
  `sdoe=Some(0)` is already on the console, and `E-253` says a zero field
  proves nothing until that comparison exists.

## 4. A trustworthy UART is a condition of every number above

- The adapter reads in ~40-byte chunks, so a console **line** spans several.
  On the board's own capture `grep -c 'per-phase='` returns **0** while the
  number is present, whole (`E-314`).
- Rebuild the capture into lines with `scripts/capture_lines.py` and read it
  with `scripts/session-report.py`. Never read a number out of the raw log.
- The panel's summary prints **after** the photograph wait (report §5). A
  capture that ends inside that window has not seen it; plan for more than
  500 s.
- An early line that is missing is a fact about the **capture**, not the board
  (`E-317`).
- A partial or cut line is UNKNOWN — never zero, never success.

## 5. Safety — unchanged, and not relaxed by this brief

- A write happens only with an approval bound to the registered sha256
  (`research/device/write-authorisation.json`). The agent's own approval is
  accepted only when the four machine-checked conditions hold: the file is
  registered with that exact sha256; a preflight against a **live read-back**
  passed; a backup of the partition exists with its own sha256; and a post-write
  read-back plus the loader's digest and rules passed.
- Build a board image only with `scripts/build-board-image.sh`; never hand-link
  one, and never reuse the default target ELF — it is the QEMU model.
- Destructive `rkflashtool` verbs stay forbidden; `b` only through
  `scripts/loader-reset.sh`.
- Do not force SCL/SDA, change pulls, transfer a voltage or a waveform, or drive
  the panel "to see what happens".
- One variable per image: an image that changes two things cannot be read.

## 6. Acceptance criteria for the next visit

- [ ] The `0x28` descriptor — offset, pointer provenance, `+0x24` meaning — is
      recorded from the factory kernel before any image is built.
- [ ] The image prints the `0x28` read-back and the descriptor fields **before**
      the frame, and the frame result **after** it; if the value is not
      established, it writes nothing.
- [ ] The capture is rebuilt into lines and carries the panel summary whole,
      with `per-phase=` at its end.
- [ ] The visit has a photograph taken with the room light on, or is recorded as
      negative; `PHOTO home` and `moved=` are used as evidence in neither
      direction.
- [ ] If the glass still does not move, the run names which candidate of §13 it
      has excluded **with a number**, not with a story.

## 7. Out of scope

- Any change to the gate or to the documentation checks to make a step pass.
- Any hardware write that does not meet §5.
- A second variable in the same image, or a stack change: same crates, same
  image format, same panel model.
