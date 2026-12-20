//! Reads every start code, every header and the start of every slice of an MPEG-1 or MPEG-2 video
//! stream, and says whether each is inside the set of streams seizurecheck gives a verdict for.
//!
//! FFmpeg's decoder accepts many streams the standards do not allow and decodes some of them,
//! without an error, to pictures no decoder that follows the standards shows. So seizurecheck does
//! not list the streams to refuse. It reads the stream itself, and a stream gets a verdict only
//! when all of it is inside a stated set: the start codes of a video stream in the order the
//! standards give, header values FFmpeg decodes as the standards say, one whole frame picture in
//! each packet, and slices that start in raster order and leave no macroblock row out. The
//! macroblocks themselves stay FFmpeg's to read. The set, element by element, with the reason for
//! each: `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.
//!
//! "M2" below is ISO/IEC 13818-2, cited by the clauses that decoders give for its syntax tables,
//! and "M1" is the Draft International Standard of ISO/IEC 11172-2. No edition of either text is
//! part of this repository.

use std::fmt;
use std::ops::RangeInclusive;

use crate::info::Rational;
use seizurecheck_core::frame::FieldOrder;
use seizurecheck_core::presentation::ChromaFieldLayout;

/// The prefix every start code begins with, M2 6.2.1.
pub(crate) const START_CODE_PREFIX: [u8; 3] = [0, 0, 1];

/// The start code values of a video stream, M2 table 6-1.
mod code {
    use std::ops::RangeInclusive;

    pub(super) const PICTURE: u8 = 0x00;
    pub(super) const SLICES: RangeInclusive<u8> = 0x01..=0xAF;
    pub(super) const USER_DATA: u8 = 0xB2;
    pub(super) const SEQUENCE_HEADER: u8 = 0xB3;
    pub(super) const SEQUENCE_ERROR: u8 = 0xB4;
    pub(super) const EXTENSION: u8 = 0xB5;
    pub(super) const SEQUENCE_END: u8 = 0xB7;
    pub(super) const GROUP: u8 = 0xB8;
}

/// The identifiers of the extensions, M2 table 6-2.
mod extension {
    pub(super) const SEQUENCE: u8 = 1;
    pub(super) const SEQUENCE_DISPLAY: u8 = 2;
    pub(super) const QUANT_MATRIX: u8 = 3;
    pub(super) const COPYRIGHT: u8 = 4;
    pub(super) const SEQUENCE_SCALABLE: u8 = 5;
    pub(super) const PICTURE_DISPLAY: u8 = 7;
    pub(super) const PICTURE_CODING: u8 = 8;
    pub(super) const PICTURE_SPATIAL_SCALABLE: u8 = 9;
    pub(super) const PICTURE_TEMPORAL_SCALABLE: u8 = 10;
}

/// The sequence end code, which ends a video sequence, M2 6.2.2.
pub(crate) const SEQUENCE_END_CODE: [u8; 4] = [0, 0, 1, code::SEQUENCE_END];

/// The most macroblock rows a picture inside the set has: the slice start codes 01 to AF name
/// 175 rows. A taller MPEG-2 picture carries `slice_vertical_position_extension` in every slice,
/// M2 6.2.4, which seizurecheck does not read, and an MPEG-1 picture cannot name a lower row at all.
/// The standard asks for the extension above 2,800 lines and FFmpeg reads it above 175 rows
/// (`mpeg_decode_slice` in `libavcodec/mpeg12dec.c`), which differ for an interlaced sequence of
/// 2,785 to 2,800 lines; 175 rows is inside both.
const MOST_ROWS: u8 = *code::SLICES.end();

/// The width and height of a macroblock in luma samples, M2 6.1.1.1.
const MACROBLOCK: u32 = 16;

/// The `frame_rate_code` values that M2 table 6-4 and M1 2.4.3.2 give a rate.
pub(crate) const FRAME_RATE_CODES: RangeInclusive<u8> = 1..=8;

/// The pictures per second of each code of [`FRAME_RATE_CODES`], from code 1 on, as frames over
/// seconds: M2 table 6-4 and M1 2.4.3.2.
const FRAME_RATES: [(u32, u32); *FRAME_RATE_CODES.end() as usize] = [
    (24_000, 1001),
    (24, 1),
    (25, 1),
    (30_000, 1001),
    (30, 1),
    (50, 1),
    (60_000, 1001),
    (60, 1),
];

/// The pictures per second of a `frame_rate_code`, when the code is one of [`FRAME_RATE_CODES`].
pub(crate) fn frame_rate(code: u8) -> Option<Rational> {
    let index = usize::from(code.checked_sub(*FRAME_RATE_CODES.start())?);
    let &(numerator, denominator) = FRAME_RATES.get(index)?;
    Some(Rational {
        numerator,
        denominator,
    })
}

/// The fewest bytes an element of a video stream has: its start code alone, as a sequence end
/// code is. Fewer zero bytes in a row cannot stand where an element was, so they are stuffing
/// without a further look. That many or more could be an element overwritten with zeros.
const SHORTEST_ELEMENT: usize = SEQUENCE_END_CODE.len();

/// The fewest bytes a picture header has with its start code: the 32 bits of the code and
/// `temporal_reference`, `picture_coding_type`, `vbv_delay` and `extra_bit_picture` of an I
/// picture, 30 bits, M1 2.4.2.5 and M2 6.2.3.
const SHORTEST_PICTURE_HEADER: usize = 8;

/// The fewest bytes a picture coding extension has with its start code: the 32 bits of the code
/// and 34 bits up to `composite_display_flag`, M2 6.2.3.1.
const SHORTEST_PICTURE_CODING_EXTENSION: usize = 9;

/// How many zero bits in a row FFmpeg takes for the end of a slice: it reads nothing after them
/// in that slice (`mpeg_decode_slice` in `libavcodec/mpeg12dec.c`). That many zero bits and a 1
/// are a start code prefix, M2 5.2.3, so a stream that follows the standards has them only
/// before a start code.
const FFMPEG_END_BITS: u32 = 23;

/// The codec tags for which FFmpeg's decoder leaves the standards (`libavcodec/mpeg12dec.c`), in
/// capital letters. For `VCR2` it swaps the two chroma planes, and for `VCR2` and `BW10` it
/// returns the pictures in the order they are coded. For `SLIF` it reads the first slices of a
/// picture another way. It compares some of them whatever their case, and seizurecheck does so for
/// all. The fourth tag the decoder knows, `AVmp`, only makes it pass over a picture start code
/// in the decoder configuration, and a configuration with a picture is outside the set.
const TAGS_DECODED_ANOTHER_WAY: [[u8; 4]; 3] = [*b"VCR2", *b"BW10", *b"SLIF"];

/// Why a stream with the codec tag `tag` is outside the set, when it is. `tag` is what the
/// container gives the stream, the four characters of an AVI file for example, as FFmpeg
/// numbers them: the first character in the lowest byte.
pub(crate) fn tag_decoded_another_way(tag: u32) -> Option<Outside> {
    let tag = tag.to_le_bytes();
    TAGS_DECODED_ANOTHER_WAY
        .contains(&tag.map(|byte| byte.to_ascii_uppercase()))
        .then_some(Outside::CodecTag(tag))
}

/// How many positions from the start of user data FFmpeg looks for the mark of the `TMPGEnc`
/// encoder at (`mpeg_decode_user_data` in `libavcodec/mpeg12dec.c`).
const MARK_POSITIONS: usize = 20;
/// The mark of the `TMPGEnc` encoder in user data.
const TMPGENC_MARK: &[u8] = b"\0TMPGEXS\0";

/// An element of the video syntax, as a refusal names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Element {
    /// Where a packet starts.
    PacketStart,
    /// Where the decoder configuration of the container starts.
    ConfigurationStart,
    /// `sequence_header()`, M2 6.2.2.1.
    SequenceHeader,
    /// `sequence_extension()`, M2 6.2.2.3.
    SequenceExtension,
    /// `sequence_display_extension()`, M2 6.2.2.4.
    SequenceDisplayExtension,
    /// `user_data()`, M2 6.2.2.2.1.
    UserData,
    /// `group_of_pictures_header()`, M2 6.2.2.6.
    GroupHeader,
    /// `picture_header()`, M2 6.2.3.
    PictureHeader,
    /// `picture_coding_extension()`, M2 6.2.3.1.
    PictureCodingExtension,
    /// `quant_matrix_extension()`, M2 6.2.3.2.
    QuantMatrixExtension,
    /// `copyright_extension()`, M2 6.2.3.6.
    CopyrightExtension,
    /// `picture_display_extension()`, M2 6.2.3.3.
    PictureDisplayExtension,
    /// An extension with another identifier.
    Extension(u8),
    /// `slice()`, M2 6.2.4.
    Slice,
    /// `sequence_end_code`, M2 6.2.2.
    SequenceEndCode,
}

impl fmt::Display for Element {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PacketStart => formatter.write_str("the start of a packet"),
            Self::ConfigurationStart => {
                formatter.write_str("the start of the decoder configuration")
            }
            Self::SequenceHeader => formatter.write_str("a sequence header"),
            Self::SequenceExtension => formatter.write_str("a sequence extension"),
            Self::SequenceDisplayExtension => formatter.write_str("a sequence display extension"),
            Self::UserData => formatter.write_str("user data"),
            Self::GroupHeader => formatter.write_str("a group of pictures header"),
            Self::PictureHeader => formatter.write_str("a picture header"),
            Self::PictureCodingExtension => formatter.write_str("a picture coding extension"),
            Self::QuantMatrixExtension => formatter.write_str("a quant matrix extension"),
            Self::CopyrightExtension => formatter.write_str("a copyright extension"),
            Self::PictureDisplayExtension => formatter.write_str("a picture display extension"),
            Self::Extension(identifier) => {
                write!(formatter, "an extension with the identifier {identifier}")
            }
            Self::Slice => formatter.write_str("a slice"),
            Self::SequenceEndCode => formatter.write_str("a sequence end code"),
        }
    }
}

/// Why an MPEG-1 or MPEG-2 video stream is outside the set seizurecheck gives a verdict for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outside {
    /// A start code that is reserved or belongs to the system layer, M2 table 6-1. FFmpeg skips
    /// it without a word.
    StartCode(u8),
    /// `sequence_error_code`, which a transport puts where it lost data, M2 6.3.1.
    SequenceError,
    /// A start code prefix at the end of a packet, whose code would be in the next packet.
    StartCodeCut,
    /// A packet after the first that does not start with a start code. FFmpeg reads each packet
    /// on its own and skips what stands before the first start code.
    NoStartCode,
    /// The stream's first packet does not start with a start code: the stream starts inside a
    /// picture or a header.
    StartsInsideAPicture,
    /// Zero bytes before the first start code of a packet after the first. They follow the last
    /// slice of the picture before, where only zero bytes shown to be stuffing may stand, and
    /// seizurecheck does not follow them across packets.
    ZerosBeforeAPacket,
    /// The stream's first packet has no sequence header, and neither has the decoder
    /// configuration: the stream starts inside a sequence.
    NoSequenceHeaderFirst,
    /// A packet before the stream's first sequence header holds a sequence extension or a
    /// sequence display extension. FFmpeg's read-ahead takes the order of the frames, the frame
    /// rate or the colours of the stream from it, so the packet cannot be left out as the start
    /// of a cut recording.
    ExtensionBeforeTheFirstSequenceHeader,
    /// An element where the syntax of the standards has none: `found` follows `after`.
    Order {
        /// The element that is out of order.
        found: Element,
        /// The element it follows.
        after: Element,
    },
    /// A packet ends after `after` and holds no picture.
    NoPicture {
        /// The last element of the packet.
        after: Element,
    },
    /// A packet holds a second picture header. FFmpeg decodes the first picture and may drop the
    /// rest with no more than a warning.
    MoreThanOnePicture,
    /// The packet after a sequence end code does not start with a sequence header, M2 6.2.2.
    NoSequenceHeaderAfterAnEndCode,
    /// Bytes follow a sequence end code in its packet, or the code does not follow a slice.
    /// FFmpeg reads past such a code and keeps settings of the sequence before it.
    EndCodeNotAtTheEnd,
    /// An element ends before its last field.
    CutShort(Element),
    /// Set bits follow the last field of an element, before the next start code.
    BitsAfter(Element),
    /// As many zero bytes follow a header, an extension or user data as an element has at
    /// least. Another element overwritten with zeros, such as an extension with quantiser
    /// matrices, looks the same.
    ZerosAfter(Element),
    /// As many zero bytes stand between two slices of a picture as the headers of a picture
    /// have at least. Zeros from the middle of one picture to the middle of the next look the
    /// same, and FFmpeg decodes one picture out of the two halves.
    ZerosBetweenSlices,
    /// A slice or user data has a set bit after as many zero bits in a row as a start code
    /// prefix has. FFmpeg reads nothing after them in a slice, and a decoder that reads on
    /// finds something there. In user data they may stand where a start code was.
    BitsAfterZeros(Element),
    /// A marker bit of an element is 0.
    Marker(Element),
    /// An extension start code in an MPEG-1 stream, which M1 2.4.2.1 reserves. FFmpeg decodes
    /// what follows a sequence extension as MPEG-2 wherever it stands.
    ExtensionInMpeg1,
    /// A sequence header of an MPEG-2 stream without a sequence extension after it.
    NoSequenceExtension,
    /// A picture header of an MPEG-2 stream without a picture coding extension after it.
    NoPictureCodingExtension,
    /// A sequence scalable, picture spatial scalable or picture temporal scalable extension:
    /// the stream has a second layer.
    Scalable,
    /// A second extension of one kind after one header, M2 6.2.2.2.
    ExtensionTwice(Element),
    /// The horizontal or the vertical size of a sequence header is 0.
    NoSize,
    /// More macroblock rows than [`MOST_ROWS`].
    TooManyRows,
    /// `aspect_ratio_information` is forbidden or reserved.
    AspectRatio(u8),
    /// `frame_rate_code` is forbidden or reserved. FFmpeg decodes most such codes at 24,000/1,001
    /// frames per second with no more than a warning.
    FrameRateCode(u8),
    /// A quantiser matrix holds the value 0, which M2 6.3.11 forbids.
    ZeroInAMatrix,
    /// `chroma_format` is reserved (0) or 4:4:4.
    ChromaFormat(u8),
    /// The sequence extension gives the size more than 12 bits.
    SizeExtension,
    /// The sequence extension scales the frame rate.
    FrameRateExtension,
    /// A sequence header, a sequence extension or a sequence display extension differs from the
    /// stream's first in more than the quantiser matrices, or the display extension is there in
    /// one and missing in the other. The standards let a sequence repeat its header only with
    /// the same values, M2 6.1.1.6, and FFmpeg decodes on with part of the first.
    SequenceChanges(Element),
    /// The sequence header after a sequence end code is not the one before the code, byte for
    /// byte. FFmpeg reads it as a repeat and keeps settings of the sequence before.
    NewSequenceDiffers,
    /// A picture in an MPEG-1 stream before the first group header after a sequence header, M1
    /// 2.4.2.2.
    PictureOutsideAGroup,
    /// `picture_coding_type` is forbidden or reserved.
    CodingType(u8),
    /// A D picture of MPEG-1, which FFmpeg does not decode.
    DPicture,
    /// `full_pel_forward_vector` or `full_pel_backward_vector` is 1.
    FullPelVectors,
    /// An `f_code` is 0 or reserved, or 15 for vectors the picture uses, or the codes of an
    /// MPEG-2 picture header are not 7. FFmpeg reads 0 as 1.
    FCode,
    /// `extra_bit_picture` is 1, which M2 6.3.9 reserves.
    ExtraPictureInformation,
    /// A stream, or a sequence after a sequence end code, does not start with an I picture.
    NoIPictureFirst,
    /// The first picture after a group header is not an I picture, M2 6.1.1.7. FFmpeg predicts
    /// it from whatever picture it holds.
    GroupWithoutAnIPictureFirst,
    /// A B picture right after a sequence header, M2 6.1.1.6.
    BPictureAfterASequenceHeader,
    /// A B picture in a sequence that sets `low_delay`, M2 6.3.5.
    BPictureInALowDelaySequence,
    /// A B picture follows the first I picture of a sequence after a sequence end code. It may
    /// predict from a picture before the code, which FFmpeg still holds and a decoder that
    /// starts the sequence afresh does not.
    BPictureAfterANewSequence,
    /// A B frame of two field pictures before the stream's second I or P picture, in a group
    /// marked `closed_gop`. FFmpeg decodes it with a grey frame in place of the picture before
    /// the group. ADR 0299 shows through FFmpeg's motion vectors whether a B picture predicts
    /// from that frame, and measured them for frame pictures only.
    BFieldsFirstInAClosedGroup,
    /// B pictures follow the I picture of a group that sets `broken_link`, M2 6.3.8: the
    /// picture they predict from is gone. FFmpeg decodes and shows them.
    BrokenLink,
    /// `intra_dc_precision` is 3, 11 bits.
    DcPrecision,
    /// `picture_structure` is reserved (0).
    PictureStructure,
    /// A packet holds the first field picture of a frame and not the second. A frame coded as
    /// two field pictures is read when one packet holds both, as FFmpeg's parser makes the
    /// packets of an elementary, a program and a transport stream.
    OneFieldOfAFrame,
    /// The second field picture of a packet is not the other field of the frame the first
    /// belongs to, M2 6.1.1.4.1. FFmpeg decodes the two into one frame all the same.
    Fields(FieldMismatch),
    /// A field picture that sets `top_field_first`, `repeat_first_field` or
    /// `progressive_frame`, or stands in a progressive sequence, which M2 6.3.10 forbids.
    /// FFmpeg gives its frame a field order or a repeated field by these flags.
    FieldFlags,
    /// As many zero bytes stand between the two field pictures of a frame as the headers of a
    /// picture have at least. Zeros from the first field of one frame to the second field of a
    /// later one look the same, and FFmpeg decodes one frame out of the two fields.
    ZerosBetweenFields,
    /// The first frame of the sequence after a sequence end code is an I field picture with a P
    /// field picture. The P field may predict from the frame before the code, which FFmpeg
    /// still holds and a decoder that starts the sequence afresh does not.
    PFieldAfterANewSequence,
    /// A combination of `progressive_sequence`, `progressive_frame`, `frame_pred_frame_dct`,
    /// `top_field_first` and `repeat_first_field` that M2 6.3.10 forbids.
    FrameFlags,
    /// A matrix for chroma in a stream with 4:2:0 chroma, M2 6.3.11. FFmpeg would use it.
    ChromaMatrix,
    /// The quantiser scale code of a slice is 0, M2 6.3.16.
    QuantiserScale,
    /// No `macroblock_address_increment` of M2 table B.1 at the start of a slice.
    AddressIncrement,
    /// Macroblock stuffing in an MPEG-2 slice, which only MPEG-1 has.
    MacroblockStuffing,
    /// A slice starts outside the picture.
    SliceOutsideThePicture,
    /// The first slice of a picture does not start at its first macroblock, M2 6.1.2.
    FirstSliceNotAtTheStart,
    /// A slice does not start after the start of the slice before, in raster order. A slice
    /// written twice hides a missing one from FFmpeg's count of decoded macroblocks.
    SliceOrder,
    /// A macroblock row of an MPEG-2 picture has no slice, or its first slice does not start at
    /// its first macroblock, M2 6.1.2.
    RowWithoutASlice,
    /// The last macroblock row of an MPEG-2 picture has no slice: the picture is cut short.
    LastRowWithoutASlice,
    /// Zero bytes after the last slice of a picture that the stream does not show to be
    /// stuffing. A picture overwritten with zeros looks the same.
    UnprovenStuffing,
    /// User data that names the `TMPGEnc` encoder. FFmpeg then decodes every picture with a
    /// workaround for that encoder, which another decoder does not apply.
    EncoderWorkaround,
    /// The decoder configuration holds more than one sequence header with its extensions and a
    /// group header.
    Configuration,
    /// The decoder configuration ends in a group header, and the first packet starts with a
    /// sequence header and no group header. FFmpeg keeps `closed_gop` of the configuration's
    /// group for the first pictures, and the standards put no sequence header between a group
    /// header and its first picture, M2 6.2.2.
    ConfigurationGroupNotRepeated,
    /// The container gives the stream one of the codec tags in [`TAGS_DECODED_ANOTHER_WAY`],
    /// in capital or small letters. Holds the tag as the container gives it.
    CodecTag([u8; 4]),
    /// FFmpeg did not find the start codes seizurecheck read in a packet. Its slice decoder read
    /// one as data, and so decodes another picture than a decoder that follows the standards.
    /// Found by `crate::mpeg_start_codes`, not by [`Syntax`].
    StartCodeReadAsData,
}

/// Why two field pictures in one packet are not the two fields of one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FieldMismatch {
    /// Their temporal references differ.
    TemporalReference,
    /// Both are top fields, or both are bottom fields.
    Parity,
    /// The second has a coding type that M2 6.1.1.4.1 does not put after the first: an I field
    /// is followed by an I or a P field, a P field by a P field and a B field by a B field.
    CodingTypes,
    /// The second picture is a frame picture.
    FramePicture,
}

impl Outside {
    /// Whether a stream's first packet is refused for this because the stream starts inside a
    /// sequence, as a recording cut out of a longer stream does: before its first sequence
    /// header, inside a picture, or with a picture that needs one from before it.
    pub(crate) fn starts_inside_a_sequence(self) -> bool {
        matches!(
            self,
            Self::StartsInsideAPicture
                | Self::NoSequenceHeaderFirst
                | Self::NoIPictureFirst
                | Self::Order {
                    after: Element::PacketStart,
                    ..
                }
        )
    }

    /// Whether the stream is damaged or cut short, rather than written in a layout seizurecheck does
    /// not read. A part of a picture that no slice codes counts as damage: the profiles of
    /// MPEG-2 have a slice for every macroblock (the restricted slice structure, M2 6.1.2.2),
    /// and so has MPEG-1 (M1 2.4.1). So does a frame without one of its two field pictures.
    pub(crate) fn damaged(self) -> bool {
        matches!(
            self,
            Self::SequenceError
                | Self::CutShort(_)
                | Self::FirstSliceNotAtTheStart
                | Self::RowWithoutASlice
                | Self::LastRowWithoutASlice
                | Self::Fields(_)
        )
    }

    /// Whether a packet refused for this ends inside its frame: before the last macroblock row
    /// of a picture, or before the second field picture. A recording that stops inside its last
    /// frame ends in such a packet.
    fn ends_inside_a_frame(self) -> bool {
        matches!(self, Self::LastRowWithoutASlice | Self::OneFieldOfAFrame)
    }
}

impl fmt::Display for Outside {
    #[expect(
        clippy::too_many_lines,
        reason = "one sentence for each kind of refusal, kept in one place"
    )]
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StartCode(code) => write!(
                formatter,
                "the start code 000001{code:02X}, which is reserved or belongs to the system \
                 layer and has no place in a video stream"
            ),
            Self::SequenceError => {
                formatter.write_str("a sequence error code, which marks data lost on the way")
            }
            Self::StartCodeCut => formatter.write_str(
                "a packet of the video stream ends inside a start code. FFmpeg reads each packet \
                 on its own and misses what is cut",
            ),
            Self::NoStartCode => formatter.write_str(
                "a packet of the video stream does not start with a start code: it starts inside \
                 a picture or a header. FFmpeg reads each packet on its own and misses what is \
                 cut",
            ),
            Self::StartsInsideAPicture => formatter.write_str(
                "the video stream starts in the middle of a picture or a header, as a recording \
                 cut out of a longer stream does. seizurecheck reads a stream from a sequence header \
                 on",
            ),
            Self::ZerosBeforeAPacket => formatter.write_str(
                "zero bytes stand before the first start code of a packet, where seizurecheck cannot \
                 tell stuffing from a picture overwritten with zeros",
            ),
            Self::NoSequenceHeaderFirst => formatter.write_str(
                "the video stream starts before its first sequence header, as a recording cut \
                 out of a longer stream does. seizurecheck reads a stream from a sequence header on",
            ),
            Self::ExtensionBeforeTheFirstSequenceHeader => formatter.write_str(
                "a sequence extension or a sequence display extension stands before the first \
                 sequence header of the video stream. FFmpeg takes the order of the frames, \
                 the frame rate or the colours of the whole stream from it, so seizurecheck cannot \
                 leave out what stands before that sequence header",
            ),
            Self::Order { found, after } => write!(
                formatter,
                "{found} follows {after}, where the syntax of MPEG-1 and MPEG-2 video has none"
            ),
            Self::NoPicture { after } => write!(
                formatter,
                "a packet of the video stream ends after {after} and holds no whole picture. \
                 FFmpeg reads each packet on its own and misses what is cut"
            ),
            Self::MoreThanOnePicture => formatter.write_str(
                "a packet of the video stream holds more than one picture. FFmpeg decodes the \
                 first and may drop the rest with no more than a warning",
            ),
            Self::NoSequenceHeaderAfterAnEndCode => formatter.write_str(
                "the packet after a sequence end code does not start with a sequence header",
            ),
            Self::EndCodeNotAtTheEnd => formatter.write_str(
                "a sequence end code does not end a packet right after the last slice of a \
                 picture. FFmpeg reads past such a code and keeps settings of the sequence \
                 before it",
            ),
            Self::CutShort(element) => write!(formatter, "{element} ends before its last field"),
            Self::BitsAfter(element) => write!(
                formatter,
                "bits follow the last field of {element} that are not the zero bits of stuffing"
            ),
            Self::ZerosAfter(element) => write!(
                formatter,
                "{SHORTEST_ELEMENT} or more zero bytes follow {element}, where seizurecheck cannot \
                 tell stuffing from a part of the stream overwritten with zeros"
            ),
            Self::ZerosBetweenSlices => formatter.write_str(
                "as many zero bytes stand between two slices of a picture as the headers of a \
                 picture take, where seizurecheck cannot tell stuffing from the end of one picture \
                 and the start of the next overwritten with zeros",
            ),
            Self::BitsAfterZeros(element) => write!(
                formatter,
                "{element} has more bits after {FFMPEG_END_BITS} zero bits in a row, which the \
                 standards allow only before a start code. FFmpeg reads nothing after such zero \
                 bits in a slice"
            ),
            Self::Marker(element) => write!(formatter, "a marker bit of {element} is 0"),
            Self::ExtensionInMpeg1 => formatter.write_str(
                "an extension start code in an MPEG-1 stream. FFmpeg decodes what follows a \
                 sequence extension as MPEG-2 wherever it stands",
            ),
            Self::NoSequenceExtension => formatter.write_str(
                "a sequence header of an MPEG-2 stream without a sequence extension after it",
            ),
            Self::NoPictureCodingExtension => formatter.write_str(
                "a picture header of an MPEG-2 stream without a picture coding extension after \
                 it",
            ),
            Self::Scalable => formatter
                .write_str("an extension of a scalable stream, whose pictures need a second layer"),
            Self::ExtensionTwice(element) => {
                write!(formatter, "{element} stands twice after one header")
            }
            Self::NoSize => formatter.write_str("a sequence header with a width or height of 0"),
            Self::TooManyRows => write!(
                formatter,
                "pictures of more than {MOST_ROWS} macroblock rows, whose slices name their row \
                 with an extension"
            ),
            Self::AspectRatio(code) => write!(
                formatter,
                "the aspect ratio code {code}, which is forbidden or reserved"
            ),
            Self::FrameRateCode(code) => write!(
                formatter,
                "the frame rate code {code}, which is forbidden or reserved, so the stream \
                 states no frame rate"
            ),
            Self::ZeroInAMatrix => formatter.write_str("a quantiser matrix with the value 0"),
            Self::ChromaFormat(0) => {
                formatter.write_str("the chroma format code 0, which is reserved")
            }
            Self::ChromaFormat(_) => formatter.write_str("4:4:4 chroma"),
            Self::SizeExtension => {
                formatter.write_str("a width or height of more than 4,095 pixels")
            }
            Self::FrameRateExtension => formatter.write_str(
                "a frame rate scaled by the frame rate extension of the sequence extension",
            ),
            Self::SequenceChanges(element) => write!(
                formatter,
                "{element} differs from the stream's first in more than the quantiser matrices, \
                 or is missing where the first sequence header had one. The first may be in the \
                 decoder configuration the container stores. FFmpeg reads it as a repeat and \
                 keeps settings of the first"
            ),
            Self::NewSequenceDiffers => formatter.write_str(
                "the sequence after a sequence end code has other parameters than the one \
                 before, some of which FFmpeg would keep from before the code",
            ),
            Self::PictureOutsideAGroup => formatter.write_str(
                "a picture of an MPEG-1 stream follows a sequence header without a group of \
                 pictures header between them",
            ),
            Self::CodingType(code) => write!(
                formatter,
                "the picture coding type {code}, which is forbidden or reserved"
            ),
            Self::DPicture => formatter.write_str("a D picture, which FFmpeg does not decode"),
            Self::FullPelVectors => formatter.write_str("motion vectors in whole pixels"),
            Self::FCode => formatter.write_str(
                "a motion vector range code (f_code) that is forbidden or reserved, or missing \
                 for vectors the picture uses",
            ),
            Self::ExtraPictureInformation => {
                formatter.write_str("extra information in a picture header, which is reserved")
            }
            Self::NoIPictureFirst => formatter.write_str(
                "the video stream, or a sequence after a sequence end code, starts with a picture \
                 that is not an I picture, as a recording cut out of a longer stream does. Such \
                 a picture predicts from pictures the file does not hold",
            ),
            Self::GroupWithoutAnIPictureFirst => formatter.write_str(
                "a group of pictures that does not start with an I picture. FFmpeg predicts its \
                 first picture from whatever picture it holds",
            ),
            Self::BPictureAfterASequenceHeader => {
                formatter.write_str("a B picture right after a sequence header")
            }
            Self::BPictureInALowDelaySequence => {
                formatter.write_str("a B picture in a sequence that sets low_delay")
            }
            Self::BPictureAfterANewSequence => formatter.write_str(
                "a sequence end code ends a picture, and the picture after the first I picture \
                 of the sequence after it is a B picture, which may predict from a picture \
                 before the code",
            ),
            Self::BFieldsFirstInAClosedGroup => formatter.write_str(
                "a B frame of two field pictures stands before the second I or P picture of the \
                 stream in a group marked closed. FFmpeg decodes it with a grey frame in place \
                 of the picture before the group, and seizurecheck checks that mark for frame \
                 pictures only",
            ),
            Self::BrokenLink => formatter.write_str(
                "B pictures follow the I picture of a group of pictures that sets broken_link, \
                 so the picture they predict from is gone. FFmpeg decodes and shows them",
            ),
            Self::DcPrecision => formatter.write_str("an intra DC precision of 11 bits"),
            Self::PictureStructure => {
                formatter.write_str("the picture structure code 0, which is reserved")
            }
            Self::OneFieldOfAFrame => formatter.write_str(
                "a packet of the video stream holds one field picture of a frame and not the \
                 other. seizurecheck reads a frame coded as two field pictures when one packet \
                 holds both",
            ),
            Self::Fields(FieldMismatch::TemporalReference) => formatter.write_str(
                "the two field pictures of a packet have different temporal references, so \
                 they are not the two fields of one frame. FFmpeg decodes them into one frame",
            ),
            Self::Fields(FieldMismatch::Parity) => formatter.write_str(
                "the two field pictures of a packet are both top fields or both bottom fields, \
                 so they are not the two fields of one frame. FFmpeg decodes them into one \
                 frame",
            ),
            Self::Fields(FieldMismatch::CodingTypes) => formatter.write_str(
                "the second field picture of a frame has a coding type that cannot follow the \
                 first: an I field is followed by an I or a P field, a P field by a P field \
                 and a B field by a B field",
            ),
            Self::Fields(FieldMismatch::FramePicture) => formatter.write_str(
                "a frame picture follows the first field picture of a frame, where the second \
                 field picture belongs",
            ),
            Self::FieldFlags => formatter.write_str(
                "a field picture whose picture coding extension sets top_field_first, \
                 repeat_first_field or progressive_frame, or that stands in a progressive \
                 sequence",
            ),
            Self::ZerosBetweenFields => formatter.write_str(
                "as many zero bytes stand between the two field pictures of a frame as the \
                 headers of a picture take, where seizurecheck cannot tell stuffing from pictures \
                 overwritten with zeros",
            ),
            Self::PFieldAfterANewSequence => formatter.write_str(
                "a sequence end code ends a picture, and the first frame of the sequence after \
                 it is an I field picture with a P field picture, which may predict from a \
                 picture before the code",
            ),
            Self::FrameFlags => formatter.write_str(
                "a picture coding extension whose flags for progressive and repeated fields \
                 contradict each other or the sequence",
            ),
            Self::ChromaMatrix => formatter.write_str(
                "a quantiser matrix for chroma in a stream with 4:2:0 chroma. FFmpeg would use \
                 it",
            ),
            Self::QuantiserScale => formatter.write_str("a slice with the quantiser scale code 0"),
            Self::AddressIncrement => formatter
                .write_str("a slice that does not start with the address of its first macroblock"),
            Self::MacroblockStuffing => {
                formatter.write_str("macroblock stuffing in a slice of an MPEG-2 stream")
            }
            Self::SliceOutsideThePicture => {
                formatter.write_str("a slice that starts outside the picture")
            }
            Self::FirstSliceNotAtTheStart => formatter.write_str(
                "a picture whose first slice does not start at its first macroblock, so part of \
                 the picture is not coded",
            ),
            Self::SliceOrder => formatter.write_str(
                "a slice that does not start after the slice before it. A slice written twice \
                 hides a missing one from FFmpeg",
            ),
            Self::RowWithoutASlice => formatter.write_str(
                "a macroblock row of a picture has no slice that starts at its first macroblock, \
                 so part of the picture is not coded",
            ),
            Self::LastRowWithoutASlice => formatter.write_str(
                "the last macroblock row of a picture has no slice: the picture is cut short",
            ),
            Self::UnprovenStuffing => formatter.write_str(
                "zero bytes follow the last slice of a picture, and the stream does not show \
                 that they are stuffing: a picture overwritten with zeros looks the same",
            ),
            Self::EncoderWorkaround => formatter.write_str(
                "user data names the TMPGEnc encoder. FFmpeg then decodes every picture with a \
                 workaround for that encoder, which another decoder does not apply",
            ),
            Self::Configuration => formatter.write_str(
                "the decoder configuration holds more than a sequence header, its extensions \
                 and a group of pictures header. The container stores it, or FFmpeg takes it \
                 from the start of the first packet with a sequence header, and FFmpeg decodes \
                 it before the first packet",
            ),
            Self::ConfigurationGroupNotRepeated => formatter.write_str(
                "the decoder configuration the container stores ends in a group of pictures \
                 header, and the first packet starts with a sequence header and no such \
                 header. FFmpeg keeps a part of the configuration's for the first pictures",
            ),
            Self::CodecTag(tag) => write!(
                formatter,
                "the container marks the video with the code {}, and FFmpeg decodes video with \
                 that mark in another way than the standards say",
                tag.escape_ascii()
            ),
            Self::StartCodeReadAsData => formatter.write_str(
                "FFmpeg did not find the start codes seizurecheck read in a packet. It read one as \
                 the data of a slice, where the standards allow none, and so decodes another \
                 picture than a decoder that follows them",
            ),
        }
    }
}

/// `picture_coding_type`, M2 6.3.9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CodingType {
    /// An I picture, coded without reference to another picture.
    Intra,
    /// A P picture, predicted from the I or P picture before it.
    Predicted,
    /// A B picture, predicted from the I or P pictures on both sides of it. The decoder shows a
    /// B picture as soon as it decodes it, and any other picture only once it decodes the next
    /// one that is not a B picture, or the group ends, because B pictures in between are shown
    /// before it.
    Bidirectional,
}

/// What a group of pictures header says, M2 6.2.2.6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GroupHeader {
    /// `drop_frame_flag`: the time code leaves out picture numbers.
    pub(crate) drop_frame: bool,
    /// The hours of the time code.
    pub(crate) hours: u8,
    /// Its minutes.
    pub(crate) minutes: u8,
    /// Its seconds.
    pub(crate) seconds: u8,
    /// Its pictures.
    pub(crate) pictures: u8,
    /// `closed_gop`: the B pictures right after the group's I picture predict from that picture
    /// alone.
    pub(crate) closed: bool,
    /// `broken_link`: the group may follow an edit.
    pub(crate) broken_link: bool,
}

/// What seizurecheck read in one packet of a stream inside the set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PacketFacts {
    /// `frame_rate_code` of the sequence header the packet starts with, when it has one.
    pub(crate) rate: Option<u8>,
    /// The group of pictures header before the picture, when the packet has one.
    pub(crate) group: Option<GroupHeader>,
    /// `temporal_reference` of the picture: where it is shown in its group, modulo 1,024.
    pub(crate) reference: u16,
    /// How the picture is coded.
    pub(crate) coding_type: CodingType,
    /// Whether the zero bytes after the last slice of the picture, before a sequence end code
    /// if the packet has one, are enough to stand where an element was. The stream has to show
    /// that they are stuffing.
    pub(crate) zeros_to_prove: bool,
    /// Whether the picture repeats a field or a frame, `repeat_first_field` of M2 6.3.10, so
    /// that it is shown for longer than one picture of a time code.
    pub(crate) repeats: bool,
    /// Whether the packet ends in a sequence end code.
    pub(crate) end_code: bool,
    /// Where the picture's forward reference comes from.
    pub(crate) forward_reference: ForwardReference,
}

impl PacketFacts {
    /// Where the picture stands in display order.
    pub(crate) fn order(&self) -> PictureOrder {
        PictureOrder {
            coding_type: self.coding_type,
            reference: self.reference,
            group: self.group,
        }
    }
}

/// What places a picture in display order. A picture has it even when its other headers fail
/// the checks of a presentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PictureOrder {
    pub(crate) coding_type: CodingType,
    pub(crate) reference: u16,
    pub(crate) group: Option<GroupHeader>,
}

/// Where the forward reference of a picture comes from. The packets the decoder reads do not hold
/// it for a B picture between the first two reference pictures among them, even where the file
/// stores it before an edit list's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ForwardReference {
    /// The packets hold it, or the picture has none.
    InTheStream,
    /// The packets do not hold it, and the group is marked `closed_gop`. FFmpeg decodes the
    /// picture with a grey frame in its place, which shows the right picture only if the flag
    /// is true. The decoder refuses the picture when FFmpeg's motion vectors show that one of
    /// its macroblocks predicts from that frame. Why:
    /// `docs/adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md`.
    GreyForAClosedGroup,
    /// The packets do not hold it, and the group is not marked `closed_gop`. FFmpeg leaves
    /// the picture out.
    Missing,
}

/// A reader of the bits of one element, most significant bit first.
struct Bits<'a> {
    data: &'a [u8],
    /// The bits read so far.
    at: usize,
    /// The element read, for a refusal.
    element: Element,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], element: Element) -> Self {
        Self {
            data,
            at: 0,
            element,
        }
    }

    /// The next `count` bits, at most 32, as a number.
    fn take(&mut self, count: usize) -> Result<u32, Outside> {
        if self.left() < count {
            return Err(Outside::CutShort(self.element));
        }
        let value = self.show(count);
        self.at += count;
        Ok(value)
    }

    /// How many bits are left to read.
    fn left(&self) -> usize {
        self.data.len() * 8 - self.at
    }

    /// The next `count` bits without reading on, with zero bits past the end of the data.
    fn show(&self, count: usize) -> u32 {
        (self.at..self.at + count).fold(0, |value, at| {
            let byte = self.data.get(at / 8).copied().unwrap_or(0);
            (value << 1) | u32::from((byte >> (7 - at % 8)) & 1)
        })
    }

    fn flag(&mut self) -> Result<bool, Outside> {
        Ok(self.take(1)? == 1)
    }

    /// A marker bit, which is 1.
    fn marker(&mut self) -> Result<(), Outside> {
        if self.flag()? {
            Ok(())
        } else {
            Err(Outside::Marker(self.element))
        }
    }

    /// Ends the element: only zero bits, which are stuffing before the next start code, may
    /// follow, M2 5.2.3, and fewer zero bytes than could stand where another element was. Gives
    /// the bytes the element took.
    fn end(self) -> Result<usize, Outside> {
        let bytes = self.at.div_ceil(8);
        let last_bits = self
            .data
            .get(self.at / 8)
            .map_or(0, |byte| byte & (0xFF >> (self.at % 8)));
        let whole_bytes = self.data.get(bytes..).unwrap_or_default();
        if (!self.at.is_multiple_of(8) && last_bits != 0)
            || whole_bytes.iter().any(|&byte| byte != 0)
        {
            return Err(Outside::BitsAfter(self.element));
        }
        if whole_bytes.len() >= SHORTEST_ELEMENT {
            return Err(Outside::ZerosAfter(self.element));
        }
        Ok(bytes)
    }
}

/// One start code of a packet with the bytes after it.
#[derive(Clone, Copy)]
struct Unit<'a> {
    code: u8,
    /// The bytes after the code up to the next start code prefix or the end of the packet.
    body: &'a [u8],
    /// The bytes after the code up to the end of the packet.
    rest: &'a [u8],
}

impl Unit<'_> {
    /// The identifier of an extension, in the first four bits after its start code.
    fn extension_identifier(&self) -> Option<u8> {
        (self.code == code::EXTENSION)
            .then(|| self.body.first().map(|byte| byte >> 4))
            .flatten()
    }

    /// The element the start code begins.
    fn element(&self) -> Element {
        match self.code {
            code::PICTURE => Element::PictureHeader,
            code::USER_DATA => Element::UserData,
            code::SEQUENCE_HEADER => Element::SequenceHeader,
            code::SEQUENCE_END => Element::SequenceEndCode,
            code::GROUP => Element::GroupHeader,
            code::EXTENSION => match self.extension_identifier() {
                Some(extension::SEQUENCE) => Element::SequenceExtension,
                Some(extension::SEQUENCE_DISPLAY) => Element::SequenceDisplayExtension,
                Some(extension::QUANT_MATRIX) => Element::QuantMatrixExtension,
                Some(extension::COPYRIGHT) => Element::CopyrightExtension,
                Some(extension::PICTURE_DISPLAY) => Element::PictureDisplayExtension,
                Some(extension::PICTURE_CODING) => Element::PictureCodingExtension,
                Some(identifier) => Element::Extension(identifier),
                None => Element::Extension(0),
            },
            _ => Element::Slice,
        }
    }
}

/// The start codes of a packet, one after the other. A code outside a video stream ends them
/// with the reason.
struct Units<'a> {
    data: &'a [u8],
    /// Where the next start code prefix begins.
    next: Option<usize>,
    /// The next unit, when it was looked at and not taken.
    looked_at: Option<Result<Option<Unit<'a>>, Outside>>,
    /// Whether the stream is MPEG-1, where an extension start code is reserved.
    mpeg1: bool,
}

impl<'a> Units<'a> {
    /// The units of `data`, which has its first start code prefix at `first`.
    fn new(data: &'a [u8], first: usize, mpeg1: bool) -> Self {
        Self {
            data,
            next: Some(first),
            looked_at: None,
            mpeg1,
        }
    }

    /// The next unit without taking it: `None` at the end of the packet.
    fn peek(&mut self) -> Result<Option<Unit<'a>>, Outside> {
        if let Some(next) = self.looked_at {
            return next;
        }
        let next = self.read().transpose();
        self.looked_at = Some(next);
        next
    }

    /// Takes the next unit: `None` at the end of the packet.
    fn take(&mut self) -> Result<Option<Unit<'a>>, Outside> {
        let next = self.peek();
        self.looked_at = None;
        next
    }

    /// Reads the unit at the next start code prefix.
    fn read(&mut self) -> Option<Result<Unit<'a>, Outside>> {
        let prefix = self.next?;
        let after_prefix = &self.data[prefix + START_CODE_PREFIX.len()..];
        let Some((&code, rest)) = after_prefix.split_first() else {
            self.next = None;
            return Some(Err(Outside::StartCodeCut));
        };
        let length = find_start_code(rest);
        self.next = length.map(|length| self.data.len() - rest.len() + length);
        let unit = Unit {
            code,
            body: &rest[..length.unwrap_or(rest.len())],
            rest,
        };
        Some(match code {
            code::SEQUENCE_ERROR => Err(Outside::SequenceError),
            code::EXTENSION if self.mpeg1 => Err(Outside::ExtensionInMpeg1),
            code::PICTURE
            | code::USER_DATA
            | code::SEQUENCE_HEADER
            | code::EXTENSION
            | code::SEQUENCE_END
            | code::GROUP => Ok(unit),
            code if code::SLICES.contains(&code) => Ok(unit),
            code => Err(Outside::StartCode(code)),
        })
    }

    /// What `unit` is refused as where the syntax has no such element after `after`.
    fn out_of_order(unit: Unit<'_>, after: Element) -> Outside {
        match (unit.code, after) {
            (code::SEQUENCE_END, _) => Outside::EndCodeNotAtTheEnd,
            (code::PICTURE, Element::Slice) => Outside::MoreThanOnePicture,
            _ => Outside::Order {
                found: unit.element(),
                after,
            },
        }
    }
}

/// What follows each start code prefix of a packet: the code, and the bytes after it up to the
/// end of the packet.
fn after_each_start_code_prefix(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let prefix = START_CODE_PREFIX.len();
    data.windows(prefix)
        .enumerate()
        .filter(|(_, window)| *window == START_CODE_PREFIX)
        .map(move |(at, _)| &data[at + prefix..])
}

/// Whether a packet holds the start code of a sequence header, M1 2.4.2.3 and M2 6.2.2.1, at
/// any place.
pub(crate) fn holds_a_sequence_header(data: &[u8]) -> bool {
    after_each_start_code_prefix(data).any(|rest| rest.first() == Some(&code::SEQUENCE_HEADER))
}

/// Whether a packet holds a sequence end code at any place.
pub(crate) fn holds_a_sequence_end_code(data: &[u8]) -> bool {
    after_each_start_code_prefix(data).any(|rest| rest.first() == Some(&code::SEQUENCE_END))
}

/// Whether a packet holds a sequence extension or a sequence display extension, M2 6.2.2.3 and
/// 6.2.2.4, at any place. FFmpeg reads both in a packet without a sequence header too, and
/// takes the frame delay, the frame rate and the colours of the stream from them
/// (`mpegvideo_extract_headers` in `libavcodec/mpegvideo_parser.c`, `decode_chunks` in
/// `libavcodec/mpeg12dec.c`).
pub(crate) fn holds_an_extension_of_a_sequence_header(data: &[u8]) -> bool {
    after_each_start_code_prefix(data).any(|rest| {
        matches!(
            rest,
            [code::EXTENSION, first, ..]
                if matches!(first >> 4, extension::SEQUENCE | extension::SEQUENCE_DISPLAY)
        )
    })
}

/// Where the first start code prefix in `data` begins.
pub(crate) fn find_start_code(data: &[u8]) -> Option<usize> {
    let mut from = 2;
    loop {
        let one = from + data.get(from..)?.iter().position(|&byte| byte == 1)?;
        if data[one - 1] == 0 && data[one - 2] == 0 {
            return Some(one - 2);
        }
        from = one + 1;
    }
}

/// What a sequence header and the extensions after it set, M2 6.2.2.1 to 6.2.2.4.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Block {
    /// The header's values that a repeat keeps: all its bits before the two flags that load
    /// quantiser matrices.
    values: [u8; HEADER_VALUES],
    /// The header with its matrices, as its bytes.
    whole: Vec<u8>,
    /// `frame_rate_code`.
    rate: u8,
    /// `aspect_ratio_information`.
    aspect: u8,
    /// The width in macroblocks.
    columns: u32,
    /// The exact sequence raster width, before macroblock padding.
    width: u32,
    /// The height in pixels.
    height: u32,
    /// The bytes of the sequence extension, which an MPEG-2 stream has and an MPEG-1 stream has
    /// not.
    extension: Option<[u8; SEQUENCE_EXTENSION_BYTES]>,
    /// The bytes of the sequence display extension.
    display: Option<SequenceDisplay>,
    /// `progressive_sequence`, true for MPEG-1.
    progressive: bool,
    /// Whether chroma is 4:2:0.
    chroma_420: bool,
    /// `low_delay`.
    low_delay: bool,
}

impl Block {
    fn mpeg2(&self) -> bool {
        self.extension.is_some()
    }

    fn presentation(
        &self,
        coding: Coding,
        coding_type: CodingType,
        reference: u16,
        group: Option<GroupHeader>,
    ) -> Option<MpegPresentation> {
        let raster = (self.width, self.height);
        if self
            .display
            .as_ref()
            .is_some_and(|display| display.raster != raster)
            || (self.chroma_420 && coding.chroma_420_type != coding.progressive_frame)
        {
            return None;
        }
        let rate = frame_rate(self.rate)?;
        // The order of a frame coded as two field pictures is the order of the first of
        // its field pictures: the parity of that first field picture, M2 6.1.1.4.1.
        let field_order = match coding.field {
            Some(Parity::Top) => FieldOrder::TopFieldFirst,
            Some(Parity::Bottom) => FieldOrder::BottomFieldFirst,
            None if coding.progressive_frame => FieldOrder::Progressive,
            None => {
                if coding.top_field_first {
                    FieldOrder::TopFieldFirst
                } else {
                    FieldOrder::BottomFieldFirst
                }
            }
        };
        Some(MpegPresentation {
            coding_type,
            reference,
            group,
            raster,
            period: Rational {
                numerator: rate.denominator,
                denominator: rate.numerator,
            },
            field_order,
            chroma_field_layout: if self.chroma_420 && !coding.progressive_frame {
                ChromaFieldLayout::AlternateFieldRows420
            } else {
                ChromaFieldLayout::Unknown
            },
            field_pictures: coding.field.is_some(),
        })
    }

    /// The macroblock rows of a frame picture: M2 6.3.3 counts an interlaced sequence in rows of
    /// two fields.
    fn rows(&self) -> u32 {
        if self.progressive {
            self.height.div_ceil(MACROBLOCK)
        } else {
            2 * self.height.div_ceil(2 * MACROBLOCK)
        }
    }

    fn shape(&self) -> Shape {
        Shape {
            mpeg2: self.mpeg2(),
            columns: self.columns,
            rows: self.rows(),
            progressive: self.progressive,
            chroma_420: self.chroma_420,
            low_delay: self.low_delay,
        }
    }
}

/// What the pictures of a sequence take from its header and extensions.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one bit of the sequence, and no two exclude each other"
)]
struct Shape {
    /// Whether the sequence has a sequence extension, which makes it MPEG-2.
    mpeg2: bool,
    /// The width in macroblocks.
    columns: u32,
    /// The macroblock rows of a frame picture, or of a field picture in [`Self::of_a_field`].
    rows: u32,
    /// `progressive_sequence`, true for MPEG-1.
    progressive: bool,
    /// Whether chroma is 4:2:0.
    chroma_420: bool,
    /// `low_delay`.
    low_delay: bool,
}

impl Shape {
    /// The shape of a field picture of the sequence: a field has half the macroblock rows of an
    /// interlaced frame, M2 6.3.3.
    fn of_a_field(self) -> Self {
        Self {
            rows: self.rows / 2,
            ..self
        }
    }
}

/// The bytes of a sequence header after its start code, without quantiser matrices.
const HEADER_VALUES: usize = 8;
/// `load_intra_quantiser_matrix` and, when no intra matrix follows,
/// `load_non_intra_quantiser_matrix`: the last two bits of the header's values.
const LOAD_QUANTISER_MATRICES: u8 = 0b11;
/// The bytes of a sequence extension after its start code.
const SEQUENCE_EXTENSION_BYTES: usize = 6;

/// The group of pictures the stream is in.
#[derive(Clone, Copy, Debug)]
struct Group {
    broken_link: bool,
    /// How many I and P pictures it has had.
    references: u64,
}

/// What a picture coding extension says that the extensions and slices after it need.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors four independent bits of the MPEG picture coding extension"
)]
struct Coding {
    /// The field a field picture codes, or `None` for a frame picture.
    field: Option<Parity>,
    top_field_first: bool,
    repeat_first_field: bool,
    progressive_frame: bool,
    chroma_420_type: bool,
}

/// The field of a frame that a field picture codes, M2 table 6-14.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Parity {
    Top,
    Bottom,
}

/// What the first field picture of a frame says that the second has to agree with.
#[derive(Clone, Copy, Debug)]
struct FirstField {
    reference: u16,
    coding_type: CodingType,
    parity: Parity,
    forward_reference: ForwardReference,
}

impl FirstField {
    /// The first field picture of a frame, when the picture read is a field picture.
    fn of(
        field: Option<Parity>,
        reference: u16,
        coding_type: CodingType,
        forward_reference: ForwardReference,
    ) -> Option<Self> {
        field.map(|parity| Self {
            reference,
            coding_type,
            parity,
            forward_reference,
        })
    }
}

/// Presentation declarations belonging to one parsed MPEG-2 frame picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MpegPresentation {
    pub(crate) coding_type: CodingType,
    pub(crate) reference: u16,
    pub(crate) group: Option<GroupHeader>,
    pub(crate) raster: (u32, u32),
    pub(crate) period: Rational,
    pub(crate) field_order: FieldOrder,
    pub(crate) chroma_field_layout: ChromaFieldLayout,
    /// Whether the frame is coded as two field pictures.
    pub(crate) field_pictures: bool,
}

impl MpegPresentation {
    pub(crate) fn order(&self) -> PictureOrder {
        PictureOrder {
            coding_type: self.coding_type,
            reference: self.reference,
            group: self.group,
        }
    }
}

/// The MPEG-1 or MPEG-2 video stream of a file, packet after packet.
#[derive(Clone, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one fact about the stream so far, and no two exclude each other"
)]
pub(crate) struct Syntax {
    /// Why the decoder configuration puts the stream outside the set, until the first packet
    /// says so.
    configuration: Option<Outside>,
    /// The stream's first sequence header with its extensions, from the decoder configuration
    /// or the first packet.
    first: Option<Block>,
    /// Whether `first` is the decoder configuration's and no packet has had a sequence header.
    first_is_the_configuration: bool,
    /// Whether the decoder configuration ends in a group header and no packet has been read.
    configuration_ends_in_a_group: bool,
    /// The last sequence header with its extensions.
    last: Option<Block>,
    /// Whether a packet has been read.
    started: bool,
    /// Whether the last packet ended in a sequence end code.
    after_an_end_code: bool,
    /// How many sequence end codes the stream has had.
    end_codes: u64,
    /// `closed_gop` of the last group header, which FFmpeg keeps until the next one.
    closed: bool,
    /// The group since the last sequence header.
    group: Option<Group>,
    /// How many I and P pictures the sequence has had, since the stream started or since the
    /// last sequence end code.
    references: u64,
    /// What the packet read last holds before its slices, when it is outside the set because
    /// it ends inside its frame.
    ended_inside_its_frame: Option<PacketFacts>,
    /// Presentation metadata of the last complete packet only.
    presentation: Option<MpegPresentation>,
}

impl Syntax {
    /// Presentation declarations of the last successfully read whole picture.
    pub(crate) fn presentation(&self) -> Option<MpegPresentation> {
        self.presentation
    }

    /// The stream of a decoder that is opened with `configuration`, the decoder configuration
    /// the container stores. FFmpeg decodes it before the first packet, so its sequence header
    /// is the stream's first.
    pub(crate) fn opened_with(configuration: &[u8]) -> Self {
        let mut syntax = Self::default();
        if !configuration.is_empty() {
            syntax.configuration = syntax.read_configuration(configuration).err();
        }
        syntax
    }

    /// Reads a decoder configuration: one sequence header with its extensions, and a group
    /// header after them or none.
    fn read_configuration(&mut self, data: &[u8]) -> Result<(), Outside> {
        // Zero bytes before the first start code are stuffing, as in the stream's first packet.
        let Some(first) =
            find_start_code(data).filter(|&first| data[..first].iter().all(|&byte| byte == 0))
        else {
            return Err(Outside::Configuration);
        };
        if data.ends_with(&START_CODE_PREFIX) {
            return Err(Outside::StartCodeCut);
        }
        let mut units = Units::new(data, first, false);
        let mut after = Element::ConfigurationStart;
        if units.peek()?.map(|unit| unit.code) != Some(code::SEQUENCE_HEADER) {
            return Err(Outside::Configuration);
        }
        let block = read_block(&mut units, &mut after)?;
        self.first = Some(block.clone());
        self.last = Some(block);
        self.first_is_the_configuration = true;
        self.configuration_ends_in_a_group = self.read_group_header(&mut units)?.is_some();
        match units.take()? {
            None => Ok(()),
            Some(_) => Err(Outside::Configuration),
        }
    }

    /// Reads a group header when the next unit is one, and starts its group.
    fn read_group_header(&mut self, units: &mut Units<'_>) -> Result<Option<GroupHeader>, Outside> {
        let Some(unit) = units.peek()?.filter(|unit| unit.code == code::GROUP) else {
            return Ok(None);
        };
        units.take()?;
        let header = group_header(unit.body)?;
        self.closed = header.closed;
        self.group = Some(Group {
            broken_link: header.broken_link,
            references: 0,
        });
        Ok(Some(header))
    }

    /// Reads the next packet of the stream. Gives what the stuffing and the report need from
    /// it, or why the stream is outside the set.
    ///
    /// A packet holds, in this order: a sequence header with its extensions or none, a group
    /// header or none, one whole frame, and after its last slice zero bytes, a sequence end
    /// code, both or neither. The frame is one frame picture or the two field pictures of one
    /// frame. FFmpeg keeps its place in the syntax for one packet only (`decode_chunks` in
    /// `libavcodec/mpeg12dec.c`), so a picture in two packets or two frames in one decode
    /// differently than the stream read whole.
    /// Why field pictures are read in pairs:
    /// `docs/adr/0307-a-frame-coded-as-two-field-pictures-is-read-when-one-packet-holds-both.md`.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<PacketFacts, Outside> {
        self.ended_inside_its_frame = None;
        self.presentation = None;
        if let Some(outside) = self.configuration {
            return Err(outside);
        }
        let first = self.first_start_code(data)?;
        self.started = true;
        let mpeg1 = self.first.as_ref().is_some_and(|block| !block.mpeg2());
        let mut units = Units::new(data, first, mpeg1);
        let mut after = Element::PacketStart;

        let starts_a_sequence = units.peek()?.map(|unit| unit.code) == Some(code::SEQUENCE_HEADER);
        let mut rate = None;
        if starts_a_sequence {
            let block = read_block(&mut units, &mut after)?;
            rate = Some(block.rate);
            self.take_block(block)?;
        } else if self.after_an_end_code {
            return Err(Outside::NoSequenceHeaderAfterAnEndCode);
        }
        self.after_an_end_code = false;
        let shape = self
            .last
            .as_ref()
            .map(Block::shape)
            .ok_or(Outside::NoSequenceHeaderFirst)?;

        let group = self.read_group_header(&mut units)?;
        let configuration_ended_in_a_group =
            std::mem::take(&mut self.configuration_ends_in_a_group);
        if configuration_ended_in_a_group && starts_a_sequence && group.is_none() {
            return Err(Outside::ConfigurationGroupNotRepeated);
        }
        if group.is_some() {
            after = Element::GroupHeader;
            skip_user_data(&mut units, &mut after)?;
        }
        if !shape.mpeg2 && self.group.is_none() {
            return Err(Outside::PictureOutsideAGroup);
        }

        let unit = units.take()?.ok_or(Outside::NoPicture { after })?;
        if unit.code != code::PICTURE {
            return Err(Units::out_of_order(unit, after));
        }
        let (reference, coding_type) = picture_header(unit.body, shape.mpeg2)?;
        after = Element::PictureHeader;
        let forward_reference =
            self.take_picture(coding_type, group.is_some(), starts_a_sequence, shape)?;
        let mut repeats = false;
        let mut presentation = None;
        let mut first_field = None;
        if shape.mpeg2 {
            let (coding, centered) = picture_coding(&mut units, &mut after, coding_type, shape)?;
            repeats = coding.repeat_first_field;
            first_field = FirstField::of(coding.field, reference, coding_type, forward_reference);
            // The proof of presentation is for frame pictures, and for the first field
            // picture of a frame coded as two field pictures.
            if centered && !repeats && forward_reference == ForwardReference::InTheStream {
                presentation = self
                    .last
                    .as_ref()
                    .and_then(|block| block.presentation(coding, coding_type, reference, group));
            }
        } else {
            skip_user_data(&mut units, &mut after)?;
        }

        let headers = PacketFacts {
            rate,
            group,
            reference,
            coding_type,
            zeros_to_prove: false,
            repeats,
            end_code: false,
            forward_reference,
        };
        let frame = match first_field {
            None => slices(&mut units, after, shape, Follows::TheEnd).map(|()| true),
            Some(first) => self.field_pictures(&mut units, after, shape, first),
        };
        let second_admitted = match frame {
            Ok(admitted) => admitted,
            Err(outside) => {
                if outside.ends_inside_a_frame() {
                    self.ended_inside_its_frame = Some(headers);
                }
                return Err(outside);
            }
        };
        if !second_admitted {
            presentation = None;
        }
        let end_code = self.take_end_code(&mut units)?;
        let picture_end = data.len() - if end_code { SEQUENCE_END_CODE.len() } else { 0 };
        self.presentation = presentation;
        Ok(PacketFacts {
            zeros_to_prove: ends_in_zeros(&data[..picture_end], SHORTEST_ELEMENT),
            end_code,
            ..headers
        })
    }

    /// Reads what follows the last slice of a frame in its packet: a sequence end code that
    /// ends the packet, or nothing. Gives whether the code is there.
    fn take_end_code(&mut self, units: &mut Units<'_>) -> Result<bool, Outside> {
        let end_code = match units.take()? {
            None => false,
            Some(unit) if unit.code == code::SEQUENCE_END && unit.rest.is_empty() => true,
            Some(unit) => return Err(Units::out_of_order(unit, Element::Slice)),
        };
        if end_code {
            self.after_an_end_code = true;
            self.end_codes += 1;
            self.references = 0;
        }
        Ok(end_code)
    }

    /// Reads the slices of the first field picture of a frame and the second field picture
    /// after them: its own picture header, its own picture coding extension with the extensions
    /// and user data after it, and its own slices. The second is the other field of the same
    /// frame, M2 6.1.1.4.1.
    fn field_pictures(
        &self,
        units: &mut Units<'_>,
        after: Element,
        shape: Shape,
        first: FirstField,
    ) -> Result<bool, Outside> {
        let field = shape.of_a_field();
        slices(units, after, field, Follows::TheSecondField)?;
        let unit = units.take()?.ok_or(Outside::OneFieldOfAFrame)?;
        let (reference, coding_type) = picture_header(unit.body, shape.mpeg2)?;
        if reference != first.reference {
            return Err(Outside::Fields(FieldMismatch::TemporalReference));
        }
        let follows_the_first = matches!(
            (first.coding_type, coding_type),
            (CodingType::Intra, CodingType::Intra | CodingType::Predicted)
                | (CodingType::Predicted, CodingType::Predicted)
                | (CodingType::Bidirectional, CodingType::Bidirectional)
        );
        if !follows_the_first {
            return Err(Outside::Fields(FieldMismatch::CodingTypes));
        }
        let mut after = Element::PictureHeader;
        let (coding, centered) = picture_coding(units, &mut after, coding_type, shape)?;
        match coding.field {
            None => return Err(Outside::Fields(FieldMismatch::FramePicture)),
            Some(parity) if parity == first.parity => {
                return Err(Outside::Fields(FieldMismatch::Parity));
            }
            Some(_) => {}
        }
        slices(units, after, field, Follows::TheEnd)?;
        // The two refusals below are asked last, so that damage in the pair is reported as
        // damage and a recording that stops inside the pair is read as one.
        //
        // The motion vectors that show whether a B picture predicts from the grey frame FFmpeg
        // decodes it with are measured for frame pictures: ADR 0299.
        if first.forward_reference == ForwardReference::GreyForAClosedGroup {
            return Err(Outside::BFieldsFirstInAClosedGroup);
        }
        // FFmpeg still holds the frame before a sequence end code, and a P field picture may
        // read its own field of that frame where a frame picture after an I picture cannot.
        let first_reference_after_an_end_code = self.end_codes > 0 && self.references == 1;
        if first_reference_after_an_end_code
            && first.coding_type == CodingType::Intra
            && coding_type == CodingType::Predicted
        {
            return Err(Outside::PFieldAfterANewSequence);
        }
        // Both fields need the chroma layout checked by Block::presentation.
        Ok(centered && (!shape.chroma_420 || coding.chroma_420_type == coding.progressive_frame))
    }

    /// What the packet read last holds before its slices, when it was refused because it ends
    /// inside its frame: its picture has no slice on its last macroblock row, or it holds the
    /// first field picture of a frame and not the second. A recording that stops inside its
    /// last frame ends in such a packet.
    pub(crate) fn ended_inside_its_frame(&self) -> Option<PacketFacts> {
        self.ended_inside_its_frame
    }

    /// The pictures per second the stream's first sequence header states, once seizurecheck has read
    /// one.
    pub(crate) fn frame_rate(&self) -> Option<Rational> {
        self.first.as_ref().and_then(|block| frame_rate(block.rate))
    }

    /// Whether the stream is MPEG-1 video, whose first sequence header has no sequence
    /// extension, once seizurecheck has read that header.
    pub(crate) fn is_mpeg1(&self) -> bool {
        self.first.as_ref().is_some_and(|block| !block.mpeg2())
    }

    /// Where the first start code of a packet begins. Zero bytes may stand before it in the
    /// stream's first packet, where nothing comes before them.
    fn first_start_code(&self, data: &[u8]) -> Result<usize, Outside> {
        if data.ends_with(&START_CODE_PREFIX) {
            return Err(Outside::StartCodeCut);
        }
        let no_start_code = if self.started {
            Outside::NoStartCode
        } else {
            Outside::StartsInsideAPicture
        };
        let first = find_start_code(data).ok_or(no_start_code)?;
        if data[..first].iter().any(|&byte| byte != 0) {
            Err(no_start_code)
        } else if first > 0 && self.started {
            Err(Outside::ZerosBeforeAPacket)
        } else {
            Ok(first)
        }
    }

    /// Takes in the sequence header a packet starts with, with its extensions: it must keep the
    /// values of the stream's first, and after a sequence end code be the one before the code.
    fn take_block(&mut self, block: Block) -> Result<(), Outside> {
        if self.after_an_end_code && self.last.as_ref().is_some_and(|last| *last != block) {
            return Err(Outside::NewSequenceDiffers);
        }
        if let Some(first) = &self.first {
            if block.values != first.values {
                return Err(Outside::SequenceChanges(Element::SequenceHeader));
            }
            if block.extension != first.extension {
                return Err(Outside::SequenceChanges(Element::SequenceExtension));
            }
            // FFmpeg takes the configuration of an elementary, program or transport stream from
            // the stream's first sequence header and cuts it at the first user data, so a
            // display extension after user data is missing there.
            let missing_in_the_configuration =
                self.first_is_the_configuration && first.display.is_none();
            if block.display != first.display && !missing_in_the_configuration {
                return Err(Outside::SequenceChanges(Element::SequenceDisplayExtension));
            }
        }
        if self.first.is_none() || std::mem::take(&mut self.first_is_the_configuration) {
            self.first = Some(block.clone());
        }
        // A sequence header starts no group of its own: an MPEG-1 picture needs a group header
        // after it.
        self.group = None;
        self.last = Some(block);
        Ok(())
    }

    /// Takes in a picture header: where the picture stands in its sequence and its group
    /// decides whether every decoder shows the same picture. Gives where its forward reference
    /// comes from.
    fn take_picture(
        &mut self,
        coding_type: CodingType,
        after_a_group_header: bool,
        after_a_sequence_header: bool,
        shape: Shape,
    ) -> Result<ForwardReference, Outside> {
        let bidirectional = coding_type == CodingType::Bidirectional;
        if self.references == 0 && coding_type != CodingType::Intra {
            return Err(Outside::NoIPictureFirst);
        }
        if after_a_group_header && coding_type != CodingType::Intra {
            return Err(Outside::GroupWithoutAnIPictureFirst);
        }
        if after_a_sequence_header && bidirectional {
            return Err(Outside::BPictureAfterASequenceHeader);
        }
        if bidirectional && shape.low_delay {
            return Err(Outside::BPictureInALowDelaySequence);
        }
        if !bidirectional {
            self.references += 1;
            if let Some(group) = &mut self.group {
                group.references += 1;
            }
            return Ok(ForwardReference::InTheStream);
        }
        // FFmpeg holds one reference picture until it has decoded the second of the stream. A B
        // picture before that is left out when the last group header did not set `closed_gop`,
        // and decoded with a grey frame as its forward reference when it did.
        let before_the_second_reference = self.references == 1;
        if before_the_second_reference && self.end_codes > 0 {
            return Err(Outside::BPictureAfterANewSequence);
        }
        let left_out_by_ffmpeg = before_the_second_reference && !self.closed;
        if self
            .group
            .is_some_and(|group| group.broken_link && group.references == 1)
            && !left_out_by_ffmpeg
        {
            return Err(Outside::BrokenLink);
        }
        Ok(match (before_the_second_reference, self.closed) {
            (false, _) => ForwardReference::InTheStream,
            (true, true) => ForwardReference::GreyForAClosedGroup,
            (true, false) => ForwardReference::Missing,
        })
    }
}

/// Reads past user data, M2 6.2.2.2.1, and refuses the mark of the `TMPGEnc` encoder in it.
fn skip_user_data(units: &mut Units<'_>, after: &mut Element) -> Result<(), Outside> {
    while let Some(unit) = units.peek()?.filter(|unit| unit.code == code::USER_DATA) {
        units.take()?;
        user_data(unit)?;
        *after = Element::UserData;
    }
    Ok(())
}

/// Refuses user data in which FFmpeg finds the mark of the `TMPGEnc` encoder. FFmpeg reads user
/// data on to the end of the packet, start codes included, and looks for the mark at its first
/// [`MARK_POSITIONS`] positions where more than 29 bytes follow the start code. seizurecheck looks at
/// those positions however many bytes follow.
///
/// Refuses user data too that holds or ends in zeros that can stand where another element was.
/// User data has no fields to end it: it runs up to the next start code and holds no 23 zero
/// bits in a row, M2 6.3.4.1.
fn user_data(unit: Unit<'_>) -> Result<(), Outside> {
    let looked_at = &unit.rest[..unit.rest.len().min(MARK_POSITIONS + TMPGENC_MARK.len() - 1)];
    if looked_at
        .windows(TMPGENC_MARK.len())
        .any(|window| window == TMPGENC_MARK)
    {
        Err(Outside::EncoderWorkaround)
    } else if has_bits_after_a_run_of_zeros(unit.body) {
        Err(Outside::BitsAfterZeros(Element::UserData))
    } else if ends_in_zeros(unit.body, SHORTEST_ELEMENT) {
        Err(Outside::ZerosAfter(Element::UserData))
    } else {
        Ok(())
    }
}

/// Reads a sequence header and what may follow it before a group header or a picture header: in
/// an MPEG-2 stream the sequence extension, then a sequence display extension and user data, M2
/// 6.2.2.2; in an MPEG-1 stream user data, M1 2.4.2.3. A header without a sequence extension is
/// an MPEG-1 header, and the comparison with the stream's first header refuses it in an MPEG-2
/// stream.
fn read_block(units: &mut Units<'_>, after: &mut Element) -> Result<Block, Outside> {
    let header = units.take()?.ok_or(Outside::NoPicture { after: *after })?;
    let mut block = sequence_header(header.body)?;
    *after = Element::SequenceHeader;
    let aspect = block.aspect;
    if units.peek()?.map(|unit| unit.code) == Some(code::EXTENSION) {
        let unit = units.take()?.expect("the unit that was looked at");
        if unit.extension_identifier() != Some(extension::SEQUENCE) {
            return Err(Outside::NoSequenceExtension);
        }
        sequence_extension(unit.body, &mut block)?;
        *after = Element::SequenceExtension;
        // M2 table 6-3 reserves 5 to 15.
        if aspect > 4 {
            return Err(Outside::AspectRatio(aspect));
        }
        sequence_extensions(units, after, &mut block)?;
    } else {
        // M1 2.4.3.2 reserves 15.
        if aspect == 15 {
            return Err(Outside::AspectRatio(aspect));
        }
        units.mpeg1 = true;
        skip_user_data(units, after)?;
    }
    if block.rows() > u32::from(MOST_ROWS) {
        return Err(Outside::TooManyRows);
    }
    Ok(block)
}

/// Reads what may follow a sequence extension: a sequence display extension, at most once, and
/// user data, M2 6.2.2.2.
fn sequence_extensions(
    units: &mut Units<'_>,
    after: &mut Element,
    block: &mut Block,
) -> Result<(), Outside> {
    while let Some(unit) = units.peek()? {
        match (unit.code, unit.extension_identifier()) {
            (code::USER_DATA, _) => user_data(unit)?,
            (_, Some(extension::SEQUENCE_DISPLAY)) => {
                if block.display.is_some() {
                    return Err(Outside::ExtensionTwice(Element::SequenceDisplayExtension));
                }
                block.display = Some(sequence_display_extension(unit.body)?);
            }
            (_, Some(extension::SEQUENCE_SCALABLE)) => return Err(Outside::Scalable),
            (code::EXTENSION, _) => return Err(Units::out_of_order(unit, *after)),
            _ => break,
        }
        *after = unit.element();
        units.take()?;
    }
    Ok(())
}

/// Reads a sequence header, M2 6.2.2.1.
fn sequence_header(body: &[u8]) -> Result<Block, Outside> {
    let mut bits = Bits::new(body, Element::SequenceHeader);
    let width = bits.take(12)?;
    let height = bits.take(12)?;
    let aspect = bits.take(4)?;
    let rate = bits.take(4)?;
    // `bit_rate_value`.
    bits.take(18)?;
    bits.marker()?;
    // `vbv_buffer_size_value` and `constrained_parameters_flag`.
    bits.take(11)?;
    // The intra and the non-intra matrix.
    for _ in 0..2 {
        if bits.flag()? {
            matrix(&mut bits)?;
        }
    }
    let length = bits.end()?;
    if width == 0 || height == 0 {
        return Err(Outside::NoSize);
    }
    // M2 table 6-3 and M1 2.4.3.2 forbid 0.
    if aspect == 0 {
        return Err(Outside::AspectRatio(0));
    }
    let rate = low_byte(rate);
    if !FRAME_RATE_CODES.contains(&rate) {
        return Err(Outside::FrameRateCode(rate));
    }
    let mut values = [0; HEADER_VALUES];
    values.copy_from_slice(&body[..HEADER_VALUES]);
    values[HEADER_VALUES - 1] &= !LOAD_QUANTISER_MATRICES;
    Ok(Block {
        values,
        whole: body[..length].to_vec(),
        rate,
        aspect: low_byte(aspect),
        columns: width.div_ceil(MACROBLOCK),
        width,
        height,
        extension: None,
        display: None,
        progressive: true,
        chroma_420: true,
        low_delay: false,
    })
}

/// The low 8 bits of a field of at most 8 bits.
fn low_byte(field: u32) -> u8 {
    u8::try_from(field & 0xFF).expect("8 bits fit a byte")
}

/// Reads a quantiser matrix of 64 values, none of which may be 0, M2 6.3.11.
fn matrix(bits: &mut Bits<'_>) -> Result<(), Outside> {
    for _ in 0..64 {
        if bits.take(8)? == 0 {
            return Err(Outside::ZeroInAMatrix);
        }
    }
    Ok(())
}

/// Reads a sequence extension into the block of its sequence header, M2 6.2.2.3.
fn sequence_extension(body: &[u8], block: &mut Block) -> Result<(), Outside> {
    let mut bits = Bits::new(body, Element::SequenceExtension);
    // The identifier and `profile_and_level_indication`.
    bits.take(12)?;
    block.progressive = bits.flag()?;
    let chroma_format = bits.take(2)?;
    let size_extension = bits.take(4)?;
    // `bit_rate_extension`.
    bits.take(12)?;
    bits.marker()?;
    // `vbv_buffer_size_extension`.
    bits.take(8)?;
    block.low_delay = bits.flag()?;
    let frame_rate_extension = bits.take(7)?;
    bits.end()?;
    // M2 table 6-5: 1 is 4:2:0 and 2 is 4:2:2.
    if !(1..=2).contains(&chroma_format) {
        return Err(Outside::ChromaFormat(low_byte(chroma_format)));
    }
    if size_extension != 0 {
        return Err(Outside::SizeExtension);
    }
    if frame_rate_extension != 0 {
        return Err(Outside::FrameRateExtension);
    }
    block.chroma_420 = chroma_format == 1;
    let mut bytes = [0; SEQUENCE_EXTENSION_BYTES];
    bytes.copy_from_slice(&body[..SEQUENCE_EXTENSION_BYTES]);
    block.extension = Some(bytes);
    Ok(())
}

/// Reads a sequence display extension, M2 6.2.2.4, which carries no picture data. Gives its
/// bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SequenceDisplay {
    bytes: Vec<u8>,
    raster: (u32, u32),
}

fn sequence_display_extension(body: &[u8]) -> Result<SequenceDisplay, Outside> {
    let mut bits = Bits::new(body, Element::SequenceDisplayExtension);
    // The identifier and `video_format`.
    bits.take(7)?;
    if bits.flag()? {
        // `colour_primaries`, `transfer_characteristics` and `matrix_coefficients`.
        bits.take(24)?;
    }
    // `display_horizontal_size` and `display_vertical_size`.
    let width = bits.take(14)?;
    bits.marker()?;
    let height = bits.take(14)?;
    let length = bits.end()?;
    Ok(SequenceDisplay {
        bytes: body[..length].to_vec(),
        raster: (width, height),
    })
}

/// Reads a group of pictures header, M2 6.2.2.6.
fn group_header(body: &[u8]) -> Result<GroupHeader, Outside> {
    let mut bits = Bits::new(body, Element::GroupHeader);
    let drop_frame = bits.flag()?;
    let hours = bits.take(5)?;
    let minutes = bits.take(6)?;
    bits.marker()?;
    let seconds = bits.take(6)?;
    let pictures = bits.take(6)?;
    let closed = bits.flag()?;
    let broken_link = bits.flag()?;
    bits.end()?;
    Ok(GroupHeader {
        drop_frame,
        hours: low_byte(hours),
        minutes: low_byte(minutes),
        seconds: low_byte(seconds),
        pictures: low_byte(pictures),
        closed,
        broken_link,
    })
}

/// Reads a picture header, M2 6.2.3 and M1 2.4.2.5. Gives `temporal_reference` and the coding
/// type.
fn picture_header(body: &[u8], mpeg2: bool) -> Result<(u16, CodingType), Outside> {
    let mut bits = Bits::new(body, Element::PictureHeader);
    let reference = bits.take(10)?;
    let coding_type = match bits.take(3)? {
        1 => CodingType::Intra,
        2 => CodingType::Predicted,
        3 => CodingType::Bidirectional,
        4 => return Err(Outside::DPicture),
        other => return Err(Outside::CodingType(low_byte(other))),
    };
    // `vbv_delay`.
    bits.take(16)?;
    let vectors = match coding_type {
        CodingType::Intra => 0,
        CodingType::Predicted => 1,
        CodingType::Bidirectional => 2,
    };
    for _ in 0..vectors {
        if bits.flag()? {
            return Err(Outside::FullPelVectors);
        }
        let f_code = bits.take(3)?;
        // M2 6.3.9 fixes the code of an MPEG-2 picture header at 7; M1 2.4.3.4 forbids 0.
        if (mpeg2 && f_code != 7) || f_code == 0 {
            return Err(Outside::FCode);
        }
    }
    if bits.flag()? {
        return Err(Outside::ExtraPictureInformation);
    }
    bits.end()?;
    Ok((
        u16::try_from(reference).expect("10 bits fit 16"),
        coding_type,
    ))
}

/// Reads a picture coding extension, M2 6.2.3.1.
fn picture_coding_extension(
    body: &[u8],
    coding_type: CodingType,
    shape: Shape,
) -> Result<Coding, Outside> {
    let mut bits = Bits::new(body, Element::PictureCodingExtension);
    bits.take(4)?;
    let mut f_codes = [0; 4];
    for f_code in &mut f_codes {
        *f_code = bits.take(4)?;
    }
    let dc_precision = bits.take(2)?;
    let structure = bits.take(2)?;
    let top_field_first = bits.flag()?;
    let frame_pred_frame_dct = bits.flag()?;
    let concealment_motion_vectors = bits.flag()?;
    // `q_scale_type`, `intra_vlc_format` and `alternate_scan`.
    bits.take(3)?;
    let repeat_first_field = bits.flag()?;
    let chroma_420_type = bits.flag()?;
    let progressive_frame = bits.flag()?;
    if bits.flag()? {
        // `composite_display_flag`: the 20 bits of the composite signal's fields follow.
        bits.take(20)?;
    }
    bits.end()?;
    // M2 6.3.10: forward vectors in a P picture and in an I picture with concealment motion
    // vectors, forward and backward vectors in a B picture.
    let used = match coding_type {
        CodingType::Intra if !concealment_motion_vectors => 0,
        CodingType::Intra | CodingType::Predicted => 2,
        CodingType::Bidirectional => 4,
    };
    // M2 table 7-8 gives the codes 1 to 9 a range; 15 stands for vectors that are not used.
    let in_the_table = |f_code: &u32| (1..=9).contains(f_code);
    if !f_codes[..used].iter().all(in_the_table)
        || !f_codes[used..]
            .iter()
            .all(|f_code| in_the_table(f_code) || *f_code == 15)
    {
        return Err(Outside::FCode);
    }
    // M2 table 6-12: 3 is 11 bits.
    if dc_precision == 3 {
        return Err(Outside::DcPrecision);
    }
    // M2 table 6-14: 3 is a frame picture, 1 is the top field and 2 the bottom field.
    let field = match structure {
        0 => return Err(Outside::PictureStructure),
        1 => Some(Parity::Top),
        2 => Some(Parity::Bottom),
        _ => None,
    };
    let interlaced_frame = !progressive_frame;
    if field.is_some() {
        // M2 6.3.10: a field picture is a field of an interlaced frame in an interlaced
        // sequence, and states no field order and no repeated field. It also clears
        // `frame_pred_frame_dct`, which encoders in use set all the same: no decoder reads
        // the flag in a field picture, whose macroblocks always state their prediction.
        if shape.progressive || progressive_frame || top_field_first || repeat_first_field {
            return Err(Outside::FieldFlags);
        }
    // M2 6.3.10: an interlaced frame is not in a progressive sequence and repeats no field, a
    // progressive frame predicts by frame, and a progressive sequence states a field order
    // only together with a repeated frame.
    } else if (interlaced_frame && (shape.progressive || repeat_first_field))
        || (progressive_frame && !frame_pred_frame_dct)
        || (top_field_first && shape.progressive && !repeat_first_field)
    {
        return Err(Outside::FrameFlags);
    }
    Ok(Coding {
        field,
        top_field_first,
        repeat_first_field,
        progressive_frame,
        chroma_420_type,
    })
}

/// Reads the picture coding extension of an MPEG-2 picture and what follows it before the first
/// slice. Gives what the extension says, and whether a picture display extension leaves the
/// picture centred.
fn picture_coding(
    units: &mut Units<'_>,
    after: &mut Element,
    coding_type: CodingType,
    shape: Shape,
) -> Result<(Coding, bool), Outside> {
    let unit = units.take()?.ok_or(Outside::NoPicture { after: *after })?;
    if unit.extension_identifier() != Some(extension::PICTURE_CODING) {
        return Err(Outside::NoPictureCodingExtension);
    }
    let coding = picture_coding_extension(unit.body, coding_type, shape)?;
    *after = Element::PictureCodingExtension;
    let centered = picture_extensions(units, after, coding, shape)?;
    Ok((coding, centered))
}

/// Reads what may follow a picture coding extension before the first slice: a quant matrix
/// extension, a copyright extension and a picture display extension, each at most once, and
/// user data, M2 6.2.2.2.
fn picture_extensions(
    units: &mut Units<'_>,
    after: &mut Element,
    coding: Coding,
    shape: Shape,
) -> Result<bool, Outside> {
    // A bit for each identifier that was read.
    let mut read = 0_u16;
    let mut centered = true;
    while let Some(unit) = units.peek()? {
        match (unit.code, unit.extension_identifier()) {
            (code::USER_DATA, _) => user_data(unit)?,
            (_, Some(extension::QUANT_MATRIX)) => quant_matrix_extension(unit.body, shape)?,
            (_, Some(extension::COPYRIGHT)) => copyright_extension(unit.body)?,
            (_, Some(extension::PICTURE_DISPLAY)) => {
                centered &= picture_display_extension(unit.body, coding, shape)?;
            }
            (
                _,
                Some(extension::PICTURE_SPATIAL_SCALABLE | extension::PICTURE_TEMPORAL_SCALABLE),
            ) => return Err(Outside::Scalable),
            (code::EXTENSION, _) => return Err(Units::out_of_order(unit, *after)),
            _ => break,
        }
        if let Some(identifier) = unit.extension_identifier() {
            if read & (1 << identifier) != 0 {
                return Err(Outside::ExtensionTwice(unit.element()));
            }
            read |= 1 << identifier;
        }
        *after = unit.element();
        units.take()?;
    }
    Ok(centered)
}

/// Reads a quant matrix extension, M2 6.2.3.2.
fn quant_matrix_extension(body: &[u8], shape: Shape) -> Result<(), Outside> {
    let mut bits = Bits::new(body, Element::QuantMatrixExtension);
    bits.take(4)?;
    // The intra and the non-intra matrix, then the two for chroma.
    for for_chroma in [false, false, true, true] {
        if bits.flag()? {
            if for_chroma && shape.chroma_420 {
                return Err(Outside::ChromaMatrix);
            }
            matrix(&mut bits)?;
        }
    }
    bits.end().map(|_| ())
}

/// Reads a copyright extension, M2 6.2.3.6, which carries no picture data.
fn copyright_extension(body: &[u8]) -> Result<(), Outside> {
    let mut bits = Bits::new(body, Element::CopyrightExtension);
    // The identifier, `copyright_flag`, `copyright_identifier`, `original_or_copy` and 7
    // reserved bits, then the copyright number in three parts with a marker bit before each.
    bits.take(21)?;
    for part in [20, 22, 22] {
        bits.marker()?;
        bits.take(part)?;
    }
    bits.end().map(|_| ())
}

/// Reads a picture display extension, M2 6.2.3.3, which carries no picture data.
fn picture_display_extension(body: &[u8], coding: Coding, shape: Shape) -> Result<bool, Outside> {
    let mut bits = Bits::new(body, Element::PictureDisplayExtension);
    bits.take(4)?;
    // M2 6.3.12: one frame centre offset for each field or frame the picture is shown as.
    let offsets = match (
        shape.progressive,
        coding.repeat_first_field,
        coding.top_field_first,
    ) {
        _ if coding.field.is_some() => 1,
        (true, true, true) | (false, true, _) => 3,
        (true, true, false) | (false, false, _) => 2,
        (true, false, _) => 1,
    };
    // The horizontal and the vertical offset, each with a marker bit after it.
    let mut centered = true;
    for _ in 0..offsets * 2 {
        centered &= bits.take(16)? == 0;
        bits.marker()?;
    }
    bits.end().map(|_| centered)
}

/// `macroblock_address_increment`, M2 table B.1: the code of each increment from 1 to 33, as its
/// bits and its length.
const ADDRESS_INCREMENTS: [(u32, usize); 33] = [
    (0x01, 1),
    (0x03, 3),
    (0x02, 3),
    (0x03, 4),
    (0x02, 4),
    (0x03, 5),
    (0x02, 5),
    (0x07, 7),
    (0x06, 7),
    (0x0B, 8),
    (0x0A, 8),
    (0x09, 8),
    (0x08, 8),
    (0x07, 8),
    (0x06, 8),
    (0x17, 10),
    (0x16, 10),
    (0x15, 10),
    (0x14, 10),
    (0x13, 10),
    (0x12, 10),
    (0x23, 11),
    (0x22, 11),
    (0x21, 11),
    (0x20, 11),
    (0x1F, 11),
    (0x1E, 11),
    (0x1D, 11),
    (0x1C, 11),
    (0x1B, 11),
    (0x1A, 11),
    (0x19, 11),
    (0x18, 11),
];
/// `macroblock_escape`, `0000 0001 000`, which adds 33 to the increment after it.
const ADDRESS_ESCAPE: u32 = 0x08;
/// `macroblock_stuffing` of MPEG-1, `0000 0001 111`, M1 2.4.2.7.
const MACROBLOCK_STUFFING: u32 = 0x0F;
/// The length of the longest code of the table, and of the escape and the stuffing.
const LONGEST_INCREMENT: usize = 11;
/// What an escape adds to the increment.
const ESCAPE_INCREMENT: u32 = 33;

/// The column of the first macroblock of a slice in a picture of `columns` columns: reads the
/// quantiser scale code, the extra information and the first `macroblock_address_increment`, M2
/// 6.2.4 and 6.2.5.
fn first_column(body: &[u8], shape: Shape) -> Result<u32, Outside> {
    let mut bits = Bits::new(body, Element::Slice);
    if bits.take(5)? == 0 {
        return Err(Outside::QuantiserScale);
    }
    // `intra_slice_flag` with its 8 bits, then `extra_bit_slice` with a byte each.
    while bits.flag()? {
        bits.take(8)?;
    }
    let mut column = 0;
    while column < shape.columns {
        let next = bits.show(LONGEST_INCREMENT);
        if next == ADDRESS_ESCAPE {
            column += ESCAPE_INCREMENT;
            bits.take(LONGEST_INCREMENT)?;
        } else if next == MACROBLOCK_STUFFING {
            if shape.mpeg2 {
                return Err(Outside::MacroblockStuffing);
            }
            bits.take(LONGEST_INCREMENT)?;
        } else {
            let (increment, length) = (1..)
                .zip(ADDRESS_INCREMENTS)
                .find(|(_, (code, length))| next >> (LONGEST_INCREMENT - length) == *code)
                .map(|(increment, (_, length))| (increment, length))
                .ok_or(if bits.left() < LONGEST_INCREMENT {
                    Outside::CutShort(Element::Slice)
                } else {
                    Outside::AddressIncrement
                })?;
            bits.take(length)?;
            column += increment - 1;
            break;
        }
    }
    if column < shape.columns {
        Ok(column)
    } else {
        Err(Outside::SliceOutsideThePicture)
    }
}

/// Reads the slices of a picture, M2 6.2.4: at least one, and their starts in raster order from
/// the first macroblock on. In an MPEG-2 picture every row has a slice at its first macroblock
/// and a slice stays in its row, M2 6.1.2; an MPEG-1 slice may go on into the next rows, M1
/// 2.4.1.
///
/// Zero bytes between two slices are stuffing while they are too few to stand where the headers
/// of another picture were. A whole slice of this picture cannot hide in them: FFmpeg counts
/// the macroblocks it decodes, and with `explode` it fails a picture that lacks one. Zeros over
/// the last bytes of a slice are not seen here: ADR 0183, "What the proof does not see".
///
/// The same holds for the zero bytes between the two field pictures of a frame. The proof of
/// ADR 0183 does not reach them: both fields have one temporal reference, and so has the frame
/// at the same place of a later group.
fn slices(
    units: &mut Units<'_>,
    after: Element,
    shape: Shape,
    follows: Follows,
) -> Result<(), Outside> {
    let picture_headers = if shape.mpeg2 {
        SHORTEST_PICTURE_HEADER + SHORTEST_PICTURE_CODING_EXTENSION
    } else {
        SHORTEST_PICTURE_HEADER
    };
    // The row and the macroblock number of the slice before.
    let mut before: Option<(u32, u32)> = None;
    let mut last: &[u8] = &[];
    let mut bits_after_zeros = false;
    let mut zeros_between = false;
    while let Some(unit) = units
        .peek()?
        .filter(|unit| code::SLICES.contains(&unit.code))
    {
        units.take()?;
        zeros_between |= ends_in_zeros(last, picture_headers);
        bits_after_zeros |= has_bits_after_a_run_of_zeros(unit.body);
        last = unit.body;
        let row = u32::from(unit.code) - 1;
        if row >= shape.rows {
            return Err(Outside::SliceOutsideThePicture);
        }
        let column = first_column(unit.body, shape)?;
        let start = row * shape.columns + column;
        match before {
            None if start != 0 => return Err(Outside::FirstSliceNotAtTheStart),
            Some((_, start_before)) if start <= start_before => return Err(Outside::SliceOrder),
            Some((row_before, _))
                if shape.mpeg2 && (row > row_before + 1 || (row > row_before && column != 0)) =>
            {
                return Err(Outside::RowWithoutASlice);
            }
            _ => {}
        }
        before = Some((row, start));
    }
    // What stands where the syntax has no more than a sequence end code is named before a row
    // without a slice: the picture is not cut short there.
    let after = before.map_or(after, |_| Element::Slice);
    let next = units.peek()?;
    // The picture header of the second field picture, after the slices of the first.
    let second_field = follows == Follows::TheSecondField
        && before.is_some()
        && next.is_some_and(|unit| unit.code == code::PICTURE);
    match (before, next) {
        (_, Some(unit)) if unit.code != code::SEQUENCE_END && !second_field => {
            Err(Units::out_of_order(unit, after))
        }
        (None, Some(unit)) => Err(Units::out_of_order(unit, after)),
        (None, None) => Err(Outside::NoPicture { after }),
        // The frame goes on after the row that is missing, so it is not cut short there.
        (Some((row, _)), _) if shape.mpeg2 && row + 1 != shape.rows && second_field => {
            Err(Outside::RowWithoutASlice)
        }
        (Some((row, _)), _) if shape.mpeg2 && row + 1 != shape.rows => {
            Err(Outside::LastRowWithoutASlice)
        }
        (Some(_), _) if bits_after_zeros => Err(Outside::BitsAfterZeros(Element::Slice)),
        (Some(_), _) if zeros_between => Err(Outside::ZerosBetweenSlices),
        (Some(_), _) if second_field && ends_in_zeros(last, picture_headers) => {
            Err(Outside::ZerosBetweenFields)
        }
        (Some(_), _) if follows == Follows::TheSecondField && !second_field => {
            Err(Outside::OneFieldOfAFrame)
        }
        (Some(_), _) => Ok(()),
    }
}

/// What the syntax has after the slices of a picture in its packet.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Follows {
    /// The end of the packet, with a sequence end code before it or without one.
    TheEnd,
    /// The second field picture of the frame.
    TheSecondField,
}

/// Whether `bytes` end in `count` zero bytes or more.
fn ends_in_zeros(bytes: &[u8], count: usize) -> bool {
    bytes
        .len()
        .checked_sub(count)
        .is_some_and(|start| bytes[start..].iter().all(|&byte| byte == 0))
}

/// How many bytes [`has_bits_after_a_run_of_zeros`] passes over in one step.
const STRETCH: usize = size_of::<u128>();

/// The step is sound while [`FFMPEG_END_BITS`] zero bits take two whole zero bytes in a row:
/// one zero byte between two bytes with a set bit makes a run of 7 + 8 + 7 at most.
const _: () = assert!(FFMPEG_END_BITS > 3 * u8::BITS - 2);

/// The lowest bit of every byte of a stretch.
const LOWEST_BITS: u128 = u128::from_ne_bytes([0x01; STRETCH]);

/// The highest bit of every byte of a stretch.
const HIGHEST_BITS: u128 = u128::from_ne_bytes([0x80; STRETCH]);

/// Whether `bytes` have a set bit after [`FFMPEG_END_BITS`] or more zero bits in a row.
///
/// So many zero bits take two whole zero bytes in a row. A stretch in which no two zero bytes
/// follow each other, after a byte with a set bit, is therefore passed over without a look at
/// its bits. That keeps the pass over every slice of a stream cheap: two zero bytes in a row
/// are rare in the data of a slice. ADR 0183 has what a plain loop over the bytes cost.
fn has_bits_after_a_run_of_zeros(bytes: &[u8]) -> bool {
    let mut zero_bits = 0;
    let mut rest = bytes;
    while let (Some(stretch), Some(shifted)) = (
        rest.first_chunk::<STRETCH>(),
        rest.get(1..).and_then(<[u8]>::first_chunk::<STRETCH>),
    ) {
        // A zero byte right before the stretch may be the first of two in a row.
        if zero_bits >= u8::BITS || has_two_zero_bytes_in_a_row(*stretch, *shifted) {
            if a_set_bit_follows_a_run_of_zeros(stretch, &mut zero_bits) {
                return true;
            }
        } else {
            // Zero bits before the last byte count for nothing: when that byte is zero, the
            // byte before it and the byte after it are not, which makes a run of 22 at most.
            zero_bits = stretch[STRETCH - 1].trailing_zeros();
        }
        rest = &rest[STRETCH..];
    }
    a_set_bit_follows_a_run_of_zeros(rest, &mut zero_bits)
}

/// Whether a byte of `stretch` and the byte after it are both zero. `shifted` holds the bytes
/// from the second byte of `stretch` on, one more than `stretch` has.
fn has_two_zero_bytes_in_a_row(stretch: [u8; STRETCH], shifted: [u8; STRETCH]) -> bool {
    // A byte of `both` is zero where a zero byte follows a zero byte.
    let both = u128::from_ne_bytes(stretch) | u128::from_ne_bytes(shifted);
    // Taking 1 from a zero byte sets its highest bit, which the byte itself has not set. A
    // borrow can set that bit in a byte above a zero byte too, never without one.
    both.wrapping_sub(LOWEST_BITS) & !both & HIGHEST_BITS != 0
}

/// Whether a set bit of `bytes` follows [`FFMPEG_END_BITS`] or more zero bits in a row, of
/// which `zero_bits` stand right before `bytes`. Leaves in `zero_bits` how many zero bits in a
/// row `bytes` end in, counted up to [`FFMPEG_END_BITS`]: a longer run decides nothing more,
/// and a count without a limit would overflow in a packet of zeros.
fn a_set_bit_follows_a_run_of_zeros(bytes: &[u8], zero_bits: &mut u32) -> bool {
    for &byte in bytes {
        if byte == 0 {
            *zero_bits = (*zero_bits + u8::BITS).min(FFMPEG_END_BITS);
        } else if *zero_bits + byte.leading_zeros() >= FFMPEG_END_BITS {
            return true;
        } else {
            *zero_bits = byte.trailing_zeros();
        }
    }
    false
}

/// Writes the elements of a video stream for the tests of this crate.
#[cfg(test)]
pub(crate) mod testing {
    use super::{START_CODE_PREFIX, code, extension};

    /// `picture_coding_type` codes, M2 table 6-12.
    pub(crate) const I: u32 = 1;
    pub(crate) const P: u32 = 2;
    pub(crate) const B: u32 = 3;

    /// `frame_rate_code` codes, M2 table 6-4.
    pub(crate) const RATE_24: u32 = 2;
    pub(crate) const RATE_25: u32 = 3;

    /// Bits written most significant bit first.
    #[derive(Default)]
    pub(crate) struct Writer {
        bytes: Vec<u8>,
        bits: usize,
    }

    impl Writer {
        /// A start code, ready for the bits of its element.
        pub(crate) fn after(code: u8) -> Self {
            Self {
                bytes: [&START_CODE_PREFIX[..], &[code]].concat(),
                bits: 0,
            }
        }

        /// Writes the low `count` bits of `value`.
        pub(crate) fn put(mut self, value: u32, count: usize) -> Self {
            for bit in (0..count).rev() {
                if self.bits.is_multiple_of(8) {
                    self.bytes.push(0);
                }
                let last = self.bytes.last_mut().expect("a byte was pushed");
                *last |= u8::from((value >> bit) & 1 == 1) << (7 - self.bits % 8);
                self.bits += 1;
            }
            self
        }

        pub(crate) fn flag(self, flag: bool) -> Self {
            self.put(u32::from(flag), 1)
        }

        /// A matrix of 64 times `value`.
        pub(crate) fn matrix(self, value: u32) -> Self {
            (0..64).fold(self, |writer, _| writer.put(value, 8))
        }

        /// The bytes, with zero bits up to the next byte.
        pub(crate) fn bytes(self) -> Vec<u8> {
            self.bytes
        }
    }

    /// A sequence header, M2 6.2.2.1. The default is 64 by 32 pixels at 25 frames per second.
    #[derive(Clone, Copy)]
    pub(crate) struct Sequence {
        pub(crate) width: u32,
        pub(crate) height: u32,
        pub(crate) aspect: u32,
        pub(crate) rate: u32,
        pub(crate) marker: bool,
        /// The value every entry of the intra matrix has, when the header loads one.
        pub(crate) intra_matrix: Option<u32>,
        /// The same for the non-intra matrix.
        pub(crate) non_intra_matrix: Option<u32>,
    }

    impl Default for Sequence {
        fn default() -> Self {
            Self {
                width: 64,
                height: 32,
                aspect: 1,
                rate: RATE_25,
                marker: true,
                intra_matrix: None,
                non_intra_matrix: None,
            }
        }
    }

    impl Sequence {
        pub(crate) fn bytes(self) -> Vec<u8> {
            let mut writer = Writer::after(code::SEQUENCE_HEADER)
                .put(self.width, 12)
                .put(self.height, 12)
                .put(self.aspect, 4)
                .put(self.rate, 4)
                .put(0x3FFFF, 18)
                .flag(self.marker)
                .put(0, 11);
            for matrix in [self.intra_matrix, self.non_intra_matrix] {
                writer = writer.flag(matrix.is_some());
                if let Some(value) = matrix {
                    writer = writer.matrix(value);
                }
            }
            writer.bytes()
        }
    }

    /// A sequence extension, M2 6.2.2.3. The default is a progressive sequence with 4:2:0
    /// chroma.
    #[derive(Clone, Copy)]
    pub(crate) struct SequenceExtension {
        pub(crate) progressive: bool,
        pub(crate) chroma_format: u32,
        pub(crate) size_extension: u32,
        pub(crate) marker: bool,
        pub(crate) low_delay: bool,
        pub(crate) frame_rate_extension: u32,
    }

    impl Default for SequenceExtension {
        fn default() -> Self {
            Self {
                progressive: true,
                chroma_format: 1,
                size_extension: 0,
                marker: true,
                low_delay: false,
                frame_rate_extension: 0,
            }
        }
    }

    impl SequenceExtension {
        pub(crate) fn bytes(self) -> Vec<u8> {
            Writer::after(code::EXTENSION)
                .put(u32::from(extension::SEQUENCE), 4)
                // Main profile at main level.
                .put(0x48, 8)
                .flag(self.progressive)
                .put(self.chroma_format, 2)
                .put(self.size_extension, 4)
                .put(0, 12)
                .flag(self.marker)
                .put(0, 8)
                .flag(self.low_delay)
                .put(self.frame_rate_extension, 7)
                .bytes()
        }
    }

    /// A sequence display extension, M2 6.2.2.4, with a colour description of three times
    /// `colour` or without one.
    pub(crate) fn sequence_display_extension(colour: Option<u32>) -> Vec<u8> {
        let mut writer = Writer::after(code::EXTENSION)
            .put(u32::from(extension::SEQUENCE_DISPLAY), 4)
            .put(0, 3)
            .flag(colour.is_some());
        if let Some(colour) = colour {
            writer = writer.put(colour, 8).put(colour, 8).put(colour, 8);
        }
        writer.put(64, 14).flag(true).put(32, 14).bytes()
    }

    /// A group of pictures header, M2 6.2.2.6. The default is an open group at 00:00:00:00.
    #[derive(Clone, Copy)]
    #[expect(
        clippy::struct_excessive_bools,
        reason = "each flag is one bit of the header, and no two exclude each other"
    )]
    pub(crate) struct Group {
        pub(crate) drop_frame: bool,
        pub(crate) hours: u32,
        pub(crate) minutes: u32,
        pub(crate) seconds: u32,
        pub(crate) pictures: u32,
        pub(crate) marker: bool,
        pub(crate) closed: bool,
        pub(crate) broken_link: bool,
    }

    impl Default for Group {
        fn default() -> Self {
            Self {
                drop_frame: false,
                hours: 0,
                minutes: 0,
                seconds: 0,
                pictures: 0,
                marker: true,
                closed: false,
                broken_link: false,
            }
        }
    }

    impl Group {
        /// A group that starts `pictures` pictures after the second `seconds`.
        pub(crate) fn at(seconds: u32, pictures: u32) -> Self {
            Self {
                seconds,
                pictures,
                ..Self::default()
            }
        }

        pub(crate) fn bytes(self) -> Vec<u8> {
            Writer::after(code::GROUP)
                .flag(self.drop_frame)
                .put(self.hours, 5)
                .put(self.minutes, 6)
                .flag(self.marker)
                .put(self.seconds, 6)
                .put(self.pictures, 6)
                .flag(self.closed)
                .flag(self.broken_link)
                .bytes()
        }
    }

    /// A picture header, M2 6.2.3, with the vector range code `f_code` for the vectors its
    /// coding type has: 7 in an MPEG-2 stream.
    pub(crate) fn picture_header(reference: u32, coding_type: u32, f_code: u32) -> Vec<u8> {
        let vectors = match coding_type {
            P => 1,
            B => 2,
            _ => 0,
        };
        let writer = Writer::after(code::PICTURE)
            .put(reference, 10)
            .put(coding_type, 3)
            .put(0xFFFF, 16);
        (0..vectors)
            .fold(writer, |writer, _| writer.flag(false).put(f_code, 3))
            .flag(false)
            .bytes()
    }

    /// A picture coding extension, M2 6.2.3.1. The default is a progressive frame picture.
    #[derive(Clone, Copy)]
    #[expect(
        clippy::struct_excessive_bools,
        reason = "each flag is one bit of the extension, and no two exclude each other"
    )]
    pub(crate) struct Coding {
        pub(crate) f_codes: [u32; 4],
        pub(crate) dc_precision: u32,
        pub(crate) structure: u32,
        pub(crate) top_field_first: bool,
        pub(crate) frame_pred_frame_dct: bool,
        pub(crate) concealment_motion_vectors: bool,
        pub(crate) repeat_first_field: bool,
        pub(crate) chroma_420_type: bool,
        pub(crate) progressive_frame: bool,
        pub(crate) composite_display: bool,
    }

    impl Coding {
        /// The extension of a picture of `coding_type`, with the code 15 for the vectors it does
        /// not use.
        pub(crate) fn of(coding_type: u32) -> Self {
            Self {
                f_codes: match coding_type {
                    P => [2, 2, 15, 15],
                    B => [2, 2, 2, 2],
                    _ => [15; 4],
                },
                dc_precision: 0,
                structure: 3,
                top_field_first: false,
                frame_pred_frame_dct: true,
                concealment_motion_vectors: false,
                repeat_first_field: false,
                chroma_420_type: true,
                progressive_frame: true,
                composite_display: false,
            }
        }

        pub(crate) fn bytes(self) -> Vec<u8> {
            let writer =
                Writer::after(code::EXTENSION).put(u32::from(extension::PICTURE_CODING), 4);
            let writer = self
                .f_codes
                .into_iter()
                .fold(writer, |writer, f_code| writer.put(f_code, 4))
                .put(self.dc_precision, 2)
                .put(self.structure, 2)
                .flag(self.top_field_first)
                .flag(self.frame_pred_frame_dct)
                .flag(self.concealment_motion_vectors)
                .put(0, 3)
                .flag(self.repeat_first_field)
                .flag(self.chroma_420_type)
                .flag(self.progressive_frame)
                .flag(self.composite_display);
            if self.composite_display {
                writer.put(0xABCDE, 20).bytes()
            } else {
                writer.bytes()
            }
        }
    }

    /// A slice on the macroblock row `row`, from 1, whose first macroblock is in the column
    /// `column`, from 0: the quantiser scale code 2, no extra information, the address of the
    /// macroblock and a byte of macroblock data that ends in a set bit.
    pub(crate) fn slice(row: u8, column: u32) -> Vec<u8> {
        let writer = Writer::after(row).put(2, 5).flag(false);
        let writer = (0..column / 33).fold(writer, |writer, _| writer.put(0x08, 11));
        let (code, length) = super::ADDRESS_INCREMENTS[usize::try_from(column % 33).expect("fits")];
        let mut bytes = writer.put(code, length).bytes();
        bytes.push(0xA5);
        bytes
    }

    /// User data with one byte, M2 6.2.2.2.1.
    pub(crate) fn user_data() -> Vec<u8> {
        vec![0, 0, 1, code::USER_DATA, 0x55]
    }

    /// The sequence header of an MPEG-1 stream at `rate` and a group header after it.
    pub(crate) fn mpeg1_headers(rate: u32, group: Group) -> Vec<u8> {
        let sequence = Sequence {
            rate,
            ..Sequence::default()
        };
        [sequence.bytes(), group.bytes()].concat()
    }

    /// A picture of an MPEG-1 stream of 64 by 32 pixels: its header and a slice for each of its
    /// two macroblock rows.
    pub(crate) fn mpeg1_picture(reference: u32, coding_type: u32) -> Vec<u8> {
        [
            picture_header(reference, coding_type, 1),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()
    }

    /// The sequence header and the sequence extension of an MPEG-2 stream.
    pub(crate) fn mpeg2_headers() -> Vec<u8> {
        [
            Sequence::default().bytes(),
            SequenceExtension::default().bytes(),
        ]
        .concat()
    }

    /// A picture of an MPEG-2 stream of 64 by 32 pixels: its header, its coding extension and a
    /// slice for each of its two macroblock rows.
    pub(crate) fn mpeg2_picture(reference: u32, coding_type: u32) -> Vec<u8> {
        [
            picture_header(reference, coding_type, 7),
            Coding::of(coding_type).bytes(),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()
    }
    /// `picture_structure` of a top and of a bottom field picture, M2 table 6-14.
    pub(crate) const TOP: u32 = 1;
    pub(crate) const BOTTOM: u32 = 2;

    /// The headers of an interlaced MPEG-2 sequence of 64 by 64 pixels: a frame picture has four
    /// macroblock rows and a field picture two.
    pub(crate) fn interlaced_headers() -> Vec<u8> {
        [
            Sequence {
                height: 64,
                ..Sequence::default()
            }
            .bytes(),
            SequenceExtension {
                progressive: false,
                ..SequenceExtension::default()
            }
            .bytes(),
        ]
        .concat()
    }

    /// The picture coding extension of a field picture.
    pub(crate) fn field_coding(coding_type: u32, structure: u32) -> Coding {
        Coding {
            structure,
            frame_pred_frame_dct: false,
            chroma_420_type: false,
            progressive_frame: false,
            ..Coding::of(coding_type)
        }
    }

    /// A field picture: its header, the coding extension `coding` and a slice for each of the
    /// two macroblock rows of a field.
    pub(crate) fn field_coded(reference: u32, coding_type: u32, coding: Coding) -> Vec<u8> {
        [
            picture_header(reference, coding_type, 7),
            coding.bytes(),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()
    }

    /// A field picture of the field `structure`.
    pub(crate) fn field(reference: u32, coding_type: u32, structure: u32) -> Vec<u8> {
        field_coded(reference, coding_type, field_coding(coding_type, structure))
    }

    /// A frame of two field pictures, the top field first.
    pub(crate) fn fields(reference: u32, first: u32, second: u32) -> Vec<u8> {
        [
            field(reference, first, TOP),
            field(reference, second, BOTTOM),
        ]
        .concat()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{
        B, BOTTOM, Coding, Group, I, P, RATE_24, Sequence, SequenceExtension, TOP, Writer, field,
        field_coded, field_coding, fields, interlaced_headers, mpeg1_headers, mpeg1_picture,
        mpeg2_headers, mpeg2_picture, picture_header, sequence_display_extension, slice, user_data,
    };
    use super::*;

    #[test]
    fn presentation_proof_requires_matching_display_raster_and_field_chroma() {
        let coded = Coding {
            progressive_frame: false,
            chroma_420_type: false,
            frame_pred_frame_dct: false,
            top_field_first: true,
            ..Coding::of(I)
        };
        let packet = |coding: Coding, display: Vec<u8>, offsets: Vec<u8>| {
            [
                Sequence::default().bytes(),
                SequenceExtension {
                    progressive: false,
                    ..SequenceExtension::default()
                }
                .bytes(),
                display,
                picture_header(0, I, 7),
                coding.bytes(),
                offsets,
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()
        };
        let mut syntax = Syntax::default();
        syntax
            .packet(&packet(coded, sequence_display_extension(None), vec![]))
            .unwrap();
        assert_eq!(
            syntax.presentation(),
            Some(MpegPresentation {
                coding_type: CodingType::Intra,
                reference: 0,
                group: None,
                raster: (64, 32),
                period: Rational {
                    numerator: 1,
                    denominator: 25
                },
                field_order: FieldOrder::TopFieldFirst,
                chroma_field_layout: ChromaFieldLayout::AlternateFieldRows420,
                field_pictures: false,
            })
        );
        let other_display = Writer::after(code::EXTENSION)
            .put(2, 4)
            .put(0, 3)
            .flag(false)
            .put(64, 14)
            .flag(true)
            .put(30, 14)
            .bytes();
        for input in [
            packet(
                Coding {
                    chroma_420_type: true,
                    ..coded
                },
                vec![],
                vec![],
            ),
            packet(coded, other_display, vec![]),
            packet(coded, vec![], picture_display_extension(2)),
        ] {
            let mut syntax = Syntax::default();
            // These facts remove opt-in proof without changing raw syntax admission.
            assert!(syntax.packet(&input).is_ok());
            assert_eq!(syntax.presentation(), None);
        }
    }

    /// What each packet of a stream reads as, in a file whose container stores `configuration`.
    fn read_with(configuration: &[u8], packets: &[Vec<u8>]) -> Vec<Result<PacketFacts, Outside>> {
        let mut syntax = Syntax::opened_with(configuration);
        packets.iter().map(|packet| syntax.packet(packet)).collect()
    }

    /// What each packet of a stream without a decoder configuration reads as.
    fn read(packets: &[Vec<u8>]) -> Vec<Result<PacketFacts, Outside>> {
        read_with(&[], packets)
    }

    /// Why the last packet puts the stream outside the set. Every packet before it is inside.
    fn refused(packets: &[Vec<u8>]) -> Outside {
        let mut results = read(packets);
        let last = results.pop().expect("a packet");
        for (number, result) in results.iter().enumerate() {
            assert!(result.is_ok(), "packet {number}: {result:?}");
        }
        last.expect_err("the last packet is outside the set")
    }

    /// What the packets of a stream inside the set read as.
    fn inside(packets: &[Vec<u8>]) -> Vec<PacketFacts> {
        read(packets)
            .into_iter()
            .enumerate()
            .map(|(number, result)| {
                result.unwrap_or_else(|outside| panic!("packet {number}: {outside:?}"))
            })
            .collect()
    }

    /// The first packet of an MPEG-2 stream of 64 by 32 pixels: its headers, an open group and
    /// an I picture.
    fn first() -> Vec<u8> {
        [
            mpeg2_headers(),
            Group::default().bytes(),
            mpeg2_picture(0, I),
        ]
        .concat()
    }

    /// The same for an MPEG-1 stream.
    fn first_mpeg1() -> Vec<u8> {
        [
            mpeg1_headers(testing::RATE_25, Group::default()),
            mpeg1_picture(0, I),
        ]
        .concat()
    }

    /// A first packet of an MPEG-2 stream with `between` after the picture coding extension of
    /// its I picture.
    fn first_with_after_coding(between: &[u8]) -> Vec<u8> {
        [
            mpeg2_headers(),
            Group::default().bytes(),
            picture_header(0, I, 7),
            Coding::of(I).bytes(),
            between.to_vec(),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()
    }

    /// A first packet of an MPEG-2 stream whose I picture has the coding extension `coding`, in
    /// a sequence with the extension `extension`.
    fn first_coded(extension: SequenceExtension, coding: Coding) -> Vec<u8> {
        [
            Sequence::default().bytes(),
            extension.bytes(),
            Group::default().bytes(),
            picture_header(0, I, 7),
            coding.bytes(),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()
    }

    /// A first packet with the sequence header `sequence`, a sequence extension when the stream
    /// is MPEG-2, and an I picture of `rows` macroblock rows.
    fn first_sized(sequence: Sequence, extension: Option<SequenceExtension>, rows: u8) -> Vec<u8> {
        let mpeg2 = extension.is_some();
        let mut packet = sequence.bytes();
        packet.extend(extension.map(SequenceExtension::bytes).unwrap_or_default());
        packet.extend(Group::default().bytes());
        packet.extend(picture_header(0, I, if mpeg2 { 7 } else { 1 }));
        if mpeg2 {
            packet.extend(Coding::of(I).bytes());
        }
        packet.extend((1..=rows).flat_map(|row| slice(row, 0)));
        packet
    }

    /// An MPEG-2 packet with a P picture whose slices are `slices`.
    fn p_picture_of(slices: &[Vec<u8>]) -> Vec<u8> {
        [
            picture_header(1, P, 7),
            Coding::of(P).bytes(),
            slices.concat(),
        ]
        .concat()
    }

    #[test]
    fn the_increment_table_is_table_b_1() {
        // The codes of ISO/IEC 13818-2 table B.1 for the increments 1 to 33, as the standard
        // prints them.
        let printed = [
            "1",
            "011",
            "010",
            "0011",
            "0010",
            "00011",
            "00010",
            "0000111",
            "0000110",
            "00001011",
            "00001010",
            "00001001",
            "00001000",
            "00000111",
            "00000110",
            "0000010111",
            "0000010110",
            "0000010101",
            "0000010100",
            "0000010011",
            "0000010010",
            "00000100011",
            "00000100010",
            "00000100001",
            "00000100000",
            "00000011111",
            "00000011110",
            "00000011101",
            "00000011100",
            "00000011011",
            "00000011010",
            "00000011001",
            "00000011000",
        ];
        for (printed, (code, length)) in printed.iter().zip(ADDRESS_INCREMENTS) {
            assert_eq!(format!("{code:0length$b}"), *printed);
        }
        assert_eq!(format!("{ADDRESS_ESCAPE:011b}"), "00000001000");
        assert_eq!(format!("{MACROBLOCK_STUFFING:011b}"), "00000001111");
    }

    #[test]
    fn a_stream_of_i_p_and_b_pictures_is_inside_the_set() {
        let open_group = GroupHeader {
            drop_frame: false,
            hours: 0,
            minutes: 0,
            seconds: 0,
            pictures: 0,
            closed: false,
            broken_link: false,
        };
        for packets in [
            [
                first(),
                mpeg2_picture(3, P),
                mpeg2_picture(1, B),
                mpeg2_picture(2, B),
            ],
            [
                first_mpeg1(),
                mpeg1_picture(3, P),
                mpeg1_picture(1, B),
                mpeg1_picture(2, B),
            ],
        ] {
            let picture = |reference, coding_type| PacketFacts {
                rate: None,
                group: None,
                reference,
                coding_type,
                zeros_to_prove: false,
                repeats: false,
                end_code: false,
                forward_reference: ForwardReference::InTheStream,
            };
            assert_eq!(
                inside(&packets),
                [
                    PacketFacts {
                        rate: Some(3),
                        group: Some(open_group),
                        ..picture(0, CodingType::Intra)
                    },
                    picture(3, CodingType::Predicted),
                    picture(1, CodingType::Bidirectional),
                    picture(2, CodingType::Bidirectional),
                ]
            );
        }
    }

    #[test]
    fn a_start_code_outside_a_video_stream_is_refused() {
        // Reserved codes and the first and last code of the system layer.
        for code in [0xB0, 0xB1, 0xB6, 0xB9, 0xFF] {
            assert_eq!(
                refused(&[first_with_after_coding(&[0, 0, 1, code])]),
                Outside::StartCode(code)
            );
            assert_eq!(
                refused(&[[&[0, 0, 1, code][..], &first()].concat()]),
                Outside::StartCode(code)
            );
        }
        let error_code = refused(&[first_with_after_coding(&[0, 0, 1, 0xB4])]);
        assert_eq!(error_code, Outside::SequenceError);
        assert!(error_code.damaged());
    }

    #[test]
    fn a_stream_starts_with_a_sequence_header() {
        assert_eq!(
            refused(&[mpeg2_picture(0, I)]),
            Outside::NoSequenceHeaderFirst
        );
        assert_eq!(
            refused(&[[Group::default().bytes(), mpeg1_picture(0, I)].concat()]),
            Outside::NoSequenceHeaderFirst
        );
    }

    #[test]
    fn an_element_out_of_the_order_of_the_syntax_is_refused() {
        let order = |found, after| Outside::Order { found, after };
        let group = Group::default().bytes();
        for (packet, expected) in [
            // An extension after a group header, where FFmpeg applies it.
            (
                [
                    mpeg2_headers(),
                    group.clone(),
                    SequenceExtension::default().bytes(),
                    mpeg2_picture(0, I),
                ]
                .concat(),
                order(Element::SequenceExtension, Element::GroupHeader),
            ),
            (
                [
                    mpeg2_headers(),
                    group.clone(),
                    sequence_display_extension(None),
                    mpeg2_picture(0, I),
                ]
                .concat(),
                order(Element::SequenceDisplayExtension, Element::GroupHeader),
            ),
            (
                [first(), user_data()].concat(),
                order(Element::UserData, Element::Slice),
            ),
            (
                [first(), group.clone()].concat(),
                order(Element::GroupHeader, Element::Slice),
            ),
            // User data between the slices of a picture.
            (
                [
                    mpeg2_headers(),
                    group.clone(),
                    picture_header(0, I, 7),
                    Coding::of(I).bytes(),
                    slice(1, 0),
                    user_data(),
                    slice(2, 0),
                ]
                .concat(),
                order(Element::UserData, Element::Slice),
            ),
            (
                [
                    mpeg2_headers(),
                    group.clone(),
                    group.clone(),
                    mpeg2_picture(0, I),
                ]
                .concat(),
                order(Element::GroupHeader, Element::GroupHeader),
            ),
            (
                [mpeg2_headers(), mpeg2_headers(), mpeg2_picture(0, I)].concat(),
                order(Element::SequenceHeader, Element::SequenceExtension),
            ),
            // A quant matrix extension where only a sequence display extension may stand.
            (
                [
                    mpeg2_headers(),
                    Writer::after(code::EXTENSION).put(3, 4).put(0, 4).bytes(),
                    mpeg2_picture(0, I),
                ]
                .concat(),
                order(Element::QuantMatrixExtension, Element::SequenceExtension),
            ),
            // The reserved identifiers 0, 6 and 11.
            (
                first_with_after_coding(&Writer::after(code::EXTENSION).put(0, 8).bytes()),
                order(Element::Extension(0), Element::PictureCodingExtension),
            ),
            (
                first_with_after_coding(
                    &Writer::after(code::EXTENSION).put(6, 4).put(1, 4).bytes(),
                ),
                order(Element::Extension(6), Element::PictureCodingExtension),
            ),
            (
                first_with_after_coding(
                    &Writer::after(code::EXTENSION).put(11, 4).put(1, 4).bytes(),
                ),
                order(Element::Extension(11), Element::PictureCodingExtension),
            ),
        ] {
            assert_eq!(refused(&[packet]), expected);
        }
        assert_eq!(
            refused(&[first(), [slice(1, 0), slice(2, 0)].concat()]),
            order(Element::Slice, Element::PacketStart)
        );
        assert_eq!(
            refused(&[first(), user_data()]),
            order(Element::UserData, Element::PacketStart)
        );
    }

    #[test]
    fn user_data_stands_where_the_syntax_has_it() {
        inside(&[[
            mpeg2_headers(),
            user_data(),
            sequence_display_extension(None),
            user_data(),
            Group::default().bytes(),
            user_data(),
            user_data(),
            picture_header(0, I, 7),
            Coding::of(I).bytes(),
            user_data(),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()]);
        inside(&[[
            Sequence::default().bytes(),
            user_data(),
            Group::default().bytes(),
            user_data(),
            picture_header(0, I, 1),
            user_data(),
            slice(1, 0),
        ]
        .concat()]);
        // Between a picture header and its coding extension an MPEG-2 stream has none.
        assert_eq!(
            refused(&[[
                mpeg2_headers(),
                picture_header(0, I, 7),
                user_data(),
                Coding::of(I).bytes(),
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()]),
            Outside::NoPictureCodingExtension
        );
    }

    #[test]
    fn an_extension_start_code_in_an_mpeg_1_stream_is_refused() {
        // FFmpeg would decode the rest of the stream as MPEG-2 after a sequence extension, and
        // apply a picture coding extension to an MPEG-1 picture.
        assert_eq!(
            refused(&[[
                mpeg1_headers(testing::RATE_25, Group::default()),
                picture_header(0, I, 1),
                Coding::of(I).bytes(),
                slice(1, 0),
            ]
            .concat()]),
            Outside::ExtensionInMpeg1
        );
        assert_eq!(
            refused(&[
                first_mpeg1(),
                [
                    picture_header(1, P, 1),
                    SequenceExtension::default().bytes(),
                    slice(1, 0)
                ]
                .concat()
            ]),
            Outside::ExtensionInMpeg1
        );
        assert_eq!(
            refused(&[[
                Sequence::default().bytes(),
                user_data(),
                SequenceExtension::default().bytes(),
                Group::default().bytes(),
                mpeg1_picture(0, I),
            ]
            .concat()]),
            Outside::ExtensionInMpeg1
        );
    }

    #[test]
    fn an_mpeg_1_picture_stands_in_a_group_and_an_mpeg_2_picture_need_not() {
        assert_eq!(
            refused(&[[Sequence::default().bytes(), mpeg1_picture(0, I)].concat()]),
            Outside::PictureOutsideAGroup
        );
        assert_eq!(
            refused(&[
                first_mpeg1(),
                [Sequence::default().bytes(), mpeg1_picture(1, P)].concat()
            ]),
            Outside::PictureOutsideAGroup
        );
        inside(&[
            [mpeg2_headers(), mpeg2_picture(0, I)].concat(),
            [mpeg2_headers(), mpeg2_picture(1, P)].concat(),
        ]);
    }

    #[test]
    fn a_packet_holds_one_whole_picture() {
        let no_picture = |after| Outside::NoPicture { after };
        for (packet, expected) in [
            (mpeg2_headers(), no_picture(Element::SequenceExtension)),
            (
                [mpeg2_headers(), Group::default().bytes()].concat(),
                no_picture(Element::GroupHeader),
            ),
            (
                [mpeg2_headers(), picture_header(0, I, 7)].concat(),
                no_picture(Element::PictureHeader),
            ),
            (
                [
                    mpeg2_headers(),
                    picture_header(0, I, 7),
                    Coding::of(I).bytes(),
                ]
                .concat(),
                no_picture(Element::PictureCodingExtension),
            ),
            (
                [first(), mpeg2_picture(1, P)].concat(),
                Outside::MoreThanOnePicture,
            ),
            ([first(), vec![0, 0, 1]].concat(), Outside::StartCodeCut),
            // The end of a slice before the first start code of the stream.
            (
                [vec![0x12], first()].concat(),
                Outside::StartsInsideAPicture,
            ),
            (vec![0xA5; 8], Outside::StartsInsideAPicture),
        ] {
            assert_eq!(refused(&[packet]), expected);
        }
        assert_eq!(
            refused(&[first(), [vec![0xA5, 0xA5], mpeg2_picture(1, P)].concat()]),
            Outside::NoStartCode
        );
        assert_eq!(refused(&[first(), vec![0xA5; 8]]), Outside::NoStartCode);
        // The header of a P picture is 9 bytes long.
        assert_eq!(
            refused(&[first(), mpeg2_picture(1, P)[..9].to_vec()]),
            no_picture(Element::PictureHeader)
        );
        assert_eq!(
            refused(&[first(), mpeg2_picture(1, P)[..8].to_vec()]),
            Outside::CutShort(Element::PictureHeader)
        );
    }

    #[test]
    fn zero_bytes_before_the_first_start_code_stand_only_in_the_first_packet() {
        inside(&[[vec![0, 0], first()].concat(), mpeg2_picture(1, P)]);
        assert_eq!(
            refused(&[first(), [vec![0], mpeg2_picture(1, P)].concat()]),
            Outside::ZerosBeforeAPacket
        );
    }

    #[test]
    fn a_sequence_header_has_values_inside_the_tables() {
        let mpeg1 = |sequence| first_sized(sequence, None, 1);
        let mpeg2 = |sequence| first_sized(sequence, Some(SequenceExtension::default()), 2);
        let default = Sequence::default();
        for sequence in [
            Sequence {
                width: 0,
                ..default
            },
            Sequence {
                height: 0,
                ..default
            },
        ] {
            assert_eq!(refused(&[mpeg1(sequence)]), Outside::NoSize);
            assert_eq!(refused(&[mpeg2(sequence)]), Outside::NoSize);
        }
        // The forbidden aspect ratio code 0, and the last code with a ratio and the first
        // reserved one of each standard.
        let aspect = |aspect| Sequence { aspect, ..default };
        assert_eq!(refused(&[mpeg1(aspect(0))]), Outside::AspectRatio(0));
        assert_eq!(refused(&[mpeg2(aspect(0))]), Outside::AspectRatio(0));
        inside(&[mpeg1(aspect(14))]);
        assert_eq!(refused(&[mpeg1(aspect(15))]), Outside::AspectRatio(15));
        inside(&[mpeg2(aspect(4))]);
        assert_eq!(refused(&[mpeg2(aspect(5))]), Outside::AspectRatio(5));
        let rate = |rate| Sequence { rate, ..default };
        assert_eq!(refused(&[mpeg2(rate(0))]), Outside::FrameRateCode(0));
        assert_eq!(inside(&[mpeg2(rate(1))])[0].rate, Some(1));
        assert_eq!(inside(&[mpeg1(rate(8))])[0].rate, Some(8));
        assert_eq!(refused(&[mpeg2(rate(9))]), Outside::FrameRateCode(9));
        assert_eq!(refused(&[mpeg1(rate(15))]), Outside::FrameRateCode(15));
        assert_eq!(
            refused(&[mpeg2(Sequence {
                marker: false,
                ..default
            })]),
            Outside::Marker(Element::SequenceHeader)
        );
    }

    #[test]
    fn each_frame_rate_code_has_the_rate_of_the_tables() {
        let rates: Vec<Option<(u32, u32)>> = (0..=9)
            .map(|code| frame_rate(code).map(|rate| (rate.numerator, rate.denominator)))
            .collect();
        assert_eq!(
            rates,
            [
                None,
                Some((24_000, 1001)),
                Some((24, 1)),
                Some((25, 1)),
                Some((30_000, 1001)),
                Some((30, 1)),
                Some((50, 1)),
                Some((60_000, 1001)),
                Some((60, 1)),
                None,
            ]
        );
    }

    #[test]
    fn a_stream_states_the_frame_rate_of_its_first_sequence_header_and_whether_it_is_mpeg_1() {
        let at = |rate| Sequence {
            rate,
            ..Sequence::default()
        };
        let mut syntax = Syntax::default();
        assert_eq!((syntax.frame_rate(), syntax.is_mpeg1()), (None, false));
        syntax.packet(&first_sized(at(1), None, 1)).unwrap();
        let rate_24 = Rational {
            numerator: 24_000,
            denominator: 1001,
        };
        assert_eq!(
            (syntax.frame_rate(), syntax.is_mpeg1()),
            (Some(rate_24), true)
        );
        // A decoder configuration of an MPEG-2 stream: its sequence header and extension.
        let configuration = [at(8).bytes(), SequenceExtension::default().bytes()].concat();
        let syntax = Syntax::opened_with(&configuration);
        let rate_60 = Rational {
            numerator: 60,
            denominator: 1,
        };
        assert_eq!(
            (syntax.frame_rate(), syntax.is_mpeg1()),
            (Some(rate_60), false)
        );
    }

    #[test]
    fn a_quantiser_matrix_has_no_zero() {
        let default = Sequence::default();
        let with = |intra_matrix, non_intra_matrix| {
            first_sized(
                Sequence {
                    intra_matrix,
                    non_intra_matrix,
                    ..default
                },
                Some(SequenceExtension::default()),
                2,
            )
        };
        // A first value other than 8 is inside the set: no decoder uses it for the DC
        // coefficient.
        inside(&[with(Some(16), None)]);
        inside(&[with(None, Some(1))]);
        inside(&[with(Some(255), Some(16))]);
        assert_eq!(refused(&[with(Some(0), None)]), Outside::ZeroInAMatrix);
        assert_eq!(refused(&[with(None, Some(0))]), Outside::ZeroInAMatrix);
        assert_eq!(refused(&[with(Some(16), Some(0))]), Outside::ZeroInAMatrix);
    }

    #[test]
    fn a_header_ends_where_its_fields_end() {
        let rest = [
            SequenceExtension::default().bytes(),
            Group::default().bytes(),
            mpeg2_picture(0, I),
        ]
        .concat();
        let header = Sequence::default().bytes();
        // Zero bytes before the next start code are stuffing.
        inside(&[[header.clone(), vec![0, 0, 0], rest.clone()].concat()]);
        assert_eq!(
            refused(&[[header.clone(), vec![0x80], rest.clone()].concat()]),
            Outside::BitsAfter(Element::SequenceHeader)
        );
        let cut = refused(&[[header[..11].to_vec(), rest].concat()]);
        assert_eq!(cut, Outside::CutShort(Element::SequenceHeader));
        assert!(cut.damaged());
        // The two bits after the 30 of an I picture's header.
        let mut picture = picture_header(0, I, 7);
        *picture.last_mut().expect("a header") |= 1;
        assert_eq!(
            refused(&[[
                mpeg2_headers(),
                picture,
                Coding::of(I).bytes(),
                slice(1, 0),
                slice(2, 0)
            ]
            .concat()]),
            Outside::BitsAfter(Element::PictureHeader)
        );
        assert_eq!(
            refused(&[[
                mpeg2_headers(),
                picture_header(0, I, 7),
                Coding::of(I).bytes(),
                vec![0x10],
                slice(1, 0),
                slice(2, 0)
            ]
            .concat()]),
            Outside::BitsAfter(Element::PictureCodingExtension)
        );
        assert_eq!(
            refused(&[[
                mpeg2_headers(),
                Group::default().bytes(),
                vec![0x10],
                mpeg2_picture(0, I)
            ]
            .concat()]),
            Outside::BitsAfter(Element::GroupHeader)
        );
    }

    #[test]
    fn a_picture_has_at_most_175_macroblock_rows() {
        let tall = |height: u32, progressive: bool| {
            let extension = SequenceExtension {
                progressive,
                ..SequenceExtension::default()
            };
            let mut coding = Coding::of(I);
            coding.progressive_frame = progressive;
            let rows = if progressive {
                height.div_ceil(16)
            } else {
                2 * height.div_ceil(32)
            };
            [
                Sequence {
                    width: 16,
                    height,
                    ..Sequence::default()
                }
                .bytes(),
                extension.bytes(),
                picture_header(0, I, 7),
                coding.bytes(),
                (1..=u8::try_from(rows.min(175)).expect("fits"))
                    .flat_map(|row| slice(row, 0))
                    .collect(),
            ]
            .concat()
        };
        // 2,800 lines are 175 rows of a progressive sequence; an interlaced sequence counts
        // its rows in pairs, 174 for 2,784 lines and 176 from 2,785 lines on.
        inside(&[tall(2800, true)]);
        assert_eq!(refused(&[tall(2801, true)]), Outside::TooManyRows);
        inside(&[tall(2784, false)]);
        assert_eq!(refused(&[tall(2785, false)]), Outside::TooManyRows);
        let mpeg1 = |height| {
            first_sized(
                Sequence {
                    width: 16,
                    height,
                    ..Sequence::default()
                },
                None,
                1,
            )
        };
        inside(&[mpeg1(2800)]);
        assert_eq!(refused(&[mpeg1(2801)]), Outside::TooManyRows);
    }

    #[test]
    fn a_sequence_extension_has_values_inside_the_set() {
        let default = SequenceExtension::default();
        let with = |extension| first_coded(extension, Coding::of(I));
        for (extension, expected) in [
            (
                SequenceExtension {
                    chroma_format: 0,
                    ..default
                },
                Outside::ChromaFormat(0),
            ),
            (
                SequenceExtension {
                    chroma_format: 3,
                    ..default
                },
                Outside::ChromaFormat(3),
            ),
            (
                SequenceExtension {
                    size_extension: 1,
                    ..default
                },
                Outside::SizeExtension,
            ),
            (
                SequenceExtension {
                    size_extension: 4,
                    ..default
                },
                Outside::SizeExtension,
            ),
            (
                SequenceExtension {
                    frame_rate_extension: 1,
                    ..default
                },
                Outside::FrameRateExtension,
            ),
            (
                SequenceExtension {
                    frame_rate_extension: 0x20,
                    ..default
                },
                Outside::FrameRateExtension,
            ),
            (
                SequenceExtension {
                    marker: false,
                    ..default
                },
                Outside::Marker(Element::SequenceExtension),
            ),
        ] {
            assert_eq!(refused(&[with(extension)]), expected);
        }
        // 4:2:2 chroma.
        inside(&[with(SequenceExtension {
            chroma_format: 2,
            ..default
        })]);
        let after_the_sequence_header = |extension: Vec<u8>| {
            [
                Sequence::default().bytes(),
                extension,
                Group::default().bytes(),
                mpeg2_picture(0, I),
            ]
            .concat()
        };
        assert_eq!(
            refused(&[after_the_sequence_header(sequence_display_extension(None))]),
            Outside::NoSequenceExtension
        );
        // A sequence scalable extension.
        assert_eq!(
            refused(&[after_the_sequence_header(
                [
                    SequenceExtension::default().bytes(),
                    Writer::after(code::EXTENSION).put(5, 4).put(0, 4).bytes()
                ]
                .concat()
            )]),
            Outside::Scalable
        );
        assert_eq!(
            refused(&[after_the_sequence_header(
                [
                    SequenceExtension::default().bytes(),
                    sequence_display_extension(None),
                    sequence_display_extension(None)
                ]
                .concat()
            )]),
            Outside::ExtensionTwice(Element::SequenceDisplayExtension)
        );
    }

    /// A packet that repeats a sequence header and its extensions before a P picture.
    fn repeat(sequence: Sequence, extensions: &[Vec<u8>]) -> Vec<u8> {
        [sequence.bytes(), extensions.concat(), mpeg2_picture(1, P)].concat()
    }

    #[test]
    fn a_repeated_sequence_header_keeps_all_but_its_matrices() {
        let default = Sequence::default();
        let extension = SequenceExtension::default().bytes();
        let changes =
            |sequence, extensions: &[Vec<u8>]| refused(&[first(), repeat(sequence, extensions)]);
        inside(&[first(), repeat(default, std::slice::from_ref(&extension))]);
        inside(&[
            first(),
            repeat(
                Sequence {
                    intra_matrix: Some(16),
                    non_intra_matrix: Some(17),
                    ..default
                },
                std::slice::from_ref(&extension),
            ),
            repeat(default, std::slice::from_ref(&extension)),
        ]);
        for sequence in [
            Sequence {
                rate: RATE_24,
                ..default
            },
            Sequence {
                width: 48,
                ..default
            },
            Sequence {
                height: 16,
                ..default
            },
            Sequence {
                aspect: 2,
                ..default
            },
        ] {
            assert_eq!(
                changes(sequence, std::slice::from_ref(&extension)),
                Outside::SequenceChanges(Element::SequenceHeader)
            );
        }
        for extensions in [
            vec![],
            vec![
                SequenceExtension {
                    low_delay: true,
                    ..SequenceExtension::default()
                }
                .bytes(),
            ],
            vec![
                SequenceExtension {
                    chroma_format: 2,
                    ..SequenceExtension::default()
                }
                .bytes(),
            ],
        ] {
            assert_eq!(
                changes(default, &extensions),
                Outside::SequenceChanges(Element::SequenceExtension)
            );
        }
    }

    #[test]
    fn a_sequence_display_extension_stands_in_every_repeat_or_in_none() {
        let extension = SequenceExtension::default().bytes();
        let with_display = |colour| {
            [
                mpeg2_headers(),
                sequence_display_extension(colour),
                Group::default().bytes(),
                mpeg2_picture(0, I),
            ]
            .concat()
        };
        let display_changes = Outside::SequenceChanges(Element::SequenceDisplayExtension);
        inside(&[
            with_display(Some(1)),
            repeat(
                Sequence::default(),
                &[extension.clone(), sequence_display_extension(Some(1))],
            ),
        ]);
        assert_eq!(
            refused(&[
                with_display(Some(1)),
                repeat(Sequence::default(), std::slice::from_ref(&extension))
            ]),
            display_changes
        );
        assert_eq!(
            refused(&[
                with_display(Some(1)),
                repeat(
                    Sequence::default(),
                    &[extension.clone(), sequence_display_extension(Some(5))]
                )
            ]),
            display_changes
        );
        assert_eq!(
            refused(&[
                with_display(None),
                repeat(
                    Sequence::default(),
                    &[extension.clone(), sequence_display_extension(Some(1))]
                )
            ]),
            display_changes
        );
        assert_eq!(
            refused(&[
                first(),
                repeat(
                    Sequence::default(),
                    &[extension, sequence_display_extension(None)]
                )
            ]),
            display_changes
        );
    }

    #[test]
    fn a_group_starts_with_an_i_picture() {
        assert_eq!(
            refused(&[
                first(),
                [Group::at(0, 1).bytes(), mpeg2_picture(0, P)].concat()
            ]),
            Outside::GroupWithoutAnIPictureFirst
        );
        assert_eq!(
            refused(&[
                first_mpeg1(),
                [Group::at(0, 1).bytes(), mpeg1_picture(0, B)].concat()
            ]),
            Outside::GroupWithoutAnIPictureFirst
        );
        inside(&[
            first(),
            [Group::at(0, 1).bytes(), mpeg2_picture(0, I)].concat(),
        ]);
        assert_eq!(
            refused(&[[
                mpeg2_headers(),
                Group {
                    marker: false,
                    ..Group::default()
                }
                .bytes(),
                mpeg2_picture(0, I)
            ]
            .concat()]),
            Outside::Marker(Element::GroupHeader)
        );
    }

    #[test]
    fn a_sequence_starts_with_an_i_picture_and_no_b_picture_follows_a_sequence_header() {
        for coding_type in [P, B] {
            assert_eq!(
                refused(&[[
                    mpeg2_headers(),
                    Group::default().bytes(),
                    mpeg2_picture(0, coding_type)
                ]
                .concat()]),
                Outside::NoIPictureFirst
            );
            assert_eq!(
                refused(&[[mpeg2_headers(), mpeg2_picture(0, coding_type)].concat()]),
                Outside::NoIPictureFirst
            );
        }
        assert_eq!(
            refused(&[
                first(),
                mpeg2_picture(2, P),
                [mpeg2_headers(), mpeg2_picture(1, B)].concat()
            ]),
            Outside::BPictureAfterASequenceHeader
        );
    }

    #[test]
    fn a_b_picture_in_a_low_delay_sequence_is_refused() {
        let low_delay = SequenceExtension {
            low_delay: true,
            ..SequenceExtension::default()
        };
        let first = first_coded(low_delay, Coding::of(I));
        inside(&[first.clone(), mpeg2_picture(1, P), mpeg2_picture(2, P)]);
        assert_eq!(
            refused(&[first, mpeg2_picture(2, P), mpeg2_picture(1, B)]),
            Outside::BPictureInALowDelaySequence
        );
    }

    /// The first packet of an MPEG-2 stream whose group header is `group`.
    fn first_in(group: Group) -> Vec<u8> {
        [mpeg2_headers(), group.bytes(), mpeg2_picture(0, I)].concat()
    }

    #[test]
    fn b_pictures_before_the_second_reference_picture_rest_on_closed_gop() {
        let closed = Group {
            closed: true,
            ..Group::default()
        };
        let references = |packets: &[Vec<u8>]| -> Vec<ForwardReference> {
            inside(packets)
                .iter()
                .map(|facts| facts.forward_reference)
                .collect()
        };
        // FFmpeg decodes the two B pictures after the first I picture of a closed group, and
        // leaves them out in an open group. After the second reference picture a B picture has
        // both its references.
        let pictures = [
            mpeg2_picture(1, B),
            mpeg2_picture(2, B),
            mpeg2_picture(5, P),
            mpeg2_picture(3, B),
        ];
        let (held, grey, missing) = (
            ForwardReference::InTheStream,
            ForwardReference::GreyForAClosedGroup,
            ForwardReference::Missing,
        );
        assert_eq!(
            references(&[&[first_in(closed)][..], &pictures].concat()),
            [held, grey, grey, held, held]
        );
        assert_eq!(
            references(&[&[first_in(Group::default())][..], &pictures].concat()),
            [held, missing, missing, held, held]
        );
        // A later closed group: FFmpeg holds two reference pictures.
        assert_eq!(
            references(&[
                first(),
                mpeg2_picture(1, P),
                [closed.bytes(), mpeg2_picture(0, I)].concat(),
                mpeg2_picture(1, B),
            ]),
            [held; 4]
        );
    }

    #[test]
    fn b_pictures_after_the_i_picture_of_a_group_with_a_broken_link_are_refused() {
        let broken = Group {
            broken_link: true,
            ..Group::at(0, 2)
        };
        let group = |group: Group| [group.bytes(), mpeg2_picture(0, I)].concat();
        assert_eq!(
            refused(&[
                first(),
                mpeg2_picture(1, P),
                group(broken),
                mpeg2_picture(1, B)
            ]),
            Outside::BrokenLink
        );
        // After the group's second reference picture a B picture predicts inside the group.
        inside(&[
            first(),
            mpeg2_picture(1, P),
            group(broken),
            mpeg2_picture(2, P),
            mpeg2_picture(1, B),
        ]);
        // At the start of the stream FFmpeg leaves the B pictures of an open group out, as the
        // flag asks, and decodes those of a group marked closed.
        inside(&[
            first_in(Group {
                broken_link: true,
                ..Group::default()
            }),
            mpeg2_picture(1, B),
        ]);
        assert_eq!(
            refused(&[
                first_in(Group {
                    broken_link: true,
                    closed: true,
                    ..Group::default()
                }),
                mpeg2_picture(1, B)
            ]),
            Outside::BrokenLink
        );
    }

    #[test]
    fn a_picture_header_has_values_inside_the_set() {
        let header = |writer: Writer| {
            [
                mpeg2_headers(),
                writer.bytes(),
                Coding::of(I).bytes(),
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()
        };
        let typed = |coding_type| Writer::after(code::PICTURE).put(0, 10).put(coding_type, 3);
        assert_eq!(
            refused(&[header(typed(4).put(0xFFFF, 16).flag(false))]),
            Outside::DPicture
        );
        for coding_type in [0, 5, 7] {
            assert_eq!(
                refused(&[header(typed(coding_type).put(0xFFFF, 16).flag(false))]),
                Outside::CodingType(u8::try_from(coding_type).expect("fits"))
            );
        }
        assert_eq!(
            refused(&[header(
                typed(I).put(0xFFFF, 16).flag(true).put(0xAB, 8).flag(false)
            )]),
            Outside::ExtraPictureInformation
        );
        let vectors = |full_pel, f_code| {
            [
                picture_header(0, P, 7)[..7].to_vec(),
                Writer::default()
                    .put(0x1F, 5)
                    .flag(full_pel)
                    .put(f_code, 3)
                    .flag(false)
                    .bytes(),
                Coding::of(P).bytes(),
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()
        };
        inside(&[first(), vectors(false, 7)]);
        assert_eq!(
            refused(&[first(), vectors(true, 7)]),
            Outside::FullPelVectors
        );
        // An MPEG-2 picture header has the code 7.
        assert_eq!(refused(&[first(), vectors(false, 6)]), Outside::FCode);
        assert_eq!(refused(&[first(), vectors(false, 0)]), Outside::FCode);
    }

    #[test]
    fn an_mpeg_1_picture_header_has_a_vector_range_code_from_1_to_7() {
        let p_picture = |f_code| [picture_header(1, P, f_code), slice(1, 0)].concat();
        inside(&[first_mpeg1(), p_picture(1)]);
        inside(&[first_mpeg1(), p_picture(7)]);
        assert_eq!(refused(&[first_mpeg1(), p_picture(0)]), Outside::FCode);
        let b_picture = |f_code| [picture_header(1, B, f_code), slice(1, 0)].concat();
        inside(&[first_mpeg1(), p_picture(1), b_picture(1)]);
        assert_eq!(
            refused(&[first_mpeg1(), p_picture(1), b_picture(0)]),
            Outside::FCode
        );
    }

    /// An MPEG-2 packet with a picture of `coding_type` whose coding extension is `coding`.
    fn coded(coding_type: u32, coding: Coding) -> Vec<u8> {
        [
            picture_header(1, coding_type, 7),
            coding.bytes(),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat()
    }

    #[test]
    fn a_vector_range_code_is_in_the_table_or_15_for_vectors_not_used() {
        let with = |coding_type, f_codes| {
            coded(
                coding_type,
                Coding {
                    f_codes,
                    ..Coding::of(coding_type)
                },
            )
        };
        inside(&[first(), with(P, [1, 9, 15, 15])]);
        inside(&[first(), with(P, [9, 1, 3, 3])]);
        inside(&[first(), with(P, [1, 1, 15, 15]), with(B, [1, 9, 9, 1])]);
        inside(&[first(), with(I, [3, 3, 3, 3])]);
        for f_codes in [
            [0, 2, 15, 15],
            [2, 0, 15, 15],
            [10, 2, 15, 15],
            [2, 14, 15, 15],
            [15, 2, 15, 15],
            [2, 15, 15, 15],
            [2, 2, 0, 15],
            [2, 2, 15, 10],
        ] {
            assert_eq!(refused(&[first(), with(P, f_codes)]), Outside::FCode);
        }
        assert_eq!(
            refused(&[first(), with(P, [1, 1, 15, 15]), with(B, [2, 2, 15, 2])]),
            Outside::FCode
        );
        // Concealment motion vectors are forward vectors of an I picture.
        let concealing = |f_codes| {
            first_coded(
                SequenceExtension::default(),
                Coding {
                    f_codes,
                    concealment_motion_vectors: true,
                    ..Coding::of(I)
                },
            )
        };
        inside(&[concealing([2, 2, 15, 15])]);
        assert_eq!(refused(&[concealing([15; 4])]), Outside::FCode);
    }

    #[test]
    fn a_picture_has_a_picture_structure_and_at_most_10_bits_of_dc() {
        let default = Coding::of(I);
        let with = |coding| first_coded(SequenceExtension::default(), coding);
        inside(&[with(Coding {
            dc_precision: 2,
            ..default
        })]);
        assert_eq!(
            refused(&[with(Coding {
                dc_precision: 3,
                ..default
            })]),
            Outside::DcPrecision
        );
        assert_eq!(
            refused(&[with(Coding {
                structure: 0,
                ..default
            })]),
            Outside::PictureStructure
        );
        inside(&[with(Coding {
            composite_display: true,
            ..default
        })]);
    }

    /// The first packet of an interlaced MPEG-2 stream: its headers, the group header `group`
    /// and `pictures`.
    fn first_of_fields_in(group: Group, pictures: &[u8]) -> Vec<u8> {
        [interlaced_headers(), group.bytes(), pictures.to_vec()].concat()
    }

    /// The same in an open group.
    fn first_of_fields(pictures: &[u8]) -> Vec<u8> {
        first_of_fields_in(Group::default(), pictures)
    }

    /// An interlaced frame picture of the sequence of [`interlaced_headers`].
    fn interlaced_frame(reference: u32, coding_type: u32) -> Vec<u8> {
        [
            picture_header(reference, coding_type, 7),
            Coding {
                frame_pred_frame_dct: false,
                chroma_420_type: false,
                progressive_frame: false,
                ..Coding::of(coding_type)
            }
            .bytes(),
            (1..=4).flat_map(|row| slice(row, 0)).collect(),
        ]
        .concat()
    }

    #[test]
    fn a_frame_coded_as_two_field_pictures_in_one_packet_is_inside_the_set() {
        for (first, second) in [(TOP, BOTTOM), (BOTTOM, TOP)] {
            let frame = |reference, types: (u32, u32)| {
                [
                    field(reference, types.0, first),
                    field(reference, types.1, second),
                ]
                .concat()
            };
            let facts = inside(&[
                first_of_fields(&frame(0, (I, P))),
                frame(3, (P, P)),
                frame(1, (B, B)),
                frame(2, (B, B)),
                [Group::default().bytes(), frame(0, (I, I))].concat(),
                // A stream may code some frames as frame pictures and others as field pictures.
                interlaced_frame(1, P),
            ]);
            // A frame is one picture of the stream, of the coding type of its first field.
            assert_eq!(
                facts
                    .iter()
                    .map(|facts| (facts.coding_type, facts.reference))
                    .collect::<Vec<_>>(),
                [
                    (CodingType::Intra, 0),
                    (CodingType::Predicted, 3),
                    (CodingType::Bidirectional, 1),
                    (CodingType::Bidirectional, 2),
                    (CodingType::Intra, 0),
                    (CodingType::Predicted, 1),
                ]
            );
            for facts in facts {
                assert_eq!(facts.forward_reference, ForwardReference::InTheStream);
                assert!(!facts.zeros_to_prove);
                assert!(!facts.repeats);
                assert!(!facts.end_code);
            }
        }
    }

    #[test]
    fn the_p_field_of_an_i_frame_is_no_second_reference_picture() {
        // FFmpeg holds one reference frame after an I field with a P field, as after an I
        // frame: it leaves out the B pictures of an open group.
        let facts = inside(&[
            first_of_fields(&fields(2, I, P)),
            fields(0, B, B),
            fields(1, B, B),
            fields(5, P, P),
            fields(3, B, B),
        ]);
        assert_eq!(
            facts
                .iter()
                .map(|facts| facts.forward_reference)
                .collect::<Vec<_>>(),
            [
                ForwardReference::InTheStream,
                ForwardReference::Missing,
                ForwardReference::Missing,
                ForwardReference::InTheStream,
                ForwardReference::InTheStream,
            ]
        );
    }

    #[test]
    fn b_field_pictures_that_ffmpeg_decodes_from_a_grey_frame_are_refused() {
        let closed = Group {
            closed: true,
            ..Group::default()
        };
        // In a group marked closed FFmpeg decodes the B pictures before the second I or P
        // picture with a grey frame in place of the picture before the group. Whether one
        // predicts from it is checked for frame pictures only: ADR 0299.
        for first in [fields(2, I, P), interlaced_frame(2, I)] {
            assert_eq!(
                refused(&[first_of_fields_in(closed, &first), fields(0, B, B)]),
                Outside::BFieldsFirstInAClosedGroup
            );
        }
        // After the second reference frame the B field pictures have both their references.
        inside(&[
            first_of_fields_in(closed, &fields(0, I, P)),
            fields(3, P, P),
            fields(1, B, B),
            fields(2, B, B),
        ]);
        // Damage in such a pair is still damage, and a recording may stop inside it.
        let first = first_of_fields_in(closed, &fields(2, I, P));
        assert_eq!(
            refused(&[first.clone(), [field(0, B, TOP), field(0, B, TOP)].concat()]),
            Outside::Fields(FieldMismatch::Parity)
        );
        let mut syntax = Syntax::default();
        assert!(syntax.packet(&first).is_ok());
        assert_eq!(
            syntax.packet(&field(0, B, TOP)).err(),
            Some(Outside::OneFieldOfAFrame)
        );
        assert!(syntax.ended_inside_its_frame().is_some());
    }

    #[test]
    fn the_two_field_pictures_of_a_packet_are_the_two_fields_of_one_frame() {
        let second_of = |second: Vec<u8>| first_of_fields(&[field(0, I, TOP), second].concat());
        assert_eq!(
            refused(&[second_of(field(1, P, BOTTOM))]),
            Outside::Fields(FieldMismatch::TemporalReference)
        );
        assert_eq!(
            refused(&[second_of(field(0, P, TOP))]),
            Outside::Fields(FieldMismatch::Parity)
        );
        assert_eq!(
            refused(&[first_of_fields(
                &[field(0, I, BOTTOM), field(0, I, BOTTOM)].concat()
            )]),
            Outside::Fields(FieldMismatch::Parity)
        );
        assert_eq!(
            refused(&[second_of(interlaced_frame(0, P))]),
            Outside::Fields(FieldMismatch::FramePicture)
        );
        assert_eq!(
            refused(&[second_of(field(0, B, BOTTOM))]),
            Outside::Fields(FieldMismatch::CodingTypes)
        );
        for (first, second) in [(P, I), (P, B), (B, I), (B, P)] {
            assert_eq!(
                refused(&[
                    first_of_fields(&fields(0, I, I)),
                    fields(3, P, P),
                    fields(1, first, second)
                ]),
                Outside::Fields(FieldMismatch::CodingTypes),
                "{first} then {second}"
            );
        }
    }

    #[test]
    fn a_packet_holds_both_field_pictures_of_a_frame_and_no_more() {
        let one_field = first_of_fields(&field(0, I, TOP));
        let mut syntax = Syntax::default();
        assert_eq!(
            syntax.packet(&one_field).err(),
            Some(Outside::OneFieldOfAFrame)
        );
        // A recording may stop between the two field pictures of its last frame.
        assert!(syntax.ended_inside_its_frame().is_some());
        assert_eq!(
            refused(&[[one_field.clone(), SEQUENCE_END_CODE.to_vec()].concat()]),
            Outside::OneFieldOfAFrame
        );
        // What FFmpeg's parser puts after a field picture whose other field is missing.
        for (after, found) in [
            (interlaced_headers(), Element::SequenceHeader),
            (Group::default().bytes(), Element::GroupHeader),
            (user_data(), Element::UserData),
        ] {
            assert_eq!(
                refused(&[[one_field.clone(), after, fields(1, P, P)].concat()]),
                Outside::Order {
                    found,
                    after: Element::Slice
                }
            );
        }
        for third in [field(1, P, TOP), interlaced_frame(1, P)] {
            assert_eq!(
                refused(&[first_of_fields(&[fields(0, I, P), third].concat())]),
                Outside::MoreThanOnePicture
            );
        }
        assert_eq!(
            refused(&[first_of_fields(
                &[interlaced_frame(0, I), field(1, P, TOP)].concat()
            )]),
            Outside::MoreThanOnePicture
        );
        // The header of a P field is 9 bytes long, and its coding extension as long. A first
        // field picture without a slice is refused as a frame picture without one is.
        let headers_alone = field(1, P, TOP)[..18].to_vec();
        assert_eq!(
            refused(&[
                first_of_fields(&fields(0, I, P)),
                [headers_alone, field(1, P, BOTTOM)].concat()
            ]),
            Outside::Order {
                found: Element::PictureHeader,
                after: Element::PictureCodingExtension
            }
        );
        for (length, expected) in [
            (
                9,
                Outside::NoPicture {
                    after: Element::PictureHeader,
                },
            ),
            (
                18,
                Outside::NoPicture {
                    after: Element::PictureCodingExtension,
                },
            ),
        ] {
            let cut = [field(0, I, TOP), field(0, P, BOTTOM)[..length].to_vec()].concat();
            let mut syntax = Syntax::default();
            assert_eq!(syntax.packet(&first_of_fields(&cut)).err(), Some(expected));
            assert!(syntax.ended_inside_its_frame().is_none());
        }
    }

    #[test]
    fn the_flags_of_a_field_picture_are_those_of_a_field() {
        let field_of = |coding: Coding| field_coded(0, I, coding);
        let sound = field_coding(I, TOP);
        for coding in [
            Coding {
                top_field_first: true,
                ..sound
            },
            Coding {
                repeat_first_field: true,
                ..sound
            },
            Coding {
                progressive_frame: true,
                ..sound
            },
        ] {
            assert_eq!(
                refused(&[first_of_fields(&field_of(coding))]),
                Outside::FieldFlags
            );
            let second = Coding {
                structure: BOTTOM,
                ..coding
            };
            assert_eq!(
                refused(&[first_of_fields(
                    &[field(0, I, TOP), field_of(second)].concat()
                )]),
                Outside::FieldFlags
            );
        }
        // A progressive sequence has no field pictures.
        assert_eq!(
            refused(&[first_coded(SequenceExtension::default(), sound)]),
            Outside::FieldFlags
        );
        // The other flags are each field's own. Encoders in use set `frame_pred_frame_dct` in
        // field pictures, where no decoder reads it.
        let other = Coding {
            frame_pred_frame_dct: true,
            dc_precision: 2,
            concealment_motion_vectors: true,
            f_codes: [3, 4, 15, 15],
            structure: BOTTOM,
            ..sound
        };
        inside(&[first_of_fields(
            &[field(0, I, TOP), field_of(other)].concat(),
        )]);
    }

    /// A field picture with the slices `slices`.
    fn field_of_slices(coding_type: u32, structure: u32, slices: &[Vec<u8>]) -> Vec<u8> {
        [
            picture_header(0, coding_type, 7),
            field_coding(coding_type, structure).bytes(),
            slices.concat(),
        ]
        .concat()
    }

    #[test]
    fn each_field_picture_has_a_slice_on_each_macroblock_row_of_a_field() {
        let whole = [slice(1, 0), slice(2, 0)];
        let pair = |first: &[Vec<u8>], second: &[Vec<u8>]| {
            first_of_fields(
                &[
                    field_of_slices(I, TOP, first),
                    field_of_slices(P, BOTTOM, second),
                ]
                .concat(),
            )
        };
        inside(&[pair(&whole, &whole)]);
        // The first field stops early and the second follows: a part of the frame is missing.
        assert_eq!(
            refused(&[pair(&[slice(1, 0)], &whole)]),
            Outside::RowWithoutASlice
        );
        for (first, second, expected) in [
            (
                &[slice(2, 0)][..],
                &whole[..],
                Outside::FirstSliceNotAtTheStart,
            ),
            (
                &whole[..],
                &[slice(2, 0)][..],
                Outside::FirstSliceNotAtTheStart,
            ),
            (
                &whole[..],
                &[slice(1, 1), slice(2, 0)][..],
                Outside::FirstSliceNotAtTheStart,
            ),
            (
                &whole[..],
                &[slice(1, 0), slice(2, 1)][..],
                Outside::RowWithoutASlice,
            ),
            (
                &[slice(1, 0), slice(2, 1)][..],
                &whole[..],
                Outside::RowWithoutASlice,
            ),
            (
                &[slice(1, 0), slice(1, 0), slice(2, 0)][..],
                &whole[..],
                Outside::SliceOrder,
            ),
            (
                &whole[..],
                &[slice(1, 0), slice(1, 0), slice(2, 0)][..],
                Outside::SliceOrder,
            ),
            // A frame picture of this sequence has four macroblock rows, a field picture two.
            (
                &[slice(1, 0), slice(2, 0), slice(3, 0)][..],
                &whole[..],
                Outside::SliceOutsideThePicture,
            ),
            (
                &whole[..],
                &[slice(1, 0), slice(2, 0), slice(3, 0)][..],
                Outside::SliceOutsideThePicture,
            ),
        ] {
            assert_eq!(refused(&[pair(first, second)]), expected);
        }
        // A packet that ends before the last row of either field may be the end of a recording.
        for cut in [
            first_of_fields(&field_of_slices(I, TOP, &[slice(1, 0)])),
            pair(&whole, &[slice(1, 0)]),
        ] {
            let mut syntax = Syntax::default();
            assert_eq!(
                syntax.packet(&cut).err(),
                Some(Outside::LastRowWithoutASlice)
            );
            assert!(syntax.ended_inside_its_frame().is_some());
        }
        let mut syntax = Syntax::default();
        assert_eq!(
            syntax.packet(&pair(&[slice(1, 0)], &whole)).err(),
            Some(Outside::RowWithoutASlice)
        );
        assert!(syntax.ended_inside_its_frame().is_none());
    }

    #[test]
    fn zero_bytes_between_two_field_pictures_are_stuffing_while_too_few_for_the_headers_of_a_picture()
     {
        let between = |zeros: usize| {
            first_of_fields(&[field(0, I, TOP), vec![0; zeros], field(0, P, BOTTOM)].concat())
        };
        for zeros in [0, 1, 16] {
            assert!(!inside(&[between(zeros)])[0].zeros_to_prove, "{zeros}");
        }
        for zeros in [17, 18, 1_000] {
            assert_eq!(
                refused(&[between(zeros)]),
                Outside::ZerosBetweenFields,
                "{zeros}"
            );
        }
        // Zero bytes after the second field are those after the last slice of a frame picture.
        let after = |zeros: usize| first_of_fields(&[fields(0, I, P), vec![0; zeros]].concat());
        assert!(!inside(&[after(3)])[0].zeros_to_prove);
        assert!(inside(&[after(4)])[0].zeros_to_prove);
    }

    #[test]
    fn each_field_picture_has_its_own_extensions() {
        let with = |first: Vec<u8>, second: Vec<u8>| {
            first_of_fields(
                &[
                    picture_header(0, I, 7),
                    field_coding(I, TOP).bytes(),
                    first,
                    slice(1, 0),
                    slice(2, 0),
                    picture_header(0, P, 7),
                    field_coding(P, BOTTOM).bytes(),
                    second,
                    slice(1, 0),
                    slice(2, 0),
                ]
                .concat(),
            )
        };
        let matrices = quant_matrix_extension([true, true, false, false], 16);
        inside(&[with(matrices.clone(), matrices.clone())]);
        inside(&[with(user_data(), user_data())]);
        // M2 6.3.12: a field picture has one frame centre offset.
        inside(&[with(
            picture_display_extension(1),
            picture_display_extension(1),
        )]);
        for (first, second) in [
            (picture_display_extension(2), vec![]),
            (vec![], picture_display_extension(2)),
        ] {
            assert_eq!(
                refused(&[with(first, second)]),
                Outside::BitsAfter(Element::PictureDisplayExtension)
            );
        }
        assert_eq!(
            refused(&[with(vec![], [matrices.clone(), matrices].concat())]),
            Outside::ExtensionTwice(Element::QuantMatrixExtension)
        );
    }

    #[test]
    fn a_p_field_in_the_first_frame_after_a_sequence_end_code_is_refused() {
        let ended = [
            first_of_fields(&fields(0, I, P)),
            SEQUENCE_END_CODE.to_vec(),
        ]
        .concat();
        assert!(inside(std::slice::from_ref(&ended))[0].end_code);
        assert_eq!(
            refused(&[ended.clone(), first_of_fields(&fields(0, I, P))]),
            Outside::PFieldAfterANewSequence
        );
        // Two field pictures there that are not the fields of one frame are damage.
        let both_top = [field(0, I, TOP), field(0, P, TOP)].concat();
        assert_eq!(
            refused(&[ended.clone(), first_of_fields(&both_top)]),
            Outside::Fields(FieldMismatch::Parity)
        );
        // A stream that ends inside that first frame is a recording that stops there: the
        // frame is left out, so its P field reads nothing.
        let whole = first_of_fields(&fields(0, I, P));
        let cut = whole[..whole.len() - slice(2, 0).len()].to_vec();
        let mut syntax = Syntax::default();
        syntax.packet(&ended).unwrap();
        assert_eq!(
            syntax.packet(&cut).err(),
            Some(Outside::LastRowWithoutASlice)
        );
        assert!(syntax.ended_inside_its_frame().is_some());
        // The P fields of a later frame predict from the frames of the new sequence.
        inside(&[
            ended,
            first_of_fields(&fields(0, I, I)),
            fields(1, P, P),
            [Group::default().bytes(), fields(0, I, P)].concat(),
        ]);
    }

    #[test]
    fn a_frame_of_two_field_pictures_has_a_proof_of_its_presentation() {
        // The order of a frame coded as two field pictures is the order of the first of
        // its field pictures, the parity of that first field picture.
        let mut syntax = Syntax::default();
        syntax
            .packet(&first_of_fields(&interlaced_frame(0, I)))
            .unwrap();
        assert!(syntax.presentation().is_some());
        syntax.packet(&fields(1, P, P)).unwrap();
        let presentation = syntax
            .presentation()
            .expect("a frame of two field pictures");
        assert_eq!(presentation.field_order, FieldOrder::TopFieldFirst);
    }

    #[test]
    fn only_the_second_field_disagrees_with_the_chroma_layout() {
        let mut syntax = Syntax::default();
        syntax.packet(&first_of_fields(&fields(0, I, I))).unwrap();
        assert!(syntax.presentation().is_some());

        let mut wrong = field_coding(P, BOTTOM);
        wrong.chroma_420_type = true;
        syntax
            .packet(&[field(1, P, TOP), field_coded(1, P, wrong)].concat())
            .unwrap();
        assert_eq!(syntax.presentation(), None);
    }

    #[test]
    fn a_pan_scan_offset_on_the_second_field_clears_the_presentation() {
        let mut syntax = Syntax::default();
        syntax
            .packet(&first_of_fields(&interlaced_frame(0, I)))
            .unwrap();
        assert!(syntax.presentation().is_some());

        let zero_display_extension = Writer::after(code::EXTENSION)
            .put(7, 4)
            .put(0, 16)
            .flag(true)
            .put(0, 16)
            .flag(true)
            .bytes();
        let second_centered = [
            picture_header(1, P, 7),
            field_coding(P, BOTTOM).bytes(),
            zero_display_extension,
            slice(1, 0),
            slice(2, 0),
        ]
        .concat();
        syntax
            .packet(&[field(1, P, TOP), second_centered].concat())
            .unwrap();
        assert_eq!(
            syntax.presentation().map(|proof| proof.field_order),
            Some(FieldOrder::TopFieldFirst)
        );

        let second_with_offset = [
            picture_header(2, P, 7),
            field_coding(P, BOTTOM).bytes(),
            picture_display_extension(1),
            slice(1, 0),
            slice(2, 0),
        ]
        .concat();
        syntax
            .packet(&[field(2, P, TOP), second_with_offset].concat())
            .unwrap();
        assert_eq!(syntax.presentation(), None);
    }

    #[test]
    fn the_flags_of_a_frame_agree_with_each_other_and_the_sequence() {
        let default = Coding::of(I);
        let interlaced_frame = Coding {
            progressive_frame: false,
            frame_pred_frame_dct: false,
            ..default
        };
        let progressive = SequenceExtension::default();
        let interlaced = SequenceExtension {
            progressive: false,
            ..progressive
        };
        for (extension, coding) in [
            (interlaced, interlaced_frame),
            (interlaced, default),
            (
                interlaced,
                Coding {
                    top_field_first: true,
                    ..interlaced_frame
                },
            ),
            (
                interlaced,
                Coding {
                    repeat_first_field: true,
                    top_field_first: true,
                    ..default
                },
            ),
            (
                progressive,
                Coding {
                    repeat_first_field: true,
                    ..default
                },
            ),
            (
                progressive,
                Coding {
                    repeat_first_field: true,
                    top_field_first: true,
                    ..default
                },
            ),
        ] {
            inside(&[first_coded(extension, coding)]);
        }
        for (extension, coding) in [
            (progressive, interlaced_frame),
            (
                progressive,
                Coding {
                    frame_pred_frame_dct: false,
                    ..default
                },
            ),
            (
                interlaced,
                Coding {
                    frame_pred_frame_dct: false,
                    ..default
                },
            ),
            (
                interlaced,
                Coding {
                    repeat_first_field: true,
                    ..interlaced_frame
                },
            ),
            (
                progressive,
                Coding {
                    top_field_first: true,
                    ..default
                },
            ),
        ] {
            assert_eq!(
                refused(&[first_coded(extension, coding)]),
                Outside::FrameFlags
            );
        }
    }

    /// A quant matrix extension that loads the matrices `loaded`, in the order intra,
    /// non-intra, chroma intra and chroma non-intra, each 64 times `value`.
    fn quant_matrix_extension(loaded: [bool; 4], value: u32) -> Vec<u8> {
        loaded
            .into_iter()
            .fold(
                Writer::after(code::EXTENSION).put(3, 4),
                |writer, loaded| {
                    let writer = writer.flag(loaded);
                    if loaded { writer.matrix(value) } else { writer }
                },
            )
            .bytes()
    }

    #[test]
    fn a_quant_matrix_extension_has_no_zero_and_no_chroma_matrix_for_4_2_0() {
        let with = |chroma_format, matrices: Vec<u8>| {
            [
                Sequence::default().bytes(),
                SequenceExtension {
                    chroma_format,
                    ..SequenceExtension::default()
                }
                .bytes(),
                picture_header(0, I, 7),
                Coding::of(I).bytes(),
                matrices,
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()
        };
        inside(&[with(
            1,
            quant_matrix_extension([true, true, false, false], 16),
        )]);
        inside(&[with(1, quant_matrix_extension([false; 4], 16))]);
        inside(&[with(2, quant_matrix_extension([true; 4], 16))]);
        assert_eq!(
            refused(&[with(
                1,
                quant_matrix_extension([false, true, false, false], 0)
            )]),
            Outside::ZeroInAMatrix
        );
        for loaded in [[false, false, true, false], [true, true, false, true]] {
            assert_eq!(
                refused(&[with(1, quant_matrix_extension(loaded, 16))]),
                Outside::ChromaMatrix
            );
        }
        let twice = [
            quant_matrix_extension([true, false, false, false], 16),
            quant_matrix_extension([true, false, false, false], 16),
        ]
        .concat();
        assert_eq!(
            refused(&[with(1, twice)]),
            Outside::ExtensionTwice(Element::QuantMatrixExtension)
        );
    }

    /// A picture display extension with `offsets` frame centre offsets.
    fn picture_display_extension(offsets: usize) -> Vec<u8> {
        (0..offsets * 2)
            .fold(Writer::after(code::EXTENSION).put(7, 4), |writer, _| {
                writer.put(0x1234, 16).flag(true)
            })
            .bytes()
    }

    #[test]
    fn extensions_without_picture_data_are_read_to_their_end() {
        let copyright = |marker| {
            Writer::after(code::EXTENSION)
                .put(4, 4)
                .put(0x1_5555, 17)
                .flag(true)
                .put(1, 20)
                .flag(marker)
                .put(2, 22)
                .flag(true)
                .put(3, 22)
                .bytes()
        };
        inside(&[first_with_after_coding(&copyright(true))]);
        assert_eq!(
            refused(&[first_with_after_coding(&copyright(false))]),
            Outside::Marker(Element::CopyrightExtension)
        );
        inside(&[first_with_after_coding(
            &[
                copyright(true),
                user_data(),
                picture_display_extension(1),
                quant_matrix_extension([true, false, false, false], 16),
            ]
            .concat(),
        )]);
        // A progressive sequence shows a frame once, twice or three times, and an interlaced
        // sequence shows a frame as two or three fields: one offset for each.
        let progressive = SequenceExtension::default();
        let interlaced = SequenceExtension {
            progressive: false,
            ..progressive
        };
        let default = Coding::of(I);
        let repeating = Coding {
            repeat_first_field: true,
            ..default
        };
        let with = |extension, coding: Coding, offsets| {
            [
                Sequence::default().bytes(),
                SequenceExtension::bytes(extension),
                picture_header(0, I, 7),
                coding.bytes(),
                picture_display_extension(offsets),
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()
        };
        let display = Element::PictureDisplayExtension;
        for (extension, coding, offsets) in [
            (progressive, default, 1),
            (progressive, repeating, 2),
            (
                progressive,
                Coding {
                    top_field_first: true,
                    ..repeating
                },
                3,
            ),
            (interlaced, default, 2),
            (interlaced, repeating, 3),
        ] {
            inside(&[with(extension, coding, offsets)]);
            assert_eq!(
                refused(&[with(extension, coding, offsets + 1)]),
                Outside::BitsAfter(display)
            );
            assert_eq!(
                refused(&[with(extension, coding, offsets - 1)]),
                Outside::CutShort(display)
            );
        }
        // The picture spatial scalable and the picture temporal scalable extension.
        for identifier in [9, 10] {
            assert_eq!(
                refused(&[first_with_after_coding(
                    &Writer::after(code::EXTENSION)
                        .put(identifier, 4)
                        .put(1, 4)
                        .bytes()
                )]),
                Outside::Scalable
            );
        }
    }

    /// A slice on `row` with the bits `after_the_code` after its start code.
    fn slice_of(row: u8, after_the_code: Writer) -> Vec<u8> {
        [vec![0, 0, 1, row], after_the_code.bytes()].concat()
    }

    #[test]
    fn a_slice_starts_with_a_quantiser_scale_and_the_address_of_its_macroblock() {
        let lone = |slice: Vec<u8>| p_picture_of(&[slice, self::slice(2, 0)]);
        // Extra information: `intra_slice_flag` with 8 bits, and an `extra_bit_slice` with a
        // byte.
        inside(&[
            first(),
            lone(slice_of(
                1,
                Writer::default()
                    .put(31, 5)
                    .flag(true)
                    .put(0x80, 8)
                    .flag(true)
                    .put(0xAB, 8)
                    .flag(false)
                    .put(1, 1)
                    .put(0xA5, 8),
            )),
        ]);
        for (slice, expected) in [
            (
                slice_of(1, Writer::default().put(0, 5).flag(false).put(1, 1)),
                Outside::QuantiserScale,
            ),
            (
                slice_of(
                    1,
                    Writer::default()
                        .put(2, 5)
                        .flag(false)
                        .put(0, 11)
                        .put(0xFF, 8),
                ),
                Outside::AddressIncrement,
            ),
            (
                slice_of(
                    1,
                    Writer::default()
                        .put(2, 5)
                        .flag(false)
                        .put(0x0F, 11)
                        .put(1, 1),
                ),
                Outside::MacroblockStuffing,
            ),
            (vec![0, 0, 1, 1], Outside::CutShort(Element::Slice)),
            (
                slice_of(1, Writer::default().put(2, 5).flag(true).put(0xFF, 3)),
                Outside::CutShort(Element::Slice),
            ),
        ] {
            assert_eq!(refused(&[first(), lone(slice)]), expected);
        }
        // Macroblock stuffing before the address is MPEG-1's.
        inside(&[
            first_mpeg1(),
            [
                picture_header(1, P, 1),
                slice_of(
                    1,
                    Writer::default()
                        .put(2, 5)
                        .flag(false)
                        .put(0x0F, 11)
                        .put(0x0F, 11)
                        .put(1, 1)
                        .put(0xA5, 8),
                ),
            ]
            .concat(),
        ]);
    }

    /// The first packet of an MPEG-2 stream of 640 by 48 pixels, 40 by 3 macroblocks, or of an
    /// MPEG-1 stream of that size, with the slices `slices`.
    fn wide(mpeg2: bool, slices: &[(u8, u32)]) -> Vec<u8> {
        let sequence = Sequence {
            width: 640,
            height: 48,
            ..Sequence::default()
        };
        let mut packet = sequence.bytes();
        if mpeg2 {
            packet.extend(SequenceExtension::default().bytes());
        }
        packet.extend(Group::default().bytes());
        packet.extend(picture_header(0, I, if mpeg2 { 7 } else { 1 }));
        if mpeg2 {
            packet.extend(Coding::of(I).bytes());
        }
        packet.extend(slices.iter().flat_map(|&(row, column)| slice(row, column)));
        packet
    }

    #[test]
    fn slices_start_in_raster_order_from_the_first_macroblock() {
        for mpeg2 in [true, false] {
            // One slice a row, several in a row, and a start in each column an escape reaches.
            inside(&[wide(mpeg2, &[(1, 0), (2, 0), (3, 0)])]);
            inside(&[wide(
                mpeg2,
                &[
                    (1, 0),
                    (1, 1),
                    (1, 32),
                    (1, 33),
                    (1, 34),
                    (1, 39),
                    (2, 0),
                    (3, 0),
                    (3, 39),
                ],
            )]);
            for (slices, expected) in [
                (
                    vec![(1, 1), (2, 0), (3, 0)],
                    Outside::FirstSliceNotAtTheStart,
                ),
                (vec![(2, 0), (3, 0)], Outside::FirstSliceNotAtTheStart),
                // A slice written twice, which hides a missing one from FFmpeg's count.
                (vec![(1, 0), (1, 0), (2, 0), (3, 0)], Outside::SliceOrder),
                (
                    vec![(1, 0), (1, 5), (1, 4), (2, 0), (3, 0)],
                    Outside::SliceOrder,
                ),
                (vec![(1, 0), (2, 0), (1, 5), (3, 0)], Outside::SliceOrder),
                (vec![(1, 0), (2, 0), (3, 0), (3, 0)], Outside::SliceOrder),
                (
                    vec![(1, 0), (1, 40), (2, 0), (3, 0)],
                    Outside::SliceOutsideThePicture,
                ),
                (
                    vec![(1, 0), (2, 0), (3, 0), (4, 0)],
                    Outside::SliceOutsideThePicture,
                ),
                (
                    vec![(1, 0), (2, 0), (3, 0), (0xAF, 0)],
                    Outside::SliceOutsideThePicture,
                ),
            ] {
                assert_eq!(refused(&[wide(mpeg2, &slices)]), expected, "{slices:?}");
            }
        }
    }

    #[test]
    fn every_row_of_an_mpeg_2_picture_has_a_slice_at_its_first_macroblock() {
        for (slices, expected) in [
            (vec![(1, 0), (3, 0)], Outside::RowWithoutASlice),
            (vec![(1, 0), (2, 1), (3, 0)], Outside::RowWithoutASlice),
            (
                vec![(1, 0), (1, 20), (2, 39), (3, 0)],
                Outside::RowWithoutASlice,
            ),
            (vec![(1, 0)], Outside::LastRowWithoutASlice),
            (vec![(1, 0), (2, 0)], Outside::LastRowWithoutASlice),
            (vec![(1, 0), (2, 0), (2, 39)], Outside::LastRowWithoutASlice),
        ] {
            let outside = refused(&[wide(true, &slices)]);
            assert_eq!(outside, expected, "{slices:?}");
            assert!(outside.damaged(), "{slices:?}");
        }
        // An MPEG-1 slice may go on into the next rows.
        for slices in [
            vec![(1, 0)],
            vec![(1, 0), (3, 0)],
            vec![(1, 0), (2, 20)],
            vec![(1, 0), (2, 0)],
        ] {
            inside(&[wide(false, &slices)]);
        }
    }

    #[test]
    fn zero_bytes_after_the_last_slice_need_the_stream_to_show_them_from_four_on() {
        let to_prove =
            |zeros: usize| inside(&[[first(), vec![0; zeros]].concat()])[0].zeros_to_prove;
        assert!(!to_prove(0));
        assert!(!to_prove(1));
        assert!(!to_prove(3));
        assert!(to_prove(4));
        assert!(to_prove(1000));
    }

    #[test]
    fn zero_bytes_after_a_header_are_stuffing_up_to_three() {
        let zeros_after_the_coding_extension =
            |zeros: usize| read(&[first_with_after_coding(&vec![0; zeros])])[0];
        assert!(zeros_after_the_coding_extension(3).is_ok());
        assert_eq!(
            zeros_after_the_coding_extension(4).map(|_| ()),
            Err(Outside::ZerosAfter(Element::PictureCodingExtension))
        );
        // As many as a quant matrix extension has, which they may stand for.
        assert_eq!(
            zeros_after_the_coding_extension(69).map(|_| ()),
            Err(Outside::ZerosAfter(Element::PictureCodingExtension))
        );
        let zeros_after_the_group_header = |zeros: usize| {
            read(&[[
                mpeg2_headers(),
                Group::default().bytes(),
                vec![0; zeros],
                mpeg2_picture(0, I),
            ]
            .concat()])[0]
                .map(|_| ())
        };
        assert_eq!(zeros_after_the_group_header(3), Ok(()));
        assert_eq!(
            zeros_after_the_group_header(4),
            Err(Outside::ZerosAfter(Element::GroupHeader))
        );
    }

    /// A first packet of an MPEG-2 or an MPEG-1 stream with `between` after the first of the two
    /// slices of its I picture.
    fn first_with_between_slices(mpeg2: bool, between: &[u8]) -> Vec<u8> {
        let headers = if mpeg2 {
            [
                mpeg2_headers(),
                Group::default().bytes(),
                picture_header(0, I, 7),
                Coding::of(I).bytes(),
            ]
            .concat()
        } else {
            [
                mpeg1_headers(testing::RATE_25, Group::default()),
                picture_header(0, I, 1),
            ]
            .concat()
        };
        [headers, slice(1, 0), between.to_vec(), slice(2, 0)].concat()
    }

    #[test]
    fn zero_bytes_between_two_slices_are_stuffing_while_too_few_for_the_headers_of_a_picture() {
        let with_zeros = |mpeg2: bool, zeros: usize| {
            read(&[first_with_between_slices(mpeg2, &vec![0; zeros])])[0]
        };
        // The headers of an MPEG-2 picture take 17 bytes and those of an MPEG-1 picture 8.
        for (mpeg2, most) in [(true, 16), (false, 7)] {
            for zeros in [0, 4, most] {
                let facts = with_zeros(mpeg2, zeros).unwrap_or_else(|outside| {
                    panic!("{zeros} zero bytes, MPEG-2 {mpeg2}: {outside:?}")
                });
                // The pictures' numbers have nothing to show for them.
                assert!(!facts.zeros_to_prove, "{zeros} zero bytes, MPEG-2 {mpeg2}");
            }
            for zeros in [most + 1, 1000] {
                assert_eq!(
                    with_zeros(mpeg2, zeros).map(|_| ()),
                    Err(Outside::ZerosBetweenSlices),
                    "{zeros} zero bytes, MPEG-2 {mpeg2}"
                );
            }
        }
    }

    #[test]
    fn bits_after_23_zero_bits_in_a_slice_are_outside_the_set() {
        // 22 zero bits and a set bit are fewer than a start code prefix has. 23 are a run
        // FFmpeg takes for the end of the slice: here the last bit of 0xFE, 16 more and the
        // first 6 of 0x02.
        let refusal = Err(Outside::BitsAfterZeros(Element::Slice));
        let with_after_the_last_slice =
            |after: &[u8]| read(&[[first(), after.to_vec()].concat()])[0].map(|_| ());
        let with_after_the_first_slice =
            |after: &[u8]| read(&[first_with_between_slices(true, after)])[0].map(|_| ());
        for with_after in [
            &with_after_the_last_slice as &dyn Fn(&[u8]) -> Result<(), Outside>,
            &with_after_the_first_slice,
        ] {
            assert_eq!(with_after(&[0xFF, 0, 0, 0x02]), Ok(()));
            assert_eq!(with_after(&[0xFE, 0, 0, 0x02]), refusal);
            assert_eq!(with_after(&[0, 0, 0, 0x80]), refusal);
            // The run can start inside a byte: 7 zero bits of 0x80 and 16 more.
            assert_eq!(with_after(&[0x80, 0, 0, 0xFF]), refusal);
            assert_eq!(with_after(&[0xC0, 0, 0, 0xFF]), Ok(()));
        }
    }

    #[test]
    fn zero_bits_are_counted_up_to_the_run_that_ends_a_slice() {
        let mut zero_bits = 0;
        assert!(!a_set_bit_follows_a_run_of_zeros(&[0; 100], &mut zero_bits));
        assert_eq!(zero_bits, 23);
        assert!(a_set_bit_follows_a_run_of_zeros(&[0x01], &mut zero_bits));
    }

    #[test]
    fn a_run_of_zero_bits_is_found_wherever_it_stands_in_a_slice() {
        // The run is looked for 16 bytes at a time. 23 zero bits and 22, after 0 to 40 bytes
        // with every bit set, and with one more after them.
        for before in 0..=40 {
            let with = |run: &[u8]| {
                let between = [vec![0xFF; before], run.to_vec(), vec![0xFF; before + 1]].concat();
                read(&[first_with_between_slices(true, &between)])[0].map(|_| ())
            };
            let refusal = Err(Outside::BitsAfterZeros(Element::Slice));
            assert_eq!(with(&[0xFE, 0, 0, 0x02]), refusal, "{before} bytes");
            assert_eq!(with(&[0, 0, 0, 0x80]), refusal, "{before} bytes");
            assert_eq!(with(&[0; 20]), refusal, "{before} bytes");
            assert_eq!(with(&[0xFF, 0, 0, 0x02]), Ok(()), "{before} bytes");
            assert_eq!(with(&[0xFE, 0, 0x01, 0x7F]), Ok(()), "{before} bytes");
        }
    }

    #[test]
    fn zero_bytes_after_user_data_are_stuffing_up_to_three() {
        // After a picture coding extension, where a quant matrix extension may follow.
        let in_a_picture = |after: &[u8]| {
            read(&[first_with_after_coding(
                &[user_data(), after.to_vec()].concat(),
            )])[0]
                .map(|_| ())
        };
        // After a sequence extension and after a group header.
        let in_the_headers = |after: &[u8]| {
            read(&[[
                mpeg2_headers(),
                user_data(),
                after.to_vec(),
                Group::default().bytes(),
                user_data(),
                after.to_vec(),
                mpeg2_picture(0, I),
            ]
            .concat()])[0]
                .map(|_| ())
        };
        // After the picture header of an MPEG-1 stream.
        let in_an_mpeg1_picture = |after: &[u8]| {
            read(&[[
                mpeg1_headers(testing::RATE_25, Group::default()),
                picture_header(0, I, 1),
                user_data(),
                after.to_vec(),
                slice(1, 0),
                slice(2, 0),
            ]
            .concat()])[0]
                .map(|_| ())
        };
        for with_after in [
            &in_a_picture as &dyn Fn(&[u8]) -> Result<(), Outside>,
            &in_the_headers,
            &in_an_mpeg1_picture,
        ] {
            assert_eq!(with_after(&[0; 3]), Ok(()));
            assert_eq!(
                with_after(&[0; 4]),
                Err(Outside::ZerosAfter(Element::UserData))
            );
            // 22 zero bits and a set bit, and 23, which the standards have only before a start
            // code.
            assert_eq!(with_after(&[0xFF, 0, 0, 0x02]), Ok(()));
            assert_eq!(
                with_after(&[0xFE, 0, 0, 0x02]),
                Err(Outside::BitsAfterZeros(Element::UserData))
            );
        }
    }

    #[test]
    fn a_picture_that_repeats_a_field_says_so() {
        let repeating = Coding {
            repeat_first_field: true,
            ..Coding::of(I)
        };
        let facts = |coding| inside(&[first_coded(SequenceExtension::default(), coding)])[0];
        assert!(facts(repeating).repeats);
        assert!(!facts(Coding::of(I)).repeats);
        assert!(!inside(&[first_mpeg1()])[0].repeats);
    }

    #[test]
    fn a_sequence_end_code_ends_a_packet_after_the_last_slice() {
        let end = SEQUENCE_END_CODE.to_vec();
        let facts = inside(&[[first(), end.clone()].concat()])[0];
        assert!(facts.end_code);
        assert!(!facts.zeros_to_prove);
        // Stuffing before the code.
        let facts = inside(&[[first(), vec![0; 5], end.clone()].concat()])[0];
        assert!(facts.end_code);
        assert!(facts.zeros_to_prove);
        for packet in [
            [first(), end.clone(), vec![0]].concat(),
            [first(), end.clone(), end.clone()].concat(),
            [first(), end.clone(), mpeg2_headers()].concat(),
            [mpeg2_headers(), end.clone(), mpeg2_picture(0, I)].concat(),
            [first()[..47].to_vec(), end.clone()].concat(),
        ] {
            assert_eq!(refused(&[packet]), Outside::EndCodeNotAtTheEnd);
        }
        assert_eq!(
            refused(&[first(), end.clone()]),
            Outside::EndCodeNotAtTheEnd
        );
        assert_eq!(
            refused(&[first(), [user_data(), end].concat()]),
            Outside::Order {
                found: Element::UserData,
                after: Element::PacketStart
            }
        );
    }

    #[test]
    fn a_new_sequence_after_an_end_code_repeats_the_one_before_and_starts_afresh() {
        let end = SEQUENCE_END_CODE.to_vec();
        let ended = [first(), end.clone()].concat();
        inside(&[
            ended.clone(),
            first(),
            mpeg2_picture(1, P),
            mpeg2_picture(2, P),
        ]);
        // Two codes in a row of sequences.
        inside(&[ended.clone(), ended.clone(), first()]);
        assert_eq!(
            refused(&[ended.clone(), mpeg2_picture(1, P)]),
            Outside::NoSequenceHeaderAfterAnEndCode
        );
        assert_eq!(
            refused(&[
                ended.clone(),
                [Group::default().bytes(), mpeg2_picture(0, I)].concat()
            ]),
            Outside::NoSequenceHeaderAfterAnEndCode
        );
        assert_eq!(
            refused(&[
                ended.clone(),
                [mpeg2_headers(), mpeg2_picture(0, P)].concat()
            ]),
            Outside::NoIPictureFirst
        );
        // A B picture after the first I picture may predict from before the code, in an open
        // group and in one marked closed.
        for closed in [false, true] {
            let group = Group {
                closed,
                ..Group::default()
            };
            assert_eq!(
                refused(&[ended.clone(), first_in(group), mpeg2_picture(1, B)]),
                Outside::BPictureAfterANewSequence
            );
        }
        inside(&[
            ended.clone(),
            first(),
            mpeg2_picture(2, P),
            mpeg2_picture(1, B),
        ]);
        // Other quantiser matrices than before the code.
        let with_matrix = |value| {
            [
                Sequence {
                    intra_matrix: Some(value),
                    ..Sequence::default()
                }
                .bytes(),
                SequenceExtension::default().bytes(),
                mpeg2_picture(0, I),
            ]
            .concat()
        };
        assert_eq!(
            refused(&[ended, with_matrix(16)]),
            Outside::NewSequenceDiffers
        );
        inside(&[[with_matrix(16), end.clone()].concat(), with_matrix(16)]);
        assert_eq!(
            refused(&[[with_matrix(16), end].concat(), with_matrix(17)]),
            Outside::NewSequenceDiffers
        );
    }

    #[test]
    fn user_data_with_the_mark_of_the_tmpgenc_encoder_is_refused() {
        let marked = |before: usize| {
            [
                mpeg2_headers(),
                vec![0, 0, 1, code::USER_DATA],
                vec![0x55; before],
                TMPGENC_MARK.to_vec(),
                vec![0x55],
                mpeg2_picture(0, I),
            ]
            .concat()
        };
        // FFmpeg looks at the first 20 positions.
        assert_eq!(refused(&[marked(0)]), Outside::EncoderWorkaround);
        assert_eq!(refused(&[marked(19)]), Outside::EncoderWorkaround);
        inside(&[marked(20)]);
        // The mark ends in the first byte of the next start code, which FFmpeg reads on into.
        let mark = &TMPGENC_MARK[..TMPGENC_MARK.len() - 1];
        assert_eq!(
            refused(&[[
                mpeg2_headers(),
                vec![0, 0, 1, code::USER_DATA, 0x55],
                mark.to_vec(),
                mpeg2_picture(0, I),
            ]
            .concat()]),
            Outside::EncoderWorkaround
        );
        assert_eq!(
            refused(&[[
                mpeg1_headers(testing::RATE_25, Group::default()),
                vec![0, 0, 1, code::USER_DATA],
                TMPGENC_MARK.to_vec(),
                mpeg1_picture(0, I),
            ]
            .concat()]),
            Outside::EncoderWorkaround
        );
    }

    /// What the last packet of a stream reads as with a decoder configuration.
    fn configured(configuration: &[u8], packets: &[Vec<u8>]) -> Result<PacketFacts, Outside> {
        read_with(configuration, packets).pop().expect("a packet")
    }

    #[test]
    fn the_decoder_configuration_holds_the_first_sequence_header() {
        let group_and_picture = [Group::default().bytes(), mpeg2_picture(0, I)].concat();
        // The stream's packets need no sequence header of their own.
        let facts =
            configured(&mpeg2_headers(), std::slice::from_ref(&group_and_picture)).expect("inside");
        assert_eq!(facts.rate, None);
        assert_eq!(configured(&mpeg2_headers(), &[first()]).map(|_| ()), Ok(()));
        // Zero bytes before its first start code are stuffing.
        assert_eq!(
            configured(&[vec![0; 3], mpeg2_headers()].concat(), &[first()]).map(|_| ()),
            Ok(())
        );
        let mpeg1 = Sequence::default().bytes();
        assert_eq!(
            configured(
                &mpeg1,
                &[[Group::default().bytes(), mpeg1_picture(0, I)].concat()]
            )
            .map(|_| ()),
            Ok(())
        );
        // An MPEG-2 configuration for an MPEG-1 stream, and another frame rate.
        assert_eq!(
            configured(&mpeg2_headers(), &[first_mpeg1()]),
            Err(Outside::SequenceChanges(Element::SequenceExtension))
        );
        let other_rate = [
            Sequence {
                rate: RATE_24,
                ..Sequence::default()
            }
            .bytes(),
            SequenceExtension::default().bytes(),
        ]
        .concat();
        assert_eq!(
            configured(&other_rate, &[first()]),
            Err(Outside::SequenceChanges(Element::SequenceHeader))
        );
    }

    #[test]
    fn a_decoder_configuration_with_more_than_sequence_data_is_refused() {
        for configuration in [
            [mpeg2_headers(), mpeg2_picture(0, I)].concat(),
            [mpeg2_headers(), Group::default().bytes(), user_data()].concat(),
            [
                mpeg2_headers(),
                Group::default().bytes(),
                Group::default().bytes(),
            ]
            .concat(),
            [mpeg2_headers(), mpeg2_headers()].concat(),
            Group::default().bytes(),
            user_data(),
            vec![0x47, 0, 0, 1],
        ] {
            assert_eq!(
                configured(&configuration, &[first()]),
                Err(Outside::Configuration),
                "{configuration:?}"
            );
        }
        // What a sequence header may not hold in the stream, it may not hold here.
        assert_eq!(
            configured(
                &[
                    mpeg2_headers(),
                    vec![0, 0, 1, code::USER_DATA],
                    TMPGENC_MARK.to_vec()
                ]
                .concat(),
                &[first()]
            ),
            Err(Outside::EncoderWorkaround)
        );
        assert_eq!(
            configured(&[mpeg2_headers(), vec![0, 0, 1]].concat(), &[first()]),
            Err(Outside::StartCodeCut)
        );
    }

    #[test]
    fn a_sequence_display_extension_may_be_missing_in_the_configuration_alone() {
        let with_display = [
            mpeg2_headers(),
            user_data(),
            sequence_display_extension(Some(1)),
        ]
        .concat();
        let stream_first = [with_display.clone(), mpeg2_picture(0, I)].concat();
        // FFmpeg cuts the configuration it takes from a stream at the first user data.
        assert_eq!(
            configured(&mpeg2_headers(), std::slice::from_ref(&stream_first)).map(|_| ()),
            Ok(())
        );
        // From then on the stream's first header counts.
        assert_eq!(
            configured(
                &mpeg2_headers(),
                &[
                    stream_first,
                    [mpeg2_headers(), mpeg2_picture(1, P)].concat()
                ]
            ),
            Err(Outside::SequenceChanges(Element::SequenceDisplayExtension))
        );
        assert_eq!(
            configured(&with_display, &[first()]),
            Err(Outside::SequenceChanges(Element::SequenceDisplayExtension))
        );
    }

    #[test]
    fn a_group_header_in_the_configuration_sets_closed_gop_as_ffmpeg_reads_it() {
        let closed = Group {
            closed: true,
            ..Group::default()
        };
        let configuration = [mpeg2_headers(), closed.bytes()].concat();
        // The first packet has no headers of its own: the configuration's group is its group.
        assert_eq!(
            configured(&configuration, &[mpeg2_picture(0, I), mpeg2_picture(1, B)])
                .map(|facts| facts.forward_reference),
            Ok(ForwardReference::GreyForAClosedGroup)
        );
        // The stream's own group header replaces it.
        assert_eq!(
            configured(&configuration, &[first(), mpeg2_picture(1, B)])
                .map(|facts| facts.forward_reference),
            Ok(ForwardReference::Missing)
        );
    }

    #[test]
    fn a_group_header_in_the_configuration_keeps_its_broken_link() {
        let broken = Group {
            closed: true,
            broken_link: true,
            ..Group::default()
        };
        let configuration = [mpeg2_headers(), broken.bytes()].concat();
        assert_eq!(
            configured(&configuration, &[mpeg2_picture(0, I), mpeg2_picture(1, B)]),
            Err(Outside::BrokenLink)
        );
    }

    #[test]
    fn a_sequence_header_between_the_configurations_group_header_and_its_picture_is_refused() {
        // FFmpeg keeps `closed_gop` of the configuration's group header, and the sequence header
        // of the packet stands where the syntax has none.
        let configuration = [mpeg2_headers(), Group::default().bytes()].concat();
        let without_group = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        assert_eq!(
            configured(&configuration, std::slice::from_ref(&without_group)),
            Err(Outside::ConfigurationGroupNotRepeated)
        );
        // Without a group header in the configuration, the packet is a sequence without one.
        assert_eq!(
            configured(&mpeg2_headers(), &[without_group]).map(|_| ()),
            Ok(())
        );
    }

    #[test]
    fn a_codec_tag_that_ffmpeg_decodes_another_way_is_refused() {
        let read = |tag: &[u8; 4]| tag_decoded_another_way(u32::from_le_bytes(*tag));
        for tag in [b"VCR2", b"vcr2", b"BW10", b"bw10", b"SLIF", b"Slif"] {
            assert_eq!(read(tag), Some(Outside::CodecTag(*tag)), "{tag:?}");
        }
        // What AVI and QuickTime files call MPEG-2 video, a stream type of a transport stream,
        // and the tag that only makes FFmpeg pass over a picture in the configuration.
        for tag in [b"mpg2", b"m2v1", b"xd5c", b"\x02\0\0\0", b"AVmp"] {
            assert_eq!(read(tag), None, "{tag:?}");
        }
        assert_eq!(
            Outside::CodecTag(*b"VCR2").to_string(),
            "the container marks the video with the code VCR2, and FFmpeg decodes video with \
             that mark in another way than the standards say"
        );
    }

    #[test]
    fn a_refusal_says_what_seizurecheck_does_not_read_and_names_damage_only_where_it_is() {
        assert_eq!(
            Outside::OneFieldOfAFrame.to_string(),
            "a packet of the video stream holds one field picture of a frame and not the other. \
             seizurecheck reads a frame coded as two field pictures when one packet holds both"
        );
        // A container may store each field picture in a packet of its own.
        assert!(!Outside::OneFieldOfAFrame.damaged());
        assert!(!Outside::FieldFlags.damaged());
        assert_eq!(
            Outside::Fields(FieldMismatch::TemporalReference).to_string(),
            "the two field pictures of a packet have different temporal references, so they \
             are not the two fields of one frame. FFmpeg decodes them into one frame"
        );
        assert_eq!(
            Outside::Order {
                found: Element::UserData,
                after: Element::Slice
            }
            .to_string(),
            "user data follows a slice, where the syntax of MPEG-1 and MPEG-2 video has none"
        );
        assert_eq!(
            Outside::LastRowWithoutASlice.to_string(),
            "the last macroblock row of a picture has no slice: the picture is cut short"
        );
        // A part of a picture that no slice codes is damage wherever it lies.
        for damage in [
            Outside::FirstSliceNotAtTheStart,
            Outside::RowWithoutASlice,
            Outside::LastRowWithoutASlice,
            // So is a frame without one of its two field pictures.
            Outside::Fields(FieldMismatch::TemporalReference),
            Outside::Fields(FieldMismatch::Parity),
            Outside::Fields(FieldMismatch::CodingTypes),
            Outside::Fields(FieldMismatch::FramePicture),
        ] {
            assert!(damage.damaged(), "{damage:?}");
        }
        for layout in [
            Outside::NoSequenceHeaderFirst,
            Outside::UnprovenStuffing,
            Outside::SliceOrder,
            Outside::StartCode(0xB9),
            Outside::EncoderWorkaround,
            Outside::CodecTag(*b"VCR2"),
            Outside::StartCodeReadAsData,
            Outside::ConfigurationGroupNotRepeated,
        ] {
            assert!(!layout.damaged(), "{layout:?}");
        }
    }
}
