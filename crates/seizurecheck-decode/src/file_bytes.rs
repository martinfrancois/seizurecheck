//! Numbers and bytes read from a file by the readers of what a container states, and what they
//! find contradicts the file.

use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;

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

/// Where the 4 bytes `wanted` first come inside the bytes `within`.
pub(crate) fn position_of<R: Read + Seek>(
    file: &mut R,
    within: Range<u64>,
    wanted: [u8; 4],
) -> io::Result<Option<u64>> {
    const AT_ONCE: u64 = 1 << 16;

    let mut at = within.start;
    while at < within.end {
        // The 3 bytes more hold the rest of a match that starts in the last of the others.
        let length = (AT_ONCE + 3).min(within.end - at);
        let bytes = bytes_at(file, at, usize::try_from(length).unwrap_or(usize::MAX))?;
        if let Some(found) = bytes.windows(4).position(|bytes| bytes == wanted) {
            return Ok(Some(at + found as u64));
        }
        at += AT_ONCE;
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::position_of;

    #[test]
    fn four_bytes_are_found_wherever_they_start() {
        const CHUNK: usize = 1 << 16;

        for at in [0, 1, CHUNK - 4, CHUNK - 3, CHUNK - 1, CHUNK, 2 * CHUNK - 2] {
            let mut bytes = vec![0; at];
            bytes.extend(b"moof");
            let end = bytes.len() as u64;
            let found = |within| position_of(&mut Cursor::new(&bytes), within, *b"moof").unwrap();
            assert_eq!(found(0..end), Some(at as u64));
            assert_eq!(found(at as u64..end), Some(at as u64));
            // Not where the range cuts them.
            assert_eq!(found(0..end - 1), None);
            assert_eq!(found(at as u64 + 1..end), None);
        }
        assert_eq!(
            position_of(&mut Cursor::new([0; 3]), 0..3, *b"moof").unwrap(),
            None
        );
    }
}
