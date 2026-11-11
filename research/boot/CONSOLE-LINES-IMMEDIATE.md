# The console lines are immediate byte stores, not literals

**A `grep` over a board image says nothing about what the image will print.**
This note is the evidence for that claim, with the exact bytes and the command
that reproduces it (`E-274`).

## What was counted

The approved fifth image, `~/backups/2026-11-10-board5-linkbase-fix/our-boot.bin`
(SHA-256 `b632d4a8e02b2d8c7b9f6846067afab14ec7e42c528ee7b39c1975ca114837c3`,
360 448 B), and its flat kernel `tb176fl-kernel.bin` (328 208 B), searched
**byte by byte**:

| needle | hits |
|---|---|
| `TB176FL-HANDOVER` | **0** |
| `r0=0x` | **0** |
| `panel: hw=mmio` | **0** |
| `panel: ` | **0** |
| `TB176FL_BOOT_OK` | 1 |
| `vcom-probe` | 11 |

Read carelessly, the first four rows say "the image does not print the
handover and never touches the panel". It prints both — the lines were on the
console in every earlier boot (`E-237`, `E-242`, `E-244`, `E-258`).

## Where the lines went

The board ELF, disassembled:

```sh
llvm-objdump -d firmware/kernel/target/board/armv7a-none-eabihf/release/tb176fl-kernel
```

(ELF SHA-256 `79f8535bd7fc7a3744d514250753524f7a6bc2858f2a40e982b8315d98b42863`
— the **panel** variant built from `feature/sixth-image`; the gate rebuilds
this file, so the addresses below belong to *that* build and to no other.)

The verbatim excerpt, inside `rust_boot_main` (`0x60409bb0`):

```
60409cb4: e5cd1034     	strb	r1, [sp, #0x34]
60409cb8: e5cd1028     	strb	r1, [sp, #0x28]
60409cbc: e3a01054     	mov	r1, #84
60409cc0: e58d4018     	str	r4, [sp, #0x18]
60409cc4: eb0014a0     	bl	0x6040ef4c <_RNvXs5_NtCs8X4NKSFAbNB_12texet_kernel4uartNtB5_10Rk2918UartNtB5_4Uart10write_byte> @ imm = #0x5280
60409cc8: e1a00005     	mov	r0, r5
60409ccc: e3a01042     	mov	r1, #66
60409cd0: eb00149d     	bl	0x6040ef4c <_RNvXs5_NtCs8X4NKSFAbNB_12texet_kernel4uartNtB5_10Rk2918UartNtB5_4Uart10write_byte> @ imm = #0x5274
60409cd4: e1a00005     	mov	r0, r5
60409cd8: e3a01031     	mov	r1, #49
60409cdc: eb00149a     	bl	0x6040ef4c <_RNvXs5_NtCs8X4NKSFAbNB_12texet_kernel4uartNtB5_10Rk2918UartNtB5_4Uart10write_byte> @ imm = #0x5268
```

`#84` = 'T', `#66` = 'B', `#49` = '1' — the handover line
`TB176FL-HANDOVER r0=0x r1=0x r2=0x`, written one byte at a time. The same
pattern spells the panel's lines; reconstructed from the same disassembly:

```
6040ae38  'anel: hw=mmio '
6040af60  ' wries seq='
6040b094  ' offs=waveform='
6040b210  '\nanel: geometry=x words= irq=0x img=B'
```

(the first character of `panel:` falls between two runs, which is why the
reconstruction starts one byte late).

## The trap is selective

Longer strings **are** literals. The probe's own lines — long enough to be
stored as literals rather than as the short immediate byte stores above:

```
vcom-probe: rail up (ENABLE 0x20 → 0xAF)
vcom-probe: chip id=0x1A
vcom-probe: chip held code=0 (0 mV) before this kernel wrote anything
vcom-probe: keeping the chip's own code 150 (1500 mV) — it is inside the panel's range (−2.5 … −0.3 V), so it is the voltage this unit was told to use
vcom-probe: chip echoed vcom1=0x96 vcom2=0x40 → code=150
vcom-probe: code=150 (1500 mV — the rail reads −1.500 V against GND, UNCONFIRMED) — rail up, measure now
```

⚠ **Two of those lines are branches, not one run's output.** `chip held …`
carries whatever the chip held — `code=0` on a unit nobody programmed — and
`keeping the chip's own code …` is printed only when that held code is
inside the **panel's** own range (−2.5 … −0.3 V, `E-304`); the read-back and
the voltage line follow it. The voltage line has a **second form** — the
measurement instead of `UNCONFIRMED` — and two further lines are printed
only in their own cases:

```
vcom-probe: code=150 (1500 mV — the rail reads −1.500 V against GND, MEASURED <what>) — rail up, measure now
vcom-probe: WARNING: the chip holds code 16, not the 150 that was written — the I2C write did not take
vcom-probe: NOTE: the chip already held code 150 before this kernel wrote it — that is the factory's last programmed voltage, or a leftover of an earlier run
```

(The `vcom hold` console command prints the same lines with the prefix
`vcom: ` instead of `vcom-probe: `.)

*(Updated 2026-11-11, `E-304`: the block above is the kernel's **current**
text. The approved fifth image's own bytes still carry the older one —
`chip echoed vcom1=0xD6 vcom2=0x41 → code=470` and `code=470 (4700 mV,
UNCONFIRMED) …` — and that image does not move.)*

`TB176FL_BOOT_OK` is a literal too (it is a `const &str`, not an inline
`write_str` of a short literal). So "the line is not in the file" and "the
line is not in the binary" are different statements, and only the second one
is about the code.

## The bytes may be laid out **backwards**

The compiler does not always emit the characters in order. In the same
function (`HwReport::describe`, `0x6040ec50`) the run at `0x6040ed40` spells
`chunks=` as

```
6040ed40: e3a0103d     	mov	r1, #61        ; '='
6040ed48: e3a01073     	mov	r1, #115       ; 's'
6040ed50: e3a0106b     	mov	r1, #107       ; 'k'
6040ed58: e3a0106e     	mov	r1, #110       ; 'n'
6040ed60: e3a01075     	mov	r1, #117       ; 'u'
6040ed68: e3a01068     	mov	r1, #104       ; 'h'
6040ed70: e3a01063     	mov	r1, #99        ; 'c'
```

— that is `=sknuhc`, i.e. **the string backwards**. The handover line
happens to be laid out forwards (`'T'`, `'B'`, `'1'`, …). So a tool that
reconstructs these strings has to try **both** orders, and a human has to
read them backwards as well.

The same build also carries the phase table's fingerprint
(`nz=`, `crc=0x`, `E-276`): `nz=` is an immediate run at `0x6040ef64`
(backwards, like `chunks=`), and `crc=0x` is a literal.

## What to do instead

* **To check what an image will print:** read the **log**. The expected lines
  are spelled out in `docs/flashing/RECOVERY-PLAN.md` — the fifth write's
  table and the sixth write's table.
* **To check that a line is in the code:** disassemble it, as above. The
  strings are in `firmware/kernel/src/main.rs`, `display.rs`, `panel_hw.rs`
  and `vcom_hw.rs`.
* **Never** conclude from a `grep` over a flat image that a line is missing.

This trap was named in `docs/MISSION-STATE.md` §21 and was met again while
checking the fifth image — hence this note.
