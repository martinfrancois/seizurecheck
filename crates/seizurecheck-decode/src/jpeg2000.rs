//! What of a packet of JPEG 2000 video FFmpeg's decoder leaves out: a second picture and an ICC profile.
//!
//! The decoder reads one code stream of a packet (`jpeg2000_decode_frame` in
//! `libavcodec/jpeg2000dec.c`). An interlaced track can hold the two fields of a frame as two code
//! streams in one packet, and the decoder then returns the first field as the whole picture, with no
//! message. Why:
//! `docs/adr/0483-jpeg-2000-with-a-picture-for-each-field-is-refused.md`.
//!
//! It passes over the ICC profile in the header of a picture stored as a JP2 file. Why it is read here:
//! `docs/adr/0621-an-icc-profile-in-the-pictures-of-a-video-gives-its-colours.md`.

use crate::picture_profiles::Unsettled;

/// The marker that ends a code stream. No byte pair of coded data has this value (Rec. ITU-T T.800,
/// Annex A.1 and B.10.1). A length in a header can have it by chance, and refuses a whole picture
/// only where [`START`] follows by chance too.
const END: [u8; 2] = [0xff, 0xd9];
/// The marker that starts a code stream, and the marker of the image size, which follows it at once
/// (Annex A.3). Coded data can hold these four bytes by chance.
const START: [u8; 4] = [0xff, 0x4f, 0xff, 0x51];
/// The bytes from the start of a code stream to the number of components in the image size (Annex
/// A.5.1), which the two fields of a frame share.
const HEAD: usize = 42;

/// Whether a packet holds another code stream than the first: one that starts after an end marker,
/// or one with the image size of the first, where the first lacks its end marker.
pub(crate) fn holds_two_pictures(packet: &[u8]) -> bool {
    let mut starts = packet
        .windows(START.len())
        .enumerate()
        .filter_map(|(at, markers)| (markers == START).then_some(at));
    let Some(first) = starts.next() else {
        return false;
    };
    let end = packet[first..]
        .windows(END.len())
        .position(|pair| pair == END)
        .map(|end| first + end);
    let head = |at: usize| packet.get(at..at + HEAD);
    starts.any(|at| {
        end.is_some_and(|end| end < at) || head(at).is_some_and(|other| Some(other) == head(first))
    })
}

/// The ICC profile that the boxes before the first code stream state: those of a JP2 file in a packet, or
/// the content of the `jp2h` box of a Motion JPEG 2000 track. `None` where they name a colour space by its
/// number alone or say nothing of the colours.
///
/// Which of several colour specification boxes counts depends on the reader: it goes by the first one of a
/// method it knows and passes over the others (Rec. ITU-T T.800, Annex I.5.3.3). So a profile beside
/// another box is an error, whatever its method. A profile that runs past the boxes is cut there, and then
/// not recognised.
pub(crate) fn icc_profile(data: &[u8]) -> Result<Option<&[u8]>, Unsettled> {
    const COLOUR: [u8; 4] = *b"colr";
    /// The bytes of the length and the type, and those of the long length that can follow them.
    const HEADER: usize = 8;
    const LONG: usize = 8;
    /// The methods with a restricted profile and with any profile (Rec. ITU-T T.801, Annex M.11.7.2).
    const PROFILES: [u8; 2] = [2, 3];
    /// The method, the precedence and the approximation.
    const BEFORE_THE_PROFILE: usize = 3;

    let number = |bytes: &[u8]| {
        let number = bytes
            .iter()
            .fold(0, |sum, &byte| (sum << 8) | u64::from(byte));
        usize::try_from(number).ok()
    };
    let position = |bytes: &[u8], of: [u8; 4]| bytes.windows(4).position(|found| found == of);
    let mut rest = &data[..position(data, START).unwrap_or(data.len())];
    let mut stated: Vec<Option<&[u8]>> = Vec::new();
    while let Some(kind) = position(rest, COLOUR) {
        let mut length = kind
            .checked_sub(4)
            .and_then(|start| number(&rest[start..kind]));
        let mut header = HEADER;
        rest = &rest[kind + 4..];
        // A length of 1 says that the length of the box follows the type.
        if length == Some(1) {
            let (long, after) = rest.split_at(LONG.min(rest.len()));
            length = number(long);
            header += LONG;
            rest = after;
        }
        let content = length
            .and_then(|length| rest.get(..length.checked_sub(header)?))
            .unwrap_or(rest);
        let Some(method) = content.first() else {
            continue;
        };
        stated.push(
            PROFILES
                .contains(method)
                .then(|| content.get(BEFORE_THE_PROFILE..).unwrap_or_default()),
        );
        rest = &rest[content.len()..];
    }
    match stated[..] {
        [profile] => Ok(profile),
        _ if stated.iter().any(Option::is_some) => Err(Unsettled::StatedTwice),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colour_specification_box_gives_the_profile() {
        let colour = |method: u8, data: &[u8]| {
            let length = u32::try_from(11 + data.len()).unwrap().to_be_bytes();
            [&length[..], b"colr", &[method, 0, 0], data].concat()
        };
        let header = |boxes: &[&[u8]]| [b"\0\0\0\x20jp2h", &boxes.concat()[..]].concat();
        let number = colour(1, &[0, 0, 0, 16]);
        // The code points of the colours, and a method of a vendor.
        let points = colour(5, &[0, 9, 0, 16, 0, 9, 0]);
        let vendor = colour(4, b"other");
        assert_eq!(icc_profile(&header(&[])), Ok(None));
        assert_eq!(icc_profile(&header(&[&number])), Ok(None));
        assert_eq!(icc_profile(&header(&[&number, &number])), Ok(None));
        assert_eq!(icc_profile(&header(&[&points])), Ok(None));
        assert_eq!(icc_profile(&header(&[&vendor, &points])), Ok(None));
        for method in [2, 3] {
            let profile = colour(method, b"profile");
            // The length of the box can follow its type.
            let long = [b"\0\0\0\x01colr\0\0\0\0\0\0\0\x1a", &profile[8..]].concat();
            for one in [&profile, &long] {
                // The code stream after the boxes is no part of the profile.
                let picture = [header(&[one, b"free"]), open_stream(8)].concat();
                for data in [header(&[one]), picture] {
                    assert_eq!(icc_profile(&data), Ok(Some(&b"profile"[..])));
                }
            }
            for other in [&number, &points, &vendor, &profile, &long] {
                let other = &other[..];
                for boxes in [[&profile[..], other], [other, &profile[..]]] {
                    assert_eq!(icc_profile(&header(&boxes)), Err(Unsettled::StatedTwice));
                }
            }
        }
        // Behind the start of the code stream these bytes are coded data.
        let coded = [open_stream(8), colour(2, b"profile")].concat();
        assert_eq!(icc_profile(&coded), Ok(None));
        // Four bytes of a profile that look like the type of a box.
        let within = colour(2, b"colr\x02\0\0");
        assert_eq!(icc_profile(&within), Ok(Some(&b"colr\x02\0\0"[..])));
        // A length of 0 and one past the end, and boxes cut short.
        for length in [[0; 4], [0, 0, 1, 0]] {
            let mut cut = colour(2, b"profile");
            cut[..4].copy_from_slice(&length);
            assert_eq!(icc_profile(&cut), Ok(Some(&b"profile"[..])));
            assert_eq!(icc_profile(&cut[..10]), Ok(Some(&b""[..])));
            assert_eq!(icc_profile(&cut[..8]), Ok(None));
            assert_eq!(icc_profile(&cut[4..]), Ok(Some(&b"profile"[..])));
        }
    }

    /// A code stream with an image size of this width, without its end marker.
    fn open_stream(width: u8) -> Vec<u8> {
        let mut stream = START.to_vec();
        stream.extend([0, 47, 0, 0, 0, 0, 0, width]);
        stream.extend([0; HEAD - 12]);
        stream.extend([7; 9]);
        stream
    }

    #[test]
    fn a_second_code_stream_is_found_behind_the_end_of_the_first() {
        let one = &[open_stream(64), END.to_vec()].concat()[..];
        assert!(!holds_two_pictures(one));
        assert!(holds_two_pictures(&[one, one].concat()));
        // As a second box of a JP2 file, and after filling bytes.
        assert!(holds_two_pictures(&[one, b"\0\0\0\x12jp2c", one].concat()));
        assert!(holds_two_pictures(&[one, &[0; 9], one].concat()));
        assert!(holds_two_pictures(&[one, &open_stream(32)].concat()));
        // Filling bytes alone, and a start cut short.
        assert!(!holds_two_pictures(&[one, &[0; 9]].concat()));
        assert!(!holds_two_pictures(&[one, &one[..3]].concat()));
        assert!(!holds_two_pictures(&[]));
    }

    #[test]
    fn without_the_end_marker_the_second_code_stream_has_the_size_of_the_first() {
        let first = &open_stream(64)[..];
        assert!(!holds_two_pictures(first));
        assert!(holds_two_pictures(&[first, first].concat()));
        // Four bytes of coded data that look like a start.
        assert!(!holds_two_pictures(&[first, &open_stream(32)].concat()));
        assert!(!holds_two_pictures(
            &[first, &START, &[7; 50], &END].concat()
        ));
        assert!(!holds_two_pictures(&[first, &START].concat()));
    }
}
