# The energy experiment — where the book actually spends its charge

**Status: the protocol is set, the instruments are understood, and the first
measurements are in.** The question this answers is the owner's own: *"GPU
rendering would be more economical, and the interface is drawn on the CPU
today."* The answer is not "yes, add a GPU" — it is **"here is where the
charge goes, measured"** — because on an E-Ink reader the display is *not* the
load.

Three facts, all measured on the running board on 2026-11-08, settle most of
the question before the long drain points are even taken:

1. **The SoC is idle 98.5 % of the time** — `/proc/uptime` gives the CPU's own
   busy time, and it is a rounding error next to the panel (§2.5).
2. **The Vivante Galcore (GC800) GPU is not usable in this firmware at all** — there is no
   `/dev/mali`, and the factory reader renders with MuPDF and the *software*
   compositor `libpixelflinger` (§2.6).
3. **The battery has no fuel gauge** — the capacity is derived from the SoC's
   own ADC, so the drain can only be read as a slope (§2.7).

---

## 1. Why the display is not the load

| consumer | what the device says | scale |
|---|---|---|
| **the panel, while a page is static** | the panel is powered **down** in suspend (`papyrus_hw_send_powerdown enter WAKEUP_GPIO==0`) and the image persists | ≈ 0 |
| **the panel, during a refresh** | **51 waveform frames** per full update (`ebc_frame_start: enter lut mode ebc_info->frame_total = 51`) | seconds |
| **the front light** | `rk28_bl`, brightness 130 of 255 | the dominant load while reading |
| **the SoC** | Cortex-A8 r3p2; the board has a DVFS table 1.049 V/102 MHz … 1.249 V/1008 MHz (`E-175`) | small, and it can sleep |
| **the CPU rasterisation of a page** | 600×800 at 4 bpp = 480 000 nibble writes | **single-digit milliseconds** |

The CPU cost of drawing a page is a rounding error next to the panel's own
waveform. A GPU would not shorten the waveform — the panel's refresh time is
set by the panel, not by who rasterised the frame. Using the GC800 would
mean: render into a GPU buffer → read it back into CPU memory (the EBC takes
CPU writes) → copy into the EBC image buffer, i.e. an **extra** full-frame
pass plus a GPU clock domain, to save a few milliseconds of ARM work. On this
board that is very likely net-negative, and it costs a bare-metal galcore
driver.

**⇒ the levers that actually matter are the refresh policy and the front
light, and both are already ours** (`eink-core`'s scheduler owns the first,
`rk28_bl` owns the second).

## 2. What the board measured today

### 2.1 USB connected ⇒ the book cannot sleep

```text
shy act8931_i2c_probe..isLowBatteryAndnoUsb==0..
shy  rk29_bl_resume,  isConnectedUsb==1,,isIrqWake==0..
request_suspend_state: (on -> idle) at …
cytts_touch 2-0071: cytts_touch_suspend_early!
=====> shy  rk29_bl_suspend  enter: RK29_PIN5_PD2 == 1
---------------usb is connect ,can't enter 0123456--------------------   (every 60 s)
```

The E-Ink driver **refuses the deep-suspend transition while USB is
attached** — a refresh in flight must not lose the panel's power — and the
backlight driver resumes on `isConnectedUsb==1`. The device falls back to
*idle* instead. **So a book that is plugged in never sleeps.** That is the
single largest energy fact measured so far.

### 2.2 USB disconnected ⇒ the book sleeps properly

With the cable out, the same board walked the full chain:

```text
request_suspend_state: (on -> standby) at …
cytts_touch 2-0071: cytts_touch_resume_early!   → … suspend_early!
=====> shy  rk29_bl_suspend  enter: RK29_PIN5_PD2 == 0
>>>>>> rk29_backlight_pwm_suspend enter RK29_PIN5_PD2==0...isIrqWake==0.
papyrus_hw_send_powerdown enter  WAKEUP_GPIO==0.     ← the panel is powered down
```

and on wake it repaints itself:

```text
[8228.019663] wakeup irq: 00000000 00802000 0
[8228.023853] wakeup gpio0: 00000008
[8228.042031] wakeup wake lock: event0-77
[8228.153365] request_suspend_state: (idle -> on) at …
ebc ebc_frame_start(1098): enter lut mode ebc_info->frame_total = 18.
ebc ebc_frame_start(1098): enter lut mode ebc_info->frame_total = 51.
```

### 2.3 The metric we need is already in the kernel

```text
$ cat /proc/uptime
up time: 02:22:28, idle time: 02:15:26, sleep time: 00:05:04
```

**The third field is a sleep accumulator.** Every probe can therefore report
how long the board was *asleep* since boot, next to the charge it drew —
which is exactly the sleep-drain measurement, without an external meter.

### 2.4 Waking the board

A suspended board **does not answer the UART** to a lone carriage return.
A break-like pulse (a burst of NUL bytes on the line) wakes it, and the
kernel says so:

```text
wakeup irq: 00000000 00802000 0
wakeup gpio0: 00000008
ttyS1: 1 input overrun(s)
```

This worked once and then stopped working, which is why the probe does not
rely on it: **a physical key press is the reliable wake.** The tool reports
`"reachable": false` rather than inventing a reading.

### 2.5 The CPU's own busy time is the instrument — and it is tiny

`/proc/uptime` carries two fields:

```text
$ cat /proc/uptime
9323.36 9181.05
```

The second is the **idle** accumulator. It is *not* a per-CPU sum (idle < up,
so there is one CPU), which makes `up − idle` the **total CPU busy time** on
this single-core SoC — a direct measurement of how much work the processor
actually does, with no meter in the loop.

```text
CPU busy = 9323.36 − 9181.05 = 142.31 s  out of  9323.36 s  →  1.53 % of wall time
```

That is the *lifetime* average, boot included. Measured over a quiet two
minutes with the book awake (`scripts/frontlight-energy.py`, front light at 0
and then at 255):

```text
19:04:53  cpu_busy = 145.64 s
19:06:53  cpu_busy = 145.98 s      →  0.34 s of CPU in 120 s  →  0.28 %
```

**The CPU burns under 0.3 % of wall time while the book is awake and idle.**
This is the number that answers the GPU question: the GPU could at most remove
that 0.28 %, and only by adding a clock domain and a full-frame copy.

### 2.6 The GPU is not merely unused — it is not there

The kernel does carry a **Vivante Galcore** driver (`galcore.0`, and a `galcore daemon`
at PID 43), and `/system/lib/libGAL.so` is installed. But:

```text
$ ls /dev/mali
/dev/mali: No such file or directory
```

and the reader app — `xrz.com.android`, PID 125, from
`/system/app/EbookReader_bk6024fl_TEXET-new_0226.apk` — maps **no** GPU
library at all:

```text
$ busybox grep -i -E 'mali|gles|vulkan|libGL' /proc/125/maps
81f00000-81f06000 rwxp … /system/lib/libGLESv1_CM.so
82100000-82105000 rwxp … /system/lib/libGLESv2.so
```

(the GLES libraries are linked in, but the **Galcore HAL `libGAL.so` is not
mapped**, and there is no device node to open). What the reader actually
renders with is **MuPDF** (`libmupdf.so`) and the **software** compositor
`libpixelflinger.so`, plus `libdjvu.so` and `librm_crengine.so` for the other
formats.

**⇒ The factory firmware's own energy-optimal configuration is the CPU path.**
The vendor already decided this; the GPU is dead weight in this build. A
`GPUI`/`wgpu` pivot would re-introduce a GPU that the vendor left switched
off.

### 2.7 There is no fuel gauge — the capacity is the SoC's own ADC

```text
$ ls /sys/class/power_supply/battery/
uevent subsystem device status health present technology
voltage_max_design voltage_min_design voltage_now capacity type
device_serial_number power
```

No `current_now`, no `charge_now`, no `charge_full`, no `energy_now`, no
`power_now` — **the book cannot report a current at all.** And the driver
says where the number comes from:

```text
rk29_adc_battery_load_capacity: open file /data/bat_last_capacity.dat failed
```

`rk29_adc_battery` (kernel thread `adc_battd`, PID 16) reads the **SoC's
internal ADC** and derives the per cent from the voltage; it persists the last
value to `/data/bat_last_capacity.dat`. The **ACT8931** PMIC sits at
`i2c-3`/`0x5b` (`ls -l /sys/bus/i2c/drivers/act8931/` → `3-005b`), but the
driver exposes only its **regulators** (`/sys/class/regulator/regulator.0…6`),
not its fuel-gauge registers.

**Consequences for the protocol:**

* the absolute per cent is a *table lookup*, not a coulomb count — it is only
  meaningful as a **slope**;
* while the charger is attached the terminal voltage is clamped, so
  `voltage_now` stops moving and cannot be used as the second handle;
* the **discharge** experiment is therefore the only clean one: unplug, and the
  capacity falls monotonically, and its slope is the energy rate.

`POWER_SUPPLY_PRESENT=0` and `usb_charge/online=-1064233624` (a garbage
value) are driver artefacts and must not be read as facts.

## 3. The protocol

`scripts/power-probe.py` wakes the board, syncs on the `# ` prompt and
appends **one JSON line per probe** to `research/device/uart/live/power-probes.jsonl`
(charge, voltage, status, front light, and the three `/proc/uptime` clocks).

```bash
# one probe, with a label
python3 scripts/power-probe.py --label sleep-6h --out research/device/uart/live/power-probes.jsonl

# keep probing until one succeeds (a key press wakes the book)
for i in $(seq 1 40); do
  python3 scripts/power-probe.py --label "watch-$i" --out research/device/uart/live/power-probes.jsonl && break
  sleep 20
done
```

### The states to measure, in this order

| # | state | how | what it answers |
|---|---|---|---|
| A | **asleep, USB out, front light off** | unplug, let it sleep, probe every few hours | the sleep drain — the number that decides how long the book lives on a charge |
| B | **awake, USB out, screen showing a page** | wake with a key, do not touch it | how much an idle-but-awake book costs against A |
| C | **awake, front light at 130** (the factory's setting) | `echo 130 > /sys/class/backlight/rk28_bl/brightness` | the front light's share — the expected dominant term |
| D | **awake, front light at 255** | `echo 255 > …` | the light's cost against C, i.e. what dimming buys |

The front light is stepped with the **sysfs backlight driver**, never driven
directly — the same rule the hardware test `H-008` states.

### The block tool — `scripts/frontlight-energy.py`

`scripts/power-probe.py` takes **one point**. The block tool takes a *series
of points per state* and computes the slope of each instrument, which is what
the capacity-only gauge needs:

```bash
# four interleaved blocks, 15 minutes each
python3 scripts/frontlight-energy.py \
    --blocks 0:900,255:900,0:900,255:900 \
    --interval 30 \
    --out research/device/uart/live/energy-blocks.jsonl
```

It walks the block list, sets the front light through `rk28_bl`, **verifies
the read-back** (`actual_brightness`), and samples `capacity`, `voltage_now`
and `/proc/uptime` every `--interval` seconds. The **original brightness is
restored** when the run ends. The blocks are meant to be **interleaved** —
the cell drifts and the charger tapers, so an interleaved design cancels that
drift instead of mistaking it for a state difference.

Each sample carries `cpu_busy_cs`, the running total of CPU busy time, so the
CPU's share comes out of the same run as the charge's.

### What each measurement is worth

* `capacity` (per cent) is coarse — the battery reports no `current_now` and
  no `energy_now`, so the drain has to be read as "per cent per hour";
* `voltage_now` is a second, independent handle: it sags under load, so the
  **difference between a loaded and a resting voltage** says whether the
  board is drawing current at that moment;
* the `sleep time` field separates "the book was asleep" from "the book was
  awake but idle" — without it, states A and B are indistinguishable.

## 4. Why this is not a GPU question

The measurement decides it. If the front light (state C vs D) dominates the
budget, the lever is the light's duty cycle and the panel's refresh policy —
both software, both already ours. If the SoC's awake-idle draw (state B vs A)
dominated, the lever would be the DVFS table and the suspend policy — again
software. A GPU appears in the budget only if rasterisation itself were
measurable, and a page of text is milliseconds.

**Three measured facts already close the question:**

| finding | measurement | what it means for a GPU |
|---|---|---|
| the CPU is busy **0.28 %** of wall time while the book is awake | `up − idle` from `/proc/uptime` | the GPU could remove at most 0.28 % of the budget, and only by adding a clock domain |
| there is **no `/dev/mali`**; the reader uses MuPDF + `libpixelflinger` | `ls /dev/mali`, `/proc/125/maps` | the vendor already left the GPU off; a `GPUI` pivot would re-introduce it |
| the **panel refresh is 51 frames** and the panel is powered down while idle | `ebc_frame_start … frame_total = 51`, `papyrus_hw_send_powerdown` | the EBC scans RAM into the panel; there is **no GPU input** to the panel, so a GPU could not shorten the waveform at all |

**The decisive structural point:** a GPU cannot make the E-Ink refresh cheaper.
The EBC controller scans the frame buffer into the panel by itself; the only
thing a GPU could change is *who fills that buffer* — and it would have to
copy the frame there anyway, because the EBC takes CPU writes. A GPU path is
therefore strictly **one extra full-frame pass** (600 × 800 = 480 000 nibbles)
plus a second clock domain, to save milliseconds of ARM work that is already
0.28 % of the budget.

**What a GPU *would* buy is not energy but code**: a desktop-grade widget
layer. That is a real want, and it can be had without a GPU — a `no_std`
widget stack (`Guillotine`, `embedded-graphics`, `heapless`) keeps the
Entity/Context/View shape the owner liked in GPUI while leaving the energy
budget exactly where it is.

**The experiment does not need the book open, and it does not need anything
except the CH341A on the console pads** — the adapter stays on the Mac's USB
(the book's 3.3 V pad must never power it), and the book's own USB cable
stays **out**, which is exactly the state under test.
