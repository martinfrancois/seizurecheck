//! Reads how the visual object headers of an MPEG-4 Part 2 stream describe the colours, and the
//! frame rate its video object layer header states.
//!
//! FFmpeg's MPEG-4 decoder copies the range of a visual object header to its decoder context
//! only when the header has a video signal type, and the primaries, the transfer function and
//! the matrix only when it states them (`mpeg4_decode_visual_object` in
//! `libavcodec/mpeg4videodec.c`). A frame takes its tags from the context, so a frame whose header
//! states no colours, or that has no header before it, carries those of another header. FFmpeg reads a
//! packet up to its first picture (`ff_mpeg4_parse_picture_header`), so it passes over a header after one,
//! unless the packet holds packed B-frames. Why:
//! `docs/adr/0196-frames-of-other-codecs-get-a-verdict-only-where-their-headers-describe-the-colours-alike.md`.

use crate::colour_descriptions::{self, Description, Descriptions, Headers, Mixed};
use crate::h264::Bits;
use crate::info::Rational;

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
/// The start codes `VOL_STARTCODE` to `VOL_STARTCODE_MAX`, which start a video object layer.
const VIDEO_OBJECT_LAYERS: std::ops::RangeInclusive<u8> = 0x20..=0x2f;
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
        let mut after_a_picture = false;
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
                    match visual_object(&mut Bits::new(after)) {
                        // Another decoder can read this header, and FFmpeg passes it over.
                        Some(description) if after_a_picture => {
                            self.descriptions.take_and_require_alike(description);
                        }
                        Some(description) => self.descriptions.take(description),
                        None => {}
                    }
                }
                // A frame before any header takes the tags the context holds, which may come
                // from a later header.
                PICTURE => {
                    after_a_picture = true;
                    if self.descriptions.is_empty() {
                        self.descriptions.take(Description::None);
                    }
                }
                _ => {}
            }
        }
    }
}

/// The frame rate the first video object layer header of some bytes states: its time
/// resolution in ticks per second over the ticks of its fixed picture duration. `None` when the
/// header states no fixed duration, as FFmpeg's encoder writes it, or when the bytes hold no such
/// header that FFmpeg reads. Each picture still states its own time.
///
/// FFmpeg gives its decoder the resolution over the fixed duration, or over 1 without one, so
/// FFmpeg's rate of a stream without a fixed duration is the resolution, which counts ticks and
/// not frames (`decode_vol_header` in `libavcodec/mpeg4videodec.c`). Why:
/// `docs/adr/0208-an-elementary-stream-has-the-frame-rate-its-headers-state.md`.
pub(crate) fn fixed_frame_rate(configuration: &[u8]) -> Option<Rational> {
    let mut rest = configuration;
    while let Some(at) = rest.windows(3).position(|window| window == [0, 0, 1]) {
        let (&code, after) = rest[at + 3..].split_first()?;
        if VIDEO_OBJECT_LAYERS.contains(&code) {
            return video_object_layer(&mut Bits::new(after));
        }
        rest = after;
    }
    None
}

/// Reads a video object layer header as `decode_vol_header` does, up to the fixed picture
/// duration. The headers of the studio profiles, which FFmpeg reads in another way, give `None`.
fn video_object_layer(bits: &mut Bits) -> Option<Rational> {
    /// `SIMPLE_STUDIO_VO_TYPE` and `CORE_STUDIO_VO_TYPE`.
    const STUDIO_TYPES: [u32; 2] = [14, 15];
    /// `FF_ASPECT_EXTENDED`: the pixel shape follows as a width and a height of 8 bits each.
    const EXTENDED_ASPECT: u32 = 15;
    /// `GRAY_SHAPE`.
    const GRAY_SHAPE: u32 = 3;
    /// The bits of the parameters of the video buffering verifier, their markers counted.
    const BUFFER_PARAMETERS: u32 = 79;
    bits.skip(1)?; // random_accessible_vol
    if STUDIO_TYPES.contains(&bits.take(8)?) {
        return None;
    }
    // is_object_layer_identifier
    let version = if bits.take(1)? == 1 {
        let version = bits.take(4)?;
        bits.skip(3)?; // video_object_layer_priority
        version
    } else {
        1
    };
    // aspect_ratio_info
    if bits.take(4)? == EXTENDED_ASPECT {
        bits.skip(8 + 8)?;
    }
    // vol_control_parameters
    if bits.take(1)? == 1 {
        bits.skip(2 + 1)?; // chroma_format, low_delay
        // vbv_parameters
        if bits.take(1)? == 1 {
            bits.skip(BUFFER_PARAMETERS)?;
        }
    }
    // video_object_layer_shape
    if bits.take(2)? == GRAY_SHAPE && version != 1 {
        bits.skip(4)?; // video_object_layer_shape_extension
    }
    bits.skip(1)?; // marker_bit
    let resolution = bits.take(16)?; // vop_time_increment_resolution
    bits.skip(1)?; // marker_bit
    // fixed_vop_rate
    if bits.take(1)? == 0 {
        return None;
    }
    // FFmpeg reads the duration in as many bits as a tick count below the resolution needs,
    // at least one.
    let length = resolution.checked_sub(1)?.bit_width().max(1);
    let duration = bits.take(length)?; // fixed_vop_time_increment
    Rational::new((
        i32::try_from(resolution).ok()?,
        i32::try_from(duration).ok()?,
    ))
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
        check.err().map_or_default(|mixed| mixed.to_string())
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
    fn a_header_after_a_picture_of_its_packet_has_to_describe_the_colours_alike() {
        const BT601: &str = "0001 1 101 0 1 00000110 00000110 00000110";
        let configuration = visual_object_header(BT709);
        for (packet, read) in [
            ([visual_object_header(BT601), A_PICTURE.to_vec()], true),
            ([A_PICTURE.to_vec(), visual_object_header(BT709)], true),
            ([A_PICTURE.to_vec(), visual_object_header(BT601)], false),
        ] {
            let mut descriptions = ColourDescriptions::new(&configuration);
            assert_eq!(descriptions.packet(&A_PICTURE), Ok(()));
            let packet = packet.concat();
            assert_eq!(descriptions.packet(&packet).is_ok(), read, "{packet:02x?}");
        }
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

    /// A video object layer header of the simple profile with a rectangular shape, up to its
    /// time resolution, which `rest` starts with.
    fn video_object_layer_header(before_the_shape: &str, rest: &str) -> Vec<u8> {
        [
            vec![0, 0, 1, *VIDEO_OBJECT_LAYERS.start()],
            from_bits(&format!("0 00000001 {before_the_shape} 00 1 {rest}")),
        ]
        .concat()
    }

    #[test]
    fn the_fixed_rate_of_a_video_object_layer_header_is_read() {
        let rate = |numerator, denominator| Some(Rational::new((numerator, denominator)).unwrap());
        // 30000 ticks a second, and a fixed duration of 1001 ticks in 15 bits.
        let ntsc = "0111010100110000 1 1 000001111101001";
        let header = video_object_layer_header("0 0001 0", ntsc);
        assert_eq!(fixed_frame_rate(&header), rate(30_000, 1001));
        // Before it, a visual object header; inside it, an identifier, an extended pixel shape
        // and the parameters of the buffering verifier.
        let parameters = format!("1 01 1 1 {}", "0".repeat(79));
        let header = video_object_layer_header(
            &format!("1 0001 001 1111 00001010 00001011 {parameters}"),
            ntsc,
        );
        let stream = [visual_object_header(NO_SIGNAL_TYPE), header].concat();
        assert_eq!(fixed_frame_rate(&stream), rate(30_000, 1001));
        // 25 ticks a second, one tick per picture in 5 bits.
        let header = video_object_layer_header("0 0001 0", "0000000000011001 1 1 00001");
        assert_eq!(fixed_frame_rate(&header), rate(25, 1));
        // One tick a second takes one bit.
        let header = video_object_layer_header("0 0001 0", "0000000000000001 1 1 1");
        assert_eq!(fixed_frame_rate(&header), rate(1, 1));
    }

    #[test]
    fn a_video_object_layer_header_without_a_fixed_rate_states_none() {
        let header = video_object_layer_header("0 0001 0", "0000000000011110 1 0");
        assert_eq!(fixed_frame_rate(&header), None);
        // A fixed duration of zero ticks, and a resolution of zero, which FFmpeg refuses.
        let header = video_object_layer_header("0 0001 0", "0000000000011110 1 1 00000");
        assert_eq!(fixed_frame_rate(&header), None);
        let header = video_object_layer_header("0 0001 0", "0000000000000000 1 1 1");
        assert_eq!(fixed_frame_rate(&header), None);
        assert_eq!(fixed_frame_rate(&[]), None);
        // FFmpeg reads the header of a studio profile in another way.
        let studio = [
            vec![0, 0, 1, *VIDEO_OBJECT_LAYERS.start()],
            from_bits("0 00001110 0 0001 0 00 1 0000000000011001 1 1 00001"),
        ]
        .concat();
        assert_eq!(fixed_frame_rate(&studio), None);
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
