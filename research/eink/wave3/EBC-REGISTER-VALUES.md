# EBC register values: are the 28 writes our driver makes the factory's values?

**Status:** audit note, 2026-11-09. No project file was changed.
**Question.** `is_factory_sequence` (`firmware/kernel/src/display.rs:322`) checks the 28
register *offsets*, the image word, the second word and the completion word — **not the
other values**. So "the sequence is the factory's" currently means "the addresses and
their order are the factory's". This note checks the **values**.

**Sources.** Factory side: `research/device/rkflashtool/kernel-from-device.bin`
(VA base `0xC0408000`, `file_offset = VA − 0xC0408000`), disassembled with capstone
5.0.7. Every offset below is a **kernel-file offset**. Our side: a throwaway program
(`/tmp/ebc-values/dump/`) that calls the kernel's own `display::drive_panel` and prints
the recorded writes:

```
cd /tmp/ebc-values/dump && cargo +1.99.1 run
# sequence_ok=true writes=28 phases=10 window_word=0x02580320
```

---

## §0 The one-paragraph answer

Of the 28 writes, **20 carry the factory's value on this board, 7 differ, and 1 cannot
be checked**. The whole *prepare* block is the factory's byte for byte — the five scan
parameters `0x0C`…`0x1C`, the line count, the scan/timing control `0x04`, the window
block `0x20`…`0x38`, the line count — **VERIFIED** against the factory's own
instructions, and all *board-derived* — from the board's `ebc_info`, so they would
differ on another board. The frame's DSP word `0x08 = 0xF8030000` and every
`0x50 = 0xFFFF` are the factory's too. The seven that differ are the **image-address
pair** (`0x24`/`0x28`), the **image address with the flag added**, and five of the
**closing control words** (`0x3C`, `0x00`, `0x00`, `0x3C`, `0x00`). The most load-bearing
is the image address: the factory's word there is the **physical** address of its own
134 400-byte image buffer; ours is a bare-metal heap address with a Linux-era offset
added — the project itself printed that one as `img=BAD`.

---

## §1 The two tables

Factory functions: `ebc_panel_scan_set` (0x199C24), `ebc_power_set` (0x19D18C),
`ebc_win_dsp_set` (0x199D20), `ebc_dsp_ctl_set` (0x199E24), `ebc_image_addr_set`
(0x199E68), `ebc_frame_start` (0x19A7BC). Our code: `crates/platform-rk29/src/ebc.rs`
unless noted, `crates/platform-rk29/src/mode.rs:118`, `firmware/drivers/src/lib.rs`.

|#|off|factory value|factory file|our value|our code|class|
|---|---|---|---|---|---|---|
|0|0x0C|`0x01510014`|0x199C70|`0x01510014`|ebc.rs:288|matches (board-derived)|
|1|0x10|`0x014F0023`|0x199C94|`0x014F0023`|ebc.rs:288|matches (board-derived)|
|2|0x14|`0x02750004`|0x199CC0|`0x02750004`|ebc.rs:288|matches (board-derived)|
|3|0x18|`0x02610008`|0x199CE8|`0x02610008`|ebc.rs:288|matches (board-derived)|
|4|0x1C|`0x02580320`|0x199D04|`0x02580320`|ebc.rs:288|matches (board-derived)|
|5|0x50|`0x0000FFFF`|0x199D18|`0x0000FFFF`|ebc.rs:635|matches|
|6|0x04|`0x00E16403`|0x19D240|`0x00E16403`|ebc.rs:75|matches (board-derived)|
|7|0x20|`0x000107C0`|0x199D3C|`0x000107C0`|ebc.rs:389|matches (board-derived)|
|8|0x2C|`0x02580380`|0x199D58|`0x02580380`|ebc.rs:389|matches (board-derived)|
|9|0x30|`0x02580320`|0x199D74|`0x02580320`|ebc.rs:389|matches (board-derived)|
|10|0x34|`0x02580320`|0x199D90|`0x02580320`|ebc.rs:389|matches (board-derived)|
|11|0x38|`0x00080024`|0x199DB8|`0x00080024`|ebc.rs:389|matches (board-derived)|
|12|0x50|`0x0000FFFF`|0x199DCC|`0x0000FFFF`|ebc.rs:635|matches|
|13|0x08|`0xF8030000`|0x199E24|`0xF8030000`|mode.rs:118|matches|
|14|0x50|`0x0000FFFF`|0x199E60|`0x0000FFFF`|ebc.rs:635|matches|
|15|0x24|runtime `*(ebc_info+0x170)+4`|0x199E7C|`0x05005338` (host heap)|lib.rs:248|**unverifiable**|
|16|0x28|runtime `*(ebc_info+0x174)+4`|0x199E8C|`0x00000000`|lib.rs:248|**differs**|
|17|0x50|`0x0000FFFF`|0x199EA0|`0x0000FFFF`|ebc.rs:635|matches|
|18|0x24|`(ebc_info+0x158)+0xA0000000`|0x19A82C|`0xA5005338`|lib.rs:256|**differs**|
|19|0x28|`0x00000000` (`mov r6,#0`)|0x19A83C|`0x00000000`|ebc.rs:590|matches (modes 0/9/11/12 only)|
|20|0x3C|`0x8028` (full page)|0x19AAF4|`0x00000028`|ebc.rs:661|**differs**|
|21|0x08|`0xF8030000` (shadow, bit 27 on)|0x19AB18|`0xF8030000`|ebc.rs:662|matches|
|22|0x00|`0x000000FD` (`dc\|0xFC`, then `\|1`)|0x19AB3C / 0x19AB74|`0x00000001`|ebc.rs:663|**differs**|
|23|0x50|`0x0000FFFF`|0x19AB50|`0x0000FFFF`|ebc.rs:664|matches|
|24|0x00|`0x000000FD`|0x19AB74|`0x00000001`|ebc.rs:665|**differs**|
|25|0x3C|`0x8028` (the only frame-path 0x3C)|0x19AAF4|`0x00000228`|ebc.rs:666|**differs**|
|26|0x00|`0x000000FD`|0x19AB74|`0x00000001`|ebc.rs:667|**differs**|
|27|0x50|`0x0000FFFF`|0x19AC3C|`0x0000FFFF`|ebc.rs:698|matches|

The board's `ebc_info` behind rows 0–12 was re-verified from the factory's own
`set_epd_info` (0x19D470): `0x320`/`0x258` at `+0x94`/`+0x98`, `0x14`/`0x0F`/`0x04`/
`0x14` at `+0x9C`…`+0xA8`, `0x380`/`0x258` at `+0xB0`/`+0xB4`.

---

## §2 The rows that differ

**16 — `0x28 = 0`.** The factory's op-table call `ebc_image_addr_set` writes a *runtime
pointer* to `0x28` (the DSP buffer descriptor's field 4, 0x199E8C); we write zero. An
**unmodelled input**: the value is the factory's buffer-queue descriptor.

**18 — the image address with `0xA0000000` added.** The factory writes
`(ebc_info+0x158) + 0xA0000000` (0x19A82C); we write `code_buffer.address() +
0xA0000000`. Both are "the image buffer's address, offset" — but the addresses are of
different kinds (see §3), so this is a **defect**, not a difference of value. It is the
row that decides whether the EBC reads the frame at all.

**20, 25 — the two `0x3C` writes.** The factory's frame path writes `0x3C` **once**, at
the start of the DSP copy: `0x8028` for the full-page branch (0x19AAF4) or
`(count<<9)|0x28` for the tail branch (0x19ABD4), where `count` is the runtime chunk
counter at `ebc_info+0x04`. A full frame is 134 400 bytes = 2 100 chunks, so the
full-page branch is the one a refresh takes, and the factory's value is `0x8028`. Our
`0x28` is the `count = 0` form and our `0x228` is the tail form with `count = 1`. Both
**differ**. Not a wrong constant so much as an unmodelled runtime input.

**22, 24, 26 — the three `0x00` writes.** The factory's `0x00` is a *shadow* kept at
`ebc_info+0xDC`: in the full-page branch `dc | 0xFC` (stored 0x19AB3C) and then `| 1`
(0x19AB74) — `0xFD` when the shadow's other bits are zero. We write `0x01` three times,
which is the value the **convergence** path (0x19AA2C) produces for a shadow of
`0x01` — the form used by modes 0/9/11/12, not the form our mode takes.
**Unmodelled input**, but the effect is a different control word on the controller's
"go" register.

**No row is a plain wrong constant.** Six of the seven are runtime values the factory
computes and the project substitutes with constants; only row 18 is a different *kind*
of address.

---

## §3 The image address

The factory's image buffer is **`ebc_info + 0x158`**: a buffer allocated **once**, in
`rk29_ebc_probe` (file 0x19C2A0), sized
`(ebc_info[0xB4] × ebc_info[0xB0] + 3) >> 2` = (600 × 896 + 3) >> 2 = **134 400 bytes** —
one byte per four pixels over the 600 × 896 window. It is the buffer the host-side
transform writes into (`full_win_mode_data_change`, `strb` at 0x199FB0), so it is a
**kernel virtual address**. `ebc_frame_start` loads it, adds `0xA0000000` (0x19A820) and
writes the result to `REG 0x24` (0x19A82C).

That addition is this board's **virtual→physical conversion**, not a "start flag": the
board's kernel maps `VA = PA + 0x60000000` (the parameter block's `KERNEL_IMG=0x60408000`
is entered as VA `0xC0408000`; `/proc/iomem` reads `System RAM 60000000-6bdfffff` and
`Kernel text 0x60430000`), and `0x60000000 + 0xA0000000 = 2^32`. The word in `REG 0x24`
is therefore the buffer's **physical** address in the board's RAM window. The numeric
value is a run-time heap address — **UNKNOWN** statically — but its provenance, size and
meaning are **VERIFIED**.

This is where we are wrong. Our kernel is bare metal, linked at the **physical** address
`0x60408000` (`firmware/kernel/linker/board.ld:122`), so our `CodeBuffer` address is
*already* physical. Adding a Linux-era `0xA0000000` turns `0x60A00000` into
`0x00A00000` — not RAM on this board (RAM is `0x60000000`–`0x6BDFFFFF`, `ebc buf`
`0x6BE00000`, `win1 buf` `0x6BF00000`). The factory's offset must not be applied to an
address that is already physical. Two consequences: the word we write to `0x24` is wrong
on the device (not merely "unusable"); and the project's own predicate is wrong too.
`image_address_is_usable()` (`ebc.rs:228`) demands bits 29 and 31 clear — but the
**factory's own word** is a physical address around `0x60xxxxxx`, which has bit 29 set.
The rule rejects the factory's value too, so it cannot be the factory's constraint.
That is why the board printed `img=BAD`.

---

## §4 What "seq=factory" overstates

`is_factory_sequence` (`display.rs:322`) compares the 28 offsets against a hard-coded
list, checks the image word equals `address + 0xA0000000`, checks the second word is
zero, and checks the last write is `0xFFFF`. It therefore establishes the **offsets** —
a hard-coded list, which the factory's code confirms for the prepare block but which
mirrors the factory's **mode 0/9/11/12** shape rather than the mode our driver uses
(mode 2, `EPD_FULL_GC16`; the factory's dispatch jump table at 0x19A7DC sends mode 2
to the DSP copy path, which writes `0x24`/`0x28` **once** and never writes the second
`0x24`/`0x28` pair we write); the image word — **against our own address**, so it checks
our arithmetic, not the factory's value; and the second and completion words. It
establishes **nothing** about the other 24 values. "The register sequence is the
factory's, register by register" (`research/eink/EBC-FACTORY-DRIVER.md` §8) is therefore
overstated for the values: true of the offsets, and — as this note shows — true of 20 of
the 28 values, but false for 7.

---

## §5 Open questions

1. The **chunk count** (`ebc_info+0x04`, loaded from `ebc_info+0x138`) and the **`dc`
   shadow** (`ebc_info+0xDC`) are run-time values the project substitutes with `1` and
   `0x01`. Until they are modelled, the closing control words cannot be called the
   factory's. Reading them live is a `/proc`/devmem job on a running board.
2. **What `REG 0x24` actually is** in the EBC — a physical address (this note's
   reading) or `0xA0000000 | low` (the project's `E-139` reading) — is not in the
   kernel. The board's memory map rejects the second reading, but the controller's own
   decoding is still `UNKNOWN`; `E-139` should be revisited.
3. The **`ebc_info+0x174` descriptor's field 4** (rows 15/16) is the factory's
   buffer-queue pointer; its relation to the image buffer is not settled.
4. The **DSP RAM aperture** (`base+0x1000`) is still `C-3`: the factory copies a whole
   4 KiB page of stream into it and we write nothing there. The image address can be
   right while the panel still shows nothing.
5. **Mode 2's register trace** is not the one we imitate; whether to imitate mode
   0/9/11/12 (the shape we do) or mode 2 (the shape the board uses for a full GC16
   refresh) is a design decision, not an evidence question.
