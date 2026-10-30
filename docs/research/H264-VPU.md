# H.264 / VPU — Rockchip RK2918 (teXet TB-176FL)

Consolidates `research/media/H264-VPU.md`, `research/media/MEDIA-API-DESIGN.md`,
`research/hardware/HARDWARE-INVENTORY.md`, `research/media/VIDEO-BENCHMARK.md`.

## Verdict

The RK2918 **does have a hardware VPU block** in silicon, exposed in-kernel as `VPU_SERVICE` +
`vpu_mem` (`arch/arm/mach-rk29/vpu_mem.c`). That is not the same as "H.264 decode works today":
only the Rockchip VPU service shim was found, not a high-level codec driver or a usable userspace
component. The factory image ships the kernel driver and an image/PDF decoder, but **no verifiable
H.264/AV1 codec component**.

## Factory-image evidence (offsets in SRC-IMG)

- `0x4c1648` "hclk_cpu_vcodec", `0x4c1669` "pd_vcodec" (VPU clock/power domain)
- `0x4c211e` … `0x4c2c` `vpu_mem` messages; `0x4c2435` "arch/arm/mach-rk29/vpu_mem.c"
- `0x4c2793` "VPU_SERVICE: HW ID = 0x%08x"
- `0x4c27b3` "VPU_SERVICE: Compatible HW found at 0x%08lx"
- `0x4c27e3` "VPU_SERVICE: No Compatible HW found ..."
- `0x4c2934` "VPU_SERVICE: enc isr with no task waiting"
- `0x4c2962` "VPU_SERVICE: dec isr with no task waiting"
- `0x4c2990` "VPU_SERVICE: pp isr with no task waiting"
- `0x4c2ce9` "failed to reserve dec HW regs"; `0x4c2d50` "failed to reserve enc HW regs"
- `0x4c2dfc` "can't request vdpu irq"; `0x4c2e27` "can't request vepu irq"

## What the ROM claims to support

- Raw grep for "omx"/"OMX"/"MediaCodec" found only incidental matches (none like `OMX.rockchip.*`),
  no standalone libomx. The factory stack looks like a native Linux VPU-service path, not Android
  MediaCodec.
- Only substantial codec-ish code in carved ELFs: `0x1315aa0 _GLOBAL__I_JP2KArithDecoder.cpp` plus
  JBIG2/JPEG2000 — a PDF/image decoder (tetraphilia style), not video.
- "MPEG" appears only at `0x4f7c05`, `0xab7c05` (small, partition headers).
- No "h264"/"avc"/"vp8"/"vp9"/"av1" codec-name evidence.

## Driver availability gap (open question)

- VPU service is a thin register/IRQ shim; actual bitstream decoding needs a userspace counterpart
  driving registers with codec-specific framing.
- No open public driver for RK2918's VPU codec block has been located (HARDWARE-UNKNOWNS Q-002 family).
- `crates/media-core` provides the pipeline seam and `MockDecoder` for host testing; hardware backend
  is unimplemented.

## Media API seam (crates/media-core)

```
CompressedStream -> Demux -> DecoderBackend -> DecodedFrame -> Grayscale/Resize -> E-Ink
trait DecoderBackend { name; decode(chunk)->Option<DecodedFrame>; flush()->Vec<DecodedFrame>; }
DecodedFrame { dims, pts_ms, pixels: Vec<u8> } (8-bit gray)
```

Backends: Hardware (RK VPU over VPU_service ioctls), Software (openh264/dav1d/rav1d), Mock.
Decoded frames then `to_gray4()` / `scale(target)`. Dither (1-bit) and dirty-region detection belong
downstream in eink-core/eink-compositor. `PlaybackPolicy` (target_fps, drop_non_keyframes,
min_panel_interval_ms) is the throttle; reduced modes are policy values, not code branches.

## Measured (host, 600×800)

From `tools/media-bench`:

| Operation | Cost µs/frame |
|---|---:|
| gray8 → gray4 | 102.1 |
| scale 640×480 → 600×800 (NN) | 272.5 |
| 1-bit threshold dither | 710.9 |
| dirty pixel compare | 60.1 |

Framebuffer memory: 1-bit 60 KiB, 4-bit 240 KiB, 8-bit 480 KiB. Conversion is sub-ms and is not the
bottleneck; decode and panel refresh are. Target throughput 2 fps = 960 kpx/s.

## Conclusion

Hardware decode is *not confirmed*, software real-time H.264 on a single Cortex-A8 is not plausible
at E-Ink resolutions, and there is no usable codec driver in hand. Mitigations live in policy
(`PlaybackPolicy`, MockDecoder) and future `research/media/AV1-FEASIBILITY.md`.
