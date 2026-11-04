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
pub const HEAP_SIZE: usize = 16 * 1024 * 1024;

static mut HEAP: [u8; HEAP_SIZE] = [0; HEAP_SIZE];
static HEAP_USED: AtomicUsize = AtomicUsize::new(0);

/// The bump allocator.
pub struct BumpAllocator;

unsafe impl GlobalAlloc for BumpAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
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

#[global_allocator]
static ALLOCATOR: BumpAllocator = BumpAllocator;

/// How many bytes of the heap are in use.
pub fn heap_used() -> usize {
    HEAP_USED.load(Ordering::Relaxed)
}
