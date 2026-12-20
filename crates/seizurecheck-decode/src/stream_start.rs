//! Where decoding starts in an H.264 or HEVC stream that a recording cut out of a longer stream,
//! as every capture of a broadcast is. Why:
//! `docs/adr/0443-an-h264-or-hevc-recording-that-starts-inside-a-stream-is-analysed-from-its-first-random-access-picture.md`.
//!
//! Decoding can start at a random access picture whose parameter sets the decoder holds. In
//! H.264 that is an IDR picture, or a picture of I slices alone whose access unit carries a
//! recovery point message with a recovery frame count of 0 and the exact match flag before its
//! first slice: the message says that the pictures from this one on are shown whole when decoding
//! starts here, as a decode from an earlier IDR picture shows them (ITU-T H.264 D.2.8). In HEVC it
//! is an intra random access point picture: a broken link access, IDR or clean random access
//! picture of the types FFmpeg decodes (ITU-T H.265 7.4.2.2, Table 7-1). The decoder holds a set
//! when it came in the decoder configuration, in a packet sent before, or in the same packet
//! before the slice.
//!
//! When the first picture of the stream is such a picture, every packet is sent, as before. When
//! it is not, the stream starts inside a longer one, and every packet from the first picture up
//! to the packet of the first random access picture is left out: the decoder and the readers of
//! [`crate::h264`] and [`crate::hevc`] never get it. A packet before the first picture that holds
//! none, such as one with parameter sets alone, is sent.

use std::collections::{BTreeMap, BTreeSet};

use crate::alternative_transfer;
use crate::h264::{self, Bits, split_at_start_codes, split_length, units};
use crate::hevc;

/// The codecs whose start is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Codec {
    H264,
    Hevc,
}

/// The picture decoding starts at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    /// An IDR picture, which no picture after it in decoding order depends past.
    Idr,
    /// An H.264 I picture after a recovery point message with a recovery frame count of 0 and the
    /// exact match flag.
    RecoveryPoint,
    /// An HEVC clean random access or broken link access picture, whose skipped leading pictures
    /// FFmpeg does not decode.
    RandomAccess,
}

/// What becomes of a packet read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Packet {
    /// The packet goes to the readers and the decoder.
    Send,
    /// The packet holds the picture decoding starts at, and goes on as one that is sent.
    Start(Start),
    /// The packet lies before the first random access picture of a stream that starts inside a
    /// longer one, and nothing reads it.
    LeaveOut,
    /// From the first random access picture of a stream that starts inside a longer one on, the
    /// packet holds a picture that names a parameter set which the decoder may hold in another
    /// form than the stream means there.
    Doubtful,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// No packet held the first slice of a picture yet.
    Before,
    /// The first picture was not one decoding can start at, and this many packets were left out.
    LeavingOut(u64),
    /// Decoding started after this many packets were left out.
    Started { left_out: u64, at: Start },
}

/// How sure seizurecheck is that the decoder holds a parameter set in the form the stream means.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Standing {
    /// A configuration record of the container, a configuration a packet carries, or a packet
    /// sent or left out carried the set in this form.
    #[default]
    Sure,
    /// Only a configuration with start codes carried it. FFmpeg makes such a configuration while
    /// it opens a file, from the first packets that carry sets, which can lie after the first
    /// random access picture.
    Unsure,
    /// A packet left out carried another form of the set, which the decoder never got.
    Changed,
}

/// The level of a parameter set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Video,
    Sequence,
    Picture,
}

/// A parameter set the decoder holds.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Held {
    /// The set of the level above that it names: the HEVC video parameter set of a sequence set,
    /// the sequence set of a picture set, and 0 otherwise.
    names: u32,
    /// The bytes of its unit that say what it is.
    unit: Vec<u8>,
    /// The bytes of the set it names as the decoder held it when it took this one, if it held it.
    /// FFmpeg's H.264 decoder keeps a picture set with that sequence set even after another form
    /// of the sequence set comes (`ff_h264_decode_picture_parameter_set` in
    /// `libavcodec/h264_ps.c`), and its HEVC decoder drops the sets that name a set that changes
    /// (`remove_sps` in `libavcodec/hevc/ps.c`).
    bound: Option<Vec<u8>>,
    standing: Standing,
}

/// The parameter sets the decoder holds, by level and number.
#[derive(Clone, Debug, Default)]
struct Sets {
    video: BTreeMap<u32, Held>,
    sequence: BTreeMap<u32, Held>,
    picture: BTreeMap<u32, Held>,
    /// The standing a set read now gets.
    incoming: Standing,
    /// The sets read since the last packet, in order.
    read: Vec<(Level, u32)>,
    /// Whether the packet read comes before any picture, so that an IDR picture in it starts the
    /// stream as a whole.
    before: bool,
}

impl Sets {
    fn level(&self, level: Level) -> &BTreeMap<u32, Held> {
        match level {
            Level::Video => &self.video,
            Level::Sequence => &self.sequence,
            Level::Picture => &self.picture,
        }
    }

    fn level_mut(&mut self, level: Level) -> &mut BTreeMap<u32, Held> {
        match level {
            Level::Video => &mut self.video,
            Level::Sequence => &mut self.sequence,
            Level::Picture => &mut self.picture,
        }
    }

    /// The level above `level`, whose sets a set of `level` names.
    fn above(&self, level: Level) -> Option<&BTreeMap<u32, Held>> {
        match level {
            Level::Video => None,
            Level::Sequence => Some(&self.video),
            Level::Picture => Some(&self.sequence),
        }
    }

    /// Takes a parameter set the decoder gets with the packet read.
    fn insert(&mut self, level: Level, id: u32, names: u32, unit: &[u8]) {
        let bound = self
            .above(level)
            .and_then(|above| above.get(&names))
            .map(|named| named.unit.clone());
        let held = Held {
            names,
            unit: set_bytes(unit),
            bound,
            standing: self.incoming,
        };
        self.level_mut(level).insert(id, held);
        self.read.push((level, id));
    }

    /// The picture parameter set `picture` and the sets it reaches, each with its level, or
    /// `None` where the decoder holds one of them in no form.
    fn chain(&self, codec: Codec, picture: u32) -> Option<Vec<(Level, &Held)>> {
        let picture = self.picture.get(&picture)?;
        let sequence = self.sequence.get(&picture.names)?;
        Some(match codec {
            Codec::H264 => vec![(Level::Picture, picture), (Level::Sequence, sequence)],
            Codec::Hevc => vec![
                (Level::Picture, picture),
                (Level::Sequence, sequence),
                (Level::Video, self.video.get(&sequence.names)?),
            ],
        })
    }

    /// Whether the decoder took `held`, of `level`, with the form of the set it names that it
    /// holds now.
    fn bound_to_the_held(&self, level: Level, held: &Held) -> bool {
        let named = self
            .above(level)
            .and_then(|above| above.get(&held.names))
            .map(|named| &named.unit);
        named == held.bound.as_ref()
    }

    /// Whether the decoder holds `held`, of `level`, surely in the form the stream means, or
    /// also, where `unsure` holds, in a form only a configuration with start codes carried.
    fn holds(&self, level: Level, held: &Held, unsure: bool) -> bool {
        let standing =
            held.standing == Standing::Sure || (unsure && held.standing == Standing::Unsure);
        standing && self.bound_to_the_held(level, held)
    }

    /// Whether the decoder holds the picture parameter set `picture` and every set it reaches,
    /// each surely in the form the stream means. An IDR picture that starts the stream as a whole
    /// may also start with sets that only a configuration with start codes carried, as FFmpeg
    /// would decode it without seizurecheck.
    fn reach(&self, codec: Codec, picture: u32, idr: bool) -> bool {
        let unsure = self.before && idr;
        self.chain(codec, picture).is_some_and(|chain| {
            chain
                .iter()
                .all(|&(level, held)| self.holds(level, held, unsure))
        })
    }

    /// Whether the decoder holds the picture parameter set `picture` and the sets it reaches, one
    /// of them in a form the stream may not mean.
    fn doubtful(&self, codec: Codec, picture: u32) -> bool {
        self.chain(codec, picture).is_some_and(|chain| {
            chain
                .iter()
                .any(|&(level, held)| !self.holds(level, held, false))
        })
    }

    /// Takes an HEVC parameter set as FFmpeg's HEVC decoder does: another form of a video or
    /// sequence set drops the sets that name it, and theirs in turn (`remove_vps` and
    /// `remove_sps` in `libavcodec/hevc/ps.c`). A set the same as the one held changes nothing.
    fn insert_hevc(&mut self, level: Level, id: u32, names: u32, unit: &[u8]) {
        let unit_bytes = set_bytes(unit);
        let same = self
            .level(level)
            .get(&id)
            .is_some_and(|held| held.names == names && held.unit == unit_bytes);
        if !same {
            self.drop_naming(level, id);
        }
        self.insert(level, id, names, unit);
    }

    /// Drops the sets that name set `id` of `level`, and the sets that name those.
    fn drop_naming(&mut self, level: Level, id: u32) {
        let below = match level {
            Level::Video => Level::Sequence,
            Level::Sequence => Level::Picture,
            Level::Picture => return,
        };
        let naming: Vec<u32> = self
            .level(below)
            .iter()
            .filter(|(_, held)| held.names == id)
            .map(|(&below_id, _)| below_id)
            .collect();
        for below_id in naming {
            self.drop_naming(below, below_id);
            self.level_mut(below).remove(&below_id);
        }
    }

    /// Follows the sets a packet left out carried, which `seen` read: where it carried a set
    /// the decoder holds in the same form, the stream means that form, and where it carried
    /// another form, the decoder keeps the old one, which the stream no longer means.
    fn follow_left_out(&mut self, seen: &Self) {
        for &(level, id) in &seen.read {
            let Some(other) = seen.level(level).get(&id) else {
                continue;
            };
            if let Some(held) = self.level_mut(level).get_mut(&id) {
                held.standing = if held.names == other.names && held.unit == other.unit {
                    Standing::Sure
                } else {
                    Standing::Changed
                };
            }
        }
    }
}

/// The bytes of a parameter set's unit that say what it is: the zero bytes after its end belong to
/// the next start code.
fn set_bytes(unit: &[u8]) -> Vec<u8> {
    let end = unit
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |last| last + 1);
    unit[..end].to_vec()
}

/// Follows the start of one H.264 or HEVC stream, packet after packet.
#[derive(Debug)]
pub(crate) struct StreamStart {
    codec: Codec,
    /// The size of the length before each unit of a packet, or 0 when the units follow start
    /// codes.
    length_size: usize,
    /// Whether the last packet's units followed lengths. FFmpeg's H.264 decoder decides it
    /// again for every packet.
    lengths: bool,
    sets: Sets,
    state: State,
}

impl StreamStart {
    /// Starts with the decoder configuration the stream carries: a configuration record of MP4
    /// or a piece of a stream with start codes.
    pub(crate) fn new(codec: Codec, configuration: &[u8]) -> Self {
        let mut start = Self {
            codec,
            length_size: 0,
            lengths: false,
            sets: Sets::default(),
            state: State::Before,
        };
        let mut sets = Sets::default();
        start.configure(configuration, &mut sets, true);
        start.sets = sets;
        start
    }

    /// Reads a packet of the stream, with the new decoder configuration it carries as side data,
    /// and says what becomes of it. The decoder takes the configuration before the packet, and
    /// never gets either when the packet is left out.
    pub(crate) fn packet(&mut self, data: &[u8], configuration: Option<&[u8]>) -> Packet {
        let left_out = match self.state {
            State::Started { .. } => return self.after_the_start(data, configuration),
            State::Before => 0,
            State::LeavingOut(left_out) => left_out,
        };
        let framing = (self.length_size, self.lengths);
        let mut sets = self.sets.clone();
        sets.read.clear();
        if let Some(configuration) = configuration {
            self.configure(configuration, &mut sets, false);
        }
        let picture = self.read(data, &mut sets);
        match (self.state, picture.first) {
            (State::Before, First::None) => {
                self.sets = sets;
                Packet::Send
            }
            (_, First::Start(at)) => {
                self.sets = sets;
                self.state = State::Started { left_out, at };
                if picture.doubtful && self.inside() {
                    Packet::Doubtful
                } else {
                    Packet::Start(at)
                }
            }
            _ => {
                (self.length_size, self.lengths) = framing;
                self.sets.follow_left_out(&sets);
                self.state = State::LeavingOut(left_out + 1);
                Packet::LeaveOut
            }
        }
    }

    /// Reads a packet after the picture decoding starts at. Where the stream starts inside a
    /// longer one and the decoder may hold a set in another form than the stream means, a
    /// picture that names it is doubtful until a packet sent carries the set again. Every
    /// packet is read, as a set sent later can still leave a picture set with an earlier form of
    /// the set it names.
    fn after_the_start(&mut self, data: &[u8], configuration: Option<&[u8]>) -> Packet {
        if !self.inside() {
            return Packet::Send;
        }
        let mut sets = std::mem::take(&mut self.sets);
        sets.read.clear();
        if let Some(configuration) = configuration {
            self.configure(configuration, &mut sets, false);
        }
        let picture = self.read(data, &mut sets);
        self.sets = sets;
        if picture.doubtful {
            Packet::Doubtful
        } else {
            Packet::Send
        }
    }

    /// Takes a decoder configuration: a configuration record of MP4, which also says how long
    /// the length before each unit is, or a piece of a stream with start codes, as FFmpeg's
    /// decoders take it (`ff_h264_decode_extradata` in `libavcodec/h264_parse.c` and
    /// `hevc_decode_extradata` in `libavcodec/hevc/hevcdec.c`). The sets of the configuration
    /// the stream opens with are unsure when it has start codes, see [`Standing::Unsure`].
    fn configure(&mut self, configuration: &[u8], sets: &mut Sets, opening: bool) {
        let (units, length_size) = match self.codec {
            Codec::H264 => {
                let (units, length_size) = h264::configuration_units(configuration);
                match configuration {
                    [] => {}
                    [1, ..] => self.lengths = true,
                    _ => self.lengths = false,
                }
                (units, (length_size > 0).then_some(length_size))
            }
            Codec::Hevc => {
                let (units, length_size) = hevc::configuration_units(configuration);
                if let Some(length_size) = length_size {
                    self.lengths = length_size > 0;
                }
                (units, length_size)
            }
        };
        if let Some(length_size) = length_size {
            self.length_size = length_size;
        }
        let record = length_size.is_some_and(|size| size > 0);
        if opening && !record {
            sets.incoming = Standing::Unsure;
        }
        for unit in units {
            self.read_unit(unit, sets, &mut Picture::default());
        }
        sets.incoming = Standing::Sure;
    }

    /// How many packets were left out before the first random access picture.
    pub(crate) fn left_out(&self) -> u64 {
        match self.state {
            State::Before => 0,
            State::LeavingOut(left_out) | State::Started { left_out, .. } => left_out,
        }
    }

    /// Whether packets are being left out: the first picture was no start, and no start came yet.
    pub(crate) fn leaving_out(&self) -> bool {
        matches!(self.state, State::LeavingOut(_))
    }

    /// Whether the stream starts inside a longer one: packets were left out, or the picture
    /// decoding starts at is no IDR picture.
    pub(crate) fn inside(&self) -> bool {
        match self.state {
            State::Before => false,
            State::LeavingOut(_) => true,
            State::Started { left_out, at } => left_out > 0 || at != Start::Idr,
        }
    }

    /// Why the stream gets no verdict, once every packet was read: it starts inside a longer
    /// stream and holds no picture that decoding can start at. `None` otherwise.
    pub(crate) fn never_started(&self) -> Option<String> {
        let State::LeavingOut(_) = self.state else {
            return None;
        };
        Some(match self.codec {
            Codec::H264 => "an H.264 stream that starts inside a longer stream and holds no \
                            picture that decoding can start at: no IDR picture, and no picture of \
                            I slices after a recovery point message that says the pictures from \
                            it on are shown whole and exact, whose parameter sets the file \
                            carries up to it"
                .to_owned(),
            Codec::Hevc => "an HEVC stream that starts inside a longer stream and holds no \
                            picture that decoding can start at: no IDR, clean random access or \
                            broken link access picture whose parameter sets the file carries up \
                            to it"
                .to_owned(),
        })
    }

    /// Reads the units of a packet in order, takes their parameter sets into `sets` and finds
    /// the first picture.
    fn read(&mut self, data: &[u8], sets: &mut Sets) -> Picture {
        sets.before = self.state == State::Before;
        let mut picture = Picture::default();
        if self.codec == Codec::H264 && self.lengths && h264::is_configuration_record(data) {
            // FFmpeg's H.264 decoder takes such a packet as a new configuration and decodes
            // nothing of it (`h264_decode_frame` in `libavcodec/h264dec.c`).
            self.configure(data, sets, false);
            return picture;
        }
        if self.codec == Codec::H264 && self.length_size > 0 {
            self.lengths = h264::reads_lengths(data, self.length_size, self.lengths);
        }
        if self.lengths {
            let size = self.length_size;
            if size == 0 {
                // No configuration record stated the size. FFmpeg refuses the packet.
                return picture;
            }
            for unit in units(data, |rest| split_length(rest, size)) {
                self.read_unit(unit, sets, &mut picture);
            }
        } else {
            for unit in units(data, split_at_start_codes) {
                self.read_unit(unit, sets, &mut picture);
            }
        }
        picture
    }

    fn read_unit(&self, unit: &[u8], sets: &mut Sets, picture: &mut Picture) {
        match self.codec {
            Codec::H264 => h264_unit(unit, sets, picture),
            Codec::Hevc => hevc_unit(unit, sets, picture),
        }
    }
}

/// What the units of a packet read so far say about its first picture.
#[derive(Clone, Copy, Debug, Default)]
struct Picture {
    /// Whether an H.264 recovery point message with a recovery frame count of 0 and the exact
    /// match flag came.
    recovery_point: bool,
    first: First,
    /// Whether the first slice of a second picture came, such as the second field of a frame.
    second: bool,
    /// Whether a slice of the packet names a set that [`Sets::doubtful`] doubts.
    doubtful: bool,
}

/// The first picture of a packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum First {
    /// No slice of a picture came yet.
    #[default]
    None,
    /// A picture decoding cannot start at.
    NoStart,
    /// A picture decoding can start at.
    Start(Start),
}

impl First {
    fn of(start: Option<Start>, reachable: bool) -> Self {
        match start {
            Some(start) if reachable => Self::Start(start),
            _ => Self::NoStart,
        }
    }
}

/// The H.264 unit types read here, `nal_unit_type`.
mod h264_type {
    pub(super) const SLICE: u8 = 1;
    pub(super) const SLICE_DATA_PARTITION_A: u8 = 2;
    pub(super) const IDR_SLICE: u8 = 5;
    pub(super) const SEI: u8 = 6;
    pub(super) const SEQUENCE_PARAMETER_SET: u8 = 7;
    pub(super) const PICTURE_PARAMETER_SET: u8 = 8;
}

/// The SEI message type of a recovery point, `payloadType` 6 of ITU-T H.264 D.1.
const RECOVERY_POINT: u32 = 6;

/// The slice types of an I slice, `slice_type` 2 and 7 of ITU-T H.264 Table 7-6.
const I_SLICE: u32 = 2;
const SLICE_TYPES: u32 = 5;

/// Whether a recovery point message says that the pictures from its access unit on are shown
/// whole and exactly as a decode from an earlier IDR picture shows them: a recovery frame count of
/// 0 and the exact match flag (ITU-T H.264 D.2.8). Without the flag a picture may differ from that
/// decode, as where it predicts from a picture the file does not hold.
fn recovers_exactly_at_once(message: &[u8]) -> bool {
    let mut bits = Bits::new(message);
    bits.unsigned() == Some(0) && bits.take(1) == Some(1)
}

/// Reads one H.264 unit. FFmpeg passes over a unit with the forbidden bit.
fn h264_unit(unit: &[u8], sets: &mut Sets, picture: &mut Picture) {
    const FORBIDDEN_BIT: u8 = 0b1000_0000;
    const TYPE_BITS: u8 = 0b1_1111;
    const REFERENCE_BITS: u8 = 0b110_0000;
    let Some((&header, payload)) = unit.split_first() else {
        return;
    };
    if header & FORBIDDEN_BIT != 0 {
        return;
    }
    let kind = header & TYPE_BITS;
    match kind {
        h264_type::SEI => {
            let payload = h264::without_emulation_prevention(payload);
            picture.recovery_point |= alternative_transfer::messages(&payload)
                .any(|(kind, message)| kind == RECOVERY_POINT && recovers_exactly_at_once(message));
        }
        h264_type::SEQUENCE_PARAMETER_SET => {
            let payload = h264::without_emulation_prevention(payload);
            let mut bits = Bits::new(&payload);
            // The profile, the constraint flags and the level come before the number.
            if let Some(id) = bits.skip(24).and_then(|()| bits.unsigned()) {
                sets.insert(Level::Sequence, id, 0, unit);
            }
        }
        h264_type::PICTURE_PARAMETER_SET => {
            let payload = h264::without_emulation_prevention(payload);
            let mut bits = Bits::new(&payload);
            if let (Some(id), Some(sequence)) = (bits.unsigned(), bits.unsigned()) {
                sets.insert(Level::Picture, id, sequence, unit);
            }
        }
        h264_type::SLICE | h264_type::SLICE_DATA_PARTITION_A | h264_type::IDR_SLICE => {
            let head = h264::without_emulation_prevention(&payload[..payload.len().min(16)]);
            let mut bits = Bits::new(&head);
            let (Some(first_macroblock), Some(slice_type), Some(picture_set)) =
                (bits.unsigned(), bits.unsigned(), bits.unsigned())
            else {
                if matches!(
                    picture.first,
                    First::None | First::Start(Start::RecoveryPoint)
                ) && !picture.second
                {
                    picture.first = First::NoStart;
                }
                return;
            };
            picture.doubtful |= sets.doubtful(Codec::H264, picture_set);
            match picture.first {
                First::None => {}
                // A recovery point needs every slice of its picture to be an I slice: a P or B
                // slice may predict from a picture before it, which the file does not hold
                // (ITU-T H.264 7.4.3, Table 7-6). A slice of the first macroblock starts the next
                // picture.
                First::Start(Start::RecoveryPoint) if !picture.second => {
                    if first_macroblock == 0 {
                        picture.second = true;
                    } else if slice_type % SLICE_TYPES != I_SLICE {
                        picture.first = First::NoStart;
                    }
                    return;
                }
                First::NoStart | First::Start(_) => return,
            }
            if first_macroblock != 0 {
                // The first slice of the picture is not in this packet.
                picture.first = First::NoStart;
                return;
            }
            let reachable = sets.reach(Codec::H264, picture_set, kind == h264_type::IDR_SLICE);
            let start = if kind == h264_type::IDR_SLICE {
                Some(Start::Idr)
            } else if kind == h264_type::SLICE
                && slice_type % SLICE_TYPES == I_SLICE
                && picture.recovery_point
                && header & REFERENCE_BITS != 0
            {
                Some(Start::RecoveryPoint)
            } else {
                None
            };
            picture.first = First::of(start, reachable);
        }
        _ => {}
    }
}

/// The HEVC unit types read here, `nal_unit_type` of ITU-T H.265 Table 7-1.
mod hevc_type {
    pub(super) const BLA_W_LP: u8 = 16;
    pub(super) const IDR_W_RADL: u8 = 19;
    pub(super) const IDR_N_LP: u8 = 20;
    pub(super) const CRA_NUT: u8 = 21;
    pub(super) const RSV_IRAP_23: u8 = 23;
    pub(super) const RASL_R: u8 = 9;
    pub(super) const VIDEO_PARAMETER_SET: u8 = 32;
    pub(super) const SEQUENCE_PARAMETER_SET: u8 = 33;
    pub(super) const PICTURE_PARAMETER_SET: u8 = 34;
}

/// Reads one HEVC unit. FFmpeg passes over a unit with the forbidden bit, without a temporal
/// layer, or of layer 63, and keeps the sets of every layer in one list by their number. Only a
/// slice of the base layer is a picture here, as FFmpeg outputs the base layer alone.
fn hevc_unit(unit: &[u8], sets: &mut Sets, picture: &mut Picture) {
    const PASSED_OVER_LAYER: u8 = 63;
    let [first, second, payload @ ..] = unit else {
        return;
    };
    let kind = (first >> 1) & 0b11_1111;
    let layer = ((first & 1) << 5) | (second >> 3);
    if first >> 7 == 1 || second.trailing_zeros() >= 3 || layer == PASSED_OVER_LAYER {
        return;
    }
    let payload = hevc_header_bytes(payload);
    let mut bits = Bits::new(&payload);
    match kind {
        hevc_type::VIDEO_PARAMETER_SET => {
            if let Some(id) = bits.take(4) {
                sets.insert_hevc(Level::Video, id, 0, unit);
            }
        }
        hevc_type::SEQUENCE_PARAMETER_SET if layer == 0 => {
            if let Some((video, id)) = hevc::sequence_set_numbers(&mut bits) {
                sets.insert_hevc(Level::Sequence, id, video, unit);
            }
        }
        hevc_type::PICTURE_PARAMETER_SET => {
            if let (Some(id), Some(sequence)) = (bits.unsigned(), bits.unsigned()) {
                sets.insert(Level::Picture, id, sequence, unit);
            }
        }
        0..=hevc_type::RASL_R | hevc_type::BLA_W_LP..=hevc_type::CRA_NUT if layer == 0 => {
            let first_segment = bits.take(1) == Some(1);
            let random_access = (hevc_type::BLA_W_LP..=hevc_type::RSV_IRAP_23).contains(&kind);
            if random_access {
                let _no_output_of_prior_pictures = bits.take(1);
            }
            let set = bits.unsigned();
            if let Some(set) = set {
                picture.doubtful |= sets.doubtful(Codec::Hevc, set);
            }
            if picture.first != First::None {
                return;
            }
            if !first_segment {
                // The first slice segment of the picture is not in this packet.
                picture.first = First::NoStart;
                return;
            }
            let start = match kind {
                hevc_type::IDR_W_RADL | hevc_type::IDR_N_LP => Some(Start::Idr),
                _ if random_access => Some(Start::RandomAccess),
                _ => None,
            };
            let reachable =
                set.is_some_and(|set| sets.reach(Codec::Hevc, set, start == Some(Start::Idr)));
            picture.first = First::of(start, reachable);
        }
        _ => {}
    }
}

/// The first bytes of an HEVC unit's payload, without the bytes that keep start codes out,
/// enough for the numbers of its parameter sets: the header of a sequence parameter set reaches
/// its number after at most 8 sub-layers of profile and level.
fn hevc_header_bytes(payload: &[u8]) -> Vec<u8> {
    const HEADER_BYTES: usize = 128;
    h264::without_emulation_prevention(&payload[..payload.len().min(HEADER_BYTES)])
}

/// The most reference frames an H.264 stream keeps, `max_num_ref_frames` of ITU-T H.264 7.4.2.1.1,
/// which A.3.1 limits by the decoded picture buffer of at most 16 frames.
const MOST_REFERENCE_FRAMES: u32 = 16;

/// FFmpeg's messages about the references of an H.264 stream that starts at a recovery point,
/// read in the order FFmpeg's decoder logs them on one thread.
///
/// The pictures after a recovery point can name, in a memory management operation, a reference
/// picture from before it, which a recording that starts at the recovery point does not hold.
/// FFmpeg then logs "mmco: unref short failure". In place of the missing pictures it holds grey
/// frames, which the pictures from the recovery point on never show, and when they and the
/// pictures since the start are more than the stream keeps it logs that it discards one. Both are
/// part of the start and not damage when the picture named or discarded is not one decoded since
/// the start.
///
/// When the frame number of the recovery point is so low that FFmpeg sees no gap before it, it
/// holds no grey frames. A slice whose reference list is longer than the pictures since the start
/// then makes it log "Missing reference picture, default is ..." and put the first picture of the
/// list there. The recovery point message says that no picture shown from the start on uses such an
/// entry. The message is part of the start only while the stream can still hold a picture from
/// before it: the reference frames since the start fill the [`Window`] of the stream one by one.
///
/// A picture lost after the start gives the same message. A lost frame leaves a gap in the frame
/// numbers, and a lost field leaves the other field of its frame alone. Forgiving ends at both. A
/// message about the first field of a frame can be the one the loss of the field before it gives,
/// so it waits until the second field comes, and is an error where none does.
///
/// To tell, FFmpeg's decoder logs, for every slice, the frame number of its picture
/// and whether it is a field (`FF_DEBUG_PICT_INFO`), and for every operation its number and the
/// picture number it names (`FF_DEBUG_MMCO`, `ff_h264_execute_ref_pic_marking` in
/// `libavcodec/h264_refs.c`). It logs the operations of a reference picture after its slices, or
/// that it has none, and then its list of reference pictures. The line of a slice comes after the
/// messages about its reference lists.
///
/// Forgiving also ends at the next IDR picture, at an operation that marks every picture unused,
/// and once the frame number changed more often than any stream keeps reference frames: by then the
/// encoder holds no picture from before the start, but in a long-term reference. Every other
/// message stays an error.
#[derive(Debug)]
pub(crate) struct StartReferences {
    /// The frame numbers of the pictures decoded since the start.
    since_start: BTreeSet<u32>,
    /// The frame numbers of the reference frames since the start that no operation marked unused.
    held: BTreeSet<u32>,
    /// The picture decoded last.
    current: Option<Slice>,
    /// The frame number of the reference picture decoded last.
    reference: Option<u32>,
    /// Whether FFmpeg logs the operations of the current picture.
    marking: bool,
    /// The first field of a frame whose second field has not come.
    lone: Option<Slice>,
    /// The messages forgiven for a first field, unless its second field does not come, each with
    /// a slice of the field.
    waiting: Vec<(Slice, String)>,
    /// The messages of `waiting` that are errors after all.
    unforgiven: Vec<String>,
    /// How often the frame number changed since the start.
    changes: u32,
    /// The last memory management operation logged: its number and the picture number it names.
    operation: Option<(u32, u32)>,
    open: bool,
}

/// What the sequence parameter set of an H.264 stream says about its reference pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Window {
    /// How many reference frames the stream keeps, `max_num_ref_frames`.
    pub(crate) frames: u32,
    /// How many bits a frame number has.
    pub(crate) frame_number_bits: u32,
}

/// The line FFmpeg logs for a slice, as far as it is read here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slice {
    /// The structure of its picture: `F` for a frame, `T` and `B` for a top and a bottom field.
    structure: char,
    idr: bool,
    frame: u32,
    /// The picture order counts of the two fields of its frame, which no other frame of the coded
    /// video sequence has.
    counts: (i32, i32),
}

impl Slice {
    /// Reads the line after `slice:`: the number of the slice, the structure, more, ` IDR` for an
    /// IDR picture, ` frame:` with the frame number and ` poc:` with the two counts.
    fn read(line: &str) -> Option<Self> {
        let (before, after) = line.split_once(" frame:")?;
        let mut after = after.split(' ');
        let frame = after.next()?.parse().ok()?;
        let (top, bottom) = after.next()?.strip_prefix("poc:")?.split_once('/')?;
        Some(Self {
            structure: before.split(' ').nth(1)?.chars().next()?,
            idr: before.ends_with(" IDR"),
            frame,
            counts: (top.parse().ok()?, bottom.parse().ok()?),
        })
    }

    fn is_field(self) -> bool {
        self.structure != 'F'
    }
}

/// The memory management operations that name a short-term reference picture by its number,
/// `memory_management_control_operation` 1 and 3 of ITU-T H.264 Table 7-9.
const NAMES_A_SHORT_TERM_PICTURE: [u32; 2] = [1, 3];
/// The operation that marks a short-term reference picture unused, 1 of Table 7-9.
const MARKS_A_SHORT_TERM_PICTURE_UNUSED: u32 = 1;
/// The operation that marks a long-term reference picture unused, 2 of Table 7-9.
const MARKS_A_LONG_TERM_PICTURE_UNUSED: u32 = 2;
/// The operation that limits how many long-term reference pictures there are and marks the others
/// unused, 4 of Table 7-9.
const LIMITS_THE_LONG_TERM_PICTURES: u32 = 4;
/// The operation that marks every reference picture unused, 5 of Table 7-9.
const MARKS_EVERY_PICTURE_UNUSED: u32 = 5;

impl StartReferences {
    pub(crate) fn new() -> Self {
        Self {
            since_start: BTreeSet::new(),
            held: BTreeSet::new(),
            current: None,
            reference: None,
            marking: false,
            lone: None,
            waiting: Vec::new(),
            unforgiven: Vec::new(),
            changes: 0,
            operation: None,
            open: true,
        }
    }

    /// Whether messages are still forgiven, or wait for a second field.
    pub(crate) fn is_open(&self) -> bool {
        self.open || !self.waiting.is_empty()
    }

    /// Reads the lines FFmpeg logged since the last call, in order, each with whether it is a
    /// trace of the decoder rather than an error, and says for each whether it stays an error.
    /// A trace never does. `window` is that of the stream, `None` where seizurecheck cannot read it.
    pub(crate) fn sift(&mut self, lines: &[(&str, bool)], window: Option<Window>) -> Vec<bool> {
        let mut stays = Vec::with_capacity(lines.len());
        for (index, &(line, trace)) in lines.iter().enumerate() {
            let text = without_name(line);
            if trace {
                self.trace(text, window);
                stays.push(false);
                continue;
            }
            // The traces FFmpeg logs after this message.
            let mut after = lines[index + 1..]
                .iter()
                .filter(|(_, trace)| *trace)
                .map(|&(line, _)| without_name(line));
            let forgiven = self.open
                && if text == "mmco: unref short failure" {
                    self.operation.is_some_and(|(operation, picture)| {
                        NAMES_A_SHORT_TERM_PICTURE.contains(&operation)
                            && self.before_start(self.frame_of(picture))
                    })
                } else if text.starts_with("number of reference frames (")
                    && text.ends_with("discarding one")
                {
                    // FFmpeg names the frame it discards in the trace right after.
                    after
                        .next()
                        .and_then(|next| next.strip_prefix("remove short "))
                        .and_then(|rest| rest.split(' ').next()?.parse().ok())
                        .is_some_and(|frame| self.before_start(frame))
                } else if text.starts_with("Missing reference picture, default is ") {
                    // The line of the slice whose list lacks the picture.
                    let slice = after
                        .find_map(|next| next.strip_prefix("slice:"))
                        .and_then(Slice::read)
                        .filter(|&slice| {
                            !slice.idr && window.is_some_and(|window| self.follows(slice, window))
                        });
                    if let Some(slice) = slice
                        && self.is_a_first_field(slice)
                    {
                        self.waiting.push((slice, line.to_owned()));
                    }
                    slice.is_some()
                } else {
                    false
                };
            stays.push(!forgiven);
        }
        stays
    }

    /// The messages that were forgiven before and are errors after all, since the last call. `end`
    /// says that no picture comes after those read.
    pub(crate) fn take_unforgiven(&mut self, end: bool) -> Option<String> {
        if end {
            self.give_up(|_| true);
        }
        (!self.unforgiven.is_empty()).then(|| std::mem::take(&mut self.unforgiven).join("; "))
    }

    /// Makes the waiting messages about the slices `lost` names errors.
    fn give_up(&mut self, lost: impl Fn(Slice) -> bool) {
        let errors = self.waiting.extract_if(.., |(about, _)| lost(*about));
        self.unforgiven.extend(errors.map(|(_, message)| message));
    }

    fn trace(&mut self, text: &str, window: Option<Window>) {
        if let Some(slice) = text.strip_prefix("slice:") {
            if let Some(slice) = Slice::read(slice) {
                self.slice(slice, window);
            }
        } else if text == "no mmco here" {
            self.mark();
        } else if text == "short term list:" {
            // Every operation of the picture is done.
            if self.marking && window.is_some_and(|window| self.fills(window)) {
                self.open = false;
            }
            self.marking = false;
        } else if let Some(operation) = text.strip_prefix("mmco:") {
            let mut numbers = operation.split(' ').map(str::parse::<u32>);
            if let (Some(Ok(operation)), Some(Ok(picture))) = (numbers.next(), numbers.next()) {
                self.mark();
                self.operation = Some((operation, picture));
                match operation {
                    MARKS_A_SHORT_TERM_PICTURE_UNUSED => {
                        self.held.remove(&self.frame_of(picture));
                    }
                    // The long-term pictures it marks unused can be from after the start.
                    MARKS_A_LONG_TERM_PICTURE_UNUSED | LIMITS_THE_LONG_TERM_PICTURES => {
                        self.held.clear();
                    }
                    MARKS_EVERY_PICTURE_UNUSED => self.restart_the_numbers(),
                    _ => {}
                }
            }
        }
    }

    /// Follows the operation that marks every picture unused: the current picture has the frame
    /// number 0 from here on, and the next one counts from it (ITU-T H.264 7.4.3).
    fn restart_the_numbers(&mut self) {
        self.open = false;
        let waiting = self.waiting.iter_mut().map(|(about, _)| about);
        for slice in self.current.iter_mut().chain(&mut self.lone).chain(waiting) {
            slice.frame = 0;
        }
    }

    /// Takes the current picture as a reference picture, whose operations FFmpeg logs.
    fn mark(&mut self) {
        if let Some(current) = self.current
            && !self.marking
        {
            self.marking = true;
            self.reference = Some(current.frame);
            self.held.insert(current.frame);
        }
    }

    fn slice(&mut self, slice: Slice, window: Option<Window>) {
        if slice.idr || !window.is_some_and(|window| self.follows(slice, window)) {
            self.open = false;
        }
        if !self.continues_its_picture(slice) {
            if self.completes_a_frame(slice) {
                self.waiting.clear();
                self.lone = None;
            } else {
                // The messages about this slice came before its line, and wait on.
                self.give_up(|about| about != slice);
                self.lone = slice.is_field().then_some(slice);
            }
        }
        if self
            .current
            .is_some_and(|current| current.frame != slice.frame)
        {
            self.changes += 1;
            if self.changes > MOST_REFERENCE_FRAMES {
                self.open = false;
            }
        }
        self.current = Some(slice);
        self.since_start.insert(slice.frame);
    }

    /// Whether a slice belongs to the same picture as the slice before it.
    fn continues_its_picture(&self, slice: Slice) -> bool {
        self.current == Some(slice)
    }

    /// Whether a slice belongs to the second field of the frame whose first field came last. An IDR
    /// picture never does (ITU-T H.264 clause 3, complementary reference field pair), though FFmpeg
    /// joins one to a field left alone whose frame number is 0 too.
    fn completes_a_frame(&self, slice: Slice) -> bool {
        self.lone.is_some_and(|lone| {
            slice.is_field()
                && !slice.idr
                && slice.structure != lone.structure
                && slice.frame == lone.frame
        })
    }

    /// Whether a slice belongs to a field picture whose frame has no field before it.
    fn is_a_first_field(&self, slice: Slice) -> bool {
        slice.is_field()
            && if self.continues_its_picture(slice) {
                self.lone == Some(slice)
            } else {
                !self.completes_a_frame(slice)
            }
    }

    /// Whether the stream can still hold a picture from before the start at `slice`, with no
    /// picture missing before it since the start.
    fn follows(&self, slice: Slice, window: Window) -> bool {
        let numbers = 1_u32.checked_shl(window.frame_number_bits).unwrap_or(0);
        let next_number = self.reference.is_none_or(|reference| {
            slice.frame == reference || (reference + 1).checked_rem(numbers) == Some(slice.frame)
        });
        let whole_frames = self.continues_its_picture(slice)
            || self.lone.is_none()
            || self.completes_a_frame(slice);
        next_number && whole_frames && !self.fills(window)
    }

    /// Whether the reference frames since the start are all that the stream keeps.
    fn fills(&self, window: Window) -> bool {
        u32::try_from(self.held.len()).is_ok_and(|held| held >= window.frames)
    }

    /// The frame number of the picture number an operation names: a field picture counts two
    /// picture numbers for each frame number (ITU-T H.264 8.2.4.1).
    fn frame_of(&self, picture: u32) -> u32 {
        match self.current {
            Some(current) if current.is_field() => picture >> 1,
            _ => picture,
        }
    }

    fn before_start(&self, frame: u32) -> bool {
        !self.since_start.contains(&frame)
    }
}

/// A line FFmpeg's H.264 decoder logged, without its name.
fn without_name(line: &str) -> &str {
    line.strip_prefix("h264: ").unwrap_or(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_start_codes(units: &[&[u8]]) -> Vec<u8> {
        units
            .iter()
            .flat_map(|unit| [&[0, 0, 0, 1][..], unit].concat())
            .collect()
    }

    /// An H.264 sequence parameter set with number 0: profile 66, level 30, and the number.
    const SPS: &[u8] = &[0x67, 66, 0, 30, 0b1000_0000];
    /// An H.264 picture parameter set with number 0 that names sequence set 0.
    const PPS: &[u8] = &[0x68, 0b1100_0000];
    /// A recovery point message with a count of 0 and the exact match flag, and the stop bit.
    const RECOVERY_POINT_SEI: &[u8] = &[0x06, 6, 1, 0b1100_0000, 0x80];
    /// A recovery point message with a count of 0 without the exact match flag.
    const APPROXIMATE_RECOVERY_POINT_SEI: &[u8] = &[0x06, 6, 1, 0b1000_0000, 0x80];
    /// Another form of picture parameter set 0, which names sequence set 0.
    const OTHER_PPS: &[u8] = &[0x68, 0b1101_0000];
    /// A configuration record with lengths of `size` bytes, sequence set 0 and picture set 0.
    fn record(size: u8) -> Vec<u8> {
        let mut record = vec![1, 66, 0, 30, 0b1111_1100 | (size - 1), 0xe1, 0, 5];
        record.extend_from_slice(SPS);
        record.extend_from_slice(&[1, 0, 2]);
        record.extend_from_slice(PPS);
        record
    }
    /// The first slice of an IDR picture: macroblock 0, slice type 7, picture set 0.
    const IDR: &[u8] = &[0x65, 0b1000_1000, 0b1000_0000];
    /// The first slice of an I picture others depend on.
    const I: &[u8] = &[0x61, 0b1000_1000, 0b1000_0000];
    /// The first slice of a P picture, slice type 5.
    const P: &[u8] = &[0x41, 0b1001_1010, 0b0000_0000];
    /// A later slice of a picture others depend on: macroblock 1, slice type 2, picture set 0.
    const LATER_I: &[u8] = &[0x61, 0b0100_1110, 0b1000_0000];
    /// A later P slice of a picture others depend on: macroblock 1, slice type 0, picture set 0.
    const LATER_P: &[u8] = &[0x61, 0b0101_1000, 0b1000_0000];

    #[test]
    fn a_stream_that_starts_with_an_idr_picture_leaves_nothing_out() {
        let mut start = StreamStart::new(Codec::H264, &[]);
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS]), None),
            Packet::Send
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::Start(Start::Idr)
        );
        assert_eq!(start.packet(&with_start_codes(&[P]), None), Packet::Send);
        assert_eq!(start.left_out(), 0);
        assert!(!start.inside());
    }

    #[test]
    fn packets_are_left_out_up_to_the_first_recovery_point() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        // An I picture without the message is no start.
        assert_eq!(
            start.packet(&with_start_codes(&[I]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[RECOVERY_POINT_SEI, I]), None),
            Packet::Start(Start::RecoveryPoint)
        );
        assert_eq!(start.packet(&with_start_codes(&[P]), None), Packet::Send);
        assert_eq!(start.left_out(), 2);
        assert!(start.inside());
        assert_eq!(start.never_started(), None);
    }

    #[test]
    fn a_recovery_point_needs_the_exact_match_flag() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(
                &with_start_codes(&[APPROXIMATE_RECOVERY_POINT_SEI, I]),
                None
            ),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[RECOVERY_POINT_SEI, I]), None),
            Packet::Start(Start::RecoveryPoint)
        );
    }

    #[test]
    fn a_set_that_a_packet_left_out_changes_is_no_longer_held() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        // The same sets again change nothing.
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_PPS, P]), None),
            Packet::LeaveOut
        );
        // The decoder still holds the first form of picture set 0, which the stream no longer
        // means.
        assert_eq!(
            start.packet(&with_start_codes(&[RECOVERY_POINT_SEI, I]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_PPS, RECOVERY_POINT_SEI, I]), None),
            Packet::Start(Start::RecoveryPoint)
        );
    }

    #[test]
    fn a_set_that_the_configuration_of_a_packet_left_out_changes_is_no_longer_held() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(
                &with_start_codes(&[P]),
                Some(&with_start_codes(&[SPS, OTHER_PPS]))
            ),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::LeaveOut
        );
    }

    #[test]
    fn a_configuration_record_in_a_packet_is_taken_as_a_new_configuration() {
        let mut start = StreamStart::new(Codec::H264, &record(4));
        assert_eq!(start.packet(&record(2), None), Packet::Send);
        let mut packet = vec![0, 3];
        packet.extend_from_slice(IDR);
        assert_eq!(start.packet(&packet, None), Packet::Start(Start::Idr));
    }

    #[test]
    fn a_configuration_record_cut_short_states_no_length_size() {
        // The record says that the sequence set has 50 bytes, more than follow. FFmpeg then knows
        // no length size and refuses each packet, and so is no packet read as a picture.
        let mut record = vec![1, 66, 0, 30, 0xff, 0xe1, 0, 50];
        record.extend_from_slice(SPS);
        let mut start = StreamStart::new(Codec::H264, &record);
        let mut packet = vec![0, 0, 0, 3];
        packet.extend_from_slice(IDR);
        assert_eq!(start.packet(&packet, None), Packet::Send);
        assert_eq!(start.left_out(), 0);
    }

    #[test]
    fn a_recovery_point_picture_needs_i_slices_alone() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        // A P slice of the same picture can predict from a picture the file does not hold.
        assert_eq!(
            start.packet(
                &with_start_codes(&[SPS, PPS, RECOVERY_POINT_SEI, I, LATER_P]),
                None
            ),
            Packet::LeaveOut
        );
        // The P picture after it, as the second field of a frame, belongs to another picture.
        assert_eq!(
            start.packet(
                &with_start_codes(&[RECOVERY_POINT_SEI, I, LATER_I, P]),
                None
            ),
            Packet::Start(Start::RecoveryPoint)
        );
    }

    #[test]
    fn sets_in_a_new_configuration_of_a_packet_count_when_the_packet_is_sent() {
        let configuration = with_start_codes(&[SPS, PPS]);
        let mut start = StreamStart::new(Codec::H264, &[]);
        // The decoder never gets a packet left out, nor the configuration it brings.
        assert_eq!(
            start.packet(&with_start_codes(&[P]), Some(&configuration)),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), Some(&configuration)),
            Packet::Start(Start::Idr)
        );
    }

    #[test]
    fn a_new_configuration_record_says_how_long_the_lengths_of_the_packet_are() {
        let mut start = StreamStart::new(Codec::H264, &[]);
        // Lengths of two bytes, as the record states.
        let mut packet = vec![0, 3];
        packet.extend_from_slice(IDR);
        assert_eq!(
            start.packet(&packet, Some(&record(2))),
            Packet::Start(Start::Idr)
        );
    }

    #[test]
    fn a_random_access_picture_without_its_sets_is_no_start() {
        // The sets came in a packet that was left out, so the decoder does not hold them.
        let mut start = StreamStart::new(Codec::H264, &[]);
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, IDR]), None),
            Packet::Start(Start::Idr)
        );
        assert_eq!(start.left_out(), 2);
    }

    #[test]
    fn a_stream_without_a_start_says_so_at_its_end() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[P]), None),
            Packet::LeaveOut
        );
        assert!(
            start
                .never_started()
                .is_some_and(|reason| reason.starts_with("an H.264 stream that starts inside"))
        );
    }

    #[test]
    fn the_sets_of_a_configuration_record_count() {
        // A record with lengths of four bytes, one sequence and one picture set.
        let mut start = StreamStart::new(Codec::H264, &record(4));
        let mut packet = vec![0, 0, 0, 3];
        packet.extend_from_slice(IDR);
        assert_eq!(start.packet(&packet, None), Packet::Start(Start::Idr));
    }

    /// Picture parameter set 1, which names sequence set 0.
    const PPS_1: &[u8] = &[0x68, 0b0101_0000];
    /// Another form of picture parameter set 1.
    const OTHER_PPS_1: &[u8] = &[0x68, 0b0101_1000];
    /// The first slice of a P picture that names picture set 1.
    const P_1: &[u8] = &[0x41, 0b1001_1001, 0b0000_0000];
    /// Another form of sequence parameter set 0, at level 31.
    const OTHER_SPS: &[u8] = &[0x67, 66, 0, 31, 0b1000_0000];

    fn with_short_start_codes(units: &[&[u8]]) -> Vec<u8> {
        units
            .iter()
            .flat_map(|unit| [&[0, 0, 1][..], unit].concat())
            .collect()
    }

    #[test]
    fn a_picture_after_the_start_that_names_a_set_a_packet_left_out_changed_is_doubtful() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS, PPS_1]));
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, PPS_1, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_PPS_1, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[RECOVERY_POINT_SEI, I]), None),
            Packet::Start(Start::RecoveryPoint)
        );
        assert_eq!(start.packet(&with_start_codes(&[P]), None), Packet::Send);
        // The decoder holds the first form of picture set 1, which the stream no longer means.
        assert_eq!(
            start.packet(&with_start_codes(&[P_1]), None),
            Packet::Doubtful
        );
        // Once a packet sent carries the set, the decoder holds the form the stream means.
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_PPS_1, P_1]), None),
            Packet::Send
        );
        assert_eq!(start.packet(&with_start_codes(&[P_1]), None), Packet::Send);
    }

    #[test]
    fn a_picture_set_that_names_a_changed_sequence_set_is_no_start() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_SPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[PPS, RECOVERY_POINT_SEI, I]), None),
            Packet::LeaveOut
        );
        // FFmpeg keeps the picture set with the sequence set it held when it took it.
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_SPS, RECOVERY_POINT_SEI, I]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(
                &with_start_codes(&[OTHER_SPS, PPS, RECOVERY_POINT_SEI, I]),
                None
            ),
            Packet::Start(Start::RecoveryPoint)
        );
    }

    #[test]
    fn a_picture_set_taken_with_an_earlier_sequence_set_is_doubtful_after_the_start() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS, PPS_1]));
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_SPS, PPS, PPS_1, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(
                &with_start_codes(&[OTHER_SPS, PPS, RECOVERY_POINT_SEI, I]),
                None
            ),
            Packet::Start(Start::RecoveryPoint)
        );
        // The decoder took picture set 1 with the first form of sequence set 0.
        assert_eq!(
            start.packet(&with_start_codes(&[P_1]), None),
            Packet::Doubtful
        );
        assert_eq!(
            start.packet(&with_start_codes(&[PPS_1, P_1]), None),
            Packet::Send
        );
    }

    #[test]
    fn sets_only_a_configuration_with_start_codes_carries_start_no_stream_inside_another() {
        // FFmpeg may have made the configuration from packets after the start.
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[RECOVERY_POINT_SEI, I]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, IDR]), None),
            Packet::Start(Start::Idr)
        );
    }

    #[test]
    fn a_whole_stream_starts_with_the_sets_of_a_configuration_with_start_codes() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::Start(Start::Idr)
        );
        assert_eq!(start.packet(&with_start_codes(&[P]), None), Packet::Send);
        assert!(!start.inside());
    }

    #[test]
    fn the_same_sets_again_with_other_start_codes_make_them_sure() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_short_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[IDR]), None),
            Packet::Start(Start::Idr)
        );
        let mut start = StreamStart::new(Codec::H264, &with_short_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_short_start_codes(&[IDR]), None),
            Packet::Start(Start::Idr)
        );
    }

    /// An HEVC unit header of type `kind` in the base layer, temporal layer 0.
    fn hevc(kind: u8, payload: &[u8]) -> Vec<u8> {
        [&[kind << 1, 1][..], payload].concat()
    }

    #[test]
    fn an_hevc_stream_starts_at_its_first_clean_random_access_picture() {
        // The video set 0; a sequence set naming it, with one sub-layer, its 96 bits of profile
        // and level, and number 0; a picture set 0 naming sequence set 0.
        let vps = hevc(32, &[0b0000_0000, 0, 0, 0]);
        let mut sps_payload = vec![0b0000_0001];
        sps_payload.extend_from_slice(&[0; 12]);
        sps_payload.push(0b1000_0000);
        let sps = hevc(33, &sps_payload);
        let pps = hevc(34, &[0b1100_0000]);
        // First slice segment, no output of prior pictures 0, picture set 0.
        let cra = hevc(21, &[0b1010_0000]);
        let trailing = hevc(1, &[0b1100_0000]);
        let mut start = StreamStart::new(Codec::Hevc, &with_start_codes(&[&vps, &sps, &pps]));
        assert_eq!(
            start.packet(&with_start_codes(&[&vps, &sps, &pps, &trailing]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[&cra]), None),
            Packet::Start(Start::RandomAccess)
        );
        assert_eq!(start.left_out(), 1);
    }

    #[test]
    fn an_hevc_picture_after_the_start_that_names_a_changed_set_is_doubtful() {
        let vps = hevc(32, &[0b0000_0000, 0, 0, 0]);
        let mut sps_payload = vec![0b0000_0001];
        sps_payload.extend_from_slice(&[0; 12]);
        sps_payload.push(0b1000_0000);
        let sps = hevc(33, &sps_payload);
        let pps = hevc(34, &[0b1100_0000]);
        // Picture set 1 naming sequence set 0, in two forms.
        let pps_1 = hevc(34, &[0b0101_0000]);
        let other_pps_1 = hevc(34, &[0b0101_1000]);
        let cra = hevc(21, &[0b1010_0000]);
        let trailing = hevc(1, &[0b1100_0000]);
        // First slice segment, picture set 1.
        let trailing_1 = hevc(1, &[0b1010_0000]);
        let mut start =
            StreamStart::new(Codec::Hevc, &with_start_codes(&[&vps, &sps, &pps, &pps_1]));
        assert_eq!(
            start.packet(
                &with_start_codes(&[&vps, &sps, &pps, &pps_1, &trailing]),
                None
            ),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[&other_pps_1, &trailing]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[&cra]), None),
            Packet::Start(Start::RandomAccess)
        );
        assert_eq!(
            start.packet(&with_start_codes(&[&trailing]), None),
            Packet::Send
        );
        assert_eq!(
            start.packet(&with_start_codes(&[&trailing_1]), None),
            Packet::Doubtful
        );
    }

    #[test]
    fn another_sequence_set_after_the_start_leaves_its_picture_set_doubtful() {
        let mut start = StreamStart::new(Codec::H264, &with_start_codes(&[SPS, PPS]));
        assert_eq!(
            start.packet(&with_start_codes(&[P]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[SPS, PPS, RECOVERY_POINT_SEI, I]), None),
            Packet::Start(Start::RecoveryPoint)
        );
        // Every set is sure here, and the decoder keeps picture set 0 with the first form.
        assert_eq!(
            start.packet(&with_start_codes(&[OTHER_SPS, IDR]), None),
            Packet::Doubtful
        );
    }

    #[test]
    fn another_hevc_video_set_drops_the_sets_that_name_it() {
        let vps = hevc(32, &[0b0000_0000, 0, 0, 0]);
        // Another form of video set 0.
        let other_vps = hevc(32, &[0b0000_0000, 1]);
        let mut sps_payload = vec![0b0000_0001];
        sps_payload.extend_from_slice(&[0; 12]);
        sps_payload.push(0b1000_0000);
        let sps = hevc(33, &sps_payload);
        let pps = hevc(34, &[0b1100_0000]);
        let trailing = hevc(1, &[0b1100_0000]);
        // First slice segment, no output of prior pictures 0, picture set 0.
        let idr = hevc(19, &[0b1010_0000]);
        let mut start = StreamStart::new(Codec::Hevc, &with_start_codes(&[&vps, &sps, &pps]));
        assert_eq!(
            start.packet(&with_start_codes(&[&vps, &sps, &pps, &trailing]), None),
            Packet::LeaveOut
        );
        // FFmpeg drops sequence set 0 and its picture set with the old video set.
        assert_eq!(
            start.packet(&with_start_codes(&[&other_vps, &sps, &idr]), None),
            Packet::LeaveOut
        );
        assert_eq!(
            start.packet(&with_start_codes(&[&other_vps, &sps, &pps, &idr]), None),
            Packet::Start(Start::Idr)
        );
    }

    /// Reads lines of a stream that keeps 4 reference frames and counts frames with 4 bits.
    fn sift(references: &mut StartReferences, lines: &[(&str, bool)]) -> Vec<bool> {
        references.sift(lines, Some(WINDOW))
    }

    const WINDOW: Window = Window {
        frames: 4,
        frame_number_bits: 4,
    };
    const MISSING: &str = "h264: Missing reference picture, default is 65560";

    /// The lines of a reference picture without operations.
    fn reference(slice: &str) -> [(&str, bool); 3] {
        [
            (slice, true),
            ("h264: no mmco here", true),
            ("h264: short term list:", true),
        ]
    }

    /// Whether the message about a missing reference stays for the slice `lacking`, after the
    /// reference pictures `before`.
    fn missing_stays(before: &[&str], lacking: &str, window: Option<Window>) -> bool {
        let mut references = StartReferences::new();
        for slice in before {
            references.sift(&reference(slice), window);
        }
        references.sift(&[(MISSING, false), (lacking, true)], window)[0]
    }

    #[test]
    fn an_operation_that_names_a_picture_from_before_the_start_is_forgiven() {
        let mut references = StartReferences::new();
        let stays = sift(
            &mut references,
            &[
                ("h264: slice:1 F mb:0 I fix frame:5 poc:65560/65560", true),
                ("h264: slice:1 F mb:0 B frame:6 poc:65554/65554", true),
                ("h264: mmco:1 1 0", true),
                ("h264: mmco: unref short failure", false),
                ("h264: mmco:1 5 0", true),
                ("h264: mmco: unref short failure", false),
            ],
        );
        assert_eq!(stays, [false, false, false, false, false, true]);
    }

    #[test]
    fn a_discarded_frame_from_before_the_start_is_forgiven() {
        let mut references = StartReferences::new();
        let message = "h264: number of reference frames (0+4) exceeds max (3; probably corrupt \
                       input), discarding one";
        let stays = sift(
            &mut references,
            &[
                ("h264: slice:1 F mb:0 I fix frame:5 poc:65560/65560", true),
                (message, false),
                ("h264: remove short 2 count 4", true),
                (message, false),
                ("h264: remove short 5 count 4", true),
            ],
        );
        assert_eq!(stays, [false, false, false, true, false]);
    }

    #[test]
    fn a_list_with_a_missing_picture_is_forgiven_while_the_stream_can_hold_one_from_before() {
        let frames = [
            "h264: slice:1 F mb:0 I fix frame:15 poc:60/60 ref:0/0",
            "h264: slice:1 F mb:0 P frame:0 poc:68/68 ref:4/0",
            "h264: slice:1 F mb:0 P frame:1 poc:76/76 ref:4/0",
            "h264: slice:1 F mb:0 P frame:2 poc:84/84 ref:4/0",
        ];
        let next = "h264: slice:1 F mb:0 P frame:3 poc:92/92 ref:4/0";
        assert!(!missing_stays(&frames[..1], frames[1], Some(WINDOW)));
        assert!(!missing_stays(&frames[..3], frames[3], Some(WINDOW)));
        // The four frames since the start are all the stream keeps.
        assert!(missing_stays(&frames, next, Some(WINDOW)));
        assert!(missing_stays(&frames[..1], frames[1], None));
    }

    #[test]
    fn an_operation_on_a_picture_since_the_start_leaves_room_for_one_from_before() {
        let mut references = StartReferences::new();
        for frame in 5..8 {
            let slice = format!("h264: slice:1 F mb:0 P frame:{frame} poc:{frame}/{frame}");
            sift(&mut references, &reference(&slice));
        }
        sift(
            &mut references,
            &[
                ("h264: slice:1 F mb:0 P frame:8 poc:8/8", true),
                ("h264: mmco:1 6 0", true),
                ("h264: short term list:", true),
            ],
        );
        assert!(references.is_open());
        sift(
            &mut references,
            &reference("h264: slice:1 F mb:0 P frame:9 poc:9/9"),
        );
        assert!(!references.is_open());
    }

    #[test]
    fn a_missing_picture_after_a_lone_field_stays_an_error() {
        let top = "h264: slice:1 T mb:0 I fix frame:5 poc:20/2147483647 ref:0/0";
        let bottom = "h264: slice:1 B mb:16 P frame:5 poc:20/21 ref:1/0";
        let next = "h264: slice:1 T mb:0 P frame:6 poc:22/2147483647 ref:4/0";
        assert!(!missing_stays(&[top], bottom, Some(WINDOW)));
        assert!(!missing_stays(&[top, bottom], next, Some(WINDOW)));
        // The bottom field of frame 5 is lost.
        assert!(missing_stays(&[top], next, Some(WINDOW)));
        assert!(missing_stays(
            &[top],
            "h264: slice:1 F mb:0 P frame:6 poc:22/22 ref:4/0",
            Some(WINDOW)
        ));
    }

    #[test]
    fn a_missing_picture_of_a_first_field_is_an_error_where_its_second_field_does_not_come() {
        let start = "h264: slice:1 F mb:0 I fix frame:0 poc:0/1 ref:0/0";
        let bottom = "h264: slice:1 B mb:16 P frame:1 poc:2147483647/3 ref:4/0";
        let top = "h264: slice:1 T mb:0 P frame:1 poc:2/3 ref:4/0";
        let next = "h264: slice:1 T mb:0 P frame:2 poc:4/2147483647 ref:4/0";
        // What is given back after the first field, after the picture `then`, and at the end.
        let given_back = |then: Option<&str>| {
            let mut references = StartReferences::new();
            sift(&mut references, &reference(start));
            let stays = sift(
                &mut references,
                &[(MISSING, false), (MISSING, false), (bottom, true)],
            );
            assert_eq!(stays, [false; 3]);
            assert_eq!(references.take_unforgiven(false), None);
            if let Some(then) = then {
                sift(&mut references, &reference(then));
            }
            let after = references.take_unforgiven(false);
            (after, references.take_unforgiven(true))
        };
        let both = Some(format!("{MISSING}; {MISSING}"));
        assert_eq!(given_back(Some(top)), (None, None));
        // The top field of frame 1 is lost, before a field, an IDR picture and the end.
        assert_eq!(given_back(Some(next)), (both.clone(), None));
        assert_eq!(
            given_back(Some(
                "h264: slice:1 F mb:0 I fix IDR frame:0 poc:0/1 ref:0/0"
            )),
            (both.clone(), None)
        );
        assert_eq!(given_back(None), (None, both));
    }

    #[test]
    fn an_idr_field_is_not_the_second_field_of_a_field_left_alone() {
        // The frame numbers start again at 0, and the top field of that frame is lost.
        let start = "h264: slice:1 F mb:0 I fix frame:15 poc:0/1 ref:0/0";
        let bottom = "h264: slice:1 B mb:16 P frame:0 poc:2147483647/3 ref:4/0";
        for (top, given_back) in [
            ("h264: slice:1 T mb:0 P frame:0 poc:2/3 ref:4/0", None),
            (
                "h264: slice:1 T mb:0 I fix IDR frame:0 poc:0/3 ref:0/0",
                Some(MISSING.to_owned()),
            ),
        ] {
            let mut references = StartReferences::new();
            sift(&mut references, &reference(start));
            let first = [&[(MISSING, false)][..], &reference(bottom)].concat();
            assert!(!sift(&mut references, &first)[0]);
            sift(&mut references, &reference(top));
            assert_eq!(references.take_unforgiven(false), given_back);
        }
    }

    #[test]
    fn an_operation_that_restarts_the_frame_numbers_is_followed_for_a_field_left_alone() {
        let start = "h264: slice:1 F mb:0 I fix frame:0 poc:0/1 ref:0/0";
        let restart = ("h264: mmco:5 0 0", true);
        // The first field carries the operation, so the second one has the frame number 0. The next
        // field has the number and the parity of the first field where the second one is lost.
        let top = "h264: slice:1 T mb:0 P frame:1 poc:2/2147483647 ref:4/0";
        let second = "h264: slice:1 B mb:16 P frame:0 poc:0/1 ref:1/0";
        let next = "h264: slice:1 T mb:0 P frame:1 poc:2/2147483647 ref:4/0";
        // The second field of frame 1 carries the operation, and its first field is lost. The next
        // frame has the number 1 again.
        let alone = "h264: slice:1 B mb:16 P frame:1 poc:2147483647/3 ref:4/0";
        for (first, then, given_back) in [
            (top, second, None),
            (top, next, Some(MISSING.to_owned())),
            (alone, next, Some(MISSING.to_owned())),
        ] {
            let mut references = StartReferences::new();
            sift(&mut references, &reference(start));
            let lines = [
                (MISSING, false),
                (first, true),
                restart,
                ("h264: short term list:", true),
            ];
            assert!(!sift(&mut references, &lines)[0]);
            sift(&mut references, &reference(then));
            assert_eq!(references.take_unforgiven(false), given_back, "{then}");
        }
    }

    #[test]
    fn a_message_waits_on_for_the_second_field_once_nothing_more_is_forgiven() {
        // The stream keeps one frame, which the first field of frame 1 fills.
        let window = Some(Window {
            frames: 1,
            ..WINDOW
        });
        let first = "h264: slice:1 T mb:0 P frame:1 poc:2/2147483647 ref:2/0";
        for (then, given_back) in [
            ("h264: slice:1 B mb:16 P frame:1 poc:2/3 ref:1/0", None),
            (
                "h264: slice:1 T mb:0 P frame:2 poc:4/2147483647 ref:2/0",
                Some(MISSING.to_owned()),
            ),
        ] {
            let mut references = StartReferences::new();
            let lines = [&[(MISSING, false)][..], &reference(first)].concat();
            assert!(!references.sift(&lines, window)[0]);
            assert!(!references.open);
            assert!(references.is_open());
            references.sift(&reference(then), window);
            assert!(!references.is_open());
            assert_eq!(references.take_unforgiven(false), given_back);
        }
    }

    #[test]
    fn each_slice_of_a_first_field_waits_for_the_second_field() {
        let mut references = StartReferences::new();
        sift(
            &mut references,
            &reference("h264: slice:1 F mb:0 I fix frame:0 poc:0/1 ref:0/0"),
        );
        let bottom = "h264: slice:1 B mb:16 P frame:1 poc:2147483647/3 ref:4/0";
        sift(
            &mut references,
            &[(bottom, true), (MISSING, false), (bottom, true)],
        );
        // A message about the second field needs no other field.
        let top = "h264: slice:1 T mb:0 P frame:1 poc:2/3 ref:4/0";
        let second = [&[(MISSING, false)][..], &reference(top)].concat();
        sift(&mut references, &second);
        assert_eq!(references.take_unforgiven(true), None);
        let next = "h264: slice:1 B mb:16 P frame:2 poc:2147483647/5 ref:4/0";
        sift(
            &mut references,
            &[(next, true), (MISSING, false), (next, true)],
        );
        assert_eq!(references.take_unforgiven(false), None);
        assert_eq!(references.take_unforgiven(true), Some(MISSING.to_owned()));
    }

    #[test]
    fn a_missing_picture_after_a_gap_in_the_frame_numbers_stays_an_error() {
        let first = "h264: slice:1 F mb:0 I fix frame:14 poc:60/60 ref:0/0";
        let missing_after = |frame| {
            let slice = format!("h264: slice:1 F mb:0 P frame:{frame} poc:68/68 ref:4/0");
            missing_stays(&[first], &slice, Some(WINDOW))
        };
        assert!(!missing_after(15));
        // Frame 15 is lost.
        assert!(missing_after(0));
    }

    #[test]
    fn a_missing_picture_is_forgiven_for_no_idr_picture_and_no_slice_without_a_line() {
        let first = "h264: slice:1 F mb:0 I fix frame:5 poc:60/60 ref:0/0";
        assert!(missing_stays(
            &[first],
            "h264: slice:1 F mb:0 I fix IDR frame:0 poc:0/0 ref:0/0",
            Some(WINDOW)
        ));
        assert!(missing_stays(
            &[first],
            "h264: short term list:",
            Some(WINDOW)
        ));
    }

    #[test]
    fn a_field_picture_names_two_picture_numbers_for_each_frame() {
        let mut references = StartReferences::new();
        let stays = sift(
            &mut references,
            &[
                ("h264: slice:1 T mb:0 I fix frame:5 poc:20/20", true),
                // Picture number 11 is frame 5, the start itself; 9 is frame 4.
                ("h264: mmco:1 11 0", true),
                ("h264: mmco: unref short failure", false),
                ("h264: mmco:1 9 0", true),
                ("h264: mmco: unref short failure", false),
            ],
        );
        assert_eq!(stays, [false, false, true, false, false]);
    }

    #[test]
    fn an_idr_picture_ends_the_forgiving() {
        let mut references = StartReferences::new();
        let stays = sift(
            &mut references,
            &[
                ("h264: slice:1 F mb:0 I fix frame:5 poc:0/0", true),
                ("h264: slice:1 F mb:0 I fix IDR frame:0 poc:0/0", true),
                ("h264: mmco:1 3 0", true),
                ("h264: mmco: unref short failure", false),
            ],
        );
        assert_eq!(stays, [false, false, false, true]);
        assert!(!references.is_open());
    }

    #[test]
    fn the_forgiving_ends_once_the_encoder_holds_no_picture_from_before_the_start() {
        let mut references = StartReferences::new();
        let lines: Vec<String> = (0..=MOST_REFERENCE_FRAMES + 1)
            .map(|frame| format!("h264: slice:1 F mb:0 P frame:{} poc:0/0", frame % 16))
            .collect();
        let traces: Vec<(&str, bool)> = lines.iter().map(|line| (line.as_str(), true)).collect();
        sift(&mut references, &traces[..traces.len() - 1]);
        assert!(references.is_open());
        sift(&mut references, &traces[traces.len() - 1..]);
        assert!(!references.is_open());
    }

    #[test]
    fn other_errors_stay() {
        let mut references = StartReferences::new();
        let stays = sift(
            &mut references,
            &[
                ("h264: slice:1 F mb:0 I fix frame:5 poc:0/0", true),
                ("h264: reference picture missing during reorder", false),
            ],
        );
        assert_eq!(stays, [false, true]);
    }
}
