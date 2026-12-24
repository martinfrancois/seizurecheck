//! Reads whether each picture of a Motion JPEG stream carries the comment that states the
//! narrow range, and whether a packet holds an ICC profile.
//!
//! FFmpeg's Motion JPEG decoder takes a comment segment `CS=ITU601` as a sign that the samples
//! use the narrow range, and keeps that for every later picture of the stream
//! (`mjpeg_decode_com` and `ff_mjpeg_decode_sof` in `libavcodec/mjpegdec.c`). FFmpeg's encoder
//! writes the comment for narrow-range pictures, so a picture without it after one with it comes
//! out with the narrow range in place of the full range. Why:
//! `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use std::fmt;
use std::ops::RangeInclusive;

use crate::picture_profiles::Unsettled;

/// The marker of a comment segment.
const COMMENT: [u8; 2] = [0xff, 0xfe];
/// The comment FFmpeg reads as the narrow range.
const NARROW_RANGE: &[u8] = b"CS=ITU601";

/// Pictures of one Motion JPEG stream with and without the comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Mixed {
    /// Whether the first picture has the comment.
    first: bool,
}

impl fmt::Display for Mixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (first, other) = if self.first {
            ("with", "without")
        } else {
            ("without", "with")
        };
        write!(
            formatter,
            "the pictures of the Motion JPEG stream state the range in two ways ({first} the \
             comment CS=ITU601, then {other}), and FFmpeg can give a frame the range of another \
             picture than its own"
        )
    }
}

/// Whether the first picture of one Motion JPEG stream has the comment, against which every
/// later picture is held, and the first picture that differs from it.
#[derive(Debug, Default)]
pub(crate) struct RangeComments {
    first: Option<bool>,
    mixed: Option<Mixed>,
}

impl RangeComments {
    /// Reads a packet, which holds one picture. An error once a picture, this one or one before,
    /// differs from the first.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Mixed> {
        let narrow = has_narrow_range_comment(data);
        let first = *self.first.get_or_insert(narrow);
        if first != narrow && self.mixed.is_none() {
            self.mixed = Some(Mixed { first });
        }
        self.mixed.map_or(Ok(()), Err)
    }
}

/// Whether a packet of a stream with frames of `height` rows holds an ICC profile.
///
/// A segment holds one numbered part of a profile (ICC.1:2022, B.4). FFmpeg joins the parts of the whole
/// packet, keeps the first of two with one number, and hands no profile on where a part is missing, all
/// without an error. So a packet with a part missing and one with two different profiles are an error here,
/// and so is one with two fields of which one does not hold the whole profile. The search also finds a
/// segment inside another, such as the profile of an embedded thumbnail.
pub(crate) fn holds_icc_profile(data: &[u8], height: u32) -> Result<bool, Unsettled> {
    let parts = profile_parts(data)?;
    if parts.is_empty() {
        return Ok(false);
    }
    let count = parts.len();
    let is_one_of_them =
        |part: &[u8]| (1..=count).contains(&usize::from(part[0])) && usize::from(part[1]) == count;
    if !parts.iter().all(|part| is_one_of_them(part)) {
        return Err(Unsettled::Unread);
    }
    if let Some(second) = second_field(data, height) {
        let (one, other) = data.split_at(second);
        for field in [one, other] {
            if profile_parts(field)?.len() != count {
                return Err(Unsettled::Differ);
            }
        }
    }
    Ok(true)
}

/// The parts of the ICC profile in these pictures, each once. The first two bytes of a part are its number
/// and the number of parts.
fn profile_parts(data: &[u8]) -> Result<Vec<&[u8]>, Unsettled> {
    /// The marker of the segment, and the name after its length.
    const MARKER: [u8; 2] = [0xff, 0xe2];
    const NAME: &[u8] = b"ICC_PROFILE\0";

    let is_part = |segment: &[u8]| segment.starts_with(&MARKER) && segment.ends_with(NAME);
    let mut parts: Vec<&[u8]> = Vec::new();
    for (start, segment) in data.windows(4 + NAME.len()).enumerate() {
        if !is_part(segment) {
            continue;
        }
        let length = usize::from(u16::from_be_bytes([segment[2], segment[3]]));
        let part = data
            .get(start + segment.len()..start + MARKER.len() + length)
            .filter(|part| part.len() >= 2)
            .ok_or(Unsettled::Unread)?;
        match parts.iter().find(|known| known[0] == part[0]) {
            Some(known) if *known == part => {}
            Some(_) => return Err(Unsettled::Differ),
            None => parts.push(part),
        }
    }
    Ok(parts)
}

/// Where the second of two pictures starts that FFmpeg weaves into a frame of `height` rows. It does so
/// where the first is lower than three quarters of the height the container states, and the frame then has
/// twice the rows of that picture, or the stated height for Avid's codec tags `AVRn` and `AVDJ`. FFmpeg does
/// not mark such a frame as interlaced: it sets the flag in `ff_mjpeg_decode_sof` and clears it with the
/// buffer.
fn second_field(data: &[u8], height: u32) -> Option<usize> {
    match pictures(data)[..] {
        [(_, first), (start, _), ..] if u64::from(first) < u64::from(height) * 3 / 4 => Some(start),
        _ => None,
    }
}

/// Where each picture in a packet starts, and its rows as its header states them. The content of a segment
/// is left out, so an embedded thumbnail is not one of them.
fn pictures(data: &[u8]) -> Vec<(usize, u32)> {
    /// The markers from the first that stands for a segment to the last, the ones without content among
    /// them, the one that starts a picture, and those of its header, for the kinds of coding FFmpeg reads.
    const MARKERS: RangeInclusive<u8> = 0xc0..=0xfe;
    const WITHOUT_CONTENT: RangeInclusive<u8> = 0xd0..=0xd9;
    const START: u8 = 0xd8;
    const HEADERS: [u8; 5] = [0xc0, 0xc1, 0xc2, 0xc3, 0xf7];

    let mut pictures = Vec::new();
    let mut start = 0;
    let mut rest = data;
    while let Some(at) = rest
        .windows(2)
        .position(|marker| marker[0] == 0xff && MARKERS.contains(&marker[1]))
    {
        let marker = rest[at + 1];
        if marker == START {
            start = data.len() - rest.len() + at;
        }
        rest = &rest[at + 2..];
        if WITHOUT_CONTENT.contains(&marker) {
            continue;
        }
        // Two bytes of length, the bits of a sample, and the height.
        if HEADERS.contains(&marker)
            && let Some(&[_, _, _, high, low]) = rest.first_chunk()
        {
            pictures.push((start, u32::from(u16::from_be_bytes([high, low]))));
        }
        let length = rest
            .first_chunk()
            .map_or(0, |length| usize::from(u16::from_be_bytes(*length)));
        rest = rest.get(length..).unwrap_or_default();
    }
    pictures
}

/// Whether a picture has a comment segment that FFmpeg reads as the narrow range: the text
/// `CS=ITU601`, with or without a line break after it, up to a zero byte. JPEG keeps the two
/// bytes of a marker out of its coded data, so a search of every byte finds each comment FFmpeg
/// reads. It also finds the bytes inside another segment, such as an embedded thumbnail, where
/// FFmpeg reads no comment, and then refuses a stream FFmpeg reads alike.
fn has_narrow_range_comment(data: &[u8]) -> bool {
    data.windows(2)
        .enumerate()
        .filter(|(_, marker)| *marker == COMMENT)
        .any(|(at, _)| is_narrow_range(&data[at + 2..]))
}

/// Whether the comment segment after a marker reads `CS=ITU601`, as `mjpeg_decode_com` compares
/// it.
fn is_narrow_range(segment: &[u8]) -> bool {
    let Some(([high, low], rest)) = segment.split_first_chunk::<2>() else {
        return false;
    };
    let Some(text) = usize::from(u16::from_be_bytes([*high, *low]))
        .checked_sub(2)
        .and_then(|length| rest.get(..length))
    else {
        return false;
    };
    let text = text.strip_suffix(b"\n").unwrap_or(text);
    let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
    text == NARROW_RANGE
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with the given comments before its frame header, and a frame header and end
    /// marker without content, as the reader looks at markers alone.
    fn picture(comments: &[&[u8]]) -> Vec<u8> {
        let mut data = vec![0xff, 0xd8];
        for comment in comments {
            data.extend_from_slice(&COMMENT);
            data.extend_from_slice(&u16::try_from(comment.len() + 2).unwrap().to_be_bytes());
            data.extend_from_slice(comment);
        }
        data.extend_from_slice(&[0xff, 0xc0, 0, 2, 0xff, 0xd9]);
        data
    }

    #[test]
    fn the_comment_is_read_as_ffmpeg_reads_it() {
        assert!(has_narrow_range_comment(&picture(&[b"CS=ITU601"])));
        assert!(has_narrow_range_comment(&picture(&[
            b"Lavc",
            b"CS=ITU601\n"
        ])));
        assert!(has_narrow_range_comment(&picture(&[b"CS=ITU601\0more"])));
        assert!(!has_narrow_range_comment(&picture(&[b"CS=ITU601 "])));
        assert!(!has_narrow_range_comment(&picture(&[])));
        // A length that runs past the picture.
        assert!(!has_narrow_range_comment(&[0xff, 0xfe, 0, 40, b'C', b'S']));
    }

    /// A picture of 64x32 with a segment for each marker, name and content.
    fn with_segments(segments: &[(u8, &[u8], &[u8])]) -> Vec<u8> {
        let mut picture = vec![0xff, 0xd8];
        for (marker, name, content) in segments {
            let length = u16::try_from(2 + name.len() + content.len()).unwrap();
            picture.extend([0xff, *marker]);
            picture.extend(length.to_be_bytes());
            picture.extend([*name, *content].concat());
        }
        picture.extend([0xff, 0xc0, 0, 8, 8, 0, 32, 0, 64]);
        picture.extend([0xff, 0xda, 0, 2, 0xff, 0xd9]);
        picture
    }

    const PROFILE: &[u8] = b"ICC_PROFILE\0";

    /// A picture with these parts of a profile.
    fn with_parts(parts: &[&[u8]]) -> Vec<u8> {
        let segments: Vec<_> = parts.iter().map(|&part| (0xe2, PROFILE, part)).collect();
        with_segments(&segments)
    }

    #[test]
    fn a_profile_with_all_its_parts_is_found() {
        let found = |picture: &[u8]| holds_icc_profile(picture, 32);
        let whole = with_parts(&[b"\x01\x01one"]);
        assert_eq!(found(&with_parts(&[])), Ok(false));
        assert_eq!(found(&whole), Ok(true));
        assert_eq!(found(&with_parts(&[b"\x02\x02e", b"\x01\x02on"])), Ok(true));
        // Parts that are missing, that have a wrong number and that are cut.
        for lacking in [
            &[&b"\x01\x02on"[..]][..],
            &[b"\x02\x01one"],
            &[b"\x00\x01one"],
            &[b"\x01\x01one", b"\x02\x02two"],
            &[b"\x01"],
        ] {
            let picture = with_parts(lacking);
            assert_eq!(found(&picture), Err(Unsettled::Unread), "{lacking:?}");
        }
        let within_the_profile = whole.len() - 16;
        assert_eq!(found(&whole[..within_the_profile]), Err(Unsettled::Unread));
        // Another marker, another use of the same marker, and the name in a comment.
        for (marker, name) in [(0xe1, PROFILE), (0xe2, &b"MPF\0"[..]), (0xfe, PROFILE)] {
            let picture = with_segments(&[(marker, name, b"\x01\x01one")]);
            assert_eq!(found(&picture), Ok(false));
        }
    }

    #[test]
    fn both_fields_of_a_packet_have_to_hold_the_whole_profile() {
        let jpeg_ls = |mut picture: Vec<u8>| {
            let header = picture.len() - 14;
            assert_eq!(picture[header], 0xc0);
            picture[header] = 0xf7;
            picture
        };
        let whole = with_parts(&[b"\x01\x01one"]);
        let halves = with_parts(&[b"\x01\x02on", b"\x02\x02e"]);
        let one_half = with_parts(&[b"\x01\x02on"]);
        let none = with_parts(&[]);
        // The same profile twice in one picture, as an embedded thumbnail has it.
        let twice = with_parts(&[b"\x01\x01one", b"\x01\x01one"]);
        let found = |fields: [&Vec<u8>; 2], height| {
            holds_icc_profile(&[&fields[0][..], fields[1]].concat(), height)
        };
        assert_eq!(found([&whole, &whole], 64), Ok(true));
        assert_eq!(found([&halves, &halves], 64), Ok(true));
        assert_eq!(found([&none, &none], 64), Ok(false));
        for fields in [
            [&whole, &none],
            [&none, &whole],
            [&twice, &none],
            [&halves, &one_half],
            [&jpeg_ls(whole.clone()), &jpeg_ls(none.clone())],
        ] {
            // Avid's files crop the frame to fewer rows than the two pictures have.
            for height in [64, 44] {
                assert_eq!(found(fields, height), Err(Unsettled::Differ));
            }
            // FFmpeg shows the first of two pictures that are not fields.
            for height in [43, 32] {
                assert_eq!(found(fields, height), Ok(true));
            }
        }
        // Two profiles, of which FFmpeg hands on the first.
        for other in [&b"\x01\x01two"[..], b"\x01\x02one"] {
            let other = with_parts(&[other]);
            for height in [32, 64] {
                assert_eq!(found([&whole, &other], height), Err(Unsettled::Differ));
            }
        }
    }

    #[test]
    fn pictures_with_and_without_the_comment_are_refused() {
        let mut comments = RangeComments::default();
        let narrow = picture(&[b"CS=ITU601"]);
        assert_eq!(comments.packet(&narrow), Ok(()));
        assert_eq!(comments.packet(&narrow), Ok(()));
        assert_eq!(
            comments
                .packet(&picture(&[]))
                .map_err(|mixed| mixed.to_string()),
            Err(
                "the pictures of the Motion JPEG stream state the range in two ways (with the \
                 comment CS=ITU601, then without), and FFmpeg can give a frame the range of \
                 another picture than its own"
                    .to_owned()
            )
        );
        let mut comments = RangeComments::default();
        assert_eq!(comments.packet(&picture(&[])), Ok(()));
        assert!(comments.packet(&narrow).is_err());
    }
}
