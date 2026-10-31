# RK2918 media / NEON / graphics claims

Source base: RK2918 datasheet V1.0 (rockchip.fr), local PDF.

## Cortex-A8 + NEON
- Datasheet §1.1.1 (p.6): "ARM Cortex-A8 processor ... Full implementation of ARM architecture v7-A"; "Embedded NEON technology for multimedia and signal processing by executing Advanced SIMD and VFP instruction sets"; "13-stage main integer core pipeline and 10-stage NEON media core pipeline"; 32KB L1 I/D + 512KB L2. Max frequency up to 1 GHz typical.
- Verdict: NEON is integrated in the RK2918's Cortex-A8 per the datasheet. Confidence HIGH (datasheet). Memory-bandwidth/decode throughput remain board-dependent and are not stated.

## H.264 / VP8 hardware decode (2011 Rockchip press release claim)
- Source press release: https://www.rock-chips.com/a/en/News/Press_Releases/2011/0107/207.html (not fetched here; claims cited in task).
- Datasheet §1.1.6 (p.11) "Video CODEC": real-time decoder of MPEG-1/2/4, H.263, H.264, AVS, VC-1, RV, VP8, Sorenson Spark; H.264 HP level 4.2 1080p@60fps; VP6/VP7/VP8 1080p@60fps; H.264 encoder BP/MP/HP level 4.0. Shared internal memory and bus interface.
- Verdict: the hardware VPU decode claims are substantiated by the datasheet. Confidence HIGH.

## VPU block in the kernel tree
- RK29 kernel tree contains `vpu_mem.uu` and `vpu_service.uu` (uuencoded ELF objects) plus headers; symbols `vpu_service_ioctl`, `vepu_isr`, `vdpu_isr`, `reg_copy_to_hw`, etc. are present in `vpu_service.o`. So a VPU service driver is shipped, but only as a prebuilt blob (source not in tree). Confidence HIGH for existence, MEDIUM that it covers 1080p per kernel code (datasheet says yes).
- `RK29_VCODEC_PHYS` = 0x10104000 is the VPU register block.

## 2D/3D graphics
- Datasheet §1.1.9 (p.14-15): OpenGL ES 1.1/2.0, OpenVG 1.1, DirectFB, EGL 1.4; 2D graphics engine (Bit/Stretch/Filter Blit, ROP, alpha blending, rotation); 3D IEEE 32-bit floating-point pipeline. Verdict supported. Confidence HIGH.
