//! Numbers and bytes read from a file by the readers of what a container states, and what they
//! find contradicts the file.

use std::io::{self, Read, Seek, SeekFrom};

/// Reads a little-endian number of 4 bytes at `at` in `bytes`.
pub(crate) fn le32(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes(field.try_into().ok()?))
}

/// Reads a little-endian number of 8 bytes at `at` in `bytes`.
pub(crate) fn le64(bytes: &[u8], at: usize) -> Option<u64> {
    let field = bytes.get(at..at + 8)?;
    Some(u64::from_le_bytes(field.try_into().ok()?))
}

/// Reads `length` bytes at `at`, fewer where the file ends first.
pub(crate) fn bytes_at<R: Read + Seek>(
    file: &mut R,
    at: u64,
    length: usize,
) -> io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::with_capacity(length);
    file.take(length as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}
