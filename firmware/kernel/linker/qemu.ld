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

_stack_size = 0x4000; /* 16 KiB stack */

SECTIONS
{
    .vector_table ORIGIN(RAM) : ALIGN(4)
    {
        __vector_table_start = .;
        /* ARMv7-A exception vector offsets. Slot 0 is the reset vector; the
         * initial stack pointer is established by the reset trampoline
         * itself, so no word is spent on it here. Each slot points at its
         * own handler so a fault names itself on the console. */
        LONG(Reset)       /* 0x00 reset */
        LONG(Vector01)    /* 0x04 undefined instruction */
        LONG(Vector02)    /* 0x08 software interrupt */
        LONG(Vector03)    /* 0x0C prefetch abort */
        LONG(Vector04)    /* 0x10 data abort */
        LONG(Vector05)    /* 0x14 reserved */
        LONG(Vector06)    /* 0x18 IRQ */
        LONG(Vector07)    /* 0x1C FIQ */
        LONG(Vector08)    /* 0x20 reserved */
        LONG(Vector09)    /* 0x24 reserved */
        LONG(Vector10)    /* 0x28 reserved */
        LONG(Vector11)    /* 0x2C reserved */
        LONG(Vector12)    /* 0x30 reserved */
        LONG(Vector13)    /* 0x34 reserved */
        LONG(Vector14)    /* 0x38 reserved */
        LONG(Vector15)    /* 0x3C reserved */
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
