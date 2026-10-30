# E-Ink Controller Register Map (TB-176FL)

NOT RECOVERED from image. Kernel driver/epdc module not present among carved Android user-space ELF (no "epdc" string; search across all 17 ELF blobs returned 0 hits). Command opcodes (0x10, 0x12/0x13, 0x32, 0x03, 0x06/0x07, 0x30/0x31) are NOT evidenced in this image. Do not fabricate.

Confirmed host-facing control only: ioctl via /dev/graphics/fb0 + EPD mode integer (requestEpdMode). Register-level protocol UNKNOWN.
