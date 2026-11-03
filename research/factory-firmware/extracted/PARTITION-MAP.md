# Flash partition map — teXet TB-176FL

Source image: `teXet_TB-176FL_firmware_v1.0.img`  
Image SHA-256: `1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c`  
Image size: 162494052 bytes

> Derived from the Rockchip `PARMw` parameter block embedded in the
> factory image. This is factory evidence, not inference.

## Boot parameters

```
MACHINE_MODEL: rk29sdk
MACHINE_ID: 007
MANUFACTURER: RK29SDK
FIRMWARE_VER: 1.0.1
MAGIC: 0x5041524B
ATAG: 0x60000800
KERNEL_IMG: 0x60408000
WAV_ADDR: 0x6be00000
CHECK_MASK: 0x80
```

## Kernel command line

```
console=ttyS1,115200n8n androidboot.console=ttyS1 init=/init initrd=0x62000000,0x800000 mtdparts=rk29xxnand:0x00002000@0x00002000(misc),0x00004000@0x00004000(kernel),0x00008000@0x00008000(boot),0x00008000@0x00010000(recovery),0x00078000@0x00018000(backup),0x0003a000@0x00090000(cache),0x00100000@0x000ca000(userdata),0x00002000@0x001ca000(kpanic),0x00080000@0x001cc000(system),-@0x0024c000(user)
```

## Partitions (mtdparts)

| # | Name | Size (sectors) | Size (hex) | Offset (sectors) | Offset (hex) |
|---|------|---------------|-----------|------------------|-------------|
| 0 | misc | 8192 | `0x2000` | 8192 | `0x2000` |
| 1 | kernel | 16384 | `0x4000` | 16384 | `0x4000` |
| 2 | boot | 32768 | `0x8000` | 32768 | `0x8000` |
| 3 | recovery | 32768 | `0x8000` | 65536 | `0x10000` |
| 4 | backup | 491520 | `0x78000` | 98304 | `0x18000` |
| 5 | cache | 237568 | `0x3a000` | 589824 | `0x90000` |
| 6 | userdata | 1048576 | `0x100000` | 827392 | `0xca000` |
| 7 | kpanic | 8192 | `0x2000` | 1875968 | `0x1ca000` |
| 8 | system | 524288 | `0x80000` | 1884160 | `0x1cc000` |
| 9 | user | rest of device | `-` | 2408448 | `0x24c000` |

## Combination key

`COMBINATION_KEY` is **commented out** in the factory block (`#COMBINATION_KEY:0,6,A,1,0`) - it is **not set** on this board.
