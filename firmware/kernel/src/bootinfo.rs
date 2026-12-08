//! The handover: what the bootloader tells the kernel before it starts.
//!
//! # The contract
//!
//! The factory loader jumps to this kernel **directly** — it is not booted
//! from the factory's `ANDROID!` boot image (`docs/adr/0014-boot-architecture-option-a.md`,
//! ADR-0014) — and the device's own parameter block names the address of an
//! **ATAG block** in RAM:
//!
//! ```text
//! ATAG=0x60000800
//! ```
//!
//! (`research/factory-firmware/extracted/parameter.txt:10`, `E-022`). The
//! loader builds that block at run time: the tag that matters most is
//! `ATAG_MEM`, because **the command line carries no `mem=`** — the RAM size
//! reaches the kernel through that tag and nowhere else (`E-213b`).
//!
//! What the block *contains* has never been read off the board: in loader
//! mode the address `0x60000800` holds **loader code**, not a tag list
//! (`E-224`). But the loader's own **writer** has been read off its binary,
//! and that settles the format (`E-224`): the loader builds the list the
//! classic way —
//!
//! ```text
//! offset 0: u32 size   (in 4-byte words, the whole tag including the header)
//! offset 4: u32 tag    (0x5441_00xx)
//! offset 8: the body
//! ```
//!
//! — the same layout Linux's `struct atag` has. The loader writes
//! `size = 5` (words) for `ATAG_CORE`, which is exactly
//! `sizeof(struct atag_core) / 4`, and it advances its cursor by
//! `size * 4` bytes (`E-224`). A parser that expects the tag **first** would
//! read `tag = 5`, refuse the list, and silently fall back — which is
//! exactly the bug this file had before the loader's writer was read.
//!
//! Every length is still treated as untrusted until it has been checked.
//!
//! # The rule that matters
//!
//! **Absence is not a fault.** A block that is not there, is not an ATAG list,
//! or is malformed must never stop the boot: the kernel falls back to the RAM
//! window it was compiled for and says so on the console. A missing ATAG is
//! a *fact to report*, not a reason to hang.
//!
//! # What is settled and what is not
//!
//! * **Settled** — the tag numbers (the classic ATAG list; `ATAG_MEM` =
//!   `0x54410002` is confirmed by the repository's own byte search,
//!   `E-213b`), the header (`{ u32 size; u32 tag; }`, the size in 4-byte
//!   words and counting the 8-byte header), the 4-byte tag alignment, and
//!   the `ATAG_MEM` body (`start`, `length`) — the layout is the loader's
//!   own, read off its binary (`E-224`).
//! * **Not settled** — whether this loader ever puts an `ATAG_MEM` in the
//!   list at all: the writer that was read builds `ATAG_CORE`,
//!   `ATAG_CMDLINE` and the `ATAG_NONE` terminator, and **no `ATAG_MEM`**
//!   (`E-224`, `E-227`), so the RAM size may still have to come from the
//!   window the kernel was compiled for.

use core::fmt::Write;

/// `ATAG_NONE` — the end of the list.
pub const ATAG_NONE: u32 = 0x0000_0000;

/// `ATAG_CORE` — the first tag of an ATAG list.
pub const ATAG_CORE: u32 = 0x5441_0001;

/// `ATAG_MEM` — the memory window the bootloader gives the kernel.
pub const ATAG_MEM: u32 = 0x5441_0002;

/// `ATAG_CMDLINE` — the kernel command line.
pub const ATAG_CMDLINE: u32 = 0x5441_0009;

/// The family every ATAG tag but `ATAG_NONE` belongs to.
///
/// The tag numbers are `0x5441_00xx`: the high half identifies the list, the
/// low half the tag. A block whose **first** tag is not in this family (and
/// is not the terminator) is not an ATAG list at all.
pub const ATAG_FAMILY: u32 = 0x5441_0000;

/// The size of a tag's header: `{ u32 size; u32 tag; }`.
///
/// **Size first, tag second** — the layout the loader itself writes
/// (`E-224`). The eight bytes are two 4-byte words.
pub const TAG_HEADER_SIZE: usize = 8;

/// The header measured in the unit the size field counts: 4-byte words.
///
/// A tag's size field is the whole tag **in words**, header included, so the
/// smallest legal size is this constant (`E-224`).
pub const TAG_HEADER_WORDS: usize = TAG_HEADER_SIZE / TAG_ALIGNMENT;

/// Tags are 4-byte aligned.
pub const TAG_ALIGNMENT: usize = 4;

/// The size of an `ATAG_MEM` tag: the header, then `start` and `length`.
///
/// The repository's own note counts the **body** ("8 bytes: `start`,
/// `length`", `research/boot/BOARD-RAM-EXTENT.md` §6); with the 8-byte
/// header the tag is 16 bytes in total.
pub const ATAG_MEM_SIZE: usize = TAG_HEADER_SIZE + 8;

/// The largest block the kernel reads from the ATAG address.
///
/// The block states no length of its own — it is a list, terminated by
/// `ATAG_NONE` — so the kernel reads a fixed window and lets the parser
/// decide how much of it is a list. A window of 2 KiB holds the factory's
/// command line (429 bytes), a core tag and a memory tag with room to spare.
pub const ATAG_BLOCK_MAX: usize = 2048;

/// The RAM window the kernel falls back to when the ATAG block says nothing.
///
/// **On the board** it is the System RAM the board's own kernel was given:
/// `0x60000000` + 190 MiB (`0x0BE0_0000`) — read live from the device's
/// `/proc/iomem` (`E-181`, `E-182`; `research/boot/BOARD-RAM-EXTENT.md`).
/// It is the **conservative** choice: the DDR part is 256 MiB, but 66 MiB of
/// it are the board's own resources (`ebc buf`, `win1 buf`) and the
/// unclaimed remainder above `0x6BDFFFFF`, whose use is `UNKNOWN`.
///
/// **In the QEMU model** it is the model's own RAM — 128 MiB at zero, which
/// is what `linker/qemu.ld` and `scripts/run-qemu-smoke.sh` (`-m 128`)
/// describe.
#[cfg(feature = "qemu")]
pub const FALLBACK_RAM_BASE: u32 = 0x0000_0000;
/// The fallback window's size — the model's 128 MiB.
#[cfg(feature = "qemu")]
pub const FALLBACK_RAM_SIZE: u32 = 0x0800_0000;
/// The fallback window's base — the board's DRAM base (`E-029`).
#[cfg(not(feature = "qemu"))]
pub const FALLBACK_RAM_BASE: u32 = 0x6000_0000;
/// The fallback window's size — the board's System RAM, 190 MiB (`E-182`).
#[cfg(not(feature = "qemu"))]
pub const FALLBACK_RAM_SIZE: u32 = 0x0BE0_0000;

/// Why an ATAG block cannot be trusted.
///
/// Every one of these is a **fault**: a length that does not add up is not a
/// value to use, and the whole block is refused rather than half-trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtagFault {
    /// The first tag is not an ATAG tag: this is not an ATAG list.
    NotAnAtagList,
    /// A tag's size is below the header's own eight bytes.
    TagTooSmall,
    /// A tag runs past the end of the block.
    TagPastEnd,
    /// The block ends in the middle of a tag header.
    Truncated,
    /// An `ATAG_MEM` tag is too short to carry a base and a length.
    MalformedMemory,
}

impl AtagFault {
    /// The word the console line carries for this fault.
    pub fn label(&self) -> &'static str {
        match self {
            AtagFault::NotAnAtagList => "first-tag",
            AtagFault::TagTooSmall => "tag-size",
            AtagFault::TagPastEnd => "past-end",
            AtagFault::Truncated => "truncated",
            AtagFault::MalformedMemory => "mem-size",
        }
    }
}

/// Where the RAM window the kernel uses came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RamSource {
    /// The block's `ATAG_MEM` tag said so.
    Atag,
    /// The fallback: this build does not read the block at all.
    NotRead,
    /// The fallback: there is no ATAG list at the address.
    Absent,
    /// The fallback: the list is there, but it says nothing about memory.
    NoMemory,
    /// The fallback: the list is malformed and cannot be trusted.
    Malformed(AtagFault),
}

/// The `ATAG_MEM` tag: the memory the bootloader gives the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryTag {
    /// The physical base of the memory.
    pub start: u32,
    /// How many bytes, counting from `start`.
    pub length: u32,
}

/// The `ATAG_CORE` tag: the first tag of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreTag<'a> {
    /// The tag's flags.
    pub flags: u32,
    /// The name, up to its first NUL.
    pub name: &'a [u8],
}

/// A parsed ATAG list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtagList<'a> {
    memory: Option<MemoryTag>,
    cmdline: Option<&'a [u8]>,
    core: Option<CoreTag<'a>>,
    tag_count: u32,
}

impl<'a> AtagList<'a> {
    /// The list's memory tag, if it carried one.
    pub fn memory(&self) -> Option<MemoryTag> {
        self.memory
    }

    /// The command line, if the list carried one.
    pub fn cmdline(&self) -> Option<&'a [u8]> {
        self.cmdline
    }

    /// The core tag, if the list carried one.
    pub fn core(&self) -> Option<CoreTag<'a>> {
        self.core
    }

    /// How many tags the list held, the terminator excluded.
    pub fn tag_count(&self) -> u32 {
        self.tag_count
    }

    /// True when the list held nothing at all.
    pub fn is_empty(&self) -> bool {
        self.tag_count == 0
    }
}

/// What the kernel learned about the machine at the handover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BootInfo<'a> {
    /// The base of the RAM window the kernel will use.
    pub ram_base: u32,
    /// How many bytes of RAM, counting from `ram_base`.
    pub ram_size: u32,
    /// Where the window came from.
    pub source: RamSource,
    /// The address the block was read from, if it was read.
    pub atag_addr: Option<u32>,
    /// The command line the loader passed, if it passed one.
    pub cmdline: Option<&'a [u8]>,
}

impl BootInfo<'static> {
    /// The facts of a build that does not read the ATAG block at all.
    ///
    /// The window is the compiled-in fallback: the conservative RAM window
    /// this kernel was built for.
    pub fn not_read() -> Self {
        BootInfo {
            ram_base: FALLBACK_RAM_BASE,
            ram_size: FALLBACK_RAM_SIZE,
            source: RamSource::NotRead,
            atag_addr: None,
            cmdline: None,
        }
    }
}

impl<'a> BootInfo<'a> {
    /// The facts from the block that was read at `address`.
    ///
    /// This never fails: a block that cannot be trusted leaves the kernel
    /// with the fallback window and a [`RamSource`] that says why.
    pub fn from_block(address: u32, block: &'a [u8]) -> Self {
        let fallback = |source| BootInfo {
            ram_base: FALLBACK_RAM_BASE,
            ram_size: FALLBACK_RAM_SIZE,
            source,
            atag_addr: Some(address),
            cmdline: None,
        };

        let list = match parse_atags(block) {
            Ok(list) => list,
            // A block whose first tag is not an ATAG tag is not an ATAG list:
            // there is nothing there to read.
            Err(AtagFault::NotAnAtagList) => return fallback(RamSource::Absent),
            Err(fault) => return fallback(RamSource::Malformed(fault)),
        };

        match list.memory {
            Some(memory) => BootInfo {
                ram_base: memory.start,
                ram_size: memory.length,
                source: RamSource::Atag,
                atag_addr: Some(address),
                cmdline: list.cmdline,
            },
            // The list is there but says nothing about memory: an empty list
            // is no list at all.
            None if list.is_empty() => fallback(RamSource::Absent),
            None => BootInfo {
                ram_base: FALLBACK_RAM_BASE,
                ram_size: FALLBACK_RAM_SIZE,
                source: RamSource::NoMemory,
                atag_addr: Some(address),
                cmdline: list.cmdline,
            },
        }
    }
}

/// The address of the ATAG block the loader handed over in `r2`, if the
/// kernel may read there.
///
/// The loader's flash path puts the **parameter block's** `ATAG:` value into
/// `r2` and uses it verbatim (`E-227`) — the register, not a constant
/// compiled into this kernel, is where the truth is. But `r2` is a register:
/// it can hold anything, and reading an arbitrary address on bare metal is a
/// data abort. So the address is accepted only when it is **inside the RAM
/// the kernel may touch** and **aligned** the way a tag list must be.
///
/// # Arguments
///
/// * `r2` — the value the loader handed over.
/// * `ram_base`, `ram_end` — the RAM window the kernel may read in.
///
/// The kernel reads the **whole** `ATAG_BLOCK_MAX` window from this address
/// (`read_atag_block`), so an address is accepted only when every byte of
/// `[r2, r2 + ATAG_BLOCK_MAX)` lies inside the window: the first address
/// alone being plausible is not enough, and an address whose window would
/// wrap `u32` is refused rather than trusted.
pub fn handover_atag_address(r2: u32, ram_base: u32, ram_end: u32) -> Option<u32> {
    if r2 == 0 || !r2.is_multiple_of(TAG_ALIGNMENT as u32) {
        return None;
    }
    if r2 < ram_base {
        return None;
    }
    let window_end = r2.checked_add(ATAG_BLOCK_MAX as u32)?;
    if window_end > ram_end {
        return None;
    }
    Some(r2)
}

/// Parses an ATAG list.
///
/// `block` is the bytes read from the ATAG address — the whole window, not a
/// length the block states (it states none). The list ends at `ATAG_NONE`.
///
/// Every length is checked before it is used: a tag whose size is below the
/// header's eight bytes, or which runs past the end of the block, is a
/// **fault** — the whole block is refused, not half-trusted.
pub fn parse_atags(block: &[u8]) -> Result<AtagList<'_>, AtagFault> {
    let mut offset = 0usize;
    let mut memory: Option<MemoryTag> = None;
    let mut cmdline: Option<&[u8]> = None;
    let mut core: Option<CoreTag<'_>> = None;
    let mut tag_count = 0u32;

    loop {
        // A header that does not fit is a truncated tag.
        let Some(header) = block.get(offset..offset + TAG_HEADER_SIZE) else {
            return Err(AtagFault::Truncated);
        };
        // The header is `{ u32 size; u32 tag; }`: the size comes **first**
        // and counts 4-byte words, the whole tag including the header. That
        // is the loader's own layout (`E-224`), and it is the classic one.
        let size_words = read_u32(&header[0..4]) as usize;
        let tag = read_u32(&header[4..8]);

        // The first tag decides whether this is an ATAG list at all.
        if offset == 0 && tag != ATAG_NONE && (tag & !0xFFFF) != ATAG_FAMILY {
            return Err(AtagFault::NotAnAtagList);
        }
        if tag == ATAG_NONE {
            break;
        }
        // A size that cannot cover its own header is a fault, not a value.
        if size_words < TAG_HEADER_WORDS {
            return Err(AtagFault::TagTooSmall);
        }
        // The size counts words; the bytes are four times that. A size that
        // cannot be counted in bytes, or that runs past the block, is a fault.
        let Some(size) = size_words.checked_mul(TAG_ALIGNMENT) else {
            return Err(AtagFault::TagPastEnd);
        };
        let Some(end) = offset.checked_add(size) else {
            return Err(AtagFault::TagPastEnd);
        };
        if end > block.len() {
            return Err(AtagFault::TagPastEnd);
        }
        let body = &block[offset + TAG_HEADER_SIZE..end];

        match tag {
            ATAG_MEM => {
                // The body is `start` and `length`; a tag that cannot carry
                // both is not a memory tag.
                if size < ATAG_MEM_SIZE {
                    return Err(AtagFault::MalformedMemory);
                }
                if memory.is_none() {
                    memory = Some(MemoryTag {
                        start: read_u32(&body[0..4]),
                        length: read_u32(&body[4..8]),
                    });
                }
            }
            ATAG_CMDLINE => {
                // The command line is a NUL-terminated string inside the
                // tag. If the NUL is missing the string runs to the end of
                // the tag, which is what a C string would read.
                if cmdline.is_none() {
                    let end = body.iter().position(|b| *b == 0).unwrap_or(body.len());
                    cmdline = Some(&body[..end]);
                }
            }
            ATAG_CORE => {
                // `{ u32 flags; char name[16]; }` — the name is NUL-padded.
                // A tag too short to carry the flags simply carries none.
                let flags = if body.len() >= 4 {
                    read_u32(&body[0..4])
                } else {
                    0
                };
                let name = if body.len() > 4 {
                    let name = &body[4..];
                    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
                    &name[..end]
                } else {
                    &body[body.len()..]
                };
                core = Some(CoreTag { flags, name });
            }
            // A tag the kernel does not use: its length is still checked.
            _ => {}
        }
        tag_count += 1;

        // The next tag starts at the next four-byte boundary: a size that
        // counts the padding and a size that does not land on the same one.
        offset = (end + TAG_ALIGNMENT - 1) & !(TAG_ALIGNMENT - 1);
    }

    Ok(AtagList {
        memory,
        cmdline,
        core,
        tag_count,
    })
}

/// Reads a little-endian `u32` from four bytes.
fn read_u32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// Writes what the kernel learned at the handover, in the boot log's style.
///
/// The line names the RAM window the kernel took, where it came from, and —
/// when the block was read — the address it was read from and the command
/// line it carried.
pub fn write_boot_info(w: &mut impl Write, info: &BootInfo<'_>) -> core::fmt::Result {
    write!(
        w,
        "bootinfo: ram_base=0x{:08x} ram_size=0x{:08x} source={}",
        info.ram_base,
        info.ram_size,
        match info.source {
            RamSource::Atag => "atag",
            _ => "fallback",
        }
    )?;
    match info.source {
        RamSource::Atag => {}
        RamSource::NotRead => write!(w, " reason=not-read")?,
        RamSource::Absent => write!(w, " reason=absent")?,
        RamSource::NoMemory => write!(w, " reason=no-mem")?,
        RamSource::Malformed(fault) => write!(w, " reason=malformed:{}", fault.label())?,
    }
    if let Some(address) = info.atag_addr {
        write!(w, " atag_addr=0x{address:08x}")?;
    }
    if let Some(cmdline) = info.cmdline {
        match core::str::from_utf8(cmdline) {
            Ok(text) => write!(w, " cmdline={text}")?,
            Err(_) => write!(w, " cmdline=<{} bytes, not text>", cmdline.len())?,
        }
    }
    writeln!(w)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;
    use alloc::string::String;
    use alloc::vec::Vec;

    /// The body of an `ATAG_MEM` tag.
    fn memory_body(start: u32, length: u32) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&start.to_le_bytes());
        body.extend_from_slice(&length.to_le_bytes());
        body
    }

    /// The body of an `ATAG_CORE` tag: the flags and a NUL-padded name.
    fn core_body(flags: u32, name: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&flags.to_le_bytes());
        body.extend_from_slice(name);
        body.resize(body.len() + (16 - name.len().min(16)), 0);
        body
    }

    /// Appends a tag **the way the loader writes it**: the size first, in
    /// 4-byte words and counting the whole tag, the tag second (`E-224`).
    fn push_tag(out: &mut Vec<u8>, tag: u32, body: &[u8]) {
        let bytes = TAG_HEADER_SIZE + body.len();
        let words = bytes.div_ceil(TAG_ALIGNMENT);
        out.extend_from_slice(&(words as u32).to_le_bytes());
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(body);
        while !out.len().is_multiple_of(TAG_ALIGNMENT) {
            out.push(0);
        }
    }

    /// Appends the end of the list.
    ///
    /// The terminator is `[size = 0][tag = ATAG_NONE]` — the same field order
    /// as every other tag (`E-224`).
    fn push_none(out: &mut Vec<u8>) {
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&ATAG_NONE.to_le_bytes());
    }

    /// A list with all three tags the kernel reads.
    fn well_formed() -> Vec<u8> {
        let mut block = Vec::new();
        push_tag(&mut block, ATAG_CORE, &core_body(0, b"tb176fl"));
        push_tag(&mut block, ATAG_MEM, &memory_body(0x6000_0000, 0x0BE0_0000));
        push_tag(&mut block, ATAG_CMDLINE, b"console=ttyS1,115200n8n\0");
        push_none(&mut block);
        block
    }

    /// A well-formed list gives the kernel its memory and its command line.
    #[test]
    fn a_well_formed_atag_list_is_parsed() {
        let block = well_formed();
        let list = parse_atags(&block).expect("the list is well formed");

        let memory = list.memory().expect("the list carries a memory tag");
        assert_eq!(memory.start, 0x6000_0000);
        assert_eq!(memory.length, 0x0BE0_0000);

        assert_eq!(list.cmdline(), Some(&b"console=ttyS1,115200n8n"[..]));

        let core = list.core().expect("the list carries a core tag");
        assert_eq!(core.flags, 0);
        assert_eq!(core.name, b"tb176fl");

        assert_eq!(list.tag_count(), 3);
        assert!(!list.is_empty());
    }

    /// The memory tag is the only way the kernel learns its RAM size, and it
    /// is used when it is there.
    #[test]
    fn the_memory_tag_gives_the_kernel_its_ram() {
        let block = well_formed();
        let info = BootInfo::from_block(0x6000_0800, &block);
        assert_eq!(info.source, RamSource::Atag);
        assert_eq!(info.ram_base, 0x6000_0000);
        assert_eq!(info.ram_size, 0x0BE0_0000);
        assert_eq!(info.atag_addr, Some(0x6000_0800));
        assert_eq!(info.cmdline, Some(&b"console=ttyS1,115200n8n"[..]));
    }

    /// A tag that stops in the middle of its header is a fault.
    #[test]
    fn a_truncated_tag_is_a_fault() {
        let mut block = Vec::new();
        push_tag(&mut block, ATAG_MEM, &memory_body(0x6000_0000, 0x0BE0_0000));
        // The block stops inside the next tag's header.
        block.extend_from_slice(&[0x01, 0x00, 0x41]);

        assert_eq!(parse_atags(&block), Err(AtagFault::Truncated));

        // And the kernel falls back rather than trusting half a list.
        let info = BootInfo::from_block(0x6000_0800, &block);
        assert_eq!(info.source, RamSource::Malformed(AtagFault::Truncated));
        assert_eq!(info.ram_base, FALLBACK_RAM_BASE);
        assert_eq!(info.ram_size, FALLBACK_RAM_SIZE);
    }

    /// A size that cannot cover its own header, or that runs past the end of
    /// the block, is a fault — never a value to use.
    #[test]
    fn a_bogus_size_is_a_fault() {
        // A size below the header's two words.
        let mut block = Vec::new();
        block.extend_from_slice(&1u32.to_le_bytes());
        block.extend_from_slice(&ATAG_CORE.to_le_bytes());
        assert_eq!(parse_atags(&block), Err(AtagFault::TagTooSmall));

        // A size that runs past the end of the block.
        let mut block = Vec::new();
        block.extend_from_slice(&0x4000_0000u32.to_le_bytes());
        block.extend_from_slice(&ATAG_CORE.to_le_bytes());
        assert_eq!(parse_atags(&block), Err(AtagFault::TagPastEnd));

        // And the kernel falls back in both cases.
        for block in [
            {
                let mut b = Vec::new();
                b.extend_from_slice(&1u32.to_le_bytes());
                b.extend_from_slice(&ATAG_CORE.to_le_bytes());
                b
            },
            {
                let mut b = Vec::new();
                b.extend_from_slice(&0x4000_0000u32.to_le_bytes());
                b.extend_from_slice(&ATAG_CORE.to_le_bytes());
                b
            },
        ] {
            let info = BootInfo::from_block(0x6000_0800, &block);
            assert!(matches!(info.source, RamSource::Malformed(_)));
            assert_eq!(info.ram_base, FALLBACK_RAM_BASE);
        }
    }

    /// A memory tag too short to carry a base and a length is a fault.
    #[test]
    fn a_memory_tag_without_a_length_is_a_fault() {
        let mut block = Vec::new();
        // The header and `start`, but no `length`.
        block.extend_from_slice(&3u32.to_le_bytes());
        block.extend_from_slice(&ATAG_MEM.to_le_bytes());
        block.extend_from_slice(&0x6000_0000u32.to_le_bytes());
        push_none(&mut block);

        assert_eq!(parse_atags(&block), Err(AtagFault::MalformedMemory));
    }

    /// A block that is not an ATAG list is **absence**, not a crash: the
    /// kernel falls back to the window it was compiled for.
    #[test]
    fn a_block_that_is_not_an_atag_list_falls_back() {
        // Garbage: the first tag is not an ATAG tag.
        let block = [0xFFu8; 64];
        assert_eq!(parse_atags(&block), Err(AtagFault::NotAnAtagList));
        let info = BootInfo::from_block(0x6000_0800, &block);
        assert_eq!(info.source, RamSource::Absent);
        assert_eq!(info.ram_base, FALLBACK_RAM_BASE);
        assert_eq!(info.ram_size, FALLBACK_RAM_SIZE);
        assert_eq!(info.cmdline, None);
        assert_eq!(info.atag_addr, Some(0x6000_0800));

        // An empty block: the first tag is the terminator, so the list says
        // nothing at all.
        let block = [0u8; 64];
        assert!(
            parse_atags(&block)
                .expect("an empty list is a list")
                .is_empty()
        );
        let info = BootInfo::from_block(0x6000_0800, &block);
        assert_eq!(info.source, RamSource::Absent);
        assert_eq!(info.ram_base, FALLBACK_RAM_BASE);
    }

    /// A list that says nothing about memory still keeps its command line.
    #[test]
    fn a_list_without_a_memory_tag_falls_back_but_keeps_the_cmdline() {
        let mut block = Vec::new();
        push_tag(&mut block, ATAG_CMDLINE, b"console=ttyS1\0");
        push_none(&mut block);

        let info = BootInfo::from_block(0x6000_0800, &block);
        assert_eq!(info.source, RamSource::NoMemory);
        assert_eq!(info.ram_base, FALLBACK_RAM_BASE);
        assert_eq!(info.cmdline, Some(&b"console=ttyS1"[..]));
    }

    /// Tags are 4-byte aligned: a tag whose body is not a multiple of four
    /// is padded, and the **size counts the padding**.
    ///
    /// The loader's cursor advances by `size * 4` bytes (`E-224`), so a size
    /// that did not cover the padding would put the next tag in the wrong
    /// place — the size has to be the whole tag in words.
    #[test]
    fn tags_start_on_four_byte_boundaries() {
        // A command line of five characters: the tag is 8 + 6 = 14 bytes,
        // which rounds up to four words = 16 bytes.
        let mut block = Vec::new();
        push_tag(&mut block, ATAG_CMDLINE, b"abcde\0");
        push_tag(&mut block, ATAG_MEM, &memory_body(0x6000_0000, 0x0BE0_0000));
        push_none(&mut block);

        let list = parse_atags(&block).expect("the list is well formed");
        assert_eq!(list.cmdline(), Some(&b"abcde"[..]));
        let memory = list.memory().expect("the tag after the padding is there");
        assert_eq!(memory.start, 0x6000_0000);
        assert_eq!(memory.length, 0x0BE0_0000);
    }

    /// A command line without its NUL is read to the end of its tag — what a
    /// C string would read, bounded by the tag.
    #[test]
    fn a_command_line_without_its_nul_stops_at_the_tag() {
        let mut block = Vec::new();
        push_tag(&mut block, ATAG_CMDLINE, b"console=ttyS1");
        push_none(&mut block);

        let list = parse_atags(&block).expect("the list is well formed");
        assert_eq!(list.cmdline(), Some(&b"console=ttyS1"[..]));
    }

    /// A build that does not read the block says so, and uses the window it
    /// was compiled for.
    #[test]
    fn a_build_that_does_not_read_the_block_uses_the_fallback() {
        let info = BootInfo::not_read();
        assert_eq!(info.source, RamSource::NotRead);
        assert_eq!(info.ram_base, FALLBACK_RAM_BASE);
        assert_eq!(info.ram_size, FALLBACK_RAM_SIZE);
        assert_eq!(info.atag_addr, None);
        assert_eq!(info.cmdline, None);
    }

    /// The console line says what the kernel learned, in the boot log's
    /// style — and the host can assert its exact shape.
    #[test]
    fn the_boot_info_line_has_the_shape_the_boot_log_expects() {
        let block = well_formed();
        let info = BootInfo::from_block(0x6000_0800, &block);
        let mut out = String::new();
        write_boot_info(&mut out, &info).expect("the line writes");
        assert_eq!(
            out,
            "bootinfo: ram_base=0x60000000 ram_size=0x0be00000 source=atag \
             atag_addr=0x60000800 cmdline=console=ttyS1,115200n8n\n"
        );

        // The fallback says why it is the fallback.
        let info = BootInfo::not_read();
        let mut out = String::new();
        write_boot_info(&mut out, &info).expect("the line writes");
        assert_eq!(
            out,
            format!(
                "bootinfo: ram_base=0x{:08x} ram_size=0x{:08x} source=fallback reason=not-read\n",
                FALLBACK_RAM_BASE, FALLBACK_RAM_SIZE
            )
        );

        // And so does a malformed block.
        let mut block = Vec::new();
        block.extend_from_slice(&1u32.to_le_bytes());
        block.extend_from_slice(&ATAG_CORE.to_le_bytes());
        let info = BootInfo::from_block(0x6000_0800, &block);
        let mut out = String::new();
        write_boot_info(&mut out, &info).expect("the line writes");
        assert!(
            out.contains("source=fallback reason=malformed:tag-size"),
            "{out}"
        );
    }

    /// The address the loader hands over in `r2` is accepted only when it is
    /// a plausible RAM address: aligned, non-zero, inside the window the
    /// kernel may read. Anything else is refused, and the kernel falls back
    /// to the address it was compiled for.
    #[test]
    fn the_handover_address_is_only_taken_when_it_is_readable() {
        let ram_base = 0x6000_0000u32;
        let ram_end = 0x6BE0_0000u32;

        // The device's own value: the parameter block names 0x60000800.
        assert_eq!(
            handover_atag_address(0x6000_0800, ram_base, ram_end),
            Some(0x6000_0800)
        );

        // Zero, an unaligned address, and one outside the RAM: refused.
        assert_eq!(handover_atag_address(0, ram_base, ram_end), None);
        assert_eq!(handover_atag_address(0x6000_0802, ram_base, ram_end), None);
        assert_eq!(handover_atag_address(0x5FFF_FFFF, ram_base, ram_end), None);
        assert_eq!(handover_atag_address(0x6BE0_0000, ram_base, ram_end), None);
    }

    /// The read is a whole `ATAG_BLOCK_MAX` window (`read_atag_block`), so
    /// an address is accepted only when every byte of
    /// `[r2, r2 + ATAG_BLOCK_MAX)` lies inside the RAM window. The last
    /// fully-fitting address passes, the next aligned start does not, a
    /// window that cannot fit anywhere fails, and an address whose window
    /// would wrap `u32` fails instead of reading past the end.
    #[test]
    fn the_whole_read_window_must_fit_inside_ram() {
        let ram_base = 0x6000_0000u32;
        let ram_end = 0x6BE0_0000u32;
        let window = ATAG_BLOCK_MAX as u32;

        // The last address whose whole window still fits: accepted.
        let last_fit = ram_end - window;
        assert_eq!(
            handover_atag_address(last_fit, ram_base, ram_end),
            Some(last_fit)
        );

        // The next aligned start: its window runs past ram_end. Refused.
        assert_eq!(handover_atag_address(last_fit + 4, ram_base, ram_end), None);

        // A RAM window shorter than the block itself: nothing fits.
        assert_eq!(
            handover_atag_address(ram_base, ram_base, ram_base + 0x400),
            None
        );

        // An address whose window would wrap u32 is refused, not trusted.
        assert_eq!(handover_atag_address(0xFFFF_F800, 0, u32::MAX), None);
    }
}
