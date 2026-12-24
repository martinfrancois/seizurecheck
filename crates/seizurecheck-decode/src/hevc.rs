//! Reads how the sequence parameter sets of an HEVC stream describe the colours, to refuse a
//! stream whose sets describe them in more than one way. Why:
//! `docs/adr/0192-a-stream-whose-parameter-sets-describe-the-colours-differently-is-not-read.md`.
//!
//! The sets are found where FFmpeg's HEVC decoder finds them: in the decoder configuration, a
//! configuration record of MP4 (`hvcC`) or a piece of a stream with start codes, in a new
//! configuration a packet brings along, and in the packets, whose units follow lengths when the
//! configuration is a record and start codes otherwise (`ff_hevc_decode_extradata` in
//! `libavcodec/hevc/parse.c`, `decode_nal_units` in `libavcodec/hevc/hevcdec.c`).
//!
//! FFmpeg keeps the sets of all layers in one list by their number, and the picture parameter
//! sets too (`decode_nal_unit`), so a set of another layer can replace one the base layer uses.
//! The description that counts is the one of the set a slice of the base layer reaches through
//! its picture parameter set, when the slice comes. FFmpeg outputs the base layer alone by
//! default, and exports the tags of its sets alone (`hevc_frame_start`).
//!
//! The same reader follows whether the sets a slice of the base layer reaches state a frame
//! rate, see [`crate::stated_rates`]: FFmpeg's parser takes the rate of the video parameter set
//! when it has timing information and of the sequence parameter set otherwise
//! (`hevc_parse_slice_header` in `libavcodec/hevc/parser.c`). It also follows the alternative
//! transfer characteristics messages, see [`crate::alternative_transfer`], and the picture order
//! count of each picture the base layer shows, to find a hole in display order near the end of
//! the stream, see [`crate::display_order`], and to hold the frames FFmpeg returns against the order
//! they are shown in, see [`crate::return_order`].

use std::collections::HashMap;

use crate::alternative_transfer::{self, Transfers};
use crate::colour_descriptions::{self, Description, Descriptions, Headers, Mixed};
use crate::display_order::{DisplayOrder, MOST_PICTURES_BUFFERED, Unwrapped};
use crate::h264::{Bits, split_at_start_codes, split_length, units, without_emulation_prevention};
use crate::return_order::{Misplaced, ReturnOrder};
use crate::sequence_starts::{Dropped, SequenceStarts};
use crate::stated_rates::{StatedRates, Ticks, TimingInformation, Unstated};

/// The video and sequence parameter sets, which together state the frame rate of a slice.
const PARAMETER_SETS: Headers = Headers {
    one: "parameter set",
    many: "parameter sets",
    short: "set",
};

/// The type of a unit that is a video parameter set, `VPS_NUT` in the words of HEVC.
const VIDEO_PARAMETER_SET: u8 = 32;
/// The type of a unit that is a sequence parameter set, `SPS_NUT`.
const SEQUENCE_PARAMETER_SET: u8 = 33;
/// The type of a unit that is a picture parameter set, `PPS_NUT`.
const PICTURE_PARAMETER_SET: u8 = 34;
/// The type of a unit that ends a sequence, `EOS_NUT`.
const END_OF_SEQUENCE: u8 = 36;
/// The type of a unit that ends the stream, `EOB_NUT`.
const END_OF_STREAM: u8 = 37;
/// The type of a unit of SEI messages before a picture, `PREFIX_SEI_NUT`. FFmpeg reads no
/// alternative transfer characteristics message from the units after a picture.
const PREFIX_SEI: u8 = 39;
/// The first type of a slice of an IDR picture, `IDR_W_RADL`.
const IDR_W_RADL: u8 = 19;
/// The last type of a slice of an IDR picture, `IDR_N_LP`.
const IDR_N_LP: u8 = 20;
/// The first type of a slice of a picture shown before the random access picture it follows,
/// `RADL_N`.
const RADL_N: u8 = 6;
/// The first type of such a slice that may depend on pictures before that random access
/// picture, `RASL_N`.
const RASL_N: u8 = 8;
/// The types of slices of a picture that always starts a coded video sequence: BLA and IDR.
const SEQUENCE_STARTS: std::ops::RangeInclusive<u8> = BLA_W_LP..=IDR_N_LP;
/// The last type of a slice of a picture that does not start a stream anew, `RASL_R`.
const RASL_R: u8 = 9;
/// The first type of a slice of a picture that starts a stream anew, `BLA_W_LP`.
const BLA_W_LP: u8 = 16;
/// The last type of such a slice that FFmpeg decodes, `CRA_NUT`.
const CRA_NUT: u8 = 21;
/// The last type reserved for such slices, `RSV_IRAP_23`.
const RSV_IRAP_23: u8 = 23;
/// The types of the units that are slices FFmpeg decodes.
const SLICES: [std::ops::RangeInclusive<u8>; 2] = [0..=RASL_R, BLA_W_LP..=CRA_NUT];
/// The types of slices of a picture that starts a stream anew, whose header has one more flag
/// before the number of its picture parameter set.
const RANDOM_ACCESS_SLICES: std::ops::RangeInclusive<u8> = BLA_W_LP..=RSV_IRAP_23;
/// The layer whose units FFmpeg passes over.
const PASSED_OVER_LAYER: u8 = 63;

/// The colour descriptions of the sequence parameter sets of one HEVC stream, and its
/// alternative transfer characteristics messages.
#[derive(Debug)]
pub(crate) struct ColourDescriptions {
    /// The size of the length before each unit of a packet, or 0 when the units follow start
    /// codes.
    length_size: usize,
    /// The timing of the last video parameter set of each number, of any layer.
    video_sets: HashMap<u32, Timing>,
    /// What the last sequence parameter set of each number, of any layer, says.
    sequence_sets: HashMap<u32, SequenceSet>,
    /// The number of the sequence parameter set the last picture parameter set of each number
    /// names, of any layer, and the fields of the set that come before the picture order count
    /// in a slice header.
    picture_sets: HashMap<u32, PictureSet>,
    descriptions: Descriptions,
    /// Whether every set a slice of the base layer reached states a frame rate.
    rates: StatedRates,
    /// Where each picture is shown.
    display_order: DisplayOrder,
    /// The picture order count of the pictures before, for its highest bits.
    order_count: Unwrapped,
    /// Whether FFmpeg decodes the pictures that depend on pictures before the last random access
    /// picture: it does where that picture did not start a coded video sequence.
    leading_shown: bool,
    /// How many random access pictures of the base layer were read.
    random_access_pictures: u64,
    /// How many pictures that depend on pictures before the first random access picture FFmpeg
    /// left out after it.
    leading_left_out: u64,
    /// What FFmpeg drops where a coded video sequence starts inside the stream.
    sequence_starts: SequenceStarts,
    return_order: ReturnOrder,
    transfers: Transfers,
    /// Whether a picture of the base layer was read.
    picture_read: bool,
    /// Whether a unit that ends a sequence came after the last picture, so that a clean random
    /// access picture starts a new one.
    after_end: bool,
    /// Where FFmpeg takes the units that end a sequence to be.
    ends: Ends,
}

/// Which clean random access pictures FFmpeg takes for the start of a sequence. A unit that ends a
/// sequence counts for its own packet where no other unit comes before it, and for the next packet
/// alone otherwise (`decode_nal_units` in `libavcodec/hevc/hevcdec.c`).
#[derive(Clone, Copy, Debug, Default)]
struct Ends {
    /// Whether a sequence ended before this packet (`last_eos`).
    before: bool,
    /// Whether a sequence ends inside this packet (`eos`).
    inside: bool,
    /// Whether this packet has had a unit of another kind (`eos_at_start` is 0).
    other_unit: bool,
}

impl Ends {
    fn packet(&mut self) {
        *self = Self {
            before: self.inside,
            ..Self::default()
        };
    }

    fn unit(&mut self, ends: bool) {
        if !ends {
            self.other_unit = true;
        } else if self.other_unit {
            self.inside = true;
        } else {
            self.before = true;
        }
    }
}

impl ColourDescriptions {
    /// Starts with the decoder configuration the stream carries.
    pub(crate) fn new(configuration: &[u8]) -> Self {
        let mut descriptions = Self {
            length_size: 0,
            video_sets: HashMap::new(),
            sequence_sets: HashMap::new(),
            picture_sets: HashMap::new(),
            descriptions: Descriptions::new("HEVC", colour_descriptions::SEQUENCE_PARAMETER_SETS),
            rates: StatedRates::new("HEVC", PARAMETER_SETS),
            display_order: DisplayOrder::default(),
            order_count: Unwrapped::default(),
            leading_shown: false,
            random_access_pictures: 0,
            leading_left_out: 0,
            sequence_starts: SequenceStarts::default(),
            return_order: ReturnOrder::default(),
            transfers: Transfers::new("HEVC"),
            picture_read: false,
            after_end: false,
            ends: Ends::default(),
        };
        descriptions.configure(configuration);
        descriptions
    }

    /// Takes a decoder configuration: a configuration record of MP4 by FFmpeg's test, a piece
    /// of a stream with start codes otherwise.
    pub(crate) fn configure(&mut self, configuration: &[u8]) {
        self.transfers.configuration();
        let (units, length_size) = configuration_units(configuration);
        for unit in units {
            self.unit(unit, true);
        }
        if let Some(length_size) = length_size {
            self.length_size = length_size;
        }
    }

    /// Reads a packet of the stream. An error once a slice of the base layer, in this packet or
    /// one before, reaches a set that describes the colours in another way than the first.
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), Mixed> {
        self.sequence_starts.packet();
        self.ends.packet();
        let size = self.length_size;
        if size == 0 {
            units(data, split_at_start_codes).for_each(|unit| self.unit(unit, false));
        } else {
            units(data, |rest| split_length(rest, size)).for_each(|unit| self.unit(unit, false));
        }
        self.descriptions.check()
    }

    /// An error once a slice of the base layer, in the packets read so far, reached sets that
    /// state no frame rate.
    pub(crate) fn rates(&self) -> Result<(), Unstated> {
        self.rates.check()
    }

    /// How many pictures are missing from a hole in display order near the end of the stream
    /// read so far, or `None` when there is none or the order cannot tell. Why:
    /// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
    pub(crate) fn missing_at_the_end(&self) -> Option<u64> {
        self.display_order.missing_at_the_end()
    }

    /// Takes where the picture a slice of the base layer starts is shown, from the rest of its
    /// header after the number of its picture parameter set, as 8.3.1 of HEVC derives the
    /// picture order count. A picture that starts a coded video sequence starts the count
    /// again; only a picture of temporal layer 0 that later pictures may depend on is the one
    /// the next count is held against. A picture that depends on pictures before the start of
    /// its coded video sequence is left out, as FFmpeg does not decode it (`hevc_frame_start` in
    /// `libavcodec/hevc/hevcdec.c`). A picture whose header says it is not output keeps its
    /// place on the steps of the stream.
    fn take_place(
        &mut self,
        unit: Unit,
        slice_fields: Option<(bool, u32)>,
        order: Option<OrderFields>,
        bits: &mut Bits,
    ) {
        /// The last type of a picture that later pictures of its temporal layer do not depend
        /// on, the even types up to `RSV_VCL_N14`.
        const SUB_LAYER_NON_REFERENCE: u8 = 14;
        let leading = (RADL_N..=RASL_R).contains(&unit.kind);
        let skipped_leading = (RASL_N..=RASL_R).contains(&unit.kind);
        if RANDOM_ACCESS_SLICES.contains(&unit.kind) {
            self.random_access_pictures += 1;
        }
        if unit.starts {
            self.sequence_starts.start();
            self.return_order.start_sequence();
            self.display_order.start_sequence(None);
            self.leading_shown = false;
        } else if RANDOM_ACCESS_SLICES.contains(&unit.kind) {
            self.leading_shown = true;
        }
        // `None` where the header cannot be read as far as the flag.
        let stated = slice_fields.and_then(|(output_flag_present, extra_bits)| {
            bits.skip(extra_bits)?;
            let _slice_type = bits.unsigned()?;
            Some(!output_flag_present || bits.take(1)? == 1)
        });
        let shown = stated.unwrap_or(true);
        if skipped_leading && !self.leading_shown {
            if self.random_access_pictures > 1 {
                self.sequence_starts.skipped(shown);
            } else if shown {
                self.leading_left_out += 1;
            }
            return;
        }
        self.sequence_starts.picture(shown);
        // A picture that is not output still has its place on the steps of the stream.
        let low = stated.zip(order).and_then(|(_, order)| {
            if order.separate_colour_planes {
                let _colour_plane = bits.take(2)?;
            }
            let low = if (IDR_W_RADL..=IDR_N_LP).contains(&unit.kind) {
                0
            } else {
                bits.take(order.count_bits)?
            };
            Some((low, order.count_bits))
        });
        let Some((low, count_bits)) = low else {
            self.display_order.take_unknown();
            self.take_shown(shown, None);
            return;
        };
        let keep = unit.temporal_id == 0
            && !leading
            && !(unit.kind <= SUB_LAYER_NON_REFERENCE && unit.kind.is_multiple_of(2));
        let place = if unit.starts {
            self.order_count.start_at(low)
        } else {
            self.order_count.value(low, count_bits, keep)
        };
        self.display_order.take(place);
        self.take_shown(shown, Some(place));
    }

    /// Takes the picture of the packet read last where its header says that it is shown. `count` is
    /// its picture order count, `None` where that cannot be read.
    fn take_shown(&mut self, shown: bool, count: Option<i64>) {
        if shown {
            self.return_order
                .picture(self.sequence_starts.number(), count);
        }
    }

    /// How many pictures after the first random access picture of the stream FFmpeg left out
    /// because they depend on pictures before it: the skipped leading pictures of a clean random
    /// access or broken link access picture that starts the stream. Why:
    /// `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
    pub(crate) fn leading_left_out(&self) -> u64 {
        self.leading_left_out
    }

    /// Takes a frame FFmpeg returned, with the number of its packet. An error where FFmpeg does not
    /// return the pictures in the order they are shown in, or where that is not known.
    pub(crate) fn returned(&mut self, packet: u64) -> Result<(), Misplaced> {
        self.sequence_starts.returned(packet);
        self.return_order.returned(packet)
    }

    /// What FFmpeg drops where a coded video sequence starts after the first picture.
    pub(crate) fn sequence_starts(&mut self) -> &mut SequenceStarts {
        &mut self.sequence_starts
    }

    /// What FFmpeg dropped before the frame returned last where a coded video sequence starts.
    pub(crate) fn dropped_at_a_sequence_start(&self) -> Dropped {
        self.sequence_starts.dropped()
    }

    /// An error once the alternative transfer characteristics messages read so far can give a
    /// frame the transfer function of another coded video sequence.
    pub(crate) fn transfers(&self) -> Result<(), alternative_transfer::Mixed> {
        self.transfers.check()
    }

    /// Whether the alternative transfer characteristics messages state HLG over sequence
    /// parameter sets that state the BT.2020 curve.
    pub(crate) fn hlg_over_bt2020(&self) -> bool {
        self.transfers
            .hlg_over_bt2020(self.descriptions.first_transfer())
    }

    /// Takes a unit: a parameter set or SEI unit of any layer, a unit that ends a sequence, or
    /// a slice of the base layer, whose sets give the description that counts. Any other unit
    /// changes nothing, and so does a unit FFmpeg passes over. `configuration` says whether the
    /// unit is one of the decoder configuration.
    fn unit(&mut self, unit: &[u8], configuration: bool) {
        let [first, second, payload @ ..] = unit else {
            return;
        };
        let kind = (first >> 1) & 0b11_1111;
        let layer = ((first & 1) << 5) | (second >> 3);
        // FFmpeg passes over a unit whose header it refuses or whose layer is 63
        // (`ff_h2645_packet_split` in `libavcodec/h2645_parse.c`).
        let forbidden = first >> 7 == 1;
        // The low three bits hold the temporal layer plus one.
        let no_temporal_id = second.trailing_zeros() >= 3;
        if forbidden || no_temporal_id || layer == PASSED_OVER_LAYER {
            return;
        }
        let base_layer = layer == 0;
        let ends_sequence = kind == END_OF_SEQUENCE || kind == END_OF_STREAM;
        if !configuration {
            self.ends.unit(ends_sequence);
        }
        let payload = without_emulation_prevention(payload);
        let mut bits = Bits::new(&payload);
        if kind == VIDEO_PARAMETER_SET {
            if let Some(id) = bits.take(4) {
                self.video_sets.insert(id, video_set_timing(&mut bits));
            }
        } else if kind == SEQUENCE_PARAMETER_SET {
            if let Some((id, set)) = sequence_set(&mut bits, base_layer) {
                self.sequence_sets.insert(id, set);
            }
        } else if kind == PICTURE_PARAMETER_SET {
            self.picture_set(&mut bits);
        } else if kind == PREFIX_SEI {
            if configuration {
                self.transfers.configuration_unit(&payload);
            } else {
                self.transfers.unit(&payload);
            }
        } else if ends_sequence {
            self.after_end = true;
        } else if base_layer && SLICES.iter().any(|slices| slices.contains(&kind)) {
            self.slice(kind, *second, &mut bits);
        }
    }

    /// Takes a picture parameter set: the sequence parameter set it names and the two fields
    /// of it that a slice header needs.
    fn picture_set(&mut self, bits: &mut Bits) {
        if let (Some(id), Some(sequence_set)) = (bits.unsigned(), bits.unsigned()) {
            let slice_fields = (|| {
                let _dependent_slice_segments = bits.take(1)?;
                Some((bits.take(1)? == 1, bits.take(3)?))
            })();
            self.picture_sets.insert(
                id,
                PictureSet {
                    sequence_set,
                    slice_fields,
                },
            );
        }
    }

    /// Takes a slice of the base layer, of unit type `kind`, from the bits after the unit's
    /// header, whose second byte is `second`. The first slice of a picture goes to
    /// [`Self::take_place`], and a slice whose parameter sets are known gives their description
    /// and whether they state a frame rate.
    fn slice(&mut self, kind: u8, second: u8, bits: &mut Bits) {
        let starts_picture = bits.take(1) == Some(1);
        // A clean random access picture starts a coded video sequence when it is the first
        // picture or follows the end of one.
        let starts_after = |ended: bool| {
            SEQUENCE_STARTS.contains(&kind) || (kind == CRA_NUT && (!self.picture_read || ended))
        };
        // FFmpeg overlooks some ends. What it does with the pictures follows its own rule, and a
        // sequence that lacks its message counts wherever the stream starts one.
        let starts = starts_after(self.ends.before);
        let starts_by_the_stream = starts || starts_after(self.after_end);
        if starts_picture {
            self.transfers.picture(starts_by_the_stream);
            self.picture_read = true;
            self.after_end = false;
        }
        if RANDOM_ACCESS_SLICES.contains(&kind) {
            let _no_output_of_prior_pictures = bits.take(1);
        }
        // A slice whose sets are missing is one FFmpeg refuses and reports.
        let picture_set = bits
            .unsigned()
            .and_then(|id| self.picture_sets.get(&id).copied());
        let set = picture_set
            .and_then(|picture_set| self.sequence_sets.get(&picture_set.sequence_set).copied());
        if starts_picture {
            let unit = Unit {
                kind,
                temporal_id: (second & 0b111) - 1,
                starts,
            };
            let slice_fields = picture_set.and_then(|picture_set| picture_set.slice_fields);
            self.take_place(unit, slice_fields, set.and_then(|set| set.order), bits);
        }
        if let Some(set) = set {
            self.descriptions.take(set.description);
            let rate = match self.video_sets.get(&set.video_set) {
                Some(&Timing::Stated(rate)) => rate,
                Some(Timing::Absent) | None => set.rate,
            };
            self.rates.take(rate);
        }
    }
}

/// The units of a decoder configuration, a configuration record of MP4 by FFmpeg's test and a
/// piece of a stream with start codes otherwise, and the size of the length before each unit of a
/// packet: 0 when the units follow start codes, `None` for a record cut short, which FFmpeg
/// refuses after it read the units before the cut.
pub(crate) fn configuration_units(configuration: &[u8]) -> (Vec<&[u8]>, Option<usize>) {
    /// The bytes of a record before its arrays of units.
    const RECORD_HEAD: usize = 23;
    let is_record = configuration.len() >= RECORD_HEAD
        && match configuration {
            [1, ..] => true,
            [0, second, third, ..] => *second != 0 || *third > 1,
            _ => false,
        };
    if !is_record {
        return (
            units(configuration, split_at_start_codes).collect(),
            Some(0),
        );
    }
    let mut found = Vec::new();
    let mut rest = &configuration[RECORD_HEAD..];
    for _ in 0..configuration[RECORD_HEAD - 1] {
        let Some(([_type, high, low], after)) = rest.split_first_chunk::<3>() else {
            break;
        };
        rest = after;
        for _ in 0..u16::from_be_bytes([*high, *low]) {
            let Some((unit, after)) = split_length(rest, 2) else {
                return (found, None);
            };
            found.push(unit);
            rest = after;
        }
    }
    (
        found,
        Some(usize::from(configuration[RECORD_HEAD - 2] & 0b11) + 1),
    )
}

/// The numbers of the video parameter set a sequence parameter set of the base layer names and
/// of the sequence parameter set itself, read from the bits after the unit's header.
pub(crate) fn sequence_set_numbers(bits: &mut Bits) -> Option<(u32, u32)> {
    let video_set = bits.take(4)?;
    let sub_layers = bits.take(3)? + 1;
    let _temporal_id_nesting = bits.take(1)?;
    profile_tier_level(bits, sub_layers)?;
    Some((video_set, bits.unsigned()?))
}

/// What the header of a slice unit that starts a picture says before the picture's sets.
#[derive(Clone, Copy, Debug)]
struct Unit {
    /// `nal_unit_type`.
    kind: u8,
    /// `TemporalId`, the temporal layer.
    temporal_id: u8,
    /// Whether the picture starts a coded video sequence.
    starts: bool,
}

/// The timing information of a video parameter set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Timing {
    /// The set has none, so the sequence parameter set's counts.
    Absent,
    /// The set has timing information, and whether it states a rate. A set seizurecheck cannot
    /// read as far as its timing states none.
    Stated(bool),
}

/// What a sequence parameter set says about showing its frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SequenceSet {
    /// The number of the video parameter set it names.
    video_set: u32,
    description: Description,
    /// Whether its video usability information states a frame rate.
    rate: bool,
    /// What a slice header needs from it to read the picture order count, or `None` when it
    /// cannot be read as far.
    order: Option<OrderFields>,
}

/// What a slice header needs from a sequence parameter set to read the picture order count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OrderFields {
    /// How many bits the low bits of the count have, `log2_max_pic_order_cnt_lsb_minus4` plus 4.
    count_bits: u32,
    /// Whether the colour planes are coded apart, so that a slice header names its plane.
    separate_colour_planes: bool,
}

/// What a slice header needs from a picture parameter set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PictureSet {
    /// The number of the sequence parameter set it names.
    sequence_set: u32,
    /// `output_flag_present_flag`, `num_extra_slice_header_bits`, or `None` when the set is cut
    /// short before them.
    slice_fields: Option<(bool, u32)>,
}

/// Reads the timing information of a video parameter set after its number,
/// `video_parameter_set_rbsp` in HEVC as `ff_hevc_decode_nal_vps` in FFmpeg's
/// `libavcodec/hevc/ps.c` reads it.
fn video_set_timing(bits: &mut Bits) -> Timing {
    video_set_fields(bits).unwrap_or(Timing::Stated(false))
}

/// `video_set_timing`, `None` when the set is cut short.
fn video_set_fields(bits: &mut Bits) -> Option<Timing> {
    /// `vps_base_layer_internal_flag`, `vps_base_layer_available_flag` and
    /// `vps_max_layers_minus1`.
    const BASE_LAYER_AND_LAYERS_BITS: u32 = 1 + 1 + 6;
    /// `vps_temporal_id_nesting_flag` and `vps_reserved_0xffff_16bits`.
    const NESTING_AND_RESERVED_BITS: u32 = 1 + 16;
    bits.skip(BASE_LAYER_AND_LAYERS_BITS)?;
    let sub_layers = bits.take(3)? + 1;
    bits.skip(NESTING_AND_RESERVED_BITS)?;
    profile_tier_level(bits, sub_layers)?;
    let ordered = if bits.take(1)? == 1 { sub_layers } else { 1 };
    for _ in 0..ordered {
        let _buffering_minus_one = bits.unsigned()?;
        let _reordering = bits.unsigned()?;
        let _latency = bits.unsigned()?;
    }
    let max_layer_id = bits.take(6)?;
    let layer_sets = bits.unsigned()?;
    for _ in 0..layer_sets {
        bits.skip(max_layer_id + 1)?;
    }
    Some(match TimingInformation::read(bits)? {
        TimingInformation::Absent => Timing::Absent,
        TimingInformation::Present(ticks) => Timing::Stated(ticks.state_an_hevc_rate()),
    })
}

/// Reads the number of a sequence parameter set and what it says: a description of
/// `Description::Unread` when the set is cut short after its number or FFmpeg refuses it at a
/// field before the colours, and no rate when it cannot be read as far as its timing. `None`
/// when the set is cut short before its number.
fn sequence_set(bits: &mut Bits, base_layer: bool) -> Option<(u32, SequenceSet)> {
    /// The count of sub-layers by which a set of a higher layer says that it takes its format
    /// from the video parameter set, `sps_ext_or_max_sub_layers_minus1` of 7.
    const FORMAT_FROM_THE_VIDEO_PARAMETER_SET: u32 = 8;
    let video_set = bits.take(4)?;
    let sub_layers = bits.take(3)? + 1;
    let format_from_video_set = !base_layer && sub_layers == FORMAT_FROM_THE_VIDEO_PARAMETER_SET;
    let id = if format_from_video_set {
        bits.unsigned()?
    } else {
        let _temporal_id_nesting = bits.take(1)?;
        profile_tier_level(bits, sub_layers).and_then(|()| bits.unsigned())?
    };
    let (description, rate, order) = match description(bits, sub_layers, format_from_video_set) {
        Some((description, true, order)) => {
            (description, stated_rate(bits).unwrap_or(false), Some(order))
        }
        Some((description, false, order)) => (description, false, Some(order)),
        None => (Description::Unread, false, None),
    };
    Some((
        id,
        SequenceSet {
            video_set,
            description,
            rate,
            order,
        },
    ))
}

/// Whether the video usability information of a sequence parameter set states a frame rate,
/// from the fields after the colour description, as `decode_vui` in FFmpeg's
/// `libavcodec/hevc/ps.c` reads them. FFmpeg reads the default display window flag as absent
/// where the 21 bits from it look like the timing fields of an older order, and reads the timing
/// information again from that flag's place where fewer than 66 bits follow the timing flag.
/// `None` when the set is cut short.
fn stated_rate(bits: &mut Bits) -> Option<bool> {
    /// The bits FFmpeg needs left before it takes the default display window flag as one.
    const WINDOW_TEST_BITS: usize = 68;
    /// The 21 bits that make FFmpeg take the default display window flag as absent.
    const OLDER_ORDER: u32 = 0x10_0000;
    /// The bits FFmpeg needs after the timing flag before it reads the timing information there.
    const TIMING_BITS: usize = 66;
    if bits.take(1)? == 1 {
        let _top_field_chroma_location = bits.unsigned()?;
        let _bottom_field_chroma_location = bits.unsigned()?;
    }
    // `neutral_chroma_indication_flag`, `field_seq_flag` and `frame_field_info_present_flag`.
    bits.skip(3)?;
    let before_window = *bits;
    let older_order =
        bits.left_before_stop_bit() >= WINDOW_TEST_BITS && bits.peek(21) == Some(OLDER_ORDER);
    if !older_order && bits.take(1)? == 1 {
        for _display_window_offset in 0..4 {
            bits.unsigned()?;
        }
    }
    let mut after_flag = *bits;
    if after_flag.take(1)? == 1 && after_flag.left_before_stop_bit() < TIMING_BITS {
        *bits = before_window;
    }
    Some(TimingInformation::read(bits)?.states_a_rate(Ticks::state_an_hevc_rate))
}

/// Reads a sequence parameter set after its number as far as its colour description,
/// `seq_parameter_set_rbsp` in HEVC, as `ff_hevc_parse_sps` in FFmpeg's `libavcodec/hevc/ps.c`
/// reads it. A set of a layer above the base layer may take its picture format from the video
/// parameter set, and then leaves out the fields of it. The description comes with whether the
/// set has video usability information, whose rest follows, and with the [`OrderFields`] a slice
/// header needs. `None` when the set is cut short or FFmpeg refuses it at one of these fields.
fn description(
    bits: &mut Bits,
    sub_layers: u32,
    format_from_video_set: bool,
) -> Option<(Description, bool, OrderFields)> {
    /// The chroma format without subsampling, 4:4:4, which is the highest there is.
    const CHROMA_444: u32 = 3;
    /// The widest picture order count FFmpeg reads.
    const MAX_ORDER_COUNT_BITS: u32 = 16;
    /// The most long-term reference pictures FFmpeg reads: `HEVC_MAX_LONG_TERM_REF_PICS`.
    const MAX_LONG_TERM_PICTURES: u32 = 32;
    let mut separate_colour_planes = false;
    if format_from_video_set {
        // FFmpeg refuses a set that names another format than the first.
        if bits.take(1)? == 1 && bits.take(8)? != 0 {
            return None;
        }
    } else {
        let chroma_format = bits.unsigned().filter(|&format| format <= CHROMA_444)?;
        separate_colour_planes = chroma_format == CHROMA_444 && bits.take(1)? == 1;
        let width = u64::from(bits.unsigned()?);
        let height = u64::from(bits.unsigned()?);
        if bits.take(1)? == 1 {
            // FFmpeg drops a set whose conformance window leaves no picture, without an error
            // line (`read_window` in `libavcodec/hevc/ps.c`). Its offsets count in chroma
            // samples: two luma samples across in 4:2:0 and 4:2:2, two down in 4:2:0.
            let (across, down) = match chroma_format {
                1 if !separate_colour_planes => (2, 2),
                2 if !separate_colour_planes => (2, 1),
                _ => (1, 1),
            };
            let mut offset =
                |samples: u64| bits.unsigned().map(|offset| u64::from(offset) * samples);
            let (left, right, top, bottom) = (
                offset(across)?,
                offset(across)?,
                offset(down)?,
                offset(down)?,
            );
            if width <= left + right || height <= top + bottom {
                return None;
            }
        }
        let _luma_depth = bits.unsigned()?;
        let _chroma_depth = bits.unsigned()?;
    }
    let order_count_bits = bits
        .unsigned()
        .map(|bits| bits.saturating_add(4))
        .filter(|&bits| bits <= MAX_ORDER_COUNT_BITS)?;
    if !format_from_video_set {
        let ordering_for_each_sub_layer = bits.take(1)? == 1;
        let ordered = if ordering_for_each_sub_layer {
            sub_layers
        } else {
            1
        };
        for _ in 0..ordered {
            // FFmpeg refuses a set that buffers more pictures than `HEVC_MAX_DPB_SIZE`, or that
            // reorders 16 pictures or more.
            let _buffering_minus_one = bits
                .unsigned()
                .filter(|&buffering_minus_one| buffering_minus_one < MOST_PICTURES_BUFFERED)?;
            let _reordering = bits
                .unsigned()
                .filter(|&reordering| reordering < MOST_PICTURES_BUFFERED)?;
            let _latency = bits.unsigned()?;
        }
    }
    for _block_sizes_and_depths in 0..6 {
        bits.unsigned()?;
    }
    if bits.take(1)? == 1 {
        // FFmpeg refuses a set that takes its scaling lists from another layer.
        if format_from_video_set && bits.take(1)? == 1 {
            return None;
        }
        if bits.take(1)? == 1 {
            skip_scaling_lists(bits)?;
        }
    }
    let _asymmetric_motion_partitions = bits.take(1)?;
    let _sample_adaptive_offset = bits.take(1)?;
    if bits.take(1)? == 1 {
        let _pcm_depths = bits.take(8)?;
        let _pcm_sizes = (bits.unsigned()?, bits.unsigned()?);
        let _pcm_loop_filter_disabled = bits.take(1)?;
    }
    skip_short_term_reference_sets(bits)?;
    if bits.take(1)? == 1 {
        let pictures = bits
            .unsigned()
            .filter(|&pictures| pictures <= MAX_LONG_TERM_PICTURES)?;
        for _ in 0..pictures {
            let _order_count = bits.take(order_count_bits)?;
            let _used = bits.take(1)?;
        }
    }
    let _temporal_motion_vectors = bits.take(1)?;
    let _strong_intra_smoothing = bits.take(1)?;
    let order = OrderFields {
        count_bits: order_count_bits,
        separate_colour_planes,
    };
    if bits.take(1)? == 0 {
        return Some((Description::None, false, order));
    }
    Some((colour_descriptions::signal_type(bits)?, true, order))
}

/// Passes over `profile_tier_level` of a sequence parameter set: the profile and level of the
/// stream, and of each sub-layer that states them.
fn profile_tier_level(bits: &mut Bits, sub_layers: u32) -> Option<()> {
    /// The bits of a profile: its space, tier, number, 32 compatibility flags, 4 flags of the
    /// source, 43 bits of constraints and one more.
    const PROFILE_BITS: u32 = 2 + 1 + 5 + 32 + 4 + 43 + 1;
    const LEVEL_BITS: u32 = 8;
    /// HEVC writes the two flags of each sub-layer for 8 places, the unused ones as zeros.
    const SUB_LAYER_PLACES: u32 = 8;
    bits.skip(PROFILE_BITS + LEVEL_BITS)?;
    let mut present = Vec::new();
    for _ in 1..sub_layers {
        present.push((bits.take(1)? == 1, bits.take(1)? == 1));
    }
    if sub_layers > 1 {
        bits.skip(2 * (SUB_LAYER_PLACES - (sub_layers - 1)))?;
    }
    for (profile, level) in present {
        if profile {
            bits.skip(PROFILE_BITS)?;
        }
        if level {
            bits.skip(LEVEL_BITS)?;
        }
    }
    Some(())
}

/// Passes over `scaling_list_data`, as `scaling_list_data` in FFmpeg's `libavcodec/hevc/ps.c`
/// reads it.
fn skip_scaling_lists(bits: &mut Bits) -> Option<()> {
    /// The values of `scaling_list_dc_coef_minus8` FFmpeg takes; it drops a set with another.
    const DC: std::ops::RangeInclusive<i32> = -7..=247;
    for size in 0..4_u32 {
        let step = if size == 3 { 3 } else { 1 };
        for _matrix in (0..6).step_by(step) {
            if bits.take(1)? == 0 {
                let _copied_from = bits.unsigned()?;
                continue;
            }
            if size > 1 {
                bits.signed().filter(|dc| DC.contains(dc))?;
            }
            for _coefficient in 0..(1_u32 << (4 + 2 * size)).min(64) {
                let _step = bits.signed()?;
            }
        }
    }
    Some(())
}

/// Passes over the short-term reference picture sets of a sequence parameter set,
/// `st_ref_pic_set` in HEVC. A set may be written as a change of the one before, and then it
/// has a flag or two for each picture of that set and one more.
fn skip_short_term_reference_sets(bits: &mut Bits) -> Option<()> {
    /// FFmpeg refuses a set with more pictures before or after the current one:
    /// `HEVC_MAX_REFS` in `libavcodec/hevc/hevc.h`.
    const MOST_PICTURES: u32 = 16;
    /// FFmpeg refuses a set written as a change with more pictures: the size of `used` in
    /// `ff_hevc_decode_short_term_rps`.
    const MOST_CHANGED_PICTURES: u32 = 32;
    /// FFmpeg refuses more sets: `HEVC_MAX_SHORT_TERM_REF_PIC_SETS`.
    const MOST_SETS: u32 = 64;
    let count = bits.unsigned().filter(|&count| count <= MOST_SETS)?;
    let mut pictures_before = 0;
    for index in 0..count {
        let predicted = index > 0 && bits.take(1)? == 1;
        pictures_before = if predicted {
            let _sign = bits.take(1)?;
            let _distance = bits.unsigned()?;
            let mut pictures = 0;
            for _ in 0..=pictures_before {
                let used = bits.take(1)? == 1;
                if used || bits.take(1)? == 1 {
                    pictures += 1;
                }
            }
            if pictures >= MOST_CHANGED_PICTURES {
                return None;
            }
            pictures
        } else {
            let before = bits.unsigned().filter(|&count| count < MOST_PICTURES)?;
            let after = bits.unsigned().filter(|&count| count < MOST_PICTURES)?;
            for _ in 0..before + after {
                let _distance = bits.unsigned()?;
                let _used = bits.take(1)?;
            }
            before + after
        };
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colour_descriptions::from_bits;

    /// The number of a sequence parameter set and its colour description.
    fn sequence_set(bits: &mut Bits, base_layer: bool) -> Option<(u32, Description)> {
        super::sequence_set(bits, base_layer).map(|(id, set)| (id, set.description))
    }

    /// The error of a set without colours and a set with BT.709 below.
    const MIXED: &str = "the sequence parameter sets of the HEVC stream describe the colours in two \
                         ways (narrow range and no colours, then narrow range, primaries 1, \
                         transfer function 1, matrix 1), and FFmpeg can give a frame the colour \
                         tags of another set than its own";

    /// Decodes hex digits into bytes.
    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect()
    }

    /// Sequence parameter sets number 0 as x265 writes them for 64 by 32 pixels: without
    /// colours, and with BT.709. Both have a video signal type of the narrow range.
    fn set_without_colours() -> Vec<u8> {
        bytes("4201010160000003009000000300000300ffa02082165959ae4cae6808000003000800000300c840")
    }

    fn set_with_bt709() -> Vec<u8> {
        bytes(
            "4201010160000003009000000300000300ffa02082165959ae4cae6a020202080000030008000003\
             00c840",
        )
    }

    /// A unit as a layer above the base layer writes it: `nuh_layer_id` 1, whose high bit is
    /// the low bit of the first byte and whose other five bits start the second.
    fn of_layer_one(mut unit: Vec<u8>) -> Vec<u8> {
        unit[1] |= 0b1000;
        unit
    }

    /// A picture parameter set number 0 that names sequence parameter set number 0, cut after
    /// the two numbers.
    fn picture_set() -> Vec<u8> {
        vec![PICTURE_PARAMETER_SET << 1, 1, 0b1100_0000]
    }

    /// The first slice of a picture of type `IDR_W_RADL` that names picture parameter set
    /// number 0, cut after that number.
    fn slice() -> Vec<u8> {
        random_access_slice(19)
    }

    /// The same for a picture of a random access type, whose header has the flag
    /// `no_output_of_prior_pics_flag` before the number.
    fn random_access_slice(kind: u8) -> Vec<u8> {
        vec![kind << 1, 1, 0b1010_0000]
    }

    /// The same for a picture of type `TRAIL_R`, whose header has no flag before the number.
    fn trailing_slice() -> Vec<u8> {
        vec![1 << 1, 1, 0b1100_0000]
    }

    fn with_start_codes(units: &[Vec<u8>]) -> Vec<u8> {
        units
            .iter()
            .flat_map(|unit| [&[0, 0, 0, 1][..], unit.as_slice()].concat())
            .collect()
    }

    /// The message of the error a check gives, or an empty text when it gives none.
    fn message(check: Result<(), Mixed>) -> String {
        check.err().map_or_default(|mixed| mixed.to_string())
    }

    fn sequence_set_of(unit: &[u8]) -> Option<(u32, Description)> {
        sequence_set(
            &mut Bits::new(&without_emulation_prevention(&unit[2..])),
            true,
        )
    }

    #[test]
    fn the_colour_description_of_a_set_is_read() {
        assert_eq!(
            sequence_set_of(&set_without_colours()),
            Some((
                0,
                Description::SignalType {
                    full_range: false,
                    colours: None
                }
            ))
        );
        assert_eq!(
            sequence_set_of(&set_with_bt709()),
            Some((
                0,
                Description::SignalType {
                    full_range: false,
                    colours: Some([1, 1, 1])
                }
            ))
        );
        // Cut short after its number, and before it.
        assert_eq!(
            sequence_set_of(&set_with_bt709()[..20]),
            Some((0, Description::Unread))
        );
        assert_eq!(sequence_set_of(&set_with_bt709()[..10]), None);
    }

    #[test]
    fn a_set_of_a_higher_layer_that_takes_its_format_from_the_video_parameter_set_is_read() {
        // Video parameter set 0, sub-layers 8, set number 0, no new format, 8 bits of picture
        // order count, six sizes and depths of 0, no scaling lists, motion partitions, offsets
        // or PCM, no short-term or long-term sets, no motion vectors from before or smoothing,
        // and the start of the usability information: no aspect ratio or overscan, a video
        // signal type of the narrow range with BT.709.
        let start = "0000 111 1 0 00101 111111 0 0 0 0 1 0 0 0 1 0 0 1 101 0 1";
        let bt709 = "00000001 00000001 00000001";
        let with_bt709 = Description::SignalType {
            full_range: false,
            colours: Some([1, 1, 1]),
        };
        let set = from_bits(&format!("{start} {bt709}"));
        assert_eq!(
            sequence_set(&mut Bits::new(&set), false),
            Some((0, with_bt709))
        );
        // A set that names another format of the video parameter set than the first, which
        // FFmpeg refuses.
        let other_format = "0000 111 1 1 00000001 00101 111111 0 0 0 0 1 0 0 0 1 0 0 1 101 0 1";
        let set = from_bits(&format!("{other_format} {bt709}"));
        assert_eq!(
            sequence_set(&mut Bits::new(&set), false),
            Some((0, Description::Unread))
        );
    }

    #[test]
    fn units_ffmpeg_passes_over_change_nothing() {
        let configuration = with_start_codes(&[set_without_colours(), picture_set()]);
        let mut descriptions = ColourDescriptions::new(&configuration);
        assert_eq!(
            message(descriptions.packet(&with_start_codes(&[slice()]))),
            ""
        );
        let mut forbidden = set_with_bt709();
        forbidden[0] |= 0x80;
        let mut no_temporal_id = set_with_bt709();
        no_temporal_id[1] &= !0b111;
        let mut layer_63 = set_with_bt709();
        layer_63[0] |= 1;
        layer_63[1] |= 0b1111_1000;
        let packet = with_start_codes(&[forbidden, no_temporal_id, layer_63, slice()]);
        assert_eq!(message(descriptions.packet(&packet)), "");
    }

    #[test]
    fn sets_that_describe_the_colours_differently_are_found_when_a_slice_uses_them() {
        let configuration = with_start_codes(&[set_without_colours(), picture_set()]);
        let mut descriptions = ColourDescriptions::new(&configuration);
        assert_eq!(
            message(descriptions.packet(&with_start_codes(&[slice()]))),
            ""
        );
        // A new set alone changes nothing until a slice uses it.
        assert_eq!(
            message(descriptions.packet(&with_start_codes(&[set_with_bt709()]))),
            ""
        );
        assert_eq!(
            message(descriptions.packet(&with_start_codes(&[trailing_slice()]))),
            MIXED
        );
    }

    /// A prefix SEI unit with a message that says HLG.
    fn hlg_message() -> Vec<u8> {
        vec![PREFIX_SEI << 1, 1, 147, 1, 18, 0x80]
    }

    /// The error of a coded video sequence without the HLG message after one with it.
    const MISSING: alternative_transfer::Mixed = alternative_transfer::Mixed::Missing {
        codec: "HEVC",
        value: 18,
    };

    /// The places of pictures given as their kind, temporal layer, whether they start a coded
    /// video sequence, and the bits of their slice header after the picture parameter set
    /// number. `output_flag` and `extra_bits` are the fields of the picture parameter set.
    fn places(
        pictures: &[(u8, u8, bool, &str)],
        (output_flag, extra_bits): (bool, u32),
        order: OrderFields,
    ) -> Vec<Vec<i64>> {
        let mut descriptions = ColourDescriptions::new(&[]);
        for &(kind, temporal_id, starts, header) in pictures {
            let unit = Unit {
                kind,
                temporal_id,
                starts,
            };
            let header = from_bits(header);
            let slice_fields = Some((output_flag, extra_bits));
            descriptions.take_place(unit, slice_fields, Some(order), &mut Bits::new(&header));
        }
        descriptions.display_order.places()
    }

    /// The types of trailing pictures that later pictures of their layer do not and do depend on.
    const TRAIL_N: u8 = 0;
    const TRAIL_R: u8 = 1;

    /// A count of 4 bits, with the colour planes coded together.
    const FOUR_BITS: OrderFields = OrderFields {
        count_bits: 4,
        separate_colour_planes: false,
    };

    #[test]
    fn a_picture_that_is_not_output_keeps_its_place() {
        // slice_type 0 as "1", pic_output_flag, then the low bits of the count.
        let pictures = [
            (IDR_W_RADL, 0, true, "1 1"),
            (TRAIL_R, 0, false, "1 0 0100"),
            (TRAIL_N, 0, false, "1 1 0010"),
        ];
        assert_eq!(places(&pictures, (true, 0), FOUR_BITS), [[0, 4, 2]]);
    }

    #[test]
    fn a_leading_picture_counts_only_after_a_random_access_picture_inside_a_sequence() {
        let pictures = [
            (CRA_NUT, 0, true, "1 0100"),
            // FFmpeg does not decode it: it rests on a picture before the sequence.
            (RASL_N, 0, false, "1 0010"),
            (TRAIL_R, 0, false, "1 1000"),
            (CRA_NUT, 0, false, "1 1100"),
            (RASL_N, 0, false, "1 1010"),
        ];
        assert_eq!(places(&pictures, (false, 0), FOUR_BITS), [[4, 8, 12, 10]]);
    }

    #[test]
    fn the_extra_bits_and_the_colour_plane_come_before_the_count() {
        let order = OrderFields {
            count_bits: 4,
            separate_colour_planes: true,
        };
        // Two extra bits, slice_type, colour_plane_id, then the low bits of the count.
        let pictures = [
            (IDR_W_RADL, 0, true, "11 1 01"),
            (TRAIL_R, 0, false, "11 1 01 0110"),
        ];
        assert_eq!(places(&pictures, (false, 2), order), [[0, 6]]);
    }

    #[test]
    fn a_clean_random_access_picture_starts_a_sequence_after_an_end() {
        let clean = random_access_slice(CRA_NUT);
        for end in [END_OF_SEQUENCE, END_OF_STREAM] {
            let configuration = with_start_codes(&[set_without_colours(), picture_set()]);
            let mut descriptions = ColourDescriptions::new(&configuration);
            // Within a sequence the picture needs no message.
            for packet in [vec![hlg_message(), slice()], vec![clean.clone()]] {
                descriptions.packet(&with_start_codes(&packet)).unwrap();
            }
            assert_eq!(descriptions.transfers(), Ok(()));
            let packet = with_start_codes(&[vec![end << 1, 1], clean.clone()]);
            descriptions.packet(&packet).unwrap();
            assert_eq!(descriptions.transfers(), Err(MISSING));
        }
    }

    const TRAIL: &str = "1 1 011 1 00000100 1";
    const NOT_SHOWN: &str = "1 1 011 0 00000100 1";
    /// The start of the header of a random access picture has one flag more.
    const RANDOM_ACCESS: &str = "1 0 1 011 1 00000100 1";
    const NO_OUTPUT_BEFORE: &str = "1 1 1 011 1 00000100 1";

    /// Reads packets of units, given as their type and the bits after the unit's header. The
    /// picture parameter set says that each slice header holds `pic_output_flag`.
    fn read(packets: &[&[(u8, &str)]]) -> ColourDescriptions {
        let picture_set = [
            vec![PICTURE_PARAMETER_SET << 1, 1],
            from_bits("1 1 0 1 000 1"),
        ]
        .concat();
        let configuration = with_start_codes(&[set_without_colours(), picture_set]);
        let mut descriptions = ColourDescriptions::new(&configuration);
        for packet in packets {
            let units: Vec<Vec<u8>> = packet
                .iter()
                .map(|&(kind, bits)| [vec![kind << 1, 1], from_bits(bits)].concat())
                .collect();
            descriptions.packet(&with_start_codes(&units)).unwrap();
        }
        descriptions
    }

    /// What counts as dropped of the packets [`read`], once the frames of the packets `returned`
    /// have come back.
    fn dropped(packets: &[&[(u8, &str)]], returned: &[u64]) -> (u64, u64) {
        let mut descriptions = read(packets);
        for &packet in returned {
            descriptions.sequence_starts().returned(packet);
        }
        let dropped = descriptions.dropped_at_a_sequence_start();
        (dropped.pictures, dropped.places)
    }

    #[test]
    fn an_idr_picture_that_discards_the_waiting_pictures_drops_those_that_are_shown() {
        let packets: [&[(u8, &str)]; 4] = [
            &[(IDR_W_RADL, RANDOM_ACCESS)],
            &[(TRAIL_R, TRAIL)],
            &[(TRAIL_R, NOT_SHOWN)],
            &[(IDR_W_RADL, NO_OUTPUT_BEFORE)],
        ];
        assert_eq!(dropped(&packets, &[1, 4]), (1, 1));
        assert_eq!(dropped(&packets, &[1, 2, 4]), (0, 0));
    }

    #[test]
    fn a_skipped_leading_picture_that_is_not_shown_is_not_dropped() {
        let packets: [&[(u8, &str)]; 4] = [
            &[(IDR_W_RADL, RANDOM_ACCESS)],
            &[(BLA_W_LP, RANDOM_ACCESS)],
            &[(RASL_N, NOT_SHOWN)],
            &[(RASL_R, TRAIL)],
        ];
        assert_eq!(dropped(&packets, &[1, 2]), (1, 1));
        // At the start of the stream they belong to the pictures left out there.
        assert_eq!(dropped(&packets[1..], &[1]), (0, 0));
    }

    #[test]
    fn an_end_of_a_sequence_counts_where_ffmpeg_takes_it_for_one() {
        const DELIMITER: (u8, &str) = (35, "010 1");
        let idr: &[(u8, &str)] = &[(IDR_W_RADL, RANDOM_ACCESS)];
        let clean = (CRA_NUT, RANDOM_ACCESS);
        let leading: &[(u8, &str)] = &[(RASL_N, TRAIL)];
        for end in [(END_OF_SEQUENCE, ""), (END_OF_STREAM, "")] {
            // At the start of the packet, or behind the picture of the packet before.
            assert_eq!(
                dropped(&[idr, &[end, DELIMITER, clean], leading], &[1, 2]),
                (1, 1)
            );
            let ended = [idr[0], end];
            assert_eq!(dropped(&[&ended, &[clean], leading], &[1, 2]), (1, 1));
            // Behind another unit it counts for the next packet, which has no such picture.
            let behind: &[(u8, &str)] = &[DELIMITER, end, clean];
            assert_eq!(dropped(&[idr, behind, leading], &[1, 3, 2]), (0, 0));
            // A packet that holds the end alone counts for itself.
            assert_eq!(
                dropped(&[idr, &[end], &[clean], leading], &[1, 4, 3]),
                (0, 0)
            );
        }
    }

    /// Whether the frames of the packets `returned` come back in the order the packets [`read`]
    /// show them in.
    fn order_of(packets: &[&[(u8, &str)]], returned: &[u64]) -> Result<(), Misplaced> {
        let mut descriptions = read(packets);
        returned
            .iter()
            .try_for_each(|&packet| descriptions.returned(packet))
    }

    #[test]
    fn frames_are_held_against_the_picture_order_counts() {
        // The low 8 bits of the count come after `pic_output_flag`. They are 44 for the count 300.
        let packets: [&[(u8, &str)]; 4] = [
            &[(IDR_W_RADL, RANDOM_ACCESS)],
            &[(TRAIL_R, "1 1 011 1 01100100 1")],
            &[(TRAIL_R, "1 1 011 1 11001000 1")],
            &[(TRAIL_R, "1 1 011 1 00101100 1")],
        ];
        assert_eq!(order_of(&packets, &[1, 2, 3, 4]), Ok(()));
        assert_eq!(order_of(&packets, &[1, 2, 4, 3]), Err(Misplaced::TooLate));
    }

    #[test]
    fn a_leading_picture_with_a_count_below_0_is_shown_before_the_idr_picture() {
        // The low 8 bits of the counts -2 and -1.
        let packets: [&[(u8, &str)]; 3] = [
            &[(IDR_W_RADL, RANDOM_ACCESS)],
            &[(RADL_N, "1 1 011 1 11111110 1")],
            &[(RADL_N, "1 1 011 1 11111111 1")],
        ];
        assert_eq!(order_of(&packets, &[2, 3, 1]), Ok(()));
        assert_eq!(order_of(&packets, &[1, 2]), Err(Misplaced::TooLate));
    }

    #[test]
    fn a_frame_without_a_picture_order_count_has_no_known_place() {
        let packets: [&[(u8, &str)]; 3] = [
            &[(IDR_W_RADL, RANDOM_ACCESS)],
            // A picture that is not shown, so no frame of it is awaited.
            &[(TRAIL_R, NOT_SHOWN)],
            // A header that ends before the 8 bits of the count.
            &[(TRAIL_R, "1 1 011 1")],
        ];
        assert_eq!(order_of(&packets, &[1]), Ok(()));
        assert_eq!(order_of(&packets, &[1, 2]), Err(Misplaced::Unread));
        assert_eq!(order_of(&packets, &[1, 3]), Err(Misplaced::Unread));
    }

    #[test]
    fn a_count_that_falls_without_the_end_of_a_sequence_is_out_of_order() {
        // Two recordings joined at a clean random access picture with the counts 40 and 4.
        let joined: [&[(u8, &str)]; 3] = [
            &[(IDR_W_RADL, RANDOM_ACCESS)],
            &[(TRAIL_R, "1 1 011 1 00101000 1")],
            &[(CRA_NUT, RANDOM_ACCESS)],
        ];
        assert_eq!(order_of(&joined, &[1, 2, 3]), Err(Misplaced::TooLate));
        let ended = [joined[0], joined[1], &[(END_OF_SEQUENCE, ""), joined[2][0]]];
        assert_eq!(order_of(&ended, &[1, 2, 3]), Ok(()));
    }

    #[test]
    fn a_new_configuration_without_the_message_counts_for_no_sequence() {
        let sets = [set_without_colours(), picture_set()];
        let mut descriptions =
            ColourDescriptions::new(&with_start_codes(&[&sets[..], &[hlg_message()]].concat()));
        descriptions.packet(&with_start_codes(&[slice()])).unwrap();
        assert_eq!(descriptions.transfers(), Ok(()));
        descriptions.configure(&with_start_codes(&sets));
        descriptions.packet(&with_start_codes(&[slice()])).unwrap();
        assert_eq!(descriptions.transfers(), Err(MISSING));
    }

    #[test]
    fn the_sets_of_a_configuration_record_and_of_packets_with_lengths_are_read() {
        let set = set_without_colours();
        let picture_set = picture_set();
        // 21 bytes of the record's head, lengths of four bytes, two arrays of one unit each.
        let record = [
            vec![1],
            vec![0; 20],
            vec![
                0b11,
                2,
                SEQUENCE_PARAMETER_SET,
                0,
                1,
                0,
                u8::try_from(set.len()).unwrap(),
            ],
            set,
            vec![
                PICTURE_PARAMETER_SET,
                0,
                1,
                0,
                u8::try_from(picture_set.len()).unwrap(),
            ],
            picture_set,
        ]
        .concat();
        let mut descriptions = ColourDescriptions::new(&record);
        let with_length = |unit: Vec<u8>| {
            let length = u32::try_from(unit.len()).unwrap().to_be_bytes();
            [&length[..], &unit].concat()
        };
        assert_eq!(message(descriptions.packet(&with_length(slice()))), "");
        let packet = [with_length(set_with_bt709()), with_length(slice())].concat();
        assert_eq!(message(descriptions.packet(&packet)), MIXED);
    }

    #[test]
    fn a_set_of_another_layer_counts_where_it_replaces_one_the_base_layer_uses() {
        let configuration = with_start_codes(&[set_without_colours(), picture_set()]);
        let mut descriptions = ColourDescriptions::new(&configuration);
        assert_eq!(
            message(descriptions.packet(&with_start_codes(&[slice()]))),
            ""
        );
        let packet = with_start_codes(&[of_layer_one(set_with_bt709()), slice()]);
        assert_eq!(message(descriptions.packet(&packet)), MIXED);
    }

    #[test]
    fn the_slices_of_other_layers_are_passed_over() {
        let configuration = with_start_codes(&[set_without_colours(), picture_set()]);
        let mut descriptions = ColourDescriptions::new(&configuration);
        // The layer above has its own sets under the same numbers, and FFmpeg keeps them in
        // one list, so they come after the slice of the base layer.
        let packet = with_start_codes(&[
            slice(),
            of_layer_one(set_with_bt709()),
            of_layer_one(picture_set()),
            of_layer_one(slice()),
        ]);
        assert_eq!(message(descriptions.packet(&packet)), "");
    }

    /// A sequence parameter set of the base layer, number 0, written bit by bit: one sub-layer,
    /// zeros for its profile and level, 4:2:0 of 8 by 8 pixels with the conformance window
    /// given, 8 bits, 8 bits of picture order count, the buffering, reordering and latency
    /// given, six sizes and depths of 0, the scaling lists given, nothing else up to a video
    /// signal type of the narrow range with BT.709.
    fn base_set(window: &str, ordering: &str, scaling_lists: &str) -> Vec<u8> {
        let profile_and_level = "0".repeat(96);
        let bits = format!(
            "0000 000 1 {profile_and_level} 1 010 0001001 0001001 {window} 1 1 00101 0 \
             {ordering} 111111 {scaling_lists} 0 0 0 1 0 0 0 1 0 0 1 101 0 1 00000001 00000001 \
             00000001"
        );
        from_bits(&bits)
    }

    const WITH_BT709: Description = Description::SignalType {
        full_range: false,
        colours: Some([1, 1, 1]),
    };

    #[test]
    fn a_set_ffmpeg_refuses_for_its_buffer_counts_is_one_seizurecheck_cannot_read() {
        let description = |ordering: &str| {
            sequence_set(&mut Bits::new(&base_set("0", ordering, "0")), true).map(|(_, read)| read)
        };
        // 16 pictures buffered and 15 reordered: ue(15) and ue(15), then a latency of ue(0).
        assert_eq!(description("000010000 000010000 1"), Some(WITH_BT709));
        // 17 pictures buffered: ue(16).
        assert_eq!(
            description("000010001 000010000 1"),
            Some(Description::Unread)
        );
        // 16 pictures reordered: ue(16).
        assert_eq!(
            description("000010000 000010001 1"),
            Some(Description::Unread)
        );
    }

    #[test]
    fn a_set_ffmpeg_refuses_for_a_scaling_list_value_is_one_seizurecheck_cannot_read() {
        // Scaling lists on and written out: the twelve lists of the two smaller sizes copied
        // from their defaults, the first list of the third size written with its DC value and
        // 64 steps of 0, and the five others and the two of the largest size copied.
        let copied = "01 ".repeat(12);
        let rest = "01 ".repeat(7);
        let steps = "1".repeat(64);
        let description = |dc: &str| {
            let lists = format!("1 1 {copied} 1 {dc} {steps} {rest}");
            sequence_set(&mut Bits::new(&base_set("0", "1 1 1", &lists)), true)
                .map(|(_, read)| read)
        };
        // `scaling_list_dc_coef_minus8` of 247, which is se(247) = ue(493), and of 248,
        // se(248) = ue(495).
        assert_eq!(description("00000000111101110"), Some(WITH_BT709));
        assert_eq!(description("00000000111110000"), Some(Description::Unread));
        // And of -7, se(-7) = ue(14), and of -8, se(-8) = ue(16).
        assert_eq!(description("0001111"), Some(WITH_BT709));
        assert_eq!(description("000010001"), Some(Description::Unread));
    }

    #[test]
    fn a_set_ffmpeg_drops_for_its_conformance_window_is_one_seizurecheck_cannot_read() {
        let description = |window: &str| {
            sequence_set(&mut Bits::new(&base_set(window, "1 1 1", "0")), true)
                .map(|(_, read)| read)
        };
        // Offsets of 1 and 2 chroma samples across leave 2 of the 8 luma columns, and 1 and 2
        // down leave 2 of the 8 rows.
        assert_eq!(description("1 010 011 010 011"), Some(WITH_BT709));
        // Offsets of 2 and 2 across leave none.
        assert_eq!(description("1 011 011 1 1"), Some(Description::Unread));
        // Offsets of 2 and 2 down leave none.
        assert_eq!(description("1 1 1 011 011"), Some(Description::Unread));
    }

    #[test]
    fn a_configuration_with_start_codes_after_a_record_brings_back_start_codes() {
        let set = set_without_colours();
        let record = [
            vec![1],
            vec![0; 20],
            vec![
                0b11,
                1,
                SEQUENCE_PARAMETER_SET,
                0,
                1,
                0,
                u8::try_from(set.len()).unwrap(),
            ],
            set,
        ]
        .concat();
        let mut descriptions = ColourDescriptions::new(&record);
        descriptions.configure(&with_start_codes(&[set_without_colours(), picture_set()]));
        assert_eq!(
            message(descriptions.packet(&with_start_codes(&[slice()]))),
            ""
        );
        let packet = with_start_codes(&[set_with_bt709(), slice()]);
        assert_eq!(message(descriptions.packet(&packet)), MIXED);
    }

    /// The video parameter set x265 writes, without timing information, and its sequence
    /// parameter sets for 64 by 32 pixels at 50 frames per second, with timing information in
    /// the video usability information and without.
    const X265_VIDEO_SET: &str = "40010c01ffff0160000003009000000300000300ff959809";
    const X265_SET_AT_50: &str = "4201010160000003009000000300000300ffa02082165959ae4cae68080000\
                                  030008000003019040";
    const X265_SET_WITHOUT_RATE: &str =
        "4201010160000003009000000300000300ffa02082165959ae4cae680080";

    /// A tick without a long run of zeros, which a stream would have to break up with emulation
    /// prevention bytes.
    const UNITS_IN_TICK: u32 = 0x0101_0101;

    /// A video parameter set number 0 with one sub-layer and timing information of a tick of
    /// `units` and 50 frames per second.
    fn timed_video_set(units: u32) -> Vec<u8> {
        let bits = format!(
            "0000 1 1 000000 000 1 {} {} 1 1 1 1 000000 1 1 {units:032b} {:032b} 0 0",
            "1".repeat(16),
            "0".repeat(96),
            50 * UNITS_IN_TICK,
        );
        [vec![VIDEO_PARAMETER_SET << 1, 1], from_bits(&bits)].concat()
    }

    fn video_timing(unit: &[u8]) -> Timing {
        let payload = without_emulation_prevention(&unit[2..]);
        let mut bits = Bits::new(&payload);
        assert_eq!(bits.take(4), Some(0));
        video_set_timing(&mut bits)
    }

    fn set_rate(unit: &[u8]) -> Option<bool> {
        super::sequence_set(
            &mut Bits::new(&without_emulation_prevention(&unit[2..])),
            true,
        )
        .map(|(_, set)| set.rate)
    }

    #[test]
    fn whether_the_sets_state_a_frame_rate_is_read() {
        assert_eq!(video_timing(&bytes(X265_VIDEO_SET)), Timing::Absent);
        assert_eq!(
            video_timing(&timed_video_set(UNITS_IN_TICK)),
            Timing::Stated(true)
        );
        assert_eq!(video_timing(&timed_video_set(0)), Timing::Stated(false));
        assert_eq!(set_rate(&bytes(X265_SET_AT_50)), Some(true));
        assert_eq!(set_rate(&bytes(X265_SET_WITHOUT_RATE)), Some(false));
        // Cut inside the timing information: FFmpeg reads it again from the place of the default
        // display window flag, which is 0.
        let set = bytes(X265_SET_AT_50);
        assert_eq!(set_rate(&set[..set.len() - 3]), Some(false));
        // Cut so that the ticks can be read, with fewer than 66 bits after the timing flag:
        // FFmpeg still reads the timing information again from the place of the window flag.
        assert_eq!(set_rate(&set[..set.len() - 1]), Some(false));
    }

    #[test]
    fn a_display_window_that_looks_like_timing_information_of_the_older_order_is_read_as_it() {
        // From the default display window flag on: a one and the 20 zeros that start a tick of
        // 0x101, then a time scale of 50 frames per second and `trailing`.
        let rate = |trailing: &str| {
            let bits = format!("0 000 1 {:032b} {:032b} {trailing}", 0x101, 50 * 0x101);
            stated_rate(&mut Bits::new(&from_bits(&bits)))
        };
        // With 68 bits left from the flag, FFmpeg reads the flag as absent and the one as the
        // timing flag.
        assert_eq!(rate("000"), Some(true));
        // With 67, it reads a window and then a timing flag with fewer than 66 bits after it, so
        // it reads the timing information again from the place of the window flag.
        assert_eq!(rate("00"), Some(true));
        // With a time scale of 0 the window test still holds, and there is no rate.
        let bits = format!("0 000 1 {:032b} {:032b} 000", 0x101, 0);
        assert_eq!(stated_rate(&mut Bits::new(&from_bits(&bits))), Some(false));
    }

    #[test]
    fn the_rate_of_the_video_set_counts_where_it_has_timing_information() {
        let rates = |video_set: Vec<u8>, sequence_set: &str| {
            let mut descriptions = ColourDescriptions::new(&[]);
            let stream =
                with_start_codes(&[video_set, bytes(sequence_set), picture_set(), slice()]);
            let _ = descriptions.packet(&stream);
            descriptions.rates().is_ok()
        };
        assert!(rates(bytes(X265_VIDEO_SET), X265_SET_AT_50));
        assert!(!rates(bytes(X265_VIDEO_SET), X265_SET_WITHOUT_RATE));
        assert!(rates(timed_video_set(UNITS_IN_TICK), X265_SET_WITHOUT_RATE));
        // FFmpeg takes the video parameter set's timing information, and no rate from a tick
        // beyond a signed 32-bit number, where the sequence parameter set states one. A tick of 0
        // would be a run of zeros the start codes cut.
        assert!(!rates(timed_video_set(0x8101_0101), X265_SET_AT_50));
    }

    #[test]
    fn a_set_without_a_frame_rate_counts_only_once_a_slice_reaches_it() {
        let mut descriptions = ColourDescriptions::new(&[]);
        let sets = with_start_codes(&[
            bytes(X265_VIDEO_SET),
            bytes(X265_SET_WITHOUT_RATE),
            picture_set(),
        ]);
        let _ = descriptions.packet(&sets);
        assert!(descriptions.rates().is_ok());
        let _ = descriptions.packet(&with_start_codes(&[slice()]));
        assert!(descriptions.rates().is_err());
    }
}
