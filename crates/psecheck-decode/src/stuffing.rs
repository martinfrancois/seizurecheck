//! Finds the zero bytes an MPEG-1 video packet carries after its last slice, and whether the
//! stream shows that they are stuffing.
//!
//! ISO/IEC 11172-2 lets an encoder put any number of zero bytes before a start code
//! (`next_start_code()`, 2.3). FFmpeg's decoder, with the error detection `bitstream` that
//! psecheck sets, reports more than 8 bits after the last macroblock of a picture as an error
//! and conceals the slice. A picture overwritten with zeros looks the same to it: FFmpeg's parser
//! joins the zeros to the packet before. So the zero bytes count as stuffing only in a group of
//! pictures whose temporal references number its pictures 0 to n - 1 in the order they are shown
//! and whose next group's time code is n pictures later, and only when the packet after them
//! starts with a picture or a sequence header. The decoder holds back a packet with zero bytes at
//! its end until its group is decided, and sends it whole when the group is not shown complete,
//! for FFmpeg's own check. Why:
//! `docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md`.
//!
//! The same check counts a sequence end code at the end of a packet of an MPEG-1 or MPEG-2
//! video stream among the bits after the last macroblock, because FFmpeg's parser puts the code
//! into the packet of the picture before it. The code carries no picture, and the decoder leaves
//! it out where a new sequence follows that needs no picture from before it, and refuses the file
//! otherwise. Why:
//! `docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md`.
//!
//! FFmpeg reads past a sequence end code anywhere else, and reads a sequence header after it, or
//! one with other values and no code before it, as a repeat of the sequence before, whose
//! settings it keeps. The decoder refuses such a file, unless nothing follows the code. Why:
//! `docs/adr/0185-every-mpeg-sequence-end-code-is-checked-and-a-sequence-header-keeps-its-values.md`.
//!
//! The clause numbers follow the text of the Draft International Standard of ISO/IEC 11172-2;
//! the published edition of 1993 was not at hand to compare. MPEG-2 (ISO/IEC 13818-2, cited by
//! the clauses that decoders give for its syntax tables, as no edition of its text was at hand)
//! uses the same start codes and the same fields at the start of the headers this module reads.

use std::collections::{BTreeMap, VecDeque};

/// The prefix every start code begins with, 2.4.2.1.
const START_CODE_PREFIX: [u8; 3] = [0, 0, 1];

/// The start code values this module reads, 2.4.2.1.
mod code {
    use std::ops::RangeInclusive;

    pub(super) const PICTURE: u8 = 0x00;
    pub(super) const SLICES: RangeInclusive<u8> = 0x01..=0xAF;
    pub(super) const USER_DATA: u8 = 0xB2;
    pub(super) const SEQUENCE_HEADER: u8 = 0xB3;
    pub(super) const EXTENSION: u8 = 0xB5;
    pub(super) const SEQUENCE_END: u8 = 0xB7;
    pub(super) const GROUP: u8 = 0xB8;
}

/// The sequence end code, which ends a video sequence, 2.4.2.2.
const SEQUENCE_END_CODE: [u8; 4] = [0, 0, 1, code::SEQUENCE_END];

/// The most zero bits a macroblock can end in: motion code 12 of Table 2-B.4, `0000010000`,
/// then its sign bit 0 and the longest residual, all zero.
const MACROBLOCK_ZERO_BITS: usize = 11;
/// The most bits FFmpeg's decoder accepts after the last macroblock of a picture with the error
/// detection `bitstream` (`mpeg_decode_slice` in `libavcodec/mpeg12dec.c`).
const FFMPEG_LEFT_BITS: usize = 8;
/// The fewest zero bytes at the end of a packet that are left out: with that many, the zero bits
/// after the last set bit are more than a macroblock and FFmpeg's allowance together, so FFmpeg
/// refuses the packet as it is, whatever its last macroblock. A packet with fewer may decode as
/// it is, and it stays as it is.
const FEWEST_STUFFING_BYTES: usize = (MACROBLOCK_ZERO_BITS + FFMPEG_LEFT_BITS) / 8 + 1;

/// The most pictures a group can number: `temporal_reference` has 10 bits, 2.4.2.5. A group
/// with more packets is not shown complete, which also bounds how many packets the decoder holds
/// back.
const MOST_PICTURES: usize = 1 << 10;

/// The pictures per second a time code counts for each `picture_rate` of the sequence header,
/// 2.4.3.2, rounded to whole pictures as the semantics of `time_code` in 2.4.3.3 say. The index
/// is the code; 0 and the codes past the table are reserved.
const TIME_CODE_RATES: [Option<u64>; 9] = [
    None,
    Some(24),
    Some(24),
    Some(25),
    Some(30),
    Some(30),
    Some(50),
    Some(60),
    Some(60),
];

/// Why the zero bytes of a group are not shown to be stuffing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unproven {
    /// The group has no header, or its time code cannot be counted.
    NoCount,
    /// The temporal references of the group do not number its pictures 0 to n - 1 in the order
    /// they are shown, or it has more pictures than they can number.
    References,
    /// The next group's time code is not this group's plus its pictures.
    TimeCode,
    /// The next group's time code cannot be counted at this group's rate.
    NextNotCounted,
    /// No group follows: nothing shows that no picture is missing at the end of the stream.
    LastGroup,
    /// The packet after the zero bytes starts with neither a picture nor a sequence header. The
    /// zeros may stand where a sequence header was, which can load other quantiser matrices for
    /// the pictures after it; a sequence header comes only right before a group of pictures,
    /// 2.4.1 and 2.4.2.2.
    NextPacket,
}

/// Where a group starts, counted in pictures from 00:00:00:00, read from its header: the time
/// code and `broken_link` of 2.4.2.4 and 2.4.3.3, after the start code. `None` when the stream
/// does not let it be counted: a drop-frame time code, which leaves out picture numbers, a
/// broken link, after which the group may follow an edit, or a reserved picture rate.
fn group_start(header: [u8; 4], rate: Option<u64>) -> Option<u64> {
    let bits = u32::from_be_bytes(header);
    let field = |shift: u32, width: u32| u64::from((bits >> shift) & ((1 << width) - 1));
    let (drop_frame, broken_link) = (field(31, 1) == 1, field(5, 1) == 1);
    // Hours, minutes, a marker bit, seconds and pictures follow the drop-frame flag; then
    // `closed_gop` and `broken_link`.
    let (hours, minutes, seconds, pictures) =
        (field(26, 5), field(20, 6), field(13, 6), field(7, 6));
    let rate = rate.filter(|_| !drop_frame && !broken_link)?;
    Some(((hours * 60 + minutes) * 60 + seconds) * rate + pictures)
}

/// What a picture header says, 2.4.2.5 and 2.4.3.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Picture {
    /// `temporal_reference`: where the picture is shown in its group, modulo 1024.
    reference: u16,
    coding_type: CodingType,
    /// The header alone says nothing of it: the picture coding extension after it does. An
    /// MPEG-1 picture is always a frame.
    structure: Structure,
}

impl Picture {
    /// Whether the picture codes a whole frame rather than one of its fields.
    fn frame(self) -> bool {
        self.structure == Structure::Frame
    }
}

/// `picture_structure`, 6.3.10 of ISO/IEC 13818-2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Structure {
    TopField,
    BottomField,
    Frame,
    /// The reserved value 0, also for an extension that ends before the field.
    Reserved,
}

impl Structure {
    /// The structure in the low 2 bits of `byte`.
    fn of(byte: u8) -> Self {
        match byte & 3 {
            1 => Self::TopField,
            2 => Self::BottomField,
            3 => Self::Frame,
            _ => Self::Reserved,
        }
    }
}

/// `picture_coding_type`, 2.4.3.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CodingType {
    /// An I picture, coded without reference to another picture.
    Intra,
    /// A P picture, predicted from the I or P picture before it.
    Predicted,
    /// A B picture, predicted from the I or P pictures on both sides of it. The decoder shows a
    /// B picture as soon as it decodes it, and any other picture only once it decodes the next
    /// one that is not a B picture, or the group ends, because B pictures in between are shown
    /// before it.
    Bidirectional,
    /// A D picture of MPEG-1, which holds only the mean of each block.
    DcOnly,
}

/// The pictures of one group, in the order the stream stores them.
#[derive(Debug, Default)]
struct Group {
    /// The group's number in the stream, from 0 for pictures before the first header.
    number: u64,
    /// Where it starts, when it has a header that can be counted.
    start: Option<u64>,
    /// The pictures per second its time code counts.
    rate: Option<u64>,
    /// Each picture, or `None` for a picture header too short to hold its fields or with a
    /// forbidden or reserved coding type.
    pictures: Vec<Option<Picture>>,
    /// How many packets the group has had.
    packets: usize,
    /// Whether a packet of the group ends in zero bytes to leave out.
    stuffed: bool,
    /// Whether a packet after such zero bytes starts with neither a picture header nor a
    /// sequence header, as a bare group header does.
    bare_group_after_stuffing: bool,
}

impl Group {
    /// Whether the temporal references are 0 to n - 1 in the order the decoder shows the
    /// pictures. Zeros in place of a picture that a B picture is shown before leave that B
    /// picture shown out of its order, so the count alone would not find them.
    fn numbers_its_pictures(&self) -> bool {
        let mut shown = Vec::with_capacity(self.pictures.len());
        let mut waiting = None;
        for picture in &self.pictures {
            let Some(picture) = picture else {
                return false;
            };
            if picture.coding_type == CodingType::Bidirectional {
                shown.push(picture.reference);
            } else {
                shown.extend(waiting.replace(picture.reference));
            }
        }
        shown.extend(waiting);
        shown
            .into_iter()
            .map(usize::from)
            .eq(0..self.pictures.len())
    }

    /// Whether the group is complete, by its references and the group after it, if any.
    fn check(&self, next: Option<&Group>) -> Result<(), Unproven> {
        let start = self.start.ok_or(Unproven::NoCount)?;
        if !self.numbers_its_pictures() {
            return Err(Unproven::References);
        }
        let next = next.ok_or(Unproven::LastGroup)?;
        let next_start = next
            .start
            .filter(|_| next.rate == self.rate)
            .ok_or(Unproven::NextNotCounted)?;
        let pictures = u64::try_from(self.pictures.len()).expect("a count of pictures fits");
        if start + pictures != next_start {
            Err(Unproven::TimeCode)
        } else if self.bare_group_after_stuffing {
            Err(Unproven::NextPacket)
        } else {
            Ok(())
        }
    }
}

/// The zero bytes at the end of a packet that are stuffing if their group is shown complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stuffed {
    /// The packet's length without them.
    length: usize,
    /// The number of the group the packet ends in.
    group: u64,
}

/// The groups of pictures of one MPEG-1 video stream, packet after packet.
#[derive(Debug, Default)]
struct Groups {
    /// The pictures per second the time codes count, from the last sequence header.
    rate: Option<u64>,
    group: Group,
    /// Whether the last packet ended in zero bytes to leave out.
    after_stuffing: bool,
    /// What was decided for each group with stuffing that has ended.
    decided: BTreeMap<u64, Result<(), Unproven>>,
}

impl Groups {
    /// Reads the headers of the next packet. Gives the zero bytes at its end that are stuffing
    /// if their group turns out complete, or `None` when the packet has none to leave out.
    fn read(&mut self, data: &[u8]) -> Option<Stuffed> {
        if std::mem::take(&mut self.after_stuffing) && !may_follow_stuffing(data) {
            self.group.bare_group_after_stuffing = true;
        }
        for fields in start_codes(data) {
            match fields.first().copied() {
                Some(code::SEQUENCE_HEADER) => {
                    // The picture rate is the low four bits of the fourth byte after the code.
                    self.rate = fields
                        .get(4)
                        .and_then(|&byte| TIME_CODE_RATES.get(usize::from(byte & 0x0F)))
                        .copied()
                        .flatten();
                }
                Some(code::GROUP) => {
                    let start = fields
                        .get(1..5)
                        .and_then(|header| group_start(header.try_into().ok()?, self.rate));
                    let next = Group {
                        number: self.group.number + 1,
                        start,
                        rate: self.rate,
                        ..Group::default()
                    };
                    self.end_group(Some(&next));
                    self.group = next;
                }
                Some(code::PICTURE) => {
                    self.group.pictures.push(fields.get(1..3).and_then(picture));
                }
                _ => {}
            }
        }
        self.group.packets += 1;
        if self.group.packets > MOST_PICTURES {
            self.decide(Err(Unproven::References));
        }
        let length = length_without_stuffing(data);
        (length < data.len()).then(|| {
            self.group.stuffed = true;
            self.after_stuffing = true;
            Stuffed {
                length,
                group: self.group.number,
            }
        })
    }

    /// Ends the last group at the end of the stream.
    fn end(&mut self) {
        self.end_group(None);
    }

    /// Whether the zero bytes are stuffing: `None` while their group has not ended.
    fn decision(&self, stuffed: Stuffed) -> Option<Result<(), Unproven>> {
        self.decided.get(&stuffed.group).copied()
    }

    fn end_group(&mut self, next: Option<&Group>) {
        if self.group.stuffed {
            self.decide(self.group.check(next));
        }
    }

    /// Decides the current group, unless it already is.
    fn decide(&mut self, decision: Result<(), Unproven>) {
        self.decided.entry(self.group.number).or_insert(decision);
    }
}

/// Why FFmpeg may decode an MPEG-1 or MPEG-2 video stream to other pictures than the stream holds,
/// so that the file gets no verdict. Most are why a sequence end code after the last slice of a
/// picture stays: the stream after it is not a new sequence that every decoder starts afresh and
/// shows the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Misread {
    /// The packet after the code does not start with a sequence header. The rest of a slice that
    /// the code was written into may follow, or a group of pictures whose sequence header is gone.
    NoSequenceHeaderNext,
    /// The new sequence does not start with an I picture.
    NoIPicture,
    /// The first I picture of the new sequence codes one field of a frame, or its picture coding
    /// extension cannot be read. psecheck does not follow fields to the picture after its frame.
    FieldPicture,
    /// A B picture, or a picture header that cannot be read, follows the first I picture of the
    /// new sequence.
    BPicture,
    /// The new sequence has other parameters than the ones set before it: another sequence
    /// header, or other sequence extensions.
    OtherParameters,
    /// A sequence end code that does not end a packet right after a slice, and the stream goes
    /// on after it. FFmpeg reads past such a code, and decodes the sequence after it with
    /// settings of the one before, where a decoder that follows the standards starts afresh.
    ReadPast,
    /// A sequence header that differs from the stream's in more than its quantiser matrices, or
    /// a sequence extension added, dropped or changed, without a code that ends the sequence
    /// before. The standards let a sequence repeat its header only with the same values, and
    /// FFmpeg reads such a header as a repeat and keeps settings that it would change.
    ChangedSequence,
    /// A packet after the first that does not start with a start code, or holds a slice or an
    /// extension of a picture before its first picture header, or a packet that ends in a
    /// sequence header or a start code prefix: what FFmpeg must read in one packet may be cut
    /// between two. FFmpeg reads each packet on its own. It does not see a start code cut
    /// between two, and drops without an error the slices of a packet whose picture header is in
    /// the packet before, where a decoder that reads the stream whole decodes them.
    Cut,
    /// The decoder configuration the container stores holds more than sequence headers, their
    /// extensions, group headers and user data. FFmpeg decodes it before the first packet, so a
    /// picture in it would become a frame the stream does not hold. psecheck reads the sequence
    /// header and extensions there and looks for the mark of the `TMPGEnc` encoder in its user
    /// data.
    Configuration,
    /// A packet holds more than one picture, and they are not a top and a bottom field of one
    /// frame. FFmpeg decodes the first and may drop the rest with no more than a warning.
    MoreThanOneFrame,
    /// User data names the `TMPGEnc` encoder (`\0TMPGEXS\0`). FFmpeg then decodes every picture
    /// after it with a workaround for that encoder's streams, `intra_dc_precision` 3 and an intra
    /// matrix that starts with 1, which another decoder does not apply.
    EncoderWorkaround,
}

impl std::fmt::Display for Misread {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReadPast => formatter.write_str(
                "a sequence end code does not end a packet right after the last slice of a \
                 picture, and the stream goes on after it: FFmpeg reads past such a code and \
                 keeps settings of the sequence before it",
            ),
            Self::ChangedSequence => formatter.write_str(
                "a sequence header or a sequence extension differs from the first that FFmpeg \
                 reads in more than the quantiser matrices. The first may be in the decoder \
                 configuration the container stores. FFmpeg reads it as a repeat and keeps \
                 settings of the first",
            ),
            Self::Cut => formatter.write_str(
                "a packet of the video stream starts or ends inside a picture, a sequence header \
                 or a start code. FFmpeg reads each packet on its own and misses what is cut",
            ),
            Self::Configuration => formatter.write_str(
                "the decoder configuration the container stores holds more than sequence headers, \
                 their extensions, group headers and user data. FFmpeg decodes it before the \
                 first packet, and a picture in it would be a frame the stream does not hold",
            ),
            Self::MoreThanOneFrame => formatter.write_str(
                "a packet of the video stream holds more than one picture, and they are not a top \
                 and a bottom field of one frame. FFmpeg decodes the first and may drop the rest with no \
                 more than a warning",
            ),
            Self::EncoderWorkaround => formatter.write_str(
                "user data names the TMPGEnc encoder. FFmpeg then decodes every picture with a \
                 workaround for that encoder, which another decoder does not apply",
            ),
            Self::NoSequenceHeaderNext => after_an_end_code(
                formatter,
                "the packet after it does not start with a sequence header",
            ),
            Self::NoIPicture => after_an_end_code(
                formatter,
                "the sequence after it does not start with an I picture",
            ),
            Self::FieldPicture => after_an_end_code(
                formatter,
                "the sequence after it starts with an I picture coded as fields, and psecheck \
                 does not follow fields to the picture after its frame, which may predict from a \
                 picture before the code",
            ),
            Self::BPicture => after_an_end_code(
                formatter,
                "the picture after the first I picture of the sequence after it is a B picture, \
                 which may predict from a picture before the code, or cannot be read",
            ),
            Self::OtherParameters => after_an_end_code(
                formatter,
                "the sequence after it has other parameters than the one before, some of which \
                 FFmpeg would keep from before the code",
            ),
        }
    }
}

/// Writes why a sequence end code after the last slice of a picture stays.
fn after_an_end_code(formatter: &mut std::fmt::Formatter<'_>, reason: &str) -> std::fmt::Result {
    write!(
        formatter,
        "a sequence end code ends a picture, and {reason}"
    )
}

/// What the decision on a sequence end code waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Awaited {
    /// The packet after the code, which must start a new sequence with an I picture.
    NewSequence,
    /// The picture after that I picture.
    SecondPicture,
    /// The end of the stream, after a code that FFmpeg reads past at the end of a packet.
    End,
}

/// A sequence end code at the end of a packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct EndCode {
    /// Its number in the stream, from 1.
    number: u64,
    /// Whether it ends the last slice of a picture, so that it is left out when it may be, or
    /// FFmpeg reads past it, so that the packet is sent whole when it may be.
    after_a_slice: bool,
}

/// The sequence end codes at the end of the packets of one MPEG-1 or MPEG-2 video stream, and
/// whether the stream goes on after each as a new sequence that does not depend on the pictures
/// before the code.
///
/// After the code, only a new sequence may follow, 2.4.2.2, and a decoder starts it afresh. It
/// must start with an I picture, and the picture after that must not be a B picture: a B picture
/// there predicts from the last picture before the code in an open group, which FFmpeg still
/// holds and a decoder that starts afresh does not. In a closed group it may predict only from the
/// I picture after it (`closed_gop`, 2.4.2.4 and 2.4.3.3), but a group marked closed in error
/// would show other pictures in each decoder, and nothing in the headers tells the two apart.
///
/// The new sequence must also repeat, byte for byte, the last sequence header before the code
/// and the last extension of each kind that belongs to a sequence, wherever it stood, and set no
/// other such extension. FFmpeg reads it as part of the sequence before, as the
/// standards let a sequence repeat its header, and keeps fields from before the code that a new
/// sequence may not set again: `low_delay`, the colour description, and in an MPEG-1 sequence
/// after an MPEG-2 one, how the pictures code their coefficients.
///
/// Every other code, and every sequence header that changes its values, refuses the file where
/// the stream goes on. So does a packet that starts or ends inside a picture, a sequence header
/// or a start code, or holds more than one frame, as FFmpeg reads each packet on its own; a
/// decoder configuration with more than sequence data in it, whose sequence header is the
/// first; and user data that turns on a workaround in FFmpeg.
#[derive(Debug, Default)]
struct SequenceEnds {
    /// Whether a packet has been read.
    started: bool,
    /// Why the decoder configuration refuses the file, until the first packet says so: it holds
    /// more than sequence data, or user data that turns on a workaround in FFmpeg.
    configuration: Option<Misread>,
    /// How many end codes the stream has had.
    found: u64,
    /// What the sequences read so far set.
    parameters: Parameters,
    /// What the decision on the last one waits for, while it is open.
    awaited: Option<Awaited>,
    /// Whether each end code is left out, by its number from 1.
    decided: BTreeMap<u64, Result<(), Misread>>,
}

impl SequenceEnds {
    /// The end codes of a stream whose decoder is opened with `configuration`. FFmpeg reads the
    /// sequence header and extensions in it before the first packet, so they are the stream's
    /// first.
    fn opened_with(configuration: &[u8]) -> Self {
        let mut ends = Self::default();
        ends.parameters.read(configuration);
        ends.configuration = if !holds_only_sequence_data(configuration) {
            Some(Misread::Configuration)
        } else if turns_on_an_encoder_workaround(configuration) {
            Some(Misread::EncoderWorkaround)
        } else {
            None
        };
        ends
    }

    /// Reads the next packet. Gives the end code it ends in, or why FFmpeg may decode the packet
    /// itself to other pictures than it holds.
    fn read(&mut self, data: &[u8]) -> Result<Option<EndCode>, Misread> {
        match self.awaited {
            Some(Awaited::NewSequence) => {
                if !starts_with(data, code::SEQUENCE_HEADER) {
                    self.decide(Err(Misread::NoSequenceHeaderNext));
                } else if !self.parameters.repeated_in(data) {
                    self.decide(Err(Misread::OtherParameters));
                } else {
                    let pictures = pictures(data);
                    match pictures.first() {
                        Some(Some(first)) if first.coding_type == CodingType::Intra => {
                            if !first.frame() {
                                self.decide(Err(Misread::FieldPicture));
                            } else if let Some(&second) = pictures.get(1) {
                                self.decide(after_the_i_picture(second));
                            } else {
                                self.awaited = Some(Awaited::SecondPicture);
                            }
                        }
                        _ => self.decide(Err(Misread::NoIPicture)),
                    }
                }
            }
            Some(Awaited::SecondPicture) => {
                self.decide(after_the_i_picture(
                    pictures(data).first().copied().flatten(),
                ));
            }
            Some(Awaited::End) => self.decide(Err(Misread::ReadPast)),
            None => {}
        }
        // Nothing comes before the first packet that its first bytes could belong to.
        let cut = (self.started && starts_inside_a_picture(data)) || ends_inside_a_sequence(data);
        self.started = true;
        // A code with bytes after it in its packet comes before the check of sequence headers:
        // what follows it is a new sequence, not a repeat of the one before.
        let end_codes = start_codes(data)
            .filter(|fields| fields.first() == Some(&code::SEQUENCE_END))
            .count();
        let read_past = end_codes > 1 || (end_codes == 1 && !data.ends_with(&SEQUENCE_END_CODE));
        let keeps_parameters = self.parameters.kept_by(data);
        self.parameters.read(data);
        if let Some(misread) = self.configuration.take() {
            return Err(misread);
        }
        if cut {
            return Err(Misread::Cut);
        }
        if read_past {
            return Err(Misread::ReadPast);
        }
        if !keeps_parameters {
            return Err(Misread::ChangedSequence);
        }
        if holds_more_than_one_frame(&pictures(data)) {
            return Err(Misread::MoreThanOneFrame);
        }
        if turns_on_an_encoder_workaround(data) {
            return Err(Misread::EncoderWorkaround);
        }
        if end_codes == 0 {
            return Ok(None);
        }
        let after_a_slice = ends_in_a_sequence_end_code(data);
        // A sequence that ends after its first I picture has no B picture after it.
        if self.awaited.is_some() {
            self.decide(Ok(()));
        }
        self.found += 1;
        self.awaited = Some(if after_a_slice {
            Awaited::NewSequence
        } else {
            Awaited::End
        });
        Ok(Some(EndCode {
            number: self.found,
            after_a_slice,
        }))
    }

    /// Ends the stream: an end code that nothing follows, or a new sequence that nothing follows
    /// after its first I picture, is left out, and a code that FFmpeg reads past is sent.
    fn end(&mut self) {
        if self.awaited.is_some() {
            self.decide(Ok(()));
        }
    }

    fn decide(&mut self, decision: Result<(), Misread>) {
        self.decided.insert(self.found, decision);
        self.awaited = None;
    }

    /// Whether the end code is left out, or why it stays: `None` while that is open.
    fn decision(&self, number: u64) -> Option<Result<(), Misread>> {
        self.decided.get(&number).copied()
    }
}

/// What is at the end of a held packet that may be left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ending {
    /// The sequence end code the packet ends in, or why FFmpeg may decode the packet itself to
    /// other pictures than it holds.
    read: Result<Option<EndCode>, Misread>,
    /// The zero bytes at its end, before the end code if it has one.
    stuffed: Option<Stuffed>,
}

/// The part of a packet that goes to FFmpeg when bytes at its end are left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shortened {
    /// The bytes sent, from the start of the packet.
    pub(crate) length: usize,
    /// Whether zero stuffing is among the bytes left out.
    pub(crate) stuffing: bool,
}

/// Packets read and not yet sent. In an MPEG-1 video stream a packet with zero bytes at its end
/// waits until its group of pictures has ended, in an MPEG-1 or MPEG-2 video stream a packet
/// that ends in a sequence end code waits until the stream after it shows whether the code may
/// be left out, and the packets after either wait behind it. Packets of other codecs pass
/// straight through.
#[derive(Debug)]
pub(crate) struct HeldPackets<P> {
    /// The groups of pictures of an MPEG-1 video stream, and `None` for any other codec.
    groups: Option<Groups>,
    /// The sequence end codes of an MPEG-1 or MPEG-2 video stream, and `None` for any other
    /// codec.
    ends: Option<SequenceEnds>,
    queue: VecDeque<(P, Ending)>,
}

impl<P: AsRef<[u8]>> HeldPackets<P> {
    /// Packets of an MPEG-1 video stream whose decoder is opened with `configuration`, the
    /// decoder configuration the container stores for the stream.
    pub(crate) fn mpeg1(configuration: &[u8]) -> Self {
        Self {
            groups: Some(Groups::default()),
            ends: Some(SequenceEnds::opened_with(configuration)),
            queue: VecDeque::new(),
        }
    }

    /// Packets of an MPEG-2 video stream whose decoder is opened with `configuration`.
    pub(crate) fn mpeg2(configuration: &[u8]) -> Self {
        Self {
            groups: None,
            ends: Some(SequenceEnds::opened_with(configuration)),
            queue: VecDeque::new(),
        }
    }

    /// Packets of any other video stream, which pass straight through.
    pub(crate) fn passing() -> Self {
        Self {
            groups: None,
            ends: None,
            queue: VecDeque::new(),
        }
    }

    /// Holds the next packet of the stream.
    pub(crate) fn hold(&mut self, packet: P) {
        let data = packet.as_ref();
        let read = self.ends.as_mut().map_or(Ok(None), |ends| ends.read(data));
        let before_end_code = match read {
            Ok(Some(EndCode {
                after_a_slice: true,
                ..
            })) => &data[..data.len() - SEQUENCE_END_CODE.len()],
            _ => data,
        };
        let stuffed = self
            .groups
            .as_mut()
            .and_then(|groups| groups.read(before_end_code));
        self.queue.push_back((packet, Ending { read, stuffed }));
    }

    /// Ends the stream: it has no more packets.
    pub(crate) fn end(&mut self) {
        if let Some(groups) = &mut self.groups {
            groups.end();
        }
        if let Some(ends) = &mut self.ends {
            ends.end();
        }
    }

    /// Whether no packet waits.
    pub(crate) fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// The first packet, when it may be sent, with the part to send of it when bytes at its end
    /// are left out: `None` to send it whole, as a packet with zero bytes at its end that are not
    /// shown to be stuffing is, for FFmpeg's own check. A packet whose sequence end code stays
    /// gives the reason instead.
    pub(crate) fn release(&mut self) -> Option<(P, Result<Option<Shortened>, Misread>)> {
        let (packet, ending) = self.queue.front()?;
        let shortened = self.shortened(packet.as_ref().len(), *ending)?;
        let (packet, _) = self.queue.pop_front().expect("the front packet is there");
        Some((packet, shortened))
    }

    /// The part of a packet of `size` bytes to send: `None` while its ending is undecided.
    fn shortened(&self, size: usize, ending: Ending) -> Option<Result<Option<Shortened>, Misread>> {
        let end_code = match ending.read {
            Ok(end_code) => end_code,
            Err(misread) => return Some(Err(misread)),
        };
        if let Some(end_code) = end_code {
            let ends = self
                .ends
                .as_ref()
                .expect("only an MPEG stream finds end codes");
            if let Err(kept) = ends.decision(end_code.number)? {
                return Some(Err(kept));
            }
        }
        if let Some(stuffed) = ending.stuffed {
            let groups = self
                .groups
                .as_ref()
                .expect("only the groups of an MPEG-1 stream find zero bytes to leave out");
            return Some(Ok(groups.decision(stuffed)?.ok().map(|()| Shortened {
                length: stuffed.length,
                stuffing: true,
            })));
        }
        Some(Ok(end_code.filter(|end_code| end_code.after_a_slice).map(
            |_| Shortened {
                length: size - SEQUENCE_END_CODE.len(),
                stuffing: false,
            },
        )))
    }
}

/// Reads a picture header's 10 bits of `temporal_reference` and 3 bits of
/// `picture_coding_type` after the start code, 2.4.2.5. Gives `None` for a coding type that is
/// forbidden (0) or reserved (5 to 7), 2.4.3.4.
fn picture(bits: &[u8]) -> Option<Picture> {
    let reference = (u16::from(bits[0]) << 2) | u16::from(bits[1] >> 6);
    let coding_type = match (bits[1] >> 3) & 0b111 {
        1 => CodingType::Intra,
        2 => CodingType::Predicted,
        3 => CodingType::Bidirectional,
        4 => CodingType::DcOnly,
        _ => return None,
    };
    Some(Picture {
        reference,
        coding_type,
        structure: Structure::Frame,
    })
}

/// The identifier of a picture coding extension, 6.3.1 of ISO/IEC 13818-2.
const PICTURE_CODING_EXTENSION: u8 = 8;

/// Each picture header in `data`, with whether the picture codes a whole frame from the picture
/// coding extension after it: `None` for a header that cannot be read. A picture without the
/// extension, as in MPEG-1, counts as a frame; an extension that cannot be read, as a field.
fn pictures(data: &[u8]) -> Vec<Option<Picture>> {
    let mut pictures = Vec::new();
    for fields in start_codes(data) {
        match fields.first() {
            Some(&code::PICTURE) => {
                pictures.push(fields.get(1..3).and_then(picture));
            }
            Some(&code::EXTENSION)
                if fields
                    .get(1)
                    .is_some_and(|&byte| byte >> 4 == PICTURE_CODING_EXTENSION) =>
            {
                if let Some(Some(picture)) = pictures.last_mut() {
                    picture.structure = fields
                        .get(3)
                        .map_or(Structure::Reserved, |&byte| Structure::of(byte));
                }
            }
            _ => {}
        }
    }
    pictures
}

/// Whether the picture after the first I picture of a new sequence leaves the code out: a B
/// picture there, or one that cannot be read, keeps it.
fn after_the_i_picture(picture: Option<Picture>) -> Result<(), Misread> {
    if picture.is_none_or(|picture| picture.coding_type == CodingType::Bidirectional) {
        Err(Misread::BPicture)
    } else {
        Ok(())
    }
}

/// The identifiers of the extensions that belong to a sequence: the sequence extension, the
/// sequence display extension and the sequence scalable extension, 6.3.1 of ISO/IEC 13818-2.
const SEQUENCE_EXTENSIONS: [u8; 3] = [
    SEQUENCE_EXTENSION,
    SEQUENCE_DISPLAY_EXTENSION,
    SEQUENCE_SCALABLE_EXTENSION,
];
/// The identifier of the sequence extension, which every MPEG-2 sequence header has right after
/// it and an MPEG-1 one never has, 6.2.2.3 of ISO/IEC 13818-2.
const SEQUENCE_EXTENSION: u8 = 1;
/// The identifier of the sequence display extension, 6.2.2.4 of ISO/IEC 13818-2.
const SEQUENCE_DISPLAY_EXTENSION: u8 = 2;
/// The identifier of the sequence scalable extension, 6.2.2.5 of ISO/IEC 13818-2.
const SEQUENCE_SCALABLE_EXTENSION: u8 = 5;

/// The identifier of the extension whose start code and bytes after it are `fields`, when the
/// extension belongs to a sequence.
fn sequence_extension_id(fields: &[u8]) -> Option<u8> {
    extension_id(fields).filter(|id| SEQUENCE_EXTENSIONS.contains(id))
}

/// The identifier of the extension whose start code and bytes after it are `fields`.
fn extension_id(fields: &[u8]) -> Option<u8> {
    (fields.first() == Some(&code::EXTENSION))
        .then(|| fields.get(1).map(|&byte| byte >> 4))
        .flatten()
}

/// The values of a sequence header from [`fields_of`] that a repeat must keep: all but the two
/// flags that load quantiser matrices and the matrices after them, 6.2.2.1 of ISO/IEC 13818-2.
/// The flags are the last two bits of the eighth byte after the start code. Zero bytes that
/// [`fields_of`] took for stuffing count as zero.
fn kept_values(header: &[u8]) -> [u8; HEADER_VALUES] {
    let mut values = [0; HEADER_VALUES];
    values
        .iter_mut()
        .zip(header.iter().skip(1))
        .for_each(|(value, &byte)| *value = byte);
    values[HEADER_VALUES - 1] &= !LOAD_QUANTISER_MATRICES;
    values
}

/// The bytes of a sequence header after its start code, without quantiser matrices, 6.2.2.1 of
/// ISO/IEC 13818-2.
const HEADER_VALUES: usize = 8;

/// `load_intra_quantiser_matrix` and `load_non_intra_quantiser_matrix` when no intra matrix
/// follows, in the eighth byte after a sequence header's start code.
const LOAD_QUANTISER_MATRICES: u8 = 0b11;

/// What sequences set that FFmpeg keeps until a later header sets it again: the last sequence
/// header, and the last extension of each kind that belongs to a sequence, wherever it stands.
/// FFmpeg reads the colour description of a sequence display extension after a group header too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Parameters {
    header: Option<Vec<u8>>,
    extensions: BTreeMap<u8, Vec<u8>>,
}

impl Parameters {
    /// Takes in what `data` sets.
    fn read(&mut self, data: &[u8]) {
        start_codes(data).for_each(|fields| self.take(fields));
    }

    /// Takes in what one start code and the bytes after it up to the next start code set.
    fn take(&mut self, fields: &[u8]) {
        let fields = fields_of(fields);
        match fields.first() {
            Some(&code::SEQUENCE_HEADER) => self.header = Some(fields.to_vec()),
            Some(&code::EXTENSION) => {
                if let Some(id) = sequence_extension_id(fields) {
                    self.extensions.insert(id, fields.to_vec());
                }
            }
            _ => {}
        }
    }

    /// Whether the sequence headers and sequence extensions in `data` keep these parameters, as a
    /// header that repeats the one of its sequence must: the same values but for the quantiser
    /// matrices, which FFmpeg loads anew at each header as the standards do, the sequence
    /// extension right after each header when the stream has one and only then, and the same
    /// extension of each kind wherever one stands. A repeat may leave out the sequence display
    /// and sequence scalable extension: their values hold for the whole sequence. Before the
    /// first sequence header there is nothing to keep.
    fn kept_by(&self, data: &[u8]) -> bool {
        let Some(header) = &self.header else {
            return true;
        };
        let mut after_a_header = false;
        for after_prefix in start_codes(data) {
            let fields = fields_of(after_prefix);
            let id = sequence_extension_id(fields);
            if after_a_header && (id == Some(SEQUENCE_EXTENSION)) != self.has_a_sequence_extension()
            {
                return false;
            }
            after_a_header = fields.first() == Some(&code::SEQUENCE_HEADER);
            // A header that the next start code cuts short has no values FFmpeg reads the same.
            let cut_short = find_start_code(after_prefix).is_some_and(|end| end <= HEADER_VALUES);
            if after_a_header && (cut_short || kept_values(fields) != kept_values(header)) {
                return false;
            }
            if let Some(id) = id
                && self.extensions.get(&id).map(Vec::as_slice) != Some(fields)
            {
                return false;
            }
        }
        true
    }

    fn has_a_sequence_extension(&self) -> bool {
        self.extensions.contains_key(&SEQUENCE_EXTENSION)
    }

    /// Whether `data`, read from nothing, sets these parameters by each of its pictures and by
    /// its end, and repeats this sequence header in each of its own. Otherwise FFmpeg would
    /// decode a picture with a field it keeps from before `data`, where a decoder that starts
    /// afresh has none, or the packet would end in other parameters.
    fn repeated_in(&self, data: &[u8]) -> bool {
        let mut set = Self::default();
        for fields in start_codes(data) {
            if fields.first() == Some(&code::PICTURE) && set != *self {
                return false;
            }
            set.take(fields);
            if fields.first() == Some(&code::SEQUENCE_HEADER) && set.header != self.header {
                return false;
            }
        }
        set == *self
    }
}

/// The bytes after each start code prefix in `data`, from the code on.
fn start_codes(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let found = find_start_code(&data[at..])?;
        at += found + START_CODE_PREFIX.len();
        Some(&data[at..])
    })
}

/// A start code and the bytes after it up to the next start code or the end of `after_prefix`,
/// without the zero bytes at their end: they are stuffing that may stand before any start code,
/// and a field read past the end of the bytes kept reads them as zero.
fn fields_of(after_prefix: &[u8]) -> &[u8] {
    let bounded = up_to_the_next_start_code(after_prefix);
    &bounded[..bounded.len() - zero_bytes_at_the_end(bounded)]
}

/// A start code and the bytes after it up to the next start code or the end of `after_prefix`,
/// with the zero bytes at their end.
fn up_to_the_next_start_code(after_prefix: &[u8]) -> &[u8] {
    &after_prefix[..find_start_code(after_prefix).unwrap_or(after_prefix.len())]
}

/// Whether `data` does not start with a start code, after any zero bytes of stuffing, or holds a
/// slice or an extension of a picture before its first picture header. FFmpeg's parser cuts an
/// elementary, program or transport stream into packets before a picture's header and the
/// headers before it, so neither comes from it.
fn starts_inside_a_picture(data: &[u8]) -> bool {
    let zeros = data.iter().take_while(|&&byte| byte == 0).count();
    if zeros < 2 || data.get(zeros) != Some(&1) {
        return true;
    }
    start_codes(data)
        .take_while(|fields| fields.first() != Some(&code::PICTURE))
        .any(belongs_to_a_picture)
}

/// Whether the start code of `fields` is a slice's or a picture's extension, which belong to the
/// picture header before them.
fn belongs_to_a_picture(fields: &[u8]) -> bool {
    match fields.first() {
        Some(code) if code::SLICES.contains(code) => true,
        Some(&code::EXTENSION) => sequence_extension_id(fields).is_none(),
        _ => false,
    }
}

/// Whether `data` ends in a start code prefix, or right after a sequence header. A sequence
/// extension after that header would come with the next packet, where nothing ties it to the
/// header, so a header at the end of the last packet or of an MPEG-1 stream counts too.
fn ends_inside_a_sequence(data: &[u8]) -> bool {
    data.ends_with(&START_CODE_PREFIX)
        || start_codes(data).last().and_then(<[u8]>::first) == Some(&code::SEQUENCE_HEADER)
}

/// Whether a decoder configuration holds nothing but sequence headers, their extensions, group
/// headers and user data, which set what a sequence sets and put out no picture.
fn holds_only_sequence_data(configuration: &[u8]) -> bool {
    start_codes(configuration).all(|fields| match fields.first() {
        Some(&code::SEQUENCE_HEADER | &code::GROUP | &code::USER_DATA) => true,
        Some(&code::EXTENSION) => sequence_extension_id(fields).is_some(),
        _ => false,
    })
}

/// Whether a packet holds more than one picture that are not the two fields of one frame: a top
/// and a bottom field, in either order. A picture header that cannot be read is no field.
fn holds_more_than_one_frame(pictures: &[Option<Picture>]) -> bool {
    match pictures {
        [] | [_] => false,
        [Some(first), Some(second)] => !matches!(
            (first.structure, second.structure),
            (Structure::TopField, Structure::BottomField)
                | (Structure::BottomField, Structure::TopField)
        ),
        _ => true,
    }
}

/// Whether FFmpeg finds the mark of the `TMPGEnc` encoder after a user data start code in `data`
/// (`mpeg_decode_user_data` in `libavcodec/mpeg12dec.c`). FFmpeg reads user data on to the end of
/// the packet, start codes included, and looks for the mark at its first `MARK_POSITIONS`
/// positions where more than 29 bytes follow the start code. psecheck looks at those positions
/// however many bytes follow.
fn turns_on_an_encoder_workaround(data: &[u8]) -> bool {
    start_codes(data)
        .filter_map(|after_prefix| after_prefix.strip_prefix(&[code::USER_DATA]))
        .any(|user_data| holds_the_mark(where_ffmpeg_looks(user_data)))
}

/// The bytes after a user data start code that FFmpeg compares with the mark.
fn where_ffmpeg_looks(user_data: &[u8]) -> &[u8] {
    &user_data[..user_data.len().min(MARK_POSITIONS + TMPGENC_MARK.len() - 1)]
}

/// How many positions from the start of user data FFmpeg looks for the mark at.
const MARK_POSITIONS: usize = 20;

/// Whether `bytes` hold the mark of the `TMPGEnc` encoder.
fn holds_the_mark(bytes: &[u8]) -> bool {
    bytes
        .windows(TMPGENC_MARK.len())
        .any(|window| window == TMPGENC_MARK)
}

/// The mark of the `TMPGEnc` encoder in user data.
const TMPGENC_MARK: &[u8] = b"\0TMPGEXS\0";

/// Whether `data` starts with the start code `code`.
fn starts_with(data: &[u8], code: u8) -> bool {
    data.strip_prefix(&START_CODE_PREFIX[..])
        .and_then(<[u8]>::first)
        .is_some_and(|&first| first == code)
}

/// Whether a packet ends in a sequence end code that follows the last slice of a picture, with
/// nothing after it.
fn ends_in_a_sequence_end_code(data: &[u8]) -> bool {
    data.strip_suffix(&SEQUENCE_END_CODE[..])
        .is_some_and(ends_in_a_slice)
}

/// Whether the last start code in `data` is a slice's.
fn ends_in_a_slice(data: &[u8]) -> bool {
    data.windows(START_CODE_PREFIX.len())
        .rposition(|prefix| prefix == START_CODE_PREFIX)
        .and_then(|at| data.get(at + START_CODE_PREFIX.len()))
        .is_some_and(|code| code::SLICES.contains(code))
}

/// Whether a packet may follow zero bytes that are stuffing: it starts with a picture header or a
/// sequence header, so the zeros cannot stand where a sequence header was.
fn may_follow_stuffing(data: &[u8]) -> bool {
    starts_with(data, code::PICTURE) || starts_with(data, code::SEQUENCE_HEADER)
}

/// How many zero bytes `data` ends in.
fn zero_bytes_at_the_end(data: &[u8]) -> usize {
    data.iter().rev().take_while(|&&byte| byte == 0).count()
}

/// Where the first start code in `data` begins.
fn find_start_code(data: &[u8]) -> Option<usize> {
    data.windows(START_CODE_PREFIX.len())
        .position(|prefix| prefix == START_CODE_PREFIX)
}

/// The length of an MPEG-1 video packet without the stuffing at its end, when its last start
/// code is a slice's and it ends in at least [`FEWEST_STUFFING_BYTES`] zero bytes. Any other
/// packet keeps its length.
///
/// The byte that holds the first zero bit after the last set bit stays: the end-of-block code
/// `10` that ends most macroblocks can put the last bit of the slice there. A zero byte that was
/// part of the slice after all makes FFmpeg read beyond the end and report it, so a cut that is
/// too short refuses the file and never hides damage.
fn length_without_stuffing(data: &[u8]) -> usize {
    let zero_bytes = zero_bytes_at_the_end(data);
    let set = data.len() - zero_bytes;
    // The code byte of the last start code must be among the set bytes: a start code at the
    // very end whose code is 0 is no slice.
    if zero_bytes < FEWEST_STUFFING_BYTES || !ends_in_a_slice(&data[..set]) {
        return data.len();
    }
    let ends_in_a_set_bit = data[set - 1] & 1 == 1;
    set + usize::from(ends_in_a_set_bit)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `picture_rate` codes of 2.4.3.2.
    const RATE_24: u8 = 2;
    const RATE_25: u8 = 3;
    const RATE_29_97: u8 = 4;

    /// `picture_coding_type` codes of 2.4.3.4.
    const I: u8 = 1;
    const P: u8 = 2;
    const B: u8 = 3;

    /// The start of a slice: its start code and two bytes of macroblock data that end in two
    /// zero bits.
    const SLICE: [u8; 6] = [0, 0, 1, 1, 0x12, 0xc4];
    /// User data with one byte, 2.4.2.1.
    const USER_DATA: [u8; 5] = [0, 0, 1, 0xb2, 0x55];
    /// Zero bytes enough to be left out.
    const STUFFING: [u8; 4] = [0; 4];

    /// A time code: seconds and pictures, hours and minutes 0 unless set.
    #[derive(Clone, Copy, Default)]
    struct TimeCode {
        drop_frame: bool,
        hours: u32,
        minutes: u32,
        seconds: u32,
        pictures: u32,
        broken_link: bool,
    }

    fn at(seconds: u32, pictures: u32) -> TimeCode {
        TimeCode {
            seconds,
            pictures,
            ..TimeCode::default()
        }
    }

    fn sequence_header(rate: u8) -> Vec<u8> {
        let mut header = vec![
            0,
            0,
            1,
            code::SEQUENCE_HEADER,
            0x04,
            0x00,
            0x20,
            0x10 | rate,
        ];
        header.extend([0xff, 0xff, 0xe0, 0x00]);
        header
    }

    fn group(time_code: TimeCode) -> Vec<u8> {
        let bits = (u32::from(time_code.drop_frame) << 31)
            | (time_code.hours << 26)
            | (time_code.minutes << 20)
            | (1 << 19)
            | (time_code.seconds << 13)
            | (time_code.pictures << 7)
            | (u32::from(time_code.broken_link) << 5);
        [&[0, 0, 1, code::GROUP][..], &bits.to_be_bytes()].concat()
    }

    /// A packet with one picture, its temporal reference, its coding type and one slice, with
    /// stuffing after it or not.
    fn coded_picture(reference: u16, coding_type: u8, stuffed: bool) -> Vec<u8> {
        let [high, low] = (reference << 6).to_be_bytes();
        let header = [
            0,
            0,
            1,
            code::PICTURE,
            high,
            low | (coding_type << 3),
            0xff,
            0xf8,
        ];
        let stuffing: &[u8] = if stuffed { &STUFFING } else { &[] };
        [&header[..], &SLICE, stuffing].concat()
    }

    /// The packets of a group: `header` before its first picture, a picture per reference, and
    /// stuffing after the pictures `stuffed` names. A picture is a B picture when a picture
    /// before it has a higher reference, as an encoder codes them, and an I or P picture
    /// otherwise.
    fn packets(header: &[u8], references: &[u16], stuffed: &[u16]) -> Vec<Vec<u8>> {
        let mut packets: Vec<Vec<u8>> = references
            .iter()
            .enumerate()
            .map(|(at, &reference)| {
                let shown_later = references[..at].iter().any(|&before| before > reference);
                let coding_type = match (at, shown_later) {
                    (0, _) => I,
                    (_, true) => B,
                    (_, false) => P,
                };
                coded_picture(reference, coding_type, stuffed.contains(&reference))
            })
            .collect();
        packets[0].splice(0..0, header.iter().copied());
        packets
    }

    /// What is decided for the first stuffed packet of a stream.
    fn decision(packets: &[Vec<u8>]) -> Result<(), Unproven> {
        let mut groups = Groups::default();
        let stuffed: Vec<Stuffed> = packets
            .iter()
            .filter_map(|packet| groups.read(packet))
            .collect();
        groups.end();
        groups
            .decision(stuffed[0])
            .expect("a decision at the end of the stream")
    }

    /// A first group of pictures from `first` at 25 pictures per second, with stuffing after
    /// the picture `stuffed`, and a second group from `second`. A sequence header starts each.
    fn two_groups(
        first: TimeCode,
        references: &[u16],
        stuffed: u16,
        second: TimeCode,
    ) -> Vec<Vec<u8>> {
        let header = |time_code| [sequence_header(RATE_25), group(time_code)].concat();
        [
            packets(&header(first), references, &[stuffed]),
            packets(&header(second), &[0], &[]),
        ]
        .concat()
    }

    #[test]
    fn stuffing_in_a_group_that_the_next_group_confirms_is_left_out() {
        let all = two_groups(at(0, 0), &[0, 2, 1], 2, at(0, 3));
        let mut groups = Groups::default();
        let stuffed: Vec<Option<Stuffed>> = all.iter().map(|packet| groups.read(packet)).collect();
        let first = stuffed[1].expect("the second packet has stuffing");
        // A picture header of 8 bytes and a slice of 6.
        assert_eq!(first.length, 14);
        assert_eq!([stuffed[0], stuffed[2], stuffed[3]], [None; 3]);
        // The second group's header decides the first group.
        assert_eq!(groups.decision(first), Some(Ok(())));
        // Stuffing after the last picture of the group, as in the clip of issue 38.
        assert_eq!(
            decision(&two_groups(at(0, 0), &[0, 2, 1], 1, at(0, 3))),
            Ok(())
        );
    }

    #[test]
    fn a_group_is_decided_only_when_it_ends() {
        let all = two_groups(at(0, 0), &[0, 2, 1], 0, at(0, 3));
        let mut groups = Groups::default();
        let first = groups.read(&all[0]).expect("stuffing");
        groups.read(&all[1]);
        groups.read(&all[2]);
        assert_eq!(groups.decision(first), None);
        groups.read(&all[3]);
        assert_eq!(groups.decision(first), Some(Ok(())));
    }

    #[test]
    fn a_next_group_one_picture_off_shows_a_missing_picture() {
        for next in [at(0, 2), at(0, 4)] {
            assert_eq!(
                decision(&two_groups(at(0, 0), &[0, 2, 1], 1, next)),
                Err(Unproven::TimeCode)
            );
        }
    }

    /// What is decided for a first group from 00:00:00:00 at 25 pictures per second with the
    /// given pictures, stuffing after the first, and a next group `next` pictures on.
    fn coded_group(pictures: &[(u16, u8)], next: u32) -> Result<(), Unproven> {
        let mut first: Vec<Vec<u8>> = pictures
            .iter()
            .enumerate()
            .map(|(at, &(reference, coding_type))| coded_picture(reference, coding_type, at == 0))
            .collect();
        first[0].splice(0..0, [sequence_header(RATE_25), group(at(0, 0))].concat());
        let second = [sequence_header(RATE_25), group(at(0, next))].concat();
        decision(&[first, packets(&second, &[0], &[])].concat())
    }

    #[test]
    fn temporal_references_in_the_order_the_pictures_are_shown_complete_a_group() {
        // The second group of the fixture mpeg1.m1v, and a group of I and P pictures only.
        assert_eq!(coded_group(&[(1, I), (0, B), (3, P), (2, B)], 4), Ok(()));
        assert_eq!(coded_group(&[(0, I), (1, P), (2, P)], 3), Ok(()));
    }

    #[test]
    fn a_b_picture_shown_out_of_its_order_shows_a_missing_picture() {
        // I0 P2 B1 with the P picture overwritten with zeros: the B picture, shown at once, comes
        // before the I picture that its reference puts first. The count alone would match.
        assert_eq!(coded_group(&[(0, I), (1, B)], 2), Err(Unproven::References));
    }

    #[test]
    fn a_forbidden_or_reserved_coding_type_leaves_a_group_unproven() {
        for coding_type in [0, 5, 7] {
            assert_eq!(
                coded_group(&[(0, I), (1, coding_type)], 2),
                Err(Unproven::References),
                "{coding_type}"
            );
        }
    }

    #[test]
    fn temporal_references_other_than_0_to_n_minus_1_show_a_missing_picture() {
        for references in [&[0, 3, 1][..], &[0, 0, 1], &[1, 2, 3]] {
            assert_eq!(
                decision(&two_groups(at(0, 0), references, references[2], at(0, 3))),
                Err(Unproven::References),
                "{references:?}"
            );
        }
    }

    #[test]
    fn a_group_longer_than_temporal_references_can_number_is_not_complete() {
        let references: Vec<u16> = (0..1024).collect();
        let header = [sequence_header(RATE_25), group(at(0, 0))].concat();
        let mut groups = Groups::default();
        let mut all = packets(&header, &references, &[0]);
        let first = groups.read(&all.remove(0)).expect("stuffing");
        for packet in &all {
            groups.read(packet);
        }
        // 1,024 pictures can still be complete.
        assert_eq!(groups.decision(first), None);
        groups.read(&coded_picture(0, I, false));
        assert_eq!(groups.decision(first), Some(Err(Unproven::References)));
    }

    #[test]
    fn a_drop_frame_time_code_proves_nothing() {
        let header = |time_code| [sequence_header(RATE_29_97), group(time_code)].concat();
        let dropping = |pictures| TimeCode {
            drop_frame: true,
            ..at(0, pictures)
        };
        let groups = |first, second| {
            [
                packets(&header(first), &[0, 1], &[1]),
                packets(&header(second), &[0], &[]),
            ]
            .concat()
        };
        assert_eq!(decision(&groups(at(0, 0), at(0, 2))), Ok(()));
        assert_eq!(
            decision(&groups(dropping(0), at(0, 2))),
            Err(Unproven::NoCount)
        );
        assert_eq!(
            decision(&groups(at(0, 0), dropping(2))),
            Err(Unproven::NextNotCounted)
        );
    }

    #[test]
    fn a_broken_link_proves_nothing() {
        let broken = |pictures| TimeCode {
            broken_link: true,
            ..at(0, pictures)
        };
        assert_eq!(
            decision(&two_groups(broken(0), &[0, 2, 1], 1, at(0, 3))),
            Err(Unproven::NoCount)
        );
        assert_eq!(
            decision(&two_groups(at(0, 0), &[0, 2, 1], 1, broken(3))),
            Err(Unproven::NextNotCounted)
        );
    }

    #[test]
    fn a_time_code_counts_29_97_pictures_per_second_as_30() {
        let header = |time_code| [sequence_header(RATE_29_97), group(time_code)].concat();
        let all = [
            packets(&header(at(0, 29)), &[0], &[0]),
            packets(&header(at(1, 0)), &[0], &[]),
        ]
        .concat();
        assert_eq!(decision(&all), Ok(()));
    }

    #[test]
    fn a_rate_that_changes_between_groups_proves_nothing() {
        // 24 pictures at 25 per second end at 00:00:00:24, and at 24 per second at 00:00:01:00.
        let references: Vec<u16> = (0..24).collect();
        let first = [sequence_header(RATE_25), group(at(0, 0))].concat();
        for (rate, next, expected) in [
            (RATE_25, at(0, 24), Ok(())),
            (RATE_24, at(1, 0), Err(Unproven::NextNotCounted)),
        ] {
            let second = [sequence_header(rate), group(next)].concat();
            let all = [
                packets(&first, &references, &[23]),
                packets(&second, &[0], &[]),
            ]
            .concat();
            assert_eq!(decision(&all), expected);
        }
    }

    #[test]
    fn stuffing_proves_nothing_unless_a_picture_or_a_sequence_header_follows_it() {
        // Zeros there may stand where a sequence header was; a picture or a sequence header
        // after them shows that none was.
        let first = [sequence_header(RATE_25), group(at(0, 0))].concat();
        for (second, expected) in [
            ([sequence_header(RATE_25), group(at(0, 2))].concat(), Ok(())),
            (group(at(0, 2)), Err(Unproven::NextPacket)),
            (
                [&USER_DATA[..], &group(at(0, 2))].concat(),
                Err(Unproven::NextPacket),
            ),
        ] {
            let all = [packets(&first, &[0, 1], &[1]), packets(&second, &[0], &[])].concat();
            assert_eq!(decision(&all), expected, "{second:x?}");
        }
    }

    #[test]
    fn a_picture_outside_a_group_proves_nothing() {
        let all = [
            packets(&sequence_header(RATE_25), &[0], &[0]),
            packets(
                &[sequence_header(RATE_25), group(at(0, 1))].concat(),
                &[0],
                &[],
            ),
        ]
        .concat();
        assert_eq!(decision(&all), Err(Unproven::NoCount));
    }

    #[test]
    fn a_reserved_picture_rate_proves_nothing() {
        for rate in [0, 9, 15] {
            let header = [sequence_header(rate), group(at(0, 0))].concat();
            let all = [
                packets(&header, &[0], &[0]),
                packets(
                    &[sequence_header(rate), group(at(0, 1))].concat(),
                    &[0],
                    &[],
                ),
            ]
            .concat();
            assert_eq!(decision(&all), Err(Unproven::NoCount), "{rate}");
        }
    }

    #[test]
    fn stuffing_in_the_last_group_proves_nothing() {
        let header = [sequence_header(RATE_25), group(at(0, 0))].concat();
        assert_eq!(
            decision(&packets(&header, &[0, 2, 1], &[2])),
            Err(Unproven::LastGroup)
        );
    }

    #[test]
    fn a_time_code_that_wraps_proves_nothing() {
        // Two pictures after 23:59:59:23 at 25 pictures per second is 00:00:00:00 of the next
        // day.
        let late = |hours| TimeCode {
            hours,
            minutes: 59,
            ..at(59, 23)
        };
        let next = |hours| TimeCode { hours, ..at(0, 0) };
        assert_eq!(
            decision(&two_groups(late(23), &[0, 1], 1, next(0))),
            Err(Unproven::TimeCode)
        );
        // An hour earlier, the same count works.
        assert_eq!(
            decision(&two_groups(late(22), &[0, 1], 1, next(23))),
            Ok(())
        );
    }

    #[test]
    fn a_group_without_stuffing_is_not_decided() {
        let header = [
            sequence_header(0),
            group(TimeCode {
                drop_frame: true,
                ..at(0, 0)
            }),
        ]
        .concat();
        let mut groups = Groups::default();
        for packet in [
            packets(&header, &[3, 3], &[]),
            packets(&group(at(0, 0)), &[0], &[]),
        ]
        .concat()
        {
            assert_eq!(groups.read(&packet), None);
        }
        groups.end();
        assert!(groups.decided.is_empty());
    }

    #[test]
    fn a_held_packet_waits_for_its_group_and_the_packets_after_it_wait_behind_it() {
        // Stuffing after the last picture of the first group, the third packet.
        let all = two_groups(at(0, 0), &[0, 2, 1], 1, at(0, 3));
        let mut held = HeldPackets::mpeg1(&[]);
        held.hold(all[0].clone());
        assert_eq!(held.release(), Some((all[0].clone(), Ok(None))));
        held.hold(all[1].clone());
        held.hold(all[2].clone());
        assert_eq!(held.release(), Some((all[1].clone(), Ok(None))));
        assert_eq!(held.release(), None);
        held.hold(all[3].clone());
        // A picture header of 8 bytes and a slice of 6.
        assert_eq!(
            held.release(),
            Some((
                all[2].clone(),
                Ok(Some(Shortened {
                    length: 14,
                    stuffing: true,
                }))
            ))
        );
        assert_eq!(held.release(), Some((all[3].clone(), Ok(None))));
        assert!(held.is_empty());
    }

    #[test]
    fn a_held_packet_whose_group_is_not_shown_complete_is_sent_whole() {
        let all = two_groups(at(0, 0), &[0, 2, 1], 1, at(0, 4));
        let mut held = HeldPackets::mpeg1(&[]);
        for packet in &all {
            held.hold(packet.clone());
        }
        let released: Vec<_> = std::iter::from_fn(|| held.release()).collect();
        assert_eq!(
            released,
            all.into_iter()
                .map(|packet| (packet, Ok(None)))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn stuffing_in_the_last_group_is_sent_whole_when_the_stream_ends() {
        let header = [sequence_header(RATE_25), group(at(0, 0))].concat();
        let all = packets(&header, &[0, 1], &[0]);
        let mut held = HeldPackets::mpeg1(&[]);
        for packet in &all {
            held.hold(packet.clone());
        }
        assert_eq!(held.release(), None);
        held.end();
        assert_eq!(held.release(), Some((all[0].clone(), Ok(None))));
        assert_eq!(held.release(), Some((all[1].clone(), Ok(None))));
        assert_eq!(held.release(), None);
    }

    #[test]
    fn packets_of_other_codecs_pass_straight_through() {
        let packet = coded_picture(0, I, true);
        let mut held = HeldPackets::passing();
        held.hold(packet.clone());
        assert_eq!(held.release(), Some((packet, Ok(None))));
    }

    /// The first packet of a sequence: its sequence header, a group header that is closed or
    /// open, and a picture.
    fn new_sequence(closed: bool, coding_type: u8) -> Vec<u8> {
        let mut group = group(at(0, 0));
        let flags = group.len() - 1;
        group[flags] |= u8::from(closed) * CLOSED_GOP;
        [
            sequence_header(RATE_25),
            group,
            coded_picture(0, coding_type, false),
        ]
        .concat()
    }

    /// `closed_gop` in the last byte of a group header, 2.4.2.4.
    const CLOSED_GOP: u8 = 0x40;

    /// The parts of each packet sent, in order, after the stream has ended: `Ok(None)` for a
    /// packet sent whole.
    fn sent(
        packets: &[Vec<u8>],
        held: &mut HeldPackets<Vec<u8>>,
    ) -> Vec<Result<Option<Shortened>, Misread>> {
        for packet in packets {
            held.hold(packet.clone());
        }
        held.end();
        std::iter::from_fn(|| held.release())
            .map(|(_, shortened)| shortened)
            .collect()
    }

    /// A packet with a picture of the coding type and one slice, 14 bytes, then a sequence end
    /// code.
    fn picture_and_end_code(coding_type: u8) -> Vec<u8> {
        [
            coded_picture(1, coding_type, false),
            SEQUENCE_END_CODE.to_vec(),
        ]
        .concat()
    }

    /// What is sent of a packet from [`picture_and_end_code`] whose code is left out.
    const WITHOUT_END_CODE: Result<Option<Shortened>, Misread> = Ok(Some(Shortened {
        length: 14,
        stuffing: false,
    }));

    #[test]
    fn a_sequence_end_code_at_the_end_of_the_stream_is_left_out() {
        for mut held in [HeldPackets::mpeg1(&[]), HeldPackets::mpeg2(&[])] {
            assert_eq!(
                sent(&[new_sequence(true, I), picture_and_end_code(P)], &mut held),
                [Ok(None), WITHOUT_END_CODE]
            );
        }
    }

    #[test]
    fn a_sequence_end_code_waits_for_the_picture_after_the_first_i_picture() {
        let last = picture_and_end_code(P);
        let mut held = HeldPackets::mpeg2(&[]);
        let first = new_sequence(true, I);
        held.hold(first.clone());
        assert_eq!(held.release(), Some((first, Ok(None))));
        held.hold(last.clone());
        assert_eq!(held.release(), None);
        held.hold(new_sequence(true, I));
        assert_eq!(held.release(), None);
        held.hold(coded_picture(1, P, false));
        assert_eq!(held.release(), Some((last, WITHOUT_END_CODE)));
    }

    #[test]
    fn a_new_sequence_must_start_with_an_i_picture_that_no_b_picture_follows() {
        // A B picture after the first I picture predicts from the picture before the code in an
        // open group, and only from the I picture in a closed one, which the headers cannot
        // prove: so both keep the code.
        let last = picture_and_end_code(P);
        for closed in [true, false] {
            for (first, after, expected) in [
                (I, Some(P), WITHOUT_END_CODE),
                (I, Some(I), WITHOUT_END_CODE),
                (I, None, WITHOUT_END_CODE),
                (I, Some(B), Err(Misread::BPicture)),
                (P, Some(P), Err(Misread::NoIPicture)),
                (B, Some(P), Err(Misread::NoIPicture)),
            ] {
                let mut packets = vec![
                    new_sequence(true, I),
                    last.clone(),
                    new_sequence(closed, first),
                ];
                packets.extend(after.map(|coding_type| coded_picture(1, coding_type, false)));
                assert_eq!(
                    sent(&packets, &mut HeldPackets::mpeg2(&[]))[1],
                    expected,
                    "closed {closed}, {first} then {after:?}"
                );
            }
        }
        // A sequence without a group header, as MPEG-2 allows.
        let bare = [sequence_header(RATE_25), coded_picture(0, I, false)].concat();
        for (after, expected) in [(P, WITHOUT_END_CODE), (B, Err(Misread::BPicture))] {
            assert_eq!(
                sent(
                    &[
                        bare.clone(),
                        last.clone(),
                        bare.clone(),
                        coded_picture(1, after, false)
                    ],
                    &mut HeldPackets::mpeg2(&[])
                )[1],
                expected,
                "{after}"
            );
        }
    }

    /// `picture_structure` of a picture coding extension, 6.3.10 of ISO/IEC 13818-2.
    const TOP_FIELD: u8 = 1;
    const BOTTOM_FIELD: u8 = 2;
    const FRAME: u8 = 3;
    /// The reserved `picture_structure`.
    const RESERVED: u8 = 0;

    /// A packet with a picture as `coded_picture` makes it, with a picture coding extension of
    /// the structure after its header, 6.2.3.1 of ISO/IEC 13818-2.
    fn structured_picture(reference: u16, coding_type: u8, structure: u8) -> Vec<u8> {
        let mut packet = coded_picture(reference, coding_type, false);
        let after_header = packet.len() - SLICE.len();
        let extension = [
            0,
            0,
            1,
            code::EXTENSION,
            0x8f,
            0xff,
            0xf0 | structure,
            0x00,
            0x80,
        ];
        packet.splice(after_header..after_header, extension);
        packet
    }

    #[test]
    fn the_picture_after_the_first_i_picture_is_the_next_frame() {
        // An I frame coded as two fields is two pictures, which a container may store in two
        // packets. The picture after its second field is the one that may predict from before
        // the code, and this check does not follow fields: so a field I picture keeps the code.
        let before = [sequence_extension(false), group(at(0, 0))].concat();
        let sequence = |first: &[u8]| [&sequence_header(RATE_25)[..], &before, first].concat();
        let last = picture_and_end_code(P);
        for (after, expected) in [
            (
                vec![
                    sequence(&structured_picture(0, I, FRAME)),
                    coded_picture(1, P, false),
                ],
                WITHOUT_END_CODE,
            ),
            (
                vec![
                    sequence(&structured_picture(0, I, FRAME)),
                    coded_picture(1, B, false),
                ],
                Err(Misread::BPicture),
            ),
            (
                vec![
                    sequence(&structured_picture(0, I, TOP_FIELD)),
                    structured_picture(0, P, BOTTOM_FIELD),
                    structured_picture(1, B, TOP_FIELD),
                ],
                Err(Misread::FieldPicture),
            ),
            (
                vec![sequence(
                    &[
                        structured_picture(0, I, BOTTOM_FIELD),
                        structured_picture(0, I, TOP_FIELD),
                    ]
                    .concat(),
                )],
                Err(Misread::FieldPicture),
            ),
            // A packet that holds the picture after the I picture too.
            (
                vec![sequence(
                    &[coded_picture(0, I, false), coded_picture(1, B, false)].concat(),
                )],
                Err(Misread::BPicture),
            ),
            (
                vec![sequence(
                    &[coded_picture(0, I, false), coded_picture(1, P, false)].concat(),
                )],
                WITHOUT_END_CODE,
            ),
        ] {
            let packets = [
                vec![sequence(&coded_picture(0, I, false)), last.clone()],
                after,
            ]
            .concat();
            assert_eq!(
                sent(&packets, &mut HeldPackets::mpeg2(&[]))[1],
                expected,
                "{packets:x?}"
            );
        }
    }

    /// An MPEG-2 sequence extension with `low_delay` set or not, 6.2.2.3 of ISO/IEC 13818-2.
    fn sequence_extension(low_delay: bool) -> Vec<u8> {
        vec![
            0,
            0,
            1,
            code::EXTENSION,
            0x14,
            0x8a,
            0,
            0x01,
            0,
            u8::from(low_delay) << 7,
        ]
    }

    /// An MPEG-2 sequence display extension with a colour description, 6.2.2.4 of
    /// ISO/IEC 13818-2.
    fn sequence_display_extension(colour_primaries: u8) -> Vec<u8> {
        vec![
            0,
            0,
            1,
            code::EXTENSION,
            0x23,
            colour_primaries,
            1,
            1,
            0x0b,
            0x42,
            0x12,
            0x00,
        ]
    }

    /// A sequence with the extensions `extensions` after its header, `after_group` after its
    /// group header and an I picture.
    fn sequence(rate: u8, extensions: &[u8], after_group: &[u8]) -> Vec<u8> {
        [
            sequence_header(rate),
            extensions.to_vec(),
            group(at(0, 0)),
            after_group.to_vec(),
            coded_picture(0, I, false),
        ]
        .concat()
    }

    /// What becomes of a sequence end code after a picture of the sequence `before` and before
    /// the sequence `next`.
    fn end_code_between(before: &[u8], next: &[u8]) -> Result<Option<Shortened>, Misread> {
        let packets = [
            before.to_vec(),
            picture_and_end_code(P),
            next.to_vec(),
            coded_picture(1, P, false),
        ];
        sent(&packets, &mut HeldPackets::mpeg2(&[]))[1]
    }

    #[test]
    fn a_new_sequence_must_repeat_the_parameters_of_the_one_before() {
        // FFmpeg reads the new sequence as part of the one before and keeps fields of it that
        // the new one may not set again.
        let mpeg2 = sequence_extension(false);
        let before = sequence(RATE_25, &mpeg2, &[]);
        for (next, expected) in [
            (before.clone(), WITHOUT_END_CODE),
            (
                sequence(RATE_25, &[&USER_DATA[..], &mpeg2[..]].concat(), &[]),
                WITHOUT_END_CODE,
            ),
            (
                sequence(RATE_25, &[&mpeg2[..], &mpeg2[..]].concat(), &[]),
                WITHOUT_END_CODE,
            ),
            (
                sequence(RATE_25, &[&[0][..], &mpeg2[..], &[0, 0]].concat(), &[]),
                WITHOUT_END_CODE,
            ),
            (
                sequence(RATE_25, &sequence_extension(true), &[]),
                Err(Misread::OtherParameters),
            ),
            // An MPEG-1 sequence after an MPEG-2 one.
            (sequence(RATE_25, &[], &[]), Err(Misread::OtherParameters)),
            (
                sequence(RATE_24, &mpeg2, &[]),
                Err(Misread::OtherParameters),
            ),
            // A second sequence header in the same packet that changes `low_delay`.
            (
                sequence(
                    RATE_25,
                    &[
                        &mpeg2[..],
                        &sequence_header(RATE_25),
                        &sequence_extension(true),
                    ]
                    .concat(),
                    &[],
                ),
                Err(Misread::OtherParameters),
            ),
            // A packet whose first picture has `low_delay` set, and whose second sequence header
            // sets it back before the second picture.
            (
                [
                    sequence(RATE_25, &sequence_extension(true), &[]),
                    sequence_header(RATE_25),
                    mpeg2.clone(),
                    coded_picture(1, P, false),
                ]
                .concat(),
                Err(Misread::OtherParameters),
            ),
            (
                [
                    sequence(RATE_25, &mpeg2, &[]),
                    sequence_header(RATE_25),
                    mpeg2.clone(),
                    coded_picture(1, P, false),
                ]
                .concat(),
                WITHOUT_END_CODE,
            ),
        ] {
            assert_eq!(end_code_between(&before, &next), expected, "{next:x?}");
        }
    }

    #[test]
    fn a_new_sequence_must_repeat_the_sequence_display_extension_before_wherever_it_stood() {
        // FFmpeg keeps the colour description of the sequence before where the new one has
        // none, and reads it after a group header too.
        let mpeg2 = sequence_extension(false);
        let display = sequence_display_extension(1);
        let with_display = [&mpeg2[..], &display[..]].concat();
        for before in [
            sequence(RATE_25, &with_display, &[]),
            sequence(RATE_25, &mpeg2, &display),
        ] {
            for (next, expected) in [
                (sequence(RATE_25, &with_display, &[]), WITHOUT_END_CODE),
                (sequence(RATE_25, &mpeg2, &display), WITHOUT_END_CODE),
                (
                    sequence(RATE_25, &mpeg2, &[]),
                    Err(Misread::OtherParameters),
                ),
                // Its first picture without the extension, its second with it.
                (
                    [
                        sequence(RATE_25, &mpeg2, &[]),
                        sequence_header(RATE_25),
                        with_display.clone(),
                        coded_picture(1, P, false),
                    ]
                    .concat(),
                    Err(Misread::OtherParameters),
                ),
                (
                    sequence(
                        RATE_25,
                        &[&mpeg2[..], &sequence_display_extension(5)].concat(),
                        &[],
                    ),
                    Err(Misread::OtherParameters),
                ),
            ] {
                assert_eq!(
                    end_code_between(&before, &next),
                    expected,
                    "{before:x?} then {next:x?}"
                );
            }
        }
    }

    #[test]
    fn a_sequence_end_code_followed_by_anything_but_a_sequence_header_stays() {
        // Only a new sequence may follow the code. Anything else, such as the rest of a slice
        // that the code was written into, or a group of pictures whose sequence header is gone,
        // shows damage.
        let last = picture_and_end_code(P);
        for after in [
            [&SLICE[3..], &SLICE[..]].concat(),
            [group(at(0, 0)), coded_picture(0, I, false)].concat(),
            [vec![0; 12], new_sequence(true, I)].concat(),
        ] {
            assert_eq!(
                sent(&[last.clone(), after.clone()], &mut HeldPackets::mpeg2(&[]))[0],
                Err(Misread::NoSequenceHeaderNext),
                "{after:x?}"
            );
        }
    }

    /// A sequence error code, 2.4.2.1.
    const SEQUENCE_ERROR_CODE: [u8; 4] = [0, 0, 1, 0xb4];

    #[test]
    fn a_sequence_end_code_ffmpeg_reads_past_is_sent_whole_only_at_the_end_of_the_stream() {
        // A code after anything but a slice, or one that bytes follow in its packet, is not
        // where FFmpeg checks it: FFmpeg reads past it and would decode a sequence after it
        // with settings of the one before. At the end of the stream nothing follows it.
        let end = SEQUENCE_END_CODE.to_vec();
        let next = new_sequence(true, I);
        for (packet, alone, followed) in [
            (
                [sequence_header(RATE_25), end.clone()].concat(),
                Ok(None),
                Err(Misread::ReadPast),
            ),
            (end.clone(), Ok(None), Err(Misread::ReadPast)),
            (
                [coded_picture(0, I, false), USER_DATA.to_vec(), end.clone()].concat(),
                Ok(None),
                Err(Misread::ReadPast),
            ),
            (
                [
                    coded_picture(0, I, false),
                    SEQUENCE_ERROR_CODE.to_vec(),
                    end.clone(),
                ]
                .concat(),
                Ok(None),
                Err(Misread::ReadPast),
            ),
            // Bytes after the code in its packet: a new sequence, or anything else.
            (
                [end.clone(), next.clone()].concat(),
                Err(Misread::ReadPast),
                Err(Misread::ReadPast),
            ),
            (
                [picture_and_end_code(P), next.clone()].concat(),
                Err(Misread::ReadPast),
                Err(Misread::ReadPast),
            ),
            (
                [picture_and_end_code(P), vec![0x55]].concat(),
                Err(Misread::ReadPast),
                Err(Misread::ReadPast),
            ),
        ] {
            assert_eq!(
                sent(std::slice::from_ref(&packet), &mut HeldPackets::mpeg2(&[]))[0],
                alone,
                "{packet:x?} alone"
            );
            assert_eq!(
                sent(
                    &[packet.clone(), next.clone()],
                    &mut HeldPackets::mpeg2(&[])
                )[0],
                followed,
                "{packet:x?} followed"
            );
        }
    }

    #[test]
    fn a_code_ffmpeg_reads_past_after_a_new_sequence_stays_too() {
        // The new sequence after a code that is left out ends in a code after user data.
        let packets = [
            new_sequence(true, I),
            picture_and_end_code(P),
            [
                new_sequence(true, I),
                USER_DATA.to_vec(),
                SEQUENCE_END_CODE.to_vec(),
            ]
            .concat(),
            new_sequence(true, I),
        ];
        assert_eq!(
            sent(&packets, &mut HeldPackets::mpeg2(&[])),
            [Ok(None), WITHOUT_END_CODE, Err(Misread::ReadPast), Ok(None)]
        );
    }

    #[test]
    fn a_code_with_bytes_after_it_is_named_before_the_header_after_it() {
        // The sequence after the code has another rate, which the check of sequence headers
        // would refuse too: the code is the cause.
        let packets = [
            new_sequence(true, I),
            [
                SEQUENCE_END_CODE.to_vec(),
                sequence_header(RATE_24),
                group(at(0, 0)),
                coded_picture(0, I, false),
            ]
            .concat(),
        ];
        assert_eq!(
            sent(&packets, &mut HeldPackets::mpeg2(&[])),
            [Ok(None), Err(Misread::ReadPast)]
        );
    }

    #[test]
    fn a_start_code_cut_between_two_packets_is_refused() {
        // FFmpeg reads each packet on its own and sees neither part of a code cut between two,
        // where a decoder that reads the stream whole sees the code.
        let end = SEQUENCE_END_CODE;
        let header = sequence_header(RATE_25);
        let cut = Err(Misread::Cut);
        for (staying, before, after) in [(1, Ok(None), cut), (2, Ok(None), cut), (3, cut, cut)] {
            let packets = [
                new_sequence(true, I),
                [&coded_picture(1, P, false)[..], &end[..staying]].concat(),
                [&end[staying..], &new_sequence(true, I)[..]].concat(),
                [&coded_picture(1, P, false)[..], &header[..staying]].concat(),
                [
                    &header[staying..],
                    &group(at(0, 0)),
                    &coded_picture(0, I, false),
                ]
                .concat(),
            ];
            assert_eq!(
                sent(&packets, &mut HeldPackets::mpeg2(&[])),
                [Ok(None), before, after, before, after],
                "{staying} bytes of each code before the cut"
            );
        }
        // A packet that ends in a start code prefix, or right after a sequence header whose
        // extension FFmpeg would read with the next packet.
        for ending in [&START_CODE_PREFIX[..], &header[..]] {
            let packets = [
                new_sequence(true, I),
                [&coded_picture(1, P, false)[..], ending].concat(),
                new_sequence(true, I),
            ];
            assert_eq!(
                sent(&packets, &mut HeldPackets::mpeg2(&[])),
                [Ok(None), cut, Ok(None)],
                "{ending:x?}"
            );
        }
    }

    #[test]
    fn a_picture_cut_before_a_slice_is_refused() {
        // FFmpeg drops without an error the slices of a packet whose picture header is in the
        // packet before, also where user data or an extension of the picture comes first.
        let picture = coded_picture(1, P, false);
        let header = &picture[..picture.len() - SLICE.len()];
        let quant_matrix_extension = [0, 0, 1, code::EXTENSION, 0x30];
        for after_the_cut in [&[][..], &USER_DATA[..], &quant_matrix_extension[..]] {
            let packets = [
                new_sequence(true, I),
                header.to_vec(),
                [after_the_cut, &SLICE[..]].concat(),
            ];
            assert_eq!(
                sent(&packets, &mut HeldPackets::mpeg2(&[])),
                [Ok(None), Ok(None), Err(Misread::Cut)],
                "{after_the_cut:x?}"
            );
        }
    }

    #[test]
    fn a_packet_after_the_first_starts_with_a_start_code_and_no_part_of_a_picture() {
        // Where FFmpeg's parser cuts a stream into packets, after any zero bytes of stuffing.
        // Nothing comes before the first packet that its first bytes could belong to.
        let first = [&[0x55][..], &new_sequence(true, I)].concat();
        for (next, expected) in [
            (new_sequence(true, I), Ok(None)),
            (
                [group(at(0, 1)), coded_picture(0, I, false)].concat(),
                Ok(None),
            ),
            ([vec![0; 2], coded_picture(1, P, false)].concat(), Ok(None)),
            (
                [USER_DATA.to_vec(), SEQUENCE_END_CODE.to_vec()].concat(),
                Ok(None),
            ),
            (SLICE.to_vec(), Err(Misread::Cut)),
            (SLICE[1..].to_vec(), Err(Misread::Cut)),
            (vec![0; 4], Err(Misread::Cut)),
        ] {
            assert_eq!(
                sent(&[first.clone(), next.clone()], &mut HeldPackets::mpeg2(&[])),
                [Ok(None), expected],
                "{next:x?}"
            );
        }
    }

    #[test]
    fn the_decoder_configuration_holds_the_first_sequence_header() {
        // FFmpeg reads the configuration a container stores for the stream before its first
        // packet, as a sequence that the stream's own headers repeat.
        let mpeg2 = sequence_extension(false);
        let configuration = [sequence_header(RATE_25), mpeg2.clone()].concat();
        for (first, expected) in [
            (sequence(RATE_25, &mpeg2, &[]), Ok(None)),
            (
                [group(at(0, 0)), coded_picture(0, I, false)].concat(),
                Ok(None),
            ),
            (
                sequence(RATE_25, &sequence_extension(true), &[]),
                Err(Misread::ChangedSequence),
            ),
            (sequence(RATE_25, &[], &[]), Err(Misread::ChangedSequence)),
            (
                sequence(RATE_24, &mpeg2, &[]),
                Err(Misread::ChangedSequence),
            ),
        ] {
            assert_eq!(
                sent(
                    std::slice::from_ref(&first),
                    &mut HeldPackets::mpeg2(&configuration)
                ),
                [expected],
                "{first:x?}"
            );
        }
        // An MPEG-1 stream whose configuration has a sequence extension, which makes FFmpeg
        // decode it with MPEG-2 settings it keeps.
        assert_eq!(
            sent(
                &[sequence(RATE_25, &[], &[])],
                &mut HeldPackets::mpeg1(&configuration)
            ),
            [Err(Misread::ChangedSequence)]
        );
    }

    #[test]
    fn a_decoder_configuration_with_a_picture_is_refused() {
        // FFmpeg decodes the configuration before the first packet and puts out its picture as
        // a frame the stream does not hold.
        let mpeg2 = sequence_extension(false);
        let header = [sequence_header(RATE_25), mpeg2.clone()].concat();
        for (configuration, expected) in [
            (header.clone(), Ok(None)),
            (
                [&header[..], &USER_DATA[..], &group(at(0, 0))].concat(),
                Ok(None),
            ),
            (
                [header.clone(), group(at(0, 0)), coded_picture(0, I, false)].concat(),
                Err(Misread::Configuration),
            ),
            (
                [&header[..], &SEQUENCE_END_CODE[..]].concat(),
                Err(Misread::Configuration),
            ),
        ] {
            assert_eq!(
                sent(
                    &[sequence(RATE_25, &mpeg2, &[])],
                    &mut HeldPackets::mpeg2(&configuration)
                ),
                [expected],
                "{configuration:x?}"
            );
        }
    }

    #[test]
    fn a_sequence_header_that_the_next_start_code_cuts_short_is_refused() {
        // FFmpeg would read the bytes of that start code as the values the header lacks.
        let mpeg2 = sequence_extension(false);
        let header = sequence_header(RATE_25);
        let cut_short = [&header[..header.len() - 1], &mpeg2[..]].concat();
        let whole = [&header[..], &mpeg2[..]].concat();
        for (next, expected) in [
            (whole, Ok(None)),
            (cut_short, Err(Misread::ChangedSequence)),
        ] {
            let next = [next, group(at(0, 1)), coded_picture(0, I, false)].concat();
            assert_eq!(
                sent(
                    &[sequence(RATE_25, &mpeg2, &[]), next.clone()],
                    &mut HeldPackets::mpeg2(&[])
                )[1],
                expected,
                "{next:x?}"
            );
        }
    }

    #[test]
    fn a_packet_with_more_than_one_frame_is_refused() {
        // FFmpeg decodes the first picture of a packet and may drop the rest with no more than
        // a warning. A top and a bottom field of one frame may share a packet.
        let top = structured_picture(1, P, TOP_FIELD);
        let bottom = structured_picture(1, P, BOTTOM_FIELD);
        let frame = structured_picture(2, P, FRAME);
        for (second, expected) in [
            ([&top[..], &bottom[..]].concat(), Ok(None)),
            ([&bottom[..], &top[..]].concat(), Ok(None)),
            (
                [&top[..], &structured_picture(1, P, TOP_FIELD)[..]].concat(),
                Err(Misread::MoreThanOneFrame),
            ),
            (
                [&top[..], &frame[..]].concat(),
                Err(Misread::MoreThanOneFrame),
            ),
            (
                [&top[..], &structured_picture(1, P, RESERVED)[..]].concat(),
                Err(Misread::MoreThanOneFrame),
            ),
            (
                [&frame[..], &bottom[..]].concat(),
                Err(Misread::MoreThanOneFrame),
            ),
            (
                [&frame[..], &structured_picture(3, P, FRAME)[..]].concat(),
                Err(Misread::MoreThanOneFrame),
            ),
            (
                [&top[..], &bottom[..], &frame[..]].concat(),
                Err(Misread::MoreThanOneFrame),
            ),
        ] {
            assert_eq!(
                sent(
                    &[new_sequence(true, I), second.clone()],
                    &mut HeldPackets::mpeg2(&[])
                )[1],
                expected,
                "{second:x?}"
            );
        }
    }

    #[test]
    fn user_data_that_turns_on_an_encoder_workaround_in_ffmpeg_is_refused() {
        // FFmpeg decodes every picture after the mark with another DC precision and intra
        // matrix, in the packets and in the decoder configuration.
        let user_data = |mark: &[u8]| [&USER_DATA[..], &[0; 4], mark, &[0; 20]].concat();
        let marked = user_data(b"\0TMPGEXS\0");
        let other = user_data(b"\0TMPGEXZ\0");
        for (data, expected) in [
            (&other, Ok(None)),
            (&marked, Err(Misread::EncoderWorkaround)),
        ] {
            let packet = [
                &sequence_header(RATE_25)[..],
                data,
                &group(at(0, 0))[..],
                &coded_picture(0, I, false)[..],
            ]
            .concat();
            assert_eq!(
                sent(&[packet], &mut HeldPackets::mpeg1(&[])),
                [expected],
                "{data:x?}"
            );
            let configuration = [&sequence_header(RATE_25)[..], data].concat();
            assert_eq!(
                sent(
                    &[new_sequence(true, I)],
                    &mut HeldPackets::mpeg1(&configuration)
                ),
                [expected],
                "{data:x?} in the configuration"
            );
        }
        // FFmpeg looks for the mark at the first 20 positions after a user data start code,
        // reading on through the start codes after the user data, and nowhere else.
        let ends_in_the_next_prefix = [&USER_DATA[..4], b"\0TMPGEXS", &group(at(0, 0))].concat();
        let after_20_bytes = [&USER_DATA[..], &[0x55; 20], b"\0TMPGEXS\0", &[0; 20]].concat();
        let in_a_slice = [&SLICE[..], &[0; 4], b"\0TMPGEXS\0", &[0x55; 20]].concat();
        assert!(turns_on_an_encoder_workaround(&marked));
        assert!(turns_on_an_encoder_workaround(&ends_in_the_next_prefix));
        assert!(!turns_on_an_encoder_workaround(&after_20_bytes));
        assert!(!turns_on_an_encoder_workaround(&in_a_slice));
    }

    /// `sequence_header` with an intra quantiser matrix of 64 times `value` after it,
    /// 6.2.2.1 of ISO/IEC 13818-2.
    fn with_intra_matrix(value: u8) -> Vec<u8> {
        let mut header = sequence_header(RATE_25);
        let flags = header.len() - 1;
        header[flags] |= LOAD_INTRA_QUANTISER_MATRIX;
        header.extend([value; 64]);
        header
    }

    /// `load_intra_quantiser_matrix` in the last byte of `sequence_header`.
    const LOAD_INTRA_QUANTISER_MATRIX: u8 = 0x02;

    #[test]
    fn a_sequence_header_may_change_only_its_quantiser_matrices() {
        // FFmpeg reads a sequence header that is not after a code it has seen as a repeat of the
        // one before and keeps settings that a header with other values would change.
        let mpeg2 = sequence_extension(false);
        let display = sequence_display_extension(1);
        let with_display = [&mpeg2[..], &display[..]].concat();
        let changed = Err(Misread::ChangedSequence);
        let after = |header: Vec<u8>, extensions: &[u8]| {
            [
                header,
                extensions.to_vec(),
                group(at(0, 2)),
                coded_picture(0, I, false),
            ]
            .concat()
        };
        for (first, next, expected) in [
            (
                sequence(RATE_25, &mpeg2, &[]),
                sequence(RATE_25, &mpeg2, &[]),
                Ok(None),
            ),
            (
                sequence(RATE_25, &mpeg2, &[]),
                after(with_intra_matrix(0x10), &mpeg2),
                Ok(None),
            ),
            (
                after(with_intra_matrix(0x10), &mpeg2),
                after(with_intra_matrix(0x20), &mpeg2),
                Ok(None),
            ),
            (
                sequence(RATE_25, &mpeg2, &[]),
                sequence(RATE_24, &mpeg2, &[]),
                changed,
            ),
            // An MPEG-1 sequence header after an MPEG-2 one, and the other way round.
            (
                sequence(RATE_25, &mpeg2, &[]),
                sequence(RATE_25, &[], &[]),
                changed,
            ),
            (
                sequence(RATE_25, &[], &[]),
                sequence(RATE_25, &mpeg2, &[]),
                changed,
            ),
            (
                sequence(RATE_25, &[], &[]),
                sequence(RATE_25, &[], &[]),
                Ok(None),
            ),
            (
                sequence(RATE_25, &mpeg2, &[]),
                sequence(RATE_25, &sequence_extension(true), &[]),
                changed,
            ),
            // A display extension the stream did not have, after a sequence or a group header.
            (
                sequence(RATE_25, &mpeg2, &[]),
                sequence(RATE_25, &with_display, &[]),
                changed,
            ),
            (
                sequence(RATE_25, &mpeg2, &[]),
                sequence(RATE_25, &mpeg2, &display),
                changed,
            ),
            // A repeat may leave out the display extension, but not change it.
            (
                sequence(RATE_25, &with_display, &[]),
                sequence(RATE_25, &mpeg2, &[]),
                Ok(None),
            ),
            (
                sequence(RATE_25, &with_display, &[]),
                sequence(RATE_25, &with_display, &[]),
                Ok(None),
            ),
            (
                sequence(RATE_25, &with_display, &[]),
                sequence(
                    RATE_25,
                    &[&mpeg2[..], &sequence_display_extension(5)].concat(),
                    &[],
                ),
                changed,
            ),
        ] {
            assert_eq!(
                sent(&[first.clone(), next.clone()], &mut HeldPackets::mpeg2(&[]))[1],
                expected,
                "{first:x?} then {next:x?}"
            );
        }
    }

    #[test]
    fn zero_bytes_before_a_start_code_are_not_part_of_the_header_or_extension_before_them() {
        // They are stuffing, which may stand before any start code.
        let mpeg2 = sequence_extension(false);
        let stuffed = [&[0][..], &mpeg2[..], &[0, 0]].concat();
        for (first, next) in [(&mpeg2, &stuffed), (&stuffed, &mpeg2)] {
            assert_eq!(
                sent(
                    &[sequence(RATE_25, first, &[]), sequence(RATE_25, next, &[])],
                    &mut HeldPackets::mpeg2(&[])
                ),
                [Ok(None), Ok(None)],
                "{first:x?} then {next:x?}"
            );
        }
    }

    #[test]
    fn zero_stuffing_before_a_sequence_end_code_needs_its_group_shown_complete() {
        // MPEG-1: 4 zero bytes between the last slice and the code. The next group's time code
        // counts the first group's pictures in the first stream, and nothing counts them in the
        // second, which ends after the code.
        let first = [sequence_header(RATE_25), group(at(0, 0))].concat();
        let stuffed_end = |reference| {
            [
                coded_picture(reference, P, true),
                SEQUENCE_END_CODE.to_vec(),
            ]
            .concat()
        };
        let confirmed = [
            packets(&first, &[0], &[]),
            vec![stuffed_end(1)],
            packets(
                &[sequence_header(RATE_25), group(at(0, 2))].concat(),
                &[0],
                &[],
            ),
        ]
        .concat();
        let shortened = sent(&confirmed, &mut HeldPackets::mpeg1(&[]));
        // A picture header of 8 bytes and a slice of 6.
        assert_eq!(
            shortened[1],
            Ok(Some(Shortened {
                length: 14,
                stuffing: true,
            }))
        );
        let last = [packets(&first, &[0], &[]), vec![stuffed_end(1)]].concat();
        assert_eq!(
            sent(&last, &mut HeldPackets::mpeg1(&[])),
            [Ok(None), Ok(None)]
        );
    }

    #[test]
    fn zero_bytes_after_the_last_slice_are_left_out() {
        let header = [0, 0, 1, 0, 0x10, 0x08];
        // The slice ends in 0xc4, whose two lowest bits are zero.
        for zeros in [3, 324] {
            let data = [&header[..], &SLICE, &vec![0; zeros]].concat();
            assert_eq!(length_without_stuffing(&data), 12, "{zeros}");
        }
        // The last slice code, 175 or 0xAF.
        let data = [&header[..], &[0, 0, 1, 0xaf, 0x80], &[0; 4]].concat();
        assert_eq!(length_without_stuffing(&data), 11);
    }

    #[test]
    fn the_byte_after_a_last_set_bit_stays() {
        // The slice may end in the zero bit of an end-of-block code in the next byte.
        let data = [&SLICE[..5], &[0x81], &[0; 3]].concat();
        assert_eq!(length_without_stuffing(&data), 7);
    }

    #[test]
    fn fewer_than_three_zero_bytes_stay() {
        assert_eq!(FEWEST_STUFFING_BYTES, 3);
        // A slice of 6 bytes.
        for (zeros, length) in [(1, 7), (2, 8)] {
            let data = [&SLICE[..], &vec![0; zeros]].concat();
            assert_eq!(length_without_stuffing(&data), length, "{zeros}");
        }
    }

    #[test]
    fn a_packet_without_zero_bytes_at_its_end_keeps_its_length() {
        assert_eq!(length_without_stuffing(&SLICE), 6);
    }

    #[test]
    fn zero_bytes_after_a_header_stay() {
        // A sequence end code, a group of pictures start code, and a picture start code whose
        // code byte is itself 0, which leaves no start code to look at.
        for last in [
            &[0, 0, 1, 0xb7, 0, 0, 0][..],
            &[0, 0, 1, 0xb8, 0, 0, 0],
            &[0, 0, 1, 0xb0, 0, 0, 0],
            &[0, 0, 1, 0, 0, 0, 0],
        ] {
            let data = [&SLICE[..], last].concat();
            assert_eq!(length_without_stuffing(&data), data.len(), "{last:?}");
        }
    }

    #[test]
    fn a_packet_of_zero_bytes_keeps_its_length() {
        // Sent with a length of 0, a packet would tell FFmpeg that the stream has ended.
        assert_eq!(length_without_stuffing(&[0; 8]), 8);
        assert_eq!(length_without_stuffing(&[]), 0);
    }
}
