//! Writing to the card: create, replace, rename, free.
//!
//! Only a device that can be written is offered these methods, so a card
//! mounted read-only cannot be changed by a caller that forgot which one it
//! had. What is supported is a **file** in an **existing** directory, under
//! a name FAT's 8.3 field can spell: directory creation and long-name
//! *writing* are the next step, and long-name *reading* is complete.
//!
//! # Ordering
//!
//! A write puts the data on disk and links it in the FAT **before** the
//! directory entry names it, so an interrupted write leaves free clusters,
//! not a file pointing at garbage. A replacement writes its entry into the
//! slot the file already holds — the data is unnamed at no instant, and a
//! reader that saves the same file every page turn does not consume a
//! directory slot each time. A new file takes a deleted slot when there is
//! one.
//!
//! A **file** and a **directory** can share a name, and they must not share a
//! slot: writing a file over a directory's entry would turn the directory's
//! cluster chain loose. So the name of a directory cannot be taken by a file,
//! and a directory cannot be removed or renamed *as* a file.
//!
//! # Failure model
//!
//! A write to the card can fail in the middle of an operation. What each
//! failure leaves behind, and what the volume promises afterwards:
//!
//! - A single device write either applies completely or not at all; that
//!   is the device contract, and the volume's guarantees extend no
//!   further. A write_file spanning many device writes is **not** atomic:
//!   the card can hold any prefix of it.
//! - flush succeeding means every byte written before it reached the
//!   media; a failed flush leaves their fate unknown.
//! - write_file puts the data on disk and links the FAT **before** the
//!   directory entry names it, so a failure in that order never leaves a
//!   file pointing at garbage. Each point of failure leaves the card:
//!   - inside allocate, the FAT's copies can diverge — one claims a
//!     cluster the other still calls free. A remount reads copy zero and
//!     trusts it: the cluster stays claimed, the volume keeps working with
//!     it leaked. That is the recovery limit; there is no whole-volume
//!     journal to roll back to.
//!   - during the data write, the chain is released again: the card
//!     returns to "no file", with the free space it had before.
//!   - during the directory write, the new chain stays claimed and
//!     unnamed: leaked, while a replaced file's old entry is untouched.
//!   - during the old chain's cleanup, the old chain stays linked and
//!     leaked beside a complete, named new file.
//!   - at flush, on a RAM device nothing more was pending; on a card the
//!     remount is what tells "saved" from "not saved".
//! - After any of these the volume **refuses further writes**
//!   ([Error::Poisoned]): its FAT cache may no longer match the card, and
//!   writing through it would compound the divergence. The only safe
//!   resumption is a fresh mount — it re-reads the FAT the card actually
//!   holds, whatever the failure left there.

use super::*;

impl<D: WritableBlockDevice> Fat32<D> {
    /// Writes a file into an existing directory, creating or replacing it.
    ///
    /// A device failure is not a save: the volume marks itself
    /// indeterminate and refuses further writes until it is mounted again
    /// (the failure model above).
    pub fn write_file(&mut self, path: &str, bytes: &[u8]) -> Result<(), Error> {
        if self.dirty {
            return Err(Error::Poisoned);
        }
        match self.write_file_inner(path, bytes) {
            Ok(()) => Ok(()),
            Err(error) => {
                if error == Error::Device {
                    self.dirty = true;
                }
                Err(error)
            }
        }
    }

    fn write_file_inner(&mut self, path: &str, bytes: &[u8]) -> Result<(), Error> {
        if bytes.len() > MAX_FILE_BYTES as usize {
            return Err(Error::TooLarge);
        }
        let (directory, name) = self.parent_of(path)?;
        let short = eight_three(&name).ok_or(Error::BadName)?;
        let listing = self.read_chain(directory, MAX_DIR_BYTES)?;
        // A directory is not a file: the name it holds cannot be taken, and
        // its slot cannot be written over.
        if let Some((_, _, attributes)) = find_entry(&listing, &short)
            && attributes & 0x10 != 0
        {
            return Err(Error::Exists);
        }
        let old = existing_file(&listing, &short);
        // A replacement goes into the slot the file already has; a new file
        // takes a deleted slot if there is one. Without that, every save
        // would leave a deleted entry behind and a small volume would run
        // out of directory slots long before it ran out of room.
        let slot = match old {
            Some((slot, _)) => slot,
            None => free_slot(&listing).ok_or(Error::NoSpace)?,
        };

        let chain = self.allocate(bytes.len())?;
        if let Err(error) = self.write_chain(&chain, bytes) {
            self.release(&chain);
            return Err(error);
        }
        let first = chain.first().copied().unwrap_or(0);
        let entry = directory_entry(&short, 0x20, first, bytes.len() as u32);
        self.write_slot(directory, slot, &entry)?;

        // The entry now names the new chain, so the old one can go. When the
        // slot was reused, the old entry was overwritten by the new one, and
        // the deletion below is skipped — there is nothing left to delete.
        if let Some((old_slot, old_cluster)) = old {
            if old_slot != slot {
                self.mark_deleted(directory, old_slot)?;
            }
            self.free_chain(old_cluster)?;
        }
        self.device.flush().map_err(|_| Error::Device)?;
        Ok(())
    }

    /// Removes a file by name.
    ///
    /// A device failure marks the volume indeterminate, as in
    /// [Self::write_file].
    pub fn remove_file(&mut self, path: &str) -> Result<(), Error> {
        if self.dirty {
            return Err(Error::Poisoned);
        }
        match self.remove_file_inner(path) {
            Ok(()) => Ok(()),
            Err(error) => {
                if error == Error::Device {
                    self.dirty = true;
                }
                Err(error)
            }
        }
    }

    fn remove_file_inner(&mut self, path: &str) -> Result<(), Error> {
        let (directory, name) = self.parent_of(path)?;
        let short = eight_three(&name).ok_or(Error::BadName)?;
        let listing = self.read_chain(directory, MAX_DIR_BYTES)?;
        let (slot, cluster) = existing_file(&listing, &short).ok_or(Error::NotFound)?;
        self.mark_deleted(directory, slot)?;
        self.free_chain(cluster)?;
        self.device.flush().map_err(|_| Error::Device)?;
        Ok(())
    }

    /// Renames a file within its directory.
    ///
    /// The name is rewritten in place, so the data keeps its clusters and is
    /// never unnamed — a cut leaves the old name or the new one, not a hole.
    /// A device failure marks the volume indeterminate, as in
    /// [Self::write_file].
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        if self.dirty {
            return Err(Error::Poisoned);
        }
        match self.rename_inner(from, to) {
            Ok(()) => Ok(()),
            Err(error) => {
                if error == Error::Device {
                    self.dirty = true;
                }
                Err(error)
            }
        }
    }

    fn rename_inner(&mut self, from: &str, to: &str) -> Result<(), Error> {
        let (from_directory, from_name) = self.parent_of(from)?;
        let (to_directory, to_name) = self.parent_of(to)?;
        if from_directory != to_directory {
            return Err(Error::NotFound);
        }
        let from_short = eight_three(&from_name).ok_or(Error::BadName)?;
        let to_short = eight_three(&to_name).ok_or(Error::BadName)?;
        let listing = self.read_chain(from_directory, MAX_DIR_BYTES)?;
        let (slot, _) = existing_file(&listing, &from_short).ok_or(Error::NotFound)?;
        if find_entry(&listing, &to_short).is_some() {
            return Err(Error::Exists);
        }
        let offset = self.slot_offset(from_directory, slot)?;
        self.device
            .write(offset, &to_short)
            .map_err(|_| Error::Device)?;
        self.device.flush().map_err(|_| Error::Device)?;
        Ok(())
    }

    /// The directory a path names a file in, and the file's name.
    fn parent_of(&mut self, path: &str) -> Result<(u32, String), Error> {
        let trimmed = path.trim_matches('/');
        let (directory, name) = match trimmed.rsplit_once('/') {
            Some((directory, name)) => (directory, name),
            None => ("", trimmed),
        };
        if name.is_empty() {
            return Err(Error::NotFound);
        }
        let cluster = if directory.is_empty() {
            self.root_cluster
        } else {
            let entry = self.open(directory)?;
            if !entry.is_dir() {
                return Err(Error::NotFound);
            }
            entry.cluster
        };
        Ok((cluster, String::from(name)))
    }

    /// Reserves a chain long enough for the given number of bytes.
    fn allocate(&mut self, bytes: usize) -> Result<Vec<u32>, Error> {
        let per_cluster = self.bytes_per_cluster as usize;
        let needed = if bytes == 0 {
            0
        } else {
            bytes.div_ceil(per_cluster)
        };
        let mut chain: Vec<u32> = Vec::with_capacity(needed);
        let mut cluster = 2;
        while chain.len() < needed && cluster < self.cluster_count + 2 {
            if self.fat_entry(cluster) == Some(0) {
                chain.push(cluster);
            }
            cluster += 1;
        }
        if chain.len() < needed {
            return Err(Error::NoSpace);
        }
        for index in 0..chain.len() {
            let value = match chain.get(index + 1) {
                Some(next) => *next,
                None => 0x0FFF_FFFF,
            };
            self.set_fat_entry(chain[index], value)?;
        }
        Ok(chain)
    }

    /// Writes the bytes across the chain, cluster by cluster.
    fn write_chain(&mut self, chain: &[u32], bytes: &[u8]) -> Result<(), Error> {
        let per_cluster = self.bytes_per_cluster as usize;
        for (index, cluster) in chain.iter().enumerate() {
            let start = index * per_cluster;
            let take = (bytes.len() - start).min(per_cluster);
            let offset = self.cluster_offset(*cluster)?;
            self.device
                .write(offset, &bytes[start..start + take])
                .map_err(|_| Error::Device)?;
        }
        Ok(())
    }

    /// Frees every cluster of a chain.
    fn free_chain(&mut self, start: u32) -> Result<(), Error> {
        let mut cluster = start;
        let mut visited = 0;
        while (2..FAT_EOC).contains(&cluster) && visited <= self.cluster_count {
            let next = self.fat_entry(cluster);
            self.set_fat_entry(cluster, 0)?;
            visited += 1;
            match next {
                Some(value) if (2..FAT_EOC).contains(&value) => cluster = value,
                _ => break,
            }
        }
        Ok(())
    }

    /// Hands a chain back to the free pool, ignoring the cleanup's own
    /// failures: the caller is already on the error path, and a second
    /// failure here must not hide the first. The clusters this leaves
    /// claimed are the documented limit of a mid-write recovery.
    fn release(&mut self, chain: &[u32]) {
        for cluster in chain {
            let _ = self.set_fat_entry(*cluster, 0);
        }
    }

    /// Writes one FAT entry, into memory and into every copy on the card.
    fn set_fat_entry(&mut self, cluster: u32, value: u32) -> Result<(), Error> {
        let index = cluster as usize * 4;
        if index + 4 > self.fat.len() {
            return Err(Error::NoSpace);
        }
        let bytes = (value & FAT_MASK).to_le_bytes();
        self.fat[index..index + 4].copy_from_slice(&bytes);
        for copy in 0..self.fat_count {
            let offset =
                self.fat_start + u64::from(copy) * u64::from(self.fat_bytes as u32) + index as u64;
            self.device
                .write(offset, &bytes)
                .map_err(|_| Error::Device)?;
        }
        Ok(())
    }

    /// Marks a directory entry deleted.
    fn mark_deleted(&mut self, directory: u32, slot: usize) -> Result<(), Error> {
        let offset = self.slot_offset(directory, slot)?;
        self.device
            .write(offset, &[0xE5])
            .map_err(|_| Error::Device)
    }

    /// Writes a 32-byte entry into a directory slot.
    fn write_slot(&mut self, directory: u32, slot: usize, entry: &[u8; 32]) -> Result<(), Error> {
        let offset = self.slot_offset(directory, slot)?;
        self.device.write(offset, entry).map_err(|_| Error::Device)
    }

    /// Where a directory slot lives on the card.
    fn slot_offset(&self, directory: u32, slot: usize) -> Result<u64, Error> {
        let slots_per_cluster = (self.bytes_per_cluster / 32) as usize;
        if slots_per_cluster == 0 {
            return Err(Error::BadGeometry);
        }
        let mut cluster = directory;
        for _ in 0..(slot / slots_per_cluster) {
            cluster = self.next_cluster(cluster)?.ok_or(Error::NoSpace)?;
        }
        let within = (slot % slots_per_cluster) as u64 * 32;
        Ok(self.cluster_offset(cluster)? + within)
    }

    fn cluster_offset(&self, cluster: u32) -> Result<u64, Error> {
        self.data_offset
            .checked_add(u64::from(cluster - 2) * u64::from(self.bytes_per_cluster))
            .ok_or(Error::ChainLoop)
    }
}

/// The 8.3 field a name spells, or None when it needs a long name.
fn eight_three(name: &str) -> Option<[u8; 11]> {
    let (base, extension) = match name.split_once('.') {
        Some((base, extension)) => (base, extension),
        None => (name, ""),
    };
    if base.is_empty() || base.len() > 8 || extension.len() > 3 {
        return None;
    }
    let mut short = [b' '; 11];
    for (index, byte) in base.bytes().enumerate() {
        if !allowed(byte) {
            return None;
        }
        short[index] = byte.to_ascii_uppercase();
    }
    for (index, byte) in extension.bytes().enumerate() {
        if !allowed(byte) {
            return None;
        }
        short[8 + index] = byte.to_ascii_uppercase();
    }
    Some(short)
}

fn allowed(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'~' | b'$' | b'!' | b'#' | b'&')
}

/// An existing entry with this 8.3 name: its slot, its first cluster, its
/// attributes.
///
/// A caller has to know **what** the entry is before writing over it: a file
/// and a directory can share a name, and a file must not take a directory's
/// slot — that would turn the directory's cluster chain loose.
///
/// A directory ends at its first `0x00` slot. Nothing behind that slot is
/// part of the directory: an entry there is invisible to readers, so it
/// must not be found, replaced or removed either.
fn find_entry(listing: &[u8], short: &[u8; 11]) -> Option<(usize, u32, u8)> {
    for index in 0..listing.len() / 32 {
        let item = &listing[index * 32..index * 32 + 32];
        if item[0] == 0x00 {
            break;
        }
        let attributes = item[11];
        let is_deleted = item[0] == 0xE5;
        if is_deleted || attributes & 0x0F == 0x0F || attributes & 0x08 != 0 {
            continue;
        }
        if item[..11].eq_ignore_ascii_case(short) {
            let cluster = (u32::from(le16(&item[20..22])) << 16) | u32::from(le16(&item[26..28]));
            return Some((index, cluster, attributes));
        }
    }
    None
}

/// The entry of an existing **file** with this name.
fn existing_file(listing: &[u8], short: &[u8; 11]) -> Option<(usize, u32)> {
    match find_entry(listing, short) {
        Some((slot, cluster, attributes)) if attributes & 0x10 == 0 => Some((slot, cluster)),
        _ => None,
    }
}

/// The first slot that can name a new entry: a deleted entry before the
/// terminator, or the terminator itself — but only while nothing lives
/// behind it. Taking a slot whose tail still holds entries would put the
/// new file in front of a directory the readers cannot see it in.
fn free_slot(listing: &[u8]) -> Option<usize> {
    for index in 0..listing.len() / 32 {
        let first = listing[index * 32];
        if first == 0xE5 {
            return Some(index);
        }
        if first == 0x00 {
            let tail_is_empty = listing[index * 32 + 32..].iter().all(|byte| *byte == 0);
            return tail_is_empty.then_some(index);
        }
    }
    None
}

fn directory_entry(short: &[u8; 11], attributes: u8, cluster: u32, size: u32) -> [u8; 32] {
    let mut entry = [0u8; 32];
    entry[..11].copy_from_slice(short);
    entry[11] = attributes;
    entry[20..22].copy_from_slice(&((cluster >> 16) as u16).to_le_bytes());
    entry[26..28].copy_from_slice(&(cluster as u16).to_le_bytes());
    entry[28..32].copy_from_slice(&size.to_le_bytes());
    entry
}
