//! Reads whether each picture of a Motion JPEG stream carries the comment that states the
//! narrow range, whether a packet holds an ICC profile, and which pictures are fields.
//!
//! FFmpeg's Motion JPEG decoder takes a comment segment `CS=ITU601` as a sign that the samples
//! use the narrow range, and keeps that for every later picture of the stream
//! (`mjpeg_decode_com` and `ff_mjpeg_decode_sof` in `libavcodec/mjpegdec.c`). FFmpeg's encoder
//! writes the comment for narrow-range pictures, so a picture without it after one with it comes
//! out with the narrow range in place of the full range. Why:
//! `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use std::fmt;
use std::ops::RangeInclusive;

use seizurecheck_core::frame::FieldOrder;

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

/// Where the second of two pictures starts that FFmpeg weaves into a frame of `height` rows.
fn second_field(data: &[u8], height: u32) -> Option<usize> {
    /// The marker that starts a picture.
    const START: u8 = 0xd8;

    let mut start = 0;
    let mut first = None;
    for (at, marker, content) in segments(data) {
        if marker == START {
            start = at;
        }
        if let Some(picture) = picture_header(marker, content) {
            if first.is_some() {
                return Some(start);
            }
            first = Some(picture).filter(|picture| picture.is_a_field(height));
            first?;
        }
    }
    None
}

/// The header of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PictureHeader {
    rows: u16,
    columns: u16,
    /// Whether the picture is coded as JPEG-LS.
    jpeg_ls: bool,
}

impl PictureHeader {
    /// Reads the content of a segment: the bits of a sample, the height and the width.
    fn read(content: &[u8], jpeg_ls: bool) -> Option<Self> {
        let &[_, high, low, left, right] = content.first_chunk()?;
        Some(Self {
            rows: u16::from_be_bytes([high, low]),
            columns: u16::from_be_bytes([left, right]),
            jpeg_ls,
        })
    }

    /// Whether FFmpeg takes this picture, the first of a packet, for a field of a frame of `height` rows. It
    /// does so where the picture is lower than three quarters of the height the container states, and the
    /// frame then has twice the rows of the picture, or the stated height for Avid's codec tags `AVRn` and
    /// `AVDJ`.
    fn is_a_field(self, height: u32) -> bool {
        u64::from(self.rows) < u64::from(height) * 3 / 4
    }

    /// Whether the two pictures can be the fields of one frame. Those of a frame with an odd height differ by
    /// one row.
    fn has_the_size_of(self, other: Self) -> bool {
        self.columns == other.columns && self.rows.abs_diff(other.rows) <= 1
    }

    /// Whether this picture can be a preview of the other, which is smaller. Any other picture that is not
    /// shown is lost.
    fn is_a_preview_of(self, other: Self) -> bool {
        self.columns <= other.columns && self.rows <= other.rows && !self.has_the_size_of(other)
    }
}

/// Where the marker of each segment in a packet is, the marker, and the content after the length. A segment
/// inside another, such as the header of an embedded thumbnail, is not one of them.
fn segments(data: &[u8]) -> impl Iterator<Item = (usize, u8, &[u8])> {
    /// The markers from the first that stands for a segment to the last, and the ones without content among
    /// them.
    const MARKERS: RangeInclusive<u8> = 0xc0..=0xfe;
    const WITHOUT_CONTENT: RangeInclusive<u8> = 0xd0..=0xd9;

    let mut rest = data;
    std::iter::from_fn(move || {
        let at = rest
            .windows(2)
            .position(|marker| marker[0] == 0xff && MARKERS.contains(&marker[1]))?;
        let marker = rest[at + 1];
        let start = data.len() - rest.len() + at;
        rest = &rest[at + 2..];
        if WITHOUT_CONTENT.contains(&marker) {
            return Some((start, marker, &rest[..0]));
        }
        let length = rest
            .first_chunk()
            .map_or(0, |length| usize::from(u16::from_be_bytes(*length)));
        let content = rest.get(2..length).unwrap_or_default();
        rest = rest.get(length..).unwrap_or_default();
        Some((start, marker, content))
    })
}

/// The header of a picture, where the marker says that the segment holds one, for the kinds of coding FFmpeg
/// reads.
fn picture_header(marker: u8, content: &[u8]) -> Option<PictureHeader> {
    const JPEG_LS: u8 = 0xf7;
    matches!(marker, 0xc0..=0xc3 | JPEG_LS)
        .then(|| PictureHeader::read(content, marker == JPEG_LS))
        .flatten()
}

/// The first picture in a packet of format B, which holds offsets in place of markers, and the second where
/// the packet states one. As `mjpegb_decode_frame` in `libavcodec/mjpegbdec.c` reads them.
fn format_b_pictures(data: &[u8]) -> Vec<PictureHeader> {
    /// Where a picture holds the offset of the second one, 0 for none, and that of its frame header, which
    /// starts with two bytes of length.
    const SECOND: usize = 16;
    const FRAME_HEADER: usize = 28;
    const LENGTH: usize = 2;

    let offset_at = |at: usize| {
        let offset = u32::from_be_bytes(*data.get(at..)?.first_chunk()?);
        usize::try_from(offset).ok()
    };
    let picture_at = |start: usize| {
        let header = offset_at(start.checked_add(FRAME_HEADER)?)?;
        let at = start.checked_add(header)?.checked_add(LENGTH)?;
        PictureHeader::read(data.get(at..)?, false)
    };
    let second = offset_at(SECOND).filter(|&second| second != 0);
    [Some(0), second]
        .into_iter()
        .flatten()
        .filter_map(picture_at)
        .collect()
}

/// How the pictures of a Motion JPEG stream are stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    /// JPEG or JPEG-LS pictures.
    Jpeg,
    /// Pictures with offsets in place of markers.
    FormatB,
    /// The two fields of each frame in Media 100's own form, which FFmpeg turns into format B
    /// (`libavcodec/bsf/media100_to_mjpegb.c`).
    Media100,
}

/// Why a file gets no verdict whose frames FFmpeg does not make of the pictures as they are stored.
const PICTURES_NOT_SHOWN: &str = "Motion JPEG video with more pictures in a packet than the decoder shows, so a verdict \
     would leave pictures out";
const FIELD_ALONE: &str = "interlaced Motion JPEG video with a packet that holds one field, which the decoder fills up \
     with rows of other pictures";
const JPEG_LS_FIELDS: &str =
    "interlaced JPEG-LS video, whose fields the decoder draws over each other";
const FIELD_ORDER_CHANGES: &str = "interlaced Motion JPEG video whose pictures change the field that comes first, \
     which the decoder does not follow";
const HEADER_NOT_FOUND: &str = "a Motion JPEG frame whose picture header seizurecheck did not find, so it cannot tell \
     whether the frame holds two fields";

/// How FFmpeg weaves the fields of a Motion JPEG stream, and the pictures of the packet it decodes.
///
/// FFmpeg does not say that a frame holds two fields: it sets the flag in `ff_mjpeg_decode_sof` and clears
/// it with the buffer. Why the order is that of the pictures:
/// `docs/adr/0623-the-fields-of-motion-jpeg-are-its-pictures-in-order.md`.
#[derive(Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the stream or its last packet"
)]
pub(crate) struct Weave {
    form: Form,
    /// Whether the field coded first gives the second row and every other one after it. FFmpeg's
    /// `interlace_polarity`.
    bottom_first: bool,
    /// Why the file gets no verdict once a frame holds two fields.
    fault: Option<&'static str>,
    /// Whether FFmpeg turns the frames upside down.
    upside_down: bool,
    /// Whether the header of a picture was read.
    started: bool,
    /// The pictures of the packet sent last.
    pictures: Vec<PictureHeader>,
    /// Whether one of them starts before the end marker of the one before. FFmpeg shows a picture at that
    /// marker, and drops it where a picture of another size starts first.
    unended: bool,
}

impl Weave {
    /// For a stream whose fields FFmpeg weaves with the bottom field first where `bottom_first` is true and
    /// neither `configuration` nor a picture says otherwise (`ff_mjpeg_decode_init`).
    pub(crate) fn new(form: Form, bottom_first: bool, configuration: &[u8]) -> Self {
        /// The two numbers that start the configuration of an Avid file.
        const AVID: [u8; 8] = [0x2c, 0, 0, 0, 0x18, 0, 0, 0];

        let stated = configuration
            .starts_with(&AVID)
            .then(|| avid_states_the_bottom_field_first(configuration))
            .flatten();
        Self {
            form,
            bottom_first: stated.unwrap_or(bottom_first),
            fault: None,
            upside_down: false,
            started: false,
            pictures: Vec::new(),
            unended: false,
        }
    }

    /// Takes the packet the decoder gets next.
    pub(crate) fn packet(&mut self, data: &[u8]) {
        const END: u8 = 0xd9;

        self.pictures.clear();
        self.unended = false;
        match self.form {
            Form::Jpeg => {
                let mut ended = true;
                for (_, marker, content) in segments(data) {
                    if marker == COMMENT[1] {
                        self.comment(content);
                    }
                    ended |= marker == END;
                    if let Some(picture) = picture_header(marker, content) {
                        self.unended |= !ended;
                        ended = false;
                        self.started = true;
                        self.pictures.push(picture);
                    }
                }
            }
            Form::FormatB => self.pictures = format_b_pictures(data),
            Form::Media100 => {}
        }
    }

    /// Takes a comment, as `mjpeg_decode_com` reads it.
    fn comment(&mut self, text: &[u8]) {
        /// The programs whose comment makes FFmpeg turn the frames.
        const UPSIDE_DOWN: [&[u8]; 2] =
            [b"Intel(R) JPEG Library, version 1", b"Metasoft MJPEG Codec"];

        if text.starts_with(b"AVID") {
            if let Some(bottom_first) = avid_states_the_bottom_field_first(text) {
                if self.started && bottom_first != self.bottom_first {
                    self.fault = Some(FIELD_ORDER_CHANGES);
                }
                self.bottom_first = bottom_first;
            }
        } else {
            self.upside_down |= UPSIDE_DOWN.iter().any(|program| text.starts_with(program));
        }
    }

    /// The field coded first in the frame of this size from the packet sent last, or `None` for a frame that is
    /// one picture. FFmpeg returns the frame of a packet before it takes the next. An error where the frame does
    /// not show the pictures as they are stored.
    pub(crate) fn field_order(
        &self,
        width: u32,
        height: u32,
    ) -> Result<Option<FieldOrder>, &'static str> {
        if self.form != Form::Media100 {
            let first = self.pictures.first().ok_or(HEADER_NOT_FOUND)?;
            let holds_fields = first.is_a_field(height);
            let (fields, previews) =
                self.pictures[1..].split_at(usize::from(holds_fields && self.pictures.len() > 1));
            // At a second field of another size FFmpeg drops the first and starts a new frame, which can be the
            // smaller picture alone.
            let is_smaller = width < first.columns.into() || height < first.rows.into();
            if self.unended
                || (is_smaller && !previews.is_empty())
                || !fields.iter().all(|field| field.has_the_size_of(*first))
                || !previews.iter().all(|other| other.is_a_preview_of(*first))
            {
                return Err(PICTURES_NOT_SHOWN);
            }
            if !holds_fields {
                return Ok(None);
            }
            if first.jpeg_ls {
                return Err(JPEG_LS_FIELDS);
            }
            if self.form == Form::FormatB && self.pictures.len() < 2 {
                return Err(FIELD_ALONE);
            }
            if let Some(fault) = self.fault {
                return Err(fault);
            }
        }
        Ok(Some(if self.bottom_first {
            FieldOrder::BottomFieldFirst
        } else {
            FieldOrder::TopFieldFirst
        }))
    }

    /// Whether FFmpeg turns the frames upside down, which gives each field the rows of the other.
    pub(crate) fn upside_down(&self) -> bool {
        self.upside_down
    }
}

/// Whether the configuration or a comment of an Avid file says that the bottom field is coded first, or
/// `None` where it does not say. As `parse_avid` in `libavcodec/mjpegdec.c` reads it.
fn avid_states_the_bottom_field_first(stated: &[u8]) -> Option<bool> {
    const SYSTEM: usize = 12;
    match stated.get(SYSTEM) {
        Some(1) => Some(true),
        Some(2) => Some(false),
        _ => None,
    }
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

    /// A picture with this number of rows.
    fn with_rows(rows: u8) -> Vec<u8> {
        with_size(rows, 64)
    }

    /// A picture with this number of rows and columns.
    fn with_size(rows: u8, columns: u8) -> Vec<u8> {
        let mut picture = with_segments(&[]);
        let height = picture.len() - 9;
        assert_eq!(picture[height..height + 3], [32, 0, 64]);
        picture[height] = rows;
        picture[height + 2] = columns;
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

    /// Two pictures of 64x32 in a packet of format B. The first states where the second one starts.
    fn format_b_packet() -> Vec<u8> {
        let mut picture = vec![0; 40];
        picture[31] = 40;
        picture.extend([0, 8, 8, 0, 32, 0, 64]);
        let mut packet = [&picture[..], &picture].concat();
        packet[19] = 47;
        packet
    }

    /// What a frame of 64 rows holds after a packet of these pictures.
    fn frame_of(
        weave: &mut Weave,
        pictures: &[Vec<u8>],
    ) -> Result<Option<FieldOrder>, &'static str> {
        weave.packet(&pictures.concat());
        weave.field_order(64, 64)
    }

    const AVID: [u8; 13] = [0x2c, 0, 0, 0, 0x18, 0, 0, 0, 0, 0, 0, 0, 0];

    /// What Avid writes for this television system after the name `start`.
    fn avid(start: &[u8], system: u8) -> Vec<u8> {
        let mut stated = AVID.to_vec();
        stated[..start.len()].copy_from_slice(start);
        stated[12] = system;
        stated
    }

    #[test]
    fn the_configuration_of_an_avid_file_gives_the_field_coded_first() {
        let field = with_segments(&[]);
        for (bottom_first, configuration, expected) in [
            (false, avid(&[], 1), FieldOrder::BottomFieldFirst),
            (true, avid(&[], 2), FieldOrder::TopFieldFirst),
            (true, avid(&[], 3), FieldOrder::BottomFieldFirst),
            (
                true,
                avid(&[], 2)[..12].to_vec(),
                FieldOrder::BottomFieldFirst,
            ),
            (true, avid(&[0x2d], 2), FieldOrder::BottomFieldFirst),
            (false, avid(&[0x2d], 1), FieldOrder::TopFieldFirst),
            (true, Vec::new(), FieldOrder::BottomFieldFirst),
            (false, Vec::new(), FieldOrder::TopFieldFirst),
        ] {
            let mut weave = Weave::new(Form::Jpeg, bottom_first, &configuration);
            let order = frame_of(&mut weave, &[field.clone(), field.clone()]);
            assert_eq!(
                order,
                Ok(Some(expected)),
                "{bottom_first} {configuration:?}"
            );
        }
    }

    #[test]
    fn a_comment_of_avid_gives_the_field_coded_first() {
        use FieldOrder::{BottomFieldFirst, TopFieldFirst};

        let field = |text: &[u8]| with_segments(&[(COMMENT[1], text, b"")]);
        let ntsc = field(&avid(b"AVID", 1));
        let pal = field(&avid(b"AVID", 2));
        let other = field(&avid(b"Avid", 1));
        let none = with_segments(&[]);

        let mut weave = Weave::new(Form::Jpeg, true, &avid(&[], 1));
        for pictures in [[pal.clone(), pal.clone()], [none.clone(), other]] {
            assert_eq!(frame_of(&mut weave, &pictures), Ok(Some(TopFieldFirst)));
        }
        assert_eq!(
            frame_of(&mut weave, &[pal.clone(), ntsc.clone()]),
            Err(FIELD_ORDER_CHANGES)
        );
        let mut weave = Weave::new(Form::Jpeg, false, &[]);
        assert_eq!(
            frame_of(&mut weave, &[ntsc.clone(), none.clone()]),
            Ok(Some(BottomFieldFirst))
        );
        // The first picture is woven before the comment of the second one.
        let mut weave = Weave::new(Form::Jpeg, false, &[]);
        assert_eq!(
            frame_of(&mut weave, &[none, ntsc]),
            Err(FIELD_ORDER_CHANGES)
        );
    }

    #[test]
    fn a_comment_of_two_programs_turns_the_frames_upside_down() {
        for (text, expected) in [
            (&b"Intel(R) JPEG Library, version 1.51"[..], true),
            (b"Metasoft MJPEG Codec", true),
            (b"Intel(R) JPEG Library, version 2.0", false),
            (b"Lavc", false),
        ] {
            let mut weave = Weave::new(Form::Jpeg, false, &[]);
            weave.packet(&with_segments(&[(COMMENT[1], text, b"")]));
            weave.packet(&with_segments(&[]));
            assert_eq!(weave.upside_down(), expected);
        }
    }

    #[test]
    fn a_frame_higher_than_its_first_picture_holds_two_fields() {
        let jpeg = [with_segments(&[]), with_segments(&[])].concat();
        for (form, packet) in [(Form::Jpeg, jpeg), (Form::FormatB, format_b_packet())] {
            let mut weave = Weave::new(form, false, &[]);
            weave.packet(&packet);
            // Avid's files crop the frame to fewer rows than its two fields have.
            for height in [64, 44] {
                assert_eq!(
                    weave.field_order(64, height),
                    Ok(Some(FieldOrder::TopFieldFirst))
                );
            }
            for height in [43, 32] {
                assert_eq!(weave.field_order(64, height), Err(PICTURES_NOT_SHOWN));
            }
        }
        let mut weave = Weave::new(Form::Media100, true, &[]);
        weave.packet(&[]);
        assert_eq!(
            weave.field_order(64, 64),
            Ok(Some(FieldOrder::BottomFieldFirst))
        );
    }

    #[test]
    fn a_frame_of_one_picture_holds_no_fields() {
        let picture = with_segments(&[]);
        // A preview behind the picture has another size.
        let preview = with_rows(16);
        let mut weave = Weave::new(Form::Jpeg, false, &[]);
        weave.packet(&picture);
        assert_eq!(weave.field_order(64, 32), Ok(None));
        weave.packet(&[picture, preview].concat());
        assert_eq!(weave.field_order(64, 32), Ok(None));
        // Pictures inside a segment do not count.
        weave.packet(&with_segments(&[(0xe1, b"Exif", &with_segments(&[]))]));
        assert_eq!(weave.field_order(64, 32), Ok(None));
        weave.packet(&[0xff, 0xd8, 0xff, 0xd9]);
        assert_eq!(weave.field_order(64, 32), Err(HEADER_NOT_FOUND));
    }

    #[test]
    fn a_picture_that_ffmpeg_leaves_out_is_refused() {
        for (height, rows) in [
            (120, &[120, 119][..]),
            (119, &[119, 120]),
            (64, &[32, 32, 32, 32]),
            (64, &[32, 32, 31]),
            (32, &[32, 8, 32]),
            // Larger ones, and a second field of another size, at which FFmpeg drops the first.
            (32, &[32, 34]),
            (32, &[32, 64]),
            (64, &[32, 64]),
            (30, &[32, 30]),
            (16, &[32, 16]),
        ] {
            let mut weave = Weave::new(Form::Jpeg, false, &[]);
            let packet: Vec<u8> = rows.iter().copied().flat_map(with_rows).collect();
            weave.packet(&packet);
            assert_eq!(
                weave.field_order(64, height),
                Err(PICTURES_NOT_SHOWN),
                "{rows:?}"
            );
        }
        // Previews that are smaller by two rows and more, and two fields that differ by one row.
        for (height, rows, expected) in [
            (120, &[120, 118, 60][..], None),
            (63, &[32, 31, 16], Some(FieldOrder::TopFieldFirst)),
        ] {
            let mut weave = Weave::new(Form::Jpeg, false, &[]);
            let packet: Vec<u8> = rows.iter().copied().flat_map(with_rows).collect();
            weave.packet(&packet);
            assert_eq!(weave.field_order(64, height), Ok(expected), "{rows:?}");
        }
        // A first picture without its end marker, before pictures that could be previews.
        for second in [with_rows(16), with_size(32, 16)] {
            let mut weave = Weave::new(Form::Jpeg, false, &[]);
            let mut first = with_rows(32);
            first.truncate(first.len() - 2);
            weave.packet(&[&first[..], &second].concat());
            assert_eq!(weave.field_order(64, 32), Err(PICTURES_NOT_SHOWN));
            // FFmpeg adds a marker that is missing at the end of the packet.
            weave.packet(&first);
            assert_eq!(weave.field_order(64, 32), Ok(None));
        }
        // A second picture of 32 rows that is wider or narrower than the first, and the width of the frame.
        for (columns, width, expected) in [
            (65, 64, Err(PICTURES_NOT_SHOWN)),
            (63, 64, Ok(None)),
            (63, 63, Err(PICTURES_NOT_SHOWN)),
        ] {
            let mut weave = Weave::new(Form::Jpeg, false, &[]);
            weave.packet(&[with_rows(32), with_size(32, columns)].concat());
            assert_eq!(weave.field_order(width, 32), expected, "{columns} {width}");
        }
        // The same in format B, with a second picture of 30 rows.
        let mut packet = format_b_packet();
        assert_eq!(packet[91], 32);
        packet[91] = 30;
        let mut weave = Weave::new(Form::FormatB, false, &[]);
        weave.packet(&packet);
        assert_eq!(weave.field_order(64, 30), Err(PICTURES_NOT_SHOWN));
        assert_eq!(weave.field_order(64, 32), Ok(None));
    }

    #[test]
    fn two_jpeg_ls_fields_are_refused() {
        let mut field = with_segments(&[]);
        field[3] = 0xf7;
        let mut weave = Weave::new(Form::Jpeg, false, &[]);
        assert_eq!(frame_of(&mut weave, &[field.clone()]), Err(JPEG_LS_FIELDS));
        assert_eq!(weave.field_order(64, 32), Ok(None));
    }

    #[test]
    fn a_packet_of_format_b_with_one_field_is_refused() {
        let packet = format_b_packet();
        for second in [0, 93, u32::MAX] {
            let mut damaged = packet.clone();
            damaged[16..20].copy_from_slice(&second.to_be_bytes());
            let mut weave = Weave::new(Form::FormatB, false, &[]);
            weave.packet(&damaged);
            assert_eq!(weave.field_order(64, 64), Err(FIELD_ALONE), "{second}");
            assert_eq!(weave.field_order(64, 32), Ok(None), "{second}");
        }
        for frame_header in [88, u32::MAX] {
            let mut damaged = packet[..47].to_vec();
            damaged[28..32].copy_from_slice(&frame_header.to_be_bytes());
            let mut weave = Weave::new(Form::FormatB, false, &[]);
            weave.packet(&damaged);
            assert_eq!(
                weave.field_order(64, 64),
                Err(HEADER_NOT_FOUND),
                "{frame_header}"
            );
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
