//! Whether the metadata of an FLV file shows the file whole where FFmpeg cannot read it.
//!
//! GStreamer's `flvmux`, writing to a file it can seek in, pads the `onMetaData` tag with a
//! string named `gstfiller` that leaves room to write the keyframe index again at the end.
//! FFmpeg's FLV reader reads a string into a buffer of 1,024 bytes (`amf_parse_object` in
//! `libavformat/flvdec.c`), so a filler of 1,024 bytes or more makes it log an error and stop
//! reading the metadata, although it reads every frame. seizurecheck reads the metadata itself, and
//! where the metadata is whole and states the size of the file as it is, the error does not end
//! the decoding. Why:
//! `docs/adr/0234-a-complete-flv-file-whose-metadata-ffmpeg-cannot-read-gets-a-verdict.md`.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

use crate::file_bytes::bytes_at;

/// FFmpeg's name for the FLV container.
pub(crate) const NAME: &str = "flv";

/// The error FFmpeg's FLV reader logs for a string too long for its buffer, as seizurecheck takes it.
pub(crate) const STRING_TOO_LONG: &str = "flv: AMF_DATA_TYPE_STRING parsing failed";

/// The length from which FFmpeg's reader fails on a string: its buffer of 1,024 bytes keeps one
/// for the end of the string.
const LONGEST_STRING_FFMPEG_READS: usize = 1023;

/// The most bytes of the file read: the header, the first tag and its metadata.
const MOST_BYTES: u64 = 1 << 20;

/// The type of a tag of script data, which holds the metadata.
const SCRIPT_DATA: u8 = 18;

/// The bytes of a tag header: type, data size, timestamp and stream ID.
const TAG_HEADER: usize = 11;

/// The bytes of the size of the tag before, which stands before each tag.
const PREVIOUS_TAG_SIZE: usize = 4;

/// The AMF0 types read.
const NUMBER: u8 = 0;
const BOOLEAN: u8 = 1;
const STRING: u8 = 2;
const OBJECT: u8 = 3;
const NULL: u8 = 5;
const UNDEFINED: u8 = 6;
const ECMA_ARRAY: u8 = 8;
const STRICT_ARRAY: u8 = 10;
const DATE: u8 = 11;

/// The marker that ends an object or an ECMA array, after a name of length 0.
const OBJECT_END: u8 = 9;

/// The most levels of objects inside one another read.
const MOST_DEPTH: usize = 16;

/// Whether the file at `path` starts with an `onMetaData` tag that AMF0 reads whole, that holds
/// a string FFmpeg's reader fails on, and whose `filesize` is the size of the file.
pub(crate) fn whole_with_a_string_too_long(path: &Path) -> bool {
    read(path)
        .ok()
        .flatten()
        .is_some_and(|metadata| metadata.whole_with_a_string_too_long())
}

/// Check tag bounds and their backward size fields independently of FFmpeg's EOF handling.
/// Payloads stay with FFmpeg; this does not prove that a codec's coded pictures are complete.
/// Why: `docs/adr/0251-flv-tags-must-fit-and-agree-with-their-backward-sizes.md`.
pub(crate) fn tag_damage(path: &Path) -> io::Result<Option<String>> {
    let mut file = BufReader::new(File::open(path)?);
    let length = file.get_ref().metadata()?.len();
    let header = bytes_at(&mut file, 0, 9)?;
    if header.len() != 9 || &header[..3] != b"FLV" {
        return Ok(Some("the FLV header is incomplete".to_owned()));
    }
    let offset = u64::from(u32::from_be_bytes(header[5..9].try_into().unwrap()));
    if offset < 9 || offset + 4 > length {
        return Ok(Some("the FLV header offset is outside the file".to_owned()));
    }
    if bytes_at(&mut file, offset, 4)? != [0; 4] {
        return Ok(Some(
            "the FLV first previous-tag size is not zero".to_owned(),
        ));
    }
    let mut at = offset + 4;
    while at < length {
        let tag = bytes_at(&mut file, at, TAG_HEADER)?;
        if tag.len() != TAG_HEADER {
            return Ok(Some(format!(
                "the FLV tag at byte {at} has an incomplete header"
            )));
        }
        let size = u64::from(u32::from_be_bytes([0, tag[1], tag[2], tag[3]]));
        let end = at.checked_add(TAG_HEADER as u64 + size + PREVIOUS_TAG_SIZE as u64);
        let Some(end) = end.filter(|&end| end <= length) else {
            return Ok(Some(format!(
                "the FLV tag at byte {at} extends beyond the file"
            )));
        };
        let previous = bytes_at(&mut file, end - PREVIOUS_TAG_SIZE as u64, PREVIOUS_TAG_SIZE)?;
        let expected = u32::try_from(TAG_HEADER as u64 + size)
            .unwrap()
            .to_be_bytes();
        if previous != expected {
            return Ok(Some(format!(
                "the FLV tag at byte {at} disagrees with its following previous-tag size"
            )));
        }
        at = end;
    }
    Ok(None)
}

/// What seizurecheck reads in the metadata.
struct Metadata {
    /// The size of the file.
    length: u64,
    /// The `filesize` the metadata states.
    file_size: Option<u64>,
    /// The length of the longest string value in the metadata.
    longest_string: usize,
}

impl Metadata {
    fn whole_with_a_string_too_long(&self) -> bool {
        self.longest_string > LONGEST_STRING_FFMPEG_READS && self.file_size == Some(self.length)
    }
}

fn read(path: &Path) -> io::Result<Option<Metadata>> {
    let file = File::open(path)?;
    let length = file.metadata()?.len();
    let mut bytes = Vec::new();
    file.take(MOST_BYTES).read_to_end(&mut bytes)?;
    Ok(metadata(&bytes, length))
}

/// The metadata of the FLV file whose first bytes are `bytes`, of `length` bytes in all.
fn metadata(bytes: &[u8], length: u64) -> Option<Metadata> {
    if bytes.get(0..3)? != b"FLV" {
        return None;
    }
    let header = usize::try_from(u32::from_be_bytes(bytes.get(5..9)?.try_into().ok()?)).ok()?;
    let tag = header.checked_add(PREVIOUS_TAG_SIZE)?;
    if *bytes.get(tag)? != SCRIPT_DATA {
        return None;
    }
    let size = bytes.get(tag + 1..tag + 4)?;
    let size = usize::try_from(u32::from_be_bytes([0, size[0], size[1], size[2]])).ok()?;
    let body = bytes.get(tag + TAG_HEADER..tag + TAG_HEADER + size)?;
    let mut amf = Amf {
        bytes: body,
        at: 0,
        longest_string: 0,
        file_size: None,
    };
    if amf.byte()? != STRING || amf.string()? != b"onMetaData" {
        return None;
    }
    amf.value(None, 0)?;
    Some(Metadata {
        length,
        file_size: amf.file_size,
        longest_string: amf.longest_string,
    })
}

/// Reads AMF0 values one after the other.
struct Amf<'a> {
    bytes: &'a [u8],
    at: usize,
    longest_string: usize,
    file_size: Option<u64>,
}

impl<'a> Amf<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    /// A string after 2 bytes of its length.
    fn string(&mut self) -> Option<&'a [u8]> {
        let length = usize::from(u16::from_be_bytes(self.take(2)?.try_into().ok()?));
        self.take(length)
    }

    /// A value of type and data, named `name` where it stands in an object, at `depth`.
    fn value(&mut self, name: Option<&[u8]>, depth: usize) -> Option<()> {
        if depth > MOST_DEPTH {
            return None;
        }
        match self.byte()? {
            NUMBER => {
                let number = f64::from_be_bytes(self.take(8)?.try_into().ok()?);
                if name == Some(b"filesize") && depth == 1 {
                    // As FFmpeg prints it into the metadata, which ADR 0222 reads the same way.
                    self.file_size = number.to_string().parse().ok();
                }
            }
            BOOLEAN => {
                self.take(1)?;
            }
            STRING => {
                let string = self.string()?;
                self.longest_string = self.longest_string.max(string.len());
            }
            OBJECT => self.members(depth)?,
            NULL | UNDEFINED => {}
            ECMA_ARRAY => {
                // The count of members, which the end marker makes needless.
                self.take(4)?;
                self.members(depth)?;
            }
            STRICT_ARRAY => {
                let count = u32::from_be_bytes(self.take(4)?.try_into().ok()?);
                for _ in 0..count {
                    self.value(None, depth + 1)?;
                }
            }
            DATE => {
                // The milliseconds and the time zone.
                self.take(10)?;
            }
            _ => return None,
        }
        Some(())
    }

    /// The named members of an object or an ECMA array, to the end marker.
    fn members(&mut self, depth: usize) -> Option<()> {
        loop {
            let name = self.string()?;
            if name.is_empty() {
                return (self.byte()? == OBJECT_END).then_some(());
            }
            self.value(Some(name), depth + 1)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An AMF0 string after its length.
    fn string(text: &[u8]) -> Vec<u8> {
        let mut bytes = u16::try_from(text.len()).unwrap().to_be_bytes().to_vec();
        bytes.extend(text);
        bytes
    }

    /// The first bytes of an FLV file whose `onMetaData` tag holds `members` and, unless `cut`,
    /// the end marker.
    fn file(members: &[(&[u8], Vec<u8>)], cut: bool) -> Vec<u8> {
        let mut body = vec![STRING];
        body.extend(string(b"onMetaData"));
        body.push(ECMA_ARRAY);
        body.extend(u32::try_from(members.len()).unwrap().to_be_bytes());
        for (name, value) in members {
            body.extend(string(name));
            body.extend(value);
        }
        if !cut {
            body.extend([0, 0, OBJECT_END]);
        }
        let mut bytes = b"FLV\x01\x01\0\0\0\x09\0\0\0\0".to_vec();
        bytes.push(SCRIPT_DATA);
        bytes.extend(&u32::try_from(body.len()).unwrap().to_be_bytes()[1..]);
        bytes.extend([0; 7]);
        bytes.extend(body);
        bytes
    }

    fn number(value: f64) -> Vec<u8> {
        let mut bytes = vec![NUMBER];
        bytes.extend(value.to_be_bytes());
        bytes
    }

    fn filler(length: usize) -> Vec<u8> {
        let mut bytes = vec![STRING];
        bytes.extend(string(&vec![b' '; length]));
        bytes
    }

    fn shows(members: &[(&[u8], Vec<u8>)], cut: bool, length: u64) -> bool {
        metadata(&file(members, cut), length)
            .is_some_and(|read| read.whole_with_a_string_too_long())
    }

    #[test]
    fn whole_metadata_with_a_long_string_and_the_size_of_the_file_shows_it_whole() {
        let members = |size, filler_length| {
            vec![
                (&b"duration"[..], number(1.88)),
                (&b"filesize"[..], number(size)),
                (&b"gstfiller"[..], filler(filler_length)),
                (&b"width"[..], number(64.0)),
            ]
        };
        assert!(shows(&members(17175.0, 2200), false, 17175));
        assert!(shows(&members(17175.0, 1024), false, 17175));
        // A string FFmpeg reads, another size, or metadata without its end.
        assert!(!shows(&members(17175.0, 1023), false, 17175));
        assert!(!shows(&members(17175.0, 2200), false, 17174));
        assert!(!shows(&members(17175.5, 2200), false, 17175));
        assert!(!shows(&members(17175.0, 2200), true, 17175));
    }

    #[test]
    fn a_long_name_or_no_filesize_shows_nothing() {
        let long_name = vec![b'n'; 2000];
        assert!(!shows(&[(&long_name[..], number(1.0))], false, 100));
        assert!(!shows(&[(&b"gstfiller"[..], filler(2200))], false, 100));
    }
}
