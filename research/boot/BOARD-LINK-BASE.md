# The board image's link base — how a well-formed image hung the board in silence

**Status.** Resolved 2026-11-10. The fourth write's image was linked for the
wrong memory; the board hung without a word; the cause is now a build check
that cannot be bypassed.

**Related.** `E-266` (the evidence row), `E-262` (the hand-over that was in
the same image), `E-267` (the SRAM clock question the hand-over carried).

---

## 1. What happened

The fourth image (`our-boot-probe.bin`, 344 064 B = 672 sectors) was written
to the `boot` partition and verified:

* the page-wise read-back matched byte for byte (`scripts/boot-readback-verify.py`:
  79 pages with content, 3 empty pages erased, **0** partially written);
* the loader took the image, **verified its own SHA-1 over the loaded bytes**
  and jumped to `0x60408000`.

The capture of that boot ends here:

```
[15293.882s]  ..Loader DDR Init Version 2.06..
[15293.897s]  size=256MB..OUT..
[15294.297s]  BUILD=====16873209..
[15294.378s]  OK! 16953463..unsigned!..SecureBoot En = 0..
[15294.456s]  wav = 9714..start_linux=====17032811..
[15294.494s]   17069402 Starting kernel...@0x60408000....
```

No `SHA ERROR!` — the loader's verification passed. Then nothing: no
`TB176FL-HANDOVER`, no milestone, no exception report, for more than four
minutes, while the UART capture kept running.

**⇒ The loader's half was right. The kernel's half was wrong.**

---

## 2. The difference is one number

The reset trampoline is two instructions:

```
_start:
    ldr sp, =__stack_top
    bl  rust_boot_main
```

`bl` stores the return address **on the stack**, so the very first thing the
kernel does needs the stack pointer to be real DRAM. The value the CPU loads
is the literal pool's, not the symbol's:

| image | SP literal | where that is |
|---|---|---|
| third (working) | **`0x61462F00`** | inside the board's System RAM (`0x60000000`–`0x6BDFFFFF`) |
| fourth (silent) | **`0x0105D480`** | outside DRAM — the always-on SRAM is only `0x0000_0000`–`0x0000_3FFF` |

The ELF says the same thing in its own section table:

```
fourth image, tb176fl-kernel-probe.bin (473 064 B):
   .vector_table    addr=0x00000000   size=64
   .text            addr=0x00000040   size=316464
   .data            addr=0x0004d470   size=0
   .bss             addr=0x0004d470   size=16777232   (16 MiB heap)
   .stack           addr=0x0104d480   size=65536
```

**Every absolute address in the fourth image is 16 MiB below the handover
address** `0x60408000` that the parameter block's `KERNEL_IMG` names and that
the loader jumps to.

---

## 3. Why the build did that

`firmware/kernel/.cargo/config.toml` links the kernel with the **QEMU
model's** script:

```toml
[target.armv7a-none-eabihf]
rustflags = [
    "-C", "link-arg=-Tlinker/qemu.ld",
    "-C", "link-arg=-Map=target/tb176fl-kernel.map",
]
```

and `firmware/kernel/linker/qemu.ld` says:

```
RAM (rwx) : ORIGIN = 0x00000000, LENGTH = 128M
```

The board's script is `firmware/kernel/linker/board.ld`:

```
RAM (rwx) : ORIGIN = 0x60408000, LENGTH = 0xB9F8000
```

The board's is selected by an **environment variable**:

```bash
RUSTFLAGS="-C link-arg=-Tlinker/board.ld" cargo build --release …
```

`RUSTFLAGS` **replaces** the config's `rustflags`; it does not add to them.
A build that forgets the variable links the QEMU script and produces a
perfectly well-formed board image with the wrong base.

**Nothing in the repository could see it.** The gate ran
`cargo clippy` for the board feature sets — clippy does not link, so the
linker script never came into play — and no stage ever built the board
image. The mistake was only observable on the device, where it presents as
"the board did not boot".

---

## 4. What the silence means

The first store to `0x0105D47C` is a write outside DRAM. On this SoC that
address decodes to nothing, and the transaction does not come back: the CPU
**stalls on the bus**. Two things follow, and both are what was seen:

* **No exception report.** Our kernel installs its own vector table
  (`install_vectors()`) *after* `zero_bss()` and `copy_data()` — the store
  that hangs happens before that, so there is no handler to report anything.
  `VBAR` is still 0 at that point, so an exception taken here would land in
  the always-on SRAM at `0x0000_0000`, where the factory's own block sits —
  which would also produce no output at all, because the console is not up
  yet. Either way: silence.
* **No second loader banner.** The loader's own code is not re-entered.

The symptoms are therefore exactly what was seen: total silence, no USB
(the kernel does not bring USB up), and the book dead until it is
power-cycled.

---

## 5. The fix — a build that cannot be made wrong

### 5.1 One way to make a board image

`scripts/build-board-image.sh` is now the only path to a board image:

```bash
scripts/build-board-image.sh          # the release image
scripts/build-board-image.sh --dev    # the dev profile (the gate)
```

It always sets the board's linker script, turns the ELF into the flat image
(`scripts/ram-boot-image.py`), wraps it in the loader's container
(`scripts/make-boot-image.py`), applies **the loader's own rules** to the
container (`--verify`, 8 checks), and prints the size, the sector count and
the SHA-256.

### 5.2 The image is refused unless its layout is the board's

`scripts/ram-boot-image.py --board` refuses to write an image whose

* vector table is not at the handover address `0x60408000`;
* stack top or 16 MiB heap fall outside the board's System RAM;
* image would end past `0x6BDFFFFF`;
* SP literal disagrees with the linker's `__stack_top` — the literal is read
  out of the image and compared with the symbol, so a symbol that lies
  cannot pass.

Run against the broken fourth ELF it says exactly what is wrong:

```
ram-boot-image: the image is not a board image:
  - the vector table is at 0x00000000, not the handover address 0x60408000 — the image was linked for the wrong base
  - the stack top is 0x0105d480, outside the board's RAM [0x60408000, 0x6bdfffff] — the kernel would store its first return address outside DRAM
  - the heap and .bss span 0x0004d470..0x0104d480, outside the board's RAM [0x60408000, 0x6bdfffff]
```

and writes no file.

### 5.3 The gate sees it

`scripts/gate.sh` gained the stage **"board image (link base)"**, which
builds the board image and runs that check. The gate had never linked the
board image before; now it does, every run.

### 5.4 The dev profile is not a board image either

A second, quieter difference in the same family: the **dev** profile's ELF
carries **no exception vector table at all**. Without LTO the `global_asm!`
block's `.section .vector_table` directive is not honoured, and the sixteen
branches never reach the binary — the section is empty and the bytes are
absent from the whole ELF. QEMU does not notice (its ELF loader jumps to
the entry point and never reads a reset vector), but a board does: the CPU
reads the reset vector **from the load address itself**. So the board image
is the **release** one, and the gate checks that one.

---

## 6. Two loader-side observations, recorded but not concluded

The same capture differs from every earlier boot in two ways that are **not**
explained by the kernel's fault, because they happen before the jump:

1. the DDR diagnostic line `RSLR=0x0 RDGR=0x5A..DDR3..bus width=16 col=10
   bank=8 row=14 CS=1` is **absent** — the loader's DDR init took a
   different path;
2. the loader's microsecond counter reads **16 873 209** where every earlier
   boot read **9**. The counter's *increments* track the wall clock exactly
   (80 254 units for 81 ms, 79 348 for 78 ms, 36 591 for 38 ms), so the
   counter was simply **not reset** in that run — which fits a DDR init that
   did not run its full path.

Both are consistent with the `b` (RESETDEVICE) leaving the SoC in a warm
state: the always-on SRAM at `0x0000_0000` survives the reset, and so does
whatever state the loader keeps there. **This is an observation, not a
conclusion** — and it does not change the diagnosis of the hang, which is
settled by the SP literal.

**The warm path is not the cause, and it is harmless.** In that same boot the
loader copied the image into DRAM, computed a **SHA-1 over the loaded bytes**
and compared it with the image's own `id[8]` — and they **matched**
(`OK! 16953463`, no `SHA ERROR!`). A SHA-1 over 344 KiB of DRAM content
cannot match unless the DRAM was healthy and the copy was exact. So the DDR
was configured well enough to hold and hash a quarter of a megabyte. The
missing line is a **diagnostic** the loader did not print, not a failure.

**⇒ the prediction is falsifiable, and the owner's cold start will test it.**
After a cold power cycle the loader should print
`RSLR=0x0 RDGR=0x5A..DDR3..bus width=16 col=10 bank=8 row=14 CS=1` and
`BUILD=====9` again. If those come back, the warm path is exactly what the
`b` reset causes and nothing else is wrong. If the DDR line is still
missing after a cold start, the cause is elsewhere — and that would be worth
knowing **before** the next write, because it would mean the board's DRAM
state is not what the loader expects.

---

## 7. What the fourth write did prove

Not nothing. The fourth write established, on the device:

* the read-back rule is right, and the tool that implements it works
  (`E-263`);
* the loader's SHA-1 over our container **passes** — the container format,
  the kernel address and the payload are all accepted by the loader;
* the loader's own hand-over path (`b`) returns the board to the loader,
  which is what makes the next attempt possible at all.

The image itself was the only thing wrong.
