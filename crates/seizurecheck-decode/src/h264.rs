//! Follows the frame numbers of an H.264 stream, to find a frame that is missing from it.
//!
//! H.264 numbers the frames that other frames depend on. A frame that is not the first of its
//! sequence carries the number of the last such frame before it or the next number, so a
//! number further on means that a frame was never written or got lost. FFmpeg's decoder puts
//! a copy of an earlier frame in the place of the missing one and reports no error, so the
//! check is done here, on the packets, before the decoder gets them. Why:
//! `docs/adr/0085-a-frame-missing-from-an-h264-stream-is-found-by-its-frame-numbers.md`.
//!
//! The reader must hold the parameter sets FFmpeg holds, or it reads a frame number with the
//! wrong width. So it takes them where FFmpeg takes them, and it forgets a set it cannot read
//! as FFmpeg reads it. A slice without its sets is passed over: no gap is reported for it, and
//! FFmpeg reports what is wrong with the stream, if anything is.
//!
//! The same reader follows how the sequence parameter sets describe the colours, see
//! [`crate::colour_descriptions`], where a set that FFmpeg made up counts only once a slice uses
//! it, see [`MADE_UP_SETS`], whether they state a frame rate, see [`crate::stated_rates`],
//! and the alternative transfer characteristics messages, see [`crate::alternative_transfer`].
//! It also follows the picture order count of each picture, to find a hole in display order
//! near the end of the stream, see [`crate::display_order`].

use std::collections::BTreeMap;
use std::fmt;
use std::fmt::Write as _;
use std::iter;

use sha3::{Digest as _, Sha3_256};

use crate::alternative_transfer::{self, Transfers};
use crate::colour_descriptions::{self, Description, Descriptions, Mixed, SEQUENCE_PARAMETER_SETS};
use crate::display_order::{DisplayOrder, MOST_PICTURES_BUFFERED, Unwrapped};
use crate::info::{LeadingPictures, Rational};
use crate::stated_rates::{StatedRates, Ticks, TimingInformation, Unstated};
use crate::stream_start::Window;

/// A frame number that shows a missing frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gap {
    /// A picture whose number does not follow the one before.
    Skipped {
        /// The number of the last frame that others depend on.
        previous: u32,
        /// The number found where `previous` or the number after it had to stand.
        found: u32,
    },
    /// A slice of a redundant picture that repeats another picture than the one before it.
    Repeated {
        /// The number of the slices before it.
        previous: u32,
        /// The number it states, which is that of the picture it repeats.
        found: u32,
    },
}

impl fmt::Display for Gap {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Skipped { previous, found } => write!(
                formatter,
                "the H.264 stream goes from frame number {previous} to {found}, so at least one \
                 frame is missing"
            ),
            Self::Repeated { previous, found } => write!(
                formatter,
                "the H.264 stream repeats a part of a picture with frame number {found} after the \
                 number {previous}, so that picture is missing"
            ),
        }
    }
}

/// A field picture whose frame has no other field picture beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LoneField(Field);

impl fmt::Display for LoneField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(Field { bottom, frame, .. }) = self;
        let parity = if *bottom { "bottom" } else { "top" };
        write!(
            formatter,
            "the H.264 stream has a {parity} field with frame number {frame} and no other field of \
             its frame after it, so at least one field is missing, there or before it"
        )
    }
}

/// Why FFmpeg can drop a picture or put it in another place than the stream does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Misplaced {
    /// The order count started again without an IDR picture, at this picture or at one before it.
    Restart,
    /// The place of the picture follows from its frame number, and the stream skips the number 0,
    /// where the numbers start again.
    SkippedZero,
    /// This reader cannot tell whether the order count starts again at the picture.
    Unread,
}

impl fmt::Display for Misplaced {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Restart => {
                "an H.264 stream whose order of the pictures starts again without an IDR picture, \
                 where FFmpeg can drop pictures or show them in another order"
            }
            Self::SkippedZero => {
                "an H.264 stream that skips the frame number 0 where its frame numbers start again, \
                 so that FFmpeg can show pictures in another order"
            }
            Self::Unread => {
                "an H.264 stream with a slice header that seizurecheck cannot read as far as the \
                 mark that starts the order of the pictures again, where FFmpeg can drop pictures \
                 or show them in another order"
            }
        })
    }
}

/// What the active sequence declares for one frame coded as a single picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Presentation {
    pub(crate) raster: (u32, u32),
    pub(crate) period: Rational,
}

/// A packet supplies one PES time. Only the slices of one frame may share it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PacketPicture {
    Empty,
    Frame {
        picture_set: u32,
        number: u32,
        idr: bool,
        presentation: Presentation,
    },
    Unread,
}

/// What a slice header needs from its sequence parameter set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sequence {
    /// How many bits a frame number has.
    frame_number_bits: u32,
    /// How many reference frames the stream keeps.
    reference_frames: u32,
    /// Whether the stream says that it may skip frame numbers on purpose.
    gaps_allowed: bool,
    /// How the slices state where their picture is shown.
    order: OrderCount,
    /// Whether the pictures have no chroma.
    grey: bool,
    /// Whether every picture is a frame, `frame_mbs_only_flag`, or `None` when the set is cut
    /// short before it.
    frames_only: Option<bool>,
    /// Visible luma samples, even for a progressive stream or a set without timing information.
    visible: Option<VisiblePicture>,
    /// Absent when this set cannot describe an interlaced frame for the field model.
    presentation: Option<Presentation>,
    /// How the set describes the colours.
    colours: Description,
    /// Whether FFmpeg made up the set. Its description counts once a slice uses the set, and that
    /// of every other set counts when the set is read.
    made_up: bool,
    /// The kind of set, when it states the full range.
    full_range: Option<FullRange>,
}

/// A sequence parameter set that states the full range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FullRange {
    /// Byte for byte one of [`MADE_UP_SETS`], read before the first slice.
    OfAvcIntra,
    /// Any other set, or one read later.
    OfAnyH264,
}

/// What the sequence parameter set that the first slice uses says about the range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FirstSet {
    /// Nothing: FFmpeg made the set up.
    MadeUp,
    /// The full range, in a set of the stream's own.
    FullRange {
        /// Whether the set is, byte for byte, one of those FFmpeg makes up for AVC-Intra, which
        /// AVC-Intra cameras write too.
        of_avc_intra: bool,
    },
    /// The narrow range or nothing, or this reader could not read the set.
    Other,
}

impl FirstSet {
    fn of(sequence: Option<Sequence>) -> Self {
        match sequence {
            Some(Sequence { made_up: true, .. }) => Self::MadeUp,
            Some(Sequence {
                full_range: Some(set),
                ..
            }) => Self::FullRange {
                of_avc_intra: set == FullRange::OfAvcIntra,
            },
            _ => Self::Other,
        }
    }
}

/// What this reader takes from a picture parameter set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PictureSet {
    /// The number of its sequence parameter set.
    sequence_id: u32,
    /// The sequence parameter set of that number when the picture parameter set was read.
    sequence: Sequence,
    /// `None` when the set is cut short before them, or splits the picture into slice groups.
    slices: Option<SliceFields>,
}

/// Which fields a slice header has between its order count and its memory management operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SliceFields {
    /// `bottom_field_pic_order_in_frame_present_flag`.
    bottom_order_count: bool,
    /// How many pictures the two lists of references hold where the slice states no other number.
    references: [u32; 2],
    /// Whether a P slice and whether a B slice states weights: `weighted_pred_flag`, and
    /// `weighted_bipred_idc` of 1.
    weighted: [bool; 2],
    /// `redundant_pic_cnt_present_flag`.
    redundant_pictures: bool,
}

impl SliceFields {
    /// Reads them from what follows the number of the sequence parameter set (7.3.2.2).
    fn read(bits: &mut Bits) -> Option<Self> {
        let _entropy_coding = bits.take(1)?;
        let bottom_order_count = bits.take(1)? == 1;
        let more_slice_groups = bits.unsigned()?;
        if more_slice_groups > 0 {
            return None;
        }
        let references = [bits.unsigned()?, bits.unsigned()?].map(|less_one| less_one + 1);
        let weighted = [bits.take(1)? == 1, bits.take(2)? == 1];
        let _quantisers_and_chroma_offset = [bits.signed()?, bits.signed()?, bits.signed()?];
        let _deblocking_and_constrained_intra = bits.take(2)?;
        Some(Self {
            bottom_order_count,
            references,
            weighted,
            redundant_pictures: bits.take(1)? == 1,
        })
    }
}

/// Whether a picture marks every earlier picture as unused for reference, which starts the order
/// count again at it as an IDR picture does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Restart {
    No,
    /// It does, and from then on its own order count is this.
    At(u32),
    /// It does, in a stream whose order counts this reader does not follow.
    Unfollowed,
    /// It does, in a stream whose pictures are shown in the order they are decoded in, before it and
    /// after it.
    InOrder,
    /// This reader cannot tell.
    Unread,
}

/// Where a parameter set was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    /// In the configuration the stream starts with, which FFmpeg makes up for some streams.
    FirstConfiguration,
    /// In a packet, or in a configuration that a packet brings along.
    Stream,
}

/// The SHA3-256 digests of the six sequence parameter sets FFmpeg makes up, each from its header
/// byte to its last byte that is not zero.
///
/// FFmpeg's MXF reader gives an H.264 stream that is 1920, 1440, 1280 or 960 pixels wide one of
/// six configurations, picked by the width and by whether the file says progressive, and its
/// MOV reader does the same for an AVC-Intra sample entry without a configuration
/// (`ff_generate_avci_extradata` in `libavformat/demux_utils.c`). The ffmpeg program writes the
/// set into the configuration record of a copy. All six state the full range and BT.709, which
/// the stream's own sets mostly do not. A made-up set that no slice uses tags no frame. That is
/// so for a stream whose slices all name picture parameter sets that were read with sequence
/// parameter sets of its own. Without this list such a stream would be refused wherever its own
/// sets describe the colours in another way than the made-up one. Why:
/// `docs/adr/0340-a-sequence-parameter-set-ffmpeg-made-up-counts-only-once-a-slice-uses-it.md`.
const MADE_UP_SETS: [&str; 6] = [
    // 1920 wide, progressive and not.
    "b090e9a93efded3d11180d5a8a31c210f7a7b7981bbf0fa2e4ea2df14aaae7f1",
    "b8ff0fbacd3809cdb3d20ce315c9548ba5ace634bbc7e77ea28cfe24a39ded44",
    // 1440 wide, progressive and not.
    "1f39c81c6856407358be98d451ce22e2fb5d4b4cec18d2a392632004f630a014",
    "7c3d937adf3e45b6c5ffc544bdbf43e2d9a305f08d242a8bc05dcf294728f139",
    // 1280 wide and 960 wide.
    "78d8d5617f16aa705bb857dd08d65ced72e4cbf9f14a558d6820a556adc39f38",
    "92a61e6b3165c7a3ebf8b79a4139c768fd1e81482698df533b7546ae1f5558f2",
];

/// The place in [`MADE_UP_SETS`] of a sequence parameter set that is, byte for byte, one of those
/// FFmpeg makes up. Zero bytes after the set belong to no unit: FFmpeg's tables have some, and a
/// configuration record has none.
fn made_up(set: &[u8]) -> Option<usize> {
    let end = set
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |last| last + 1);
    let digest = Sha3_256::digest(&set[..end])
        .iter()
        .fold(String::new(), |mut hex, byte| {
            // Writing to a `String` cannot fail.
            let _ = write!(hex, "{byte:02x}");
            hex
        });
    MADE_UP_SETS.iter().position(|known| *known == digest)
}

/// The made-up sets in a configuration with start codes: the place of each in [`MADE_UP_SETS`]
/// and how it describes the colours.
#[cfg(test)]
pub(crate) fn made_up_sets_of(configuration: &[u8]) -> Vec<(usize, Description)> {
    units(configuration, split_at_start_codes)
        .filter_map(|unit| {
            let place = made_up(unit)?;
            let payload = without_emulation_prevention(unit.get(1..)?);
            Some((place, sequence(&payload)?.2.colours))
        })
        .collect()
}

/// How the slices of a sequence parameter set state where their picture is shown,
/// `pic_order_cnt_type` in the words of H.264 (8.2.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OrderCount {
    /// The low bits of the picture order count, `pic_order_cnt_lsb`, of this many bits.
    LowBits(u32),
    /// Offsets from a cycle the set states, which seizurecheck does not follow. A slice adds its own
    /// offsets unless they are `always_zero`.
    Cycle { always_zero: bool },
    /// The pictures are shown in the order they are decoded in.
    DecodingOrder,
}

/// The unit types this module reads, `nal_unit_type` in the words of H.264.
mod unit_type {
    pub(super) const SLICE: u8 = 1;
    pub(super) const SLICE_DATA_PARTITION_A: u8 = 2;
    pub(super) const IDR_SLICE: u8 = 5;
    pub(super) const SEI: u8 = 6;
    pub(super) const SEQUENCE_PARAMETER_SET: u8 = 7;
    pub(super) const PICTURE_PARAMETER_SET: u8 = 8;
    pub(super) const FILLER_DATA: u8 = 12;
}

/// The low five bits of a unit's header byte are its type.
const TYPE_BITS: u8 = 0b1_1111;

/// The top bit of a unit's header byte, which H.264 forbids. FFmpeg skips a unit that has it.
const FORBIDDEN_BIT: u8 = 0b1000_0000;

/// The two kinds of parameter set a configuration record of MP4 counts, in its order, each with
/// the bits of its count.
const COUNTED_SETS: [(u8, u8); 2] = [
    (0b1_1111, unit_type::SEQUENCE_PARAMETER_SET),
    (0xff, unit_type::PICTURE_PARAMETER_SET),
];
/// The highest number of a picture parameter set, `pic_parameter_set_id` in the words of
/// H.264. FFmpeg refuses a higher one (`MAX_PPS_COUNT` in `libavcodec/h264_ps.h`).
const MAX_PICTURE_SET_NUMBER: u32 = 255;

/// The frame numbers of one H.264 stream, packet after packet.
#[derive(Debug)]
pub(crate) struct FrameNumbers {
    /// Whether a length stands before each unit of a packet. Otherwise the units follow start
    /// codes. FFmpeg decides this again for every packet, see [`Self::follow_framing`].
    lengths: bool,
    /// The size of that length in bytes, 0 until a configuration record states it. FFmpeg
    /// keeps the two apart (`is_avc` and `nal_length_size`), and so does this reader.
    length_size: usize,
    sequences: BTreeMap<u32, Sequence>,
    /// The description each picture parameter set bound when it was read.
    /// Replacing an SPS must not change an existing PPS: FFmpeg retains its SPS object.
    /// See docs/adr/0258-h264-picture-sets-retain-their-sequence-description.md.
    pictures: BTreeMap<u32, PictureSet>,
    /// A slice has selected a picture set whose crop disagrees with the current sequence set.
    conflicting_crop: bool,
    /// Last reference-frame number, its bit width and whether gaps were allowed.
    previous: Option<(u32, u32, bool)>,
    /// Whether the picture read last starts the count again, which holds for the pictures after it:
    /// its own slices all state the number it has in the count before.
    restarted: bool,
    /// The frame number of the picture read last, as the next picture counts on from it.
    last_number: Option<u32>,
    /// The frame number that the slices of the picture read last state, with its length in bits and
    /// whether the numbers may have gaps.
    stated_number: Option<(u32, u32, bool)>,
    picture: PacketPicture,
    /// How the sequence parameter sets describe the colours.
    colours: Descriptions,
    /// What the made-up sets of the first configuration state, which has not counted when they
    /// were read: see [`MADE_UP_SETS`]. `None` once a unit came by that FFmpeg reads otherwise
    /// than this reader. From then on the reader cannot tell which sets FFmpeg holds, and a
    /// made-up set counts like any other.
    held_back: Option<Vec<Description>>,
    /// What the set of the first slice says about the range, `None` before that slice.
    first_set: Option<FirstSet>,
    /// Whether every sequence parameter set states a frame rate.
    rates: StatedRates,
    /// Where each picture is shown.
    display_order: DisplayOrder,
    /// The picture order count of the pictures before, for its highest bits.
    order_count: Unwrapped,
    /// How many pictures were decoded since the last IDR picture, which places the pictures
    /// of a set whose pictures are shown in decoding order.
    decoded: i64,
    transfers: Transfers,
    /// The pictures after the first that are shown before it.
    leading: Leading,
    /// How FFmpeg counts on after a picture that started the order count again, up to the next
    /// reference picture.
    after_restart: Option<CountedOn>,
    /// The highest place of a picture since the order count started last.
    highest: Option<i64>,
    /// Set once FFmpeg can drop or misplace one of the pictures read so far.
    misplaced: Option<Misplaced>,
    /// The field picture read last, when the other field of its frame has not come.
    first_field: Option<Field>,
    /// The first field picture whose frame turned out to have no other field.
    lone_field: Option<LoneField>,
    /// What the set of the slice read last says about reference pictures.
    window: Option<Window>,
    #[cfg(test)]
    read: Vec<Option<u32>>,
}

/// The pictures right after the first picture of a stream that are shown before it, which
/// FFmpeg does not output when the first picture is no IDR picture: they may depend on pictures
/// before it (`h264_select_output_frame` in `libavcodec/h264_slice.c`). Why:
/// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Leading {
    /// No picture came yet.
    Unstarted,
    /// The first picture is no IDR picture and is shown at `start`. `count` pictures after it are
    /// shown before it, and then came `later` pictures shown after it.
    Counting { start: i64, count: u64, later: u32 },
    /// The count is over: the order count started again, or so many pictures shown after the first
    /// came that FFmpeg returned the first one.
    Counted(u64),
    /// A picture before the end of the count is shown where this reader cannot tell, or before
    /// the first picture although one shown after it came already. FFmpeg may leave a picture out
    /// in both cases.
    Uncounted,
}

/// The order count as FFmpeg goes on with it after a picture that started it again. It holds the
/// next pictures against the count from before (`ff_h264_init_poc` in
/// `libavcodec/h264_parse.c`), so that one of them can get a turn more than another.
#[derive(Clone, Copy, Debug)]
struct CountedOn {
    count: Unwrapped,
    /// How much higher FFmpeg's count of the pictures so far is than the stream's.
    ahead: Option<i64>,
}

impl Default for FrameNumbers {
    fn default() -> Self {
        Self {
            lengths: false,
            length_size: 0,
            sequences: BTreeMap::new(),
            pictures: BTreeMap::new(),
            conflicting_crop: false,
            previous: None,
            last_number: None,
            stated_number: None,
            picture: PacketPicture::Empty,
            colours: Descriptions::new("H.264", SEQUENCE_PARAMETER_SETS),
            held_back: Some(Vec::new()),
            first_set: None,
            rates: StatedRates::new("H.264", SEQUENCE_PARAMETER_SETS),
            display_order: DisplayOrder::default(),
            order_count: Unwrapped::default(),
            decoded: 0,
            transfers: Transfers::new("H.264"),
            leading: Leading::Unstarted,
            after_restart: None,
            restarted: false,
            highest: None,
            misplaced: None,
            first_field: None,
            lone_field: None,
            window: None,
            #[cfg(test)]
            read: Vec::new(),
        }
    }
}

impl FrameNumbers {
    /// Starts with the decoder configuration the stream carries.
    pub(crate) fn new(configuration: &[u8]) -> Self {
        let mut numbers = Self::default();
        numbers.take_configuration(configuration, Origin::FirstConfiguration);
        numbers
    }

    /// Takes a decoder configuration that a packet brings along to replace the one before, as
    /// FLV and MP4 files do when their parameter sets change.
    pub(crate) fn configure(&mut self, configuration: &[u8]) {
        self.take_configuration(configuration, Origin::Stream);
    }

    /// Takes a decoder configuration. It is the configuration record of MP4 when it starts with
    /// a 1 and a piece of a stream with start codes otherwise (`ff_h264_decode_extradata` in
    /// FFmpeg's `libavcodec/h264_parse.c`).
    fn take_configuration(&mut self, configuration: &[u8], origin: Origin) {
        /// FFmpeg refuses a shorter record.
        const SHORTEST_RECORD: usize = 7;
        match configuration {
            [] => {}
            [1, ..] => {
                self.lengths = true;
                if let [_, _, _, _, sizes, sets @ ..] = configuration
                    && configuration.len() >= SHORTEST_RECORD
                    && self.read_record(sets, origin).is_some()
                {
                    self.length_size = usize::from(sizes & 0b11) + 1;
                }
            }
            _ => {
                self.lengths = false;
                units(configuration, split_at_start_codes)
                    .for_each(|unit| self.parameter_set(unit, origin));
            }
        }
    }

    /// Reads the parameter sets of a configuration record: a count in the low five bits of a
    /// byte and then the sequence parameter sets, a count byte and then the picture parameter
    /// sets, each set behind a length of two bytes. `None` when a length goes beyond the
    /// record, in which case FFmpeg does not take the size of the lengths from the record.
    fn read_record(&mut self, sets: &[u8], origin: Origin) -> Option<()> {
        let mut rest = sets;
        for (count_bits, _) in COUNTED_SETS {
            // FFmpeg reads a count that is missing at the end as 0.
            let Some((&count, after)) = rest.split_first() else {
                break;
            };
            rest = after;
            for _ in 0..count & count_bits {
                let (unit, after) = split_length(rest, 2)?;
                self.parameter_set(unit, origin);
                rest = after;
            }
        }
        Some(())
    }

    /// An error once two sequence parameter sets read so far describe the colours in two ways.
    pub(crate) fn colours(&self) -> Result<(), Mixed> {
        self.colours.check()
    }

    /// An error once a sequence parameter set read so far states no frame rate.
    pub(crate) fn rates(&self) -> Result<(), Unstated> {
        self.rates.check()
    }

    /// An error once the alternative transfer characteristics messages read so far can give a
    /// frame the transfer function of another coded video sequence.
    pub(crate) fn transfers(&self) -> Result<(), alternative_transfer::Mixed> {
        self.transfers.check()
    }

    /// Whether the stream has carried any H.264 alternative transfer characteristics message.
    pub(crate) fn saw_alternative_transfer(&self) -> bool {
        self.transfers.saw_message()
    }

    /// Whether the alternative transfer characteristics messages state HLG over sequence
    /// parameter sets that state the BT.2020 curve.
    pub(crate) fn hlg_over_bt2020(&self) -> bool {
        self.transfers
            .hlg_over_bt2020(self.colours.first_transfer())
    }

    /// What the sequence parameter set that FFmpeg decodes the first slice with says about the
    /// range, `None` before that slice. Only the first slice counts: how many packets were read
    /// when the first frame comes out depends on the decoder's threads. Why:
    /// `docs/adr/0505-avc-intra-without-parameter-sets-is-read-as-a-stream-without-colour-tags.md`
    /// and `docs/adr/0506-the-full-range-an-avc-intra-stream-states-is-not-followed.md`.
    pub(crate) const fn first_set(&self) -> Option<FirstSet> {
        self.first_set
    }

    /// Whether two readers can show different parts of a picture that a slice actually uses.
    pub(crate) const fn conflicting_crop(&self) -> bool {
        self.conflicting_crop
    }

    /// Reads a packet of the stream. An error is a frame number that skips at least one frame.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Gap> {
        self.picture = PacketPicture::Empty;
        self.conflicting_crop = false;
        if self.lengths && is_configuration_record(data) {
            self.configure(data);
            return Ok(());
        }
        self.follow_framing(data);
        if !self.lengths {
            return units(data, split_at_start_codes).try_for_each(|unit| self.unit(unit));
        }
        let size = self.length_size;
        if size == 0 {
            // No record stated the size. FFmpeg refuses the packet.
            return Ok(());
        }
        units(data, |rest| split_length(rest, size)).try_for_each(|unit| self.unit(unit))
    }

    /// The frame and tick declarations of the packet just read, before the
    /// decoder checks field order, repeated fields and the displayed raster.
    pub(crate) fn presentation(&self) -> Option<Presentation> {
        match self.picture {
            PacketPicture::Frame { presentation, .. } => Some(presentation),
            PacketPicture::Empty | PacketPicture::Unread => None,
        }
    }

    /// Follows FFmpeg's H.264 decoder, which reads a packet with start codes although the
    /// configuration record promises lengths of four bytes, and back, by these two tests
    /// (`decode_nal_units` in `libavcodec/h264dec.c`). Files that mix the two exist. Read by
    /// the wrong rule, the bytes of such a packet could look like a slice with any number.
    fn follow_framing(&mut self, data: &[u8]) {
        self.lengths = reads_lengths(data, self.length_size, self.lengths);
    }

    /// Reads one unit of a packet: a parameter set, an SEI unit or a slice.
    fn unit(&mut self, unit: &[u8]) -> Result<(), Gap> {
        self.parameter_set(unit, Origin::Stream);
        if let Some((&header, payload)) = unit.split_first() {
            let kind = header & TYPE_BITS;
            // Accept ordinary and IDR slices and the non-picture units from
            // SEI through filler data. A partition or extension can carry
            // another picture whose header we do not follow.
            if header & FORBIDDEN_BIT != 0
                || !matches!(
                    kind,
                    unit_type::SLICE | unit_type::IDR_SLICE..=unit_type::FILLER_DATA
                )
            {
                self.picture = PacketPicture::Unread;
            }
            match kind {
                unit_type::SEI => self.transfers.unit(&without_emulation_prevention(payload)),
                unit_type::SLICE | unit_type::SLICE_DATA_PARTITION_A | unit_type::IDR_SLICE
                    if starts_picture(payload) =>
                {
                    // Once per picture, or the second slice of an IDR picture counts as a picture
                    // without the message; an IDR picture starts a coded video sequence. Why:
                    // `docs/adr/0201-every-coded-video-sequence-carries-the-alternative-transfer-message-and-an-unspecified-one-counts.md`.
                    self.transfers.picture(kind == unit_type::IDR_SLICE);
                }
                _ => {}
            }
        } else {
            self.picture = PacketPicture::Unread;
        }
        self.slice(unit)
    }

    /// Takes a unit that is a parameter set. Any other unit changes nothing.
    ///
    /// A set this reader cannot read as FFmpeg reads it is forgotten, with any older set of
    /// the same number. FFmpeg may hold another set than the reader then, and a slice read
    /// with the wrong set could show a gap where none is.
    ///
    /// Receiving a set does not change the preceding frame number: it can be unused. The
    /// slice reader restarts the count when the active number properties change. Why:
    /// `docs/adr/0265-h264-counts-follow-the-active-sequence.md`.
    ///
    /// The colour description of a set counts when the set is read, but for a set of the first
    /// configuration that FFmpeg made up: see [`MADE_UP_SETS`].
    fn parameter_set(&mut self, unit: &[u8], origin: Origin) {
        let Some((&header, payload)) = unit.split_first() else {
            return;
        };
        if self
            .held_back
            .as_ref()
            .is_some_and(|held| !held.is_empty() || origin == Origin::FirstConfiguration)
            && (header & FORBIDDEN_BIT != 0 || split_at_start_codes(unit).is_some())
        {
            // FFmpeg reads this unit otherwise than this reader, which takes it whole and by
            // its type. FFmpeg skips a unit with the forbidden bit, and behind a length it ends
            // a unit at the bytes 0, 0, 1 and reads what follows as a unit of its own. Either
            // way FFmpeg may hold other sets than the reader from here on.
            self.count_made_up_sets();
        }
        match header & TYPE_BITS {
            unit_type::SEQUENCE_PARAMETER_SET => {
                let payload = without_emulation_prevention(payload);
                let Some((id, sequence, Usability { colours, rate })) = sequence(&payload) else {
                    self.colours.take(Description::Unread);
                    self.rates.take(false);
                    return;
                };
                self.rates.take(rate);
                let full_range = match colours {
                    Description::SignalType {
                        full_range: true, ..
                    } => Some(if self.first_set.is_none() && made_up(unit).is_some() {
                        FullRange::OfAvcIntra
                    } else {
                        FullRange::OfAnyH264
                    }),
                    _ => None,
                };
                let sequence = sequence.map(|sequence| Sequence {
                    colours,
                    full_range,
                    ..sequence
                });
                let sequence = match (sequence, &mut self.held_back) {
                    (Some(sequence), Some(held_back))
                        if origin == Origin::FirstConfiguration && made_up(unit).is_some() =>
                    {
                        held_back.push(colours);
                        Some(Sequence {
                            made_up: true,
                            ..sequence
                        })
                    }
                    (sequence, _) => {
                        self.colours.take(colours);
                        sequence
                    }
                };
                replace(&mut self.sequences, id, sequence);
            }
            unit_type::PICTURE_PARAMETER_SET => {
                let payload = without_emulation_prevention(payload);
                let mut bits = Bits::new(&payload);
                let id = bits.unsigned().filter(|&id| id <= MAX_PICTURE_SET_NUMBER);
                let Some(id) = id else {
                    return;
                };
                let set = bits.small().and_then(|sequence_id| {
                    Some(PictureSet {
                        sequence_id,
                        sequence: *self.sequences.get(&sequence_id)?,
                        slices: SliceFields::read(&mut bits),
                    })
                });
                replace(&mut self.pictures, id, set);
            }
            _ => {}
        }
    }

    /// Counts what every made-up set of the first configuration states, whether or not the
    /// stream has replaced the set, and holds no made-up set back from here on.
    fn count_made_up_sets(&mut self) {
        for colours in self.held_back.take().unwrap_or_default() {
            self.colours.take_and_require_alike(colours);
        }
    }

    /// Checks the frame number of a unit that is a slice. Any other unit passes.
    fn slice(&mut self, unit: &[u8]) -> Result<(), Gap> {
        /// The two bits above the type are zero for a picture that no other picture depends
        /// on.
        const REFERENCE_BITS: u8 = 0b110_0000;
        /// The frame number of a slice lies within its first bytes: three numbers of at most
        /// eight bytes each and at most sixteen bits, and room for the bytes that keep start
        /// codes out.
        const SLICE_HEADER_BYTES: usize = 40;

        let Some((&header, payload)) = unit.split_first() else {
            return Ok(());
        };
        let kind = header & TYPE_BITS;
        let is_idr = kind == unit_type::IDR_SLICE;
        if !is_idr && kind != unit_type::SLICE && kind != unit_type::SLICE_DATA_PARTITION_A {
            return Ok(());
        }
        let head = &payload[..payload.len().min(SLICE_HEADER_BYTES)];
        let mut head_buf = [0_u8; SLICE_HEADER_BYTES];
        let head = without_emulation_prevention_into(head, &mut head_buf);
        let reference = is_idr || header & REFERENCE_BITS != 0;
        let read = self.frame_number(head, is_idr);
        self.first_set
            .get_or_insert(FirstSet::of(read.map(|(_, sequence)| sequence)));
        #[cfg(test)]
        if kind != unit_type::SLICE_DATA_PARTITION_A {
            self.read.push(read.map(|(number, _)| number));
        }
        self.window = read.map(|(_, sequence)| Window {
            frames: sequence.reference_frames,
            frame_number_bits: sequence.frame_number_bits,
        });
        let Some((number, sequence)) = read else {
            self.picture = PacketPicture::Unread;
            // The count starts again at the next picture others depend on.
            self.previous = None;
            self.restarted = false;
            self.last_number = None;
            self.stated_number = None;
            if starts_picture(head) {
                self.first_field = None;
                self.display_order.take_unknown();
                self.follow_leading(is_idr, None);
            }
            return Ok(());
        };
        if sequence.made_up {
            // FFmpeg decodes this slice with a set it made up, whose colours the frame gets.
            self.colours.take_and_require_alike(sequence.colours);
        }
        let stated = (number, sequence.frame_number_bits, sequence.gaps_allowed);
        // FFmpeg leaves such a slice out before it looks for the start of a picture
        // (`ff_h264_queue_decode_slice` in `libavcodec/h264_slice.c`). It states the number of the
        // picture it repeats, so with another number that picture is missing. Numbers of another
        // sequence are not compared, see
        // `docs/adr/0265-h264-counts-follow-the-active-sequence.md`.
        if is_redundant(head, &self.pictures, is_idr) == Some(true) {
            let before = self
                .stated_number
                .filter(|&(_, bits, gaps)| (bits, gaps) == (stated.1, stated.2));
            let (previous, ..) = *self.stated_number.insert(before.unwrap_or(stated));
            let missing = previous != number && !sequence.gaps_allowed;
            return if missing {
                Err(Gap::Repeated {
                    previous,
                    found: number,
                })
            } else {
                Ok(())
            };
        }
        let starts = starts_picture(head);
        if starts {
            // FFmpeg decodes no data partition and says so, so where one is shown does not matter.
            let restart = if kind == unit_type::SLICE && reference {
                self.restart(payload)
            } else {
                Restart::No
            };
            self.take_place(head, sequence, is_idr, reference, restart);
            self.follow_number(number, sequence, is_idr, restart);
            self.stated_number = Some(stated);
            if self.restarted
                && let Some((previous, ..)) = &mut self.previous
            {
                *previous = 0;
            }
            // A header that cannot be read so far gives the stream no verdict, see [`Misplaced`].
            self.restarted = matches!(
                restart,
                Restart::At(_) | Restart::Unfollowed | Restart::InOrder
            );
        }
        if self.previous.is_some_and(|(_, bits, gaps)| {
            bits != sequence.frame_number_bits || gaps != sequence.gaps_allowed
        }) {
            self.previous = None;
        }
        let gap = self.gap(number, sequence).filter(|_| !is_idr);
        // The other slices of a picture state its number again, also where the picture starts the count
        // again.
        if reference && starts {
            self.previous = Some(stated);
        }
        gap.map_or(Ok(()), Err)
    }

    /// How many pictures are missing from a hole in display order near the end of the stream
    /// read so far, or `None` when there is none or the order cannot tell. Why:
    /// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
    pub(crate) fn missing_at_the_end(&self) -> Option<u64> {
        self.display_order.missing_at_the_end()
    }

    /// The first field picture read so far whose frame has no other field, and at the end of the
    /// stream also the last picture, when it is the first field of a frame. FFmpeg leaves the frame
    /// of such a field out without a message. Why:
    /// `docs/adr/0560-an-h264-field-picture-without-the-other-field-of-its-frame-is-refused.md`.
    pub(crate) fn lone_field(&self, at_the_end: bool) -> Option<LoneField> {
        self.lone_field
            .or_else(|| self.first_field.filter(|_| at_the_end).map(LoneField))
    }

    /// Why FFmpeg can drop or misplace a picture read so far, if it can. Why:
    /// `docs/adr/0610-an-h264-stream-of-which-ffmpeg-drops-a-picture-gets-no-verdict.md`.
    pub(crate) fn misplaced(&self) -> Option<Misplaced> {
        self.misplaced
    }

    /// Takes where the picture that a slice starts is shown, from its picture order count as
    /// 8.2.1.1 of H.264 derives it for a set of `pic_order_cnt_type` 0. An IDR picture starts
    /// the count again, and only a picture others depend on is the one the next count is held
    /// against. A picture of a field, or of a set whose count seizurecheck does not follow, leaves
    /// the order unknown for the display order. For the pictures shown before the first, the first
    /// field of a frame stands for the frame.
    ///
    /// A picture that marks every earlier picture as unused starts the count again too, which
    /// `restart` says. FFmpeg still orders such a picture itself by the count its header states,
    /// so it can drop or misplace one that states a lower count than a picture before it. The earlier
    /// field of the picture counts.
    fn take_place(
        &mut self,
        head: &[u8],
        sequence: Sequence,
        is_idr: bool,
        reference: bool,
        restart: Restart,
    ) {
        if is_idr || matches!(restart, Restart::At(_)) {
            self.display_order.start_sequence(None);
            self.decoded = 0;
        }
        let read = shown_at(head, sequence, is_idr, restart != Restart::No);
        let shown = read.and_then(|(_, shown)| shown);
        let count_before = self.order_count;
        let mut stated = None;
        let place = shown.map(|shown| match shown {
            ShownAt::OrderCount { low, .. } if is_idr => self.order_count.start_at(low),
            ShownAt::OrderCount { low, bits } => {
                let place = self.order_count.value(low, bits, reference);
                stated = Some(place);
                match restart {
                    Restart::At(count) => self.order_count.start_at(count),
                    Restart::No | Restart::Unfollowed | Restart::InOrder | Restart::Unread => place,
                }
            }
            ShownAt::DecodingOrder => self.decoded,
        });
        self.decoded += 1;
        let field = read.and_then(|(field, _)| field);
        match place {
            Some(place) if field.is_none() => self.display_order.take(place),
            _ => self.display_order.take_unknown(),
        }
        let completes_a_frame = field
            .zip(self.first_field)
            .is_some_and(|(second, first)| second.completes(first));
        if read.is_some() && !completes_a_frame && self.lone_field.is_none() {
            self.lone_field = self.first_field.map(LoneField);
        }
        self.first_field = field.filter(|_| !completes_a_frame);
        let restarts = matches!(restart, Restart::At(_));
        match restart {
            Restart::Unfollowed => self.misplaced = Some(Misplaced::Restart),
            // FFmpeg places the frame by the counts both fields state, which this reader does not
            // compare with the pictures around it.
            Restart::At(_) if completes_a_frame => self.misplaced = Some(Misplaced::Restart),
            Restart::Unread => self.misplaced = Some(Misplaced::Unread),
            Restart::No | Restart::At(_) | Restart::InOrder => {}
        }
        if let (Restart::At(top), Some(stated), Some(highest)) = (restart, stated, self.highest)
            && stated - i64::from(top) < highest
        {
            self.misplaced = Some(Misplaced::Restart);
        }
        self.highest = if is_idr || restarts {
            place
        } else {
            self.highest.max(place)
        };
        // The pictures after a frame are shown after it. After the first field of the first frame, the
        // second one counts on from it, and FFmpeg compares the pictures after both.
        let ends = restarts && (self.leading != Leading::Unstarted || field.is_none());
        // FFmpeg places a picture that starts the count again by the count it states too.
        self.follow_after_restart(is_idr, reference, shown.zip(stated.or(place)));
        if let Some(ShownAt::OrderCount { low, bits }) = shown.filter(|_| ends) {
            let mut count = count_before;
            count.value(low, bits, reference);
            self.after_restart = Some(CountedOn { count, ahead: None });
        }
        if !completes_a_frame {
            self.follow_leading(is_idr || ends, place);
        }
    }

    /// Compares where a picture after one that started the order count again is shown with where
    /// FFmpeg shows it. FFmpeg can drop or misplace pictures where the two orders differ.
    fn follow_after_restart(
        &mut self,
        is_idr: bool,
        reference: bool,
        shown: Option<(ShownAt, i64)>,
    ) {
        let Some(mut after) = self.after_restart.take() else {
            return;
        };
        if is_idr {
            return;
        }
        let Some((ShownAt::OrderCount { low, bits }, place)) = shown else {
            return;
        };
        let ahead = after.count.value(low, bits, reference) - place;
        if after.ahead.is_some_and(|before| before != ahead) {
            self.misplaced = Some(Misplaced::Restart);
        } else if !reference {
            after.ahead = Some(ahead);
            self.after_restart = Some(after);
        }
    }

    /// Compares the frame number of a picture with that of the picture before it, where the numbers
    /// decide where the pictures are shown (`pic_order_cnt_type` 1 and 2, 8.2.1.2 and 8.2.1.3 of
    /// H.264). A lower number than the one before says that the numbers started again from 0. Where
    /// the stream skips numbers, FFmpeg first counts on up to the number before the picture's own
    /// (`h264_field_start` in `libavcodec/h264_slice.c`), and it misses the start where that count
    /// passes 0. It then shows the picture before pictures it still holds back.
    fn follow_number(&mut self, number: u32, sequence: Sequence, is_idr: bool, restart: Restart) {
        let skips_zero = number != 0 && self.last_number.is_some_and(|last| number < last);
        if skips_zero && !is_idr && !matches!(sequence.order, OrderCount::LowBits(_)) {
            self.misplaced = Some(Misplaced::SkippedZero);
        }
        self.last_number = match restart {
            Restart::No => Some(number),
            // Such a picture has the number 0 for those after it (7.4.3).
            Restart::At(_) | Restart::Unfollowed | Restart::InOrder => Some(0),
            Restart::Unread => None,
        };
    }

    /// Whether the picture that a slice of a reference picture other than an IDR picture starts
    /// marks every earlier picture as unused.
    fn restart(&self, payload: &[u8]) -> Restart {
        /// More than the longest header up to its operations takes: the weights of 32 pictures in
        /// each of two lists, of six numbers each.
        const LONGEST_HEADER_BYTES: usize = 2048;

        let head =
            without_emulation_prevention(&payload[..payload.len().min(LONGEST_HEADER_BYTES)]);
        restart(&head, &self.pictures).unwrap_or(Restart::Unread)
    }

    /// Counts the pictures after a first picture that is no IDR picture that are shown before it,
    /// from where each is shown, `None` where this reader cannot tell. `ends` says that every
    /// picture from this one on is shown after the ones before it.
    fn follow_leading(&mut self, ends: bool, place: Option<i64>) {
        self.leading = match (self.leading, place) {
            (done @ (Leading::Counted(_) | Leading::Uncounted), _) => done,
            (Leading::Unstarted, _) if ends => Leading::Counted(0),
            (Leading::Counting { count, .. }, _) if ends => Leading::Counted(count),
            (Leading::Unstarted, Some(start)) => Leading::Counting {
                start,
                count: 0,
                later: 0,
            },
            (Leading::Unstarted | Leading::Counting { .. }, None) => Leading::Uncounted,
            (
                Leading::Counting {
                    start,
                    count,
                    later,
                },
                Some(place),
            ) => match (place < start, later) {
                (true, 0) => Leading::Counting {
                    start,
                    count: count + 1,
                    later,
                },
                (true, _) => Leading::Uncounted,
                // FFmpeg holds back at most this many pictures to put them in order.
                (false, later) if later >= MOST_PICTURES_BUFFERED => Leading::Counted(count),
                (false, later) => Leading::Counting {
                    start,
                    count,
                    later: later + 1,
                },
            },
        };
    }

    /// What the sequence parameter set of the slice read last says about reference pictures,
    /// `None` when this reader could not read that slice.
    pub(crate) fn window(&self) -> Option<Window> {
        self.window
    }

    /// The pictures after the first picture of the stream that are shown before it, which FFmpeg
    /// leaves out when the first picture is no IDR picture. `None` when there are
    /// none.
    pub(crate) fn leading_left_out(&self) -> Option<LeadingPictures> {
        match self.leading {
            Leading::Counting { count, .. } | Leading::Counted(count) if count > 0 => {
                Some(LeadingPictures::Counted(count))
            }
            Leading::Uncounted => Some(LeadingPictures::Uncounted),
            _ => None,
        }
    }

    /// Read the frame number and note which picture this slice belongs to.
    fn frame_number(&mut self, head: &[u8], is_idr: bool) -> Option<(u32, Sequence)> {
        let mut bits = Bits::new(head);
        let first_macroblock = bits.unsigned()?;
        let slice_type = bits.small()?;
        let picture_set = bits.unsigned()?;
        let &PictureSet {
            sequence_id,
            sequence,
            ..
        } = self.pictures.get(&picture_set)?;
        // Keep reading frame numbers with FFmpeg's bound set. A decoder that resolves the
        // same number at the slice can show different pixels, see ADR 0460, or the same pixels in
        // other colours, see ADR 0614.
        if let Some(&current) = self.sequences.get(&sequence_id) {
            if let (Some(bound), Some(current)) = (sequence.visible, current.visible)
                && current != bound
            {
                self.conflicting_crop = true;
            }
            if current.colours != sequence.colours {
                for set in [sequence, current] {
                    self.colours.take_and_require_alike(set.colours);
                }
            }
        }
        let number = bits.take(sequence.frame_number_bits)?;
        // Only interlace-capable sets carry presentation evidence. Their
        // next bit is field_pic_flag. Two fields can share a frame number.
        self.picture = match sequence.presentation {
            Some(presentation) if slice_type <= 9 && bits.take(1) == Some(0) => {
                let frame = PacketPicture::Frame {
                    picture_set,
                    number,
                    idr: is_idr,
                    presentation,
                };
                if (first_macroblock == 0 && self.picture == PacketPicture::Empty)
                    || (first_macroblock != 0 && self.picture == frame)
                {
                    frame
                } else {
                    PacketPicture::Unread
                }
            }
            _ => PacketPicture::Unread,
        };
        Some((number, sequence))
    }

    /// Whether `number` skips a frame after the last frame that others depend on.
    ///
    /// A picture carries the number of that frame when it belongs to the same frame, and the
    /// next number otherwise. After a frame that marks every earlier frame as unused, the pictures
    /// count on from 0 (7.4.3 of H.264).
    fn gap(&self, number: u32, sequence: Sequence) -> Option<Gap> {
        let (previous, ..) = self.previous?;
        let after = (previous + 1) % (1 << sequence.frame_number_bits);
        let follows = number == previous || number == after;
        (!follows && !sequence.gaps_allowed).then_some(Gap::Skipped {
            previous,
            found: number,
        })
    }
}

/// Puts a parameter set in the place of the one with its number, or forgets it when unreadable.
fn replace<Set>(sets: &mut BTreeMap<u32, Set>, id: u32, set: Option<Set>) {
    match set {
        Some(set) => sets.insert(id, set),
        None => sets.remove(&id),
    };
}

/// Whether FFmpeg's H.264 decoder reads the units of a packet behind lengths, given the size of
/// the lengths a configuration record states and whether it read the packet before so. With
/// lengths of four bytes it switches to start codes and back by two tests of the packet's first
/// bytes; see [`FrameNumbers::follow_framing`].
pub(crate) fn reads_lengths(data: &[u8], length_size: usize, lengths: bool) -> bool {
    if length_size != 4 {
        return lengths;
    }
    let word = |at: usize| {
        data.get(at..at + 4)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u32::from_be_bytes)
    };
    let length = u32::try_from(data.len()).unwrap_or(u32::MAX);
    match (word(0), word(5)) {
        (Some(1), Some(after)) if after > length => false,
        (Some(first), _) if first > 1 && first <= length => true,
        _ => lengths,
    }
}

/// The units of a decoder configuration, and the size of the length before each unit of a
/// packet, 0 when the units follow start codes. The configuration is a configuration record of
/// MP4 when it starts with a 1 and a piece of a stream with start codes otherwise, as
/// [`FrameNumbers::new`] reads it. A record cut short gives the units before the cut.
pub(crate) fn configuration_units(configuration: &[u8]) -> (Vec<&[u8]>, usize) {
    /// FFmpeg refuses a shorter record.
    const SHORTEST_RECORD: usize = 7;
    let [1, _, _, _, sizes, sets @ ..] = configuration else {
        return (units(configuration, split_at_start_codes).collect(), 0);
    };
    let mut found = Vec::new();
    let mut rest = sets;
    for (count_bits, _) in COUNTED_SETS {
        let Some((&count, after)) = rest.split_first() else {
            break;
        };
        rest = after;
        for _ in 0..count & count_bits {
            let Some((unit, after)) = split_length(rest, 2) else {
                return (found, 0);
            };
            found.push(unit);
            rest = after;
        }
    }
    let length_size = if configuration.len() >= SHORTEST_RECORD {
        usize::from(sizes & 0b11) + 1
    } else {
        0
    };
    (found, length_size)
}

/// The units of a packet, which `split` finds one after the other.
pub(crate) fn units<'data>(
    data: &'data [u8],
    split: impl Fn(&'data [u8]) -> Option<(&'data [u8], &'data [u8])>,
) -> impl Iterator<Item = &'data [u8]> {
    let mut rest = data;
    iter::from_fn(move || {
        let (unit, after) = split(rest)?;
        rest = after;
        Some(unit)
    })
}

/// Splits the first unit off a packet whose units each follow a length of `size` bytes.
pub(crate) fn split_length(data: &[u8], size: usize) -> Option<(&[u8], &[u8])> {
    let (length, rest) = data.split_at_checked(size)?;
    let length = length
        .iter()
        .fold(0_usize, |length, &byte| (length << 8) | usize::from(byte));
    rest.split_at_checked(length)
}

/// Splits the first unit off a packet whose units each follow the bytes 0, 0, 1. The unit ends
/// before the next such bytes or at the end of the packet.
pub(crate) fn split_at_start_codes(data: &[u8]) -> Option<(&[u8], &[u8])> {
    const START_CODE: [u8; 3] = [0, 0, 1];
    let start = |data: &[u8]| {
        data.windows(START_CODE.len())
            .position(|window| window == START_CODE)
    };
    let unit = &data[start(data)? + START_CODE.len()..];
    Some(unit.split_at(start(unit).unwrap_or(unit.len())))
}

/// Whether a packet is itself a configuration record of MP4 that holds at least one sequence
/// and one picture parameter set. FFmpeg takes such a packet of a stream with lengths as a new
/// configuration, by this test (`h264_decode_frame` and `is_avcc_extradata` in
/// `libavcodec/h264dec.c`).
///
/// FFmpeg also tests that the packet has at least 9 bytes. A packet that passes the test below
/// has at least 13: 5 before the counts, the two counts, and for each kind of set a length of
/// two bytes and a header byte. A sequence set of length 0 lends the header byte it is tested
/// by to what follows. The last one lends it to the picture set count, and as a sequence set's
/// header it counts at least 7 picture sets; an earlier one makes the next length at least
/// 0x0700 bytes.
pub(crate) fn is_configuration_record(data: &[u8]) -> bool {
    /// A unit's header byte without the two bits that say whether others depend on it.
    const WITHOUT_REFERENCE_BITS: u8 = 0b1001_1111;
    let [1, _, 0, _, sizes, counted @ ..] = data else {
        return false;
    };
    if sizes & 0b1111_1100 != 0b1111_1100 {
        return false;
    }
    let mut rest = counted;
    for (count_bits, kind) in COUNTED_SETS {
        let Some((&count, after)) = rest.split_first() else {
            return false;
        };
        if count & count_bits == 0 {
            return false;
        }
        rest = after;
        for _ in 0..count & count_bits {
            // FFmpeg looks at the byte after the length also when the length is 0.
            let header = rest.get(2).copied();
            let Some((_, after)) = split_length(rest, 2) else {
                return false;
            };
            if header.map(|header| header & WITHOUT_REFERENCE_BITS) != Some(kind) {
                return false;
            }
            rest = after;
        }
    }
    true
}

/// Whether a slice is the first of its picture: its first macroblock, `first_mb_in_slice` (7.3.3
/// of ITU-T H.264), is 0. A picture's slices come in any order only in the profiles that allow
/// it, and one of them still starts at 0.
fn starts_picture(payload: &[u8]) -> bool {
    Bits::new(payload).unsigned() == Some(0)
}

/// A unit's payload without the bytes that keep it from containing a start code: a 3 after
/// two zeros is such a byte.
pub(crate) fn without_emulation_prevention(payload: &[u8]) -> Vec<u8> {
    let mut zeros = 0;
    let mut plain = Vec::with_capacity(payload.len());
    for &byte in payload {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        plain.push(byte);
    }
    plain
}

fn without_emulation_prevention_into<'a>(payload: &[u8], out: &'a mut [u8]) -> &'a [u8] {
    let mut zeros = 0;
    let mut len = 0;
    for &byte in payload {
        if zeros >= 2 && byte == 3 {
            zeros = 0;
            continue;
        }
        zeros = if byte == 0 { zeros + 1 } else { 0 };
        out[len] = byte;
        len += 1;
    }
    &out[..len]
}

/// The profiles for which FFmpeg reads the chroma format, the bit depths and the scaling
/// lists of a sequence parameter set. The list is FFmpeg's, because FFmpeg decodes the stream.
const PROFILES_WITH_CHROMA_FORMAT: [u32; 11] = [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 144];

/// What a sequence parameter set says about showing its frames: how it describes the colours and
/// whether it states a frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Usability {
    colours: Description,
    rate: bool,
}

/// Reads a sequence parameter set: its number, what a slice header needs from it when the rest
/// of the set can be read, and what it says about showing its frames. A set that cannot be read
/// as far as the colours has them `Description::Unread`, and one that cannot be read as far as
/// its rate states none. `None` when not even the number can be read.
fn sequence(payload: &[u8]) -> Option<(u32, Option<Sequence>, Usability)> {
    let mut bits = Bits::new(payload);
    let profile = bits.take(8)?;
    let _constraints_and_level = bits.take(16)?;
    let id = bits.small()?;
    let mut fields = sequence_fields(profile, &mut bits);
    let usability = fields
        .as_mut()
        .and_then(|(sequence, chroma)| usability(&mut bits, sequence, *chroma))
        .unwrap_or(Usability {
            colours: Description::Unread,
            rate: false,
        });
    Some((id, fields.map(|(sequence, _)| sequence), usability))
}

/// The ticks in the video usability information, from the fields after the
/// colour description: `chroma_loc_info_present_flag` and its two fields, then
/// `timing_info_present_flag`, `num_units_in_tick` and `time_scale`, as
/// `decode_vui_parameters` in FFmpeg's `libavcodec/h264_ps.c` reads them. `None` when the set is
/// cut short.
fn stated_ticks(bits: &mut Bits) -> Option<Ticks> {
    if bits.take(1)? == 1 {
        let _top_field_chroma_location = bits.unsigned()?;
        let _bottom_field_chroma_location = bits.unsigned()?;
    }
    match TimingInformation::read(bits)? {
        TimingInformation::Present(ticks) => Some(ticks),
        TimingInformation::Absent => None,
    }
}

/// Half-open bounds in luma samples. Crops of equal size may select different columns or rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VisiblePicture {
    left: u32,
    top: u32,
    right: u32,
    bottom: u32,
}

impl VisiblePicture {
    /// H.264 7.4.2.1.1 expresses horizontal and vertical offsets in chroma-dependent units.
    /// A map unit covers twice as many rows when the sequence permits fields.
    fn from_crop(
        width_minus_one: u32,
        height_minus_one: u32,
        chroma: u32,
        frames_only: bool,
        [left, right, top, bottom]: [u32; 4],
    ) -> Option<Self> {
        let rows = if frames_only { 1 } else { 2 };
        let (across, down) = match chroma {
            0 | 3 => (1, rows),
            1 => (2, 2 * rows),
            2 => (2, rows),
            _ => return None,
        };
        let width = width_minus_one.checked_add(1)?.checked_mul(16)?;
        let height = height_minus_one.checked_add(1)?.checked_mul(16 * rows)?;
        let left = left.checked_mul(across)?;
        let top = top.checked_mul(down)?;
        let right = width.checked_sub(right.checked_mul(across)?)?;
        let bottom = height.checked_sub(bottom.checked_mul(down)?)?;
        (left < right && top < bottom).then_some(Self {
            left,
            top,
            right,
            bottom,
        })
    }

    /// The field model requires the stored origin so it knows which row comes first.
    fn field_raster(self) -> Option<(u32, u32)> {
        (self.left == 0 && self.top == 0).then_some((self.right, self.bottom))
    }
}

/// What a sequence parameter set says about showing its frames, from the fields after
/// `gaps_in_frame_num_value_allowed_flag`, as `ff_h264_decode_seq_parameter_set` in FFmpeg's
/// `libavcodec/h264_ps.c` reads them. A set without video usability information describes no
/// colours and states no rate. `None` when the set is cut short before the end of its colour
/// description.
fn usability(bits: &mut Bits, sequence: &mut Sequence, chroma: u32) -> Option<Usability> {
    let width_minus_one = bits.unsigned()?;
    let height_minus_one = bits.unsigned()?;
    let frames_only = bits.take(1)? == 1;
    sequence.frames_only = Some(frames_only);
    if !frames_only {
        let _adaptive_frame_field = bits.take(1)?;
    }
    let _direct_8x8_inference = bits.take(1)?;
    let mut crop = [0; 4];
    if bits.take(1)? == 1 {
        for offset in &mut crop {
            *offset = bits.unsigned()?;
        }
    }
    sequence.visible =
        VisiblePicture::from_crop(width_minus_one, height_minus_one, chroma, frames_only, crop);
    if bits.take(1)? == 0 {
        return Some(Usability {
            colours: Description::None,
            rate: false,
        });
    }
    let colours = colour_descriptions::signal_type(bits)?;
    let ticks = stated_ticks(bits);
    // A zero fixed_frame_rate_flag leaves the cadence to the PES times.
    // Require the flag itself before the stop bit for the field model.
    if !frames_only
        && bits.left_before_stop_bit() > 0
        && let Some(period) = ticks.and_then(Ticks::h264_frame_period)
        && let Some(raster) = sequence.visible.and_then(VisiblePicture::field_raster)
    {
        sequence.presentation = Some(Presentation { raster, period });
    }
    Some(Usability {
        colours,
        rate: ticks.is_some_and(Ticks::state_an_h264_rate),
    })
}

/// The slice header fields and chroma format, from the fields after the set's
/// number: `seq_parameter_set_data` in H.264 up to `gaps_in_frame_num_value_allowed_flag`,
/// read as `ff_h264_decode_seq_parameter_set` in FFmpeg's `libavcodec/h264_ps.c` reads them.
///
/// `None` when the set is cut short, or when FFmpeg refuses it at one of these fields. FFmpeg
/// reports most such sets as an error, which ends the decoding. For a chroma format it does
/// not know and for luma and chroma of different bit depths it only warns and keeps the set
/// it had.
fn sequence_fields(profile: u32, bits: &mut Bits) -> Option<(Sequence, u32)> {
    /// The chroma format without subsampling, 4:4:4, which is the highest there is.
    const CHROMA_444: u32 = 3;
    /// The highest bit depth FFmpeg decodes, counted from 8 bits.
    const MAX_DEPTH_ABOVE_8: u32 = 6;
    /// The widest frame number and the widest picture order count, counted from 4 bits.
    const MAX_BITS_ABOVE_4: u32 = 12;
    /// The longest cycle of picture order counts.
    const MAX_ORDER_COUNT_CYCLE: u32 = 255;

    let chroma = if PROFILES_WITH_CHROMA_FORMAT.contains(&profile) {
        let chroma_format = bits.small().filter(|&format| format <= CHROMA_444)?;
        // FFmpeg decodes no stream that stores its colour planes apart.
        if chroma_format == CHROMA_444 && bits.take(1)? == 1 {
            return None;
        }
        let luma_depth = bits.small().filter(|&depth| depth <= MAX_DEPTH_ABOVE_8)?;
        let _chroma_depth = bits.small().filter(|&depth| depth == luma_depth)?;
        let _transform_bypass = bits.take(1)?;
        if bits.take(1)? == 1 {
            let lists = if chroma_format == CHROMA_444 { 12 } else { 8 };
            for list in 0..lists {
                if bits.take(1)? == 1 {
                    skip_scaling_list(bits, if list < 6 { 16 } else { 64 })?;
                }
            }
        }
        chroma_format
    } else {
        1 // The profiles without chroma_format_idc use 4:2:0.
    };
    let frame_number_bits = bits.small().filter(|&bits| bits <= MAX_BITS_ABOVE_4)? + 4;
    let order = match bits.small()? {
        0 => OrderCount::LowBits(bits.small().filter(|&bits| bits <= MAX_BITS_ABOVE_4)? + 4),
        1 => {
            let always_zero = bits.take(1)? == 1;
            // Two offsets and then one per frame of the cycle. They are signed numbers, and
            // only their length matters here.
            let _offset_for_non_reference = bits.unsigned()?;
            let _offset_top_to_bottom = bits.unsigned()?;
            let cycle = bits
                .unsigned()
                .filter(|&cycle| cycle <= MAX_ORDER_COUNT_CYCLE)?;
            for _ in 0..cycle {
                let _offset = bits.unsigned()?;
            }
            OrderCount::Cycle { always_zero }
        }
        2 => OrderCount::DecodingOrder,
        _ => return None,
    };
    let reference_frames = bits
        .small()
        .filter(|&frames| frames <= MOST_PICTURES_BUFFERED)?;
    let gaps_allowed = bits.take(1)? == 1;
    Some((
        Sequence {
            frame_number_bits,
            reference_frames,
            gaps_allowed,
            order,
            grey: chroma == 0,
            frames_only: None,
            visible: None,
            presentation: None,
            colours: Description::None,
            made_up: false,
            full_range: None,
        },
        chroma,
    ))
}

/// Where a slice header that starts a picture says the picture is shown.
#[derive(Clone, Copy)]
enum ShownAt {
    /// At the picture order count whose low `bits` bits are `low`.
    OrderCount { low: u32, bits: u32 },
    /// In decoding order.
    DecodingOrder,
}

/// One of the two field pictures of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Field {
    bottom: bool,
    /// The frame number of its frame.
    frame: u32,
    /// Whether it is an IDR picture.
    idr: bool,
    /// Whether it marks every earlier picture as unused.
    restarts: bool,
}

impl Field {
    /// Whether this field, which comes right after `first`, is the other field of its frame: of
    /// the other parity and with the same frame number (ITU-T H.264 clause 3, complementary field
    /// pairs). Where `first` marks every earlier picture as unused, its own number becomes 0 and this
    /// field has that one (7.4.3). FFmpeg compares the numbers in the same way
    /// (`h264_field_start` in `libavcodec/h264_slice.c`) and leaves out the frame of a field whose
    /// number is another. An IDR picture never follows a field that is none as the second field of its
    /// frame.
    fn completes(self, first: Self) -> bool {
        let number = if first.restarts { 0 } else { first.frame };
        self.bottom != first.bottom && self.frame == number && (first.idr || !self.idr)
    }
}

/// Which field of its frame the picture is that a slice header starts, `None` for a frame, and
/// where the header says the picture is shown, `None` for a set whose count seizurecheck does not
/// follow. `None` for both where the header or the set is cut short.
fn shown_at(
    head: &[u8],
    sequence: Sequence,
    is_idr: bool,
    restarts: bool,
) -> Option<(Option<Field>, Option<ShownAt>)> {
    let mut bits = Bits::new(head);
    let _first_macroblock = bits.unsigned()?;
    let _slice_type = bits.small()?;
    let _picture = bits.unsigned()?;
    let frame = bits.take(sequence.frame_number_bits)?;
    let field = if !sequence.frames_only? && bits.take(1)? == 1 {
        Some(Field {
            bottom: bits.take(1)? == 1,
            frame,
            idr: is_idr,
            restarts,
        })
    } else {
        None
    };
    if is_idr {
        let _idr_picture = bits.unsigned()?;
    }
    let shown = match sequence.order {
        OrderCount::LowBits(count) => Some(ShownAt::OrderCount {
            low: bits.take(count)?,
            bits: count,
        }),
        OrderCount::Cycle { .. } => None,
        OrderCount::DecodingOrder => Some(ShownAt::DecodingOrder),
    };
    Some((field, shown))
}

/// Passes over a scaling list of `size` entries, `scaling_list` in the words of H.264 and
/// `decode_scaling_list` in the same file of FFmpeg. `None` for a step outside -128 to 127,
/// which FFmpeg refuses there.
fn skip_scaling_list(bits: &mut Bits, size: u32) -> Option<()> {
    let mut last = 8;
    let mut next = 8;
    for _ in 0..size {
        if next != 0 {
            let step = bits.signed().filter(|step| (-128..=127).contains(step))?;
            next = (last + step).rem_euclid(256);
        }
        if next != 0 {
            last = next;
        }
    }
    Some(())
}

/// Reads the header of a slice that starts a reference picture other than an IDR picture up to its
/// memory management operations (7.3.3 of ITU-T H.264), and says whether one of them marks every
/// earlier picture as unused. `None` where the header cannot be read so far.
fn restart(head: &[u8], pictures: &BTreeMap<u32, PictureSet>) -> Option<Restart> {
    /// The most pictures a list holds.
    const MOST_REFERENCES: u32 = 32;

    let mut bits = Bits::new(head);
    let _first_macroblock = bits.unsigned()?;
    let slice_type = bits.small()? % 5;
    let (p, b) = (matches!(slice_type, 0 | 3), slice_type == 1);
    let &PictureSet {
        sequence, slices, ..
    } = pictures.get(&bits.unsigned()?)?;
    let slices = slices?;
    let _frame_number = bits.take(sequence.frame_number_bits)?;
    let field = !sequence.frames_only? && bits.take(1)? == 1;
    if field {
        let _bottom = bits.take(1)?;
    }
    let bottom_after_top = skip_order_count(&mut bits, sequence.order, slices, field)?;
    if slices.redundant_pictures {
        let _redundant_picture = bits.unsigned()?;
    }
    if b {
        let _direct_spatial = bits.take(1)?;
    }
    let lists = if b { 2 } else { usize::from(p) };
    let mut references = slices.references;
    if lists > 0 && bits.take(1)? == 1 {
        for references in &mut references[..lists] {
            *references = bits.unsigned()? + 1;
        }
    }
    for _ in 0..lists {
        if bits.take(1)? == 1 {
            skip_list_changes(&mut bits)?;
        }
    }
    let [weighted_p, weighted_b] = slices.weighted;
    if (p && weighted_p) || (b && weighted_b) {
        let _luma_scale = bits.unsigned()?;
        if !sequence.grey {
            let _chroma_scale = bits.unsigned()?;
        }
        for &references in &references[..lists] {
            if references > MOST_REFERENCES {
                return None;
            }
            for _ in 0..references {
                skip_weights(&mut bits, 2)?;
                if !sequence.grey {
                    skip_weights(&mut bits, 4)?;
                }
            }
        }
    }
    Some(match (marks_all_unused(&mut bits)?, sequence.order) {
        (false, _) => Restart::No,
        // The earlier of the two fields of the frame gets the count 0 (8.2.1).
        (true, OrderCount::LowBits(_)) => Restart::At(bottom_after_top.min(0).unsigned_abs()),
        (true, OrderCount::Cycle { .. }) => Restart::Unfollowed,
        (true, OrderCount::DecodingOrder) => Restart::InOrder,
    })
}

/// Whether a slice belongs to a redundant coded picture, which repeats a part of the picture before it
/// (`redundant_pic_cnt` above 0, 7.4.3 of ITU-T H.264). `None` where the header cannot be read so far.
fn is_redundant(head: &[u8], pictures: &BTreeMap<u32, PictureSet>, is_idr: bool) -> Option<bool> {
    let mut bits = Bits::new(head);
    let _first_macroblock = bits.unsigned()?;
    let _slice_type = bits.unsigned()?;
    let &PictureSet {
        sequence, slices, ..
    } = pictures.get(&bits.unsigned()?)?;
    let slices = slices?;
    if !slices.redundant_pictures {
        return Some(false);
    }
    let _frame_number = bits.take(sequence.frame_number_bits)?;
    let field = !sequence.frames_only? && bits.take(1)? == 1;
    if field {
        let _bottom = bits.take(1)?;
    }
    if is_idr {
        let _idr_picture = bits.unsigned()?;
    }
    skip_order_count(&mut bits, sequence.order, slices, field)?;
    Some(bits.unsigned()? > 0)
}

/// Passes over what a slice header states about the order count of its picture, and gives how far the
/// bottom field of a frame is after the top field, 0 where the header does not say.
fn skip_order_count(
    bits: &mut Bits,
    order: OrderCount,
    slices: SliceFields,
    field: bool,
) -> Option<i32> {
    match order {
        OrderCount::LowBits(count_bits) => {
            let _order_count = bits.take(count_bits)?;
        }
        OrderCount::Cycle { always_zero: false } => {
            let _offset = bits.signed()?;
        }
        OrderCount::Cycle { always_zero: true } | OrderCount::DecodingOrder => return Some(0),
    }
    if slices.bottom_order_count && !field {
        bits.signed()
    } else {
        Some(0)
    }
}

/// Passes over the changes to the order of one list of references (7.3.3.1).
fn skip_list_changes(bits: &mut Bits) -> Option<()> {
    loop {
        match bits.unsigned()? {
            0..=2 => {
                let _picture = bits.unsigned()?;
            }
            3 => return Some(()),
            _ => return None,
        }
    }
}

/// Passes over a flag and the weights that follow where it is set (7.3.3.2).
fn skip_weights(bits: &mut Bits, count: usize) -> Option<()> {
    if bits.take(1)? == 1 {
        for _ in 0..count {
            let _weight = bits.signed()?;
        }
    }
    Some(())
}

/// Whether the memory management operations of a picture hold the one that marks every earlier
/// picture as unused, number 5 (7.3.3.3).
fn marks_all_unused(bits: &mut Bits) -> Option<bool> {
    let mut found = false;
    if bits.take(1)? == 0 {
        return Some(found);
    }
    loop {
        let numbers = match bits.unsigned()? {
            0 => return Some(found),
            1 | 2 | 4 | 6 => 1,
            3 => 2,
            5 => {
                found = true;
                0
            }
            _ => return None,
        };
        for _ in 0..numbers {
            let _picture = bits.unsigned()?;
        }
    }
}

/// Reads bits from the front of some bytes, the highest bit of each byte first.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bits<'data> {
    data: &'data [u8],
    /// How many bits were read.
    position: usize,
}

impl<'data> Bits<'data> {
    pub(crate) fn new(data: &'data [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// How many bits are left before the stop bit, the last one bit of the data, as FFmpeg counts
    /// the bits of a unit (`get_bit_length` in `libavcodec/h2645_parse.h`).
    pub(crate) fn left_before_stop_bit(&self) -> usize {
        let stop_bit = self
            .data
            .iter()
            .rposition(|&byte| byte != 0)
            .map_or(0, |index| {
                index * 8 + 7 - usize::try_from(self.data[index].trailing_zeros()).unwrap_or(0)
            });
        stop_bit.saturating_sub(self.position)
    }

    /// The next `count` bits as a number, without passing over them.
    pub(crate) fn peek(&self, count: u32) -> Option<u32> {
        let mut ahead = *self;
        ahead.take(count)
    }

    /// Passes over the next `count` bits.
    pub(crate) fn skip(&mut self, count: u32) -> Option<()> {
        let end = self.position.checked_add(usize::try_from(count).ok()?)?;
        (end <= self.data.len() * 8).then(|| self.position = end)
    }

    /// The next `count` bits as a number, at most 32 of them.
    pub(crate) fn take(&mut self, count: u32) -> Option<u32> {
        let mut value = 0_u32;
        for _ in 0..count {
            let byte = *self.data.get(self.position / 8)?;
            let bit = (byte >> (7 - self.position % 8)) & 1;
            value = (value << 1) | u32::from(bit);
            self.position += 1;
        }
        Some(value)
    }

    /// The next number in the Exp-Golomb code H.264 writes most header fields in, `ue(v)` in
    /// its words: some zero bits, a one, and as many more bits as there were zeros.
    pub(crate) fn unsigned(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.take(1)? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1_u32 << zeros) - 1 + self.take(zeros)?)
    }

    /// The next number in that code where FFmpeg reads it with `get_ue_golomb_31`, which is
    /// exact up to 30 and gives 31 for the numbers 31 to 34 and 32 for every higher one. `None`
    /// for a number above 31, so the two differ for 32, 33 and 34: FFmpeg goes on with 31.
    /// H.264 allows none of the three where this is used.
    fn small(&mut self) -> Option<u32> {
        self.unsigned().filter(|&number| number <= 31)
    }

    /// The next signed number in that code, `se(v)`: the unsigned numbers 1, 2, 3, 4 stand
    /// for 1, -1, 2, -2.
    pub(crate) fn signed(&mut self) -> Option<i32> {
        let code = i32::try_from(self.unsigned()?).ok()?;
        Some(if code % 2 == 0 {
            -(code / 2)
        } else {
            code / 2 + 1
        })
    }
}

#[cfg(test)]
mod differential;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Writes header fields bit by bit, for the units the tests build.
    #[derive(Default)]
    struct Writer {
        bits: Vec<bool>,
    }

    impl Writer {
        fn put(mut self, value: u32, count: u32) -> Self {
            self.bits
                .extend((0..count).rev().map(|bit| (value >> bit) & 1 == 1));
            self
        }

        /// The Exp-Golomb code of `value`: for 0 a single one, for 1 and 2 the bits 010 and
        /// 011, and so on.
        fn unsigned(self, value: u32) -> Self {
            let width = 32 - (value + 1).leading_zeros();
            self.put(0, width - 1).put(value + 1, width)
        }

        fn bytes(mut self) -> Vec<u8> {
            // The bit that ends a unit's payload, and zeros up to the end of the byte.
            self.bits.push(true);
            self.bits
                .chunks(8)
                .map(|chunk| {
                    chunk.iter().enumerate().fold(0, |byte, (index, &bit)| {
                        byte | (u8::from(bit) << (7 - index))
                    })
                })
                .collect()
        }
    }

    /// The message of the error a check gives, or an empty text when it gives none.
    fn message(check: Result<(), Mixed>) -> String {
        check.err().map_or_default(|mixed| mixed.to_string())
    }

    /// What a slice header needs from a sequence parameter set, without the colours.
    fn frame_fields(payload: &[u8]) -> Option<(u32, Option<Sequence>)> {
        sequence(payload).map(|(id, sequence, _)| (id, sequence))
    }

    const BASELINE: u32 = 66;
    const HIGH: u32 = 100;

    /// A sequence parameter set with the number 0 and frame numbers of `bits` bits.
    fn sequence_set(profile: u32, bits: u32, gaps_allowed: bool) -> Vec<u8> {
        sequence_set_named(0, profile, bits, gaps_allowed)
    }

    fn sequence_set_named(id: u32, profile: u32, bits: u32, gaps_allowed: bool) -> Vec<u8> {
        let mut set = Writer::default().put(profile, 8).put(0, 16).unsigned(id);
        if profile == HIGH {
            // 4:2:0, 8 bits, no transform bypass, no scaling lists.
            set = set.unsigned(1).unsigned(0).unsigned(0).put(0, 1).put(0, 1);
        }
        let set = set
            .unsigned(bits - 4)
            // Picture order count type 2, one reference frame.
            .unsigned(2)
            .unsigned(1)
            .put(u32::from(gaps_allowed), 1);
        [vec![0x67], set.bytes()].concat()
    }

    /// A picture parameter set with the number 0 that names the sequence parameter set 0.
    fn picture_set() -> Vec<u8> {
        picture_set_naming(0, 0)
    }

    fn picture_set_naming(id: u32, sequence: u32) -> Vec<u8> {
        [
            vec![0x68],
            Writer::default().unsigned(id).unsigned(sequence).bytes(),
        ]
        .concat()
    }

    fn slice_naming(header: u8, picture: u32, number: u32, bits: u32) -> Vec<u8> {
        let head = Writer::default()
            .unsigned(0)
            .unsigned(5)
            .unsigned(picture)
            .put(number, bits);
        [vec![header], head.bytes()].concat()
    }

    /// A slice with a frame number of `bits` bits. `header` is the unit's header byte: 0x65
    /// for a slice of an IDR picture, 0x41 for one of another picture that others depend on,
    /// 0x01 for one of a picture nothing depends on.
    fn slice(header: u8, number: u32, bits: u32) -> Vec<u8> {
        slice_starting_at(header, 0, number, bits)
    }

    /// A slice as [`slice`] gives it, whose first macroblock is `first_macroblock`.
    fn slice_starting_at(header: u8, first_macroblock: u32, number: u32, bits: u32) -> Vec<u8> {
        let head = Writer::default()
            .unsigned(first_macroblock)
            .unsigned(5)
            .unsigned(0)
            .put(number, bits);
        [vec![header], head.bytes()].concat()
    }

    const IDR: u8 = 0x65;
    const REFERENCE: u8 = 0x41;
    const NOT_A_REFERENCE: u8 = 0x01;

    fn with_start_codes(units: &[Vec<u8>]) -> Vec<u8> {
        units
            .iter()
            .flat_map(|unit| [&[0, 0, 0, 1][..], unit.as_slice()].concat())
            .collect()
    }

    fn with_lengths(units: &[Vec<u8>], size: usize) -> Vec<u8> {
        units
            .iter()
            .flat_map(|unit| {
                let length = u32::try_from(unit.len()).unwrap().to_be_bytes();
                [&length[4 - size..], unit.as_slice()].concat()
            })
            .collect()
    }

    /// A stream of start codes that has seen its parameter sets, with 4-bit frame numbers.
    fn started(profile: u32, gaps_allowed: bool) -> FrameNumbers {
        let mut numbers = FrameNumbers::new(&[]);
        let sets = [sequence_set(profile, 4, gaps_allowed), picture_set()];
        assert_eq!(numbers.packet(&with_start_codes(&sets)), Ok(()));
        numbers
    }

    /// Feeds one slice per packet and gives the first gap.
    fn feed(numbers: &mut FrameNumbers, slices: &[(u8, u32)]) -> Result<(), Gap> {
        slices.iter().try_for_each(|&(header, number)| {
            numbers.packet(&with_start_codes(&[slice(header, number, 4)]))
        })
    }

    #[test]
    fn an_existing_picture_set_keeps_its_sequence_when_that_number_is_replaced() {
        let mut numbers = started(BASELINE, false);
        let replacement = sequence_set(BASELINE, 8, false);
        assert_eq!(numbers.packet(&with_start_codes(&[replacement])), Ok(()));
        // PPS 0 still names the earlier SPS object with four-bit frame numbers.
        assert_eq!(
            feed(&mut numbers, &[(IDR, 0), (REFERENCE, 1), (REFERENCE, 2)]),
            Ok(())
        );
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 4)]),
            Err(Gap::Skipped {
                previous: 2,
                found: 4
            })
        );
    }

    #[test]
    fn a_replaced_picture_set_binds_the_new_eight_bit_sequence() {
        let mut numbers = started(BASELINE, false);
        let replacement = [sequence_set(BASELINE, 8, false), picture_set()];
        assert_eq!(numbers.packet(&with_start_codes(&replacement)), Ok(()));
        for number in [17, 18, 19] {
            assert_eq!(
                numbers.packet(&with_start_codes(&[slice(REFERENCE, number, 8)])),
                Ok(())
            );
        }
        assert_eq!(
            numbers.packet(&with_start_codes(&[slice(REFERENCE, 21, 8)])),
            Err(Gap::Skipped {
                previous: 19,
                found: 21
            })
        );
    }

    #[test]
    fn picture_set_ids_keep_their_own_sequence_bindings() {
        let mut numbers = started(BASELINE, false);
        let sets = [
            sequence_set_named(1, BASELINE, 6, false),
            picture_set_naming(1, 1),
            sequence_set(BASELINE, 8, false),
            picture_set_naming(2, 0),
        ];
        assert_eq!(numbers.packet(&with_start_codes(&sets)), Ok(()));
        // Old PPS 0 retains four bits; PPS 1 has its own SPS; new PPS 2 binds eight bits.
        for (picture, bits) in [(0, 4), (1, 6), (2, 8)] {
            for (header, number) in [(IDR, 0), (REFERENCE, 1), (REFERENCE, 2)] {
                assert_eq!(
                    numbers.packet(&with_start_codes(&[slice_naming(
                        header, picture, number, bits
                    )])),
                    Ok(())
                );
            }
            assert_eq!(
                numbers.packet(&with_start_codes(&[slice_naming(
                    REFERENCE, picture, 4, bits
                )])),
                Err(Gap::Skipped {
                    previous: 2,
                    found: 4
                })
            );
        }
    }

    #[test]
    fn changing_the_named_sequence_keeps_the_count_with_equal_number_fields() {
        let mut numbers = started(BASELINE, false);
        assert_eq!(
            numbers.packet(&with_start_codes(&[sequence_set_named(
                1, BASELINE, 4, false
            )])),
            Ok(())
        );
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 2)]), Ok(()));
        assert_eq!(
            numbers.packet(&with_start_codes(&[picture_set_naming(0, 1)])),
            Ok(())
        );
        // The active frame-number width and gaps flag have not changed.
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 4)]),
            Err(Gap::Skipped {
                previous: 2,
                found: 4
            })
        );
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 5)]), Ok(()));
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 7)]),
            Err(Gap::Skipped {
                previous: 5,
                found: 7
            })
        );
    }

    #[test]
    fn unused_sets_keep_the_count_until_a_slice_changes_number_properties() {
        let mut numbers = started(BASELINE, false);
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 2)]), Ok(()));
        let sets = [
            sequence_set_named(1, BASELINE, 8, false),
            picture_set_naming(1, 1),
        ];
        assert_eq!(numbers.packet(&with_start_codes(&sets)), Ok(()));
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 4)]),
            Err(Gap::Skipped {
                previous: 2,
                found: 4
            })
        );
        // Selecting the eight-bit PPS starts a new count only at this slice.
        for number in [17, 18] {
            assert_eq!(
                numbers.packet(&with_start_codes(&[slice_naming(REFERENCE, 1, number, 8)])),
                Ok(())
            );
        }
        assert_eq!(
            numbers.packet(&with_start_codes(&[slice_naming(REFERENCE, 1, 20, 8)])),
            Err(Gap::Skipped {
                previous: 18,
                found: 20
            })
        );
    }

    #[test]
    fn switching_the_active_gaps_flag_starts_a_new_count() {
        let mut numbers = started(BASELINE, false);
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 2)]), Ok(()));
        let sets = [
            sequence_set_named(1, BASELINE, 4, true),
            picture_set_naming(1, 1),
        ];
        assert_eq!(numbers.packet(&with_start_codes(&sets)), Ok(()));
        assert_eq!(
            numbers.packet(&with_start_codes(&[slice_naming(REFERENCE, 1, 9, 4)])),
            Ok(())
        );
        // Returning to gaps-forbidden numbers starts there, then detects a later hole.
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 5), (REFERENCE, 6)]),
            Ok(())
        );
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 8)]),
            Err(Gap::Skipped {
                previous: 6,
                found: 8
            })
        );
    }

    #[test]
    fn a_picture_set_without_its_sequence_does_not_bind_a_later_sequence() {
        let mut numbers = FrameNumbers::new(&[]);
        let sets = [picture_set(), sequence_set(BASELINE, 4, false)];
        assert_eq!(numbers.packet(&with_start_codes(&sets)), Ok(()));
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 2), (REFERENCE, 4)]),
            Ok(())
        );
        assert_eq!(numbers.packet(&with_start_codes(&[picture_set()])), Ok(()));
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 2), (REFERENCE, 4)]),
            Err(Gap::Skipped {
                previous: 2,
                found: 4
            })
        );
    }

    #[test]
    fn a_picture_of_several_slices_needs_the_message_once_and_only_at_an_idr_picture() {
        // An SEI unit with one alternative transfer characteristics message (type 147) of HLG.
        let hlg_message = vec![unit_type::SEI, 147, 1, 18, 0x80];
        let mut numbers = started(HIGH, false);
        for _ in 0..2 {
            let picture = [
                hlg_message.clone(),
                slice_starting_at(IDR, 0, 0, 4),
                slice_starting_at(IDR, 1, 0, 4),
            ];
            assert_eq!(numbers.packet(&with_start_codes(&picture)), Ok(()));
            assert_eq!(numbers.transfers(), Ok(()));
        }
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 1)]), Ok(()));
        assert_eq!(numbers.transfers(), Ok(()));
        assert_eq!(feed(&mut numbers, &[(IDR, 0)]), Ok(()));
        assert_eq!(
            numbers.transfers(),
            Err(alternative_transfer::Mixed::Missing {
                codec: "H.264",
                value: 18
            })
        );
    }

    #[test]
    fn numbers_that_follow_each_other_are_no_gap() {
        let mut numbers = started(BASELINE, false);
        let slices = [(IDR, 0), (REFERENCE, 1), (REFERENCE, 2), (REFERENCE, 3)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
    }

    #[test]
    fn a_number_that_skips_one_is_a_gap() {
        let mut numbers = started(BASELINE, false);
        let slices = [(IDR, 0), (REFERENCE, 1), (REFERENCE, 2), (REFERENCE, 4)];
        let gap = Gap::Skipped {
            previous: 2,
            found: 4,
        };
        assert_eq!(feed(&mut numbers, &slices), Err(gap));
    }

    #[test]
    fn the_high_profile_set_is_read_too() {
        let mut numbers = started(HIGH, false);
        let slices = [(IDR, 0), (REFERENCE, 1), (REFERENCE, 3)];
        let gap = Gap::Skipped {
            previous: 1,
            found: 3,
        };
        assert_eq!(feed(&mut numbers, &slices), Err(gap));
    }

    #[test]
    fn pictures_nothing_depends_on_carry_the_next_number_and_do_not_move_the_count() {
        // I P b b P b b P in the order of the stream.
        let mut numbers = started(BASELINE, false);
        let slices = [
            (IDR, 0),
            (REFERENCE, 1),
            (NOT_A_REFERENCE, 2),
            (NOT_A_REFERENCE, 2),
            (REFERENCE, 2),
            (NOT_A_REFERENCE, 3),
            (NOT_A_REFERENCE, 3),
            (REFERENCE, 3),
        ];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
    }

    #[test]
    fn a_frame_missing_between_pictures_nothing_depends_on_is_a_gap() {
        // The same stream without its second P picture. Each number is the one before it or
        // one more, and still a frame is missing.
        let mut numbers = started(BASELINE, false);
        let slices = [
            (IDR, 0),
            (REFERENCE, 1),
            (NOT_A_REFERENCE, 2),
            (NOT_A_REFERENCE, 2),
            (NOT_A_REFERENCE, 3),
        ];
        let gap = Gap::Skipped {
            previous: 1,
            found: 3,
        };
        assert_eq!(feed(&mut numbers, &slices), Err(gap));
    }

    #[test]
    fn the_two_fields_of_a_frame_share_a_number() {
        let mut numbers = started(BASELINE, false);
        let slices = [(IDR, 0), (IDR, 0), (REFERENCE, 1), (REFERENCE, 1)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
    }

    #[test]
    fn the_numbers_wrap_around() {
        let mut numbers = started(BASELINE, false);
        let slices = [(IDR, 0), (REFERENCE, 14), (REFERENCE, 15), (REFERENCE, 0)];
        // 14 after 0 is a gap, and the count goes on from what was found.
        let gap = Gap::Skipped {
            previous: 0,
            found: 14,
        };
        assert_eq!(feed(&mut numbers, &slices[..2]), Err(gap));
        assert_eq!(feed(&mut numbers, &slices[2..]), Ok(()));
    }

    #[test]
    fn a_stream_that_starts_without_an_idr_picture_is_followed_from_its_first_reference() {
        let mut numbers = started(BASELINE, false);
        let slices = [(NOT_A_REFERENCE, 7), (REFERENCE, 9), (REFERENCE, 10)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
        let gap = Gap::Skipped {
            previous: 10,
            found: 12,
        };
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 12)]), Err(gap));
    }

    #[test]
    fn an_idr_picture_starts_the_count_again() {
        let mut numbers = started(BASELINE, false);
        let slices = [(IDR, 0), (REFERENCE, 1), (IDR, 0), (REFERENCE, 1)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
    }

    #[test]
    fn a_lower_number_is_a_gap_where_nothing_starts_the_count_again() {
        for (previous, found) in [(3, 0), (3, 1), (3, 2), (14, 0), (15, 1)] {
            let mut numbers = started(BASELINE, false);
            assert_eq!(feed(&mut numbers, &[(REFERENCE, previous)]), Ok(()));
            let gap = Gap::Skipped { previous, found };
            assert_eq!(feed(&mut numbers, &[(REFERENCE, found)]), Err(gap));
        }
    }

    #[test]
    fn a_stream_that_allows_gaps_has_none() {
        let mut numbers = started(BASELINE, true);
        let slices = [(IDR, 0), (REFERENCE, 1), (REFERENCE, 5), (REFERENCE, 9)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
    }

    #[test]
    fn a_slice_without_its_parameter_sets_is_passed_over() {
        let mut numbers = FrameNumbers::new(&[]);
        let slices = [(IDR, 0), (REFERENCE, 5)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
    }

    #[test]
    fn the_configuration_record_of_mp4_gives_the_parameter_sets_and_the_length_size() {
        let sequence = sequence_set(BASELINE, 4, false);
        let picture = picture_set();
        // Version, profile, compatibility, level, a length size of four bytes, and a count of
        // one sequence parameter set.
        let mut record = vec![1, 66, 0, 30, 0xff, 0xe1];
        record.extend(with_lengths(&[sequence], 2));
        // One picture parameter set.
        record.push(1);
        record.extend(with_lengths(&[picture], 2));
        let mut numbers = FrameNumbers::new(&record);
        let packet = |header, number| with_lengths(&[slice(header, number, 4)], 4);
        assert_eq!(numbers.packet(&packet(IDR, 0)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 1)), Ok(()));
        let gap = Gap::Skipped {
            previous: 1,
            found: 3,
        };
        assert_eq!(numbers.packet(&packet(REFERENCE, 3)), Err(gap));
    }

    #[test]
    fn a_packet_with_start_codes_is_read_although_the_record_promises_lengths() {
        // The record promises lengths of four bytes and holds no parameter set.
        let mut numbers = FrameNumbers::new(&[1, 66, 0, 30, 0xff, 0xe0, 0]);
        // A unit of filler data stands first, so that the packet is longer than eight bytes
        // and the four bytes from the sixth on read as a length beyond its end.
        let filler = vec![0x0c, 0xff, 0xff, 0xff, 0xff, 0xff, 0x80];
        let packet = |units: &[Vec<u8>]| with_start_codes(&[&[filler.clone()][..], units].concat());
        let sets = [sequence_set(BASELINE, 4, false), picture_set()];
        assert_eq!(numbers.packet(&packet(&sets)), Ok(()));
        assert_eq!(numbers.packet(&packet(&[slice(IDR, 0, 4)])), Ok(()));
        let gap = Gap::Skipped {
            previous: 0,
            found: 2,
        };
        assert_eq!(numbers.packet(&packet(&[slice(REFERENCE, 2, 4)])), Err(gap));
    }

    #[test]
    fn units_without_a_byte_and_packets_cut_short_are_passed_over() {
        let mut numbers = started(BASELINE, false);
        assert_eq!(numbers.packet(&[]), Ok(()));
        assert_eq!(numbers.packet(&[0, 0, 1]), Ok(()));
        assert_eq!(numbers.packet(&[0, 0, 1, IDR]), Ok(()));
        // A record that holds no parameter set and promises lengths of two bytes.
        let mut lengths = FrameNumbers::new(&[1, 66, 0, 30, 0xfd, 0xe0, 0]);
        // A length of zero, then a length beyond the end of the packet.
        assert_eq!(lengths.packet(&[0, 0, 0, 9, IDR]), Ok(()));
        assert_eq!(lengths.packet(&[0, 0]), Ok(()));
    }

    #[test]
    fn emulation_prevention_bytes_are_taken_out() {
        assert_eq!(
            without_emulation_prevention(&[1, 0, 0, 3, 1, 0, 0, 3, 0, 0, 3]),
            [1, 0, 0, 1, 0, 0, 0, 0]
        );
        assert_eq!(
            without_emulation_prevention(&[0, 3, 0, 0, 0]),
            [0, 3, 0, 0, 0]
        );
    }

    #[test]
    fn exp_golomb_numbers_are_read() {
        // 1, 010, 011, 00100 and 00111, then the signed 00101 (-2) and 00100 (2).
        let data = [0b1010_0110, 0b0100_0011, 0b1001_0100, 0b1000_0000];
        let mut bits = Bits::new(&data);
        let unsigned: Vec<u32> = (0..5).map(|_| bits.unsigned().unwrap()).collect();
        assert_eq!(unsigned, [0, 1, 2, 3, 6]);
        assert_eq!(bits.signed(), Some(-2));
        assert_eq!(bits.signed(), Some(2));
        assert_eq!(Bits::new(&[0, 0, 0, 0, 0]).unsigned(), None);
    }

    #[test]
    fn scaling_lists_are_passed_over() {
        // High profile, 4:2:0, with a scaling matrix: the first list is present and ends at
        // once with a delta of -8, the other seven are absent.
        let set = Writer::default()
            .put(HIGH, 8)
            .put(0, 16)
            .unsigned(0)
            .unsigned(1)
            .unsigned(0)
            .unsigned(0)
            .put(0, 1)
            .put(1, 1)
            .put(1, 1)
            // The signed number -8 has the unsigned code 16.
            .unsigned(16)
            .put(0, 7)
            // Frame numbers of 9 bits, picture order count type 2, one reference frame.
            .unsigned(5)
            .unsigned(2)
            .unsigned(1)
            .put(1, 1);
        let expected = Sequence {
            frame_number_bits: 9,
            reference_frames: 1,
            gaps_allowed: true,
            order: OrderCount::DecodingOrder,
            grey: false,
            frames_only: None,
            visible: None,
            presentation: None,
            colours: Description::None,
            made_up: false,
            full_range: None,
        };
        assert_eq!(frame_fields(&set.bytes()), Some((0, Some(expected))));
    }

    /// The start of a set of the High 4:4:4 Predictive profile, up to the chroma format.
    fn set_444() -> Writer {
        Writer::default()
            .put(244, 8)
            .put(0, 16)
            .unsigned(0)
            .unsigned(3)
    }

    /// The rest of a set after the colour plane bit: 8 bits, no transform bypass, no scaling
    /// lists, frame numbers of 4 bits, the picture order count type, one reference frame.
    fn rest_of_set(set: Writer, order_count_type: u32) -> Vec<u8> {
        set.unsigned(0)
            .unsigned(0)
            .put(0, 1)
            .put(0, 1)
            .unsigned(0)
            .unsigned(order_count_type)
            .unsigned(1)
            .put(0, 1)
            .bytes()
    }

    #[test]
    fn a_set_ffmpeg_refuses_is_not_taken() {
        let expected = Sequence {
            frame_number_bits: 4,
            reference_frames: 1,
            gaps_allowed: false,
            order: OrderCount::DecodingOrder,
            grey: false,
            frames_only: None,
            visible: None,
            presentation: None,
            colours: Description::None,
            made_up: false,
            full_range: None,
        };
        let taken = rest_of_set(set_444().put(0, 1), 2);
        assert_eq!(frame_fields(&taken), Some((0, Some(expected))));
        // Colour planes stored apart.
        let planes_apart = rest_of_set(set_444().put(1, 1), 2);
        assert_eq!(frame_fields(&planes_apart), Some((0, None)));
        // A picture order count type that does not exist.
        let no_such_type = rest_of_set(set_444().put(0, 1), 3);
        assert_eq!(frame_fields(&no_such_type), Some((0, None)));
        // Frame numbers of more than 16 bits.
        let start = || Writer::default().put(BASELINE, 8).put(0, 16).unsigned(0);
        let too_wide = start().unsigned(13).unsigned(2).unsigned(1).put(0, 1);
        assert_eq!(frame_fields(&too_wide.bytes()), Some((0, None)));
        // A chroma format beyond 4:4:4.
        let high = || Writer::default().put(HIGH, 8).put(0, 16).unsigned(0);
        let no_such_format = rest_of_set(high().unsigned(4), 2);
        assert_eq!(frame_fields(&no_such_format), Some((0, None)));
        // Luma of 8 bits and chroma of 10.
        let depths_differ = high().unsigned(1).unsigned(0).unsigned(2).put(0, 2);
        let depths_differ = depths_differ.unsigned(0).unsigned(2).unsigned(1).put(0, 1);
        assert_eq!(frame_fields(&depths_differ.bytes()), Some((0, None)));
        // A set whose number is beyond the 32 sets a stream can have. FFmpeg reads the numbers
        // 32 to 34 as 31, so 35 is the lowest one it refuses.
        let no_such_number = Writer::default().put(BASELINE, 8).put(0, 16).unsigned(35);
        assert_eq!(frame_fields(&no_such_number.bytes()), None);
    }

    #[test]
    fn offsets_of_any_size_are_passed_over() {
        // Picture order count type 1 with the offset -1,073,741,824, whose code has 31 zero
        // bits in front, then the offset 0, a cycle of one frame and its offset.
        let set = Writer::default()
            .put(BASELINE, 8)
            .put(0, 16)
            .unsigned(0)
            .unsigned(1)
            .unsigned(1)
            .put(0, 1)
            .unsigned(1 << 31)
            .unsigned(0)
            .unsigned(1)
            .unsigned(7)
            .unsigned(1)
            .put(1, 1);
        let expected = Sequence {
            frame_number_bits: 5,
            reference_frames: 1,
            gaps_allowed: true,
            order: OrderCount::Cycle { always_zero: false },
            grey: false,
            frames_only: None,
            visible: None,
            presentation: None,
            colours: Description::None,
            made_up: false,
            full_range: None,
        };
        assert_eq!(frame_fields(&set.bytes()), Some((0, Some(expected))));
    }

    #[test]
    fn an_unreadable_sequence_replacement_leaves_existing_picture_bindings_intact() {
        let mut numbers = started(BASELINE, false);
        assert_eq!(feed(&mut numbers, &[(IDR, 0), (REFERENCE, 1)]), Ok(()));
        // The same number, with a picture order count type that does not exist.
        let unreadable = Writer::default()
            .put(BASELINE, 8)
            .put(0, 16)
            .unsigned(0)
            .unsigned(0)
            .unsigned(3)
            .unsigned(1)
            .put(0, 1);
        let unreadable = [vec![0x67], unreadable.bytes()].concat();
        assert_eq!(numbers.packet(&with_start_codes(&[unreadable])), Ok(()));
        // The existing PPS keeps the readable description, even though the SPS map forgets it.
        assert_eq!(
            feed(&mut numbers, &[(REFERENCE, 5)]),
            Err(Gap::Skipped {
                previous: 1,
                found: 5
            })
        );
        // Restoring the SPS map leaves the retained binding and its count unchanged.
        let readable = sequence_set(BASELINE, 4, false);
        assert_eq!(numbers.packet(&with_start_codes(&[readable])), Ok(()));
        let slices = [(REFERENCE, 6), (REFERENCE, 7)];
        assert_eq!(feed(&mut numbers, &slices), Ok(()));
        let gap = Gap::Skipped {
            previous: 7,
            found: 9,
        };
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 9)]), Err(gap));
    }

    #[test]
    fn selecting_a_new_number_width_starts_the_count_again_and_repeated_sets_do_not() {
        let mut numbers = started(BASELINE, false);
        assert_eq!(feed(&mut numbers, &[(IDR, 0), (REFERENCE, 1)]), Ok(()));
        // Streams repeat their sets before key frames.
        let repeated = [sequence_set(BASELINE, 4, false), picture_set()];
        assert_eq!(numbers.packet(&with_start_codes(&repeated)), Ok(()));
        let gap = Gap::Skipped {
            previous: 1,
            found: 3,
        };
        assert_eq!(feed(&mut numbers, &[(REFERENCE, 3)]), Err(gap));
        // A new PPS binds the replacement SPS with five-bit frame numbers.
        let changed = [sequence_set(BASELINE, 5, false), picture_set()];
        assert_eq!(numbers.packet(&with_start_codes(&changed)), Ok(()));
        let packet = |number| with_start_codes(&[slice(REFERENCE, number, 5)]);
        assert_eq!(numbers.packet(&packet(20)), Ok(()));
        assert_eq!(numbers.packet(&packet(21)), Ok(()));
        let gap = Gap::Skipped {
            previous: 21,
            found: 23,
        };
        assert_eq!(numbers.packet(&packet(23)), Err(gap));
    }

    /// A configuration record of MP4 with lengths of four bytes and one parameter set of
    /// each kind, for frame numbers of `bits` bits.
    fn record(bits: u32) -> Vec<u8> {
        // Version, profile, compatibility, level, the size of the lengths, and a count of
        // one sequence parameter set.
        let mut record = vec![1, 66, 0, 30, 0xff, 0xe1];
        record.extend(with_lengths(&[sequence_set(BASELINE, bits, false)], 2));
        // One picture parameter set.
        record.push(1);
        record.extend(with_lengths(&[picture_set()], 2));
        record
    }

    #[test]
    fn a_new_configuration_replaces_the_parameter_sets() {
        let packet = |header, number, bits| with_lengths(&[slice(header, number, bits)], 4);
        let mut numbers = FrameNumbers::new(&record(5));
        assert_eq!(numbers.packet(&packet(IDR, 0, 5)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 1, 5)), Ok(()));
        // From here on the frame numbers have four bits. Read as five bits, the numbers 1 and
        // 2 would be 2 and 4 or more.
        numbers.configure(&record(4));
        assert_eq!(numbers.packet(&packet(IDR, 0, 4)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 1, 4)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 2, 4)), Ok(()));
        let gap = Gap::Skipped {
            previous: 2,
            found: 4,
        };
        assert_eq!(numbers.packet(&packet(REFERENCE, 4, 4)), Err(gap));
    }

    #[test]
    fn a_packet_that_is_a_configuration_record_is_a_new_configuration() {
        let packet = |header, number, bits| with_lengths(&[slice(header, number, bits)], 4);
        let mut numbers = FrameNumbers::new(&record(5));
        assert_eq!(numbers.packet(&packet(IDR, 0, 5)), Ok(()));
        assert_eq!(numbers.packet(&record(4)), Ok(()));
        assert_eq!(numbers.packet(&packet(IDR, 0, 4)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 1, 4)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 2, 4)), Ok(()));
    }

    #[test]
    fn a_configuration_record_is_told_from_other_packets() {
        assert!(is_configuration_record(&record(4)));
        // No picture parameter set.
        let mut without_picture_set = vec![1, 66, 0, 30, 0xff, 0xe1];
        without_picture_set.extend(with_lengths(&[sequence_set(BASELINE, 4, false)], 2));
        without_picture_set.push(0);
        assert!(!is_configuration_record(&without_picture_set));
        // A picture parameter set where the sequence parameter set has to stand.
        let mut wrong_kind = vec![1, 66, 0, 30, 0xff, 0xe1];
        wrong_kind.extend(with_lengths(&[picture_set()], 2));
        wrong_kind.push(1);
        wrong_kind.extend(with_lengths(&[picture_set()], 2));
        assert!(!is_configuration_record(&wrong_kind));
        // A length that goes beyond the packet.
        let cut = &record(4)[..12];
        assert!(!is_configuration_record(cut));
        // A packet of a slice behind a length of four bytes.
        assert!(!is_configuration_record(&with_lengths(
            &[slice(IDR, 0, 4)],
            4
        )));
    }

    #[test]
    fn a_record_that_is_cut_short_states_no_length_size() {
        // The record ends inside its sequence parameter set, so FFmpeg takes no size from it
        // and refuses every packet. Nothing is read.
        let mut numbers = FrameNumbers::new(&record(4)[..12]);
        let packet = |header, number| with_lengths(&[slice(header, number, 4)], 4);
        assert_eq!(numbers.packet(&packet(IDR, 0)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 5)), Ok(()));
    }

    #[test]
    fn a_record_of_fewer_than_seven_bytes_states_no_length_size() {
        // Lengths of four bytes and no parameter set. The sets come in a packet.
        let shortest = [1, 66, 0, 30, 0xff, 0xe0, 0];
        let sets = with_lengths(&[sequence_set(BASELINE, 4, false), picture_set()], 4);
        let packet = |header, number| with_lengths(&[slice(header, number, 4)], 4);
        let mut numbers = FrameNumbers::new(&shortest);
        assert_eq!(numbers.packet(&sets), Ok(()));
        assert_eq!(numbers.packet(&packet(IDR, 0)), Ok(()));
        let gap = Gap::Skipped {
            previous: 0,
            found: 5,
        };
        assert_eq!(numbers.packet(&packet(REFERENCE, 5)), Err(gap));
        // FFmpeg refuses a record of six bytes, and with it every packet. Nothing is read.
        let mut numbers = FrameNumbers::new(&shortest[..6]);
        assert_eq!(numbers.packet(&sets), Ok(()));
        assert_eq!(numbers.packet(&packet(IDR, 0)), Ok(()));
        assert_eq!(numbers.packet(&packet(REFERENCE, 5)), Ok(()));
    }

    #[test]
    fn the_error_names_both_numbers() {
        let gap = Gap::Skipped {
            previous: 3,
            found: 5,
        };
        assert_eq!(
            gap.to_string(),
            "the H.264 stream goes from frame number 3 to 5, so at least one frame is missing"
        );
        let gap = Gap::Repeated {
            previous: 5,
            found: 6,
        };
        assert_eq!(
            gap.to_string(),
            "the H.264 stream repeats a part of a picture with frame number 6 after the number 5, so \
             that picture is missing"
        );
    }

    /// A sequence parameter set of the baseline profile with the number `id`, 4-bit frame
    /// numbers, and the fields after them up to the video usability information that `vui`
    /// writes, or none.
    fn described_set(id: u32, vui: Option<fn(Writer) -> Writer>) -> Vec<u8> {
        let set = Writer::default()
            .put(BASELINE, 8)
            .put(0, 16)
            .unsigned(id)
            .unsigned(0)
            .unsigned(2)
            .unsigned(1)
            .put(0, 1)
            // 1 by 1 macroblocks, frames only, direct 8x8 inference, cropping of 0, 1, 2, 3.
            .unsigned(0)
            .unsigned(0)
            .put(1, 1)
            .put(1, 1)
            .put(1, 1)
            .unsigned(0)
            .unsigned(1)
            .unsigned(2)
            .unsigned(3);
        let set = match vui {
            None => set.put(0, 1),
            Some(write) => write(set.put(1, 1)),
        };
        [vec![0x67], set.bytes()].concat()
    }

    /// The fields of the video usability information before the colours: an extended aspect
    /// ratio of 16 by 11, and overscan.
    fn before_colours(vui: Writer) -> Writer {
        vui.put(1, 1)
            .put(255, 8)
            .put(16, 16)
            .put(11, 16)
            .put(1, 1)
            .put(1, 1)
    }

    fn without_signal_type(vui: Writer) -> Writer {
        before_colours(vui).put(0, 1)
    }

    fn full_range_only(vui: Writer) -> Writer {
        before_colours(vui).put(1, 1).put(5, 3).put(1, 1).put(0, 1)
    }

    fn bt709(vui: Writer) -> Writer {
        narrow_with_numbers(vui, 1)
    }

    fn bt601(vui: Writer) -> Writer {
        narrow_with_numbers(vui, 6)
    }

    /// The narrow range and one number for the primaries, the transfer function and the matrix.
    fn narrow_with_numbers(vui: Writer, number: u32) -> Writer {
        let vui = before_colours(vui).put(1, 1).put(5, 3).put(0, 1);
        vui.put(1, 1).put(number, 8).put(number, 8).put(number, 8)
    }

    fn colours_of(set: &[u8]) -> Description {
        let payload = without_emulation_prevention(&set[1..]);
        sequence(&payload)
            .expect("the number can be read")
            .2
            .colours
    }

    /// The configuration record of the MP4 fixture that the ffmpeg program copied from MXF. It
    /// holds the sequence and the picture parameter set, both numbered 0, that FFmpeg's MXF
    /// reader makes up for a progressive stream 1920 pixels wide, and lengths of four bytes.
    fn made_up_record() -> Vec<u8> {
        let file = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/media/h264-long-gop-copied-from-mxf.mp4"
        ))
        .expect("the fixture can be read");
        let tag = file
            .windows(4)
            .position(|bytes| bytes == b"avcC")
            .expect("the file has a configuration record");
        let size = u32::from_be_bytes(file[tag - 4..tag].try_into().unwrap());
        file[tag + 4..tag - 4 + usize::try_from(size).unwrap()].to_vec()
    }

    /// A slice of an IDR picture that names picture parameter set 0, with enough bits for a
    /// frame number of any width.
    fn idr_slice() -> Vec<u8> {
        slice_naming(IDR, 0, 0, 16)
    }

    const MADE_UP: &str = "full range, primaries 1, transfer function 1, matrix 1";
    const BT709: &str = "narrow range, primaries 1, transfer function 1, matrix 1";

    fn two_ways(first: &str, then: &str) -> String {
        format!(
            "the sequence parameter sets of the H.264 stream describe the colours in two ways \
             ({first}, then {then}), and FFmpeg can give a frame the colour tags of another set \
             than its own"
        )
    }

    #[test]
    fn the_made_up_set_of_the_fixture_states_the_full_range_and_bt709() {
        let record = made_up_record();
        let (set, _) = split_length(&record[6..], 2).unwrap();
        assert_eq!(made_up(set), Some(0));
        assert_eq!(
            colours_of(set),
            Description::SignalType {
                full_range: true,
                colours: Some([1, 1, 1])
            }
        );
        // One byte off, here the level, is another set.
        let mut other = set.to_vec();
        other[3] ^= 1;
        assert_eq!(made_up(&other), None);
        // FFmpeg's own tables have zero bytes after the set.
        assert_eq!(made_up(&[set, &[0; 7]].concat()), Some(0));
        assert_eq!(made_up(&[]), None);
    }

    #[test]
    fn a_made_up_set_that_the_stream_replaces_before_its_first_slice_does_not_count() {
        let mut numbers = FrameNumbers::new(&made_up_record());
        assert_eq!(numbers.colours(), Ok(()));
        let own = [described_set(0, Some(bt709)), picture_set(), idr_slice()];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(numbers.colours(), Ok(()));
        // The stream's own sets are held against each other as in any stream.
        let other = with_lengths(&[described_set(0, None)], 4);
        assert_eq!(numbers.packet(&other), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(BT709, "none"));
    }

    #[test]
    fn a_made_up_set_counts_once_a_slice_uses_it() {
        // A stream without sets of its own: every slice uses the made-up ones.
        let mut numbers = FrameNumbers::new(&made_up_record());
        assert_eq!(numbers.packet(&with_lengths(&[idr_slice()], 4)), Ok(()));
        assert_eq!(numbers.colours(), Ok(()));
        // A set of its own later on describes the colours in another way than the frame before.
        let own = with_lengths(&[described_set(0, Some(bt709))], 4);
        assert_eq!(numbers.packet(&own), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(MADE_UP, BT709));
    }

    #[test]
    fn a_stream_starts_with_a_made_up_set_only_where_its_first_slice_uses_one() {
        // Without sets of its own, and still after a packet that brings some.
        let mut numbers = FrameNumbers::new(&made_up_record());
        assert_eq!(numbers.first_set(), None, "no slice came yet");
        assert_eq!(numbers.packet(&with_lengths(&[idr_slice()], 4)), Ok(()));
        assert_eq!(numbers.first_set(), Some(FirstSet::MadeUp));
        let own = [described_set(0, Some(bt709)), picture_set(), idr_slice()];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(numbers.first_set(), Some(FirstSet::MadeUp));

        // The first slice uses a set of the stream's own, and a later one the made-up set.
        let mut numbers = FrameNumbers::new(&made_up_record());
        let own = [
            described_set(1, Some(bt709)),
            picture_set_naming(1, 1),
            slice_naming(IDR, 1, 0, 16),
        ];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(numbers.packet(&with_lengths(&[idr_slice()], 4)), Ok(()));
        assert_eq!(numbers.first_set(), Some(FirstSet::Other));
    }

    #[test]
    fn the_first_slice_tells_whether_a_set_of_the_stream_states_the_full_range() {
        let first = |sets: &[Vec<u8>]| {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&with_start_codes(sets)), Ok(()));
            numbers.first_set()
        };
        let own = |set| first(&[set, picture_set(), idr_slice()]);
        let full = |of_avc_intra| Some(FirstSet::FullRange { of_avc_intra });
        assert_eq!(own(described_set(0, Some(full_range_only))), full(false));
        assert_eq!(own(described_set(0, Some(bt709))), Some(FirstSet::Other));
        assert_eq!(own(described_set(0, None)), Some(FirstSet::Other));
        // A set of FFmpeg's table that the stream carries itself, as AVC-Intra cameras write it.
        let record = made_up_record();
        let (table, _) = split_length(&record[6..], 2).unwrap();
        assert_eq!(own(table.to_vec()), full(true));
        // Beside the made-up set of the same bytes, the stream's own counts.
        let mut numbers = FrameNumbers::new(&record);
        let copy = [table.to_vec(), picture_set(), idr_slice()];
        assert_eq!(numbers.packet(&with_lengths(&copy, 4)), Ok(()));
        assert_eq!(numbers.first_set(), full(true));
        // What a later slice uses changes nothing.
        let later = [described_set(0, Some(bt709)), picture_set(), idr_slice()];
        assert_eq!(numbers.packet(&with_lengths(&later, 4)), Ok(()));
        assert_eq!(numbers.first_set(), full(true));
    }

    #[test]
    fn a_made_up_picture_set_keeps_the_made_up_sequence_set_for_its_slices() {
        // The stream replaces the sequence parameter set and not the picture parameter set,
        // which keeps the set it was read with, so the slice uses the made-up one.
        let mut numbers = FrameNumbers::new(&made_up_record());
        let own = with_lengths(&[described_set(0, Some(bt709))], 4);
        assert_eq!(numbers.packet(&own), Ok(()));
        assert_eq!(numbers.colours(), Ok(()));
        assert_eq!(numbers.packet(&with_lengths(&[idr_slice()], 4)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(BT709, MADE_UP));
    }

    #[test]
    fn a_made_up_set_with_start_codes_and_zero_bytes_after_it_is_told_too() {
        // As FFmpeg's MXF reader hands the configuration over.
        let record = made_up_record();
        let (sequence, rest) = split_length(&record[6..], 2).unwrap();
        let (picture, _) = split_length(&rest[1..], 2).unwrap();
        let configuration = with_start_codes(&[[sequence, &[0; 7]].concat(), picture.to_vec()]);
        let mut numbers = FrameNumbers::new(&configuration);
        // The stream brings a sequence parameter set and no picture parameter set, so its slice
        // uses the made-up sets: the configuration was read, and its set had not counted before.
        let own = [described_set(0, Some(bt709)), idr_slice()];
        assert_eq!(numbers.packet(&with_start_codes(&own)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(BT709, MADE_UP));
    }

    #[test]
    fn the_bytes_of_a_made_up_set_in_a_packet_count_when_they_are_read() {
        let record = made_up_record();
        let (sequence, _) = split_length(&record[6..], 2).unwrap();
        let mut numbers = FrameNumbers::new(&[]);
        let packet = with_start_codes(&[sequence.to_vec(), described_set(0, Some(bt709))]);
        assert_eq!(numbers.packet(&packet), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(MADE_UP, BT709));
    }

    /// A picture parameter set whose header byte is 0xE8 in place of 0x68: the top bit is set,
    /// and FFmpeg skips the unit.
    fn skipped_picture_set(id: u32) -> Vec<u8> {
        let mut set = picture_set_naming(id, 0);
        assert_eq!(set[0], 0x68);
        set[0] = 0xE8;
        set
    }

    #[test]
    fn a_unit_ffmpeg_skips_makes_the_made_up_sets_still_in_place_count() {
        // FFmpeg keeps the made-up picture parameter set, and with it the made-up sequence
        // parameter set, for the slice.
        let mut numbers = FrameNumbers::new(&made_up_record());
        let own = [
            described_set(0, Some(bt709)),
            skipped_picture_set(0),
            idr_slice(),
        ];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(BT709, MADE_UP));
    }

    #[test]
    fn a_unit_ffmpeg_skips_makes_a_made_up_set_that_no_picture_set_keeps_count() {
        // The configuration holds the made-up sequence parameter set alone, and the unit FFmpeg
        // skips comes before the stream's own set.
        let record = made_up_record();
        let (sequence, _) = split_length(&record[6..], 2).unwrap();
        let mut numbers = FrameNumbers::new(&with_start_codes(&[sequence.to_vec()]));
        let own = [skipped_picture_set(1), described_set(0, Some(bt709))];
        assert_eq!(numbers.packet(&with_start_codes(&own)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(MADE_UP, BT709));
    }

    #[test]
    fn a_unit_with_a_start_code_inside_makes_the_made_up_sets_still_in_place_count() {
        // Behind a length FFmpeg ends a unit at the bytes 0, 0, 1 and reads what follows as a
        // unit of its own, as the differential test of this module pins for a set inside an
        // access unit delimiter. Such a set can name the made-up sequence parameter set 0
        // again. The reader sees the delimiter alone and reads the slice with the stream's own
        // sequence parameter set 1, so the start code itself makes the made-up set count.
        let hidden = [&[0x09, 0xF0, 0, 0, 1][..], &picture_set()].concat();
        let mut numbers = FrameNumbers::new(&made_up_record());
        let own = [
            described_set(1, Some(bt709)),
            picture_set_naming(0, 1),
            hidden,
            idr_slice(),
        ];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(BT709, MADE_UP));
    }

    #[test]
    fn a_made_up_set_whose_number_the_stream_leaves_alone_does_not_count_while_no_slice_uses_it() {
        // The same stream without the unit inside the delimiter.
        let mut numbers = FrameNumbers::new(&made_up_record());
        let own = [
            described_set(1, Some(bt709)),
            picture_set_naming(0, 1),
            vec![0x09, 0xF0],
            idr_slice(),
        ];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(numbers.colours(), Ok(()));
    }

    #[test]
    fn a_unit_ffmpeg_reads_otherwise_makes_the_made_up_sets_count_after_they_were_replaced_too() {
        // The reader cannot tell which sets FFmpeg holds after such a unit: behind the start
        // code FFmpeg may read a set the reader does not see. The sets count at the unit, with
        // no slice after it.
        let inside = vec![0x09, 0xF0, 0, 0, 1, 0x09, 0xF0];
        for odd in [skipped_picture_set(0), inside] {
            let mut numbers = FrameNumbers::new(&made_up_record());
            let own = [described_set(0, Some(bt709)), picture_set(), odd];
            assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
            assert_eq!(message(numbers.colours()), two_ways(BT709, MADE_UP));
        }
    }

    #[test]
    fn a_made_up_set_read_after_a_unit_ffmpeg_skips_counts_when_it_is_read() {
        // The unit stands before the made-up set in the first configuration. Without it the
        // stream's own set would replace the made-up one before any slice.
        let record = made_up_record();
        let (sequence, _) = split_length(&record[6..], 2).unwrap();
        let configuration = [skipped_picture_set(1), sequence.to_vec()];
        let mut numbers = FrameNumbers::new(&with_start_codes(&configuration));
        let own = [described_set(0, Some(bt709)), picture_set(), idr_slice()];
        assert_eq!(numbers.packet(&with_start_codes(&own)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(MADE_UP, BT709));
    }

    #[test]
    fn the_bytes_of_a_made_up_set_in_a_later_configuration_count_when_they_are_read() {
        // FFmpeg makes up the first configuration alone. A set a packet brings is the stream's.
        let mut numbers = FrameNumbers::new(&[]);
        numbers.configure(&made_up_record());
        let own = with_lengths(&[described_set(0, Some(bt709))], 4);
        assert_eq!(numbers.packet(&own), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(MADE_UP, BT709));
    }

    #[test]
    fn a_configuration_set_ffmpeg_did_not_make_up_counts_when_it_is_read() {
        let mut record = made_up_record();
        // The level of the sequence parameter set: 4 in place of 4.1.
        assert_eq!(record[11], 41);
        record[11] = 40;
        let mut numbers = FrameNumbers::new(&record);
        let own = [described_set(0, Some(bt709)), picture_set(), idr_slice()];
        assert_eq!(numbers.packet(&with_lengths(&own, 4)), Ok(()));
        assert_eq!(message(numbers.colours()), two_ways(MADE_UP, BT709));
    }

    #[test]
    fn the_colour_description_of_a_set_is_read() {
        assert_eq!(colours_of(&described_set(0, None)), Description::None);
        assert_eq!(
            colours_of(&described_set(0, Some(without_signal_type))),
            Description::None
        );
        assert_eq!(
            colours_of(&described_set(0, Some(full_range_only))),
            Description::SignalType {
                full_range: true,
                colours: None
            }
        );
        assert_eq!(
            colours_of(&described_set(0, Some(bt709))),
            Description::SignalType {
                full_range: false,
                colours: Some([1, 1, 1])
            }
        );
        // Cut inside the colours.
        let set = described_set(0, Some(bt709));
        assert_eq!(colours_of(&set[..set.len() - 2]), Description::Unread);
    }

    #[test]
    fn sets_that_describe_the_colours_differently_are_found_wherever_they_stand() {
        let mut numbers = FrameNumbers::new(&with_start_codes(&[described_set(0, None)]));
        assert_eq!(numbers.colours(), Ok(()));
        // The same set again, and a set with another number that describes the colours alike.
        let alike = with_start_codes(&[described_set(0, None), described_set(1, None)]);
        assert_eq!(numbers.packet(&alike), Ok(()));
        assert_eq!(numbers.colours(), Ok(()));
        let other = with_start_codes(&[described_set(1, Some(bt709))]);
        assert_eq!(numbers.packet(&other), Ok(()));
        let mixed = "the sequence parameter sets of the H.264 stream describe the colours in two ways (none, then narrow range, primaries 1, transfer function 1, matrix 1), and FFmpeg can give a frame the colour tags of another set than its own";
        assert_eq!(message(numbers.colours()), mixed);
        // It stays an error, also when the next set describes the colours as the first did.
        assert_eq!(numbers.packet(&alike), Ok(()));
        assert_eq!(message(numbers.colours()), mixed);
    }

    #[test]
    fn a_configuration_record_with_sets_that_differ_is_found() {
        let record = [
            vec![1, 66, 0, 30, 0xff, 0xe2],
            with_lengths(&[described_set(0, None), described_set(1, Some(bt709))], 2),
            vec![0],
        ]
        .concat();
        assert_eq!(
            message(FrameNumbers::new(&record).colours()),
            "the sequence parameter sets of the H.264 stream describe the colours in two ways (none, then narrow range, primaries 1, transfer function 1, matrix 1), and FFmpeg can give a frame the colour tags of another set than its own"
        );
    }

    #[test]
    fn a_set_that_cannot_be_read_differs_from_one_that_can() {
        let mut numbers = FrameNumbers::new(&with_start_codes(&[described_set(0, None)]));
        let cut = described_set(0, Some(bt709));
        let cut = with_start_codes(&[cut[..cut.len() - 2].to_vec()]);
        assert_eq!(numbers.packet(&cut), Ok(()));
        assert_eq!(
            message(numbers.colours()),
            "the sequence parameter sets of the H.264 stream describe the colours in two ways (none, then one seizurecheck cannot read), and FFmpeg can give a frame the colour tags of another set than its own"
        );
    }

    #[test]
    fn a_first_set_that_cannot_be_read_refuses_the_stream() {
        let cut = described_set(0, Some(bt709));
        let cut = with_start_codes(&[cut[..cut.len() - 2].to_vec()]);
        let numbers = FrameNumbers::new(&cut);
        assert_eq!(
            message(numbers.colours()),
            "seizurecheck cannot read the colour description of a sequence parameter set of the H.264 stream, and FFmpeg can give a frame the colour tags of another set than its own"
        );
    }

    #[test]
    fn two_sets_that_cannot_be_read_differ() {
        let cut = described_set(0, Some(bt709));
        let cut = with_start_codes(&[cut[..cut.len() - 2].to_vec()]);
        let mut numbers = FrameNumbers::default();
        assert_eq!(numbers.packet(&cut), Ok(()));
        assert_eq!(numbers.packet(&cut), Ok(()));
        assert_eq!(
            message(numbers.colours()),
            "seizurecheck cannot read the colour description of a sequence parameter set of the H.264 stream, and FFmpeg can give a frame the colour tags of another set than its own"
        );
    }

    /// Video usability information with the BT.709 colours, chroma locations of 1 and 2, and
    /// timing information of `units` and `scale`.
    fn timed(vui: Writer, units: u32, scale: u32) -> Writer {
        bt709(vui)
            .put(1, 1)
            .unsigned(1)
            .unsigned(2)
            .put(1, 1)
            .put(units, 32)
            .put(scale, 32)
            .put(1, 1)
    }

    /// A tick and a time scale with no long run of zeros, which a stream would have to break up
    /// with emulation prevention bytes: 30 frames per second.
    const UNITS_IN_TICK: u32 = 0x0101_0101;
    const TIME_SCALE: u32 = 60 * UNITS_IN_TICK;

    fn at_30(vui: Writer) -> Writer {
        timed(vui, UNITS_IN_TICK, TIME_SCALE)
    }

    fn zero_ticks(vui: Writer) -> Writer {
        timed(vui, 0, TIME_SCALE)
    }

    fn without_timing(vui: Writer) -> Writer {
        bt709(vui).put(0, 1).put(0, 1)
    }

    fn timing_without_signal_type(vui: Writer) -> Writer {
        before_colours(vui)
            .put(0, 1)
            .put(0, 1)
            .put(1, 1)
            .put(UNITS_IN_TICK, 32)
            .put(TIME_SCALE, 32)
            .put(1, 1)
    }

    fn rate_of(set: &[u8]) -> bool {
        let payload = without_emulation_prevention(&set[1..]);
        sequence(&payload).expect("the number can be read").2.rate
    }

    /// A Main profile sequence of 120 by 34 map units. The usual 1080i
    /// picture crops two units of four rows from the bottom of 1088.
    fn broadcast_set(crop: [u32; 4], rate: Option<u32>, frames_only: bool) -> Vec<u8> {
        let mut set = Writer::default()
            .put(77, 8)
            .put(40, 16)
            .unsigned(0)
            .unsigned(0)
            .unsigned(2)
            .unsigned(1)
            .put(0, 1)
            .unsigned(119)
            .unsigned(33)
            .put(u32::from(frames_only), 1);
        if !frames_only {
            set = set.put(1, 1); // MBAFF
        }
        set = set.put(1, 1).put(1, 1);
        for offset in crop {
            set = set.unsigned(offset);
        }
        let vui = without_signal_type(set.put(1, 1)).put(0, 1);
        let timing = match rate {
            // As in the broadcast fixture, fixed_frame_rate_flag is zero.
            Some(rate) => vui
                .put(1, 1)
                .put(UNITS_IN_TICK, 32)
                .put(rate * 2 * UNITS_IN_TICK, 32)
                .put(0, 1),
            None => vui.put(0, 1),
        };
        [vec![0x67], timing.put(0, 4).bytes()].concat()
    }

    fn broadcast_slice(first: u32, field: Option<bool>) -> Vec<u8> {
        let head = Writer::default()
            .unsigned(first)
            .unsigned(0)
            .unsigned(0)
            .put(1, 4);
        let head = match field {
            Some(bottom) => head.put(1, 1).put(u32::from(bottom), 1),
            None => head.put(0, 1),
        };
        [vec![REFERENCE], head.bytes()].concat()
    }

    #[test]
    fn a_crop_conflict_needs_a_slice_that_uses_the_old_picture_set() {
        let mut numbers = FrameNumbers::new(&[]);
        let original = broadcast_set([0, 1, 0, 0], Some(25), false);
        let shifted = broadcast_set([1, 0, 0, 0], Some(25), false);
        let frame = broadcast_slice(0, None);
        for (units, conflict) in [
            (vec![original.clone(), picture_set(), frame.clone()], false),
            (vec![original.clone(), frame.clone()], false),
            (vec![shifted.clone()], false),
            (vec![original, frame.clone()], false),
            (vec![shifted, frame.clone()], true),
            (vec![picture_set(), frame], false),
        ] {
            numbers.packet(&with_start_codes(&units)).unwrap();
            assert_eq!(numbers.conflicting_crop(), conflict);
        }
    }

    /// A picture parameter set keeps the sequence parameter set it was read with in FFmpeg, and another
    /// decoder takes the latest one of that number.
    #[test]
    fn a_slice_has_the_colours_of_one_set_in_every_decoder() {
        let hd = || described_set(0, Some(bt709));
        let sd = || described_set(0, Some(bt601));
        let idr = || slice(IDR, 0, 4);
        for (units, alike) in [
            (vec![sd(), picture_set(), idr()], true),
            // No slice uses the new set.
            (vec![sd()], true),
            (vec![sd(), hd(), idr()], true),
            // The old picture parameter set has the old colours in FFmpeg alone.
            (vec![sd(), idr()], false),
        ] {
            let mut numbers = FrameNumbers::new(&[]);
            for units in [&vec![hd(), picture_set(), idr()], &units] {
                assert_eq!(numbers.packet(&with_start_codes(units)), Ok(()));
            }
            assert_eq!(numbers.colours().is_ok(), alike, "{units:02x?}");
        }
    }

    #[test]
    fn a_frame_uses_the_raster_and_ticks_its_picture_set_bound() {
        let mut numbers = FrameNumbers::new(&[]);
        let initial = broadcast_set([0, 0, 0, 2], Some(25), false);
        let frame = broadcast_slice(0, None);
        let first = [
            initial,
            picture_set(),
            frame.clone(),
            broadcast_slice(120, None),
        ];
        numbers.packet(&with_start_codes(&first)).unwrap();
        let expected = Presentation {
            raster: (1920, 1080),
            period: Rational {
                numerator: 1,
                denominator: 25,
            },
        };
        assert_eq!(numbers.presentation(), Some(expected));

        // Reusing the sequence number leaves the old picture set intact.
        let changed = broadcast_set([0, 1, 0, 0], Some(30), false);
        numbers
            .packet(&with_start_codes(&[changed.clone(), frame.clone()]))
            .unwrap();
        assert_eq!(numbers.presentation(), Some(expected));
        numbers
            .packet(&with_start_codes(&[changed, picture_set(), frame]))
            .unwrap();
        assert_eq!(
            numbers.presentation(),
            Some(Presentation {
                raster: (1918, 1088),
                period: Rational {
                    numerator: 1,
                    denominator: 30
                },
            })
        );
    }

    #[test]
    fn only_one_complete_frame_picture_supplies_transport_timing() {
        let sets = [broadcast_set([0, 0, 0, 2], Some(25), false), picture_set()];
        let mut numbers = FrameNumbers::new(&with_start_codes(&sets));
        let frame = broadcast_slice(0, None);
        numbers
            .packet(&with_start_codes(std::slice::from_ref(&frame)))
            .unwrap();
        assert!(numbers.presentation().is_some());
        for units in [
            vec![picture_set()],
            vec![broadcast_slice(120, None)],
            vec![broadcast_slice(0, Some(false))],
            vec![
                broadcast_slice(0, Some(false)),
                broadcast_slice(0, Some(true)),
            ],
            vec![frame.clone(), frame.clone()],
            vec![frame.clone(), broadcast_slice(120, Some(true))],
            vec![frame.clone(), slice_naming(REFERENCE, 1, 1, 4)],
            vec![frame.clone(), vec![0x74, 0x80]], // coded slice extension
            vec![slice(REFERENCE, 1, 4)],          // ends before field_pic_flag
        ] {
            numbers.packet(&with_start_codes(&units)).unwrap();
            assert_eq!(numbers.presentation(), None, "{units:?}");
        }
    }

    #[test]
    fn the_chroma_format_sets_the_crop_units_of_an_interlaced_picture() {
        let size = |chroma| {
            VisiblePicture::from_crop(119, 33, chroma, false, [0, 1, 0, 2])
                .and_then(VisiblePicture::field_raster)
        };
        assert_eq!(size(0), Some((1919, 1084)));
        assert_eq!(size(1), Some((1918, 1080)));
        assert_eq!(size(2), Some((1918, 1084)));
        assert_eq!(size(3), Some((1919, 1084)));
        assert_eq!(
            VisiblePicture::from_crop(119, 33, 1, false, [0, 961, 0, 0]),
            None
        );
    }

    #[test]
    fn a_frame_needs_an_interlaced_raster_with_row_zero_and_a_stated_rate() {
        for set in [
            broadcast_set([0, 0, 0, 2], None, false),
            broadcast_set([0, 0, 0, 0], Some(25), true),
            broadcast_set([0, 0, 1, 1], Some(25), false),
            broadcast_set([1, 0, 0, 0], Some(25), false),
            broadcast_set([0, 0, 0, 272], Some(25), false),
        ] {
            let mut numbers = FrameNumbers::new(&[]);
            let packet = with_start_codes(&[set, picture_set(), broadcast_slice(0, None)]);
            numbers.packet(&packet).unwrap();
            assert_eq!(numbers.presentation(), None, "{packet:?}");
        }
    }

    #[test]
    fn whether_a_set_states_a_frame_rate_is_read() {
        assert!(rate_of(&described_set(0, Some(at_30))));
        assert!(rate_of(&described_set(0, Some(timing_without_signal_type))));
        assert!(!rate_of(&described_set(0, Some(without_timing))));
        // FFmpeg takes no rate from a tick of 0.
        assert!(!rate_of(&described_set(0, Some(zero_ticks))));
        assert!(!rate_of(&described_set(0, None)));
        // Cut inside the timing information.
        let set = described_set(0, Some(at_30));
        assert!(!rate_of(&set[..set.len() - 5]));
    }

    #[test]
    fn a_picture_shown_before_the_first_after_one_shown_later_is_not_counted() {
        let leading = |places: &[i64]| {
            let mut numbers = FrameNumbers::default();
            for &place in places {
                numbers.follow_leading(false, Some(place));
            }
            numbers.leading_left_out()
        };
        assert_eq!(leading(&[24, 32, 28]), None);
        assert_eq!(
            leading(&[24, 18, 20, 32]),
            Some(LeadingPictures::Counted(2))
        );
        assert_eq!(leading(&[24, 32, 18, 20]), Some(LeadingPictures::Uncounted));
        // FFmpeg returned the first picture long before the last one here.
        let long: Vec<i64> = (24..=24 + 17).chain([18]).collect();
        assert_eq!(leading(&long), None);
    }

    /// The parameter sets of a stream whose pictures can be fields, with frame numbers of 4 bits
    /// and order counts of 8 bits.
    fn sets_with_fields() -> Vec<u8> {
        sets_with(&PLAIN)
    }

    /// The fields of the picture parameter set that decide what a slice header holds, and the
    /// number of slice groups less one.
    struct Fields {
        bottom_order_count: u32,
        slice_groups: u32,
        references: [u32; 2],
        weighted_p: u32,
        weighted_b: u32,
        redundant_pictures: u32,
        order: OrderCount,
        /// The length of the frame numbers.
        number_bits: u32,
        /// `gaps_in_frame_num_value_allowed_flag`.
        gaps_allowed: u32,
    }

    /// One picture in each list, and nothing else in a slice header.
    const PLAIN: Fields = Fields {
        bottom_order_count: 0,
        slice_groups: 0,
        references: [0, 0],
        weighted_p: 0,
        weighted_b: 0,
        redundant_pictures: 0,
        order: OrderCount::LowBits(8),
        number_bits: 4,
        gaps_allowed: 0,
    };

    fn sets_with(fields: &Fields) -> Vec<u8> {
        let picture_set = Writer::default()
            .unsigned(0)
            .unsigned(0)
            .put(0, 1)
            .put(fields.bottom_order_count, 1)
            .unsigned(fields.slice_groups)
            .unsigned(fields.references[0])
            .unsigned(fields.references[1])
            .put(fields.weighted_p, 1)
            .put(fields.weighted_b, 2)
            // The quantisers and the offset of chroma: 3, -2 and 0.
            .unsigned(5)
            .unsigned(4)
            .unsigned(0)
            .put(0b10, 2)
            .put(fields.redundant_pictures, 1);
        let picture_set = [vec![0x68], picture_set.bytes()].concat();
        let numbered = Writer::default()
            .put(77, 8)
            .put(0, 8)
            .put(30, 8)
            .unsigned(0)
            .unsigned(fields.number_bits - 4);
        let ordered = match fields.order {
            OrderCount::LowBits(bits) => numbered.unsigned(0).unsigned(bits - 4),
            OrderCount::DecodingOrder => numbered.unsigned(2),
            // Offsets of -1 for a picture no other depends on and 0 for the bottom field, and a cycle
            // of one frame, 2 after the one before.
            OrderCount::Cycle { always_zero } => numbered
                .unsigned(1)
                .put(u32::from(always_zero), 1)
                .unsigned(2)
                .unsigned(0)
                .unsigned(1)
                .unsigned(3),
        };
        let set = ordered
            .unsigned(4)
            .put(fields.gaps_allowed, 1)
            .unsigned(3)
            .unsigned(0)
            .put(0, 2)
            .put(1, 1)
            .put(0, 2);
        with_start_codes(&[[vec![0x67], set.bytes()].concat(), picture_set])
    }

    /// The head of a P slice of a field picture, or of a frame where `bottom` is `None`, whose
    /// lists of references are as the picture set says and that has no memory management operation.
    fn picture(header: u8, frame: u32, bottom: Option<u32>, count: u32) -> Vec<u8> {
        picture_with(P, header, frame, bottom, count, |head| head.put(0, 3))
    }

    const P: u32 = 5;
    const B: u32 = 6;
    const I: u32 = 7;

    /// A slice of one of these types, with what `rest` writes after its order count.
    fn picture_with(
        slice_type: u32,
        header: u8,
        frame: u32,
        bottom: Option<u32>,
        count: u32,
        rest: impl Fn(Writer) -> Writer,
    ) -> Vec<u8> {
        let mut head = Writer::default()
            .unsigned(0)
            .unsigned(slice_type)
            .unsigned(0)
            .put(frame, 4);
        head = match bottom {
            Some(bottom) => head.put(1, 1).put(bottom, 1),
            None => head.put(0, 1),
        };
        if header & TYPE_BITS == unit_type::IDR_SLICE {
            head = head.unsigned(0);
        }
        [vec![header], rest(head.put(count, 8)).bytes()].concat()
    }

    /// The operation that marks every earlier picture as unused, after two others.
    fn unused(head: Writer) -> Writer {
        head.put(1, 1)
            .unsigned(3)
            .unsigned(7)
            .unsigned(0)
            .unsigned(4)
            .unsigned(2)
            .unsigned(5)
            .unsigned(0)
    }

    /// What a stream says about the pictures left out that starts with the picture `first`, a
    /// frame, and goes on with frames others depend on that have the order counts `counts`.
    fn left_out(sets: &[u8], first: Vec<u8>, counts: &[u32]) -> Option<LeadingPictures> {
        let mut numbers = FrameNumbers::new(&[]);
        let rest = (1..)
            .zip(counts)
            .map(|(number, &count)| picture(REFERENCE, number, None, count));
        assert_eq!(numbers.packet(sets), Ok(()));
        for unit in [first].into_iter().chain(rest) {
            assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
        }
        numbers.leading_left_out()
    }

    #[test]
    fn an_order_count_that_starts_again_at_the_first_picture_leaves_none_before_it() {
        let sets = sets_with(&PLAIN);
        let i = |rest: fn(Writer) -> Writer| picture_with(I, REFERENCE, 0, None, 60, rest);
        assert_eq!(left_out(&sets, i(unused), &[2, 4, 6]), None);
        // The low bits of -2, after a picture at 4 and right after the first one.
        assert_eq!(left_out(&sets, i(unused), &[4, 254, 6]), None);
        assert_eq!(left_out(&sets, i(unused), &[254, 4, 6]), None);
        // The same pictures after one without the operation, and with another one.
        let two = Some(LeadingPictures::Counted(2));
        assert_eq!(
            left_out(&sets, i(|head| head.put(0, 1)), &[56, 58, 62]),
            two
        );
        let another = |head: Writer| head.put(1, 1).unsigned(1).unsigned(0).unsigned(0);
        assert_eq!(left_out(&sets, i(another), &[56, 58, 62]), two);
    }

    #[test]
    fn a_header_that_cannot_be_read_can_start_the_order_count_again() {
        // An operation that does not exist, and a set with slice groups, which this reader does not
        // read.
        let unknown = |head: Writer| head.put(1, 1).unsigned(7).unsigned(0);
        let groups = Fields {
            slice_groups: 1,
            ..PLAIN
        };
        for (fields, rest) in [
            (&PLAIN, unknown as fn(Writer) -> Writer),
            (&groups, |head| head.put(0, 1)),
        ] {
            // The picture before it is one that no other depends on, which holds no operations.
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets_with(fields)), Ok(()));
            let before = picture(0x01, 0, None, 58);
            assert_eq!(numbers.packet(&with_start_codes(&[before])), Ok(()));
            assert_eq!(numbers.misplaced(), None);
            let unread = picture_with(I, REFERENCE, 0, None, 60, rest);
            assert_eq!(numbers.packet(&with_start_codes(&[unread])), Ok(()));
            assert_eq!(numbers.misplaced(), Some(Misplaced::Unread));
        }
    }

    /// What a stream says about the pictures left out at its start, unless FFmpeg can drop or
    /// misplace one.
    fn placed(numbers: &FrameNumbers) -> Result<Option<LeadingPictures>, Misplaced> {
        numbers
            .misplaced()
            .map_or_else(|| Ok(numbers.leading_left_out()), Err)
    }

    #[test]
    fn an_order_count_that_starts_again_later_ends_the_count_of_leading_pictures() {
        let sets = sets_with(&PLAIN);
        for (before, at, expected) in [
            (&[][..], 66, Ok(None)),
            (&[62, 64], 66, Ok(None)),
            (&[56, 58], 66, Ok(Some(LeadingPictures::Counted(2)))),
            // FFmpeg can drop or misplace a picture with the operation that states a lower count than
            // one before it.
            (&[66], 64, Err(Misplaced::Restart)),
            (&[62, 66], 64, Err(Misplaced::Restart)),
            (&[62, 64], 63, Err(Misplaced::Restart)),
            (&[62, 64], 65, Ok(None)),
            (&[], 61, Ok(None)),
            (&[], 59, Err(Misplaced::Restart)),
            (&[], 0, Err(Misplaced::Restart)),
            (&[56, 58], 50, Err(Misplaced::Restart)),
        ] {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets), Ok(()));
            let i = picture_with(I, REFERENCE, 0, None, 60, |head| head.put(0, 1));
            let mut units = vec![i];
            units.extend(
                (1..)
                    .zip(before)
                    .map(|(n, &count)| picture(REFERENCE, n, None, count)),
            );
            let number = u32::try_from(units.len()).unwrap();
            // The P picture has the flags of its lists before the operation.
            units.push(picture_with(P, REFERENCE, number, None, at, |head| {
                unused(head.put(0, 2))
            }));
            units.extend([2, 4].map(|count| picture(REFERENCE, count / 2, None, count)));
            for unit in units {
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            assert_eq!(placed(&numbers), expected, "{before:?} {at}");
        }
    }

    #[test]
    fn an_order_count_that_starts_again_is_followed_far_into_a_stream() {
        // Forty frames from an IDR picture on, then one that starts the count again, and the same once
        // more. The low eight bits of the counts of each round reach 78.
        for (at, expected) in [
            (80, Ok(None)),
            (78, Ok(None)),
            (76, Err(Misplaced::Restart)),
        ] {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets_with(&PLAIN)), Ok(()));
            let mut units = vec![picture_with(I, 0x65, 0, None, 0, |head| head.put(0, 2))];
            units.extend((1..40).map(|n| picture(REFERENCE, n % 16, None, 2 * n)));
            units.push(picture_with(P, REFERENCE, 40 % 16, None, 80, |head| {
                unused(head.put(0, 2))
            }));
            units.extend((1..40).map(|n| picture(REFERENCE, n % 16, None, 2 * n)));
            units.push(picture_with(P, REFERENCE, 40 % 16, None, at, |head| {
                unused(head.put(0, 2))
            }));
            units.extend((1..4).map(|n| picture(REFERENCE, n, None, 2 * n)));
            for unit in units {
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            assert_eq!(placed(&numbers), expected, "{at}");
        }
    }

    #[test]
    fn pictures_that_ffmpeg_counts_apart_after_a_restart_can_be_misplaced() {
        const UNREFERENCED: u8 = 0x01;
        for (first, after, expected) in [
            // FFmpeg counts 258 and 4, because 2 lies half a turn below 130, and 4 does not.
            (
                130,
                &[(UNREFERENCED, 2), (REFERENCE, 4)][..],
                Err(Misplaced::Restart),
            ),
            (
                130,
                &[(UNREFERENCED, 1), (UNREFERENCED, 2), (UNREFERENCED, 3)],
                Err(Misplaced::Restart),
            ),
            // It counts 257 and 258.
            (130, &[(UNREFERENCED, 1), (REFERENCE, 2)], Ok(None)),
            (129, &[(UNREFERENCED, 2), (REFERENCE, 4)], Ok(None)),
            // The next pictures are held against a reference picture.
            (
                130,
                &[(REFERENCE, 2), (UNREFERENCED, 4), (REFERENCE, 6)],
                Ok(None),
            ),
            // An IDR picture starts anew.
            (130, &[(UNREFERENCED, 2), (0x65, 4)], Ok(None)),
        ] {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets_with(&PLAIN)), Ok(()));
            let mut units = vec![picture_with(I, REFERENCE, 0, None, first, unused)];
            let mut number = 1;
            for &(header, count) in after {
                let frame = if header == 0x65 { 0 } else { number };
                units.push(picture(header, frame, None, count));
                number += u32::from(header == REFERENCE);
            }
            for unit in units {
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            assert_eq!(placed(&numbers), expected, "{first} {after:?}");
        }
    }

    #[test]
    fn a_count_that_starts_again_twice_is_held_against_the_counts_ffmpeg_reads() {
        const UNREFERENCED: u8 = 0x01;
        // Two P pictures start the count again, with a picture no other depends on after each. FFmpeg
        // returns all of them in order where each P picture states the highest count so far.
        for (second, expected) in [(4, Ok(None)), (1, Err(Misplaced::Restart))] {
            let again = |number, count| {
                picture_with(P, REFERENCE, number, None, count, |head| {
                    unused(head.put(0, 2))
                })
            };
            let units = [
                picture_with(I, 0x65, 0, None, 0, |head| head.put(0, 2)),
                picture(REFERENCE, 1, None, 4),
                picture(UNREFERENCED, 2, None, 2),
                again(2, 8),
                picture(UNREFERENCED, 1, None, 2),
                again(1, second),
                picture(UNREFERENCED, 1, None, 2),
                picture(REFERENCE, 1, None, 4),
                picture(REFERENCE, 2, None, 6),
            ];
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets_with(&PLAIN)), Ok(()));
            for unit in units {
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            assert_eq!(placed(&numbers), expected, "{second}");
        }
    }

    #[test]
    fn a_count_that_starts_again_in_a_cycle_is_not_followed() {
        for (always_zero, bottom_order_count, offsets) in [
            (true, 0, &[][..]),
            (true, 1, &[]),
            (false, 0, &[3]),
            // The offsets of the frame and of its bottom field.
            (false, 1, &[3, 4]),
        ] {
            let sets = sets_with(&Fields {
                bottom_order_count,
                order: OrderCount::Cycle { always_zero },
                ..PLAIN
            });
            let frame = |header: u8, number: u32, rest: &dyn Fn(Writer) -> Writer| {
                let slice = if number == 0 { I } else { P };
                let mut head = Writer::default()
                    .unsigned(0)
                    .unsigned(slice)
                    .unsigned(0)
                    .put(number, 4)
                    .put(0, 1);
                if header == 0x65 {
                    head = head.unsigned(0);
                }
                let head = offsets
                    .iter()
                    .fold(head, |head, &offset| head.unsigned(offset));
                [vec![header], rest(head).bytes()].concat()
            };
            let plain = |head: Writer| head.put(0, 3);
            let again = |head: Writer| unused(head.put(0, 2));
            for (second, expected) in [
                (&plain as &dyn Fn(Writer) -> Writer, None),
                (&again, Some(Misplaced::Restart)),
            ] {
                let mut numbers = FrameNumbers::new(&[]);
                assert_eq!(numbers.packet(&sets), Ok(()));
                let units = [
                    frame(0x65, 0, &|head| head.put(0, 2)),
                    frame(REFERENCE, 1, second),
                ];
                for unit in units {
                    assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
                }
                assert_eq!(
                    numbers.misplaced(),
                    expected,
                    "{always_zero} {bottom_order_count}"
                );
            }
        }
    }

    /// The head of a slice of a frame in a stream whose frame numbers decide where the pictures are
    /// shown, and whether it marks every earlier picture as unused.
    fn numbered(header: u8, number: u32, marks: bool) -> Vec<u8> {
        in_order(OrderCount::DecodingOrder, header, number, marks)
    }

    /// The same in a stream whose order counts are of the kind `order`, with a count or offset of 0.
    fn in_order(order: OrderCount, header: u8, number: u32, marks: bool) -> Vec<u8> {
        let is_idr = header & TYPE_BITS == unit_type::IDR_SLICE;
        let head = Writer::default()
            .unsigned(0)
            .unsigned(if is_idr { I } else { P })
            .unsigned(0)
            .put(number, 4)
            .put(0, 1);
        let head = if is_idr { head.unsigned(0) } else { head };
        let head = match order {
            OrderCount::LowBits(bits) => head.put(0, bits),
            OrderCount::Cycle { always_zero: false } => head.unsigned(0),
            OrderCount::Cycle { always_zero: true } | OrderCount::DecodingOrder => head,
        };
        let head = if is_idr {
            head.put(0, 2)
        } else if marks {
            unused(head.put(0, 2))
        } else {
            head.put(0, 3)
        };
        [vec![header], head.bytes()].concat()
    }

    #[test]
    fn frame_numbers_that_skip_the_zero_they_start_again_from_can_misplace_a_picture() {
        const IDR: u8 = 0x65;
        const UNREFERENCED: u8 = 0x01;
        let skipped = Some(Misplaced::SkippedZero);
        let numbers_of = |order, pictures: &[(u8, u32, bool)]| {
            let sets = sets_with(&Fields {
                order,
                gaps_allowed: 1,
                ..PLAIN
            });
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets), Ok(()));
            for &(header, number, marks) in pictures {
                let unit = numbered(header, number, marks);
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            numbers.misplaced()
        };
        for order in [
            OrderCount::DecodingOrder,
            OrderCount::Cycle { always_zero: true },
        ] {
            let after_idr = |pictures: &[(u8, u32, bool)]| {
                numbers_of(order, &[&[(IDR, 0, false)], pictures].concat())
            };
            for (next, expected) in [(15, None), (0, None), (1, skipped), (13, skipped)] {
                let pictures = [(REFERENCE, 14, false), (REFERENCE, next, false)];
                assert_eq!(after_idr(&pictures), expected, "{order:?} {next}");
            }
            // FFmpeg counts on from a picture that no other depends on too.
            for (next, expected) in [(15, None), (0, None), (2, skipped)] {
                let pictures = [(UNREFERENCED, 15, false), (REFERENCE, next, false)];
                assert_eq!(after_idr(&pictures), expected, "{order:?} {next}");
            }
            // An IDR picture has the number 0 and starts the numbers again.
            let pictures = [
                (REFERENCE, 9, false),
                (IDR, 0, false),
                (REFERENCE, 3, false),
            ];
            assert_eq!(after_idr(&pictures), None, "{order:?}");
        }
        // The pictures after one that marks every earlier picture as unused count on from 0.
        for next in [1, 3] {
            let pictures = [
                (IDR, 0, false),
                (REFERENCE, 9, true),
                (REFERENCE, next, false),
            ];
            assert_eq!(numbers_of(OrderCount::DecodingOrder, &pictures), None);
        }
    }

    #[test]
    fn the_pictures_after_one_that_marks_every_earlier_picture_as_unused_count_on_from_0() {
        const UNREFERENCED: u8 = 0x01;
        let gap = |previous, found| Err(Gap::Skipped { previous, found });
        for order in [
            PLAIN.order,
            OrderCount::Cycle { always_zero: false },
            OrderCount::DecodingOrder,
        ] {
            let sets = sets_with(&Fields { order, ..PLAIN });
            for (pictures, expected) in [
                // The last picture is the first after the mark, and a later one.
                (&[(REFERENCE, 5, true), (REFERENCE, 1, false)][..], Ok(())),
                (&[(REFERENCE, 5, true), (UNREFERENCED, 1, false)], Ok(())),
                (&[(REFERENCE, 5, true), (REFERENCE, 6, false)], gap(0, 6)),
                (&[(REFERENCE, 5, true), (UNREFERENCED, 6, false)], gap(0, 6)),
                (&[(REFERENCE, 1, true), (REFERENCE, 2, false)], gap(0, 2)),
                (
                    &[
                        (REFERENCE, 5, true),
                        (REFERENCE, 1, false),
                        (REFERENCE, 2, false),
                    ],
                    Ok(()),
                ),
                (
                    &[
                        (REFERENCE, 5, true),
                        (REFERENCE, 1, false),
                        (REFERENCE, 0, false),
                    ],
                    gap(1, 0),
                ),
                // Two such pictures in a row, and one after a loss.
                (&[(REFERENCE, 5, true), (REFERENCE, 1, true)], Ok(())),
                (&[(REFERENCE, 5, false), (REFERENCE, 7, true)], gap(5, 7)),
                // Without the mark.
                (&[(REFERENCE, 5, false), (REFERENCE, 6, false)], Ok(())),
                (&[(REFERENCE, 5, false), (REFERENCE, 1, false)], gap(5, 1)),
            ] {
                let mut numbers = FrameNumbers::new(&[]);
                assert_eq!(numbers.packet(&sets), Ok(()));
                let result = pictures.iter().try_for_each(|&(header, number, marks)| {
                    let unit = in_order(order, header, number, marks);
                    numbers.packet(&with_start_codes(&[unit]))
                });
                assert_eq!(result, expected, "{order:?} {pictures:?}");
            }
        }
    }

    #[test]
    fn each_slice_of_a_picture_that_starts_the_count_again_states_its_old_number() {
        let sets = sets_with(&Fields {
            order: OrderCount::DecodingOrder,
            ..PLAIN
        });
        let mut numbers = FrameNumbers::new(&[]);
        assert_eq!(numbers.packet(&sets), Ok(()));
        let units = [
            numbered(REFERENCE, 5, true),
            slice_starting_at(REFERENCE, 4, 5, 4),
            numbered(REFERENCE, 1, false),
            slice_starting_at(REFERENCE, 4, 1, 4),
        ];
        assert_eq!(numbers.packet(&with_start_codes(&units)), Ok(()));
        let gap = Gap::Skipped {
            previous: 1,
            found: 3,
        };
        let unit = numbered(REFERENCE, 3, false);
        assert_eq!(numbers.packet(&with_start_codes(&[unit])), Err(gap));
    }

    #[test]
    fn a_slice_after_one_that_cannot_be_read_does_not_bring_the_old_number_back() {
        let sets = sets_with(&Fields {
            order: OrderCount::DecodingOrder,
            ..PLAIN
        });
        let mut numbers = FrameNumbers::new(&[]);
        assert_eq!(numbers.packet(&sets), Ok(()));
        // No picture set has the number 9.
        let unreadable = Writer::default().unsigned(4).unsigned(P).unsigned(9);
        let units = [
            numbered(REFERENCE, 5, true),
            [vec![REFERENCE], unreadable.bytes()].concat(),
            slice_starting_at(REFERENCE, 8, 5, 4),
            numbered(REFERENCE, 1, false),
        ];
        assert_eq!(numbers.packet(&with_start_codes(&units)), Ok(()));
    }

    /// A slice at the first macroblock in a stream whose slices state the number `redundant` of the
    /// repetition they belong to, 0 for the picture itself.
    fn repeating(
        order: OrderCount,
        (number, bits): (u32, u32),
        redundant: u32,
        marks: bool,
    ) -> Vec<u8> {
        let head = Writer::default()
            .unsigned(0)
            .unsigned(P)
            .unsigned(0)
            .put(number, bits)
            .put(0, 1);
        let head = match order {
            OrderCount::LowBits(bits) => head.put(0, bits).unsigned(0),
            OrderCount::Cycle { .. } => head.unsigned(0).unsigned(0),
            OrderCount::DecodingOrder => head,
        };
        let head = head.unsigned(redundant).put(0, 2);
        let head = if marks { unused(head) } else { head.put(0, 1) };
        [vec![REFERENCE], head.bytes()].concat()
    }

    #[test]
    fn a_slice_of_a_redundant_picture_without_that_picture_shows_a_loss() {
        let gap = |previous, found| Err(Gap::Repeated { previous, found });
        for (gaps_allowed, slices, expected) in [
            // The number of the slice, and which repetition it belongs to.
            (0, &[(5, 0), (5, 1), (5, 2), (6, 0)][..], Ok(())),
            (0, &[(5, 0), (6, 1)], gap(5, 6)),
            (0, &[(5, 0), (6, 1), (7, 0)], gap(5, 6)),
            (0, &[(15, 0), (0, 1)], gap(15, 0)),
            (1, &[(5, 0), (6, 1), (7, 0)], Ok(())),
            // A stream that starts with such a slice.
            (0, &[(5, 1), (6, 0)], Ok(())),
            (0, &[(5, 1), (6, 1)], gap(5, 6)),
        ] {
            let sets = sets_with(&Fields {
                redundant_pictures: 1,
                bottom_order_count: 1,
                gaps_allowed,
                ..PLAIN
            });
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets), Ok(()));
            let result = slices.iter().try_for_each(|&(number, redundant)| {
                let unit = repeating(PLAIN.order, (number, 4), redundant, false);
                numbers.packet(&with_start_codes(&[unit]))
            });
            assert_eq!(result, expected, "{gaps_allowed} {slices:?}");
        }
    }

    #[test]
    fn a_redundant_slice_with_numbers_of_another_kind_starts_a_new_count() {
        // The length of the numbers and whether they may have gaps, before and after new sets.
        for (before, after) in [((4, 0), (8, 0)), ((8, 0), (4, 0)), ((4, 1), (4, 0))] {
            let sets = |(number_bits, gaps_allowed)| {
                sets_with(&Fields {
                    redundant_pictures: 1,
                    bottom_order_count: 1,
                    number_bits,
                    gaps_allowed,
                    ..PLAIN
                })
            };
            let slice = |bits, number, redundant| {
                let unit = repeating(PLAIN.order, (number, bits), redundant, false);
                with_start_codes(&[unit])
            };
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets(before)), Ok(()));
            assert_eq!(numbers.packet(&slice(before.0, 5, 0)), Ok(()));
            assert_eq!(numbers.packet(&sets(after)), Ok(()));
            assert_eq!(numbers.packet(&slice(after.0, 9, 1)), Ok(()), "{after:?}");
            assert_eq!(numbers.packet(&slice(after.0, 9, 2)), Ok(()), "{after:?}");
            assert_eq!(
                numbers.packet(&slice(after.0, 10, 1)),
                Err(Gap::Repeated {
                    previous: 9,
                    found: 10
                }),
                "{after:?}"
            );
        }
    }

    #[test]
    fn a_slice_of_a_redundant_picture_starts_no_picture() {
        for order in [
            PLAIN.order,
            OrderCount::Cycle { always_zero: false },
            OrderCount::DecodingOrder,
        ] {
            let sets = sets_with(&Fields {
                order,
                redundant_pictures: 1,
                bottom_order_count: 1,
                ..PLAIN
            });
            let slice = |number, redundant, marks| repeating(order, (number, 4), redundant, marks);
            for (redundant, expected) in [
                // The slice repeats the picture with the number 5, and the next picture has the number 1.
                (1, Ok(())),
                // The same slice as a picture of its own keeps the old number.
                (
                    0,
                    Err(Gap::Skipped {
                        previous: 0,
                        found: 5,
                    }),
                ),
            ] {
                let mut numbers = FrameNumbers::new(&[]);
                assert_eq!(numbers.packet(&sets), Ok(()));
                let units = [
                    slice(5, 0, true),
                    slice(5, redundant, true),
                    slice(1, 0, false),
                ];
                assert_eq!(
                    numbers.packet(&with_start_codes(&units)),
                    expected,
                    "{order:?}"
                );
            }
        }
    }

    #[test]
    fn stated_order_counts_need_no_frame_number() {
        let sets = sets_with(&Fields {
            gaps_allowed: 1,
            ..PLAIN
        });
        let mut numbers = FrameNumbers::new(&[]);
        assert_eq!(numbers.packet(&sets), Ok(()));
        for unit in [
            picture_with(I, 0x65, 0, None, 0, |head| head.put(0, 2)),
            picture(REFERENCE, 14, None, 28),
            picture(REFERENCE, 1, None, 34),
        ] {
            assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
        }
        assert_eq!(numbers.misplaced(), None);
    }

    #[test]
    fn the_earlier_field_of_a_frame_is_compared_where_the_order_count_starts_again() {
        let sets = sets_with(&Fields {
            bottom_order_count: 1,
            ..PLAIN
        });
        // The codes of -3 and of 3.
        for (bottom, expected) in [(6, Err(Misplaced::Restart)), (5, Ok(None))] {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets), Ok(()));
            let first = picture_with(I, REFERENCE, 0, None, 60, |head| head.unsigned(0).put(0, 1));
            let second = picture_with(I, REFERENCE, 1, None, 61, move |head| {
                unused(head.unsigned(bottom))
            });
            for unit in [first, second] {
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            assert_eq!(placed(&numbers), expected, "{bottom}");
        }
    }

    #[test]
    fn a_hole_at_the_end_shows_after_the_order_count_started_again() {
        let mut numbers = FrameNumbers::new(&[]);
        assert_eq!(numbers.packet(&sets_with(&PLAIN)), Ok(()));
        let i = |frame, count, rest| picture_with(I, REFERENCE, frame, None, count, rest);
        let plain: fn(Writer) -> Writer = |head| head.put(0, 1);
        let before = (0..6).map(|frame| i(frame, 60 + 2 * frame, plain));
        // The pictures at 2 and 4 are missing.
        for unit in before.chain([i(6, 72, unused), i(1, 6, plain)]) {
            assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
        }
        assert_eq!(numbers.missing_at_the_end(), Some(2));
    }

    #[test]
    fn an_order_count_that_starts_again_in_a_field_is_followed_in_the_first_of_a_frame() {
        for (at, expected) in [(0, Ok(None)), (1, Err(Misplaced::Restart))] {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets_with(&PLAIN)), Ok(()));
            let second_number = if at == 0 { 0 } else { 5 };
            for (parity, number) in [(0, 5), (1, second_number)] {
                let unit = picture_with(I, REFERENCE, number, Some(parity), 60 + parity, |head| {
                    if parity == at {
                        unused(head)
                    } else {
                        head.put(0, 1)
                    }
                });
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            for count in [2, 4] {
                let unit = picture(REFERENCE, count / 2, None, count);
                assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
            }
            assert_eq!(placed(&numbers), expected, "{at}");
        }
    }

    #[test]
    fn a_frame_whose_bottom_field_is_shown_first_keeps_the_distance_of_its_fields() {
        let sets = sets_with(&Fields {
            bottom_order_count: 1,
            ..PLAIN
        });
        let mut numbers = FrameNumbers::new(&[]);
        assert_eq!(numbers.packet(&sets), Ok(()));
        // The code of the distance from the top to the bottom field, and the new count of the top.
        for (bottom, top) in [(6, 3), (5, 0), (0, 0)] {
            let first = picture_with(I, REFERENCE, 0, None, 60, move |head| {
                unused(head.unsigned(bottom))
            });
            assert_eq!(numbers.restart(&first[1..]), Restart::At(top), "{bottom}");
        }
    }

    #[test]
    fn the_operations_are_found_behind_every_field_a_slice_header_can_have() {
        /// Writes the fields of a slice header that follow the order count.
        type Rest = fn(Writer) -> Writer;
        /// The changes to a list: one of each kind, and the end.
        fn changes(head: Writer) -> Writer {
            [(0, 3), (1, 70), (2, 1)]
                .into_iter()
                .fold(head.put(1, 1), |head, (kind, picture)| {
                    head.unsigned(kind).unsigned(picture)
                })
                .unsigned(3)
        }
        /// The weights of a picture: those of luma, and then those of chroma or none.
        fn weights(head: Writer, chroma: bool) -> Writer {
            let head = head
                .put(1, 1)
                .unsigned(9)
                .unsigned(4)
                .put(u32::from(chroma), 1);
            if chroma {
                head.unsigned(1).unsigned(2).unsigned(3).unsigned(4)
            } else {
                head
            }
        }
        let weighted = Fields {
            references: [1, 0],
            weighted_p: 1,
            weighted_b: 1,
            ..PLAIN
        };
        let implicit = Fields {
            weighted_b: 2,
            ..PLAIN
        };
        let redundant = Fields {
            redundant_pictures: 1,
            ..PLAIN
        };
        let cases: [(&Fields, u32, Rest); 7] = [
            (&PLAIN, I, |head| head),
            (&PLAIN, P, |head| changes(head.put(0, 1))),
            // Two pictures in the first list, and one in the second.
            (&PLAIN, B, |head| {
                changes(changes(head.put(1, 1).put(1, 1).unsigned(1).unsigned(0)))
            }),
            (&implicit, B, |head| head.put(0, 4)),
            (&redundant, I, |head| head.unsigned(0)),
            // Two pictures in the list by the picture set, with the scales of luma and chroma.
            (&weighted, P, |head| {
                let head = head.put(0, 2).unsigned(5).unsigned(6);
                weights(weights(head, true), false)
            }),
            (&weighted, B, |head| {
                let head = head.put(0, 4).unsigned(5).unsigned(6);
                weights(weights(weights(head, false), true), true)
            }),
        ];
        for (number, (fields, slice_type, before)) in cases.into_iter().enumerate() {
            let sets = sets_with(fields);
            let restarted = picture_with(slice_type, REFERENCE, 0, None, 60, |head| {
                unused(before(head))
            });
            let kept = picture_with(slice_type, REFERENCE, 0, None, 60, |head| {
                before(head).put(0, 1)
            });
            let pictures = |head: &[u8]| {
                let mut numbers = FrameNumbers::new(&[]);
                assert_eq!(numbers.packet(&sets), Ok(()));
                assert_eq!(numbers.packet(&with_start_codes(&[head.to_vec()])), Ok(()));
                (numbers.leading, numbers.misplaced())
            };
            let counting = Leading::Counting {
                start: 60,
                count: 0,
                later: 0,
            };
            assert_eq!(
                pictures(&restarted),
                (Leading::Counted(0), None),
                "{number}"
            );
            assert_eq!(pictures(&kept), (counting, None), "{number}");
        }
    }

    /// The field without the other field of its frame that a stream of pictures has, each picture
    /// given by its unit header, its frame number and its parity: before the end, and with it.
    fn lone_fields(pictures: &[(u8, u32, Option<u32>)]) -> [Option<(u32, bool)>; 2] {
        let units: Vec<Vec<u8>> = pictures
            .iter()
            .map(|&(header, frame, bottom)| picture(header, frame, bottom, 0))
            .collect();
        // A packet for each picture, and one for all of them, find the same.
        let mut apart = FrameNumbers::new(&sets_with_fields());
        for unit in units.chunks(1) {
            assert_eq!(apart.packet(&with_start_codes(unit)), Ok(()));
        }
        let mut together = FrameNumbers::new(&sets_with_fields());
        assert_eq!(together.packet(&with_start_codes(&units)), Ok(()));
        [false, true].map(|at_the_end| {
            let lone = apart.lone_field(at_the_end);
            assert_eq!(lone, together.lone_field(at_the_end));
            lone.map(|LoneField(field)| (field.frame, field.bottom))
        })
    }

    #[test]
    fn a_field_without_the_other_field_of_its_frame_is_found() {
        const TOP: Option<u32> = Some(0);
        const BOTTOM: Option<u32> = Some(1);
        const FRAME: Option<u32> = None;
        const IDR: u8 = 0x65;
        for (pictures, before_the_end, with_the_end) in [
            // Whole frames: the first field can be the bottom one, and both can be IDR pictures.
            (
                &[
                    (IDR, 0, TOP),
                    (REFERENCE, 0, BOTTOM),
                    (REFERENCE, 1, BOTTOM),
                    (REFERENCE, 1, TOP),
                    (REFERENCE, 2, FRAME),
                    (IDR, 0, TOP),
                    (IDR, 0, BOTTOM),
                ][..],
                None,
                None,
            ),
            // A field with number 0 after one that does not mark every earlier picture as unused
            // belongs to another frame. A field on each side of that border is missing.
            (
                &[(REFERENCE, 15, TOP), (REFERENCE, 0, BOTTOM)],
                Some((15, false)),
                Some((15, false)),
            ),
            (
                &[(NOT_A_REFERENCE, 5, TOP), (REFERENCE, 0, BOTTOM)],
                Some((5, false)),
                Some((5, false)),
            ),
            // The second field is missing: before a field of its own parity, a frame, and the end.
            (
                &[
                    (REFERENCE, 5, TOP),
                    (REFERENCE, 6, TOP),
                    (REFERENCE, 6, BOTTOM),
                ],
                Some((5, false)),
                Some((5, false)),
            ),
            (
                &[(NOT_A_REFERENCE, 5, TOP), (REFERENCE, 5, FRAME)],
                Some((5, false)),
                Some((5, false)),
            ),
            (&[(REFERENCE, 5, TOP)], None, Some((5, false))),
            // The first field is missing. The second can look like the first field of the next
            // frame, and then the field after that one is alone.
            (
                &[
                    (NOT_A_REFERENCE, 5, BOTTOM),
                    (REFERENCE, 5, TOP),
                    (REFERENCE, 5, BOTTOM),
                    (REFERENCE, 6, TOP),
                    (REFERENCE, 6, BOTTOM),
                ],
                Some((5, true)),
                Some((5, true)),
            ),
            (
                &[
                    (REFERENCE, 15, BOTTOM),
                    (REFERENCE, 0, TOP),
                    (REFERENCE, 0, BOTTOM),
                    (REFERENCE, 1, TOP),
                    (REFERENCE, 1, BOTTOM),
                ],
                Some((15, true)),
                Some((15, true)),
            ),
            // An IDR picture never is the second field after another picture.
            (
                &[
                    (REFERENCE, 0, BOTTOM),
                    (IDR, 0, TOP),
                    (REFERENCE, 0, BOTTOM),
                ],
                Some((0, true)),
                Some((0, true)),
            ),
        ] {
            assert_eq!(
                lone_fields(pictures),
                [before_the_end, with_the_end],
                "{pictures:?}"
            );
        }
    }

    /// A packet with a field that has the number 5 and an operation that does not exist, and the other
    /// field of its frame with the number 0.
    pub(crate) fn an_unread_field_before_the_number_0() -> Vec<u8> {
        let first = picture_with(I, REFERENCE, 5, Some(0), 0, |head| {
            head.put(1, 1).unsigned(7).unsigned(0)
        });
        let second = picture_with(I, REFERENCE, 0, Some(1), 0, |head| head.put(0, 1));
        [sets_with(&PLAIN), with_start_codes(&[first, second])].concat()
    }

    #[test]
    fn a_field_after_one_that_marks_every_earlier_picture_as_unused_has_the_number_0() {
        for order in [PLAIN.order, OrderCount::DecodingOrder] {
            let kept = Gap::Skipped {
                previous: 0,
                found: 5,
            };
            for (second, read, expected) in [(0, Ok(()), None), (5, Err(kept), Some((5, false)))] {
                let mut results = Vec::new();
                let mut numbers = FrameNumbers::new(&sets_with(&Fields { order, ..PLAIN }));
                for (parity, number) in [(0, 5), (1, second)] {
                    let head = Writer::default()
                        .unsigned(0)
                        .unsigned(I)
                        .unsigned(0)
                        .put(number, 4)
                        .put(1, 1)
                        .put(parity, 1);
                    let head = match order {
                        OrderCount::LowBits(bits) => head.put(parity, bits),
                        _ => head,
                    };
                    let head = if parity == 0 {
                        unused(head)
                    } else {
                        head.put(0, 1)
                    };
                    let unit = [vec![REFERENCE], head.bytes()].concat();
                    results.push(numbers.packet(&with_start_codes(&[unit])));
                }
                assert_eq!(results, [Ok(()), read], "{order:?} {second}");
                let lone = numbers
                    .lone_field(false)
                    .map(|LoneField(field)| (field.frame, field.bottom));
                assert_eq!(lone, expected, "{order:?} {second}");
            }
        }
    }

    #[test]
    fn a_field_is_followed_in_a_stream_whose_order_count_is_a_cycle() {
        let sequence = Sequence {
            frame_number_bits: 4,
            reference_frames: 1,
            gaps_allowed: false,
            order: OrderCount::Cycle { always_zero: true },
            grey: false,
            frames_only: Some(false),
            visible: None,
            presentation: None,
            colours: Description::None,
            made_up: false,
            full_range: None,
        };
        let unit = picture(REFERENCE, 3, Some(1), 0);
        let (field, shown) = shown_at(&unit[1..], sequence, false, false).expect("a whole header");
        let expected = Field {
            bottom: true,
            frame: 3,
            idr: false,
            restarts: false,
        };
        assert_eq!(field, Some(expected));
        assert!(shown.is_none());
    }

    #[test]
    fn the_leading_pictures_of_a_stream_of_fields_are_counted_as_frames() {
        let sets = sets_with_fields();
        // The first frame is shown at 24, then two pairs of B fields before it and a P pair after.
        // The field coded first can be the bottom one.
        for first in [0, 1] {
            let mut numbers = FrameNumbers::new(&[]);
            assert_eq!(numbers.packet(&sets), Ok(()));
            for (header, frame, count) in [
                (REFERENCE, 5, 24),
                (NOT_A_REFERENCE, 6, 16),
                (NOT_A_REFERENCE, 6, 20),
                (REFERENCE, 6, 32),
            ] {
                for (parity, count) in [(first, count), (1 - first, count + 1)] {
                    let unit = picture(header, frame, Some(parity), count);
                    assert_eq!(numbers.packet(&with_start_codes(&[unit])), Ok(()));
                }
            }
            assert_eq!(
                numbers.leading_left_out(),
                Some(LeadingPictures::Counted(2))
            );
        }
    }

    #[test]
    fn a_set_without_a_frame_rate_after_one_with_it_is_refused() {
        let mut numbers = FrameNumbers::new(&[]);
        let start = [0, 0, 0, 1];
        let timed_set = [&start[..], &described_set(0, Some(at_30))].concat();
        assert_eq!(numbers.packet(&timed_set), Ok(()));
        assert_eq!(numbers.rates(), Ok(()));
        let untimed_set = [&start[..], &described_set(0, Some(without_timing))].concat();
        assert_eq!(numbers.packet(&untimed_set), Ok(()));
        assert!(numbers.rates().is_err());
    }
}
