//! Reads how the visual object headers of an MPEG-4 Part 2 stream describe the colours.
//!
//! FFmpeg's MPEG-4 decoder copies the range of a visual object header to its decoder context
//! only when the header has a video signal type, and the primaries, the transfer function and
//! the matrix only when it states them (`mpeg4_decode_visual_object` in
//! `libavcodec/mpeg4videodec.c`). A frame takes its tags from the context, so a frame whose header
//! states no colours, or that has no header before it, carries those of another header. Why:
//! `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use crate::colour_descriptions::{self, Description, Descriptions, Headers, Mixed};
use crate::h264::Bits;

/// The headers of MPEG-4 Part 2 that state the colours.
const VISUAL_OBJECT_HEADERS: Headers = Headers {
    one: "visual object header",
    many: "visual object headers",
    short: "header",
};

/// `VOS_STARTCODE`, which starts a visual object sequence.
const VISUAL_OBJECT_SEQUENCE: u8 = 0xb0;
/// `VISUAL_OBJ_STARTCODE`.
const VISUAL_OBJECT: u8 = 0xb5;
/// `VOP_STARTCODE`, which starts a picture.
const PICTURE: u8 = 0xb6;
/// `AV_PROFILE_MPEG4_SIMPLE_STUDIO`: a visual object of this profile has no video signal type.
const SIMPLE_STUDIO: u8 = 14;

/// The colour descriptions of the visual object headers of one MPEG-4 Part 2 stream.
#[derive(Debug)]
pub(crate) struct ColourDescriptions {
    /// Whether a visual object sequence header named the simple studio profile, whose visual
    /// object headers FFmpeg reads in another way.
    studio: bool,
    descriptions: Descriptions,
}

impl ColourDescriptions {
    /// Starts with the decoder configuration the stream carries, which FFmpeg reads before the
    /// first packet.
    pub(crate) fn new(configuration: &[u8]) -> Self {
        let mut descriptions = Self {
            studio: false,
            descriptions: Descriptions::new("MPEG-4 Part 2", VISUAL_OBJECT_HEADERS),
        };
        descriptions.units(configuration);
        descriptions
    }

    /// Reads a packet of the stream. An error once a visual object header, in this packet or
    /// one before, describes the colours in another way than the first, or than the frames
    /// before the first header.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Mixed> {
        self.units(data);
        self.descriptions.check()
    }

    /// Takes the headers among the units of some bytes, which follow start codes.
    fn units(&mut self, data: &[u8]) {
        let mut rest = data;
        while let Some(at) = rest.windows(3).position(|window| window == [0, 0, 1]) {
            let Some((&code, after)) = rest[at + 3..].split_first() else {
                return;
            };
            rest = after;
            match code {
                VISUAL_OBJECT_SEQUENCE => {
                    // `mpeg4_decode_profile_level`: the profile in the high four bits, the
                    // level in the low four.
                    if let Some(&profile_and_level) = after.first() {
                        let level = profile_and_level & 0xf;
                        self.studio =
                            profile_and_level >> 4 == SIMPLE_STUDIO && (1..9).contains(&level);
                    }
                }
                VISUAL_OBJECT if !self.studio => {
                    if let Some(description) = visual_object(&mut Bits::new(after)) {
                        self.descriptions.take(description);
                    }
                }
                // A frame before any header takes the tags the context holds, which may come
                // from a later header.
                PICTURE if self.descriptions.is_empty() => {
                    self.descriptions.take(Description::None);
                }
                _ => {}
            }
        }
    }
}

/// Reads a visual object header as `mpeg4_decode_visual_object` does. `None` for a visual object
/// that is neither a video nor a still texture, which leaves the context as it is.
fn visual_object(bits: &mut Bits) -> Option<Description> {
    /// `VOT_VIDEO_ID` and `VOT_STILL_TEXTURE_ID`.
    const READ_TYPES: [u32; 2] = [1, 2];
    let Some(is_identified) = bits.take(1) else {
        return Some(Description::Unread);
    };
    if is_identified == 1 && bits.skip(4 + 3).is_none() {
        return Some(Description::Unread);
    }
    let Some(kind) = bits.take(4) else {
        return Some(Description::Unread);
    };
    if !READ_TYPES.contains(&kind) {
        return None;
    }
    Some(colour_descriptions::video_signal_type(bits).unwrap_or(Description::Unread))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour_descriptions::from_bits;

    /// A visual object sequence of the simple profile, level 1.
    const SEQUENCE: [u8; 5] = [0, 0, 1, VISUAL_OBJECT_SEQUENCE, 1];
    /// A picture, of which only the start code counts.
    const A_PICTURE: [u8; 5] = [0, 0, 1, PICTURE, 0];

    /// A visual object header with an identifier, whose type and signal type follow.
    fn visual_object_header(rest: &str) -> Vec<u8> {
        [
            vec![0, 0, 1, VISUAL_OBJECT],
            from_bits(&format!("1 0001 001 {rest}")),
        ]
        .concat()
    }

    fn message(check: Result<(), Mixed>) -> String {
        check
            .err()
            .map(|mixed| mixed.to_string())
            .unwrap_or_default()
    }

    const BT709: &str = "0001 1 101 0 1 00000001 00000001 00000001";
    const NO_SIGNAL_TYPE: &str = "0001 0";

    #[test]
    fn the_colour_description_of_a_visual_object_header_is_read() {
        let read = |rest: &str| visual_object(&mut Bits::new(&from_bits(rest)));
        assert_eq!(
            read(&format!("1 0001 001 {BT709}")),
            Some(Description::SignalType {
                full_range: false,
                colours: Some([1, 1, 1])
            })
        );
        assert_eq!(
            read("0 0010 1 101 1 0"),
            Some(Description::SignalType {
                full_range: true,
                colours: None
            })
        );
        assert_eq!(
            read(&format!("0 {NO_SIGNAL_TYPE}")),
            Some(Description::None)
        );
        // Another type of visual object changes nothing.
        assert_eq!(read("0 0011 1"), None);
        assert_eq!(read("0 0001 1 101 0 1 0000"), Some(Description::Unread));
    }

    #[test]
    fn headers_that_describe_the_colours_differently_are_refused() {
        let configuration = [SEQUENCE.to_vec(), visual_object_header(NO_SIGNAL_TYPE)].concat();
        let mut descriptions = ColourDescriptions::new(&configuration);
        assert_eq!(descriptions.packet(&A_PICTURE), Ok(()));
        let again = [visual_object_header(NO_SIGNAL_TYPE), A_PICTURE.to_vec()].concat();
        assert_eq!(descriptions.packet(&again), Ok(()));
        let packet = [visual_object_header(BT709), A_PICTURE.to_vec()].concat();
        assert_eq!(
            message(descriptions.packet(&packet)),
            "the visual object headers of the MPEG-4 Part 2 stream describe the colours in two \
             ways (none, then narrow range, primaries 1, transfer function 1, matrix 1), and \
             FFmpeg can give a frame the colour tags of another header than its own"
        );
    }

    #[test]
    fn frames_before_the_first_header_count_as_described_by_none() {
        let mut descriptions = ColourDescriptions::new(&[]);
        assert_eq!(descriptions.packet(&A_PICTURE), Ok(()));
        let packet = [visual_object_header(BT709), A_PICTURE.to_vec()].concat();
        assert!(descriptions.packet(&packet).is_err());
        let mut descriptions = ColourDescriptions::new(&[]);
        assert_eq!(descriptions.packet(&packet), Ok(()));
        assert_eq!(descriptions.packet(&A_PICTURE), Ok(()));
    }

    #[test]
    fn the_visual_object_headers_of_the_studio_profile_are_passed_over() {
        let studio = [0, 0, 1, VISUAL_OBJECT_SEQUENCE, SIMPLE_STUDIO << 4 | 1];
        let configuration = [studio.to_vec(), visual_object_header(NO_SIGNAL_TYPE)].concat();
        let mut descriptions = ColourDescriptions::new(&configuration);
        let packet = [visual_object_header(BT709), A_PICTURE.to_vec()].concat();
        assert_eq!(descriptions.packet(&packet), Ok(()));
    }
}
