# Official teXet flashing procedure (from PDF manual)

Source: `research/factory-firmware/original/Обновление ПО_teXet_TB-176FL.pdf` (6 pages, A4; tool: Microsoft Word → Distiller 10.1.2). Extracted via pdftotext -layout.

> ⚠️ **VENDOR-ONLY REFERENCE — DO NOT RUN.** The steps below are transcribed from the vendor manual for documentation only. This project does not run `teXet FW updater.exe`, does not install the `rockusb` driver, and does not click “Erase IDB” / “Upgrade”. Vendor flashing is out of scope; see `docs/flashing/FLASHING-ROUTES.md` and `docs/flashing/IRREVERSIBLE-FAILURES.md`.

## Steps
1. (p.1) Back up all data on the book — update may erase memory.
2. (p.1) Extract downloaded archive with an archiver (e.g. WinRAR).
3. (p.1) Run `teXet FW updater.exe` as Administrator (right-click → Run as administrator).
4. (p.2) The FW file (`teXet_TB-176FL_firmware_v1.0.img`) is auto-loaded into the program window.
5. (p.2) Power off the book. Press and hold the "enter main menu" button on the chassis.
6. (p.2) Connect the book to PC via micro-USB; release the button.
7. (p.3) Install driver for the unknown device: Device Manager → device → "Install driver" → manual search → folder `Driver`; pick subfolder matching OS/arch (e.g. `Driver\x86\win7`); Next → Finish.
8. (p.4) After driver install, the tool reports device in **LOADER** mode. Click **"Erase IDB" (Стереть IDB)**.  **(vendor flow only — DO NOT RUN in this project.)** On success messages "Success" and "No devices found" appear.
9. (p.5) Wait several minutes for mode to switch to **MASKROM**. When tool shows "Device in MASKROM mode", click **"Upgrade" (Обновить)**.  **(vendor flow only — DO NOT RUN in this project.)** Do not press buttons or unplug during flashing (several minutes).
10. (p.6) On completion message "SUCCESS" appears; click "Exit".
11. (p.6) Disconnect from PC; device runs post-flash update load. Wait. Then select menu language; book enters main menu.

## USB modes observed
- LOADER first (after driver), then MASKROM (after Erase IDB). Tool waits for MaskROM before flashing — i.e. a deliberate full low-level reflash path.

## Driver
- Rockchip `rockusb` driver, x86/x64, OS: Win2000/XP/Vista/Win7 (per Driver/ folders). VID/PID resolved at runtime from config.ini (RKUSB_VID/PID blank by default; Rockchip defaults 0x2207 / 0x330x).
