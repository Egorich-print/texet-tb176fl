//! The kernel's first heap: a bump allocator over a static block.
//!
//! The compositor, the document engine and the rasteriser all need `alloc`,
//! so the kernel needs a heap before it can render anything. This is the
//! simplest thing that can work and be *checked*: a bump pointer over a
//! static array in `.bss` (which the boot path already zeroes).
//!
//! # What it is not
//!
//! * There is no free: `dealloc` does nothing, so the heap is only reset by
//!   a reboot. That is fine for a boot-and-render milestone and wrong for
//!   a long-running reader — a real allocator comes with the scheduler.
//! * There is no protection against a corrupt allocation size: the bounds
//!   check is against the block size, and a too-large request returns null
//!   (which `alloc` callers must handle — `Rust`'s `alloc` API treats null
//!   as allocation failure).
use core::alloc::{GlobalAlloc, Layout};
use core::sync::atomic::{AtomicUsize, Ordering};

/// The size of the kernel heap.
///
/// Sixteen mebibytes. The panel's **real** geometry (600×800, 4 bpp) already
/// costs several megabytes of working memory — the compositor's frame, the
/// panel's residual image, the source window, the driver's packing buffer and
/// the frame copies the refresh path makes — and the **drive codes** the EBC
/// reads are one byte per source word *per phase*: 120 000 bytes per phase,
/// and ten phases at the panel's working temperature.
///
/// Measured: the whole boot path — the simulator milestone at the panel's
/// geometry, the panel milestone at the panel's geometry, and a rendered page
/// of text — uses **5 086 984 bytes** of this heap. A heap sized for a toy
/// frame would not survive the first real refresh. The board has 256 MiB of
/// DDR; this is a fraction of a percent.
///
/// The **transition tour** (`ui-autoadvance`) re-renders and re-drives the panel
/// four times after the boot experiment. The bump allocator has **no free** (a
/// `dealloc` is a no-op), so every tour drive's frame, packing buffer and plan
/// stay allocated until the reboot — the boot experiment already leaves only
/// ≈2.7 MB free of the 16 MB heap, and one more full render+drive does not fit.
/// The tour build therefore gets a larger heap; the board's 256 MiB DDR absorbs
/// it easily, and the non-tour builds keep the 16 MB heap untouched.
#[cfg(feature = "ui-autoadvance")]
pub const HEAP_SIZE: usize = 24 * 1024 * 1024;
#[cfg(not(feature = "ui-autoadvance"))]
pub const HEAP_SIZE: usize = 16 * 1024 * 1024;

/// The heap's base alignment.
///
/// The allocator hands out addresses at the alignment the caller asks for,
/// so its **base** must itself be aligned to the largest alignment it
/// promises. A `[u8; N]` static has an alignment of **1** — so without
/// this, the allocator could hand out a misaligned pointer for a `u64`,
/// which is a fault on ARM.
///
/// The bug was found by the host tests this file now carries: the
/// allocator's alignment test asked for a 64-byte-aligned block and got
/// one that was 16-aligned.
/// The heap's storage.
///
/// The field is never *read* by name — the allocator hands out pointers
/// into it — so the dead-code lint has nothing to say about it.
#[repr(align(16))]
struct AlignedHeap(#[allow(dead_code)] [u8; HEAP_SIZE]);

static mut HEAP: AlignedHeap = AlignedHeap([0; HEAP_SIZE]);

/// The largest alignment the allocator can promise.
///
/// A request for more is **refused** (null), not served from a
/// misaligned address: an allocator that cannot meet the request must say
/// so, because the `alloc` API treats null as an allocation failure and a
/// caller can handle that — while a misaligned pointer cannot be handled
/// at all.
pub const MAX_ALIGN: usize = 16;

static HEAP_USED: AtomicUsize = AtomicUsize::new(0);

/// The heap's first byte — the lowest address the allocator hands out.
///
/// The heap is a static array, so its address is fixed at link time: on the
/// board it sits in System RAM (`0x6044_F330`, `linker/board.ld`), in the
/// QEMU model it sits in the model's RAM (which starts at zero).
///
/// It is published because the EBC's image address must be a **RAM** address
/// (`E-239`), and "inside our own heap" is the statement the kernel can
/// actually make about itself.
pub fn heap_base() -> usize {
    core::ptr::addr_of!(HEAP) as usize
}

/// The heap's last byte, exclusive.
pub fn heap_end() -> usize {
    heap_base() + HEAP_SIZE
}

/// The bump allocator.
#[derive(Debug)]
pub struct BumpAllocator;

unsafe impl GlobalAlloc for BumpAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // An alignment the allocator cannot promise is refused.
        if layout.align() > MAX_ALIGN {
            return core::ptr::null_mut();
        }
        let base = core::ptr::addr_of_mut!(HEAP) as *mut u8;
        let mut used = HEAP_USED.load(Ordering::Relaxed);
        loop {
            // respect the alignment the caller asked for
            let start = used.next_multiple_of(layout.align());
            let end = match start.checked_add(layout.size()) {
                Some(end) => end,
                None => return core::ptr::null_mut(),
            };
            if end > HEAP_SIZE {
                return core::ptr::null_mut();
            }
            match HEAP_USED.compare_exchange_weak(used, end, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return unsafe { base.add(start) },
                Err(actual) => used = actual,
            }
        }
    }

    unsafe fn dealloc(&self, _ptr: *mut u8, _layout: Layout) {
        // A bump allocator cannot free; the heap is reclaimed on reset.
    }
}

// Under `cfg(test)` the **test harness** owns the global allocator, and a
// second one would be a duplicate-allocator error. The allocator's own
// logic is still tested — directly, through `BumpAllocator`.
#[cfg(not(test))]
#[global_allocator]
static ALLOCATOR: BumpAllocator = BumpAllocator;

/// How many bytes of the heap are in use.
pub fn heap_used() -> usize {
    HEAP_USED.load(Ordering::Relaxed)
}

/// Rolls the bump pointer back to `mark`.
///
/// Only memory allocated **after** the mark may be rolled back: everything
/// below the mark was already in use when the mark was taken, and the tour keeps
/// live boot structures (`app`, the waveform window) below its mark. The tour uses
/// this to reuse the heap between steps without a free list — each step's frame,
/// drive codes and plan are dead by the end of the iteration, so the next step starts
/// from the same base instead of stacking another ≈12 MiB on the bump.
pub fn reset_to(mark: usize) {
    HEAP_USED.store(mark, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::alloc::Layout;

    /// The allocator's behaviour, in one test.
    ///
    /// The counter is a **global**, and the test harness runs the tests in
    /// parallel — so the allocator's facts are checked in one function, in
    /// order, against the *deltas* rather than against absolute numbers.
    /// (Three separate tests, each asserting an absolute count, raced with
    /// each other and failed for that reason alone.)
    #[test]
    fn the_bump_allocator_hands_out_aligned_memory_and_counts_it() {
        let allocator = BumpAllocator;

        // --- it hands out memory, and counts it ---------------------------
        let before = heap_used();
        let layout = Layout::from_size_align(64, 8).expect("a valid layout");
        let first = unsafe { allocator.alloc(layout) };
        assert!(!first.is_null(), "the allocation must succeed");
        let after_first = heap_used();
        assert!(
            after_first >= before + 64,
            "the allocation must be counted: {before} -> {after_first}"
        );

        let second = unsafe { allocator.alloc(layout) };
        assert!(!second.is_null());
        // The second block starts after the first.
        assert!(
            (second as usize) >= (first as usize) + 64,
            "the blocks must not overlap"
        );
        assert!(heap_used() >= after_first + 64);

        // --- it honours the alignment -------------------------------------
        for align in [1usize, 2, 4, 8, 16] {
            let layout = Layout::from_size_align(3, align).expect("a valid layout");
            let block = unsafe { allocator.alloc(layout) };
            assert!(!block.is_null(), "an alignment of {align} must be served");
            assert_eq!(
                (block as usize) % align,
                0,
                "a block of alignment {align} was not aligned"
            );
        }

        // --- an alignment it cannot promise is refused ---------------------
        let too_aligned = Layout::from_size_align(8, 32).expect("a valid layout");
        assert!(
            unsafe { allocator.alloc(too_aligned) }.is_null(),
            "an alignment of 32 must be refused, not served from a misaligned address"
        );

        // --- a request that does not fit is refused -----------------------
        let impossible = Layout::from_size_align(HEAP_SIZE + 1, 1).expect("a valid layout");
        assert!(
            unsafe { allocator.alloc(impossible) }.is_null(),
            "an oversized request must be refused"
        );

        unsafe {
            allocator.dealloc(first, layout);
            allocator.dealloc(second, layout);
        }
    }
}
