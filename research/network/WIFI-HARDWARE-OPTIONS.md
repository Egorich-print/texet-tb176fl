# Wi-Fi Hardware Options (RK28xx E-Ink readers, 2013-2014)

## Candidate chipsets commonly paired with RK28xx
- Broadcom BCM4329/BCM4330/BCM43430/BCM43362 (SDIO, firmware blob BCM43xx). Very common in Chinese E-Ink tablets.
- Realtek RTL8189ES/RTL8192CU/RTL8723BS (SDIO/USB, Realtek firmware).
- Atheros AR6003/AR6004 (SDIO, ath6kl firmware).
- RDA RDA5990/RDA5991 (Chinese low-cost).
- Marvell 88W8686/88W8787 (older).

## What a bare-metal driver requires
1. SDIO host controller driver for RK28xx (CMD52/53, clocking, interrupts).
2. Vendor firmware blob upload protocol (chip-specific, proprietary).
3. 802.11 MAC management (scan/assoc/auth/WPA2-PSK), using firmware offload where available.
4. A netdev-style shim feeding Ethernet frames to smoltcp.

## Minimum realistic
Vendor firmware blob (opaque, licensed) + SDIO + limited 802.11 managed mode. Full 802.11 stack in bare-metal is impractical; rely on firmware offload (FullMAC).

## Blocker
The exact Wi-Fi chip in teXet TB-176FL is NOT yet identified by the SoC agent. Without it, driver/firmware cannot be targeted.

## USB networking alternative (diagnostic)
USB RNDIS or NCM gadget on a PC gives a reliable link for development without Wi-Fi. Recommend implementing RNDIS client for tethered testing.
