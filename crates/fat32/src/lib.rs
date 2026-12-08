//! A read-only FAT32 reader: the user's SD card, as a tree of files.
//!
//! The reader is the product's data home (ADR-0016): books, positions,
//! bookmarks and notes live on a FAT32 card, and the firmware must read it
//! without a filesystem in the kernel or a dependency in the tree. This crate
//! is that reader: it takes a [`BlockDevice`], parses the BPB, the FAT and
//! the directory entries, and returns files as bytes.
//!
//! A path is resolved from the volume's root (`open`, `read_path`,
//! `list_path`), and `BytesDevice` mounts a card image held in memory.
//!
//! Writing exists too, and only for a device that offers it
//! (WritableBlockDevice): a file can be created, replaced, renamed and
//! removed **in an existing directory**, under a name FAT's 8.3 field can
//! spell. Directory creation and long-name *writing* are not implemented;
//! long-name *reading* is. A card mounted through the read-only trait cannot
//! be changed by a caller that forgot which device it had.
//!
//! # Bounds
//!
//! Every allocation is bounded: the FAT is read once and capped, a chain
//! cannot be longer than the cluster count, a directory is capped, and a
//! file's length is its directory entry's size (itself capped). A malformed
//! card yields an [`Error`], not a panic.
//!
//! The tests build a small synthetic FAT32 image — a real card has the
//! official minimum cluster count, a test does not need 33 MiB to check the
//! arithmetic.

#![cfg_attr(not(test), no_std)]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

/// The error a block device reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockError {
    /// The read lies outside the device.
    OutOfRange,
    /// The device refused the operation: a write or a flush that did not
    /// happen. What had been written before it is the device's own
    /// question, not this library's.
    Device,
}

/// A random-access block device, in bytes.
pub trait BlockDevice {
    /// Reads exactly `buf.len()` bytes at `offset`.
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError>;
}

/// A block device over a byte slice: a card image held in memory.
#[derive(Debug, Clone, Copy)]
pub struct BytesDevice<'a> {
    bytes: &'a [u8],
}

impl<'a> BytesDevice<'a> {
    /// Wraps an image.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }
}

impl BlockDevice for BytesDevice<'_> {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        let start = usize::try_from(offset).map_err(|_| BlockError::OutOfRange)?;
        let end = start.checked_add(buf.len()).ok_or(BlockError::OutOfRange)?;
        let source = self.bytes.get(start..end).ok_or(BlockError::OutOfRange)?;
        buf.copy_from_slice(source);
        Ok(())
    }
}

/// A block device that can also be written.
///
/// It is a separate trait from BlockDevice on purpose: the reader takes
/// any device, and only the code that writes demands this one — a card
/// mounted read-only cannot be written by accident.
pub trait WritableBlockDevice: BlockDevice {
    /// Writes exactly buf.len() bytes at offset.
    ///
    /// The write either applies completely or not at all: a device that
    /// cannot apply all of it reports [BlockError::Device] and changes
    /// nothing. This is the contract the volume's guarantees rest on —
    /// they extend no further than it.
    fn write(&mut self, offset: u64, buf: &[u8]) -> Result<(), BlockError>;

    /// Flushes what was written, when the device has a cache to flush.
    ///
    /// Success means every byte written before this call has reached the
    /// media. A failure means their fate is unknown, and a volume that
    /// was told so treats the card as indeterminate: it refuses further
    /// writes until it is mounted again. A RAM device has none; a card
    /// does, and its driver will say so here.
    fn flush(&mut self) -> Result<(), BlockError> {
        Ok(())
    }
}

/// A card image in RAM: readable **and** writable.
///
/// It is what the host writes to — the persistence tests, and the future
/// state file — because the board's card is an image, and a write to it must
/// not touch flash.
#[derive(Debug, Clone)]
pub struct RamDevice {
    bytes: Vec<u8>,
}

impl RamDevice {
    /// Wraps an image.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    /// The image, whether it was written or not.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

impl BlockDevice for RamDevice {
    fn read(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), BlockError> {
        let start = usize::try_from(offset).map_err(|_| BlockError::OutOfRange)?;
        let end = start.checked_add(buf.len()).ok_or(BlockError::OutOfRange)?;
        let source = self.bytes.get(start..end).ok_or(BlockError::OutOfRange)?;
        buf.copy_from_slice(source);
        Ok(())
    }
}

impl WritableBlockDevice for RamDevice {
    fn write(&mut self, offset: u64, buf: &[u8]) -> Result<(), BlockError> {
        let start = usize::try_from(offset).map_err(|_| BlockError::OutOfRange)?;
        let end = start.checked_add(buf.len()).ok_or(BlockError::OutOfRange)?;
        let target = self
            .bytes
            .get_mut(start..end)
            .ok_or(BlockError::OutOfRange)?;
        target.copy_from_slice(buf);
        Ok(())
    }
}

/// What went wrong reading the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// The device refused a read.
    Device,
    /// The boot sector is not a FAT32 volume this reader understands.
    NotFat32,
    /// A FAT geometry field is outside what the reader accepts.
    BadGeometry,
    /// The FAT is larger than the reader will hold.
    FatTooLarge,
    /// A cluster chain loops or leaves the volume.
    ChainLoop,
    /// A directory or file is larger than the reader's bound.
    TooLarge,
    /// The path names nothing on this volume.
    NotFound,
    /// The name does not fit FAT's 8.3 field, and long-name writing is not
    /// implemented.
    BadName,
    /// There is no free cluster or directory slot for what was asked.
    NoSpace,
    /// The name is already taken.
    Exists,
    /// A write failed and the state of the card is indeterminate: the
    /// volume refuses further writes until it is mounted again. A fresh
    /// mount re-reads the FAT the card actually holds, and that is the
    /// only safe way to resume.
    Poisoned,
}

const FAT_MASK: u32 = 0x0FFF_FFFF;
const FAT_EOC: u32 = 0x0FFF_FFF8;
const FAT_BAD: u32 = 0x0FFF_FFF7;
const MAX_FAT_BYTES: u32 = 8 * 1024 * 1024;
const MAX_DIR_BYTES: usize = 1024 * 1024;
const MAX_FILE_BYTES: u32 = 32 * 1024 * 1024;

/// One directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name: the long name when the card carries one, otherwise 8.3.
    pub name: String,
    /// The FAT attribute byte (bit 4 = directory).
    pub attributes: u8,
    /// The file's size in bytes; 0 for a directory.
    pub size: u32,
    /// The first cluster of the data.
    pub cluster: u32,
}

impl Entry {
    /// Whether this entry is a directory.
    pub fn is_dir(&self) -> bool {
        self.attributes & 0x10 != 0
    }

    /// Whether this entry is a regular file.
    pub fn is_file(&self) -> bool {
        self.attributes & 0x10 == 0
    }
}

/// A mounted FAT32 volume.
#[derive(Debug)]
pub struct Fat32<D> {
    device: D,
    bytes_per_cluster: u32,
    fat: Vec<u8>,
    /// Where the first FAT starts, so a write can update both copies.
    fat_start: u64,
    /// The size of one FAT in bytes.
    fat_bytes: usize,
    /// How many FAT copies the volume keeps.
    fat_count: u32,
    data_offset: u64,
    root_cluster: u32,
    cluster_count: u32,
    /// A write failed and the FAT cache may no longer match the card:
    /// further writes are refused until the volume is mounted again.
    dirty: bool,
}

impl<D: BlockDevice> Fat32<D> {
    /// Parses the volume's boot sector and reads its FAT.
    pub fn mount(mut device: D) -> Result<Self, Error> {
        let mut boot = [0u8; 512];
        device.read(0, &mut boot).map_err(|_| Error::Device)?;
        if boot[510] != 0x55 || boot[511] != 0xAA {
            return Err(Error::NotFat32);
        }
        let bytes_per_sector = u32::from(le16(&boot[11..13]));
        if !(512..=4096).contains(&bytes_per_sector) || !bytes_per_sector.is_power_of_two() {
            return Err(Error::BadGeometry);
        }
        let sectors_per_cluster = u32::from(boot[13]);
        if sectors_per_cluster == 0 || !sectors_per_cluster.is_power_of_two() {
            return Err(Error::BadGeometry);
        }
        let reserved = u32::from(le16(&boot[14..16]));
        let fat_count = u32::from(boot[16]);
        let total = {
            let short = u32::from(le16(&boot[19..21]));
            if short != 0 {
                short
            } else {
                le32(&boot[32..36])
            }
        };
        let fat_size = le32(&boot[36..40]);
        let root_cluster = le32(&boot[44..48]);
        if reserved == 0 || fat_count == 0 || fat_size == 0 || total == 0 {
            return Err(Error::BadGeometry);
        }
        let data_sector = reserved
            .checked_add(fat_count.checked_mul(fat_size).ok_or(Error::BadGeometry)?)
            .ok_or(Error::BadGeometry)?;
        if data_sector >= total {
            return Err(Error::BadGeometry);
        }
        let cluster_count = (total - data_sector) / sectors_per_cluster;
        if cluster_count == 0 || root_cluster < 2 {
            return Err(Error::BadGeometry);
        }
        // The root must be one of the volume's own clusters: clusters
        // 2..=cluster_count+1 are the ones the volume has. A root beyond
        // them names nothing the FAT can serve.
        let last_cluster = cluster_count.checked_add(1).ok_or(Error::BadGeometry)?;
        if root_cluster > last_cluster {
            return Err(Error::BadGeometry);
        }
        let fat_bytes = fat_size
            .checked_mul(bytes_per_sector)
            .ok_or(Error::BadGeometry)?;
        if fat_bytes > MAX_FAT_BYTES {
            return Err(Error::FatTooLarge);
        }
        // And every claimed cluster needs its four-byte FAT entry: the
        // table must reach past the last cluster, or the walks these
        // fields set would read entries the volume does not have.
        let fat_entries = cluster_count
            .checked_add(2)
            .and_then(|clusters| clusters.checked_mul(4))
            .ok_or(Error::BadGeometry)?;
        if fat_bytes < fat_entries {
            return Err(Error::BadGeometry);
        }
        let mut fat = alloc::vec![0u8; fat_bytes as usize];
        device
            .read(u64::from(reserved) * u64::from(bytes_per_sector), &mut fat)
            .map_err(|_| Error::Device)?;
        Ok(Fat32 {
            device,
            bytes_per_cluster: bytes_per_sector * sectors_per_cluster,
            fat,
            fat_start: u64::from(reserved) * u64::from(bytes_per_sector),
            fat_bytes: fat_bytes as usize,
            fat_count,
            data_offset: u64::from(data_sector) * u64::from(bytes_per_sector),
            root_cluster,
            cluster_count,
            dirty: false,
        })
    }

    /// The volume's cluster count.
    pub fn cluster_count(&self) -> u32 {
        self.cluster_count
    }

    /// The device behind the volume, so a caller can keep its bytes.
    pub fn device(&self) -> &D {
        &self.device
    }

    /// Unmounts and gives the device back — the bytes as they are now.
    ///
    /// It is what a caller does to remount a card it has just written, with
    /// no second copy of the image.
    pub fn into_device(self) -> D {
        self.device
    }

    /// The size of one cluster in bytes.
    pub fn cluster_bytes(&self) -> u32 {
        self.bytes_per_cluster
    }

    /// The volume's size in bytes.
    pub fn volume_bytes(&self) -> u64 {
        u64::from(self.cluster_count) * u64::from(self.bytes_per_cluster)
    }

    /// How many clusters are free.
    pub fn free_clusters(&self) -> u32 {
        let mut free = 0;
        for cluster in 2..self.cluster_count + 2 {
            if self.fat_entry(cluster) == Some(0) {
                free += 1;
            }
        }
        free
    }

    /// How many bytes are free.
    pub fn free_bytes(&self) -> u64 {
        u64::from(self.free_clusters()) * u64::from(self.bytes_per_cluster)
    }

    /// Lists the root directory.
    pub fn list_root(&mut self) -> Result<Vec<Entry>, Error> {
        self.list_dir(self.root_cluster)
    }

    /// Lists a directory by its first cluster.
    pub fn list_dir(&mut self, cluster: u32) -> Result<Vec<Entry>, Error> {
        let data = self.read_chain(cluster, MAX_DIR_BYTES)?;
        parse_directory(&data)
    }

    /// Reads a file's bytes.
    pub fn read_file(&mut self, entry: &Entry) -> Result<Vec<u8>, Error> {
        if entry.is_dir() {
            return Err(Error::NotFat32);
        }
        if entry.size > MAX_FILE_BYTES {
            return Err(Error::TooLarge);
        }
        // The chain walk is bounded by the file's size, so the buffer it
        // fills is the file's bytes: no second copy is made, and a chain
        // that ends early is still refused.
        let data = self.read_chain(entry.cluster, entry.size as usize)?;
        if data.len() != entry.size as usize {
            return Err(Error::ChainLoop);
        }
        Ok(data)
    }

    /// Finds a file or directory by path, starting at the volume's root.
    ///
    /// Components are matched case-insensitively, as FAT is; empty
    /// components and `.` are skipped, so `/Books/a.txt` and `Books/a.txt`
    /// name the same file.
    pub fn open(&mut self, path: &str) -> Result<Entry, Error> {
        let mut cluster = self.root_cluster;
        let mut entry: Option<Entry> = None;
        for component in path
            .split('/')
            .filter(|part| !part.is_empty() && *part != ".")
        {
            if let Some(parent) = &entry {
                if !parent.is_dir() {
                    return Err(Error::NotFound);
                }
                cluster = parent.cluster;
            }
            let found = self
                .list_dir(cluster)?
                .into_iter()
                .find(|candidate| candidate.name.eq_ignore_ascii_case(component))
                .ok_or(Error::NotFound)?;
            entry = Some(found);
        }
        entry.ok_or(Error::NotFound)
    }

    /// Reads a file by path.
    pub fn read_path(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        let entry = self.open(path)?;
        self.read_file(&entry)
    }

    /// Lists a directory by path; an empty path is the root.
    pub fn list_path(&mut self, path: &str) -> Result<Vec<Entry>, Error> {
        if path.trim_matches('/').is_empty() {
            return self.list_root();
        }
        let entry = self.open(path)?;
        if !entry.is_dir() {
            return Err(Error::NotFound);
        }
        self.list_dir(entry.cluster)
    }

    /// Reads a cluster chain into memory, stopping at `limit` bytes.
    ///
    /// The chain is walked through the FAT before a byte of it is read: a
    /// loop is refused, not silently followed until the byte limit hides it.
    fn read_chain(&mut self, start: u32, limit: usize) -> Result<Vec<u8>, Error> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        if start < 2 || start >= self.cluster_count + 2 {
            return Err(Error::ChainLoop);
        }
        self.check_chain(start)?;
        let cluster_size = self.bytes_per_cluster as usize;
        let mut out = Vec::new();
        let mut cluster = start;
        while out.len() < limit {
            let offset = self
                .data_offset
                .checked_add(u64::from(cluster - 2) * u64::from(self.bytes_per_cluster))
                .ok_or(Error::ChainLoop)?;
            let take = (limit - out.len()).min(cluster_size);
            let start_len = out.len();
            out.resize(start_len + take, 0);
            self.device
                .read(offset, &mut out[start_len..])
                .map_err(|_| Error::Device)?;
            match self.next_cluster(cluster)? {
                Some(next) => cluster = next,
                None => break,
            }
        }
        Ok(out)
    }

    /// Refuses a chain that loops.
    ///
    /// Floyd's tortoise and hare need no memory: the walk is bounded by the
    /// volume's cluster count, and a card whose FAT points backwards is
    /// reported instead of being read as a file that never ends.
    fn check_chain(&self, start: u32) -> Result<(), Error> {
        let mut budget = self.cluster_count.saturating_mul(2).saturating_add(4);
        let mut slow = start;
        let mut fast = start;
        loop {
            budget = budget.checked_sub(1).ok_or(Error::ChainLoop)?;
            slow = match self.next_cluster(slow)? {
                Some(next) => next,
                None => return Ok(()),
            };
            for _ in 0..2 {
                budget = budget.checked_sub(1).ok_or(Error::ChainLoop)?;
                fast = match self.next_cluster(fast)? {
                    Some(next) => next,
                    None => return Ok(()),
                };
            }
            if slow == fast {
                return Err(Error::ChainLoop);
            }
        }
    }

    /// The next cluster of a chain, or `None` at its end.
    fn next_cluster(&self, cluster: u32) -> Result<Option<u32>, Error> {
        let value = self.fat_entry(cluster).ok_or(Error::ChainLoop)?;
        if value >= FAT_EOC {
            return Ok(None);
        }
        if value <= 1 || value == FAT_BAD || value >= self.cluster_count + 2 {
            return Err(Error::ChainLoop);
        }
        Ok(Some(value))
    }

    /// The FAT's next-cluster value, if the cluster is inside the volume.
    fn fat_entry(&self, cluster: u32) -> Option<u32> {
        if cluster < 2 || cluster >= self.cluster_count + 2 {
            return None;
        }
        let index = (cluster as usize) * 4;
        let bytes = self.fat.get(index..index + 4)?;
        Some(le32(bytes) & FAT_MASK)
    }
}

/// Parses a directory's bytes into entries.
fn parse_directory(data: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut entries = Vec::new();
    let mut long: Vec<(u8, u8, String)> = Vec::new();
    let mut index = 0usize;
    while index + 32 <= data.len() {
        let item = &data[index..index + 32];
        index += 32;
        if item[0] == 0 {
            break;
        }
        if item[0] == 0xE5 {
            long.clear();
            continue;
        }
        let attributes = item[11];
        if attributes & 0x0F == 0x0F {
            // A long-name slot: sequence, 13 UTF-16 units, checksum.
            let sequence = item[0] & 0x1F;
            if sequence == 0 {
                long.clear();
                continue;
            }
            let mut text = String::new();
            // Thirteen units, in the three runs FAT scatters them across.
            'slots: for (offset, count) in [(1usize, 5usize), (14, 6), (28, 2)] {
                for slot in 0..count {
                    let at = offset + slot * 2;
                    let value = le16(&item[at..at + 2]);
                    if value == 0 || value == 0xFFFF {
                        break 'slots;
                    }
                    if let Some(ch) = char::from_u32(u32::from(value)) {
                        text.push(ch);
                    }
                }
            }
            long.push((sequence, item[13], text));
            continue;
        }
        if attributes & 0x08 != 0 {
            long.clear();
            continue;
        }
        let mut name = short_name(item);
        if name == "." || name == ".." {
            long.clear();
            continue;
        }
        if !long.is_empty() {
            // A long name belongs to this entry only when every one of its
            // slots carries the checksum of this 8.3 name.
            let checksum = name_checksum(item);
            if long.iter().all(|slot| slot.1 == checksum) {
                long.sort_by_key(|slot| slot.0);
                let mut assembled = String::new();
                for (position, slot) in long.iter().enumerate() {
                    if usize::from(slot.0) != position + 1 {
                        assembled.clear();
                        break;
                    }
                    assembled.push_str(&slot.2);
                }
                if !assembled.is_empty() {
                    name = assembled;
                }
            }
            long.clear();
        }
        let cluster = (u32::from(le16(&item[20..22])) << 16) | u32::from(le16(&item[26..28]));
        entries.push(Entry {
            name,
            attributes,
            size: le32(&item[28..32]),
            cluster,
        });
    }
    Ok(entries)
}

/// A short 8.3 name: eight bytes of base, three of extension, space-padded.
fn short_name(item: &[u8]) -> String {
    let mut name: String = item[..8]
        .iter()
        .take_while(|byte| **byte != b' ')
        .map(|byte| char::from(*byte))
        .collect();
    let extension: String = item[8..11]
        .iter()
        .take_while(|byte| **byte != b' ')
        .map(|byte| char::from(*byte))
        .collect();
    if !extension.is_empty() {
        name.push('.');
        name.push_str(&extension);
    }
    name
}

/// The checksum FAT requires of an 8.3 name.
fn name_checksum(item: &[u8]) -> u8 {
    let mut sum = 0u8;
    for byte in &item[..11] {
        sum = sum.rotate_right(1).wrapping_add(*byte);
    }
    sum
}

fn le16(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn le32(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

mod write;

#[cfg(test)]
mod tests;
