# Waveform / LUT Findings (TB-176FL)

NO waveform blobs, LUT arrays, or waveform file paths found in carved ELF strings (searched "waveform","wave_form","LUT","wave",".bin","wbf","temperature"). Temperature compensation not evidenced. All panel timing constants (VCOM, border waveform, booster, source/gate drive) UNKNOWN.

Strings searched in elf_00..elf_16; only matches were unrelated ("partial character", "partialdiff", SkLCD). Conclusion: waveform data is in kernel or a separate firmware blob not carved. Need kernel/zImage or panel init sequence from bootloader.
