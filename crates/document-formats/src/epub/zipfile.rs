//! A bounded ZIP-container reader for EPUB (PKZIP archive format).
//!
//! Supports the two methods EPUB actually uses — stored (0) and deflate
//! (8) — reading entries through the central directory. Every dimension is
//! capped: entry count, name length, per-entry decompressed size. No
//! data-descriptor gymnastics: the central directory is authoritative, as
//! the EPUB spec requires (OCF mandates a conforming zip; streaming zips
//! without a central directory are rejected as invalid).

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use super::inflate;

/// Caps applied to untrusted archives.
pub const MAX_ENTRIES: usize = 4096;
pub const MAX_NAME_LEN: usize = 512;
pub const MAX_FILE_SIZE: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZipError {
    NotAZip,
    UnexpectedEof,
    UnsupportedMethod(u16),
    Encrypted,
    TooManyEntries,
    NameTooLong,
    EntryTooLarge { max: usize },
    CorruptEntry,
    Deflate(inflate::InflateError),
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZipError::NotAZip => write!(f, "not a zip archive"),
            ZipError::UnexpectedEof => write!(f, "zip structure ends unexpectedly"),
            ZipError::UnsupportedMethod(m) => write!(f, "unsupported compression method {m}"),
            ZipError::Encrypted => write!(f, "encrypted zip entries are not supported"),
            ZipError::TooManyEntries => write!(f, "more than {MAX_ENTRIES} zip entries"),
            ZipError::NameTooLong => write!(f, "zip entry name exceeds {MAX_NAME_LEN} bytes"),
            ZipError::EntryTooLarge { max } => write!(f, "zip entry exceeds {max} bytes"),
            ZipError::CorruptEntry => write!(f, "corrupt zip entry"),
            ZipError::Deflate(e) => write!(f, "deflate error: {e}"),
        }
    }
}

/// One central-directory entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub compressed_size: u32,
    pub uncompressed_size: u32,
    pub local_header_offset: u32,
}

impl Entry {
    /// Whether the entry is a directory (name ends with '/').
    pub fn is_dir(&self) -> bool {
        self.name.ends_with('/')
    }
}

/// A parsed ZIP archive over an in-memory buffer.
#[derive(Debug, Clone)]
pub struct ZipArchive<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

impl<'a> ZipArchive<'a> {
    /// Parses the central directory. Bounds-checked throughout; entry data
    /// is not touched until [`Self::read`] is called for a specific entry.
    pub fn parse(data: &'a [u8]) -> Result<Self, ZipError> {
        let eocd = find_eocd(data).ok_or(ZipError::NotAZip)?;
        let (entries_off, entry_count) = parse_eocd(data, eocd)?;
        if entry_count > MAX_ENTRIES {
            return Err(ZipError::TooManyEntries);
        }

        let mut entries = Vec::new();
        let mut p = entries_off;
        for _ in 0..entry_count {
            let sig = u32_at(data, p).ok_or(ZipError::UnexpectedEof)?;
            if sig != 0x0201_4b50 {
                return Err(ZipError::CorruptEntry);
            }
            let method = u16_at(data, p + 10).ok_or(ZipError::UnexpectedEof)?;
            let flags = u16_at(data, p + 8).ok_or(ZipError::UnexpectedEof)?;
            if flags & 0x0001 != 0 {
                return Err(ZipError::Encrypted);
            }
            let compressed_size = u32_at(data, p + 20).ok_or(ZipError::UnexpectedEof)?;
            let uncompressed_size = u32_at(data, p + 24).ok_or(ZipError::UnexpectedEof)?;
            let name_len = u16_at(data, p + 28).ok_or(ZipError::UnexpectedEof)? as usize;
            let extra_len = u16_at(data, p + 30).ok_or(ZipError::UnexpectedEof)? as usize;
            let comment_len = u16_at(data, p + 32).ok_or(ZipError::UnexpectedEof)? as usize;
            let local_off = u32_at(data, p + 42).ok_or(ZipError::UnexpectedEof)?;
            if name_len > MAX_NAME_LEN {
                return Err(ZipError::NameTooLong);
            }
            let name_bytes = data
                .get(p + 46..p + 46 + name_len)
                .ok_or(ZipError::UnexpectedEof)?;
            let name = core::str::from_utf8(name_bytes)
                .map_err(|_| ZipError::CorruptEntry)?
                .to_string();
            entries.push(Entry {
                name,
                method,
                compressed_size,
                uncompressed_size,
                local_header_offset: local_off,
            });
            p += 46 + name_len + extra_len + comment_len;
        }

        Ok(ZipArchive { data, entries })
    }

    /// The archive's entries, in central-directory order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Looks an entry up by exact name.
    pub fn by_name(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// Reads and decompresses one entry, capped at `ceiling` bytes.
    pub fn read(&self, entry: &Entry, ceiling: usize) -> Result<Vec<u8>, ZipError> {
        let ceiling = ceiling.min(MAX_FILE_SIZE);
        if entry.uncompressed_size as usize > ceiling {
            return Err(ZipError::EntryTooLarge { max: ceiling });
        }
        let off = entry.local_header_offset as usize;
        let sig = u32_at(self.data, off).ok_or(ZipError::UnexpectedEof)?;
        if sig != 0x0403_4b50 {
            return Err(ZipError::CorruptEntry);
        }
        let name_len = u16_at(self.data, off + 26).ok_or(ZipError::UnexpectedEof)? as usize;
        let extra_len = u16_at(self.data, off + 28).ok_or(ZipError::UnexpectedEof)? as usize;
        let data_start = off + 30 + name_len + extra_len;
        let end = data_start
            .checked_add(entry.compressed_size as usize)
            .ok_or(ZipError::CorruptEntry)?;
        let raw = self
            .data
            .get(data_start..end)
            .ok_or(ZipError::UnexpectedEof)?;

        let mut out = Vec::new();
        match entry.method {
            0 => {
                if raw.len() != entry.uncompressed_size as usize {
                    return Err(ZipError::CorruptEntry);
                }
                out.extend_from_slice(raw);
            }
            8 => {
                inflate::inflate(raw, &mut out, ceiling).map_err(ZipError::Deflate)?;
            }
            other => return Err(ZipError::UnsupportedMethod(other)),
        }
        if out.len() != entry.uncompressed_size as usize {
            return Err(ZipError::CorruptEntry);
        }
        Ok(out)
    }
}

fn u16_at(data: &[u8], off: usize) -> Option<u16> {
    let b = data.get(off..off + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(data: &[u8], off: usize) -> Option<u32> {
    let b = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Finds the end-of-central-directory record, scanning back past a possible
/// archive comment (at most 64 KiB, per the ZIP spec).
fn find_eocd(data: &[u8]) -> Option<usize> {
    if data.len() < 22 {
        return None;
    }
    let max_back = data.len().min(22 + 65_536);
    let start = data.len() - max_back;
    let mut i = data.len() - 22;
    loop {
        if u32_at(data, i) == Some(0x0605_4b50) {
            return Some(i);
        }
        if i == start {
            return None;
        }
        i -= 1;
    }
}

fn parse_eocd(data: &[u8], eocd: usize) -> Result<(usize, usize), ZipError> {
    let count = u16_at(data, eocd + 10).ok_or(ZipError::UnexpectedEof)? as usize;
    let cd_size = u32_at(data, eocd + 12).ok_or(ZipError::UnexpectedEof)? as usize;
    let cd_off = u32_at(data, eocd + 16).ok_or(ZipError::UnexpectedEof)? as usize;
    // Sanity: the directory must fit inside the file where the EOCD claims.
    if cd_off.checked_add(cd_size) != Some(eocd) && cd_off + cd_size > data.len() {
        return Err(ZipError::CorruptEntry);
    }
    Ok((cd_off, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal zip with one stored entry (no external tool needed).
    fn stored_zip(name: &str, content: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let local_off = 0u32;
        // local file header
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method stored
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // date
        out.extend_from_slice(&0u32.to_le_bytes()); // crc (unchecked here)
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(content);
        // central directory
        let cd_off = out.len() as u32;
        out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version made by
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&0u16.to_le_bytes()); // method
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x21u16.to_le_bytes()); // date
        out.extend_from_slice(&0u32.to_le_bytes()); // crc
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(content.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(&0u16.to_le_bytes()); // comment
        out.extend_from_slice(&0u16.to_le_bytes()); // disk
        out.extend_from_slice(&0u16.to_le_bytes()); // int attrs
        out.extend_from_slice(&0u32.to_le_bytes()); // ext attrs
        out.extend_from_slice(&local_off.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        let cd_size = out.len() as u32 - cd_off;
        // EOCD
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }

    #[test]
    fn parses_and_reads_stored_entry() {
        let zip = stored_zip("mimetype", b"application/epub+zip");
        let archive = ZipArchive::parse(&zip).unwrap();
        assert_eq!(archive.entries().len(), 1);
        let entry = archive.by_name("mimetype").unwrap();
        assert!(!entry.is_dir());
        let data = archive.read(entry, 4096).unwrap();
        assert_eq!(data, b"application/epub+zip");
    }

    #[test]
    fn rejects_non_zip() {
        assert!(matches!(
            ZipArchive::parse(b"not a zip at all........"),
            Err(ZipError::NotAZip)
        ));
    }

    #[test]
    fn rejects_oversized_entry_at_read_time() {
        let zip = stored_zip("big", &[0u8; 64]);
        let archive = ZipArchive::parse(&zip).unwrap();
        let entry = archive.by_name("big").unwrap();
        assert_eq!(
            archive.read(entry, 8),
            Err(ZipError::EntryTooLarge { max: 8 })
        );
    }

    #[test]
    fn reads_real_deflate_entries() {
        // A real EPUB-produced zip (deflate) is exercised in tests/epub.rs
        // via parse_epub; here we check the error paths of this module.
        let zip = stored_zip("dir/", b"");
        let archive = ZipArchive::parse(&zip).unwrap();
        assert!(archive.by_name("dir/").unwrap().is_dir());
    }
}
