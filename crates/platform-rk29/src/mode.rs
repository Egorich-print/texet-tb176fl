//! The EBC refresh-mode enumeration and its dispatch evidence.
//!
//! Source: `ebc_register_update` (`0xC05A2130`) in the factory kernel — the
//! mode dispatcher. The full derivation lives in
//! `research/eink/EPD-ABI-AND-MODES.md` §4. What the binary shows:
//!
//! * the mode id is 0..=12 (`cmp r3, #0xc; bhi → error`);
//! * three bitmask tests select *which panel op* runs:
//!   `1<<m & 0x522` (modes 1, 5, 8, 10) and `1<<m & 0xCC` (modes 2, 3, 6, 7)
//!   invoke `op[0x10]`; `1<<m & 0x1A01` (modes 0, 9, 11, 12) invokes
//!   `op[0x14]`. The two op paths are **disjoint** — no mode runs both;
//! * a 13-entry jump table then supplies the per-mode argument tuple.
//!
//! The *semantic* names (which number means full / partial / A2 / …) are now
//! known — but not from this device: Rockchip's public `ebc-dev` header
//! (`drivers/gpu/drm/rockchip/ebc-dev/ebc_dev.h`) defines exactly the same
//! ioctl set this device exposes (`EBC_GET_BUFFER (0x7000)`,
//! `EBC_SEND_BUFFER (0x7001)`, `EBC_GET_BUFFER_INFO (0x7002)`,
//! `EBC_SET_FULL_MODE_NUM (0x7003)`) and a `panel_refresh_mode` enum whose
//! **first thirteen** entries are `EPD_AUTO = 0 … EPD_A2 = 12` — the same
//! count as this dispatcher accepts.
//!
//! The structural cross-check is strong: the vendor enum is
//! `AUTO, OVERLAY, FULL×5, PART×5, A2`, and this dispatcher indeed has five
//! distinct full modes (2..=6) and five distinct partial modes (7..=11).
//! The id→name assignment below is therefore **`CORROBORATED` by the vendor
//! ABI**, not read off this device — treat it as a strong prior, not as a
//! measurement. See `research/device/RK2906-SOFTWARE-RECON.md` §4.2 and
//! `research/EVIDENCE-INDEX.md` (`E-097`).

/// The bitmask selecting the first panel op (`op[0x10]`) — modes 1, 5, 8, 10.
pub const MASK_OP10_A: u32 = 0x522;

/// The bitmask selecting the alternative op path (`op[0x14]`) — modes
/// 0, 9, 11, 12. (`1 + 0x1A00`, computed by the dispatcher as
/// `mov r2,#1; add r2,r2,#0x1a00`.) Disjoint from [`MASK_OP10_A`]: no mode
/// runs both ops.
pub const MASK_OP14: u32 = 0x1A01;

/// The bitmask selecting the second `op[0x10]` flag word — modes 2, 3, 6, 7.
pub const MASK_OP10_B: u32 = 0xCC;

/// One of the 13 refresh-mode ids accepted by the factory dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModeId(u8);

impl ModeId {
    /// Constructs a mode id, or `None` outside the verified 0..=12 range.
    pub const fn new(id: u8) -> Option<Self> {
        match id {
            0..=12 => Some(ModeId(id)),
            _ => None,
        }
    }

    /// The raw id.
    pub const fn get(self) -> u8 {
        self.0
    }

    /// The `1 << id` bit used by the dispatcher's bitmask tests.
    pub const fn bit(self) -> u32 {
        1 << self.0
    }

    /// Whether `1<<m & 0x522` selects the first op path for this mode.
    pub const fn in_mask_op10_a(self) -> bool {
        self.bit() & MASK_OP10_A != 0
    }

    /// Whether `1<<m & 0x1A01` selects the alternative op path.
    pub const fn in_mask_op14(self) -> bool {
        self.bit() & MASK_OP14 != 0
    }

    /// Whether `1<<m & 0xCC` selects the second op flag word.
    pub const fn in_mask_op10_b(self) -> bool {
        self.bit() & MASK_OP10_B != 0
    }

    /// The argument tuple the jump-table path supplies for this mode's
    /// final op call: `(r1, r2, r3)` where **r3 is the mode id itself**
    /// (the explicit paths set `r3` to the id redundantly; the default path
    /// leaves the dispatch loop's mode id in place). `r1`/`r2` verbatim
    /// from the code blocks at `0xC05A2218..0xC05A2268`.
    pub const fn jump_table_args(self) -> (u32, u32, u32) {
        let r1 = match self.0 {
            0 => 5,
            2 | 12 => 6,
            5 => 1,
            6 => 4,
            10 => 3,
            _ => 2,
        };
        (r1, 0, self.0 as u32)
    }

    /// The flag word the dispatcher passes to the *first* op call before the
    /// jump-table call: modes 2/3/6/7 get `0x2000_0000`, everything else
    /// `0x1000_0000` (or the mode is not on that path at all).
    /// The factory's value for `REG 0x08` (the DSP control word) in this
    /// mode.
    ///
    /// The factory's `ebc_dsp_ctl_set` builds it as
    /// `0xC0000000 | 0x030000 | field_a | field_b | 0x08000000`, and the
    /// three mode groups produce the three words the driver actually
    /// writes:
    ///
    /// | modes | word |
    /// |---|---|
    /// | 0, 9, 11, 12 (the `op14` group) | `0xC8030000` |
    /// | 1, 5, 8, 10 (`op10_a`) | `0xD8030000` |
    /// | 2, 3, 6, 7 (`op10_b`) | `0xF8030000` |
    ///
    /// The previous revision of this model returned `0x10000000` for every
    /// mode outside `op10_b`, which cannot produce the first two words.
    /// Evidence: factory disassembly (file `0x19A194`–`0x19A19C`).
    pub const fn dsp_ctrl_word(self) -> u32 {
        let base = 0xC000_0000 | 0x0003_0000 | Self::OP10_ARG3;
        let extra = if self.in_mask_op10_a() {
            0x1000_0000
        } else if self.in_mask_op10_b() {
            0x3000_0000
        } else {
            0
        };
        base | extra
    }

    pub const fn op10_flag_word(self) -> u32 {
        if self.in_mask_op10_b() {
            0x2000_0000
        } else {
            0x1000_0000
        }
    }

    /// The fixed third argument of both `op[0x10]` paths.
    pub const OP10_ARG3: u32 = 0x0800_0000;

    /// The vendor name of this mode, from Rockchip's `panel_refresh_mode`
    /// enum (`ebc-dev/ebc_dev.h`). `CORROBORATED` by the vendor ABI — see the
    /// module docs — not read from this device.
    ///
    /// ⚠️ **Mode 10 (`EPD_PART_GLD16`) has no waveform on this board**: it
    /// reads the container's `Mode3` table, and this board's own container
    /// leaves that path **empty** — every band declares 0 phases (`E-209`).
    /// The mode is therefore *not* selectable here, whatever the vendor ABI
    /// says about it.
    pub const fn vendor_name(self) -> &'static str {
        match self.0 {
            0 => "EPD_AUTO",
            1 => "EPD_OVERLAY",
            2 => "EPD_FULL_GC16",
            3 => "EPD_FULL_GL16",
            4 => "EPD_FULL_GLR16",
            5 => "EPD_FULL_GLD16",
            6 => "EPD_FULL_GCC16",
            7 => "EPD_PART_GC16",
            8 => "EPD_PART_GL16",
            9 => "EPD_PART_GLR16",
            10 => "EPD_PART_GLD16",
            11 => "EPD_PART_GCC16",
            12 => "EPD_A2",
            _ => "EPD_UNKNOWN",
        }
    }

    /// The coarse family of this mode: auto, overlay, full, partial or A2.
    /// `CORROBORATED` by the vendor ABI — see [`ModeId::vendor_name`].
    pub const fn vendor_family(self) -> &'static str {
        match self.0 {
            0 => "auto",
            1 => "overlay",
            2..=6 => "full",
            7..=11 => "partial",
            12 => "a2",
            _ => "unknown",
        }
    }

    /// The semantic kind of this mode, independent of the waveform family the
    /// vendor encodes in the name.
    ///
    /// The vendor enum runs `EPD_AUTO`, `EPD_OVERLAY`, five `EPD_FULL_*`, five
    /// `EPD_PART_*`, `EPD_A2` — so the thirteen modes this driver accepts map
    /// onto exactly five kinds. The *newer* Rockchip enum continues past 12
    /// (`EPD_A2_FAST`, `EPD_DU`, `EPD_DU4`, …): **the DU / DU4 fast-monochrome
    /// modes do not exist on this driver**, which stops at 12.
    ///
    /// This is the bridge to the compositor's own vocabulary
    /// (`texet_eink_core::RefreshMode`: `Full` / `Partial` / `FastMono`), which
    /// stays hardware-independent; the mapping lives here, in the crate that
    /// knows the hardware.
    pub const fn kind(self) -> ModeKind {
        match self.0 {
            0 => ModeKind::Auto,
            1 => ModeKind::Overlay,
            2..=6 => ModeKind::Full,
            7..=11 => ModeKind::Partial,
            12 => ModeKind::FastMono,
            _ => ModeKind::Unknown,
        }
    }
}

/// The semantic kind of a hardware refresh mode.
///
/// `CORROBORATED` by the vendor's `panel_refresh_mode` enum — see
/// [`ModeId::kind`] for the provenance and the caveat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeKind {
    /// `EPD_AUTO` — the driver picks the waveform.
    Auto,
    /// `EPD_OVERLAY` — an overlay update, not modelled by the compositor.
    Overlay,
    /// One of the five `EPD_FULL_*` waveform families (GC16, GL16, GLR16,
    /// GD16, GCC16).
    Full,
    /// One of the five `EPD_PART_*` waveform families.
    Partial,
    /// `EPD_A2` — the fast monochrome update.
    FastMono,
    /// A mode id outside 0..=12, which this driver does not accept.
    Unknown,
}

impl ModeKind {
    /// The **one** vendor mode this device's compositor drives for this kind.
    ///
    /// The vendor offers five full and five partial waveform families; the
    /// compositor's three-mode vocabulary picks one representative of each
    /// kind. The pick is a **policy**, not a fact of the hardware, and this
    /// is where it lives — one place, so that the firmware's mode map and the
    /// host-side model cannot drift apart:
    ///
    /// | kind | mode | why |
    /// |---|---|---|
    /// | `Full` | **3** `EPD_FULL_GL16` | the `0xD1` row drives all sixteen grey levels (`E-280`); mode 2's own row is a **two-level** waveform and could not show grey at all |
    /// | `Partial` | **7** `EPD_PART_GC16` | the same `0xD1` row, driven over a region — what separates the two kinds is **how much of the panel is driven**, not the waveform |
    /// | `FastMono` | **12** `EPD_A2` | the two-level row (`0x111`) — the binary waveform is what A2 is for |
    ///
    /// `VERIFIED` for the dispatch (the mode → row mapping is the driver's
    /// own, replayed under Unicorn, `E-193`) and `CORROBORATED` for the pick
    /// (the table contents were measured, `E-280`).
    pub const fn representative(self) -> Option<ModeId> {
        match self {
            ModeKind::Full => ModeId::new(3),
            ModeKind::Partial => ModeId::new(7),
            ModeKind::FastMono => ModeId::new(12),
            _ => None,
        }
    }
}

impl core::fmt::Display for ModeId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "mode {}", self.0)
    }
}

impl TryFrom<u8> for ModeId {
    type Error = ();

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        ModeId::new(value).ok_or(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn mode_range_is_0_to_12() {
        for id in 0..=12u8 {
            assert!(ModeId::new(id).is_some());
        }
        for id in 13..=255u8 {
            assert!(ModeId::new(id).is_none());
        }
    }

    #[test]
    fn bitmask_groups_match_the_disassembly() {
        let bits = |f: fn(ModeId) -> bool| -> Vec<u8> {
            (0..=12).filter(|&m| f(ModeId::new(m).unwrap())).collect()
        };
        assert_eq!(bits(ModeId::in_mask_op10_a), vec![1, 5, 8, 10]);
        assert_eq!(bits(ModeId::in_mask_op14), vec![0, 9, 11, 12]);
        assert_eq!(bits(ModeId::in_mask_op10_b), vec![2, 3, 6, 7]);
        // The two op masks are disjoint — no mode runs both ops.
        for m in 0..=12u8 {
            let id = ModeId::new(m).unwrap();
            assert!(!(id.in_mask_op10_a() && id.in_mask_op14()));
        }
    }

    #[test]
    fn vendor_names_match_the_rockchip_ebc_dev_enum() {
        // Rockchip's `panel_refresh_mode` (ebc-dev/ebc_dev.h), first 13 entries.
        let vendor: [(u8, &str); 13] = [
            (0, "EPD_AUTO"),
            (1, "EPD_OVERLAY"),
            (2, "EPD_FULL_GC16"),
            (3, "EPD_FULL_GL16"),
            (4, "EPD_FULL_GLR16"),
            (5, "EPD_FULL_GLD16"),
            (6, "EPD_FULL_GCC16"),
            (7, "EPD_PART_GC16"),
            (8, "EPD_PART_GL16"),
            (9, "EPD_PART_GLR16"),
            (10, "EPD_PART_GLD16"),
            (11, "EPD_PART_GCC16"),
            (12, "EPD_A2"),
        ];
        for (id, name) in vendor {
            let m = ModeId::new(id).unwrap();
            assert_eq!(m.vendor_name(), name);
        }
        // The structural cross-check with this device's dispatcher: five full
        // modes (2..=6) and five partial modes (7..=11).
        let family = |id: u8| ModeId::new(id).unwrap().vendor_family();
        assert_eq!((2..=6).map(family).collect::<Vec<_>>(), vec!["full"; 5]);
        assert_eq!((7..=11).map(family).collect::<Vec<_>>(), vec!["partial"; 5]);
    }

    #[test]
    fn kinds_follow_the_vendor_enum_order() {
        assert_eq!(ModeId::new(0).unwrap().kind(), ModeKind::Auto);
        assert_eq!(ModeId::new(1).unwrap().kind(), ModeKind::Overlay);
        for id in 2..=6 {
            assert_eq!(ModeId::new(id).unwrap().kind(), ModeKind::Full, "id {id}");
        }
        for id in 7..=11 {
            assert_eq!(
                ModeId::new(id).unwrap().kind(),
                ModeKind::Partial,
                "id {id}"
            );
        }
        assert_eq!(ModeId::new(12).unwrap().kind(), ModeKind::FastMono);
        // The driver accepts 0..=12 only: DU / DU4 / A2_FAST (13..) do not exist
        // here, and the constructor refuses them.
        assert!(ModeId::new(13).is_none());
        assert!(ModeId::new(14).is_none());
        assert!(ModeId::new(15).is_none());
        assert!(ModeId::new(255).is_none());
    }

    #[test]
    fn jump_table_matches_the_disassembly() {
        // (r1, r2, r3) with r3 = the mode id; r1 verbatim from the
        // dispatcher's code blocks.
        let expected: [(u8, u32); 13] = [
            (0, 5),
            (1, 2),
            (2, 6),
            (3, 2),
            (4, 2),
            (5, 1),
            (6, 4),
            (7, 2),
            (8, 2),
            (9, 2),
            (10, 3),
            (11, 2),
            (12, 6),
        ];
        for (id, r1) in expected {
            assert_eq!(
                ModeId::new(id).unwrap().jump_table_args(),
                (r1, 0, id as u32)
            );
        }
    }
}
