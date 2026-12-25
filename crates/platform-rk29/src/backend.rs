//! Implementations of the [`crate::ebc::EbcHal`] seam.
//!
//! * [`SimulatorBackend`] — a host model: registers are plain memory, every
//!   write is recorded, and the test decides when the EBC "raises its
//!   interrupt". This is what keeps the driver core testable without
//!   hardware.
//! * [`MmioBackend`] — the real thing, over [`crate::mmio::MmioWindow`].
//!   It exists so the driver core runs unchanged on the device; it is never
//!   exercised by tests.

use crate::bringup;
use crate::ebc::EbcHal;
use crate::mmio::MmioWindow;
use crate::regs;

/// Number of 32-bit registers covered by the verified block.
const REG_COUNT: usize = (regs::EBC_SIZE / 4) as usize;

/// How many times the real backend polls the EBC's status register for the
/// frame-done bit before it gives up.
///
/// **Why the wait needs a bound at all.** On the device the EBC raises IRQ
/// 47 when the frame is done; this backend polls the status register
/// instead of taking the interrupt. A frame that never completes — a panel
/// that never finishes its update, a bus that never answers — would then
/// hang the kernel forever, with no diagnostic at all. The bound turns that
/// hang into an error the caller can report.
///
/// **Why the bound is so large.** An E-Ink update takes **seconds**: the
/// project's own scheduler estimates a full refresh at 1200 ms and a partial
/// one at 180 ms (`texet-eink-core`'s `SchedulerPolicy`), and a real panel
/// takes longer than its estimate. A poll is a **volatile 32-bit read of the
/// EBC's status register** over the APB bus — tens of cycles, not thousands
/// — so a very large number of polls costs seconds of wall clock and
/// nothing else.
///
/// At the board's 1 GHz (`INFERRED` — the SoC's nominal clock, not a
/// measured figure here) a poll of 10…100 cycles is 10…100 ns, so this
/// bound is **≈4 s to ≈40 s** of waiting (`INFERRED` — the per-poll cost is
/// an estimate, not a measurement). That is comfortably above the longest
/// update the panel is expected to take, and still short enough that a stuck
/// frame is *reported* instead of hanging.
///
/// ⚠ **This bound is the project's own, not the factory's.** The factory
/// waits for the interrupt and its only backstop timer is armed with a
/// sentinel, so it effectively waits forever
/// (`research/eink/wave3/EBC-IRQ.md` §4). Replacing the poll with a real
/// interrupt wait is still an open item (the same note, §5 item 7); until
/// then, this bound is what keeps a stuck frame from hanging the kernel.
pub const FRAME_DONE_POLL_LIMIT: u32 = 400_000_000;

/// Polls `read_status` for the EBC's frame-done bit, at most `limit` times.
///
/// The status word is the one the IRQ handler would read from
/// [`regs::IRQ_STATUS`]; the frame is done when bit 1
/// ([`regs::IRQ_FRAME_DONE`]) is set, and the word is returned as it was
/// read.
///
/// This is the real backend's wait, split out so that the **bound** is
/// testable on the host: the backend itself cannot be constructed there (it
/// talks to an MMIO window), but this loop can be handed a status that
/// never sets the done bit.
///
/// Returns [`MmioError::FrameTimeout`] when the limit is reached without
/// the frame being done.
pub fn poll_frame_done<F: FnMut() -> u32>(limit: u32, read_status: F) -> Result<u32, MmioError> {
    poll_frame_done_counting(limit, read_status).map(|(status, _)| status)
}

/// The same wait, **counting** the polls it took.
///
/// The count is the number that separates two readings of a slow frame that
/// look identical in the log: a frame that really took that long (the count
/// is whatever it is) and a wait that ran out its bound (the count is the
/// limit, and the wait ends in a timeout). Board65 spent **155 s** between
/// `frame start` and the codes line — near the 400-million bound — and the
/// log could not say which of the two it was. Now it can.
///
/// Returns the status word and the number of polls taken (one or more).
pub fn poll_frame_done_counting<F: FnMut() -> u32>(
    limit: u32,
    mut read_status: F,
) -> Result<(u32, u32), MmioError> {
    for polls in 1..=limit {
        let status = read_status();
        if status & regs::IRQ_FRAME_DONE != 0 {
            return Ok((status, polls));
        }
    }
    Err(MmioError::FrameTimeout { polls: limit })
}

// For 54-phase Home or pair-b. Avoid polling the display bus at full
// speed early; return to tight polling well before the expected 636 ms DONE.
fn poll_home(
    hz: u64,
    mut now: impl FnMut() -> u64,
    mut read: impl FnMut() -> u32,
) -> Result<(u32, u32), MmioError> {
    // Round up once, outside the hot loop. Reject invalid clock metadata.
    let hz = u32::try_from(hz)
        .ok()
        .filter(|&v| v != 0)
        .ok_or(MmioError::FrameTimeout { polls: 0 })? as u64;
    let interval = hz.div_ceil(100_000);
    let tight = (hz * 11).div_ceil(20);
    let timeout = hz * 2;
    let start = now();
    let mut last = start;
    let mut next = start;
    let mut polls = 0;
    let mut stalled = 0;
    for _ in 0..4_000_000 {
        let t = now();
        if t < last || t - start >= timeout {
            break;
        }
        stalled = if t == last { stalled + 1 } else { 0 };
        if stalled >= 1024 {
            break;
        }
        last = t;
        if t < next {
            continue;
        }
        polls += 1;
        let status = read();
        if status & regs::IRQ_FRAME_DONE != 0 {
            return Ok((status, polls));
        }
        if t - start < tight {
            next = t.saturating_add(interval);
        }
    }
    Err(MmioError::FrameTimeout { polls })
}

/// Bounded low-traffic wait for frame DONE used when
/// `TEXET_EBC_QUIET_POLL=1` is compiled in.
///
/// Polls the EBC status register at most once per `interval_ticks` of the
/// timer clock, and between timer reads spins on `core::hint::spin_loop()`
/// (CPU-internal hint instructions — no DDR loads/stores and no MMIO traffic).
/// This avoids the continuous uncached-DDR instruction fetches and tight EBC
/// MMIO reads of `poll_frame_done_counting` while the EBC is fetching its two
/// 4-bpp planes over AHB.
pub fn poll_quiet_done(
    interval_ticks: u64,
    timeout_ticks: u64,
    mut now: impl FnMut() -> u64,
    mut read: impl FnMut() -> u32,
) -> Result<(u32, u32), MmioError> {
    if interval_ticks == 0 || timeout_ticks == 0 {
        return Err(MmioError::FrameTimeout { polls: 0 });
    }
    let start = now();
    let mut last = start;
    let mut next_poll = start;
    let mut polls = 0u32;
    for _ in 0..50_000_000u32 {
        for _ in 0..512 {
            core::hint::spin_loop();
        }
        let t = now();
        if t < last || t.saturating_sub(start) >= timeout_ticks {
            break;
        }
        last = t;
        if t < next_poll {
            continue;
        }
        polls = polls.saturating_add(1);
        let status = read();
        if status & regs::IRQ_FRAME_DONE != 0 {
            return Ok((status, polls));
        }
        next_poll = t.saturating_add(interval_ticks);
    }
    Err(MmioError::FrameTimeout { polls })
}

fn quiet_poll_enabled() -> bool {
    match option_env!("TEXET_EBC_QUIET_POLL") {
        Some(value) => matches!(value.trim(), "1" | "true" | "yes"),
        None => false,
    }
}

/// A recorded register write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegWrite {
    pub offset: u16,
    pub value: u32,
}

/// Host simulation of the EBC register window.
///
/// Register semantics modelled here are exactly the ones the factory driver
/// exercises: plain storage, plus the [`regs::IRQ_STATUS`] completion bit
/// that [`SimulatorBackend::raise_irq`] arms and [`EbcHal::wait_irq`]
/// consumes. Everything else the panel does is deliberately unmodelled.
#[derive(Debug)]
pub struct SimulatorBackend {
    regs: [u32; REG_COUNT],
    log: heapless_vec::Vec<RegWrite, 512>,
    pending_irq: bool,
}

// A tiny bounded vec keeps the crate `no_std` + dependency-free (the
// firmware rule: empty third-party dependency graph). 512 recorded writes
// cover any single update sequence with headroom.
mod heapless_vec {
    pub struct Vec<T, const N: usize> {
        buf: [core::mem::MaybeUninit<T>; N],
        len: usize,
    }

    impl<T, const N: usize> core::fmt::Debug for Vec<T, N> {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            f.debug_struct("Vec").field("len", &self.len).finish()
        }
    }

    impl<T, const N: usize> Vec<T, N> {
        pub const fn new() -> Self {
            Vec {
                buf: [const { core::mem::MaybeUninit::uninit() }; N],
                len: 0,
            }
        }

        pub fn push(&mut self, value: T) -> Result<(), T> {
            if self.len == N {
                return Err(value);
            }
            self.buf[self.len].write(value);
            self.len += 1;
            Ok(())
        }

        pub fn len(&self) -> usize {
            self.len
        }
    }

    impl<T: Copy, const N: usize> Vec<T, N> {
        pub fn get(&self, index: usize) -> Option<T> {
            if index < self.len {
                // SAFETY: index < len, and every slot below len was
                // initialised by push.
                Some(unsafe { self.buf[index].assume_init() })
            } else {
                None
            }
        }
    }
}

impl SimulatorBackend {
    /// Creates a simulator with all registers at 0.
    pub fn new() -> Self {
        SimulatorBackend {
            regs: [0; REG_COUNT],
            log: heapless_vec::Vec::new(),
            pending_irq: false,
        }
    }

    /// The recorded write log, oldest first.
    pub fn writes(&self) -> impl Iterator<Item = RegWrite> + '_ {
        (0..self.log.len()).filter_map(move |i| self.log.get(i))
    }

    /// Number of recorded writes.
    pub fn write_count(&self) -> usize {
        self.log.len()
    }

    /// Simulates the EBC completing a frame: arms the frame-done bit in the
    /// IRQ status register.
    pub fn raise_irq(&mut self) {
        self.pending_irq = true;
        self.regs[(regs::IRQ_STATUS / 4) as usize] |= regs::IRQ_FRAME_DONE;
    }

    fn index(offset: u16) -> usize {
        (offset / 4) as usize
    }
}

impl Default for SimulatorBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl EbcHal for SimulatorBackend {
    type Error = SimError;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        if (offset as u32) >= regs::EBC_SIZE || !offset.is_multiple_of(4) {
            return Err(SimError::BadOffset(offset));
        }
        self.regs[Self::index(offset)] = value;
        let _ = self.log.push(RegWrite { offset, value });
        Ok(())
    }

    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error> {
        if (offset as u32) >= regs::EBC_SIZE || !offset.is_multiple_of(4) {
            return Err(SimError::BadOffset(offset));
        }
        Ok(self.regs[Self::index(offset)])
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        // The model is cooperative: a test must call `raise_irq` first.
        if !self.pending_irq {
            return Err(SimError::NoInterrupt);
        }
        self.pending_irq = false;
        let status = self.regs[Self::index(regs::IRQ_STATUS)];
        self.regs[Self::index(regs::IRQ_STATUS)] &= !regs::IRQ_FRAME_DONE;
        Ok(status)
    }
}

/// Simulator error cases.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimError {
    /// The offset is outside the verified register block, or unaligned.
    BadOffset(u16),
    /// `wait_irq` was called with no pending interrupt.
    NoInterrupt,
}

impl core::fmt::Display for SimError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SimError::BadOffset(o) => {
                write!(f, "register offset {o:#06x} outside the verified block")
            }
            SimError::NoInterrupt => write!(f, "no EBC interrupt pending"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for SimError {}

/// The real-hardware backend over an [`MmioWindow`].
///
/// Construction is deliberately explicit and `unsafe`-adjacent: the caller
/// must be running on RK29xx hardware with the EBC clocks enabled. Tests
/// never construct this type.
#[derive(Debug)]
pub struct MmioBackend {
    window: MmioWindow,
    /// How many polls the **last** frame wait took — `None` before the first
    /// wait. The count is read by the kernel's log so that a long frame can
    /// be told apart from a wait that ran out its bound (see
    /// [`poll_frame_done_counting`]).
    last_polls: Option<u32>,
    home_clock: Option<(fn() -> u64, u64)>,
    wait_clock: Option<(fn() -> u64, u64)>,
}

impl MmioBackend {
    /// Select bounded low-traffic polling for the next Home or pair-b wait only.
    pub fn set_home_clock(&mut self, clock: Option<(fn() -> u64, u64)>) {
        self.home_clock = clock;
    }

    /// Timer clock available to every bounded quiet frame wait (all modes).
    pub fn set_wait_clock(&mut self, clock: Option<(fn() -> u64, u64)>) {
        self.wait_clock = clock;
    }

    /// How many polls the last frame wait took, if there was one.
    ///
    /// Read by the kernel's log through `HalView::frame_polls`: the count is
    /// what separates a long frame from a wait that ran out its bound.
    pub fn last_frame_polls(&self) -> Option<u32> {
        self.last_polls
    }

    /// # Safety
    ///
    /// `base` must be the mapped physical base of the EBC register block —
    /// on the TB-176FL, [`crate::regs::EBC_BASE`] — and the block's bus
    /// clock must be running.
    ///
    /// The EBC's bus clock is the **`hclk_ebook`** gate: `CLKGATE3_CON`
    /// bit **6** of the CRU, at physical `0x20000068` in this firmware's
    /// (MMU-less) address space. The gate is **active low** — the clock
    /// runs when the bit is *cleared* (the factory's `gate_mode` clears it
    /// on enable, file `0x34974`) — so
    /// [`crate::bringup::clocks_enable`] is what makes this constructor's
    /// precondition true.
    ///
    /// ⚠ The previous revision of this contract named `aclk_lcdc` /
    /// `hclk_lcdc`. Those are the **LCDC's** gates (window `0x1010C000`),
    /// not the EBC's.
    #[allow(unsafe_code)]
    pub const unsafe fn new(base: u32) -> Self {
        // SAFETY: the caller upholds the MmioWindow contract.
        MmioBackend {
            window: unsafe { MmioWindow::new(base) },
            last_polls: None,
            home_clock: None,
            wait_clock: None,
        }
    }
}

impl EbcHal for MmioBackend {
    type Error = MmioError;

    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error> {
        self.window.write32(offset, value);
        Ok(())
    }

    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error> {
        Ok(self.window.read32(offset))
    }

    fn wait_irq(&mut self) -> Result<u32, Self::Error> {
        // Spin on the frame-done status bit — the minimal polling model of
        // what the kernel does with IRQ 47. The factory's handler reads
        // `REG 0x3C` and tests **bit 1** (`tst r1, #2`, kernel file
        // `0x19B934`), which is what `regs::IRQ_FRAME_DONE` now names; an
        // interrupt-driven backend replaces this on the real bring-up path.
        //
        // The spin is **bounded**: a frame that never completes would
        // otherwise hang the kernel forever with no diagnostic, so the wait
        // gives up after `FRAME_DONE_POLL_LIMIT` polls and reports a
        // timeout instead.
        let read = || self.window.read32(regs::IRQ_STATUS);
        if quiet_poll_enabled()
            && let Some((now, hz)) = self.home_clock.or(self.wait_clock)
            && hz > 0
        {
            // One EBC status read every ~2 ms and an outer bound of 4 s. A
            // 64-phase chunk is ~0.75 s and a tail ~0.64 s, so 4 s leaves
            // >5× margin while reporting a stuck frame by its poll count.
            let interval = (hz / 500).max(1);
            let timeout = hz.saturating_mul(4);
            let result = poll_quiet_done(interval, timeout, now, read);
            self.last_polls = Some(match result {
                Ok((_, polls)) => polls,
                Err(MmioError::FrameTimeout { polls }) => polls,
            });
            return result.map(|(status, _)| status);
        }
        let result = match self.home_clock.take() {
            Some((now, hz)) => poll_home(hz, now, read),
            None => poll_frame_done_counting(FRAME_DONE_POLL_LIMIT, read),
        };
        // The count is kept even on a timeout: a wait that ran out its bound
        // is exactly the case the number has to report.
        self.last_polls = Some(match result {
            Ok((_, polls)) => polls,
            Err(MmioError::FrameTimeout { polls }) => polls,
        });
        result.map(|(status, _)| status)
    }
}

/// The real-hardware implementation of [`bringup::Bus`]: the CRU, the GRF
/// and the three GPIO ports the EBC's bring-up touches.
///
/// The windows are the **physical** blocks of the factory kernel's own iomap
/// table (`rk29_io_desc`, file `0x1E908` onwards) — the same argument, and
/// the same "no MMU" caveat, as [`crate::bringup`] states. Tests never
/// construct this type; they use a host-side fake bus instead.
#[derive(Debug)]
pub struct MmioBus {
    /// One window per [`bringup::Block`], in the block's discriminant order.
    ///
    /// The length and the order both come from [`bringup::Block::ALL`]: the
    /// array used to be written out by hand, and when `Gpio1` was inserted in
    /// the middle of the enum the hand-written list kept five entries and the
    /// old order — so `Gpio6`'s index went past the end and the board
    /// panicked (`E-406`).
    windows: [MmioWindow; bringup::Block::ALL.len()],
}

impl MmioBus {
    /// # Safety
    ///
    /// The caller must be running on the TB-176FL with the APB window
    /// (`0x20000000`) mapped — the address space this firmware runs in (no
    /// MMU) — and must not touch these blocks from anywhere else.
    ///
    /// Each window is one of the factory's own iomap blocks: the CRU
    /// (file `0x1E9A8`), the GRF (file `0x1E998`) and GPIO ports 4, 5 and 6
    /// (files `0x1EA08`, `0x1EA18`, `0x1EA28`) and port 1 (file `0x1E9D8`).
    #[allow(unsafe_code)]
    pub unsafe fn new() -> Self {
        MmioBus {
            // SAFETY: the caller upholds the mapping precondition above; the
            // bases and the sizes are the factory's own physical iomap
            // entries, and `Block::ALL` is every block in the order the
            // `block as usize` casts in `read32`/`write32` index.
            windows: core::array::from_fn(|index| unsafe {
                let block = bringup::Block::ALL[index];
                MmioWindow::with_size(block.base(), block.size())
            }),
        }
    }
}

impl bringup::Bus for MmioBus {
    fn read32(&mut self, block: bringup::Block, offset: u16) -> u32 {
        self.windows[block as usize].read32(offset)
    }

    fn write32(&mut self, block: bringup::Block, offset: u16, value: u32) {
        self.windows[block as usize].write32(offset, value);
    }
}

/// MMIO backend error cases. Bounds violations panic inside
/// [`MmioWindow`] by contract, so the only error the backend reports is
/// the one its frame wait can raise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmioError {
    /// The EBC never raised the frame-done interrupt within the backend's
    /// poll bound — the frame did not finish in time.
    FrameTimeout {
        /// How many times the status register was polled before the wait gave
        /// up.
        polls: u32,
    },
}

impl core::fmt::Display for MmioError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MmioError::FrameTimeout { polls } => write!(
                f,
                "the EBC did not raise the frame-done interrupt (REG 0x3C bit 1) after {polls} polls"
            ),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for MmioError {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quiet_poll_reads_status_sparsely_and_stops_on_done() {
        let mut t = 0u64;
        let mut reads = 0u32;
        let out = poll_quiet_done(
            100,
            10_000,
            || {
                t += 10;
                t
            },
            || {
                reads += 1;
                if reads == 3 { regs::IRQ_FRAME_DONE } else { 0 }
            },
        );
        assert_eq!(out, Ok((regs::IRQ_FRAME_DONE, 3)));
        assert_eq!(reads, 3);
        assert!((220..1_000).contains(&t));

        let mut t2 = 0u64;
        let err = poll_quiet_done(
            50,
            500,
            || {
                t2 += 10;
                t2
            },
            || 0,
        );
        assert!(matches!(err, Err(MmioError::FrameTimeout { polls }) if (5..=12).contains(&polls)));
    }

    use crate::ebc::{EbcDriver, Window};
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn home_poll_preserves_status_and_bounds_bad_clocks() {
        let mut t = 0u64;
        let mut reads = 0;
        let result = poll_home(
            1_000_000_000,
            || {
                t += 1000;
                t
            },
            || {
                reads += 1;
                if reads == 3 { 0x6c2a } else { 0x28 }
            },
        );
        assert_eq!(result, Ok((0x6c2a, 3)));
        assert_eq!(t, 22_000);
        for hz in [0, u64::MAX] {
            assert_eq!(
                poll_home(hz, || unreachable!(), || unreachable!()),
                Err(MmioError::FrameTimeout { polls: 0 })
            );
        }
        let mut ticks = [0, 1, 241, 242, 240].into_iter();
        assert_eq!(
            poll_home(24_000_001, || ticks.next().unwrap(), || 0),
            Err(MmioError::FrameTimeout { polls: 2 })
        );
        assert_eq!(
            poll_home(24_000_000, || 0, || 0),
            Err(MmioError::FrameTimeout { polls: 1 })
        );
        let mut times = [1, 550_000_001, 550_000_002, 2_000_000_001].into_iter();
        assert_eq!(
            poll_home(1_000_000_000, || times.next().unwrap(), || 0),
            Err(MmioError::FrameTimeout { polls: 2 })
        );
    }

    #[test]
    fn simulator_records_writes_in_order() {
        let mut sim = SimulatorBackend::new();
        let driver = EbcDriver::tb176fl();
        driver.clear_border(&mut sim).unwrap();
        driver.write_completion(&mut sim).unwrap();

        let writes: Vec<_> = sim.writes().collect();
        assert_eq!(
            writes,
            vec![
                RegWrite {
                    offset: 0x40,
                    value: 0
                },
                RegWrite {
                    offset: 0x44,
                    value: 0
                },
                RegWrite {
                    offset: 0x48,
                    value: 0
                },
                RegWrite {
                    offset: 0x4C,
                    value: 0
                },
                RegWrite {
                    offset: 0x50,
                    value: 0xFFFF
                },
            ]
        );
    }

    #[test]
    fn simulator_rejects_out_of_block_offsets() {
        let mut sim = SimulatorBackend::new();
        assert_eq!(sim.write_reg(0x4000, 1), Err(SimError::BadOffset(0x4000)));
        assert_eq!(sim.write_reg(0x02, 1), Err(SimError::BadOffset(0x02)));
    }

    #[test]
    fn irq_roundtrip_arms_and_clears_frame_done() {
        let mut sim = SimulatorBackend::new();
        assert_eq!(sim.wait_irq(), Err(SimError::NoInterrupt));
        sim.raise_irq();
        let status = sim.wait_irq().unwrap();
        assert_eq!(status & regs::IRQ_FRAME_DONE, regs::IRQ_FRAME_DONE);
        // consumed
        assert_eq!(sim.wait_irq(), Err(SimError::NoInterrupt));
    }

    #[test]
    fn driver_ack_issues_a_single_register_write() {
        let mut sim = SimulatorBackend::new();
        let driver = EbcDriver::tb176fl();
        // The factory writes its **own** shadow — the word the frame's
        // ending wrote to `REG 0x3C` — and never the register's own value.
        driver.ack_bit(&mut sim, 0x1428, regs::IRQ_BIT_40).unwrap();
        // One ack write, carrying the shadow with the bit set — the factory's
        // single-shadow-write pattern (no intermediate half-state reaches the
        // hardware).
        let writes: Vec<_> = sim.writes().collect();
        assert_eq!(writes.len(), 1);
        assert_eq!(
            writes[0],
            RegWrite {
                offset: crate::regs::IRQ_STATUS,
                value: 0x1428 | regs::IRQ_BIT_40,
            }
        );
    }

    #[test]
    fn window_programming_writes_the_documented_pair() {
        let mut sim = SimulatorBackend::new();
        let driver = EbcDriver::tb176fl();
        driver
            .program_image_addr(&mut sim, 0x1234_5678, 0x9ABC_DEF0)
            .unwrap();
        driver.program_dsp_ctrl(&mut sim, 0, 0).unwrap();
        let _ = Window {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            third_scale: false,
        };
        let writes: Vec<_> = sim.writes().collect();
        assert_eq!(
            writes[0],
            RegWrite {
                offset: 0x24,
                value: 0x1234_5678
            }
        );
        assert_eq!(
            writes[1],
            RegWrite {
                offset: 0x28,
                value: 0x9ABC_DEF0
            }
        );
        assert_eq!(
            writes[2],
            RegWrite {
                offset: 0x08,
                value: crate::ebc::DspCtrl::BASE_FLAGS,
            }
        );
    }
}
