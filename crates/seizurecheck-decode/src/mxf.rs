//! Check the footer location independently of FFmpeg's index recovery, and where the file ends
//! inside an item after the last one FFmpeg read.
//! Why: `docs/adr/0242-mxf-stated-footers-must-fit-the-file.md` and
//! `docs/adr/0319-lengths-and-names-that-contradict-the-file-are-refused.md`.

use std::io::{self, Read, Seek};

use crate::file_bytes::bytes_at;
use crate::stated_length::Statement;

pub(crate) mod picture_descriptor;

const PARTITION: [u8; 13] = [6, 14, 43, 52, 2, 5, 1, 1, 13, 1, 2, 1, 1];
/// The first bytes of every key of an item, which FFmpeg looks for (`mxf_read_sync_klv` in
/// `libavformat/mxfdec.c`).
const KEY_START: [u8; 4] = [6, 14, 43, 52];
const KEY_LENGTH: u64 = 16;
// Match FFmpeg's tolerant bound, one byte beyond the standard's 65,535-byte run-in.
const MAX_RUN_IN: usize = 65_536;

pub(crate) fn statement<R: Read + Seek>(
    file: &mut R,
    length: u64,
    _stream: usize,
) -> io::Result<Statement> {
    let Some(run_in) = header_partition(file)? else {
        return Ok(Statement::Unchecked);
    };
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

/// The byte the header partition pack starts at, after a run-in, `None` where there is none.
fn header_partition<R: Read + Seek>(file: &mut R) -> io::Result<Option<u64>> {
    let prefix = bytes_at(file, 0, MAX_RUN_IN + 16)?;
    Ok(prefix
        .windows(16)
        .position(|key| is_partition(key, 2))
        .map(|run_in| run_in as u64))
}

/// Where the file contradicts the items that follow one another by their lengths from the item
/// FFmpeg read last, which starts at `from`, to the end of the file, in words: an item whose
/// length passes the end, which can hide the pictures after it, a key or length the file ends
/// inside, and a length FFmpeg does not read or reads as 0. FFmpeg ends its reading at each
/// without saying why. Bytes that start no key end the walk without a finding: FFmpeg looks for
/// the next key there, and seizurecheck does not follow it.
pub(crate) fn contradiction<R: Read + Seek>(
    file: &mut R,
    length: u64,
    from: u64,
) -> io::Result<Option<String>> {
    let mut at = from;
    while at < length {
        match item_at(file, length, at)? {
            Item::Next(next) => at = next,
            Item::Cut(found) | Item::Contradicts(found) => return Ok(Some(found)),
            Item::NoKey => return Ok(None),
        }
    }
    Ok(None)
}

/// That the file ends inside the item that starts at `at`, from which FFmpeg read a packet it
/// marks as corrupt, or inside its header, in words, or `None`.
pub(crate) fn ends_inside_the_item_at<R: Read + Seek>(
    file: &mut R,
    length: u64,
    at: u64,
) -> io::Result<Option<String>> {
    Ok(match item_at(file, length, at)? {
        Item::Cut(found) => Some(found),
        Item::Next(_) | Item::Contradicts(_) | Item::NoKey => None,
    })
}

/// What the bytes at a byte of an MXF file show.
enum Item {
    /// A whole item, followed by the next at this byte.
    Next(u64),
    /// An item or a header the file ends inside, in words.
    Cut(String),
    /// An item with a length FFmpeg does not read or reads as 0, in words.
    Contradicts(String),
    /// Bytes that start no key.
    NoKey,
}

fn item_at<R: Read + Seek>(file: &mut R, length: u64, at: u64) -> io::Result<Item> {
    // The key, and a length of up to 9 bytes, within the length taken, as the file may have
    // changed since.
    let wanted = usize::try_from(length.saturating_sub(at))
        .unwrap_or(usize::MAX)
        .min(25);
    let header = bytes_at(file, at, wanted)?;
    // A read that stops short shows the file has since shrunk and ends there.
    let length = if header.len() < wanted {
        at + header.len() as u64
    } else {
        length
    };
    if !header.starts_with(&KEY_START) {
        if !header.is_empty() && header.len() < KEY_START.len() && KEY_START.starts_with(&header) {
            return Ok(Item::Cut(ends_in_the_header(at, header.len())));
        }
        return Ok(Item::NoKey);
    }
    let (stated, size) = match ber_length(header.get(16..).unwrap_or_default()) {
        BerLength::Read { value, size } => (value, size),
        BerLength::Indefinite => {
            return Ok(Item::Contradicts(format!(
                "the MXF item at byte {at} gives no length, only the byte 0x80, which FFmpeg \
                 reads as 0"
            )));
        }
        BerLength::TooLong { count } => {
            return Ok(Item::Contradicts(format!(
                "the MXF item at byte {at} gives its length in {count} bytes, and FFmpeg reads \
                 at most 8"
            )));
        }
        BerLength::Cut => return Ok(Item::Cut(ends_in_the_header(at, header.len()))),
    };
    let data = at + KEY_LENGTH + size as u64;
    // The file may have grown since its length was taken.
    let held = length.saturating_sub(data);
    if stated > held {
        return Ok(Item::Cut(format!(
            "the file ends inside the MXF item at byte {at}, which states {stated} bytes and has \
             {held}"
        )));
    }
    Ok(Item::Next(data + stated))
}

fn ends_in_the_header(at: u64, held: usize) -> String {
    format!(
        "the file ends inside the header of the MXF item at byte {at}, after {held} bytes of its \
         key and length"
    )
}

/// A BER length at the start of some bytes, as FFmpeg reads it (`klv_decode_ber_length` in
/// `libavformat/mxfdec.c`).
#[derive(Debug, PartialEq, Eq)]
enum BerLength {
    /// The length, and how many bytes give it: below 0x80 the byte itself, else 0x80 plus the
    /// count of the bytes of the number, most significant first.
    Read { value: u64, size: usize },
    /// 0x80 alone, which BER uses for a length it does not give, and FFmpeg reads as 0.
    Indefinite,
    /// A count above 8, which FFmpeg refuses.
    TooLong { count: usize },
    /// The bytes end inside the length.
    Cut,
}

fn ber_length(bytes: &[u8]) -> BerLength {
    let Some(&first) = bytes.first() else {
        return BerLength::Cut;
    };
    if first < 128 {
        return BerLength::Read {
            value: u64::from(first),
            size: 1,
        };
    }
    let count = usize::from(first & 127);
    if count == 0 {
        return BerLength::Indefinite;
    }
    if count > 8 {
        return BerLength::TooLong { count };
    }
    match bytes.get(1..=count) {
        Some(number) => BerLength::Read {
            value: number
                .iter()
                .fold(0, |value, &byte| (value << 8) | u64::from(byte)),
            size: 1 + count,
        },
        None => BerLength::Cut,
    }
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
    // A pack states its length in the short form or in 1 to 8 bytes.
    let (body_size, header_size) = match ber_length(&bytes[16..]) {
        BerLength::Read { value, size } => (value, 16 + size as u64),
        _ => return Ok(None),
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

    /// An item with the key of a fill item, a length in the short form or in `count` bytes, and
    /// `data` bytes of data.
    fn item(length: u64, count: usize, data: usize) -> Vec<u8> {
        let mut bytes = vec![6, 14, 43, 52, 1, 1, 1, 2, 3, 1, 2, 16, 1, 0, 0, 0];
        if count == 0 {
            bytes.push(u8::try_from(length).unwrap());
        } else {
            bytes.push(0x80 | u8::try_from(count).unwrap());
            bytes.extend(&length.to_be_bytes()[8 - count..]);
        }
        bytes.resize(bytes.len() + data, 0);
        bytes
    }

    fn walked(bytes: &[u8], from: u64) -> Option<String> {
        let length = bytes.len() as u64;
        contradiction(&mut Cursor::new(bytes), length, from).unwrap()
    }

    fn cut_at(at: u64, stated: u64, held: u64) -> String {
        format!(
            "the file ends inside the MXF item at byte {at}, which states {stated} bytes and has \
             {held}"
        )
    }

    #[test]
    fn the_walk_follows_every_form_of_length_from_where_it_starts() {
        // Items of 22, 319 and 28 bytes, the last with a length of 3 in 8 bytes, and one cut
        // after them, at byte 369.
        let items = [item(5, 0, 5), item(300, 2, 300), item(3, 8, 3)].concat();
        assert_eq!(walked(&items, 0), None);
        let cut = [items.as_slice(), &item(9, 0, 4)].concat();
        assert_eq!(walked(&cut, 0), Some(cut_at(369, 9, 4)));
        // From the second item, and from a byte that starts no key, where the walk stops.
        assert_eq!(walked(&cut, 22), Some(cut_at(369, 9, 4)));
        assert_eq!(walked(&cut, 1), None);
        assert_eq!(walked(&[items.as_slice(), &[0; 30]].concat(), 0), None);
    }

    #[test]
    fn the_file_ending_inside_an_item_or_its_header_is_said_with_the_byte() {
        let first = item(5, 0, 5);
        let inside = |second: &[u8]| walked(&[first.as_slice(), second].concat(), 0);
        assert_eq!(inside(&item(300, 3, 299)), Some(cut_at(22, 300, 299)));
        // Every byte of the key and of a length in 4 bytes, and no byte of the data.
        let second = item(300, 3, 0);
        for held in 1..20 {
            assert_eq!(
                inside(&second[..held]),
                Some(format!(
                    "the file ends inside the header of the MXF item at byte 22, after {held} \
                     bytes of its key and length"
                )),
                "{held}"
            );
        }
        assert_eq!(inside(&second), Some(cut_at(22, 300, 0)));
    }

    #[test]
    fn the_item_of_a_corrupt_packet_is_said_only_where_the_file_ends_inside_it() {
        // An item of 22 bytes, one at byte 22 of 25 bytes with a length in 9 bytes, and one at
        // byte 47 that states 300 bytes and has 299.
        let mut nine = item(0, 8, 0);
        nine[16] = 0x89;
        let bytes = [item(5, 0, 5), nine, item(300, 3, 299)].concat();
        let of = |bytes: &[u8], at| {
            let length = bytes.len() as u64;
            ends_inside_the_item_at(&mut Cursor::new(bytes), length, at).unwrap()
        };
        // An item with the length byte 0x80 alone, and 4 bytes after it.
        let mut indefinite = item(0, 0, 4);
        indefinite[16] = 0x80;
        assert_eq!(of(&indefinite, 0), None);
        assert_eq!(of(&bytes, 47), Some(cut_at(47, 300, 299)));
        assert_eq!(
            of(&bytes[..51], 47).as_deref(),
            Some(
                "the file ends inside the header of the MXF item at byte 47, after 4 bytes of its \
                 key and length"
            )
        );
        for at in [0, 1, 22, bytes.len() as u64, 1000] {
            assert_eq!(of(&bytes, at), None, "{at}");
        }
    }

    #[test]
    fn the_walk_reads_no_further_than_the_length_it_was_given() {
        // A file that grew after its length, 22 bytes, was taken: the key of the second item
        // and its length are not read, and the 3 bytes the length was taken with are a cut key.
        let bytes = [item(5, 0, 5), item(0, 0, 0)].concat();
        assert_eq!(
            contradiction(&mut Cursor::new(&bytes), 25, 0)
                .unwrap()
                .as_deref(),
            Some(
                "the file ends inside the header of the MXF item at byte 22, after 3 bytes of its \
                 key and length"
            )
        );
        assert_eq!(
            contradiction(&mut Cursor::new(&bytes), 22, 0).unwrap(),
            None
        );
        // A file that shrank after its length, 42 bytes, was taken: the second item, of 20 bytes,
        // keeps only its key and length, and the walk says the file ends where the read stops.
        let whole = [item(5, 0, 5), item(3, 0, 3)].concat();
        assert_eq!(
            contradiction(&mut Cursor::new(&whole[..39]), 42, 0)
                .unwrap()
                .as_deref(),
            Some("the file ends inside the MXF item at byte 22, which states 3 bytes and has 0")
        );
    }

    #[test]
    fn a_length_ffmpeg_does_not_read_or_reads_as_0_is_said_with_the_byte() {
        let nine =
            "the MXF item at byte 22 gives its length in 9 bytes, and FFmpeg reads at most 8";
        let mut whole = item(0, 8, 0);
        whole[16] = 0x89;
        whole.push(0);
        // FFmpeg refuses the count before it reads the bytes of the number, so a file that ends
        // inside them gets the same reason.
        for length in [&whole[..], &whole[..18]] {
            assert_eq!(
                walked(&[item(5, 0, 5).as_slice(), length].concat(), 0).as_deref(),
                Some(nine)
            );
        }
        let mut indefinite = item(0, 0, 4);
        indefinite[16] = 0x80;
        assert_eq!(
            walked(&[item(5, 0, 5), indefinite].concat(), 0).as_deref(),
            Some(
                "the MXF item at byte 22 gives no length, only the byte 0x80, which FFmpeg reads \
                 as 0"
            )
        );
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
