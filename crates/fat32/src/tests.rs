use super::*;

const BPS: usize = 512;
const RESERVED: usize = 32;
const FAT_SIZE: usize = 1;
const TOTAL: usize = 64;
const ROOT: u32 = 2;
const FILE: u32 = 3;
const LONG_FILE: u32 = 4;
const DATA_SECTOR: usize = RESERVED + 2 * FAT_SIZE;

#[derive(Debug)]
struct Memory(Vec<u8>);

impl BlockDevice for Memory {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        let start = offset as usize;
        let end = start + buf.len();
        if end > self.0.len() {
            return Err(BlockError::OutOfRange);
        }
        buf.copy_from_slice(&self.0[start..end]);
        Ok(())
    }
}

fn set_fat(image: &mut [u8], cluster: u32, value: u32) {
    for copy in 0..2 {
        let base = (RESERVED + copy * FAT_SIZE) * BPS + cluster as usize * 4;
        image[base..base + 4].copy_from_slice(&value.to_le_bytes());
    }
}

fn short_checksum(short: &[u8; 11]) -> u8 {
    let mut sum = 0u8;
    for byte in short {
        sum = sum.rotate_right(1).wrapping_add(*byte);
    }
    sum
}

fn lfn_entry(sequence: u8, last: bool, chars: &[u16], checksum: u8) -> [u8; 32] {
    let mut entry = [0xFFu8; 32];
    entry[0] = sequence | if last { 0x40 } else { 0 };
    entry[11] = 0x0F;
    entry[12] = 0;
    entry[13] = checksum;
    entry[26] = 0;
    entry[27] = 0;
    entry[28] = 0;
    entry[29] = 0;
    let slots = [(1usize, 5usize), (14, 6), (28, 2)];
    let mut index = 0;
    for (offset, count) in slots {
        for slot in 0..count {
            let value = chars.get(index).copied().unwrap_or(0xFFFF);
            entry[offset + slot * 2..offset + slot * 2 + 2].copy_from_slice(&value.to_le_bytes());
            index += 1;
        }
    }
    entry
}

fn lfn_entries(name: &str, short: &[u8; 11]) -> Vec<[u8; 32]> {
    let checksum = short_checksum(short);
    let chars: Vec<u16> = name.encode_utf16().collect();
    let chunks: Vec<&[u16]> = chars.chunks(13).collect();
    let mut entries = Vec::new();
    for (index, chunk) in chunks.iter().enumerate().rev() {
        entries.push(lfn_entry(
            (index + 1) as u8,
            index + 1 == chunks.len(),
            chunk,
            checksum,
        ));
    }
    entries
}

fn short_entry(name: &[u8; 11], attributes: u8, cluster: u32, size: u32) -> [u8; 32] {
    let mut entry = [0u8; 32];
    entry[..11].copy_from_slice(name);
    entry[11] = attributes;
    entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    entry[28..32].copy_from_slice(&size.to_le_bytes());
    entry
}

fn image() -> Vec<u8> {
    image_with_total(TOTAL as u32)
}

/// The synthetic card with a chosen sector total: boot sector, FAT copies
/// and data area all follow from it.
fn image_with_total(total: u32) -> Vec<u8> {
    let mut image = alloc::vec![0u8; total as usize * BPS];
    image[0] = 0xEB;
    image[1] = 0x3C;
    image[2] = 0x90;
    image[3..11].copy_from_slice(b"MSWIN4.1");
    image[11..13].copy_from_slice(&(BPS as u16).to_le_bytes());
    image[13] = 1;
    image[14..16].copy_from_slice(&(RESERVED as u16).to_le_bytes());
    image[16] = 2;
    image[21] = 0xF8;
    image[24..26].copy_from_slice(&32u16.to_le_bytes());
    image[26..28].copy_from_slice(&64u16.to_le_bytes());
    image[32..36].copy_from_slice(&total.to_le_bytes());
    image[36..40].copy_from_slice(&(FAT_SIZE as u32).to_le_bytes());
    image[44..48].copy_from_slice(&ROOT.to_le_bytes());
    image[48..50].copy_from_slice(&1u16.to_le_bytes());
    image[50..52].copy_from_slice(&6u16.to_le_bytes());
    image[510] = 0x55;
    image[511] = 0xAA;

    set_fat(&mut image, 0, 0x0FFF_FFF8);
    set_fat(&mut image, 1, 0x0FFF_FFFF);
    set_fat(&mut image, ROOT, 0x0FFF_FFFF);
    set_fat(&mut image, FILE, 0x0FFF_FFFF);
    set_fat(&mut image, LONG_FILE, 0x0FFF_FFFF);

    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    let hello = short_entry(b"HELLO   TXT", 0x20, FILE, 5);
    image[root..root + 32].copy_from_slice(&hello);

    let short = *b"LONGBOOKEPU";
    let entries = lfn_entries("Long Book.epub", &short);
    let mut offset = root + 32;
    for entry in entries {
        image[offset..offset + 32].copy_from_slice(&entry);
        offset += 32;
    }
    let long = short_entry(&short, 0x20, LONG_FILE, 3);
    image[offset..offset + 32].copy_from_slice(&long);
    // The next entry's first byte is 0 (end of directory).

    let file = DATA_SECTOR * BPS + (FILE as usize - 2) * BPS;
    image[file..file + 5].copy_from_slice(b"hello");
    let long_data = DATA_SECTOR * BPS + (LONG_FILE as usize - 2) * BPS;
    image[long_data..long_data + 3].copy_from_slice(b"abc");
    image
}

fn mounted(image: Vec<u8>) -> Fat32<Memory> {
    Fat32::mount(Memory(image)).expect("the synthetic volume mounts")
}

#[test]
fn the_root_lists_short_and_long_names() {
    let mut fs = mounted(image());
    let entries = fs.list_root().expect("the root lists");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].name, "HELLO.TXT");
    assert_eq!(entries[0].size, 5);
    assert_eq!(entries[1].name, "Long Book.epub");
    assert_eq!(entries[1].size, 3);
}

#[test]
fn files_read_their_bytes() {
    let mut fs = mounted(image());
    let entries = fs.list_root().expect("the root lists");
    assert_eq!(fs.read_file(&entries[0]).expect("hello reads"), b"hello");
    assert_eq!(fs.read_file(&entries[1]).expect("the book reads"), b"abc");
}

#[test]
fn a_bad_boot_signature_is_refused() {
    let mut image = image();
    image[510] = 0;
    assert_eq!(Fat32::mount(Memory(image)).unwrap_err(), Error::NotFat32);
}

#[test]
fn a_bad_sector_size_is_refused() {
    let mut image = image();
    image[11..13].copy_from_slice(&256u16.to_le_bytes());
    assert_eq!(Fat32::mount(Memory(image)).unwrap_err(), Error::BadGeometry);
}

#[test]
fn a_chain_loop_is_refused() {
    let mut image = image();
    set_fat(&mut image, FILE, FILE);
    // Make the entry claim more bytes than one cluster, so the loop has to
    // be followed.
    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    image[root + 28..root + 32].copy_from_slice(&(30 * 512 + 1u32).to_le_bytes());
    let mut fs = mounted(image);
    let entries = fs.list_root().expect("the root lists");
    assert_eq!(fs.read_file(&entries[0]), Err(Error::ChainLoop));
}

#[test]
fn reading_more_than_the_file_does_not_happen() {
    let mut fs = mounted(image());
    let entries = fs.list_root().expect("the root lists");
    let bytes = fs.read_file(&entries[0]).expect("hello reads");
    assert_eq!(bytes.len(), 5);
}

#[test]
fn a_long_name_with_a_stale_checksum_falls_back_to_short() {
    let mut image = image();
    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    // The first long-name slot no longer belongs to this 8.3 name.
    image[root + 32 + 13] = image[root + 32 + 13].wrapping_add(1);
    let mut fs = mounted(image);
    let entries = fs.list_root().expect("the root lists");
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[1].name, "LONGBOOK.EPU");
}

#[test]
fn a_chain_that_ends_early_is_refused() {
    let mut image = image();
    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    image[root + 28..root + 32].copy_from_slice(&(3 * 512u32).to_le_bytes());
    let mut fs = mounted(image);
    let entries = fs.list_root().expect("the root lists");
    assert_eq!(fs.read_file(&entries[0]), Err(Error::ChainLoop));
}

#[test]
fn an_empty_file_reads_nothing() {
    let mut image = image();
    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    image[root + 26..root + 28].copy_from_slice(&0u16.to_le_bytes());
    image[root + 28..root + 32].copy_from_slice(&0u32.to_le_bytes());
    let mut fs = mounted(image);
    let entries = fs.list_root().expect("the root lists");
    assert_eq!(fs.read_file(&entries[0]).expect("an empty file reads"), b"");
}

const SUBDIR: u32 = 5;
const INNER: u32 = 6;

/// The same volume, with a SUBDIR/INNER.TXT directory in it.
fn image_with_dir() -> Vec<u8> {
    let mut image = image();
    set_fat(&mut image, SUBDIR, 0x0FFF_FFFF);
    set_fat(&mut image, INNER, 0x0FFF_FFFF);
    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    // HELLO, two long-name slots and the long file come first.
    let at = root + 4 * 32;
    image[at..at + 32].copy_from_slice(&short_entry(b"SUBDIR     ", 0x10, SUBDIR, 0));
    let sub = DATA_SECTOR * BPS + (SUBDIR as usize - 2) * BPS;
    image[sub..sub + 32].copy_from_slice(&short_entry(b"INNER   TXT", 0x20, INNER, 5));
    let data = DATA_SECTOR * BPS + (INNER as usize - 2) * BPS;
    image[data..data + 5].copy_from_slice(b"inner");
    image
}

#[test]
fn a_card_image_mounts_through_a_slice() {
    let bytes = image();
    let mut fs = Fat32::mount(BytesDevice::new(&bytes)).expect("the image mounts");
    assert_eq!(fs.cluster_count(), 30);
    assert_eq!(fs.list_root().expect("the root lists").len(), 2);
}

#[test]
fn a_path_finds_a_file_in_any_case() {
    let bytes = image();
    let mut fs = Fat32::mount(BytesDevice::new(&bytes)).expect("the image mounts");
    assert_eq!(fs.open("hello.txt").expect("found").size, 5);
    assert_eq!(fs.open("/HELLO.TXT").expect("found").name, "HELLO.TXT");
    assert_eq!(fs.open("./hello.txt").expect("found").size, 5);
    assert_eq!(fs.read_path("Hello.Txt").expect("reads"), b"hello");
}

#[test]
fn a_path_that_names_nothing_is_not_found() {
    let bytes = image();
    let mut fs = Fat32::mount(BytesDevice::new(&bytes)).expect("the image mounts");
    assert_eq!(fs.open("nope.txt").unwrap_err(), Error::NotFound);
    assert_eq!(fs.open("hello.txt/deeper").unwrap_err(), Error::NotFound);
    assert_eq!(fs.open("").unwrap_err(), Error::NotFound);
    assert_eq!(fs.read_path("Books/a.txt").unwrap_err(), Error::NotFound);
}

#[test]
fn a_directory_path_lists_and_reads() {
    let bytes = image_with_dir();
    let mut fs = Fat32::mount(BytesDevice::new(&bytes)).expect("the image mounts");
    let entries = fs.list_path("subdir").expect("the directory lists");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].name, "INNER.TXT");
    assert_eq!(fs.read_path("SUBDIR/inner.txt").expect("reads"), b"inner");
    assert_eq!(fs.list_path("/").expect("the root lists").len(), 3);
    assert_eq!(fs.list_path("hello.txt").unwrap_err(), Error::NotFound);
}

#[test]
fn a_file_is_written_and_reads_back() {
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    let before = fs.free_clusters();
    fs.write_file("NOTE.TXT", b"note").expect("the file writes");
    assert_eq!(fs.read_path("NOTE.TXT").expect("reads"), b"note");
    assert_eq!(fs.free_clusters(), before - 1);
    let names: Vec<String> = fs
        .list_root()
        .expect("the root lists")
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert!(names.iter().any(|name| name == "NOTE.TXT"), "{names:?}");
    // And the card's long name still reads: a write did not disturb it.
    assert_eq!(fs.read_path("Long Book.epub").expect("reads"), b"abc");
}

#[test]
fn replacing_a_file_frees_its_old_chain() {
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    let before = fs.free_clusters();
    fs.write_file("BIG.TXT", &[1u8; 3 * 512])
        .expect("the big file writes");
    assert_eq!(fs.free_clusters(), before - 3);
    fs.write_file("BIG.TXT", b"tiny")
        .expect("the file replaces");
    assert_eq!(fs.free_clusters(), before - 1);
    assert_eq!(fs.read_path("BIG.TXT").expect("reads"), b"tiny");
}

#[test]
fn a_rename_keeps_the_data() {
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    fs.write_file("A.TXT", b"alpha").expect("the file writes");
    fs.write_file("B.TXT", b"beta").expect("the file writes");
    assert_eq!(fs.rename("A.TXT", "B.TXT"), Err(Error::Exists));
    fs.rename("A.TXT", "C.TXT").expect("the file renames");
    assert_eq!(fs.read_path("C.TXT").expect("reads"), b"alpha");
    assert_eq!(fs.read_path("A.TXT"), Err(Error::NotFound));
    // Two names, one file's worth of clusters: the rename did not copy.
    assert_eq!(fs.read_path("B.TXT").expect("reads"), b"beta");
}

#[test]
fn a_name_that_needs_a_long_name_cannot_be_written() {
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    assert_eq!(fs.write_file("Что читаем.md", b"x"), Err(Error::BadName));
    assert_eq!(fs.write_file("MUCHTOOLONG.TXT", b"x"), Err(Error::BadName));
}

#[test]
fn a_full_card_refuses_and_keeps_what_was_there() {
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    fs.write_file("KEEP.TXT", b"keep").expect("the file writes");
    let free = fs.free_clusters() as usize;
    fs.write_file("BIG.BIN", &vec![7u8; free * 512])
        .expect("the card fills");
    assert_eq!(fs.free_clusters(), 0);
    assert_eq!(fs.write_file("MORE.BIN", b"more"), Err(Error::NoSpace));
    assert_eq!(fs.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_cut_between_two_writes_keeps_the_first() {
    // The state file's contract: a write goes to the slot the reader is not
    // using, so a cut leaves the active one intact.
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    fs.write_file("STATE.0", b"first")
        .expect("the first state writes");
    let cut = fs.device().clone();
    fs.write_file("STATE.1", b"second")
        .expect("the second state writes");
    let both = fs.device().clone().into_bytes();
    drop(fs);
    // What the card held when the power went: the first state, whole.
    let mut after_cut =
        Fat32::mount(RamDevice::new(cut.into_bytes())).expect("the cut image mounts");
    assert_eq!(after_cut.read_path("STATE.0").expect("reads"), b"first");
    assert_eq!(after_cut.read_path("STATE.1"), Err(Error::NotFound));
    // And with the second write complete, both are there.
    let mut after = Fat32::mount(RamDevice::new(both)).expect("the image mounts");
    assert_eq!(after.read_path("STATE.0").expect("reads"), b"first");
    assert_eq!(after.read_path("STATE.1").expect("reads"), b"second");
}

/// A card image in RAM that refuses chosen operations: the Nth write and
/// the Nth flush, each counted from the mount (1-based), each a one-off
/// refusal. The bytes it holds are the bytes a later mount would read:
/// into_bytes hands the card to a fresh mount after the failure.
#[derive(Debug, Clone)]
struct FlakyDevice {
    inner: RamDevice,
    fail_write_at: Option<usize>,
    fail_flush_at: Option<usize>,
    writes: usize,
    flushes: usize,
}

impl FlakyDevice {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            inner: RamDevice::new(bytes),
            fail_write_at: None,
            fail_flush_at: None,
            writes: 0,
            flushes: 0,
        }
    }

    /// Refuse the Nth write, counted from the mount (1-based).
    fn fail_write(mut self, at: usize) -> Self {
        self.fail_write_at = Some(at);
        self
    }

    /// Refuse the Nth flush, counted from the mount (1-based).
    fn fail_flush(mut self, at: usize) -> Self {
        self.fail_flush_at = Some(at);
        self
    }

    /// The card's bytes, for a fresh mount.
    fn into_bytes(self) -> Vec<u8> {
        self.inner.into_bytes()
    }
}

impl BlockDevice for FlakyDevice {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        self.inner.read(offset, buf)
    }
}

impl WritableBlockDevice for FlakyDevice {
    fn write(&mut self, offset: u64, buf: &[u8]) -> Result<(), BlockError> {
        self.writes += 1;
        if Some(self.writes) == self.fail_write_at {
            return Err(BlockError::Device);
        }
        self.inner.write(offset, buf)
    }

    fn flush(&mut self) -> Result<(), BlockError> {
        self.flushes += 1;
        if Some(self.flushes) == self.fail_flush_at {
            return Err(BlockError::Device);
        }
        self.inner.flush()
    }
}

#[test]
fn a_refused_write_leaves_the_volume_unable_to_vouch() {
    // The neighbour takes four writes (the FAT's two copies, the data,
    // the directory slot). The next file takes three clusters: six FAT
    // writes, then its data. Refuse the second cluster's data write.
    let device = FlakyDevice::new(image()).fail_write(12);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    let data = vec![9u8; 3 * 512];
    assert_eq!(fs.write_file("BIG.TXT", &data), Err(Error::Device));
    // The refusal is not a save, and the volume must not write through a
    // FAT cache it can no longer vouch for.
    assert!(
        fs.write_file("MORE.TXT", b"more").is_err(),
        "a volume whose write was refused must refuse to continue, not write through a cache it can no longer vouch for"
    );
    // The card itself is whole: the refused file's chain was released.
    let saved = fs.device().clone().into_bytes();
    let mut after = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    assert_eq!(after.read_path("BIG.TXT"), Err(Error::NotFound));
    assert_eq!(after.free_clusters(), 26, "the released chain left no leak");
    assert_eq!(after.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_one_off_refusal_can_be_retried_after_a_fresh_mount() {
    // The same one-off refusal as the test above, but the card is handed
    // to a fresh mount: the refusal is a moment, not a verdict on the
    // card. The retry writes, and the card keeps what it had.
    let device = FlakyDevice::new(image()).fail_write(12);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    let data = vec![9u8; 3 * 512];
    assert_eq!(fs.write_file("BIG.TXT", &data), Err(Error::Device));
    let saved = fs.device().clone().into_bytes();
    let mut retry = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    retry
        .write_file("BIG.TXT", &data)
        .expect("the retry writes");
    assert_eq!(retry.read_path("BIG.TXT").expect("reads"), data);
    assert_eq!(retry.read_path("KEEP.TXT").expect("reads"), b"keep");
    assert_eq!(
        retry.free_clusters(),
        23,
        "the retry used the same three clusters"
    );
}

#[test]
fn a_failed_second_fat_copy_is_a_leak_the_remount_accepts() {
    // The FAT writes go copy by copy, cluster by cluster: the sixth is
    // the first cluster's second copy, refused mid-allocate. The card's
    // two copies now disagree — copy zero claims the cluster, copy one
    // still calls it free — and allocate never gets to release.
    let device = FlakyDevice::new(image()).fail_write(6);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    let data = vec![9u8; 3 * 512];
    assert_eq!(fs.write_file("BIG.TXT", &data), Err(Error::Device));
    assert!(
        fs.write_file("MORE.TXT", b"more").is_err(),
        "the volume refuses to write through a cache that diverged from the card"
    );
    let saved = fs.device().clone().into_bytes();
    let mut after = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    // The remount reads copy zero and trusts it: the file is nowhere and
    // the cluster is leaked. That is the documented limit — there is no
    // journal to roll back to, and the volume keeps working.
    assert_eq!(after.read_path("BIG.TXT"), Err(Error::NotFound));
    assert_eq!(after.free_clusters(), 25);
    assert_eq!(after.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_failed_directory_write_names_nothing_and_leaks_the_chain() {
    // The neighbour (four writes), the FAT of three clusters (six), the
    // data (three): the directory entry is the fourteenth write, refused.
    let device = FlakyDevice::new(image()).fail_write(14);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    let data = vec![9u8; 3 * 512];
    assert_eq!(fs.write_file("BIG.TXT", &data), Err(Error::Device));
    assert!(fs.write_file("MORE.TXT", b"more").is_err());
    let saved = fs.device().clone().into_bytes();
    let mut after = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    // The clusters stay claimed and unnamed: leaked beside a volume that
    // still mounts and still reads its neighbour.
    assert_eq!(after.read_path("BIG.TXT"), Err(Error::NotFound));
    assert_eq!(after.free_clusters(), 23);
    assert_eq!(after.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_failed_flush_is_not_a_save_and_the_remount_says_what_was() {
    // The neighbour's flush is the first; the refused file's is the
    // second.
    let device = FlakyDevice::new(image()).fail_flush(2);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    let data = vec![9u8; 512];
    assert_eq!(fs.write_file("BIG.TXT", &data), Err(Error::Device));
    assert!(fs.write_file("MORE.TXT", b"more").is_err());
    let saved = fs.device().clone().into_bytes();
    let mut after = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    // This device has no cache to lose: the bytes were already on the
    // card, and the remount says so. On a card with a cache the remount
    // is what would tell "saved" from "not saved".
    assert_eq!(after.read_path("BIG.TXT").expect("reads"), data);
    assert_eq!(after.free_clusters(), 25);
    assert_eq!(after.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_refused_replacement_keeps_the_old_file_whole() {
    // The first save: the neighbour (four writes), three clusters (six
    // FAT, three data, one slot — writes five to fourteen). The
    // replacement allocates one cluster (fifteen, sixteen), writes its
    // data (seventeen) and would publish it at eighteen — refused.
    let device = FlakyDevice::new(image()).fail_write(18);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    let old = vec![1u8; 3 * 512];
    fs.write_file("BIG.TXT", &old)
        .expect("the first save writes");
    assert_eq!(fs.write_file("BIG.TXT", b"tiny"), Err(Error::Device));
    assert!(fs.write_file("MORE.TXT", b"more").is_err());
    let saved = fs.device().clone().into_bytes();
    let mut after = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    // The entry was never overwritten: the old file is still there with
    // its old chain, and the replacement's cluster is claimed and
    // unnamed.
    assert_eq!(after.read_path("BIG.TXT").expect("reads"), old);
    assert_eq!(after.free_clusters(), 22);
    assert_eq!(after.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_refused_cleanup_leaves_the_new_file_complete_and_the_old_chain_leaked() {
    // Same start; the replacement publishes at eighteen and its cleanup
    // of the old chain begins at nineteen — refused at the first copy.
    let device = FlakyDevice::new(image()).fail_write(19);
    let mut fs = Fat32::mount(device).expect("the flaky card mounts");
    fs.write_file("KEEP.TXT", b"keep")
        .expect("the neighbour writes");
    fs.write_file("BIG.TXT", &[1u8; 3 * 512])
        .expect("the first save writes");
    assert_eq!(fs.write_file("BIG.TXT", b"tiny"), Err(Error::Device));
    assert!(fs.write_file("MORE.TXT", b"more").is_err());
    let saved = fs.device().clone().into_bytes();
    let mut after = Fat32::mount(RamDevice::new(saved)).expect("the card mounts");
    // The new entry was published: the replacement is complete. The old
    // chain was never cleaned, copy zero still links it, and the remount
    // keeps it claimed — leaked clusters beside a working file.
    assert_eq!(after.read_path("BIG.TXT").expect("reads"), b"tiny");
    assert_eq!(after.free_clusters(), 22);
    assert_eq!(after.read_path("KEEP.TXT").expect("reads"), b"keep");
}

#[test]
fn a_replaced_file_keeps_its_directory_slot() {
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    fs.write_file("STATE.0", b"one").expect("writes");
    let slots = fs.list_root().expect("lists").len();
    fs.write_file("STATE.0", b"two").expect("writes");
    assert_eq!(
        fs.list_root().expect("lists").len(),
        slots,
        "a replacement must not leave a new entry and a deleted one behind"
    );
    assert_eq!(fs.read_path("STATE.0").expect("reads"), b"two");
}

#[test]
fn repeated_saves_do_not_exhaust_the_directory() {
    // The persistence loop saves the same file over and over. The root of
    // this volume has sixteen slots, so a writer that appended on every save
    // would run out after a dozen of them.
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    for index in 0..40u32 {
        let value = index.to_le_bytes();
        fs.write_file("STATE.0", &value)
            .unwrap_or_else(|error| panic!("save {index} failed: {error:?}"));
    }
    assert_eq!(fs.read_path("STATE.0").expect("reads"), 39u32.to_le_bytes());
    let names: Vec<String> = fs
        .list_root()
        .expect("lists")
        .into_iter()
        .map(|entry| entry.name)
        .collect();
    assert_eq!(
        names.iter().filter(|name| *name == "STATE.0").count(),
        1,
        "{names:?}"
    );
}

#[test]
fn a_file_can_be_written_into_a_directory() {
    let mut fs = Fat32::mount(RamDevice::new(image_with_dir())).expect("the image mounts");
    fs.write_file("SUBDIR/NOTE.TXT", b"note")
        .expect("the file writes into the directory");
    assert_eq!(fs.read_path("SUBDIR/NOTE.TXT").expect("reads"), b"note");
    assert_eq!(fs.list_path("subdir").expect("lists").len(), 2);
}

#[test]
fn a_directorys_name_cannot_be_taken_by_a_file() {
    let mut fs = Fat32::mount(RamDevice::new(image_with_dir())).expect("the image mounts");
    // Writing over a directory's slot would turn its cluster chain loose.
    assert_eq!(fs.write_file("SUBDIR", b"x"), Err(Error::Exists));
    assert_eq!(fs.list_path("SUBDIR").expect("still lists").len(), 1);
    // Nor can a file be removed *as* a directory.
    assert_eq!(fs.remove_file("SUBDIR"), Err(Error::NotFound));
    // And a rename cannot land on the directory's name.
    fs.write_file("A.TXT", b"alpha").expect("writes");
    assert_eq!(fs.rename("A.TXT", "SUBDIR"), Err(Error::Exists));
    assert_eq!(fs.read_path("A.TXT").expect("reads"), b"alpha");
}

/// A deterministic byte soup: xorshift, so a failure is reproducible.
fn next_random(state: &mut u64) -> u64 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

#[test]
fn a_thousand_random_images_never_panic() {
    let mut state = 0x5DEECE66Du64;
    for _ in 0..1000 {
        let mut bytes = Vec::new();
        for _ in 0..(64 * 1024) {
            bytes.push((next_random(&mut state) & 0xFF) as u8);
        }
        // The boot sector almost never passes, which is the point: the
        // refusal must be an error, never a panic.
        if let Ok(mut volume) = Fat32::mount(BytesDevice::new(&bytes)) {
            let _ = volume.list_root();
            let _ = volume.list_path("A");
            let _ = volume.read_path("A.TXT");
            let _ = volume.free_clusters();
        }
    }
}

#[test]
fn flipping_bits_in_a_real_card_never_panics() {
    let base = image_with_dir();
    let mut state = 0x0BADF00Du64;
    for _ in 0..300 {
        let mut bytes = base.clone();
        // A handful of flips: the shape of a card that rotted, not of noise.
        for _ in 0..8 {
            let position = (next_random(&mut state) as usize) % bytes.len();
            let bit = (next_random(&mut state) % 8) as u8;
            bytes[position] ^= 1 << bit;
        }
        if let Ok(mut volume) = Fat32::mount(BytesDevice::new(&bytes)) {
            if let Ok(entries) = volume.list_root() {
                for entry in entries.iter().take(8) {
                    let _ = volume.read_file(entry);
                }
            }
            let _ = volume.list_path("SUBDIR");
            let _ = volume.read_path("SUBDIR/INNER.TXT");
        }
    }
}

#[test]
fn random_writer_calls_never_panic() {
    let mut volume = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    let mut state = 0x1234_5678u64;
    for _ in 0..400 {
        let index = next_random(&mut state) % 40;
        let name = format!("F{index:03}.TXT");
        let other = format!("G{index:03}.TXT");
        match next_random(&mut state) % 5 {
            0 => {
                let size = (next_random(&mut state) % 2000) as usize;
                let _ = volume.write_file(&name, &vec![0xA5u8; size]);
            }
            1 => {
                let _ = volume.remove_file(&name);
            }
            2 => {
                let _ = volume.rename(&name, &other);
            }
            3 => {
                let _ = volume.read_path(&name);
            }
            _ => {
                let _ = volume.write_file(&name, b"");
            }
        }
    }
}

#[test]
fn a_card_with_noise_in_its_sectors_never_panics() {
    // The boot sector stays valid, so the mount succeeds and the fuzzer
    // reaches the FAT, the directory entries and the chains — where a byte
    // read out of bounds would be.
    let base = image_with_dir();
    let mut state = 0x00C0_FFEEu64;
    let mut mounted = 0u32;
    let mut entries_read = 0u32;
    for _ in 0..300 {
        let mut bytes = base.clone();
        let sectors = bytes.len() / 512;
        for _ in 0..(1 + next_random(&mut state) % 8) {
            let sector = 1 + (next_random(&mut state) as usize) % (sectors - 1);
            for byte in &mut bytes[sector * 512..(sector + 1) * 512] {
                *byte = (next_random(&mut state) & 0xFF) as u8;
            }
        }
        let mut volume = match Fat32::mount(BytesDevice::new(&bytes)) {
            Ok(volume) => volume,
            Err(_) => continue,
        };
        mounted += 1;
        if let Ok(entries) = volume.list_root() {
            entries_read += entries.len() as u32;
            for entry in entries.iter().take(8) {
                let _ = volume.read_file(entry);
            }
        }
        let _ = volume.list_path("SUBDIR");
        let _ = volume.read_path("SUBDIR/INNER.TXT");
        let _ = volume.free_clusters();
    }
    // The fuzzer has to reach the code it is fuzzing: a test that skipped
    // every damaged card would pass while proving nothing.
    assert!(
        mounted >= 250,
        "only {mounted} of 300 damaged cards mounted: the noise hit the boot sector"
    );
    assert!(
        entries_read > 0,
        "no directory entry was ever read off a damaged card"
    );
}

/// The same synthetic card, but with debris behind the directory's
/// terminator: a used entry at slot 5, right after the `0x00` at slot 4.
/// A writer that crashed between slots can leave exactly this behind.
fn image_with_dirty_tail() -> Vec<u8> {
    let mut image = image();
    let root = DATA_SECTOR * BPS + (ROOT as usize - 2) * BPS;
    let ghost = short_entry(b"GHOST   TXT", 0x20, 10, 3);
    image[root + 5 * 32..root + 5 * 32 + 32].copy_from_slice(&ghost);
    set_fat(&mut image, 10, 0x0FFF_FFFF);
    let ghost_data = DATA_SECTOR * BPS + (10usize - 2) * BPS;
    image[ghost_data..ghost_data + 3].copy_from_slice(b"xyz");
    image
}

#[test]
fn a_write_refuses_rather_than_opening_a_directory_with_a_dirty_tail() {
    let mut fs = Fat32::mount(RamDevice::new(image_with_dirty_tail())).expect("the image mounts");
    let listing = fs.list_root().expect("the card lists");
    assert_eq!(
        listing.len(),
        2,
        "HELLO and Long Book are the visible files"
    );
    // The terminator sits at slot 4 with a used entry behind it. Claiming
    // the terminator would put the new file in front of entries the
    // directory cannot see; refusing is the only safe answer.
    let result = fs.write_file("NEWFILE.TXT", b"new");
    assert!(
        matches!(result, Err(Error::NoSpace)),
        "a write into a directory whose tail still lives must refuse, got {result:?}"
    );
    let listing = fs.list_root().expect("listing after the refused write");
    assert_eq!(listing.len(), 2, "the refused write changed the directory");
}

#[test]
fn an_entry_behind_the_terminator_is_neither_found_nor_replaced() {
    let mut fs = Fat32::mount(RamDevice::new(image_with_dirty_tail())).expect("the image mounts");
    // GHOST lives behind the terminator: the directory cannot see it, so
    // neither a removal nor a replacement may touch it.
    let removed = fs.remove_file("GHOST.TXT");
    assert!(
        matches!(removed, Err(Error::NotFound)),
        "an entry behind the terminator must not be removable, got {removed:?}"
    );
    let written = fs.write_file("GHOST.TXT", b"xyz");
    assert!(
        matches!(written, Err(Error::NoSpace)),
        "an entry behind the terminator must not be replaceable, got {written:?}"
    );
}

/// A boot sector and the FAT area in front of it, with no data area: the
/// geometry fields alone, for mount's arithmetic.
fn bpb_only(total: u32) -> Vec<u8> {
    let mut image = alloc::vec![0u8; 40 * BPS];
    image[0] = 0xEB;
    image[1] = 0x3C;
    image[2] = 0x90;
    image[3..11].copy_from_slice(b"MSWIN4.1");
    image[11..13].copy_from_slice(&(BPS as u16).to_le_bytes());
    image[13] = 1;
    image[14..16].copy_from_slice(&(RESERVED as u16).to_le_bytes());
    image[16] = 2;
    image[21] = 0xF8;
    image[32..36].copy_from_slice(&total.to_le_bytes());
    image[36..40].copy_from_slice(&(FAT_SIZE as u32).to_le_bytes());
    image[44..48].copy_from_slice(&ROOT.to_le_bytes());
    image[510] = 0x55;
    image[511] = 0xAA;
    image
}

fn patch_root_cluster(image: &mut [u8], root: u32) {
    image[44..48].copy_from_slice(&root.to_le_bytes());
}

#[test]
fn the_root_cluster_must_be_one_of_the_volumes_own_clusters() {
    // image() declares 30 clusters, so clusters 2..=31 are the volume's.
    let mut good = image();
    patch_root_cluster(&mut good, 31);
    Fat32::mount(Memory(good)).expect("the last own cluster is a valid root");
    // The next number is not: it names no cluster of this volume.
    let mut bad = image();
    patch_root_cluster(&mut bad, 32);
    let result = Fat32::mount(Memory(bad));
    assert!(
        matches!(result, Err(Error::BadGeometry)),
        "a root outside the volume must be refused at mount, got {result:?}"
    );
}

#[test]
fn the_fat_must_hold_an_entry_for_every_cluster() {
    // 126 clusters need 512 bytes of FAT — exactly what one sector holds.
    Fat32::mount(Memory(image_with_total(160))).expect("a FAT exactly big enough mounts");
    // 127 clusters need 516 bytes: one entry short.
    let result = Fat32::mount(Memory(image_with_total(161)));
    assert!(
        matches!(result, Err(Error::BadGeometry)),
        "a FAT one entry short must be refused, got {result:?}"
    );
}

#[test]
fn a_file_of_many_clusters_reads_back_with_exactly_its_size() {
    // 600 bytes span two clusters: the second is read only as far as the
    // file's size, and nothing pads the buffer.
    let mut fs = Fat32::mount(RamDevice::new(image())).expect("the image mounts");
    let payload: Vec<u8> = (0..600u32).map(|i| (i % 251) as u8).collect();
    fs.write_file("LONG.TXT", &payload)
        .expect("the file writes");
    let back = fs.read_path("LONG.TXT").expect("the file reads");
    assert_eq!(back.len(), 600);
    assert_eq!(back, payload);
}

#[test]
fn an_impossible_cluster_count_is_refused_without_overflow() {
    // A total near u32::MAX would make the coverage arithmetic overflow on
    // a 32-bit target; the refusal must come out as geometry, not a panic.
    let result = Fat32::mount(Memory(bpb_only(u32::MAX)));
    assert!(
        matches!(result, Err(Error::BadGeometry)),
        "an unrepresentable geometry must be refused, got {result:?}"
    );
}
