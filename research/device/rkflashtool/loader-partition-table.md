# The loader's own partition table
#
# Read from the device in LOADER mode: rkflashtool resolves each partition's
# offset and size from the parameter block before reading it. These are the
# LOADER's numbers, independent of the kernel's mtdparts line in the same
# parameter block - two sources that must agree.

| partition | offset | size (sectors) | MiB |
|---|---|---|---|
| `misc` | `0x00002000` | `0x00002000` | 4 |
| `kernel` | `0x00004000` | `0x00004000` | 8 |
| `boot` | `0x00008000` | `0x00008000` | 16 |
| `recovery` | `0x00010000` | `0x00008000` | 16 |
| `system` | `0x001cc000` | `0x00080000` | 256 |
