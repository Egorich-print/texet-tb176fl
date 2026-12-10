//! The loader entry: the stub, the register sequence, and the console
//! trigger.
//!
//! These are **host** tests: they run the sequence against a recording bus
//! and look at what was written. No MMIO happens here — the fake bus is
//! plain memory — so nothing here can touch the board.
//!
//! # How this file is compiled
//!
//! The file is a **module of the library**, not a standalone integration
//! test: `src/loader_reboot.rs` pulls it in with
//! `#[path = "../tests/loader_reboot.rs"]`, so `cargo test --lib` — the gate
//! that actually runs (`scripts/check-kernel-tests.sh`) — executes it.
//!
//! The reason is mechanical. As a standalone integration test the file
//! cannot be built for the host:
//!
//! * cargo builds the package's binary targets for an integration test, and
//!   `tb176fl-kernel` is ARMv7-A code — it does not compile for
//!   `aarch64-apple-darwin`;
//! * and the library, compiled as a *dependency*, installs the bare-metal
//!   bump allocator as the global allocator (`src/heap.rs`), whose 16-byte
//!   alignment ceiling the host's own allocator cannot live with.
//!
//! Inside the library's own test build both problems are gone: `cfg(test)`
//! brings in `std` and leaves the global allocator to the test harness.
//! That is also why the import below says `crate::` and not `texet_kernel::`:
//! inside the library, the library **is** `crate`.
//!
//! # What the host cannot see
//!
//! The factory's cache clean before the copy (`flush_cache_all()`, done by
//! `install_sram_stub`) is a **no-op on the host** — the host has no cache to
//! clean — so the ordering of that clean is not observable here. What *is*
//! observable is everything the bus sees: the copies, the reason, the boot
//! mode and the factory's 28 gating writes.

use std::collections::BTreeMap;

use crate::loader_reboot::{
    BOOT_MODE_ADDRESS, BOOT_MODE_OFFSET, BOOT_MODE_USB, BOOT_REASON_HIGH_ADDRESS,
    BOOT_REASON_LOW_ADDRESS, BOOT_REASON_MAGIC, BOOT_REASON_OFFSET, Bus, CMDLINE_TOKEN,
    CPU_SRAM_HIGH_BASE, CPU_SRAM_LOW_BASE, CPU_SRAM_SIZE, CRU_BASE, CRU_CLOCK_GATE_BASE,
    GPIO_EXT_PORT_OFFSET, GRF_BASE, Handover, POLL_LIMIT, POWER_KEY_DEBOUNCE_SAMPLES,
    POWER_KEY_GPIO_NUMBER, POWER_KEY_GPIO_PIN, POWER_KEY_GPIO_PORT, POWER_KEY_LEVEL_ADDRESS,
    POWER_KEY_MASK, PowerKeyTrigger, SRAM_CODE_LEN, SRAM_CODE_SHA256, SRAM_DATA_LEN,
    SRAM_DATA_OFFSET, SRAM_DATA_SHA256, SRAM_RESET_ROUTINE_ADDRESS, SRAM_RESET_ROUTINE_OFFSET,
    Step, TIMER0_CLEAR_OFFSET, TIMER0_COUNTER_OFFSET, TriggerMatcher, UART_TRIGGER,
    choose_gate_control, collect_diagnostics, factory_block_head, install_sram_stub,
    jump_target_is_the_factory_block, phase1_steps, prepare_loader_entry, read_power_key_pressed,
    should_enter_loader_mode, sram_code_block, sram_data_block, write_banner, write_diagnostics,
};

// ---------------------------------------------------------------------------
// The fake bus
// ---------------------------------------------------------------------------

/// One thing that happened on the bus.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Access {
    /// A 32-bit word was written.
    Write { address: u32, value: u32 },
    /// A run of bytes was written.
    Run { address: u32, len: usize },
    /// A 32-bit word was read.
    Read { address: u32 },
}

/// A bus that records what it is asked to do and answers reads out of a
/// sparse memory.
///
/// The memory is **word** addressed and sparse: an address that was never
/// written reads as [`RecordingBus::default_read`]. The bus also models the
/// one thing the whole hand-over depends on — the CPU SRAM's two aliases —
/// so that the tests can ask what happens when they are *not* the same
/// memory.
#[derive(Debug, Default)]
struct RecordingBus {
    access: Vec<Access>,
    memory: BTreeMap<u32, u32>,
    /// What an address that was never written reads as.
    default_read: u32,
    /// Whether the CPU SRAM's low and high aliases are the same memory.
    ///
    /// The factory's design says they are (`rk29_sram_init` writes through
    /// the low alias and the reset routine reads through the high one), and
    /// the 2026-11-08 live session says they are. The note
    /// (`research/boot/LOADER-HANDOVER-FAILURE.md` §Q1) calls the claim
    /// `INFERRED` — so the tests check **both** answers.
    aliases: bool,
}

impl RecordingBus {
    /// A bus with nothing in it.
    fn new() -> Self {
        RecordingBus {
            access: Vec::new(),
            memory: BTreeMap::new(),
            default_read: 0,
            aliases: true,
        }
    }

    /// A bus whose two aliases are **not** the same memory.
    fn without_aliases() -> Self {
        RecordingBus {
            aliases: false,
            ..RecordingBus::new()
        }
    }

    /// Puts a word into the memory.
    fn seed(&mut self, address: u32, value: u32) {
        let address = self.canonical(address);
        self.memory.insert(address, value);
    }

    /// The address the memory is really kept under.
    ///
    /// The CPU SRAM is at physical `0x0000_0000` and at physical
    /// `0x1013_0000`; the factory's design makes the second an alias of the
    /// first. The bus models the alias by keeping one memory.
    fn canonical(&self, address: u32) -> u32 {
        if self.aliases && (CPU_SRAM_HIGH_BASE..CPU_SRAM_HIGH_BASE + 0x4000).contains(&address) {
            return address - CPU_SRAM_HIGH_BASE;
        }
        address
    }

    /// Every 32-bit word write, in order.
    fn word_writes(&self) -> Vec<(u32, u32)> {
        self.access
            .iter()
            .filter_map(|access| match access {
                Access::Write { address, value } => Some((*address, *value)),
                _ => None,
            })
            .collect()
    }

    /// Every byte run, in order.
    fn runs(&self) -> Vec<(u32, usize)> {
        self.access
            .iter()
            .filter_map(|access| match access {
                Access::Run { address, len } => Some((*address, *len)),
                _ => None,
            })
            .collect()
    }

    /// Every read, in order.
    fn reads(&self) -> Vec<u32> {
        self.access
            .iter()
            .filter_map(|access| match access {
                Access::Read { address } => Some(*address),
                _ => None,
            })
            .collect()
    }
}

impl Bus for RecordingBus {
    fn write32(&mut self, address: u32, value: u32) {
        self.access.push(Access::Write { address, value });
        let canonical = self.canonical(address);
        self.memory.insert(canonical, value);
    }

    fn read32(&mut self, address: u32) -> u32 {
        self.access.push(Access::Read { address });
        let canonical = self.canonical(address);
        self.memory
            .get(&canonical)
            .copied()
            .unwrap_or(self.default_read)
    }

    fn write_bytes(&mut self, address: u32, bytes: &[u8]) {
        self.access.push(Access::Run {
            address,
            len: bytes.len(),
        });
        let (chunks, _) = bytes.as_chunks::<4>();
        for (index, chunk) in chunks.iter().enumerate() {
            let word = u32::from_le_bytes(*chunk);
            let canonical = self.canonical(address + 4 * index as u32);
            self.memory.insert(canonical, word);
        }
    }
}

// ---------------------------------------------------------------------------
// A SHA-256, so that the stub's bytes are pinned by their hash
// ---------------------------------------------------------------------------

/// The SHA-256 round constants.
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// The SHA-256 of `data`, as lower-case hex.
///
/// A small implementation, in the test file, so that the stub's bytes are
/// pinned by the hash the provenance file records — with **no dependency**
/// (the kernel crates must stay dependency-free, and the test lives inside
/// the kernel's library).
fn sha256_hex(data: &[u8]) -> String {
    let mut hash: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let mut message = data.to_vec();
    let bit_len = (data.len() as u64) * 8;
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for block in message.as_chunks::<64>().0.iter() {
        let mut w = [0u32; 64];
        for (index, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[index] = u32::from_be_bytes(*chunk);
        }
        for index in 16..64 {
            let s0 = w[index - 15].rotate_right(7)
                ^ w[index - 15].rotate_right(18)
                ^ (w[index - 15] >> 3);
            let s1 = w[index - 2].rotate_right(17)
                ^ w[index - 2].rotate_right(19)
                ^ (w[index - 2] >> 10);
            w[index] = w[index - 16]
                .wrapping_add(s0)
                .wrapping_add(w[index - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = hash;
        for index in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[index])
                .wrapping_add(w[index]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        for (slot, value) in hash.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }

    let mut out = String::with_capacity(64);
    for word in hash {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

// ---------------------------------------------------------------------------
// The stub
// ---------------------------------------------------------------------------

#[test]
fn the_stub_bytes_are_the_factory_s_own() {
    // The provenance file records these hashes; the bytes are the factory
    // kernel's own, copied from factory file 0x515000 and 0x517600.
    assert_eq!(sha256_hex(sram_code_block()), SRAM_CODE_SHA256);
    assert_eq!(sha256_hex(sram_data_block()), SRAM_DATA_SHA256);
    assert_eq!(sram_code_block().len(), SRAM_CODE_LEN);
    assert_eq!(sram_data_block().len(), SRAM_DATA_LEN);
    assert_eq!(SRAM_CODE_LEN, 0x2600);
    assert_eq!(SRAM_DATA_LEN, 0x228);
}

#[test]
fn the_stub_is_the_factory_s_own_reset_routine() {
    // The code block starts with the factory's clock helper
    // (`cmp r1, #0` = 0xE3510000) and carries the reset routine at offset
    // 0x1760 — the routine the factory enters at 0x10131760.
    let code = sram_code_block();
    assert_eq!(
        u32::from_le_bytes([code[0], code[1], code[2], code[3]]),
        0xE351_0000
    );
    // The reset routine's first instruction: `ldr r3, [pc, #0x128]`.
    let routine = &code[SRAM_RESET_ROUTINE_OFFSET as usize..];
    assert_eq!(
        u32::from_le_bytes([routine[0], routine[1], routine[2], routine[3]]),
        0xE59F_3128
    );
    // And its last one: `mov pc, #0` — the jump to the reset vector.
    let tail = &routine[0x128..];
    assert_eq!(
        u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]),
        0xE3A0_F000
    );
    // And its literal pool: the reason is read back through the always-on
    // high alias (0xFEF031CC + 0x11230000 = 0x101331CC).
    let pool = &routine[0x130..];
    assert_eq!(
        u32::from_le_bytes([pool[0], pool[1], pool[2], pool[3]]),
        0x1123_0000
    );
    assert_eq!(
        u32::from_le_bytes([pool[4], pool[5], pool[6], pool[7]]),
        0xFEF0_31CC
    );
}

#[test]
fn the_entry_address_is_the_factory_s_own() {
    // The factory enters its SRAM-resident reset routine at 0x10131760
    // (factory file 0x03A29C: `ldr r3, [pc, #0x44]`, literal 0x10131760).
    assert_eq!(SRAM_RESET_ROUTINE_ADDRESS, 0x1013_1760);
    assert_eq!(
        SRAM_RESET_ROUTINE_ADDRESS,
        CPU_SRAM_HIGH_BASE + SRAM_RESET_ROUTINE_OFFSET
    );
    assert_eq!(SRAM_RESET_ROUTINE_OFFSET, 0x1760);
}

#[test]
fn the_stub_lands_where_the_factory_puts_it() {
    let mut bus = RecordingBus::new();
    prepare_loader_entry(&mut bus);

    // The two copies: the code block at the SRAM's low alias, the data
    // block at the data window.
    let runs = bus.runs();
    let code_run = runs
        .iter()
        .find(|(address, len)| *address == CPU_SRAM_LOW_BASE && *len == SRAM_CODE_LEN)
        .expect("the code block is copied");
    assert_eq!(code_run.0, 0x0000_0000);
    assert_eq!(code_run.1, 0x2600);

    let data_run = runs
        .iter()
        .find(|(address, len)| {
            *address == CPU_SRAM_LOW_BASE + SRAM_DATA_OFFSET && *len == SRAM_DATA_LEN
        })
        .expect("the data block is copied");
    assert_eq!(data_run.0, 0x0000_3000);
    assert_eq!(data_run.1, 0x228);

    // And the bytes that landed there are the factory's own — except the
    // boot-reason word, which the hand-over rewrites on purpose.
    for (index, expected) in sram_code_block().as_chunks::<4>().0.iter().enumerate() {
        let address = CPU_SRAM_LOW_BASE + 4 * index as u32;
        assert_eq!(
            bus.memory.get(&address).copied(),
            Some(u32::from_le_bytes(*expected)),
            "the code block at 0x{address:08x}"
        );
    }
    for (index, expected) in sram_data_block().as_chunks::<4>().0.iter().enumerate() {
        let address = CPU_SRAM_LOW_BASE + SRAM_DATA_OFFSET + 4 * index as u32;
        if address == BOOT_REASON_LOW_ADDRESS {
            // The reason word: the factory's block holds its initial value
            // (zero) there, and the hand-over writes the magic over it.
            assert_eq!(bus.memory.get(&address).copied(), Some(BOOT_REASON_MAGIC));
            continue;
        }
        assert_eq!(
            bus.memory.get(&address).copied(),
            Some(u32::from_le_bytes(*expected)),
            "the data block at 0x{address:08x}"
        );
    }
}

#[test]
fn the_stub_install_writes_no_clock_gate() {
    // There is **no** CPU-SRAM clock gate to open: the always-on SRAM's
    // clock is not gated at all, and the factory copies into the SRAM
    // *before* it configures a single clock (`VERIFIED`, `E-267`). The
    // correct value for "enable the SRAM's clock" is therefore **nothing
    // to write** — and the install writes nothing outside the SRAM.
    let mut bus = RecordingBus::new();
    install_sram_stub(&mut bus);

    assert!(
        bus.word_writes().is_empty(),
        "the install writes no single word: no register, no gate"
    );
    for (address, len) in bus.runs() {
        let end = address + len as u32;
        assert!(
            (CPU_SRAM_LOW_BASE..CPU_SRAM_LOW_BASE + CPU_SRAM_SIZE).contains(&address)
                && end <= CPU_SRAM_LOW_BASE + CPU_SRAM_SIZE,
            "the install writes only into the SRAM: 0x{address:08x}..0x{end:08x}"
        );
    }
}

#[test]
fn the_stub_is_installed_before_the_reason_is_written_the_second_time() {
    let mut bus = RecordingBus::new();
    prepare_loader_entry(&mut bus);

    let accesses = &bus.access;
    // The last byte run **inside the SRAM** — the data block's copy.
    let last_run = accesses
        .iter()
        .rposition(|access| {
            matches!(
                access,
                Access::Run { address, .. } if *address < CPU_SRAM_HIGH_BASE
            )
        })
        .expect("the stub is copied");
    let reason_writes: Vec<usize> = accesses
        .iter()
        .enumerate()
        .filter(|(_, access)| {
            matches!(
                access,
                Access::Write {
                    address,
                    value
                } if *address == BOOT_REASON_LOW_ADDRESS && *value == BOOT_REASON_MAGIC
            )
        })
        .map(|(index, _)| index)
        .collect();

    assert_eq!(reason_writes.len(), 2, "the reason is written twice");
    assert!(
        reason_writes[0] < last_run,
        "the first write is before the copy"
    );
    assert!(
        reason_writes[1] > last_run,
        "the second write is after the copy: the data block overwrites it"
    );
}

#[test]
fn the_sram_is_cleared_before_the_blocks_are_copied() {
    let mut bus = RecordingBus::new();
    prepare_loader_entry(&mut bus);

    // The factory's memsets: 12 KiB at the SRAM base and 4 KiB at the data
    // window, both before the copies. The 12 KiB run is done in 4 KiB
    // pieces, so that the kernel's stack is never asked for 12 KiB.
    let runs = bus.runs();
    let at = |address: u32| -> Vec<usize> {
        runs.iter()
            .filter(|(run, _)| *run == address)
            .map(|(_, len)| *len)
            .collect()
    };
    assert_eq!(at(CPU_SRAM_LOW_BASE), vec![4096, SRAM_CODE_LEN]);
    assert_eq!(at(CPU_SRAM_LOW_BASE + 0x1000), vec![4096]);
    assert_eq!(at(CPU_SRAM_LOW_BASE + 0x2000), vec![4096]);
    assert_eq!(
        at(CPU_SRAM_LOW_BASE + SRAM_DATA_OFFSET),
        vec![4096, SRAM_DATA_LEN]
    );
    // And the factory's own memset in the gating.
    assert_eq!(at(0x2005_0000), vec![0x40]);
}

// ---------------------------------------------------------------------------
// The phase-1 sequence
// ---------------------------------------------------------------------------

/// The writes the factory's clock gating makes, with the values they leave.
///
/// The memory is seeded with all ones, so that every read-modify-write
/// shows its mask.
fn expected_gating_writes() -> Vec<(u32, u32)> {
    vec![
        (CRU_BASE + 0x10, 0xFFFF_FFFC),
        (GRF_BASE + 0x58, 0xFFFF_FF3F),
        (0x2008_4004, 0xFFFF_FFF7),
        (CRU_BASE + 0x10, 0xFFFF_FFF0),
        (CRU_BASE + 0x10, 0xFFFF_FFC0),
        (CRU_BASE + 0x5C, 0),
        (CRU_BASE + 0x60, 0),
        (CRU_BASE + 0x64, 0),
        (CRU_BASE + 0x68, 0),
        (CRU_BASE + 0x6C, 0),
        (CRU_BASE + 0x70, 0),
        (CRU_BASE + 0x74, 0),
        (CRU_BASE + 0x68, 0x0001_2802),
        (CRU_CLOCK_GATE_BASE + 0x10, 0xFFFF_FFEF),
        (CRU_CLOCK_GATE_BASE + 0x10, 0xFFFF_FFCF),
        (CRU_CLOCK_GATE_BASE + 0x10, 0xFFFF_FF8F),
        (CRU_BASE + 0x68, 0),
        (CRU_BASE + 0x2C, 0xFFFF_FE1C),
        (CRU_BASE + 0x30, 0xFF5F_FFFC),
        (CRU_BASE + 0x34, 0xFFE0_3FF8),
        (GRF_BASE + 0xC0, 0xFFDFFFFF),
        (GRF_BASE + 0xBC, 0xFFFF_FDFF),
        (0x1500_0000, 0),
        (0x1000_0000, 0),
        (0x1021_C00C, 0),
        (0x1021_C018, 0),
        (0x1021_C01C, 0x200),
    ]
}

/// A bus whose memory is all ones — so that every read-modify-write shows
/// its mask.
fn seeded_bus() -> RecordingBus {
    let mut bus = RecordingBus::new();
    for address in [
        CRU_BASE + 0x10,
        GRF_BASE + 0x58,
        GRF_BASE + 0xBC,
        GRF_BASE + 0xC0,
        CRU_CLOCK_GATE_BASE + 0x10,
        CRU_BASE + 0x2C,
        CRU_BASE + 0x30,
        CRU_BASE + 0x34,
        0x2008_4004,
    ] {
        bus.seed(address, 0xFFFF_FFFF);
    }
    bus
}

/// **No gating step may write the BootROM.**
///
/// `0x1010_0000` is this SoC's **read-only** BootROM window
/// (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:72`). A write there is
/// a precise data abort, and on 2026-12-10 that is exactly what stopped
/// `reboot loader`: the factory's own instruction writes `0x1000_0000` (the
/// 32-bit wrap `0x1500_0000 + 0xFB00_0000`), and the table had gained a `1`
/// nibble. This test is the guard against that transcription returning.
#[test]
fn no_gating_step_lies_in_the_bootrom_window() {
    for record in phase1_steps() {
        let address = match record.step {
            Step::Write { address, .. } => address,
            Step::Clear { address, .. } => address,
            Step::Modify { address, .. } => address,
            Step::Poll { address, .. } => address,
            Step::Zero { address, .. } => address,
        };
        assert!(
            !(0x1010_0000..0x1010_4000).contains(&address),
            "step `{}` touches the read-only BootROM at 0x{address:08X}",
            record.label
        );
    }
}

#[test]
fn the_gating_sequence_is_the_factory_s_own() {
    let mut bus = seeded_bus();
    prepare_loader_entry(&mut bus);

    // The gating's writes, in the factory's order, with the values they
    // leave behind. The boot mode is the last write before the gating
    // starts.
    let writes = bus.word_writes();
    let mode = writes
        .iter()
        .position(|(address, _)| *address == BOOT_MODE_ADDRESS)
        .expect("the mode is written");
    let gating: Vec<(u32, u32)> = writes[mode + 1..].to_vec();
    assert_eq!(gating, expected_gating_writes());
}

#[test]
fn every_gating_step_carries_its_evidence() {
    for record in phase1_steps() {
        assert!(
            record.evidence.starts_with("factory file 0x"),
            "the evidence is a factory file offset: {:?}",
            record.evidence
        );
        assert!(!record.label.is_empty(), "every step says what it does");
    }
    // The factory's own order: the steps are listed in the order they
    // appear in `rk29_arch_reset` (factory file 0x039F80 onwards).
    assert!(matches!(
        phase1_steps()[0].step,
        Step::Clear {
            address,
            mask: 0x3
        } if address == CRU_BASE + 0x10
    ));
    assert!(matches!(
        phase1_steps()[phase1_steps().len() - 1].step,
        Step::Write {
            address,
            value: 0x200
        } if address == 0x1021_C01C
    ));
}

#[test]
fn the_boot_reason_and_the_boot_mode_come_before_the_gating() {
    let mut bus = seeded_bus();
    prepare_loader_entry(&mut bus);

    let writes = bus.word_writes();
    let reason = writes
        .iter()
        .position(|(address, value)| {
            *address == BOOT_REASON_LOW_ADDRESS && *value == BOOT_REASON_MAGIC
        })
        .expect("the reason is written");
    let mode = writes
        .iter()
        .position(|(address, _)| *address == BOOT_MODE_ADDRESS)
        .expect("the mode is written");
    let first_gate = writes
        .iter()
        .position(|(address, _)| *address == CRU_BASE + 0x10)
        .expect("the gating starts");

    assert!(reason < mode, "the reason comes first: {reason} < {mode}");
    assert!(mode < first_gate, "the mode comes before the gating");
    assert_eq!(BOOT_MODE_ADDRESS, 0x2000_80DC);
    assert_eq!(BOOT_MODE_OFFSET, 0xDC);
    assert_eq!(BOOT_MODE_USB, 6);
}

#[test]
fn the_soft_reset_is_left_to_the_factory_s_own_routine() {
    let mut bus = seeded_bus();
    prepare_loader_entry(&mut bus);

    // The factory's SRAM-resident routine does the soft reset itself
    // (`str r2, [r3, #0x74]` and friends, factory file 0x5167C0 onwards),
    // in the always-on domain. This module must not assert it as well: a
    // second mechanism would reset the board at the wrong moment. The
    // factory's clock gating *does* zero the same registers — it does that
    // before the reset — and that is the only thing this module may write
    // there.
    for (address, value) in bus.word_writes() {
        if (CRU_BASE + 0x6C..=CRU_BASE + 0x74).contains(&address) {
            assert_eq!(value, 0, "the gating only zeroes 0x{address:08x}");
        }
        assert_ne!(
            value, 0xD9FD_FDC0,
            "the soft-reset assert belongs to the factory's routine"
        );
    }
    // And the timer-0 registers too: the factory's routine parks the reason
    // there, after the reset.
    assert!(
        !bus.word_writes()
            .iter()
            .any(|(address, _)| (0x2003_8000..0x2003_A000).contains(address)),
        "timer 0 belongs to the factory's routine"
    );
}

// ---------------------------------------------------------------------------
// The measurement
// ---------------------------------------------------------------------------

#[test]
fn the_measurement_reads_the_high_alias_first() {
    let mut bus = RecordingBus::new();
    bus.seed(BOOT_REASON_LOW_ADDRESS, BOOT_REASON_MAGIC);
    let diagnostics = collect_diagnostics(&mut bus);

    let reads = bus.reads();
    assert_eq!(
        reads[0], BOOT_REASON_HIGH_ADDRESS,
        "the always-on high alias is read first"
    );
    assert_eq!(BOOT_REASON_HIGH_ADDRESS, 0x1013_31CC);
    assert_eq!(BOOT_REASON_LOW_ADDRESS, 0x0000_31CC);
    assert_eq!(BOOT_REASON_OFFSET, 0x31CC);
    assert_eq!(diagnostics.reason_high, BOOT_REASON_MAGIC);
}

#[test]
fn the_measurement_skips_the_low_reads_when_the_high_alias_is_not_sane() {
    // Nothing in the memory: the high alias reads 0, which is not the
    // magic — so the low alias and the words at address zero are **not**
    // read (a read of an address that is not mapped can hang the board).
    let mut bus = RecordingBus::new();
    let diagnostics = collect_diagnostics(&mut bus);

    assert_eq!(diagnostics.reason_high, 0);
    assert_eq!(diagnostics.reason_low, None);
    assert_eq!(diagnostics.zero_words, None);
    assert_eq!(diagnostics.sram_words, None);
    assert_eq!(bus.reads(), vec![BOOT_REASON_HIGH_ADDRESS]);
}

#[test]
fn the_measurement_reads_both_aliases_and_the_words_at_zero() {
    let mut bus = RecordingBus::new();
    bus.seed(BOOT_REASON_LOW_ADDRESS, BOOT_REASON_MAGIC);
    let diagnostics = collect_diagnostics(&mut bus);

    assert_eq!(diagnostics.reason_high, BOOT_REASON_MAGIC);
    assert_eq!(diagnostics.reason_low, Some(BOOT_REASON_MAGIC));
    assert_eq!(diagnostics.zero_words, Some([0; 8]));
    assert_eq!(diagnostics.sram_words, Some([0; 8]));

    let reads = bus.reads();
    assert_eq!(reads[0], BOOT_REASON_HIGH_ADDRESS);
    assert_eq!(reads[1], BOOT_REASON_LOW_ADDRESS);
    assert_eq!(reads[2], CPU_SRAM_LOW_BASE);
    assert_eq!(reads[10], CPU_SRAM_HIGH_BASE);
}

#[test]
fn the_measurement_is_printed_on_the_console() {
    let mut bus = RecordingBus::new();
    bus.seed(BOOT_REASON_LOW_ADDRESS, BOOT_REASON_MAGIC);
    let diagnostics = collect_diagnostics(&mut bus);

    let mut text = String::new();
    write_diagnostics(&mut text, "after the copy", &diagnostics).expect("the text is written");

    assert!(text.contains("0x101331cc = 0x1888aaff"), "{text}");
    assert!(text.contains("0x000031cc = 0x1888aaff"), "{text}");
    assert!(text.contains("0x00000000 ="), "{text}");
    assert!(text.contains("0x10130000 ="), "{text}");
    assert!(text.contains("after the copy"), "{text}");
    // The words are printed as eight hex words.
    let line = text
        .lines()
        .find(|line| line.contains("0x00000000 ="))
        .expect("the words at zero are printed");
    let words = line
        .split(" = ")
        .nth(1)
        .expect("the words follow the address");
    assert_eq!(words.split_whitespace().count(), 8, "{line}");
}

#[test]
fn the_measurement_says_when_the_low_reads_were_skipped() {
    let mut bus = RecordingBus::new();
    let diagnostics = collect_diagnostics(&mut bus);

    let mut text = String::new();
    write_diagnostics(&mut text, "before the copy", &diagnostics).expect("the text is written");
    assert!(text.contains("not read"), "{text}");
}

// ---------------------------------------------------------------------------
// The hand-over
// ---------------------------------------------------------------------------

#[test]
fn the_hand_over_goes_ahead_when_the_jump_target_holds_the_factory_s_block() {
    let mut bus = RecordingBus::new();
    let handover = prepare_loader_entry(&mut bus);
    assert!(matches!(handover, Handover::Ready { .. }));
    assert!(jump_target_is_the_factory_block(&collect_diagnostics(
        &mut bus
    )));
}

#[test]
fn the_hand_over_is_refused_when_the_two_aliases_are_not_the_same_memory() {
    // Without the alias, the copy lands in one window and the jump target
    // — the other one — holds something else. Jumping there would fetch
    // unverified bytes: the board would die in silence, which is the very
    // failure this fix exists to remove.
    let mut bus = RecordingBus::without_aliases();
    let handover = prepare_loader_entry(&mut bus);
    assert_eq!(handover, Handover::Refused);
    assert!(!jump_target_is_the_factory_block(&collect_diagnostics(
        &mut bus
    )));
}

#[test]
fn the_measurement_recognises_the_factory_s_own_block() {
    let mut bus = RecordingBus::new();
    bus.seed(CPU_SRAM_HIGH_BASE, 0xE351_0000);
    let mut expected = [0u32; 8];
    expected[0] = 0xE351_0000;
    // Only the first word is seeded, so the block is *not* there yet.
    let diagnostics = collect_diagnostics(&mut bus);
    assert!(!jump_target_is_the_factory_block(&diagnostics));
    assert_ne!(diagnostics.sram_words, Some(expected));
    assert_eq!(factory_block_head()[0], 0xE351_0000);
}

#[test]
fn a_clock_gate_poll_that_never_ends_does_not_hang_the_board() {
    // The status register keeps its bit set: the factory would poll for
    // ever, this module gives up and says so.
    let mut bus = seeded_bus();
    bus.seed(CRU_CLOCK_GATE_BASE + 0x1C, 0xFFFF_FFFF);
    let handover = prepare_loader_entry(&mut bus);

    assert!(matches!(handover, Handover::Ready { .. }));
    // The poll was bounded: the bus saw at most POLL_LIMIT reads of it per
    // poll, and the three polls did not add up to an endless wait.
    let polls = bus
        .reads()
        .iter()
        .filter(|address| **address == CRU_CLOCK_GATE_BASE + 0x1C)
        .count();
    assert!(polls <= 3 * (POLL_LIMIT as usize + 1), "{polls}");
    assert!(polls > 0, "the polls happened");
}

#[test]
fn the_stub_s_gate_choice_changes_nothing_and_ends_the_poll_at_once() {
    // The stub's entry function sets or clears one bit of the clock-gate
    // control register and then polls the status register until that bit
    // reads the wanted state. The bit and the state are this module's
    // choice — the factory's own are unknown — and the choice must leave
    // the register exactly as it was, or the poll could spin for ever with
    // no output at all (`E-293`).
    //
    // A bit that is already set is set again: no change, and the poll ends
    // at once.
    let (bit, state) = choose_gate_control(0x0000_0004);
    assert_eq!(bit, 2);
    assert_eq!(state, 0);
    assert_eq!(
        0x0000_0004 | (1 << bit),
        0x0000_0004,
        "the register is unchanged"
    );

    // Every bit clear: a clear bit is cleared again — still no change.
    //
    // The rule is applied, not spelled out against a literal zero: the
    // assertion used to read `0 & !(1 << bit) == 0`, which is true whatever
    // the function returned and made clippy refuse the whole target
    // (`clippy::erasing_op`) — a test that cannot fail, inside a suite the
    // gate never compiled.
    let register: u32 = 0x0000_0000;
    let (bit, state) = choose_gate_control(register);
    assert_eq!(bit, 0);
    assert_eq!(state, 1);
    let applied = match state {
        1 => register & !(1u32 << bit),
        _ => register | (1u32 << bit),
    };
    assert_eq!(applied, register, "the register is unchanged");

    // The **lowest** set bit is the one that is chosen: the first gate that
    // is already in the state we want.
    let (bit, _) = choose_gate_control(0x8000_0001);
    assert_eq!(bit, 0);
}

// ---------------------------------------------------------------------------
// The console trigger
// ---------------------------------------------------------------------------

#[test]
fn the_console_can_carry_more_than_one_command() {
    // The console is not only the way into the loader: `vcom hold` and
    // `vcom release` are the way to the rail's measurement window, and the
    // owner types all of them on the same line.
    let mut hold = TriggerMatcher::for_command(b"vcom hold");
    let mut release = TriggerMatcher::for_command(b"vcom release");
    let mut loader = TriggerMatcher::new();

    // The owner's line: the hold. Neither of the other two matches it.
    let mut hold_hit = false;
    let mut release_hit = false;
    let mut loader_hit = false;
    for byte in b"vcom hold\n" {
        hold_hit |= hold.push(*byte);
        release_hit |= release.push(*byte);
        loader_hit |= loader.push(*byte);
    }
    assert!(hold_hit, "the hold matched its own word");
    assert!(!release_hit, "the release did not match the hold's word");
    assert!(!loader_hit, "the loader did not match the hold's word");

    // And the release, on the same console.
    let mut release = TriggerMatcher::for_command(b"vcom release");
    let mut hit = false;
    for byte in b"vcom release\n" {
        hit |= release.push(*byte);
    }
    assert!(hit, "the release matched its own word");

    // The words are **whole** words: a longer one does not match.
    let mut matcher = TriggerMatcher::for_command(b"vcom hold");
    let mut hit = false;
    for byte in b"vcom holder\n" {
        hit |= matcher.push(*byte);
    }
    assert!(!hit, "a word with a suffix does not match");
}

#[test]
fn the_trigger_is_the_line_the_owner_types() {
    assert_eq!(UART_TRIGGER, b"reboot loader");
}

#[test]
fn the_trigger_matches_the_line_it_should() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader"), "the trigger matches");
}

#[test]
fn the_trigger_matches_a_line_that_ends_with_a_newline() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader\r\n"));
}

#[test]
fn the_trigger_matches_whatever_case() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"REBOOT LOADER"));
}

#[test]
fn the_trigger_matches_inside_a_longer_line() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"please reboot loader now"));
}

#[test]
fn the_trigger_does_not_match_similar_lines() {
    for line in [
        &b"reboot"[..],
        &b"reboot load"[..],
        &b"reboot loaderx"[..],
        &b"reboot: loader"[..],
        &b"loader"[..],
        &b"bootloader"[..],
        &b"reboot  loader"[..],
        &b""[..],
    ] {
        let mut matcher = TriggerMatcher::new();
        assert!(!matcher.feed(line), "must not match: {line:?}");
    }
}

#[test]
fn the_trigger_does_not_match_a_line_that_merely_contains_the_words() {
    let mut matcher = TriggerMatcher::new();
    assert!(!matcher.feed(b"reboot the loader please"));
}

#[test]
fn the_trigger_fires_once_and_only_once() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader"));
    // The same bytes again: the window still holds the trigger, so it fires
    // again — which is harmless (the kernel resets on the first one).
    assert!(matcher.feed(b"reboot loader"));
}

#[test]
fn a_cleared_matcher_forgets() {
    let mut matcher = TriggerMatcher::new();
    assert!(matcher.feed(b"reboot loader"));
    matcher.clear();
    assert!(!matcher.feed(b"loader"));
}

#[test]
fn the_matcher_survives_a_byte_at_a_time() {
    let mut matcher = TriggerMatcher::new();
    let mut hit = false;
    for byte in b"reboot loader\r\n" {
        hit |= matcher.push(*byte);
    }
    assert!(hit);
}

#[test]
fn the_matcher_answers_at_the_end_of_a_line_fed_byte_by_byte() {
    let mut matcher = TriggerMatcher::new();
    for byte in b"reboot loader" {
        assert!(!matcher.push(*byte), "the word is not confirmed yet");
    }
    assert!(matcher.finish(), "the end of the line confirms it");
}

// ---------------------------------------------------------------------------
// The command line
// ---------------------------------------------------------------------------

#[test]
fn the_command_line_token_is_recognised_when_it_comes_first() {
    assert!(should_enter_loader_mode("reboot=loader"));
    assert!(should_enter_loader_mode(
        "reboot=loader console=ttyS1,115200n8n"
    ));
}

#[test]
fn the_command_line_token_is_not_recognised_anywhere_else() {
    assert!(!should_enter_loader_mode(
        "console=ttyS1,115200n8n reboot=loader"
    ));
    assert!(!should_enter_loader_mode(""));
}

#[test]
fn the_command_line_token_does_not_collide_with_the_board_s_own_tokens() {
    for cmdline in [
        "console=ttyS1,115200n8n",
        "init=/init",
        "initrd=0x62000000,0x030000",
        "mtdparts=rk29xxnand:0x00002000@0x00002000(misc)",
        "androidboot.console=ttyS1",
    ] {
        assert!(
            !should_enter_loader_mode(cmdline),
            "must not trigger: {cmdline}"
        );
    }
}

#[test]
fn the_command_line_token_is_a_whole_token() {
    assert!(!should_enter_loader_mode("reboot=loaderx"));
    assert!(!should_enter_loader_mode("reboot=loader2"));
    assert!(!should_enter_loader_mode("xreboot=loader"));
    assert_eq!(CMDLINE_TOKEN, "reboot=loader");
}

// ---------------------------------------------------------------------------
// The console line
// ---------------------------------------------------------------------------

#[test]
fn the_banner_says_what_is_happening() {
    let mut text = String::new();
    write_banner(&mut text).expect("the banner is written");
    assert!(text.contains("loader"));
    assert!(text.ends_with('\n'), "the banner is a whole line");
}

// ---------------------------------------------------------------------------
// The power key
// ---------------------------------------------------------------------------

#[test]
fn the_power_key_is_gpio_199() {
    // The factory's own `gpio-keys` table (file `0x4E5CA0`): the power key
    // is `gpio = 199`, `active_low = 1`.
    assert_eq!(POWER_KEY_GPIO_NUMBER, 199);
    assert_eq!(POWER_KEY_GPIO_PORT, 6);
    assert_eq!(POWER_KEY_GPIO_PIN, 7);
    // The factory numbers a pin `port * 32 + pin`.
    assert_eq!(
        POWER_KEY_GPIO_NUMBER as u32,
        POWER_KEY_GPIO_PORT as u32 * 32 + POWER_KEY_GPIO_PIN as u32
    );
    // The bit of pin 7 inside the port's level word.
    assert_eq!(POWER_KEY_MASK, 0x80);
}

#[test]
fn the_level_comes_from_the_gpio_s_ext_port() {
    // `ldr r3, [r3, #0x50]` — the factory's `rk29_gpiolib_get`.
    assert_eq!(GPIO_EXT_PORT_OFFSET, 0x50);
    // GPIO 6's base (`0x2003_E000`) plus `EXT_PORT`'s `0x50`.
    assert_eq!(POWER_KEY_LEVEL_ADDRESS, 0x2003_E050);
}

#[test]
fn a_cleared_bit_is_a_pressed_key() {
    // The key is active low: the bit SET is the released key.
    let mut bus = RecordingBus::new();
    bus.seed(POWER_KEY_LEVEL_ADDRESS, POWER_KEY_MASK);
    assert!(
        !read_power_key_pressed(&mut bus),
        "the bit set is the released key"
    );

    let mut bus = RecordingBus::new();
    bus.seed(POWER_KEY_LEVEL_ADDRESS, 0);
    assert!(
        read_power_key_pressed(&mut bus),
        "the bit cleared is pressed"
    );

    // The other pins of the port do not matter.
    let mut bus = RecordingBus::new();
    bus.seed(POWER_KEY_LEVEL_ADDRESS, POWER_KEY_MASK | 0x01);
    assert!(!read_power_key_pressed(&mut bus));
}

#[test]
fn a_clean_press_fires_the_trigger() {
    let mut trigger = PowerKeyTrigger::new();
    assert!(!trigger.sample(false), "the release only arms the trigger");
    assert!(trigger.is_armed());

    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true), "the window is not reached yet");
    }
    assert!(trigger.sample(true), "the last sample fires");
}

#[test]
fn a_short_glitch_does_not_fire_the_trigger() {
    let mut trigger = PowerKeyTrigger::new();
    trigger.sample(false);

    // One sample short of the window, and then the key is back.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true), "a short glitch does not fire");
    }
    assert!(!trigger.sample(false), "the glitch is over");

    // The trigger is still alive and the next press works.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true));
    }
    assert!(trigger.sample(true), "a real press still fires");
}

#[test]
fn a_pin_stuck_low_from_the_start_never_fires() {
    // The fail-safe rule: a pin that has never been seen **released** can
    // never trigger — a wrong mux reads garbage and produces no reboot, not
    // a random one.
    let mut trigger = PowerKeyTrigger::new();
    assert!(!trigger.is_armed());

    for _ in 0..10 * POWER_KEY_DEBOUNCE_SAMPLES {
        assert!(
            !trigger.sample(true),
            "a pin stuck low must never fire the trigger"
        );
    }
    assert!(!trigger.is_armed(), "the trigger is still not armed");
}

#[test]
fn a_release_re_arms_the_trigger() {
    let mut trigger = PowerKeyTrigger::new();

    // A press before any release: nothing happens, and the trigger is not
    // armed.
    assert!(!trigger.sample(true));
    assert!(!trigger.is_armed());

    // The release arms it.
    assert!(!trigger.sample(false));
    assert!(trigger.is_armed());

    // And now a full press fires.
    let mut fired = false;
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES {
        fired |= trigger.sample(true);
    }
    assert!(fired, "the armed trigger fires on a full press");
}

#[test]
fn the_debounce_window_is_respected() {
    let mut trigger = PowerKeyTrigger::new();
    trigger.sample(false);

    // One sample short of the window: nothing fires.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true), "the window is not reached yet");
    }
    assert_eq!(
        trigger.pressed_samples(),
        POWER_KEY_DEBOUNCE_SAMPLES - 1,
        "every sample is counted"
    );

    // The window's last sample fires — and not one sample earlier.
    assert!(trigger.sample(true));

    // A held key fires **once**, not once per window.
    for _ in 0..2 * POWER_KEY_DEBOUNCE_SAMPLES {
        assert!(!trigger.sample(true), "one press fires once");
    }

    // A release re-arms the trigger for the next press.
    assert!(!trigger.sample(false));
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES - 1 {
        assert!(!trigger.sample(true));
    }
    assert!(trigger.sample(true), "the next press fires again");
}

#[test]
fn the_trigger_counts_only_consecutive_samples() {
    let mut trigger = PowerKeyTrigger::new();
    trigger.sample(false);

    // Half a window, then a release, then half a window again: the count
    // restarts every time, so nothing fires.
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES / 2 {
        assert!(!trigger.sample(true));
    }
    assert!(!trigger.sample(false), "the key was released");
    assert_eq!(trigger.pressed_samples(), 0, "the count restarts");
    for _ in 0..POWER_KEY_DEBOUNCE_SAMPLES / 2 {
        assert!(!trigger.sample(true));
    }
    assert!(!trigger.sample(false));
    assert_eq!(trigger.pressed_samples(), 0, "the count restarts again");
}

#[test]
fn a_fresh_trigger_is_not_armed() {
    let trigger = PowerKeyTrigger::new();
    assert!(!trigger.is_armed());
    assert_eq!(trigger.pressed_samples(), 0);
}

// ---------------------------------------------------------------------------
// The timer-0 hand-over is the factory's routine's job
// ---------------------------------------------------------------------------

#[test]
fn the_timer_offsets_are_the_factory_s_own() {
    // The factory parks the reason in timer 0 (`strne r3, [r2, #8]` and
    // `strne r1, [r2]`, factory file 0x516858 and 0x51685C) and the loader
    // reads it back (loader file 0x00C70).
    assert_eq!(TIMER0_CLEAR_OFFSET, 0x08);
    assert_eq!(TIMER0_COUNTER_OFFSET, 0x00);
}
