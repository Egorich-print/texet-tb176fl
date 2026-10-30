# Wave Table Format (WBF/WRF) — Structural Spec

Source: fread-ink/inkwave main.c, commit ebc27ae10a3ede08a417549421ba68a19327a7bd, GPLv2. The FORMAT itself is factual container data; the inrwave TOOL is GPL and must not be copied.

## Two formats
- .wbf — stored on SPI flash on ribbon cable of certain E Ink panels (E Ink Corp).
- .wrf — input format consumed by i.MX 508 (and later) EPDC kernel module.
- inrwave converts WBF -> WRF.

## WBF header (packed)
Offsets:
0x00 checksum u32 (CRC)
0x04 filesize u32 (0 => alternate checksum calc)
0x08 serial u32
0x0C run_type u8 (0=B,1=T,2=P,3=Q,4..=V revisions)
0x0D fpl_platform u8 (0=Matrix 2.0 .. 6=Vizplex 220)
0x0E fpl_lot u16
0x10 mode_version_or_adhesive_run_num u8
0x11 waveform_version u8
0x12 waveform_subversion u8
0x13 waveform_type u8 (WX/WY/WP/... table)
0x14 fpl_size u8 (0x3C=6" 800x600, 0x3D=6.1" 1024x768, 0x3F=6" 800x600)
0x15 mfg_code u8 (0x33..0x3C PVI/EIH, 0xA0..0xA8 LGD)
0x16 waveform_tuning_bias_or_rev u8
0x17 fpl_rate u8 (0x50=50Hz,0x60=60Hz,0x85=85Hz)
0x18 unknown0 u8
0x19 vcom_shifted u8
0x1A unknown1 u16
0x1C xwia (extra waveform info addr) u24 + cs1 u8
0x20 wmta (waveform mode table addr) u24 + fvsn u8
0x24 luts u8 (bits_per_pixel = ((luts & 0xc)==4)?5:4)
0x25 mc u8 (mode count -1)
0x26 trc u8 (temp range count -1)
0x27 advanced_wfm_flags u8
0x28 eb u8, sb u8, reserved0 (5 bytes), cs2 u8

After header:
- Mode pointer table: mc+1 entries of struct pointer (u24 addr + u8 checksum), each -> temperature range list
- Temperature range table per mode: trc+1 entries of struct temp_range (from,to deg C)
- At wmta-derived addresses: waveform entries (packed 2 bits per of 4 states per byte). Length from bits_per_pixel (4 or 5). Each segment ends with two trailing bytes (0xFF + unpredictable, possibly checksum).

## Update modes (index=slot)
0 INIT, 1 DU, 2 GC16, 3 GC16_FAST, 4 A2, 5 GL16, 6 GL16_FAST, 7 DU4, 8 REAGL, 9 REAGLD, 10 GL4, 11 GL16_INV

## Panel codes (mfg_code)
0x33..0x3C PVI/EIH (Tequila/Whitney 6" 800x600 etc.)
0xA0..0xA8 LGD

## WRF specifics
- Mirrors header/mode/temp table.
- All mode pointers offset by +63 (MYSTERIOUS_OFFSET) — believed due to EPDC kernel module delivery.
- Only header parsed in inrwave today.

## Checksum
- CRC-32 (poly 0xedb88320, init 0xffffffff).
- Computed over bytes 4..filesize (filesize-4 bytes), after seeding with 4 zero bytes.
- header->checksum must match; alternate path if filesize==0 (per eink_waveform.c).

## Rust notes
- Only consume waveforms for whatever panel we end with; may not apply (vendor-specific). Gate parser behind feature; keep raw bytes on flash.
- Honor +63 pointer offset if emitting .wrf for i.MX EPDC.
- Validate checksum before use; little-endian on disk.
