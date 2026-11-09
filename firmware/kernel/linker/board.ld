/* Linker script for the teXet TB-176FL board (Rockchip RK2906, Cortex-A8).
 *
 * Target: the real device — not the QEMU verification model. The layout,
 * the symbols and the section order are the ones of
 * `firmware/kernel/linker/qemu.ld`; only the memory region differs.
 *
 *   - SDRAM at 0x6000_0000 (the board's own DRAM base)
 *   - the handover address is 0x6040_8000
 *
 * The RAM boot writes the image into SDRAM and jumps to it:
 *
 *     rkflashtool M 0x60408000 <len>   # write the image at the handover address
 *     rkflashtool B 0x60408000 <parm>  # jump to it
 *
 * `rkflashtool` subtracts the SDRAM base 0x60000000 from the addresses it is
 * given (`E-217`), so the *link* address of the image has to be the handover
 * address itself — 0x60408000 — and the vector table has to sit there.
 *
 * The exception vector table is written in assembly, in
 * `firmware/kernel/src/vectors.rs`; this script only places it. The layout is
 * ARMv7-A's:
 *   0x00  reset
 *   0x04  undefined instruction
 *   0x08  software interrupt
 *   0x0C  prefetch abort
 *   0x10  data abort
 *   0x14  reserved
 *   0x18  IRQ
 *   0x1C  FIQ
 *   0x20+ reserved
 *
 * There is **no initial stack pointer word** — that is the ARMv7-M layout.
 * And every slot holds a *branch*, not a handler address: the CPU jumps to
 * `VBAR + offset` and executes the instruction it finds there.
 *
 * ---------------------------------------------------------------------------
 * MEMORY — where the numbers come from
 * ---------------------------------------------------------------------------
 *
 * ORIGIN = 0x60408000
 *     The handover address: `KERNEL_IMG=0x60408000` in the device's own
 *     parameter block (`research/factory-firmware/extracted/parameter.txt:13`,
 *     `E-023`), and the `kernel_addr` of the factory `ANDROID!` boot-image
 *     headers (`E-070`). The RAM boot writes the image there and jumps to
 *     it, so the vector table has to be the first thing at that address.
 *
 * LENGTH = 0xB9F8000 (186 MiB) — the region 0x60408000 .. 0x6BDFFFFF
 *     The top of the region is the top of the board's **System RAM**, exactly
 *     as the board's own running kernel reported it:
 *
 *         60000000-6bdfffff : System RAM
 *
 *     read live from `/proc/iomem` on the device
 *     (`research/device/uart/live/root-shell-20261108-iomem.txt:34`,
 *     `E-181`/`E-182`). 0x60000000 + 0xBE00000 = 0x6BE00000, i.e. the
 *     window is exactly 190 MiB. The kernel's own board data carries the
 *     same platform resources above it:
 *
 *         ebc buf   0x6BE00000 .. 0x6BEFFFFF  (1 MiB)
 *         win1 buf  0x6BF00000 .. 0x6C7FFFFF  (9 MiB)
 *
 *     The image therefore stops at 0x6BDFFFFF and leaves that space alone.
 *     That is deliberate: the loader stages the **waveform container** into
 *     the 1 MiB `ebc buf` window at 0x6BE00000 before the jump (`E-213`:
 *     two 256 KiB reads, at `wav_addr` and `wav_addr + 0x40000`), and the
 *     E-Ink driver reads the container from there (`E-210`). An image that
 *     ran past 0x6BDFFFFF would overwrite the waveform it is about to use.
 *
 *     The space *below* the handover address — 0x60000000 .. 0x60407FFF —
 *     is not ours: the ATAG block lives at 0x60000800 (`E-022`,
 *     `parameter.txt:10`), and the factory kernel's own tags live at
 *     0x60088000 (`E-070`). The kernel's region therefore starts at the
 *     handover address, not at the DRAM base.
 *
 *     The DDR *part* is bigger than the System RAM window: it is a 2 Gbit
 *     (256 MiB) DDR3 — WINS `VP5TQ2G1635FFP-F9` (`E-092`), and the loader's
 *     own banner says `DDR3 ... size=256MB` (`E-205`). The difference is
 *     the carve-out above System RAM (the `ebc buf` / `win1 buf` resources
 *     and the space the board does not hand to the kernel), not room for a
 *     larger image.
 *
 *     What would change LENGTH: a measurement showing that the region above
 *     0x6BDFFFFF is usable RAM for this kernel — e.g. an ATAG memory tag
 *     that reports more than 0xBE00000 bytes, or a live `/proc/iomem` whose
 *     "System RAM" line ends above 0x6BDFFFFF. Neither has been observed;
 *     the loader's own SDRAM guard (`add r0,r4,#0xa0000000 ; cmp r0,#0x20000000`
 *     in `FlashBoot.dec.bin` at 0x1620c, `E-213`) accepts anything from
 *     0x60000000 up to 0xE0000000 and is a generic 512 MiB ceiling, not
 *     this board's size.
 *
 *     Where our own memory actually lands (board-linked map, 2026-11-09):
 *
 *         0x60408000  vectors, text, rodata, data
 *         0x6044F330  .bss — and inside it the **16 MiB heap**
 *         0x6144F330  end of the heap
 *         0x6144F334  end of .bss
 *         0x6145F338  top of the 64 KiB stack
 *
 *     Two other parties own RAM in the same window, and the clearance to
 *     them is what this layout must keep:
 *
 *     * the **ATAG block** at `0x60000800` — below our window, the loader
 *       builds it there before the jump (`E-224`, `E-227`);
 *     * the **ramdisk** at `0x62000000` — the loader copies the container's
 *       ramdisk there, and it copies **one sector even when
 *       `ramdisk_size` is zero** (`E-231`). Our stack top is 11.6 MiB below
 *       it, so the loader's write cannot land in our data — but a heap that
 *       grew to 0x62000000 would collide with it, and the linker window
 *       (which ends at 0x6BDFFFFF) would not stop that. The heap's size is
 *       therefore a *budget*, not a detail: `HEAP_SIZE` in
 *       `firmware/kernel/src/heap.rs` must stay small enough for the
 *       clearance to survive.
 */

ENTRY(_start)

MEMORY
{
    /* Board SDRAM, from the handover address up to the top of the System RAM
     * the board's own kernel was given. See the header comment for the
     * provenance of both numbers. */
    RAM (rwx) : ORIGIN = 0x60408000, LENGTH = 0xB9F8000
}

_stack_size = 0x10000; /* 64 KiB stack: the compositor and the
 * rasteriser recurse a few frames deep, and a stack overflow on
 * bare metal lands in the vector table with no way to report it. */

SECTIONS
{
    .vector_table ORIGIN(RAM) : ALIGN(4)
    {
        __vector_table_start = .;
        /* The exception vector table is written in assembly (see
         * `vectors.rs`) because every slot holds a *branch instruction*, not
         * an address: on ARMv7-A the CPU jumps to VBAR+offset and executes
         * the instruction it finds there. A table of `LONG(handler)` values
         * therefore executes the handler's address as an opcode — which is
         * precisely how a kernel ends up restarting itself instead of
         * reporting the fault that sent it there.
         *
         * It is placed at ORIGIN(RAM) — the handover address — because the
         * ARM reset vector is read from the load address itself. */
        KEEP(*(.vector_table))
        . = ALIGN(4);
    } > RAM

    .text : ALIGN(4)
    {
        KEEP(*(.text.boot))
        *(.text .text.*)
        *(.rodata .rodata.*)
        . = ALIGN(4);
    } > RAM

    .data : ALIGN(4)
    {
        __data_start = .;
        *(.data .data.*)
        . = ALIGN(4);
        __data_end = .;
    } > RAM AT> RAM
    /* Load address of .data. On this target the image is loaded straight
     * into RAM, so the load address equals the run address; on a real board
     * with .data in flash the LMA would be the flash address. */
    __data_load = LOADADDR(.data);

    .bss (NOLOAD) : ALIGN(4)
    {
        __bss_start = .;
        *(.bss .bss.*)
        *(COMMON)
        . = ALIGN(4);
        __bss_end = .;
    } > RAM

    .stack (NOLOAD) : ALIGN(8)
    {
        . = ALIGN(8);
        __stack_start = .;
        . += _stack_size;
        . = ALIGN(8);
        __stack_top = .;
    } > RAM

    /DISCARD/ :
    {
        *(.ARM.exidx*)
        *(.ARM.extab*)
    }
}
