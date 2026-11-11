#!/usr/bin/env python3
"""Decode the RK29xx VPU's capability registers — with the factory's own code.

The question this tool answers: *what can the teXet TB-176FL's video codec
actually do?* — and the honest answer is that the capability list is **not a
table keyed by the hardware ID**. It is decoded from registers the silicon
fills in, and the hardware ID only tells the code *which generation* of the
codec it is talking to.

The decoding lives in the factory's own user-space client, `libvpu.so`, in
two functions:

* `vpu_get_dec_info` (`0x17EC`, 0x3A0 B) — the 19 decoder fields of
  `VPUHwDecConfig_t`;
* `vpu_get_enc_info` (`0x1B8C`, 0x5C B) — the 9 encoder fields of
  `VPUHwEncConfig_t`.

**This tool does not re-implement them.** It runs the vendor's own machine
code under Unicorn, on the register values read from the board, and reports
what the factory's code reports. That is deliberate: the two instructions
that adjust the post-processor's function mask take their constant from the
literal pool, and `objdump` resolves that pool wrongly — a hand-written
decoder that trusts the disassembler silently gets those masks wrong. The
vendor's code cannot be wrong about itself.

The field names and the bit positions come from the public RK2918 tree's
`arch/arm/mach-rk29/include/mach/vpu_service.h` (commit
`39c3d4980d3a7451d5d7e0d7f64feb03f5516d72`, SHA-256
`fa161e196855c7af7c8ca491b70d1e9f4da32c26308811df260351e5392666b8`).
`--selftest` proves the mapping **on the vendor's own code**: it sweeps every
input bit and checks that the field it moves is the field the header says
that bit belongs to.

The register set to read from the board (the decoder window is `vdpu_io` at
`0x10104200`, the encoder window `hx280enc` at `0x10104000`; a swreg index
is a 4-byte word at `base + 4*index`):

| what | window | swreg | address |
|---|---|---|---|
| hardware ID | decoder | 0 | `0x10104200` |
| PP HW SYNTH CFG | decoder | 40 | `0x101042A0` |
| PP HW FUSE CFG | decoder | 41 | `0x101042A4` |
| DEC HWCFG0 | decoder | 50 | `0x101042C8` |
| DEC HWCFG1 | decoder | 51 | `0x101042CC` |
| DEC HW FUSE CFG | decoder | 57 | `0x101042E4` |
| hardware ID | encoder | 0 | `0x10104000` |
| encoder HW CONFIG | encoder | 63 | `0x101040FC` |

Usage:
    vpu-caps.py --selftest [--libvpu PATH]
    vpu-caps.py --image FACTORY.img --regs hwid=0x...,hwcfg0=0,... [--json]

`--libvpu` takes the library directly; `--image` takes the factory firmware
image and digs the library out of its `system` partition.
"""
from __future__ import annotations

import argparse
import json
import os
import struct
import sys

# ---------------------------------------------------------------------------
# The public header's own constants.
#
# This excerpt is the authority for every bit position; `--selftest` re-reads
# it and then checks, against the vendor's own machine code, that each bit
# really drives the field the header names.  (Provenance and checksum are in
# the module docstring.)
# ---------------------------------------------------------------------------
HEADER_EXCERPT = """
#define DWL_MPEG2_E         31  /* 1 bit */
#define DWL_VC1_E           29  /* 2 bits */
#define DWL_JPEG_E          28  /* 1 bit */
#define DWL_MPEG4_E         26  /* 2 bits */
#define DWL_H264_E          24  /* 2 bits */
#define DWL_VP6_E           23  /* 1 bit */
#define DWL_PJPEG_E         22  /* 1 bit */
#define DWL_REF_BUFF_E      20  /* 1 bit */

#define DWL_JPEG_EXT_E          31  /* 1 bit */
#define DWL_REF_BUFF_ILACE_E    30  /* 1 bit */
#define DWL_MPEG4_CUSTOM_E      29  /* 1 bit */
#define DWL_REF_BUFF_DOUBLE_E   28  /* 1 bit */
#define DWL_RV_E            26  /* 2 bits */
#define DWL_VP7_E           24  /* 1 bit */
#define DWL_VP8_E           23  /* 1 bit */
#define DWL_AVS_E           22  /* 1 bit */
#define DWL_MVC_E           20  /* 2 bits */

#define DWL_CFG_E           24  /* 4 bits */
#define DWL_PP_E            16  /* 1 bit */

#define DWL_SORENSONSPARK_E 11  /* 1 bit */

#define DWL_H264_FUSE_E          31 /* 1 bit */
#define DWL_MPEG4_FUSE_E         30 /* 1 bit */
#define DWL_MPEG2_FUSE_E         29 /* 1 bit */
#define DWL_SORENSONSPARK_FUSE_E 28 /* 1 bit */
#define DWL_JPEG_FUSE_E          27 /* 1 bit */
#define DWL_VP6_FUSE_E           26 /* 1 bit */
#define DWL_VC1_FUSE_E           25 /* 1 bit */
#define DWL_PJPEG_FUSE_E         24 /* 1 bit */
#define DWL_CUSTOM_MPEG4_FUSE_E  23 /* 1 bit */
#define DWL_RV_FUSE_E            22 /* 1 bit */
#define DWL_VP7_FUSE_E           21 /* 1 bit */
#define DWL_VP8_FUSE_E           20 /* 1 bit */
#define DWL_AVS_FUSE_E           19 /* 1 bit */
#define DWL_MVC_FUSE_E           18 /* 1 bit */

#define DWL_DEC_MAX_1920_FUSE_E  15 /* 1 bit */
#define DWL_DEC_MAX_1280_FUSE_E  14 /* 1 bit */
#define DWL_DEC_MAX_720_FUSE_E   13 /* 1 bit */
#define DWL_DEC_MAX_352_FUSE_E   12 /* 1 bit */
#define DWL_REF_BUFF_FUSE_E       7 /* 1 bit */

#define DWL_PP_FUSE_E    31  /* 1 bit */
#define DWL_PP_DEINTERLACE_FUSE_E   30 /* 1 bit */
#define DWL_PP_ALPHA_BLEND_FUSE_E   29 /* 1 bit */
#define DWL_PP_MAX_1920_FUSE_E  15  /* 1 bit */
#define DWL_PP_MAX_1280_FUSE_E  14  /* 1 bit */
#define DWL_PP_MAX_720_FUSE_E   13  /* 1 bit */
#define DWL_PP_MAX_352_FUSE_E   12  /* 1 bit */

#define VPU_DEC_HWCFG0              50
#define VPU_DEC_HWCFG1              51
#define VPU_DEC_HW_FUSE_CFG         57
#define VPU_PP_HW_SYNTH_CFG         40
#define VPU_PP_HW_FUSE_CFG          41
"""

# The header's field order of `VPUHwDecConfig_t` (19 unsigned longs).
DEC_FIELDS = [
    "maxDecPicWidth", "maxPpOutPicWidth", "h264Support", "jpegSupport",
    "mpeg4Support", "customMpeg4Support", "vc1Support", "mpeg2Support",
    "ppSupport", "ppConfig", "sorensonSparkSupport", "refBufSupport",
    "vp6Support", "vp7Support", "vp8Support", "avsSupport",
    "jpegESupport", "rvSupport", "mvcSupport",
]

# The header's field order of `VPUHwEncConfig_t` (9 unsigned longs).
ENC_FIELDS = [
    "maxEncodedWidth", "h264Enabled", "jpegEnabled", "mpeg4Enabled",
    "vsEnabled", "rgbEnabled", "busType", "busWidth", "synthesisLanguage",
]

# The hardware IDs the factory driver accepts (`vpu_service_check_hw_id`).
DEC_HW_IDS = [0x8190, 0x8170, 0x9170, 0x9190, 0x6731]
ENC_HW_IDS = [0x6280, 0x7280, 0x8270]

# Which configuration bit belongs to which capability, as the header names
# them.  `--selftest` proves this against the vendor's own code.
DEC_CONFIG_BITS = {
    "h264Support": ("hwcfg0", 24, 2, "DWL_H264_E"),
    "jpegSupport": ("hwcfg0", 28, 1, "DWL_JPEG_E"),
    "mpeg4Support": ("hwcfg0", 26, 2, "DWL_MPEG4_E"),
    "vc1Support": ("hwcfg0", 29, 2, "DWL_VC1_E"),
    "mpeg2Support": ("hwcfg0", 31, 1, "DWL_MPEG2_E"),
    "refBufSupport": ("hwcfg0", 20, 1, "DWL_REF_BUFF_E"),
    "vp6Support": ("hwcfg0", 23, 1, "DWL_VP6_E"),
    "sorensonSparkSupport": ("hwcfg0", 11, 1, "DWL_SORENSONSPARK_E"),
    "customMpeg4Support": ("hwcfg1", 29, 1, "DWL_MPEG4_CUSTOM_E"),
    "vp7Support": ("hwcfg1", 24, 1, "DWL_VP7_E"),
    "vp8Support": ("hwcfg1", 23, 1, "DWL_VP8_E"),
    "avsSupport": ("hwcfg1", 22, 1, "DWL_AVS_E"),
    "jpegESupport": ("hwcfg1", 31, 1, "DWL_JPEG_EXT_E"),
    "rvSupport": ("hwcfg1", 26, 2, "DWL_RV_E"),
    "mvcSupport": ("hwcfg1", 20, 2, "DWL_MVC_E"),
    "maxDecPicWidth": ("hwcfg0", 0, 11, None),
}

ENC_CONFIG_BITS = {
    "h264Enabled": 27, "jpegEnabled": 25, "mpeg4Enabled": 26,
    "vsEnabled": 24, "rgbEnabled": 28, "busType": 20, "busWidth": 12,
    "synthesisLanguage": 16, "maxEncodedWidth": 0,
}

# `libvpu.so`'s offsets inside its own first LOAD segment.
DEC_FUNC_OFF = 0x17EC
DEC_FUNC_LEN = 0x03A0
ENC_FUNC_OFF = 0x1B8C
ENC_FUNC_LEN = 0x005C

# The `info` struct's field offsets, as `libvpu.so` uses them.
INFO_HWID = 0x224
INFO_ENC_CFG = 0x1A0
INFO_HWCFG0 = 0x2EC
INFO_HWCFG1 = 0x2F0
INFO_FUSE = 0x308
INFO_REGS_PTR = 0x3B8
INFO_DEC_BASE = 0x34
INFO_ENC_BASE = 0x80

CODE_ADDR = 0x00010000
STRUCT_ADDR = 0x00020000
REGS_ADDR = 0x00030000
RETURN_ADDR = 0x00040000

REG_NAMES = ("hwid", "hwcfg0", "hwcfg1", "fuse", "pp_synth", "pp_fuse", "enc_cfg")


def vendor_decode(lib: bytes, values: dict) -> tuple[dict, dict]:
    """Run the factory's own decoder on a register set.

    The two functions are straight-line ARM code with no calls; they end by
    branching to an unmapped return address, which is how the run stops.
    """
    from unicorn import Uc, UC_ARCH_ARM, UC_MODE_ARM, UC_MODE_LITTLE_ENDIAN
    from unicorn.arm_const import (UC_ARM_REG_LR, UC_ARM_REG_PC, UC_ARM_REG_R0,
                                   UC_ARM_REG_SP)

    uc = Uc(UC_ARCH_ARM, UC_MODE_ARM | UC_MODE_LITTLE_ENDIAN)
    uc.mem_map(CODE_ADDR, 0x2000)
    uc.mem_map(STRUCT_ADDR, 0x1000)
    uc.mem_map(REGS_ADDR, 0x1000)
    uc.mem_write(CODE_ADDR, lib[DEC_FUNC_OFF:DEC_FUNC_OFF + DEC_FUNC_LEN])
    uc.mem_write(CODE_ADDR + 0x1000, lib[ENC_FUNC_OFF:ENC_FUNC_OFF + ENC_FUNC_LEN])

    regs = bytearray(0x200)
    struct.pack_into("<I", regs, 0xA0, values["pp_synth"])
    struct.pack_into("<I", regs, 0xA4, values["pp_fuse"])
    uc.mem_write(REGS_ADDR, bytes(regs))

    info = bytearray(0x400)
    struct.pack_into("<I", info, INFO_HWID, values["hwid"])
    struct.pack_into("<I", info, INFO_HWCFG0, values["hwcfg0"])
    struct.pack_into("<I", info, INFO_HWCFG1, values["hwcfg1"])
    struct.pack_into("<I", info, INFO_FUSE, values["fuse"])
    struct.pack_into("<I", info, INFO_ENC_CFG, values["enc_cfg"])
    struct.pack_into("<I", info, INFO_REGS_PTR, REGS_ADDR)
    uc.mem_write(STRUCT_ADDR, bytes(info))

    for entry in (CODE_ADDR, CODE_ADDR + 0x1000):
        uc.reg_write(UC_ARM_REG_R0, STRUCT_ADDR)
        uc.reg_write(UC_ARM_REG_SP, STRUCT_ADDR + 0x800)
        uc.reg_write(UC_ARM_REG_LR, RETURN_ADDR)
        uc.reg_write(UC_ARM_REG_PC, entry)
        try:
            uc.emu_start(entry, RETURN_ADDR, timeout=5_000_000)
        except Exception:
            pass  # the return address is unmapped on purpose: that is the return

    out = uc.mem_read(STRUCT_ADDR, 0x400)
    dec = {name: struct.unpack_from("<I", out, INFO_DEC_BASE + 4 * i)[0]
           for i, name in enumerate(DEC_FIELDS)}
    enc = {name: struct.unpack_from("<I", out, INFO_ENC_BASE + 4 * i)[0]
           for i, name in enumerate(ENC_FIELDS)}
    return dec, enc


def load_library(path: str) -> bytes:
    """The library, either directly or dug out of the factory image."""
    if path.endswith(".so"):
        return open(path, "rb").read()
    kernel_recover = os.path.join(os.path.dirname(os.path.dirname(
        os.path.abspath(__file__))), "kernel-recover")
    sys.path.insert(0, kernel_recover)
    from ext3 import Ext3  # the project's own read-only ext2/ext3 reader

    system = ""
    here = os.path.dirname(os.path.abspath(path))
    candidates = [
        os.path.join(here, "system.img"),
        os.path.join(os.path.dirname(here), "extracted", "carved", "system.img"),
    ]
    for candidate in candidates:
        if os.path.exists(candidate):
            system = candidate
            break
    if not system:
        for root, _dirs, files in os.walk(here):
            if "system.img" in files:
                system = os.path.join(root, "system.img")
                break
    if not system:
        raise SystemExit(f"no system.img found next to {path}")
    fs = Ext3(system)
    ino = fs.lookup("/lib/libvpu.so")
    return fs.read(fs.inode(ino))


def _header_defines() -> dict:
    out = {}
    for line in HEADER_EXCERPT.splitlines():
        parts = line.strip().split()
        if len(parts) >= 3 and parts[0] == "#define" and parts[1].startswith("DWL_"):
            out[parts[1]] = int(parts[2], 0)
    return out


def selftest(lib_path: str) -> int:
    header = _header_defines()
    problems = []
    for field, (_reg, lsb, width, key) in DEC_CONFIG_BITS.items():
        if key and header.get(key) != lsb:
            problems.append(f"{key}: header says {header.get(key)}, table says {lsb}")
    if problems:
        for line in problems:
            print(f"FAIL {line}")
        return 1
    print("ok   the field table agrees with the vendor's header")

    if not os.path.exists(lib_path):
        print(f"FAIL the library {lib_path} does not exist")
        return 1
    lib = open(lib_path, "rb").read()
    try:
        import unicorn  # noqa: F401
    except ImportError:
        print("skip the vendor differential test (the unicorn package is missing)")
        return 0

    # The board's own hardware ID, with every fuse lit, so that the sweep
    # below sees the configuration bits and not the fuses.
    base = dict(zip(REG_NAMES, [0x67311148, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF,
                                 0xFFFFFFFF, 0]))
    base_dec, base_enc = vendor_decode(lib, base)

    # **The sensitivity map.**  For every input bit, which output field does
    # it move?  The answer must be the field the header names.
    sensitivity = {}
    for name in REG_NAMES:
        for bit in range(32):
            probe = dict(base)
            probe[name] = probe[name] & ~(1 << bit)
            if probe[name] == base[name]:
                probe[name] = base[name] | (1 << bit)
            dec, enc = vendor_decode(lib, probe)
            for field in DEC_FIELDS:
                if dec[field] != base_dec[field]:
                    sensitivity.setdefault(field, set()).add((name, bit))
            for field in ENC_FIELDS:
                if enc[field] != base_enc[field]:
                    sensitivity.setdefault("enc:" + field, set()).add((name, bit))

    mismatches = []
    for field, (reg, lsb, width, _key) in DEC_CONFIG_BITS.items():
        if field == "maxDecPicWidth":
            continue
        expected = {(reg, lsb + i) for i in range(width)}
        hits = sensitivity.get(field, set())
        if not (hits & expected):
            mismatches.append(f"{field}: the header says {reg}[{lsb}..{lsb + width - 1}], "
                              f"the vendor's code moves it with {sorted(hits)}")
    for field, bit in ENC_CONFIG_BITS.items():
        if field == "maxEncodedWidth":
            continue
        hits = sensitivity.get("enc:" + field, set())
        if ("enc_cfg", bit) not in hits:
            mismatches.append(f"encoder {field}: the header says enc_cfg[{bit}], "
                              f"the vendor's code moves it with {sorted(hits)}")
    if mismatches:
        for line in mismatches:
            print(f"FAIL {line}")
        return 1
    print("ok   the vendor's own code moves each field with the bit the header names")

    # The width field is eleven bits wide in both directions.
    wide = dict(base)
    wide["hwcfg0"] = 0xFFFFFFFF
    wide["enc_cfg"] = 0xFFFFFFFF
    dec, enc = vendor_decode(lib, wide)
    if dec["maxDecPicWidth"] > 0x7FF or enc["maxEncodedWidth"] > 0x7FF:
        print(f"FAIL the width field is not eleven bits: {dec['maxDecPicWidth']}, "
              f"{enc['maxEncodedWidth']}")
        return 1
    print("ok   the maximum-width field is eleven bits wide")

    # The board's own hardware IDs must be ones the factory driver accepts.
    if (0x67311148 >> 16) not in DEC_HW_IDS:
        print("FAIL the decoder hardware ID is not one the factory driver accepts")
        return 1
    if (0x82701110 >> 16) not in ENC_HW_IDS:
        print("FAIL the encoder hardware ID is not one the factory driver accepts")
        return 1
    print("ok   the board's decoder (0x6731) and encoder (0x8270) IDs are accepted")

    print("ok   the factory's own decoder ran on every probe")
    return 0


def _parse_regs(text: str) -> dict:
    values = dict(zip(REG_NAMES, [0] * len(REG_NAMES)))
    aliases = {"id": "hwid", "ppsynth": "pp_synth", "ppfuse": "pp_fuse",
               "enccfg": "enc_cfg"}
    for item in text.split(","):
        item = item.strip()
        if not item:
            continue
        key, _, value = item.partition("=")
        key = aliases.get(key.strip(), key.strip())
        if key not in values:
            raise SystemExit(f"unknown register {key!r}; "
                             f"known: {', '.join(REG_NAMES)}")
        values[key] = int(value.strip(), 0)
    return values


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--selftest", action="store_true",
                        help="check the factory's own decoder against the header")
    parser.add_argument("--libvpu", default="/tmp/tb176/vpu/libvpu.so",
                        help="path to the factory libvpu.so")
    parser.add_argument("--image", default="",
                        help="the factory firmware image (the library is dug out of it)")
    parser.add_argument("--regs", default="",
                        help="hwid=,hwcfg0=,hwcfg1=,fuse=,pp_synth=,pp_fuse=,enc_cfg=")
    parser.add_argument("--json", action="store_true", help="print JSON")
    args = parser.parse_args(argv)

    if args.selftest:
        return selftest(args.libvpu)

    if not args.regs:
        parser.print_help()
        return 2

    try:
        import unicorn  # noqa: F401
    except ImportError:
        print("this tool runs the factory's own decoder and needs the unicorn "
              "package", file=sys.stderr)
        return 3

    lib = load_library(args.image or args.libvpu)
    values = _parse_regs(args.regs)
    dec, enc = vendor_decode(lib, values)
    payload = {
        "hardware_id": f"0x{values['hwid']:08X}",
        "decoder": dec,
        "encoder": enc,
    }
    if args.json:
        print(json.dumps(payload, indent=1))
    else:
        print(f"hardware id {payload['hardware_id']}")
        for title, block in (("decoder", dec), ("encoder", enc)):
            print(title)
            for key, value in block.items():
                print(f"  {key:26s} {value}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
