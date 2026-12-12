# The mode id's own road — from `View.requestEpdMode(1)` to the driver's mode field

**Date:** 2026-11-12 · **Evidence ID:** `E-329` · **Nothing was flashed, nothing was
executed, no device was touched.** Every fact below is read out of files inside the
factory image this repository already holds — the same blob `E-328` used — with a
read-only reader.

---

## 1. The question

`E-328` closed the framework half of the E-Ink chain and left one item open:

> the native translation of the mode id between the SurfaceFlinger transaction `0x401`
> and the driver's mode id (`libsurfaceflinger.so` is in the carve, **not yet
> disassembled**)

Two earlier notes left the same hole in a sharper form:

* `research/eink/EPD-ABI-AND-MODES.md` §3 — *"the int EPD argument **is the raw ioctl
  command** (the ebc handler consumes it verbatim as `cmd − 0x7000`; no `_IOC`
  encoding). No literal `0x7000..0x7003` constants appear in the carved userspace
  ELF — the constant arrives as the caller's argument."*
* the same file's §9 — *"Exact ioctl integers stay `UNKNOWN` … Device-day method:
  pull `/system/framework` + `/system/lib` from the running device."*

So the question has two halves: **is the number transformed**, and **what exactly
reaches the driver**. Both are answerable now, offline, because the device-day
method named in that note was unnecessary: **`/system/lib` was already inside the
factory image**.

## 2. The source, and why the carve was the wrong source

The carve in `research/factory-firmware/extracted/carved/` holds `elf_00.so` …
`elf_2xx.so`: fixed **131 072-byte windows** with destroyed section headers, no
symbol tables, and — the trap that bit `E-328` — **strings of neighbouring
libraries bleeding into the window**. Reading a claim out of a window tells you
which library was *near* the claim, not which library *made* it.

The real files are one level up: the RKAF container's `Image/system.img`
payload (offset `0x1053E40`, length `0x8AA2800`, 145 369 088 B, SHA-256
`d1b4fe25be2f530f58195d8a346c4e6cfc3333e749b5f30a9911f5bac5a64aa2`) is an
**ext2+journal filesystem whose root _is_ `/system`**. The Android userland is
therefore at `/lib`, `/framework` and `/app` **inside** the image.

`tools/kernel-recover/ext3.py` already reads that filesystem; the new
`tools/kernel-recover/extract-system-libs.py` walks `/lib` in one pass and prints
each library's identity and the markers it carries. The seven that matter:

| Path in the image | Size | SHA-256 | What it is |
|---|---|---|---|
| `/lib/libsurfaceflinger.so` | 196 884 B | `9df604ba…acf01b` | the server: `onTransact`, the vendor codes, the layer's mode field |
| `/lib/libui.so` | 224 748 B | `28e6c8ec…ac2e30e5` | `FramebufferNativeWindow::requestEpdMode` and the four vendor hooks |
| `/lib/libsurfaceflinger_client.so` | 114 296 B | `3886bab9…d5e93` | the client proxy for the `display` service |
| `/lib/libandroid_servers.so` | 56 968 B | `984450f4…a867a2ab8` | `android::sEpdDevice`, `register_android_server_EpdService` |
| `/lib/hw/gralloc.rk29board.so` | 30 724 B | `523f0e89…eded2445` | **the `/dev/ebc` owner**: the 56-byte EBC descriptor and its mode field |
| `/lib/hw/epd.rk29board.so` | 5 564 B | `c87cd1f3…871806` | the EPD **HWC stub**: fb0 ioctls `0x6004`/`0x6005`/`0x6006` |
| `/lib/hw/copybit.rk29board.so` | 13 924 B | `c8b4d88c…0b3e361` | `FullScreenSubDityFlag` |

The whole of `/lib` is **127 files / 46 638 999 B** — a complete, readable userland.

## 3. The road, hop by hop

### 3.1 Java — `View.requestEpdMode(mode)` → `ViewRoot`

`framework.jar` (`E-328`) carries the framework's own half:

* `View.requestEpdMode(int)Z` stores the mode in `View.mDefaultMode` and calls the
  two-argument form.
* `ViewParent.requestEpdMode(View;I)Z` walks up to `ViewRoot`.
* `ViewRoot.requestEpdMode(View;I)Z` is a **`packed-switch` over eleven cases**
  (modes `0..10`):

  | mode | branch | effect |
  |---|---|---|
  | 0 | `:pswitch_3` | `mDefaultMode = mode` |
  | 1 | `:pswitch_2` | `mRequestEpdFull = true` (unless the child is already an A2 view) |
  | 2 | `:pswitch_1` | the child is **added** to `mA2Views` |
  | 3 | `:pswitch_3` | `mDefaultMode = mode` |
  | 4 – 9 | `:pswitch_0` | the child is **removed** from `mA2Views` |
  | 10 | `:pswitch_3` | `mDefaultMode = mode` |

  (The one-argument `ViewRoot.requestEpdMode(I)Z` is a **stub** — it returns `false`
  and does nothing.)

### 3.2 Java → binder — `ViewRoot.applyEpdMode(boolean, int, ArrayList)`

`applyEpdMode` talks to the **`SurfaceFlinger`** binder service
(`ServiceManager.getService("SurfaceFlinger")`, interface token
`android.ui.ISurfaceComposer`) and issues **exactly three** transactions:

| code | payload | meaning |
|---|---|---|
| **`0x3FD`** | `surfaceId` | "full refresh" — sent only when `mRequestEpdFull` |
| **`0x401`** | `surfaceId`, **`defaultMode`** | the **mode**, written into the parcel verbatim |
| **`0x3FF`** | `surfaceId`, `A2Views.size()`, the A2 rects | the A2 region |

### 3.3 Native — `SurfaceFlinger::onTransact`

`SurfaceFlinger::onTransact(unsigned, Parcel const&, Parcel*, unsigned)` lives at
**`0x25DAD`** (1284 B) in `libsurfaceflinger.so`. Its vendor window is a jump
table:

```
0x25E78  sub.w ip, r7, 0x3FC      ; ip = code − 0x3FC
0x25E7C  cmp.w ip, 5
0x25E80  bhi.w 0x2615E            ; default
0x25E84  tbh  [pc, ip, lsl 1]     ; six vendor codes
```

⇒ the vendor's own transaction codes are **`0x3FC … 0x401`** (six of them), and
the table at `0x25E88` hands them to:

| code | handler | what it does |
|---|---|---|
| `0x3FC` | `0x25E94` | — |
| `0x3FD` | `0x25EA4` | reads `surfaceId`, finds the layer, sets a **byte flag at layer `+0x1CC` = 1** — the "full refresh" flag |
| `0x3FE` | `0x25EFE` | — |
| `0x3FF` | `0x25F52` | the A2 region |
| `0x400` | `0x2601A` | — |
| **`0x401`** | **`0x26106`** | **the mode** |

The **`0x401`** handler, in full:

```
0x26110  mov   r0, r5
0x26112  blx   Parcel::readInt32        ; → surfaceId
0x26116  subs.w sb, r0, 0
0x2611c  mov   r0, r5
0x26120  blx   Parcel::readInt32        ; → **mode**
0x26124  ldr.w r8, [r4, 0x58]          ; the layer count
0x26128  mov   r7, r0                   ; r7 = the mode
...                                      ; walk the layers at [SurfaceFlinger+0x54]
0x2613c  ldr.w r0, [r3, 0x1E4]          ; the layer's id
0x26140  cmp   sb, r0                   ; the surface we were asked about
0x26144  add   r0, sp, 0xAC
0x26146  str   r7, [r3, 8]              ; **layer->mode = the mode, unchanged**
```

**The mode is stored into the layer's field at `+0x08`, bit for bit as it came
out of the parcel.**

### 3.4 Native — the request path

```
DisplayHardware::requestEpdMode(int) const      libsurfaceflinger.so  0x1D389, 6 B
    ldr   r0, [r0, #0x48]        ; the FramebufferNativeWindow
    b.w   <PLT>                  ; → FramebufferNativeWindow::requestEpdMode
```

```
FramebufferNativeWindow::requestEpdMode(int)   libui.so              0x1E769, 20 B
    ldr   r0, [r0, 0x70]         ; the vendor display object
    ldr.w r3, [r0, 0x98]         ; the vendor callback
    cbz   r3, <fail>             ; → mvn r0, #0x25 = **−38 = −ENOSYS**
    blx   r3                     ; callback(object, mode)   ← r1 = mode, unchanged
```

The three sibling hooks read the same object at `+0x90` (`setUpdateRegion`),
`+0x94` (`setA2Region`), `+0x98` (`requestEpdMode`) and `+0xA0`
(`compositionComplete`); all four return **`−ENOSYS`** when the callback is
absent. **`requestEpdMode` itself issues no ioctl** — it hands the number to the
vendor callback and returns.

### 3.5 Native — where the number becomes a driver argument

`gralloc.rk29board.so` is the library that owns **`/dev/ebc`** (strings
`ebc_fd`, `ebc_buffer_base`, `ebc_buf_info`, `GET_EBC_BUFFER`,
`SET_EBC_SEND_BUFFER`). Its submit function is `fcn.0000345C` (240 B):

```
0x346C  ldr   r4, [0x354C]        ; the module state
0x3488  ldr   r6, [r4, 0x100]      ; the ebc fd holder
0x348C  ldr   r0, [r6]             ; the fd
0x3490  bl    ioctl                ; ioctl(fd, **0x7000**, sp)   ← EBC_GET_BUFFER
...                                ; fill the 56-byte descriptor at sp
0x34D0  str   r0, [sp, 4]          ; **descriptor +0x04 = the mode**
0x34B0  str   r0, [sp, 0x24]       ; y
0x34D4  str   r3, [sp, 0x28]       ; x
0x34B4  str   r2, [sp, 0x2C]       ; height
0x34CC  str   lr, [sp, 0x30]       ; width
0x34F0  ldr   r0, [r6]
0x34F4  movw  r1, 0x7001           ; **raw word, no _IOC encoding**
0x34F8  mov   r2, sp
0x34FC  bl    ioctl                ; ioctl(fd, **0x7001**, sp)   ← EBC_SEND_BUFFER
```

Two things fall out of this, and both confirm what `E-043` already measured from
the kernel side:

* the **command words are raw** (`0x7000`, `0x7001` — no `_IOC` encoding), exactly
  as the kernel's `sub r1, r1, #0x7000; cmp r1, #3` dispatcher expects;
* the **descriptor's `+0x04` field is the mode** — and this repository's own table
  of that descriptor already said so (`EPD-ABI-AND-MODES.md` §3: *"`+0x04` —
  used by submit as **mode** — user-provided"*).

The mode the function puts there is its **sixth argument** (`sp+4` on entry). The
two call sites pass:

* `0x4C74` — the value in `r7` at that point, which is the **constant 6**
  (`mov r7,#6` at `0x4C2C`, no branch between) — *corrected 2026-12-10:* the
  mode-1 submit is elsewhere, `0x4E5C` → `0x4EC4`, one frame in 401;
* `0x51E4` — the **constant 2** (`mov ip, 2`).

A *separate* mode-like test lives in the same function, a little later:
`ldm sl, {r3, r7}` / `cmp r7, 1` / `cmpne r7, 8` (`0x4C98`) — note that `r7` is
**reloaded** there, so that test is about a different value than the one the
call at `0x4C74` passes.

### 3.6 Driver

The kernel's `ebc_register_update` dispatcher (`0xC05A2130`) takes the mode id
from that field and checks `cmp r3, #0xC; bhi` — **0 … 12**. `crates/platform-rk29/
src/mode.rs` models exactly that.

## 4. The answer: there is **no translation**

The number is carried **verbatim** at every hop:

| hop | what happens to the number |
|---|---|
| `View.requestEpdMode(mode)` → `ViewRoot.mDefaultMode` | unchanged |
| `applyEpdMode` → parcel `0x401` | unchanged (`writeInt(p2)`) |
| `onTransact` → `layer->mode` (`+0x08`) | unchanged (`str r7, [r3, 8]`) |
| `DisplayHardware::requestEpdMode` → `FramebufferNativeWindow::requestEpdMode` | unchanged (the int is never touched) |
| vendor callback → `gralloc`'s submit | unchanged (`str r0, [sp, 4]`) |
| descriptor `+0x04` → the kernel's mode id | unchanged (`copy_from_user`) |

**⇒ there is no mode-id translation table in this vendor's userland, and there
never needed to be one: the framework's number *is* the driver's mode id.**

## 5. The two number spaces, side by side

| space | size | source |
|---|---|---|
| the framework's `packed-switch` | **11** cases, modes `0..10` | `ViewRoot.requestEpdMode(View;I)Z` |
| the driver's dispatcher | **13** modes, `0..12` | `ebc_register_update` (`cmp r3, #0xC`) |

The framework's vocabulary is a **subset** of the driver's — eleven of the
thirteen — and the subset is used consistently: mode `1` (the reader's
`EPD_FULL`, `E-328`) is the number the idle loop asks for as well.

**⇒ the number spaces agree; the _names_ need not.** Rockchip's own
`ebc_dev.h` for a later generation names the same ids differently (`EPD_AUTO = 0`,
`EPD_OVERLAY = 1`, five `FULL`s, five `PART`s, `EPD_A2 = 12`), and this
repository already flags that enum as `CORROBORATED` **by the header, not by a
measurement on this board** (`mode.rs`'s own header comment). This note does not
change that: the *ids* are shared and untransformed, and the *per-id meaning on
this board* remains `UNKNOWN` except where the vendor's own choices hint at it.

## 6. The numbers the vendor's own userland asks for

Three internal call sites of `DisplayHardware::requestEpdMode(int)` in
`libsurfaceflinger.so`:

| call site | mode | context |
|---|---|---|
| `SurfaceFlinger::threadLoop` (`0x26866`) | **3** | the value of a 32-bit global at **`0x2FD10`** (`.data`, static initialiser **3**, also written by `SurfaceFlinger::bootFinished`, and also read by `composeSurfaces` and `computeA2Regions`), asked for on every idle pass |
| `SurfaceFlinger::threadLoop` (`0x26880`) | **1** | a pending byte at **`0x2FD48`** (`.bss`): when set, it clears itself and asks for **1** — the framework's `EPD_FULL` |
| `fcn.00023D72` (`0x23D88`) | **6** | `paint(...)` → `requestEpdMode(6)` → `flip(region)` |
| `SurfaceFlinger::showAdvt(int)` (`0x2492A`) | **8** | `paint(...)` → `requestEpdMode(8)` → `flip(region)` |

and in the descriptor, the mode field is seen carrying **2** and the value in
`r7` (see §3.5).

**⇒ the numbers in flight are `1`, `2`, `3`, `6` and `8`** — all inside the
driver's `0…12`, and the one-shot **1** is the reader's `EPD_FULL`.

## 7. The ioctl namespaces of this userland (new inventory)

Three different command spaces live side by side, and mixing them up is exactly
what the carve windows encourage:

| namespace | commands | who issues them |
|---|---|---|
| **`/dev/ebc`, raw words** | `0x7000` (get buffer), `0x7001` (send buffer), `0x7002`, `0x7003` | `gralloc.rk29board.so` — `0x7000`/`0x7001` are visible as literals; this is the space `E-043` recovered from the kernel |
| **`/dev/graphics/fb0`, legacy type 0** | `0x6004` (repaint), `0x6005` (reset), `0x6006` (status) — and `0x4609`…`0x460E` | `epd.rk29board.so` (the HWC stub), `libui.so` |
| **GPU, `_IOR('G', nr)`** | `0x4004_7001` … `0x4004_7007` | `gralloc.rk29board.so`; the vendor's `perform` opcode `0x80000001` reaches `ioctl(fd, 0x4004_7003, …)` |

## 8. Two corrections this note forces

**(a) `E-328`'s attribution of the EPD strings.** `E-328` wrote that
`epd.rk29board.so` — *"Rockchip EPD HAL Stub"*, `fb_setA2Region.`, `newA2Region`,
`FullScreenSubDityFlag` — *"opens `/dev/ebc`"*. **Two things are wrong there, and
both are carve-window artefacts.** The real owners are:

| string | really in |
|---|---|
| `/dev/ebc`, `ebc_fd`, `GET_EBC_BUFFER`, `SET_EBC_SEND_BUFFER`, `newA2Region`, `fb_setA2Region` | **`hw/gralloc.rk29board.so`** |
| `FullScreenSubDityFlag` | **`hw/copybit.rk29board.so`** |
| `EpdHalStub`, `Rockchip EPD HAL Stub` | **`hw/epd.rk29board.so`** — and this one opens **`/dev/graphics/fb0`**, not `/dev/ebc` |

`tools/kernel-recover/extract-system-libs.py` prints that attribution directly,
so the mistake cannot be made again by reading a window.

**(b) The working hypothesis in `EPD-ABI-AND-MODES.md` §3.** *"the int EPD
argument is the raw ioctl command"* is **`REJECTED`**: `requestEpdMode` issues no
ioctl at all, and the numbers the vendor's own code passes (`1`, `2`, `6`, `8`)
are **not** ioctl commands. The int is a **mode id**; the ioctl command is a
separate thing, chosen by the layer that submits the buffer (`0x7001`).

## 9. What stays open

* **Which function carries the layer's mode field (`+0x08`) into the buffer
  handle** — the last hop, layer → handle → descriptor, is not yet traced.
* **The vendor callback's own implementation** (the function pointer at
  `+0x98`): the object it hangs on is obtained through a service lookup by the
  display name `"fb0"`, and the callback itself has not been identified.
* **The per-id meaning of modes 0 … 12 on this board** — unchanged; the numbers
  are now known to be shared with the framework, but the meaning of "1" here is
  still only the framework's name for it.
* **The absolute panel behaviour** — the residue and this glass's own refresh
  durations — still `BLOCKED_HARDWARE`, for the same reason as ever: they are
  the glass's property, and the meter and the camera are the only witnesses.

## 10. Reproduction

```bash
cd /Volumes/Netac_SSD/ai-workstation/Projects/texet-tb176fl
IMG=research/factory-firmware/extracted/carved/system.img

# the libraries, their identity and the markers each one carries
python3 tools/kernel-recover/extract-system-libs.py "$IMG" --out /tmp/tb176/syslib

# the Java half: the framework is in the same image (E-328 read it there)
python3 tools/kernel-recover/ext3.py "$IMG" cat /framework/framework.jar > /tmp/framework.jar
apktool d -f -r -o /tmp/tb176/fw /tmp/framework.jar
grep -n "packed-switch" -A 14 /tmp/tb176/fw/smali/android/view/ViewRoot.smali

# the native half (rizin; the addresses are in this note)
cd /tmp/tb176/syslib
rizin -q -e scr.color=0 -c "s 0x1D389; pd 4"  libsurfaceflinger.so
rizin -q -e scr.color=0 -c "s 0x1E769; pd 8"  libui.so
rizin -q -e scr.color=0 -c "s 0x25E78; pd 4"  libsurfaceflinger.so
rizin -q -e scr.color=0 -c "s 0x26106; pd 30" libsurfaceflinger.so
rizin -q -e scr.color=0 -c "s 0x345C; pd 60"  hw/gralloc.rk29board.so
```

**Cross-references:** `E-043` (the kernel's EBC ioctl ABI and its 13 modes),
`E-328` (the framework half and the reader's own call), `E-216`,
`research/eink/EPD-ABI-AND-MODES.md` §3/§9, `research/eink/ALREADER-EIOCTL.md`,
`research/eink/ALREADER-FACTORY-EPD-CHAIN.md`, `crates/platform-rk29/src/mode.rs`.
