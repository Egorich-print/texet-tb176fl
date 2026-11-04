/* Linker script for the QEMU verification target.
 *
 * Target: QEMU `realview-pb-a8` — ARM Cortex-A8.
 *
 * The Cortex-A8 is the same core family as the RK2918's, so this target is
 * architecturally representative of the real device in a way the older
 * ARM926EJ-S (`versatileab`) machine is not.
 *
 *   - RAM at 0x0000_0000 (128 MiB)
 *   - PrimeCell PL011 UART0 at 0x1000_9000
 *
 * The exception vector table is defined *here* rather than in Rust because the
 * first word must hold the initial stack pointer, whose value is only known
 * at link time.
 *
 * ARMv7-A vector table layout:
 *   0x00  initial stack pointer
 *   0x04  reset vector
 *   0x08  undefined instruction
 *   0x0C  software interrupt
 *   0x10  prefetch abort
 *   0x14  data abort
 *   0x18  reserved
 *   0x1C  IRQ
 *   0x20  FIQ
 *   0x24+ reserved
 */

ENTRY(_start)

MEMORY
{
    /* QEMU realview-pb-a8 RAM. The real board uses SDRAM at a different
     * base — see firmware/targets/rk2918/ for the (provisional) layout. */
    RAM (rwx) : ORIGIN = 0x00000000, LENGTH = 128M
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
         * reporting the fault that sent it there. */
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
