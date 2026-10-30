# H264 VPU — Rockchip RK2918

## Verdict
The RK2918 **does have a hardware VPU block** in the rk29 SoC silicon, exposed
in-kernel as `VPU_SERVICE` + `vpu_mem` (`arch/arm/mach-rk29/vpu_mem.c`),
verified directly in the factory firmware image strings (offsets below). This is
not the same as "H.264 decode works today": the public visible evidence is the
Rockchip VPU service interface, not a high-level video codec driver.

## Factory-image evidence (offsets in firmware image)
- `0x4c1648` "hclk_cpu_vcodec", `0x4c1669` "pd_vcodec" (VPU clock/power domain)
- `0x4c211e` .. `0x4c2c..` vpu_mem messages ; `0x4c2435` "arch/arm/mach-rk29/vpu_mem.c"
- `0x4c2793` "VPU_SERVICE: HW ID = 0x%08x"
- `0x4c27b3` "VPU_SERVICE: Compatible HW found at 0x%08lx"
- `0x4c27e3` "VPU_SERVICE: No Compatible HW found ..."
- `0x4c2934` "VPU_SERVICE: enc isr with no task waiting"
- `0x4c2962` "VPU_SERVICE: dec isr with no task waiting"
- `0x4c2990` "VPU_SERVICE: pp isr with no task waiting"
- `0x4c2ce9` "failed to reserve dec HW regs", `0x4c2d50` "failed to reserve enc HW regs"
- `0x4c2dfc` "can't request vdpu irq", `0x4c2e27` "can't request vepu irq"
Confirmed by `research/hardware/HARDWARE-INVENTORY.md`: VPU YES — RK VPU service.

## What the factory ROM claims to support
- Raw grep of the 155 MB image for "omx"/"OMX"/"MediaCodec" found only incidental
  matches (e.g. 0x5ba974 "pOmX", 0xd32586 "voMX", 0xcc3373 "OmX[") — no Android
  OMX component names like "OMX.rockchip." and no standalone libomx. The factory
  stack appears to be a native Linux VPU-service path, not Android MediaCodec.
- One strong adjacent-library match: `0x1315aa0 _GLOBAL__I_JP2KArithDecoder.cpp`
  and JBIG2/JPEG2000 decoder symbols — the only substantial codec-ish code in the
  carved ELF binaries is a PDF/image decoder (tetraphilia JP2K/JBIG2), not video.
- Strings "MPEG" appear only at `0x4f7c05` and `0xab7c05` (small, partition headers).
- No "h264", no "avc", no "vp8"/"vp9", no "av1" codec-name evidence found.
- Conclusion: the factory ROM ships the RK VPU service kernel driver and an image/PDF
  decoder, but exposes **no verifiable H.264/AV1 codec component in userspace**.

## Driver availability
- Rockchip's vpu service is a thin register/IRQ shim; the actual bitstream decoding
  needs a userspace counterpart that drives registers with codec-specific framing.
- No open public driver for RK2918's VPU codec block has been located here. This
  remains the open question documented in `research/hardware/HARDWARE-UNKNOWNS.md`.
