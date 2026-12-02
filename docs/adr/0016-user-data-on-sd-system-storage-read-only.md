# ADR-0016: User data lives on SD; system storage is read-only

## Status

Proposed (2026-12-02). It waits for the owner's D-16 and for the physical SD
slot to be established.

*Update 2026-12-02:* the read-only half of decision 1 now exists —
`crates/fat32` mounts a FAT32 volume and reads its files, host-tested on a
synthetic image. Nothing has read a card: no SD host driver is connected, so
the decision still waits on the slot, and no write path exists or is planned
before one does.

## Context

The reader has no NAND driver in the kernel's storage path: the read-only
`NandReader` exists (`crates/platform-rk29/src/nand_read.rs`) but is not
connected, its ECC step is unknown, and the factory FTL is not ours. Writing
to NAND is forbidden by the mission rules. The current store is RAM
(`crates/ram-fs`), so positions and settings die with power.

The SoC has an `rk29_sdmmc` controller at `0x10214000`, and the factory's own
boot log mentions an MMC/SD host; whether this board has a physical microSD
slot is still `UNKNOWN` and is an evidence task, not an assumption.

## Decision

1. User data (books, `.texet/settings.conf`, library index, covers, reader
   state, later the dictionary) lives on a FAT32 SD card. FAT32 is the
   portable format; exFAT is a later extension if a card needs it.
2. The system image and its assets are read-only. The OS never writes the
   system partitions. NAND stays read-only until a verified FTL and ECC path
   exist.
3. If the slot is absent or unusable, the fallback is a USB mass-storage
   gadget to the companion, with a RAM library and export; that fallback is a
   product decision, not a silent substitution.
4. Every write is atomic (temporary file, flush, rename); journals are
   append-and-compact; a power cut may lose at most the unfinished record.

## Consequences

Positive: the bricking surface shrinks; the user can move a card between
machines; the NAND reverse-engineering is no longer on the critical path.

Cost: a card can be removed while mounted; FAT32 has no permissions and a
32 GB formatting limit; the system cannot update itself from the card without
a separate verified route; the storage service must handle hot-remove.

## Links

* `crates/platform-rk29/src/nand_read.rs`
* `crates/ram-fs/src/lib.rs`
* `crates/fat32/src/lib.rs`
* `docs/PRODUCT-ROADMAP.md` Phase 2; `docs/KNOWN-LIMITATIONS.md` §10.1
