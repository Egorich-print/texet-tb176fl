# Android-путь OEM v1.0: init → приложения → SurfaceFlinger/EBC

**Объект:** research/factory-firmware/original/teXet_TB-176FL_firmware_v1.0.img — 162,494,052 B, SHA-256 1804e8b441945b903fc1889c8f8076f98cf1f247647746cf773b7976b884665c. Имя v1.0 не равно внутреннему FIRMWARE_VER=1.0.1. RKFW update, не полный NAND dump. Анализ офлайн; код не исполнялся. Статические выводы относятся к этому образу. Runtime-утверждения ограничены своими историческими сессиями.

## Краткий статус

- **Init/services:** boot Android container по IMG 0x63E40, page 0x4000; kernel payload по 0x67E40, 5,339,176 B, PA 0x60408000, VA base 0xC0408000, SHA-256 8d4c01a89bd54ce12adfb9ab8b758a2003c077733c73f1178e64c54e52b74b5c. Boot ramdisk gzip 669,120 B, SHA b725f5858078096713495e299dde97675feb8ad39bdbec51f4d498c45026ec35; unpacked cpio 1,075,200 B, SHA 0c42c60d0b25ffa32b12779c228c79dd797b679e6f4fd71eafaa23a612596132. Manifest names /init, init.rc, init.rk29board.rc, ueventd rc, init_battery.sh, rk29xxnand_ko.ko, sbin/adbd and ueventd. Historical extraction summary: /system ro, /data rw, /cache; ANDROID_DATA=/data. Presence of adbd binary is not proof of running service/listener. Full rc stanzas/current service sequence are not available in readable workspace evidence.
- **System:** RKAF system payload starts IMG 0x1053E40; declared 145,571,840 B, carved ext3 145,369,088 B SHA-256 d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2. build.prop says Android 2.3.1/API 9, TB-176FL, teXet/Gajah, ru-RU.
- **HOME vs reader:** eBook shell is /system/app/EbookReader_bk6024fl_TEXET-new_0226.apk, xrz.com.android, v1.0; MainActivity declares category HOME and explicitly launches FBReader, ALReader, CoolReader, DjVuViewer, FileBrowser and FBReader LibraryActivity. This is a declared role, not proof it was resolver-selected or foreground in a particular boot.
- **ALReader:** /system/app/AlReaderTexet_sign_20140218.apk, 4,825,417 B, SHA-256 c2d7248895e71dff26df92791f57b77f878445c91d3bb9a87769a1ed48813bf8; package com.neverland.alreader, v1.43/code 140216, activity com.neverland.alr.AlReader3Activity, no native libs. Broad VIEW handlers: text/*, plain/html, FB2, RTF, EPUB, Mobipocket, Word/DOCX, octet-stream and ZIP. Intent filters advertise resolution; they do not prove every format parses correctly.
- **Other readers:** XRZreader APK bundles FBReader and CoolReader and has no text VIEW filter; eBook launches it explicitly. eBook also launches DjVu viewer. A separate Orion viewer handles images.
- **Clock/recent/library:** ALReader can draw a clock under book text (ProfileManager.clock_under_text), and has %d/%d page progress. That is not evidence of a HOME clock or default setting. Stored profile, recent history and library contents are not in the update package. HOME calls LibraryActivity, but its storage/indexing behavior and actual visible data are not traced here.

## Evidence chain: draw to EBC

1. **Reader/framework:** factory ALReader maps TB-176FL to DEVICE_TEXET176=6 and calls vendor View.requestEpdMode(1), identified as EPD_FULL in the shipped framework. Framework fields: EPD_NULL=-1, AUTO=0, FULL=1, A2=2, PART=3, OED_PART=10. Factory framework.jar: 2,953,066 B, SHA-256 4269b0ce9282f32b786caa50fac15e506d47621e5fdf4f355b83cd011b14fde5. The app paints an ordinary SurfaceFlinger surface; it has no private ioctl, /dev/ebc string or .so.
2. **Binder:** ViewRoot.requestEpdMode maintains mode state. applyEpdMode contacts Binder service SurfaceFlinger and sends 0x3FD (full-refresh flag), 0x401 (surface id + mode), 0x3FF (A2 region). Java mode value is not a raw ioctl.
3. **Native SurfaceFlinger:** libsurfaceflinger.so onTransact file offset 0x25DAD dispatches vendor codes 0x3FC–0x401; 0x401 handler at 0x26106 reads surface id and mode, stores mode unchanged into layer field +0x08 (instruction at 0x26146). These are ELF file offsets, not source-IMG offsets or kernel VA.
4. **Callback / driver:** DisplayHardware::requestEpdMode in libsurfaceflinger.so offset 0x1D389 forwards to FramebufferNativeWindow::requestEpdMode in libui.so offset 0x1E769. It calls a vendor callback with the mode unchanged; absent callback returns -ENOSYS. gralloc.rk29board.so owns /dev/ebc (30,724 B, SHA prefix 523f0e89…eded2445), obtains buffer via raw ioctl 0x7000, stores mode at descriptor +0x04, then submits with 0x7001. Kernel EBC dispatch accepts 0x7000–0x7003 and mode IDs 0–12. Important correction: epd.rk29board.so is an HWC stub for /dev/graphics/fb0, not the /dev/ebc owner.
5. **Frame shape:** historical live fb0 is 800×600, 32 bpp, virtual 800×1200; panel is portrait 600×800. rk29_fb.c → ebc_add_to_dsp_buf_list() → EBC registers base 0x10114000, IRQ 47 → panel bus. EBC frame is 4 bpp / 16 greys. The exact 32→4 bpp mapping was not disassembled in cited reader pass. A frame_total/frame-done event is not optical proof; later historical captures reported completion while the intended pattern was absent on glass.

## Static presence versus execution

Boot manifest and package manifests prove file/config presence; they do not prove init launched each service or APK. An older live capture reported xrz.com.android PID 125 and galcore daemon PID 43, plus reader maps; that proves those processes in that capture only, not automatically for this exact boot. E-189 records a live EBC repaint cmd=0x7000/frame_total=51; this does not prove a correct visible image. Static SurfaceFlinger-to-gralloc tracing proves the code path and arguments, not successful delivery to glass.

## Unknowns / boundaries

- No full readable init rc/script contents or complete service timeline available in this workspace; exact triggers, ordering and per-service runtime state unresolved.
- HOME intent declaration does not prove active resolver/foreground activity; HOME visual hierarchy, clock, recent list behavior and persistence not traced.
- User profile/history and library data are outside this RKFW package; user partition is not a full dump. The location and contents of books are not established here.
- Bundled engines/MIME declarations do not establish successful rendering for every format.
- Exact framebuffer-to-EBC conversion, correct waveform/panel drive and optical result of a specific frame remain separate questions.

## Primary local references

- research/factory-firmware/extracted/boot/boot-images.json
- research/factory-firmware/extracted/MANIFEST.json
- research/boot/flash-path/IMAGE-CONTAINER-FORMAT.md:57-145
- research/simulator/FACTORY-READER-RESOURCES.md:23-73,180-248,252-367,422-450
- research/eink/ALREADER-FACTORY-EPD-CHAIN.md:27-59,94-160
- research/eink/EPD-USERSPACE-MODE-CHAIN.md:40-60,62-163,165-230,251-299
- research/EVIDENCE-INDEX.md:395,405,586-587,598,699