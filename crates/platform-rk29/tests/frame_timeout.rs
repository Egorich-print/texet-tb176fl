//! The real backend's frame wait must be **bounded**.
//!
//! `MmioBackend::wait_irq` polls the EBC's status register for the
//! frame-done bit. On the device that poll talks to an MMIO window, so the
//! backend itself cannot be built on the host — but the *loop* can: it is
//! `backend::poll_frame_done`, and it takes the status word from a closure.
//!
//! What is checked here:
//!
//! * the wait stops as soon as the frame-done bit is set;
//! * a frame that never finishes is reported as a **timeout** after exactly
//!   the backend's poll limit — not an infinite hang, and not a limit that
//!   is off by one.
//!
//! The status register and its frame-done bit are the factory's: `REG 0x3C`
//! and bit 1 (`tst r1, #2`, kernel file `0x19B934`).

use texet_platform_rk29::backend::{FRAME_DONE_POLL_LIMIT, MmioError, poll_frame_done};
use texet_platform_rk29::regs;

/// The wait returns as soon as the frame is done.
#[test]
fn the_wait_returns_when_the_frame_is_done() {
    let mut polls = 0u32;
    let status = poll_frame_done(FRAME_DONE_POLL_LIMIT, || {
        polls += 1;
        if polls == 3 {
            // the frame-done bit, plus another bit the handler would see
            regs::IRQ_FRAME_DONE | 0x40
        } else {
            0
        }
    })
    .expect("the frame is done");

    assert_eq!(status & regs::IRQ_FRAME_DONE, regs::IRQ_FRAME_DONE);
    assert_eq!(polls, 3, "the wait stops at the frame-done bit");
}

/// A frame that never finishes times out — after exactly the limit.
#[test]
fn the_wait_gives_up_after_its_limit() {
    let mut polls = 0u32;
    let err = poll_frame_done(FRAME_DONE_POLL_LIMIT, || {
        polls += 1;
        0
    })
    .expect_err("a frame that never finishes must time out");

    assert_eq!(
        err,
        MmioError::FrameTimeout {
            polls: FRAME_DONE_POLL_LIMIT
        }
    );
    assert_eq!(
        polls, FRAME_DONE_POLL_LIMIT,
        "the wait polls exactly its limit, no more and no less"
    );
    assert!(
        err.to_string().contains("poll"),
        "the error says what timed out and after how many polls: {err}"
    );
}

/// The bound is a plain limit: the same mechanism, at a small one.
#[test]
fn a_small_limit_times_out_after_exactly_that_many_polls() {
    let mut polls = 0u32;
    let err = poll_frame_done(5, || {
        polls += 1;
        0
    })
    .expect_err("nothing is done");

    assert_eq!(err, MmioError::FrameTimeout { polls: 5 });
    assert_eq!(polls, 5);
}

/// The bound is generous: hundreds of millions of polls, so that a real
/// E-Ink update (seconds) is never cut short.
#[test]
fn the_limit_is_generous() {
    let limit = FRAME_DONE_POLL_LIMIT;
    assert!(
        limit > 100_000_000,
        "the limit must be in the hundreds of millions of polls, not {limit}"
    );
}
