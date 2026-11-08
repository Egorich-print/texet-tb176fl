# The energy experiment — where the book actually spends its charge

**Status: the protocol is set and the first measurements are in.** The question
this answers is the owner's own: *"GPU rendering would be more economical,
and the interface is drawn on the CPU today."* The answer is not "yes, add a
GPU" — it is **"here is where the charge goes, measured"** — because on an
E-Ink reader the display is *not* the load.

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

**The experiment does not need the book open, and it does not need anything
except the CH341A on the console pads** — the adapter stays on the Mac's USB
(the book's 3.3 V pad must never power it), and the book's own USB cable
stays **out**, which is exactly the state under test.
