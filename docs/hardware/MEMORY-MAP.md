# Memory Map — teXet TB-176FL (RK2918)

Consolidated from `research/hardware/MEMORY-MAP.md`, `research/factory-firmware/extracted/PARTITION-MAP.md`,
`research/EVIDENCE-INDEX.md` (E-022 … E-030).

## DDR

| Region | Address / size | Confidence | Source |
|---|---|---|---|
| RAM base | `0x60000000` | VERIFIED | `base_addr=0x60000800` flash param (image 0x2b6c0; E-029) |
| RAM size | 128 MiB | CORROBORATED | flash param `BEGIN RAM size=128` (E-029) |
| ATAG block | `0x60000800` | VERIFIED | `PARMw` (E-022) |
| Kernel load | `0x60408000` | VERIFIED | `KERNEL_IMG` (E-023) |
| Initrd | `0x62000000`, length `0x00800000` (8 MiB) | VERIFIED | CMDLINE `initrd=0x62000000,0x800000` (E-028) |
| E-Ink waveform/LUT | `WAV_ADDR = 0x6be00000` | VERIFIED | `PARMw` (E-024); content unread |

RAM total is 128 MiB (not 512 MiB as in some PocketBook A13 references — do not transfer).

## NAND partition map (`mtdparts=rk29xxnand`)

Units: factory values as emitted by the kernel command line. Sector unit believed to be 512 bytes (CORROBORATED). Raw mtdparts strings VERIFIED at SRC-IMG offsets `0x2b600`/`0x577d0`.

| # | Name | Size | Offset | Notes |
|---|---|---|---|---|
| 0 | `misc` | `0x2000` (8192) | `0x2000` | boot flag / misc |
| 1 | `kernel` | `0x4000` (16384) | `0x4000` | main kernel (Linux 2.6.32.27) |
| 2 | `boot` | `0x8000` (32768) | `0x8000` | ramdisk/init (`init=/init`) |
| 3 | `recovery` | `0x8000` (32768) | `0x10000` | recovery kernel + ramdisk |
| 4 | `backup` | `0x78000` (491520) | `0x18000` | large; possibly second kernel/boot pair (UNVERIFIED live) |
| 5 | `cache` | `0x3a000` (237568) | `0x90000` | cache |
| 6 | `userdata` | `0x100000` (1048576) | `0xca000` | user data |
| 7 | `kpanic` | `0x2000` (8192) | `0x1ca000` | kernel panic log |
| 8 | `system` | `0x80000` (524288) | `0x1cc000` | system image |
| 9 | `user` | rest of device | `0x24c000` | user storage (FAT volume label "TB-176FL") |

## E-Ink / VPU / other reserved regions

| Region | Value | Confidence | Source |
|---|---|---|---|
| E-Ink waveform/LUT | `0x6be00000` (`WAV_ADDR`) | VERIFIED addr, contents UNKNOWN | parameter block (E-024) |
| VPU memory region | `vpu_mem` service present; reserved size UNKNOWN | CORROBORATED | `arch/arm/mach-rk29/vpu_mem.c` strings (H264-VPU source) |
| Galcore base address | configurable (runtime `galcore.baseAddress`) | INFERRED | `elf_?` strings (HARDWARE-INVENTORY) |
| EPD controller regs | UNKNOWN | UNKNOWN | no `epdc` string in carved user-space ELF |

## Still unknown (require the device)

- Total NAND size and hence `user` partition size (E-051, `Q-001`).
- Bad-block / OOB handling and exact physical units (CORROBORATED only).
- Whether `backup` holds a duplicate kernel (needs live `/proc/mtd` + UART) (research/boot/FLASH-PARTITION-MAP.md).
- E-Ink panel LUT medium (NAND vs SPI) (research/hardware/MEMORY-MAP.md, "actual medium for LUT: UNKNOWN").

Cross-ref: `docs/hardware/HARDWARE-UNKNOWNS.md`, `docs/research/FIRMWARE-ANALYSIS.md`.
