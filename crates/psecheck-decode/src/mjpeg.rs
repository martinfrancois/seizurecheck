//! Reads whether each picture of a Motion JPEG stream carries the comment that states the
//! narrow range.
//!
//! FFmpeg's Motion JPEG decoder takes a comment segment `CS=ITU601` as a sign that the samples
//! use the narrow range, and keeps that for every later picture of the stream
//! (`mjpeg_decode_com` and `ff_mjpeg_decode_sof` in `libavcodec/mjpegdec.c`). FFmpeg's encoder
//! writes the comment for narrow-range pictures, so a picture without it after one with it comes
//! out with the narrow range in place of the full range. Why:
//! `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use std::fmt;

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
