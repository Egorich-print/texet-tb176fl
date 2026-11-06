# Memory map — teXet TB-176FL (RK2918)

## DDR
- Size: 256 MiB (E-029b/E-092) — the RKAF `size=128` is the SDK template's value, not this board's
- Base physical address: 0x60000000
- atag_addr: 0x60000800; krnl_addr: 0x60408000 (single authority; RKAF `krnl_addr=0x60008000` is SDK template only)
- Source: flash param `BEGIN RAM` @ image 0x2b6c0 (VERIFIED)

## Kernel cmdline flash partitions (mtdparts=rk29xxnand)
parameter 0x00000000:0x00002000
misc 0x00002000:0x00002000
kernel 0x00004000:0x00004000
boot 0x00008000:0x00002000
recovery 0x0000A000:0x00004000
backup 0x00018000:0x00078000
cache 0x00090000:0x0003A000
userdata 0x000CA000:0x00100000
kpanic 0x001CA000:0x00002000
system 0x001CC000:0x00080000
user -@0x0024C000 (remainder)

Source: parameter @ 0x577d0 (VERIFIED)

## Flash medium
- NAND (mtd_id=rk28xxnand); E-Ink panel LUT stored in SPI flash or NAND (strings `epd_lut_from_nand_init`, `epd_lut_from_spi_init`) — actual medium for LUT: UNKNOWN without physical device.

## RAM regions for VPU
- VPU mem service present (vpu_mem.c); reserved VPU memory size: UNKNOWN (kernel DTS not in image).
PY