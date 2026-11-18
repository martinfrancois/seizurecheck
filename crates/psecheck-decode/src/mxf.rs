//! Check the footer location independently of FFmpeg's index recovery.
//! Why: `docs/adr/0242-mxf-stated-footers-must-fit-the-file.md`.

use std::io::{self, Read, Seek};

use crate::file_bytes::bytes_at;
use crate::stated_length::Statement;

const PARTITION: [u8; 13] = [6, 14, 43, 52, 2, 5, 1, 1, 13, 1, 2, 1, 1];
// Match FFmpeg's tolerant bound, one byte beyond the standard's 65,535-byte run-in.
const MAX_RUN_IN: usize = 65_536;

pub(crate) fn statement<R: Read + Seek>(
    file: &mut R,
    length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    let prefix = bytes_at(file, 0, MAX_RUN_IN + 16)?;
    let Some(run_in) = prefix.windows(16).position(|key| is_partition(key, 2)) else {
        return Ok(Statement::Unchecked);
    };
    let run_in = run_in as u64;
    let Some(header) = partition(file, run_in, length, 2)? else {
        return Ok(Statement::Short(format!(
            "cannot read MXF header at byte \"{run_in}\": expected a whole partition pack"
        )));
    };
    let footer = header.footer;
    if footer == 0 {
        return Ok(Statement::Unstated);
    }
    if let Some(at) = run_in.checked_add(footer)
        && let Some(pack) = partition(file, at, length, 4)?
        && pack.this == footer
    {
        return Ok(Statement::Whole);
    }
    Ok(Statement::Short(format!(
        "cannot read MXF footer at offset \"{footer}\": expected a whole footer partition \
         after the {run_in}-byte run-in within the {length}-byte file"
    )))
}

struct Partition {
    this: u64,
    footer: u64,
}

fn is_partition(key: &[u8], kind: u8) -> bool {
    key.len() >= 16
        && key[..13] == PARTITION
        && key[13] == kind
        && (1..=4).contains(&key[14])
        && key[15] == 0
}

/// Read only the fixed fields; the BER length bounds the whole pack without allocating it.
fn partition<R: Read + Seek>(
    file: &mut R,
    at: u64,
    length: u64,
    kind: u8,
) -> io::Result<Option<Partition>> {
    if at >= length {
        return Ok(None);
    }
    let bytes = bytes_at(file, at, 25)?;
    if bytes.len() < 17 || !is_partition(&bytes, kind) {
        return Ok(None);
    }
    let first = bytes[16];
    let (body_size, header_size) = if first < 128 {
        (u64::from(first), 17)
    } else {
        let count = usize::from(first & 127);
        if !(1..=8).contains(&count) || bytes.len() < 17 + count {
            return Ok(None);
        }
        let size = bytes[17..17 + count]
            .iter()
            .fold(0u64, |size, byte| (size << 8) | u64::from(*byte));
        (size, 17 + count as u64)
    };
    let Some(body) = at.checked_add(header_size) else {
        return Ok(None);
    };
    if body > length || body_size < 88 || body_size > length - body {
        return Ok(None);
    }
    let fields = bytes_at(file, body, 32)?;
    let field = |start| {
        fields
            .get(start..start + 8)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u64::from_be_bytes)
    };
    Ok(field(8)
        .zip(field(24))
        .map(|(this, footer)| Partition { this, footer }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn pack(kind: u8, this: u64, footer: u64) -> Vec<u8> {
        let mut bytes = PARTITION.to_vec();
        bytes.extend([kind, 4, 0, 88]);
        bytes.resize(17 + 88, 0);
        bytes[25..33].copy_from_slice(&this.to_be_bytes());
        bytes[41..49].copy_from_slice(&footer.to_be_bytes());
        bytes
    }

    fn read(bytes: Vec<u8>) -> Statement {
        let length = bytes.len() as u64;
        statement(&mut Cursor::new(bytes), length, 0).unwrap()
    }

    #[test]
    fn footer_offsets_are_relative_to_the_header_after_run_in() {
        for run_in in [0, 1, 511, MAX_RUN_IN] {
            let mut bytes = vec![0; run_in];
            bytes.extend(pack(2, 0, 105));
            bytes.extend(pack(4, 105, 105));
            assert_eq!(read(bytes.clone()), Statement::Whole);
            bytes.pop();
            assert!(matches!(read(bytes), Statement::Short(_)));
        }
    }

    #[test]
    fn missing_or_wrong_footer_is_damage() {
        for footer in [105, 106, u64::MAX] {
            assert!(matches!(read(pack(2, 0, footer)), Statement::Short(_)));
        }
        for (kind, this) in [(2, 105), (3, 105), (4, 0)] {
            let bytes = [pack(2, 0, 105), pack(kind, this, 105)].concat();
            assert!(matches!(read(bytes), Statement::Short(_)));
        }
    }

    #[test]
    fn zero_footer_is_unstated_and_unrecognized_input_is_unchecked() {
        assert_eq!(read(pack(2, 0, 0)), Statement::Unstated);
        assert_eq!(read(vec![0; 20]), Statement::Unchecked);
    }

    #[test]
    fn invalid_ber_lengths_do_not_allocate_or_seek_past_the_file() {
        for size in [0, 87, 128, 137, 255] {
            let mut bytes = pack(2, 0, 105);
            bytes[16] = size;
            assert!(matches!(read(bytes), Statement::Short(_)));
        }
        let mut bytes = pack(2, 0, 105);
        bytes[16] = 136;
        bytes[17..25].fill(255);
        assert!(matches!(read(bytes), Statement::Short(_)));
    }
}
