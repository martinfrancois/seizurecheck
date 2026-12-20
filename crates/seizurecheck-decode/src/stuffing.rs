//! Holds the packets of an MPEG-1 or MPEG-2 video stream while seizurecheck reads them, and finds
//! whether the zero bytes a packet carries after its last slice are stuffing.
//!
//! Every packet goes through [`Syntax`], which reads its start codes, headers and slice starts
//! and refuses a stream outside the set seizurecheck gives a verdict for. Why:
//! `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-seizurecheck-reads-itself.md`.
//!
//! ISO/IEC 11172-2 and ISO/IEC 13818-2 let an encoder put any number of zero bytes before a
//! start code (`next_start_code()`, M1 2.3 and M2 5.2.3), and an encoder at a constant bit rate
//! fills each picture up with them. A picture overwritten with zeros looks the same: FFmpeg's
//! parser joins the zeros to the packet before. Zero bytes that are long enough to stand where an
//! element of the stream was therefore count as stuffing only when the temporal references of
//! the pictures shown around them count on, and before a group header when the time code of that
//! group counts the pictures of the one before, or, where that time code cannot be counted, when
//! the group shows its I picture first. The decoder holds back a packet with such zero bytes
//! until that is decided, and refuses the file when it is not shown. Why:
//! `docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md` and
//! `docs/adr/0183-zero-stuffing-is-judged-by-the-order-the-pictures-are-shown-in.md`.
//!
//! A sequence end code at the end of a packet carries no picture, and the decoder leaves it out.
//! [`Syntax`] refuses the stream when what follows the code is not a sequence that every decoder
//! shows the same way. Why:
//! `docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md`.
//!
//! A recording cut out of a longer stream starts inside a sequence and stops inside a picture.
//! [`HeldPackets`] leaves out the packets before the first sequence header and a last picture
//! that stops before its last macroblock row, and counts them in [`LeftOut`]. Why:
//! `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.
//!
//! [`HeldPackets`] also takes where each picture FFmpeg decodes is shown, by its temporal reference
//! within its group, into a [`DisplayOrder`], which finds a hole in display order near the end of
//! the stream by one rule for H.264, HEVC and MPEG video. [`Shown`] follows the same references
//! for another question, whether zero bytes hide a picture. Taking the hole from it would give
//! MPEG video a rule of its own, apart from the one of H.264 and HEVC. Why:
//! `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
//!
//! "M1" is ISO/IEC 11172-2, whose clause numbers follow its Draft International Standard, and
//! "M2" is ISO/IEC 13818-2.

use std::collections::{BTreeMap, VecDeque};

use crate::display_order::{DisplayOrder, Unwrapped};
use crate::info::Rational;
use crate::mpeg_video::{
    CodingType, ForwardReference, GroupHeader, MpegPresentation, Outside, PacketFacts,
    PictureOrder, SEQUENCE_END_CODE, Syntax, frame_rate, holds_a_sequence_end_code,
    holds_a_sequence_header, holds_an_extension_of_a_sequence_header,
};

/// The bits of `temporal_reference`, which counts modulo 1,024, M1 2.4.3.4 and M2 6.3.9.
const TEMPORAL_REFERENCE_BITS: u32 = 10;

/// How many values `temporal_reference` has.
const TEMPORAL_REFERENCES: u16 = 1 << TEMPORAL_REFERENCE_BITS;

/// `frame_rate_code` of 30,000/1,001 pictures per second, the one rate a drop-frame time code
/// is for, M2 6.3.8.
const DROP_FRAME_RATE_CODE: u8 = 4;

/// The picture numbers a drop-frame time code leaves out at the start of each minute that is not
/// a tenth minute, M2 6.3.8.
const DROPPED_EACH_MINUTE: u64 = 2;

/// A drop-frame time code leaves no picture number out at the start of the minutes this divides:
/// 0, 10, 20 and on, M2 6.3.8.
const WHOLE_MINUTE_EVERY: u64 = 10;

/// The most packets the decoder holds back behind zero bytes that are not decided. In a group of
/// pictures they are decided one or two packets later. At the start of a sequence without a
/// group header they wait for the B pictures shown before its first I picture, and
/// `temporal_reference` numbers no more pictures than this.
const MOST_PACKETS_HELD: u64 = TEMPORAL_REFERENCES as u64;

/// Why the zero bytes after a picture are not shown to be stuffing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unproven {
    /// A picture shown after the zero bytes does not have the temporal reference that follows
    /// the picture shown before it.
    References,
    /// The next group's time code is not this group's plus its pictures. Or it cannot say, and
    /// the next group shows a B picture before its I picture: that picture predicts from one
    /// before the zero bytes.
    TimeCode,
    /// The packet after the zero bytes starts with a group header and no sequence header. The
    /// zeros may stand where a sequence header was, which can load other quantiser matrices for
    /// the pictures after it. In MPEG-1 a sequence header comes only right before a group of
    /// pictures, M1 2.4.2.2, and MPEG-2 allows one there, M2 6.2.2.
    NextPacket,
    /// More packets came after the zero bytes than the decoder holds back, and none decided them.
    Held,
}

/// Where a group starts by its time code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Start {
    /// The pictures from 00:00:00:00 to the start.
    pictures: u64,
    /// How many pictures the time code counts in a day, after which it starts again.
    pictures_a_day: u64,
}

/// Where the group with `header` starts, by its time code, M1 2.4.3.3 and M2 6.3.8. `None` when
/// the time code cannot be counted: it has a value its field allows and a clock does not, or the
/// drop-frame flag at another rate than the one it is for.
fn group_start(header: GroupHeader, rate_code: Option<u8>) -> Option<Start> {
    let rate_code = rate_code?;
    // A time code counts whole pictures, at the next whole rate above the stream's when that
    // is a fraction: 24, 30 or 60 pictures a second for 24,000/1,001, 30,000/1,001 and
    // 60,000/1,001, M1 2.4.3.3 and M2 6.3.8.
    let rate = frame_rate(rate_code)?;
    let rate = u64::from(rate.numerator.div_ceil(rate.denominator));
    let (hours, minutes, seconds, pictures) = (
        u64::from(header.hours),
        u64::from(header.minutes),
        u64::from(header.seconds),
        u64::from(header.pictures),
    );
    if hours >= 24 || minutes >= 60 || seconds >= 60 || pictures >= rate {
        return None;
    }
    let whole_minutes = hours * 60 + minutes;
    let counted = (whole_minutes * 60 + seconds) * rate + pictures;
    let pictures_a_day = 24 * 60 * 60 * rate;
    if !header.drop_frame {
        return Some(Start {
            pictures: counted,
            pictures_a_day,
        });
    }
    let dropping_minute = !minutes.is_multiple_of(WHOLE_MINUTE_EVERY);
    if rate_code != DROP_FRAME_RATE_CODE
        || (dropping_minute && seconds == 0 && pictures < DROPPED_EACH_MINUTE)
    {
        return None;
    }
    let dropped = |minutes: u64| DROPPED_EACH_MINUTE * (minutes - minutes / WHOLE_MINUTE_EVERY);
    Some(Start {
        pictures: counted - dropped(whole_minutes),
        pictures_a_day: pictures_a_day - dropped(24 * 60),
    })
}

/// An I or P picture that is decoded and not yet shown.
#[derive(Clone, Copy, Debug)]
struct Waiting {
    /// Its temporal reference.
    reference: u16,
    /// The number of its packet.
    coded_in: u64,
}

/// The pictures of one group of pictures, as far as its time code needs them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Group {
    /// Where it starts, when its time code can be counted.
    start: Option<Start>,
    /// How many pictures it has had.
    pictures: u64,
    /// Whether one of its pictures repeats a field or a frame, so that it is shown for longer
    /// than one picture of the time code.
    repeats: bool,
}

impl Group {
    /// Whether the time code of the group after this one, with the header `next`, counts the
    /// pictures of this one. `None` when it cannot say: a time code that cannot be counted, a
    /// group with a repeated field, a next group that may follow an edit, and a time code that
    /// stands still, which an encoder that does not count writes.
    fn counted_by(&self, next: GroupHeader, next_start: Option<Start>) -> Option<bool> {
        let (start, next_start) = (self.start?, next_start?);
        let a_day = start.pictures_a_day;
        if self.repeats || next.broken_link || a_day != next_start.pictures_a_day {
            return None;
        }
        let on = (next_start.pictures + a_day - start.pictures) % a_day;
        (on != 0).then_some(on == self.pictures % a_day)
    }
}

/// The pictures of one MPEG-1 or MPEG-2 video stream in the order a decoder shows them, packet
/// after packet, and what that order says about the zero bytes between them.
///
/// A decoder shows a B picture as soon as it decodes it, and an I or P picture once it decodes
/// the next I or P picture, or the group or the stream ends. `temporal_reference` numbers the
/// pictures in that order, from 0 after a group header, modulo 1,024, M1 2.4.3.4 and M2 6.3.9.
/// Zeros in place of a picture leave a picture after them shown with a number that does not
/// follow, except in place of the last pictures of a group, which the next group's time code
/// counts. Where that time code cannot say, the zero bytes before a group are stuffing only when
/// the group shows its I picture first: then no picture after the zeros predicts from one before
/// them, and all that zeros there can hide is the end of the group before, as the end of the
/// stream hides it.
#[derive(Debug, Default)]
struct Shown {
    /// `frame_rate_code` of the last sequence header.
    rate_code: Option<u8>,
    /// How many packets were read.
    packets: u64,
    /// The I or P picture decoded last, while it is not shown.
    waiting: Option<Waiting>,
    /// The temporal reference the next picture shown must have. `None` where any is right: at
    /// the start of a stream or of a sequence without a group header.
    next: Option<u16>,
    /// Whether the references count from a picture that is known to come first: a group header
    /// came, or an I or P picture of the sequence was shown. Before that, B pictures shown ahead
    /// of the first I picture count on among themselves and decide nothing.
    anchored: bool,
    /// The number of the packet latest in the stream whose picture was shown.
    latest: Option<u64>,
    /// While no picture of the group that started last was shown and the zero bytes before its
    /// header wait for its I picture to be shown first: the number of the group's first packet.
    to_show_first: Option<u64>,
    /// The group of pictures the last packet is in, when the sequence has had a group header.
    group: Option<Group>,
    /// Whether the last packet ended in zero bytes to decide.
    after_zeros: bool,
    /// The numbers of the packets whose zero bytes are not decided, in the order of the stream.
    undecided: VecDeque<u64>,
    /// What was decided for the zero bytes of each packet that has not been sent.
    decided: BTreeMap<u64, Result<(), Unproven>>,
    /// The number of the last packet that is analysed, when its zero bytes end the stream with
    /// nothing to show that they are stuffing. They are sent all the same.
    end_without_proof: Option<u64>,
}

impl Shown {
    /// Takes in what the next packet holds. Gives the number of the packet when it ends in zero
    /// bytes that need to be shown to be stuffing, and `None` when it has none.
    fn read(&mut self, facts: &PacketFacts) -> Option<u64> {
        let number = self.packets;
        self.packets += 1;
        let after_zeros = std::mem::take(&mut self.after_zeros);
        if let Some(rate_code) = facts.rate {
            self.rate_code = Some(rate_code);
        }
        if let Some(header) = facts.group {
            self.start_group(header, number, after_zeros && facts.rate.is_none());
        }
        if facts.coding_type == CodingType::Bidirectional {
            self.show(facts.reference, number);
        } else if let Some(before) = self.waiting.replace(Waiting {
            reference: facts.reference,
            coded_in: number,
        }) {
            self.anchored = true;
            self.show(before.reference, before.coded_in);
        }
        if let Some(group) = &mut self.group {
            group.pictures += 1;
            group.repeats |= facts.repeats;
        }
        if facts.zeros_to_prove {
            self.undecided.push_back(number);
        }
        if facts.end_code {
            // The sequence ends here. Nothing after it counts its pictures, as at the end of the
            // stream.
            self.end();
            self.group = None;
            self.next = None;
            self.anchored = false;
        } else if self
            .undecided
            .front()
            .is_some_and(|&first| number - first >= MOST_PACKETS_HELD)
        {
            self.decide_all(Err(Unproven::Held));
        }
        self.after_zeros = facts.zeros_to_prove && !facts.end_code;
        facts.zeros_to_prove.then_some(number)
    }

    /// Ends the group before the one that packet `number` starts with `header`, and starts that
    /// one. Every picture of the group before is shown then, so the only zero bytes left to
    /// decide are the ones right before the header.
    fn start_group(&mut self, header: GroupHeader, number: u64, bare_after_zeros: bool) {
        self.show_waiting();
        let start = group_start(header, self.rate_code);
        let counted = self.group.and_then(|group| group.counted_by(header, start));
        if bare_after_zeros {
            self.decide_all(Err(Unproven::NextPacket));
        }
        match counted {
            Some(true) => self.decide_all(Ok(())),
            Some(false) => self.decide_all(Err(Unproven::TimeCode)),
            None => self.to_show_first = self.undecided.back().map(|_| number),
        }
        self.group = Some(Group {
            start,
            ..Group::default()
        });
        self.next = Some(0);
        self.anchored = true;
    }

    /// Ends the sequence: a sequence end code came, or the stream has no more packets. The
    /// pictures left are shown, and nothing after them counts them.
    fn end(&mut self) {
        self.show_waiting();
        self.decide_all(Ok(()));
    }

    /// Ends the stream: it has no more packets, and its last sequence has no end code.
    ///
    /// The zero bytes of the last packet end the stream whatever the pictures left show. The
    /// stream holds no picture after them, and without them it is a stream that stops one
    /// picture earlier, as a recording that stops inside a group of pictures does.
    fn end_stream(&mut self) {
        let last = self
            .undecided
            .back()
            .copied()
            .filter(|number| number + 1 == self.packets);
        self.end();
        if let Some(last) = last
            && let Some(decision) = self.decided.get_mut(&last)
            && decision.is_err()
        {
            *decision = Ok(());
            self.end_without_proof = Some(last);
        }
    }

    /// Ends the stream inside a picture that is left out: `cut_short` is what its packet holds
    /// before its slices, and the file has no more packets.
    ///
    /// The picture comes after the zero bytes that wait, so what it holds decides them as it
    /// does for any picture: a B picture that does not count on, or an I or P picture after
    /// which the one before does not, shows that a picture is missing among the pictures that
    /// are analysed. The picture itself is not shown. Zero bytes that still wait then stand
    /// right before it, and a picture missing in them would be shown after every picture that
    /// is analysed. They end the stream as the zero bytes of a last packet do.
    fn end_inside_a_picture(&mut self, cut_short: &PacketFacts) {
        let number = self.packets;
        self.read(cut_short);
        self.waiting.take_if(|waiting| waiting.coded_in == number);
        self.end_without_proof = self.undecided.front().copied();
        self.decide_all(Ok(()));
    }

    /// Shows the I or P picture that waits, if one does.
    fn show_waiting(&mut self) {
        if let Some(waiting) = self.waiting.take() {
            self.anchored = true;
            self.show(waiting.reference, waiting.coded_in);
        }
    }

    /// Shows the picture with the temporal reference `reference` that packet `coded_in` holds.
    /// When it does not count on from the picture shown before, no zero bytes that wait are
    /// shown to be stuffing. When it does, the zero bytes of every packet before the last one
    /// whose picture was shown are stuffing: a picture missing there would have been shown
    /// before this one.
    fn show(&mut self, reference: u16, coded_in: u64) {
        let counts_on = self.next.is_none_or(|next| next == reference);
        self.next = Some((reference + 1) % TEMPORAL_REFERENCES);
        if !counts_on {
            self.decide_all(Err(Unproven::References));
        }
        if let Some(first) = self.to_show_first.take()
            && first != coded_in
        {
            // A B picture of the new group comes before its I picture. Only the zero bytes
            // before the group's header rest on that order.
            let before = self.undecided.partition_point(|&number| number < first);
            for number in self.undecided.drain(..before) {
                self.decided
                    .entry(number)
                    .or_insert(Err(Unproven::TimeCode));
            }
        }
        let latest = self.latest.map_or(coded_in, |latest| latest.max(coded_in));
        self.latest = Some(latest);
        if !self.anchored {
            return;
        }
        while let Some(first) = self
            .undecided
            .front()
            .copied()
            .filter(|&first| first < latest)
        {
            self.undecided.pop_front();
            self.decided.entry(first).or_insert(Ok(()));
        }
    }

    /// Decides the zero bytes of every packet that waits, unless they already are.
    fn decide_all(&mut self, decision: Result<(), Unproven>) {
        for number in self.undecided.drain(..) {
            self.decided.entry(number).or_insert(decision);
        }
    }

    /// Whether the zero bytes of packet `number` are stuffing: `None` while that is not decided.
    fn decision(&self, number: u64) -> Option<Result<(), Unproven>> {
        self.decided.get(&number).copied()
    }

    /// Whether the zero bytes of packet `number` end the stream with nothing to show that they
    /// are stuffing.
    fn ends_without_proof(&self, number: u64) -> bool {
        self.end_without_proof.is_some_and(|first| first <= number)
    }

    /// Forgets the decision for packet `number`, which has been sent.
    fn forget(&mut self, number: u64) {
        self.decided.remove(&number);
    }
}

/// What a held packet of an MPEG stream inside the set ends in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ending {
    /// Presentation facts from this packet, not the most recently parsed packet.
    presentation: Option<MpegPresentation>,
    /// Where the packet's picture is shown, read even when it has no presentation facts.
    order: Option<PictureOrder>,
    /// The packet's length without the sequence end code it ends in.
    without_end_code: Option<usize>,
    /// The number of the packet, when zero bytes that need to be shown to be stuffing follow its
    /// last slice.
    zeros: Option<u64>,
    /// Whether FFmpeg decodes its B picture with a grey frame in place of the picture before
    /// its group, which the group's closed mark says the picture does not need.
    grey_forward_reference: bool,
}

/// How a packet goes to FFmpeg.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sending {
    /// The bytes sent, from the start of the packet, when the sequence end code at its end is
    /// left out.
    pub(crate) length: Option<usize>,
    /// Whether the packet has zero bytes after its last slice that seizurecheck took for stuffing
    /// on what the stream shows.
    pub(crate) read_as_stuffing: bool,
    /// Whether the packet holds a B picture before the stream's second I or P picture in a
    /// group marked closed, which FFmpeg decodes with a grey frame in place of the picture
    /// before the group. Why:
    /// `docs/adr/0299-the-closed-mark-of-an-mpeg-group-is-checked-through-ffmpegs-motion-vectors.md`.
    pub(crate) grey_forward_reference: bool,
}

/// What is left out at the two ends of an MPEG-1 or MPEG-2 recording that was cut out of a
/// longer stream. seizurecheck's decoder never gets the packets before the first sequence header
/// and the last picture. It gets the B pictures, and FFmpeg leaves them out. Why:
/// `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LeftOut {
    /// The packets before the first one that holds a sequence header, when the stream starts
    /// inside a sequence.
    pub(crate) packets_before_the_first_sequence_header: u64,
    /// The B pictures before the second I or P picture of the stream whose group is not marked
    /// `closed_gop`: they predict from a picture before the stream's first, and FFmpeg leaves
    /// them out.
    pub(crate) b_pictures_without_a_forward_reference: u64,
    /// Whether the stream's last picture stops before its last macroblock row and was left
    /// out.
    pub(crate) last_picture_cut_short: bool,
}

/// Packets read and not yet sent. In an MPEG-1 or MPEG-2 video stream a packet with zero bytes
/// to decide after its last slice waits until they are decided, and the packets after it wait
/// behind it. Packets of other codecs pass straight through.
#[derive(Debug)]
pub(crate) struct HeldPackets<P> {
    /// The syntax of an MPEG-1 or MPEG-2 video stream and the order its pictures are shown in,
    /// and `None` for any other codec.
    stream: Option<(Syntax, Shown)>,
    queue: VecDeque<(P, Result<Ending, Outside>)>,
    /// Whether a packet has been held as the stream's first: one inside the set, or one
    /// outside it that could not be left out as the start of a cut recording.
    started: bool,
    /// The stream's first packet and why it starts inside a sequence, until a packet holds a
    /// sequence header. A stream that never has one is refused for this.
    cut_start: Option<(P, Outside)>,
    /// Whether the decoder configuration is the container's. If not, FFmpeg took it from the
    /// first packet with a sequence header, and a packet before that one has no sequence
    /// header to be read with.
    stored_configuration: bool,
    /// What the packet held last holds before its slices, when its picture stops before its
    /// last macroblock row. If the stream ends there, it is a last picture cut short. If a
    /// packet follows, it is damage.
    may_be_cut_last: Option<PacketFacts>,
    left_out: LeftOut,
    /// Where each picture FFmpeg decodes is shown: by its temporal reference within its group.
    display_order: DisplayOrder,
    /// The temporal references of the pictures before, which wrap around without a group header.
    temporal_references: Unwrapped,
    /// Where the picture held last is shown, while it may be a last picture cut short.
    place_of_the_last: Option<i64>,
    released_presentation: Option<MpegPresentation>,
    released_order: Option<PictureOrder>,
    /// The group of pictures header of the first packet held as the stream's first, when it
    /// has one and its picture is the group's first in display order. Only then is the
    /// header's time code the time code of that picture.
    first_group: Option<GroupHeader>,
}

impl<P: AsRef<[u8]>> HeldPackets<P> {
    /// Packets of an MPEG-1 or MPEG-2 video stream whose decoder is opened with `configuration`,
    /// the decoder configuration the container stores for the stream.
    pub(crate) fn mpeg(configuration: &[u8]) -> Self {
        Self {
            stream: Some((Syntax::opened_with(configuration), Shown::default())),
            ..Self::passing()
        }
    }

    /// Packets of an MPEG-1 or MPEG-2 video stream whose container stores no decoder
    /// configuration. Its decoder is opened with `configuration`, which FFmpeg took from the
    /// first packet with a sequence header while it opened the file.
    pub(crate) fn mpeg_configured_by_a_packet(configuration: &[u8]) -> Self {
        Self {
            stored_configuration: false,
            ..Self::mpeg(configuration)
        }
    }

    /// The pictures per second the first sequence header of an MPEG-1 or MPEG-2 video stream
    /// states, once seizurecheck has read that header.
    pub(crate) fn frame_rate(&self) -> Option<Rational> {
        self.stream
            .as_ref()
            .and_then(|(syntax, _)| syntax.frame_rate())
    }

    /// Whether the stream is MPEG-1 video, once seizurecheck has read its first sequence header.
    pub(crate) fn is_mpeg1(&self) -> bool {
        self.stream
            .as_ref()
            .is_some_and(|(syntax, _)| syntax.is_mpeg1())
    }

    /// Packets of any other video stream, which pass straight through.
    pub(crate) fn passing() -> Self {
        Self {
            stream: None,
            queue: VecDeque::new(),
            started: false,
            cut_start: None,
            stored_configuration: true,
            may_be_cut_last: None,
            left_out: LeftOut::default(),
            display_order: DisplayOrder::default(),
            temporal_references: Unwrapped::default(),
            place_of_the_last: None,
            released_presentation: None,
            released_order: None,
            first_group: None,
        }
    }

    /// Holds the next packet of the stream.
    ///
    /// A stream that starts inside a sequence is read from its first packet that holds a
    /// sequence header: the header sets the size and the quantiser matrices anew, and the
    /// pictures before it need pictures the file does not hold. Those packets are left out.
    /// Why: `docs/adr/0198-an-mpeg-recording-cut-out-of-a-longer-stream-is-analysed-between-its-cuts.md`.
    pub(crate) fn hold(&mut self, packet: P) {
        let Some((syntax, shown)) = &mut self.stream else {
            let passing = Ending {
                presentation: None,
                order: None,
                without_end_code: None,
                zeros: None,
                grey_forward_reference: false,
            };
            self.queue.push_back((packet, Ok(passing)));
            return;
        };
        if self.may_be_cut_last.take().is_some() {
            // The stream goes on after a picture that stops early, so that picture is damage.
            // Decoding ends there, and this packet is never sent.
            return;
        }
        let data = packet.as_ref();
        // Only a packet without a sequence header is left out. FFmpeg reads every packet while
        // it opens the file, and takes the decoder configuration, the frame rate and the
        // colours from the first sequence header it finds. That header has to be the one the
        // stream is read from, so a packet that holds it and cannot start the stream is
        // refused.
        let may_be_left_out = !self.started && !holds_a_sequence_header(data);
        if may_be_left_out && holds_an_extension_of_a_sequence_header(data) {
            // FFmpeg takes the order of the frames, the frame rate and the colours from these
            // extensions too, with or without a sequence header before them.
            let outside = Outside::ExtensionBeforeTheFirstSequenceHeader;
            self.started = true;
            self.cut_start = None;
            self.queue.push_back((packet, Err(outside)));
            return;
        }
        if may_be_left_out && self.cut_start.is_some() {
            self.left_out.packets_before_the_first_sequence_header += 1;
            return;
        }
        let before = may_be_left_out.then(|| syntax.clone());
        let read = syntax.packet(data);
        if let Some(before) = before {
            let comes_before_the_start = match read {
                Err(outside) if outside.starts_inside_a_sequence() => Some(outside),
                // The packet was read with a sequence header that comes after it, so whatever
                // it reads as, it comes before the stream's first.
                _ if !self.stored_configuration => Some(Outside::NoSequenceHeaderFirst),
                _ => None,
            };
            if let Some(outside) = comes_before_the_start {
                *syntax = before;
                self.left_out.packets_before_the_first_sequence_header += 1;
                self.cut_start = Some((packet, outside));
                return;
            }
        }
        let first = !self.started;
        self.started = true;
        self.cut_start = None;
        // A sequence end code after the rows that are left says that the stream did not stop
        // inside the picture.
        self.may_be_cut_last = syntax
            .ended_inside_its_frame()
            .filter(|_| !holds_a_sequence_end_code(data));
        if let Ok(facts) = &read {
            self.left_out.b_pictures_without_a_forward_reference +=
                u64::from(facts.forward_reference == ForwardReference::Missing);
            if first {
                self.first_group = facts.group.filter(|_| facts.reference == 0);
            }
        }
        let ending = read.map(|facts| Ending {
            presentation: syntax.presentation(),
            order: Some(facts.order()),
            without_end_code: facts.end_code.then(|| data.len() - SEQUENCE_END_CODE.len()),
            zeros: shown.read(&facts),
            grey_forward_reference: facts.forward_reference
                == ForwardReference::GreyForAClosedGroup,
        });
        if let Ok(facts) = &read {
            self.follow_display_order(facts);
        }
        self.queue.push_back((packet, ending));
    }

    /// Ends the stream: it has no more packets. A last picture that stops before its last
    /// macroblock row is left out: the recording stops inside it.
    pub(crate) fn end(&mut self) {
        let cut_short = self.may_be_cut_last.take();
        if cut_short.is_some() {
            self.queue.pop_back();
            self.left_out.last_picture_cut_short = true;
        } else if let Some(place) = self.place_of_the_last.take() {
            self.display_order.take(place);
        }
        if let Some((packet, outside)) = self.cut_start.take() {
            self.queue.push_back((packet, Err(outside)));
        }
        match (&mut self.stream, cut_short) {
            (Some((_, shown)), Some(cut_short)) => shown.end_inside_a_picture(&cut_short),
            (Some((_, shown)), None) => shown.end_stream(),
            (None, _) => {}
        }
    }

    /// Takes where the picture of a packet inside the set is shown, unless FFmpeg leaves it
    /// out. A group header starts the temporal references again at 0, the place of the group's
    /// first picture, unless FFmpeg leaves out B pictures of the group. The place of a picture
    /// that may be a last picture cut short waits for the end of the stream.
    fn follow_display_order(&mut self, facts: &PacketFacts) {
        if facts.group.is_some() {
            self.display_order.start_sequence(Some(0));
            self.temporal_references = Unwrapped::default();
        }
        if facts.forward_reference == ForwardReference::Missing {
            self.display_order.forget_origin();
            return;
        }
        let place = self.temporal_references.value(
            u32::from(facts.reference),
            TEMPORAL_REFERENCE_BITS,
            true,
        );
        if self.may_be_cut_last.is_some() {
            self.place_of_the_last = Some(place);
        } else {
            self.display_order.take(place);
        }
    }

    /// How many pictures are missing from a hole in display order near the end of the stream
    /// read so far, or `None` when there is none, the order cannot tell, or the stream is no
    /// MPEG-1 or MPEG-2 video. Why:
    /// `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.
    pub(crate) fn missing_at_the_end(&self) -> Option<u64> {
        self.display_order.missing_at_the_end()
    }

    /// What was left out at the two ends of the stream so far.
    pub(crate) fn left_out(&self) -> LeftOut {
        self.left_out
    }

    /// Whether packets were left out as the start of a cut recording and no packet that holds
    /// a sequence header has come yet.
    pub(crate) fn waits_for_a_sequence_header(&self) -> bool {
        self.cut_start.is_some()
    }

    /// Why the first packet that waits puts the stream outside the set, when it does.
    pub(crate) fn first_outside(&self) -> Option<Outside> {
        self.queue.front().and_then(|(_, ending)| ending.err())
    }

    /// Whether no packet waits.
    pub(crate) fn is_empty(&self) -> bool {
        self.queue.is_empty() && self.cut_start.is_none()
    }

    /// The first packet, when it may be sent, with how to send it, or with why the stream is
    /// outside the set seizurecheck gives a verdict for. `None` while the zero bytes at its end are
    /// not decided.
    ///
    /// Decoding ends at a packet outside the set, so no packet after it decides the zero bytes
    /// that wait. When the packet held last is outside the set, it is the one given, with its
    /// reason, and the packets that waited in front of it are dropped.
    pub(crate) fn release(&mut self) -> Option<(P, Result<Sending, Outside>)> {
        self.released_presentation = None;
        self.released_order = None;
        let ending = self.queue.front()?.1;
        let waits_for_the_end = self.may_be_cut_last.is_some() && self.queue.len() == 1;
        if !waits_for_the_end && let Some(sending) = self.sending(ending) {
            self.released_presentation = ending.ok().and_then(|ending| ending.presentation);
            self.released_order = ending.ok().and_then(|ending| ending.order);
            let (packet, _) = self.queue.pop_front().expect("the front packet is there");
            return Some((packet, sending));
        }
        if self.may_be_cut_last.is_some() {
            // The next packet or the end of the stream says whether the picture is the last.
            return None;
        }
        let outside = self.queue.back()?.1.err()?;
        let (packet, _) = self.queue.drain(..).next_back()?;
        Some((packet, Err(outside)))
    }

    /// Presentation declarations belonging to the packet returned by the last release.
    pub(crate) fn released_presentation(&self) -> Option<MpegPresentation> {
        self.released_presentation
    }

    /// Where the picture of the packet returned by the last release is shown.
    pub(crate) fn released_order(&self) -> Option<PictureOrder> {
        self.released_order
    }

    /// The time code of the group of pictures header before the stream's first picture, as
    /// FFmpeg writes one: `hh:mm:ss:ff`, with `;` before the pictures of a drop-frame time code.
    /// `None` when the first picture read has no such header or is not shown first in its group.
    /// FFmpeg gives a frame the time code of the last header it read, and with a header before
    /// every frame it reads the second before it gives the first frame.
    pub(crate) fn first_group_time_code(&self) -> Option<String> {
        let header = self.first_group?;
        let separator = if header.drop_frame { ';' } else { ':' };
        Some(format!(
            "{:02}:{:02}:{:02}{separator}{:02}",
            header.hours, header.minutes, header.seconds, header.pictures
        ))
    }

    /// How a packet with this ending is sent: `None` while that is undecided.
    fn sending(&mut self, ending: Result<Ending, Outside>) -> Option<Result<Sending, Outside>> {
        let ending = match ending {
            Ok(ending) => ending,
            Err(outside) => return Some(Err(outside)),
        };
        let mut read_as_stuffing = false;
        if let Some(number) = ending.zeros {
            let (_, shown) = self
                .stream
                .as_mut()
                .expect("only an MPEG stream finds zero bytes to decide");
            let decision = shown.decision(number)?;
            shown.forget(number);
            if decision.is_err() {
                return Some(Err(Outside::UnprovenStuffing));
            }
            read_as_stuffing = !shown.ends_without_proof(number);
        }
        Some(Ok(Sending {
            length: ending.without_end_code,
            read_as_stuffing,
            grey_forward_reference: ending.grey_forward_reference,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mpeg_video::testing::{
        self, B, I, P, RATE_25, mpeg1_headers, mpeg1_picture, mpeg2_headers, mpeg2_picture,
    };

    /// `frame_rate_code` codes of M2 table 6-4.
    const RATE_25_CODE: u8 = 3;
    const RATE_29_97_CODE: u8 = 4;

    use CodingType::{Bidirectional, Intra, Predicted};

    /// The header of a group that starts `pictures` pictures after the second `seconds`.
    fn at(seconds: u8, pictures: u8) -> GroupHeader {
        GroupHeader {
            drop_frame: false,
            hours: 0,
            minutes: 0,
            seconds,
            pictures,
            closed: false,
            broken_link: false,
        }
    }

    /// What a packet with one picture holds, with zero bytes to decide after it or not.
    fn picture(reference: u16, coding_type: CodingType, zeros_to_prove: bool) -> PacketFacts {
        PacketFacts {
            rate: None,
            group: None,
            reference,
            coding_type,
            zeros_to_prove,
            repeats: false,
            end_code: false,
            forward_reference: ForwardReference::InTheStream,
        }
    }

    /// The packets of a group: a sequence header with the rate code `rate` and the group header
    /// `header` before its first picture, a picture per reference, and zero bytes after the
    /// pictures `stuffed` names. A picture is a B picture when a picture before it has a higher
    /// reference, as an encoder codes them, and an I or P picture otherwise.
    fn packets(
        rate: Option<u8>,
        header: Option<GroupHeader>,
        references: &[u16],
        stuffed: &[u16],
    ) -> Vec<PacketFacts> {
        let mut packets: Vec<PacketFacts> = references
            .iter()
            .enumerate()
            .map(|(at, &reference)| {
                let shown_later = references[..at].iter().any(|&before| before > reference);
                let coding_type = match (at, shown_later) {
                    (0, _) => Intra,
                    (_, true) => Bidirectional,
                    (_, false) => Predicted,
                };
                picture(reference, coding_type, stuffed.contains(&reference))
            })
            .collect();
        packets[0].rate = rate;
        packets[0].group = header;
        packets
    }

    /// What is decided for the first packet with zero bytes of a stream, once the stream has
    /// ended.
    fn decision(packets: &[PacketFacts]) -> Result<(), Unproven> {
        let mut shown = Shown::default();
        let stuffed: Vec<u64> = packets
            .iter()
            .filter_map(|packet| shown.read(packet))
            .collect();
        shown.end_stream();
        shown
            .decision(stuffed[0])
            .expect("a decision at the end of the stream")
    }

    /// A first group of pictures from `first` at 25 pictures per second, with zero bytes after
    /// the picture `stuffed`, and a second group from `second`. A sequence header starts each.
    fn two_groups(
        first: GroupHeader,
        references: &[u16],
        stuffed: u16,
        second: GroupHeader,
    ) -> Vec<PacketFacts> {
        [
            packets(Some(RATE_25_CODE), Some(first), references, &[stuffed]),
            packets(Some(RATE_25_CODE), Some(second), &[0], &[]),
        ]
        .concat()
    }

    #[test]
    fn zero_bytes_are_stuffing_once_a_picture_coded_after_them_is_shown_in_its_place() {
        // I0 P2 B1 with zero bytes after the P picture. The B picture is shown right after the
        // I picture, as its reference says, so nothing is missing between them.
        let all = two_groups(at(0, 0), &[0, 2, 1], 2, at(0, 3));
        let mut shown = Shown::default();
        assert_eq!(shown.read(&all[0]), None);
        assert_eq!(shown.read(&all[1]), Some(1));
        assert_eq!(shown.decision(1), None);
        assert_eq!(shown.read(&all[2]), None);
        assert_eq!(shown.decision(1), Some(Ok(())));
    }

    #[test]
    fn zero_bytes_after_i_and_p_pictures_are_decided_two_pictures_later() {
        // P pictures only: each is shown when the next one comes.
        let all = packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 1, 2, 3], &[0]);
        let mut shown = Shown::default();
        assert_eq!(shown.read(&all[0]), Some(0));
        shown.read(&all[1]);
        assert_eq!(shown.decision(0), None);
        shown.read(&all[2]);
        assert_eq!(shown.decision(0), Some(Ok(())));
    }

    #[test]
    fn zero_bytes_after_the_last_picture_of_a_group_wait_for_the_next_group() {
        // As in the clip of issue 38: the next group's time code counts the three pictures.
        let all = two_groups(at(0, 0), &[0, 2, 1], 1, at(0, 3));
        let mut shown = Shown::default();
        shown.read(&all[0]);
        shown.read(&all[1]);
        assert_eq!(shown.read(&all[2]), Some(2));
        assert_eq!(shown.decision(2), None);
        shown.read(&all[3]);
        assert_eq!(shown.decision(2), Some(Ok(())));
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
    /// given pictures, zero bytes after the first, and a next group `next` pictures on.
    fn coded_group(pictures: &[(u16, CodingType)], next: u8) -> Result<(), Unproven> {
        let mut first: Vec<PacketFacts> = pictures
            .iter()
            .enumerate()
            .map(|(at, &(reference, coding_type))| picture(reference, coding_type, at == 0))
            .collect();
        first[0].rate = Some(RATE_25_CODE);
        first[0].group = Some(at(0, 0));
        let second = packets(Some(RATE_25_CODE), Some(at(0, next)), &[0], &[]);
        decision(&[first, second].concat())
    }

    #[test]
    fn temporal_references_in_the_order_the_pictures_are_shown_count_on() {
        // The second group of the fixture mpeg1.m1v, and a group of I and P pictures only.
        assert_eq!(
            coded_group(
                &[
                    (1, Intra),
                    (0, Bidirectional),
                    (3, Predicted),
                    (2, Bidirectional)
                ],
                4
            ),
            Ok(())
        );
        assert_eq!(
            coded_group(&[(0, Intra), (1, Predicted), (2, Predicted)], 3),
            Ok(())
        );
    }

    #[test]
    fn a_b_picture_shown_out_of_its_order_shows_a_missing_picture() {
        // I0 P2 B1 with the P picture overwritten with zeros: the B picture, shown at once, comes
        // before the I picture that its reference puts first. The count alone would match.
        assert_eq!(
            coded_group(&[(0, Intra), (1, Bidirectional)], 2),
            Err(Unproven::References)
        );
    }

    #[test]
    fn a_temporal_reference_that_does_not_follow_shows_a_missing_picture() {
        // The references of a group and the picture with the zero bytes. The first picture
        // shown after a group header has the reference 0.
        for (references, stuffed) in [
            (&[0, 3, 1][..], 1),
            (&[0, 0, 1], 0),
            (&[1, 2, 3], 1),
            (&[0, 2, 3], 0),
        ] {
            assert_eq!(
                decision(&two_groups(at(0, 0), references, stuffed, at(0, 3))),
                Err(Unproven::References),
                "{references:?}"
            );
        }
    }

    #[test]
    fn a_picture_missing_after_the_zero_bytes_were_decided_does_not_undo_them() {
        // I0 P2 B1 P5 B4 with zero bytes after the first P picture: B1 decides them. The B
        // picture missing later stands after other bytes.
        let all = packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 2, 1, 5, 4], &[2]);
        assert_eq!(decision(&all), Ok(()));
    }

    #[test]
    fn a_drop_frame_time_code_leaves_out_two_numbers_a_minute() {
        let dropping = |minutes, seconds, pictures| GroupHeader {
            drop_frame: true,
            minutes,
            ..at(seconds, pictures)
        };
        let two = |first, second| {
            [
                packets(Some(RATE_29_97_CODE), Some(first), &[0, 1], &[1]),
                packets(Some(RATE_29_97_CODE), Some(second), &[0], &[]),
            ]
            .concat()
        };
        // 00:00:59:28 and two pictures: the numbers 0 and 1 of minute 1 do not exist.
        assert_eq!(
            decision(&two(dropping(0, 59, 28), dropping(1, 0, 2))),
            Ok(())
        );
        assert_eq!(
            decision(&two(dropping(0, 59, 28), dropping(1, 0, 3))),
            Err(Unproven::TimeCode)
        );
        // Minute 10 keeps them.
        assert_eq!(
            decision(&two(dropping(9, 59, 28), dropping(10, 0, 0))),
            Ok(())
        );
        assert_eq!(
            decision(&two(dropping(9, 59, 28), dropping(10, 0, 2))),
            Err(Unproven::TimeCode)
        );
    }

    /// What is decided for zero bytes after the last picture of a group whose time code the next
    /// group's cannot count, when the next group codes `next`.
    fn before_a_group(next: &[(u16, CodingType)]) -> Result<(), Unproven> {
        let mut second: Vec<PacketFacts> = next
            .iter()
            .map(|&(reference, coding_type)| picture(reference, coding_type, false))
            .collect();
        second[0].rate = Some(RATE_25_CODE);
        second[0].group = Some(at(7, 3));
        let first = packets(Some(RATE_25_CODE), Some(at(7, 3)), &[0, 1], &[1]);
        decision(&[first, second].concat())
    }

    #[test]
    fn where_the_time_code_cannot_say_the_next_group_must_show_its_i_picture_first() {
        assert_eq!(before_a_group(&[(0, Intra)]), Ok(()));
        assert_eq!(
            before_a_group(&[(0, Intra), (2, Predicted), (1, Bidirectional)]),
            Ok(())
        );
        // A B picture shown before the I picture predicts from the group before, where a
        // picture may be missing.
        assert_eq!(
            before_a_group(&[(1, Intra), (0, Bidirectional)]),
            Err(Unproven::TimeCode)
        );
        // The I picture is shown first and has another reference than 0.
        assert_eq!(
            before_a_group(&[(1, Intra), (2, Predicted)]),
            Err(Unproven::References)
        );
    }

    #[test]
    fn whatever_keeps_the_time_code_from_counting_a_b_picture_shown_first_is_not_proven() {
        let broken_link = GroupHeader {
            broken_link: true,
            ..at(0, 2)
        };
        // The headers of the two groups, and whether a picture of the first repeats a field.
        for (first, second, repeats) in [
            // The next group sets `broken_link`.
            (at(0, 0), broken_link, false),
            // A picture of the group repeats a field.
            (at(0, 0), at(0, 2), true),
            // A picture number that 25 pictures per second do not have.
            (at(0, 0), at(0, 25), false),
        ] {
            let decided = |next: &[(u16, CodingType)]| {
                let mut all = packets(Some(RATE_25_CODE), Some(first), &[0, 1], &[1]);
                all[0].repeats = repeats;
                all.extend(
                    next.iter()
                        .map(|&(reference, coding_type)| picture(reference, coding_type, false)),
                );
                all[2].rate = Some(RATE_25_CODE);
                all[2].group = Some(second);
                decision(&all)
            };
            assert_eq!(decided(&[(0, Intra)]), Ok(()), "{second:?}");
            assert_eq!(
                decided(&[(1, Intra), (0, Bidirectional)]),
                Err(Unproven::TimeCode),
                "{second:?}"
            );
        }
    }

    #[test]
    fn zero_bytes_inside_an_open_group_do_not_rest_on_the_group_before() {
        // The time code stands still. The zero bytes follow the I picture of the second group,
        // whose B picture is shown before it.
        let mut all = [
            packets(Some(RATE_25_CODE), Some(at(7, 3)), &[0, 1], &[]),
            packets(Some(RATE_25_CODE), Some(at(7, 3)), &[1, 0, 2], &[1]),
        ]
        .concat();
        assert_eq!(decision(&all), Ok(()));
        // With zero bytes before the group as well, those are not shown to be stuffing.
        all[1].zeros_to_prove = true;
        assert_eq!(decision(&all), Err(Unproven::TimeCode));
    }

    #[test]
    fn a_time_code_that_cannot_be_counted_is_not_held_against_the_zero_bytes() {
        let two = |rate, first, second| {
            [
                packets(Some(rate), Some(first), &[0, 1], &[1]),
                packets(Some(rate), Some(second), &[0], &[]),
            ]
            .concat()
        };
        let dropping = |minutes, seconds, pictures| GroupHeader {
            drop_frame: true,
            minutes,
            ..at(seconds, pictures)
        };
        // Counted, the next group would be one picture off each time.
        assert_eq!(
            decision(&two(RATE_25_CODE, at(0, 0), at(0, 3))),
            Err(Unproven::TimeCode)
        );
        for (rate, first, second) in [
            // The drop-frame flag at 25 pictures per second, which has no such count.
            (RATE_25_CODE, dropping(0, 0, 0), dropping(0, 0, 3)),
            // One time code with the flag and one without.
            (RATE_29_97_CODE, at(0, 0), dropping(0, 0, 3)),
            // A drop-frame time code with a number it leaves out.
            (RATE_29_97_CODE, dropping(0, 59, 28), dropping(1, 0, 1)),
            // A picture number the rate does not have, and a second past 59.
            (RATE_25_CODE, at(0, 0), at(0, 25)),
            (RATE_25_CODE, at(0, 0), at(60, 3)),
        ] {
            assert_eq!(decision(&two(rate, first, second)), Ok(()), "{second:?}");
        }
    }

    #[test]
    fn a_time_code_that_stands_still_is_not_held_against_the_zero_bytes() {
        assert_eq!(
            decision(&two_groups(at(7, 3), &[0, 2, 1], 1, at(7, 3))),
            Ok(())
        );
    }

    #[test]
    fn a_next_group_with_a_broken_link_is_not_counted_and_this_one_still_counts() {
        let broken = |pictures| GroupHeader {
            broken_link: true,
            ..at(0, pictures)
        };
        assert_eq!(
            decision(&two_groups(at(0, 0), &[0, 2, 1], 1, broken(9))),
            Ok(())
        );
        assert_eq!(
            decision(&two_groups(broken(0), &[0, 2, 1], 1, at(0, 4))),
            Err(Unproven::TimeCode)
        );
        assert_eq!(
            decision(&two_groups(broken(0), &[0, 2, 1], 1, at(0, 3))),
            Ok(())
        );
    }

    #[test]
    fn a_group_with_a_repeated_field_is_not_counted_by_the_time_code() {
        let mut all = two_groups(at(0, 0), &[0, 2, 1], 1, at(0, 4));
        assert_eq!(decision(&all), Err(Unproven::TimeCode));
        all[1].repeats = true;
        assert_eq!(decision(&all), Ok(()));
    }

    #[test]
    fn a_time_code_counts_29_97_pictures_per_second_as_30() {
        let two = |next| {
            [
                packets(Some(RATE_29_97_CODE), Some(at(0, 29)), &[0], &[0]),
                packets(Some(RATE_29_97_CODE), Some(next), &[0], &[]),
            ]
            .concat()
        };
        assert_eq!(decision(&two(at(1, 0))), Ok(()));
        assert_eq!(decision(&two(at(1, 1))), Err(Unproven::TimeCode));
    }

    #[test]
    fn a_time_code_counts_on_past_midnight() {
        // Two pictures after 23:59:59:23 at 25 pictures per second is 00:00:00:00 of the next
        // day.
        let late = GroupHeader {
            hours: 23,
            minutes: 59,
            ..at(59, 23)
        };
        assert_eq!(decision(&two_groups(late, &[0, 1], 1, at(0, 0))), Ok(()));
        assert_eq!(
            decision(&two_groups(late, &[0, 1], 1, at(0, 1))),
            Err(Unproven::TimeCode)
        );
    }

    #[test]
    fn zero_bytes_prove_nothing_unless_a_picture_or_a_sequence_header_follows_them() {
        // Zeros there may stand where a sequence header was; a picture or a sequence header
        // after them shows that none was.
        for (rate, expected) in [
            (Some(RATE_25_CODE), Ok(())),
            (None, Err(Unproven::NextPacket)),
        ] {
            let all = [
                packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 1], &[1]),
                packets(rate, Some(at(0, 2)), &[0], &[]),
            ]
            .concat();
            assert_eq!(decision(&all), expected, "{rate:?}");
        }
        // Zero bytes earlier in the group are not before the group header.
        let all = [
            packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 2, 1], &[2]),
            packets(None, Some(at(0, 3)), &[0], &[]),
        ]
        .concat();
        assert_eq!(decision(&all), Ok(()));
    }

    #[test]
    fn zero_bytes_in_the_last_group_rest_on_the_temporal_references() {
        let last = |references: &[u16], stuffed| {
            decision(&packets(
                Some(RATE_25_CODE),
                Some(at(0, 0)),
                references,
                &[stuffed],
            ))
        };
        // Nothing after the last picture of a stream counts it, as in a file that ends earlier.
        assert_eq!(last(&[0, 2, 1], 1), Ok(()));
        assert_eq!(last(&[0, 2, 1], 2), Ok(()));
        assert_eq!(last(&[0], 0), Ok(()));
        // I0 P3 B1, and the stream stops where the picture B2 would be: its last zero bytes end
        // it as the last slice of B1 would.
        assert_eq!(last(&[0, 3, 1], 1), Ok(()));
        // I0 P2: the picture with the reference 1 is missing after zero bytes that are not the
        // stream's last.
        assert_eq!(last(&[0, 2], 0), Err(Unproven::References));
    }

    #[test]
    fn pictures_without_a_group_header_count_on_from_their_first() {
        // An MPEG-2 sequence needs no group header, M2 6.2.2. Its temporal references go on
        // modulo 1,024. An I picture and P pictures, with zero bytes after the first.
        let run = |references: &[u16]| {
            let pictures: Vec<(u16, CodingType)> = references
                .iter()
                .enumerate()
                .map(|(at, &reference)| (reference, if at == 0 { Intra } else { Predicted }))
                .collect();
            without_a_group_header(&pictures)
        };
        assert_eq!(run(&[5, 6, 7]), Ok(()));
        assert_eq!(run(&[1022, 1023, 0, 1]), Ok(()));
        assert_eq!(run(&[5, 7, 8]), Err(Unproven::References));
        assert_eq!(run(&[1023, 1, 2]), Err(Unproven::References));
    }

    /// What is decided for zero bytes after the first picture of an MPEG-2 stream without a
    /// group header that codes `pictures`.
    fn without_a_group_header(pictures: &[(u16, CodingType)]) -> Result<(), Unproven> {
        let mut all: Vec<PacketFacts> = pictures
            .iter()
            .enumerate()
            .map(|(at, &(reference, coding_type))| picture(reference, coding_type, at == 0))
            .collect();
        all[0].rate = Some(RATE_25_CODE);
        decision(&all)
    }

    #[test]
    fn b_pictures_shown_before_the_first_i_picture_decide_nothing_until_it_is_shown() {
        // I2 B0 B1 P5: the B pictures come before the I picture, as their references say.
        assert_eq!(
            without_a_group_header(&[
                (2, Intra),
                (0, Bidirectional),
                (1, Bidirectional),
                (5, Predicted)
            ]),
            Ok(())
        );
        // I0 P3 B1 B2 P6 with the first P picture overwritten with zeros: the B pictures count
        // on among themselves, and the I picture shown after them does not follow.
        assert_eq!(
            without_a_group_header(&[
                (0, Intra),
                (1, Bidirectional),
                (2, Bidirectional),
                (6, Predicted)
            ]),
            Err(Unproven::References)
        );
    }

    #[test]
    fn zero_bytes_that_stay_undecided_for_1024_packets_are_not_stuffing() {
        let mut shown = Shown::default();
        let mut first = picture(0, Intra, true);
        first.rate = Some(RATE_25_CODE);
        assert_eq!(shown.read(&first), Some(0));
        // B pictures without a group header, shown before the I picture.
        for reference in 1..=1023 {
            shown.read(&picture(reference, Bidirectional, false));
            assert_eq!(shown.decision(0), None, "{reference}");
        }
        shown.read(&picture(0, Bidirectional, false));
        assert_eq!(shown.decision(0), Some(Err(Unproven::Held)));
    }

    #[test]
    fn a_sequence_header_without_a_group_header_does_not_start_the_count_again() {
        let mut all = [
            packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 1], &[1]),
            packets(Some(RATE_25_CODE), None, &[2, 3], &[]),
            packets(Some(RATE_25_CODE), Some(at(0, 4)), &[0], &[]),
        ]
        .concat();
        assert_eq!(decision(&all), Ok(()));
        // The group has four pictures, and the next time code counts three.
        all[4].group = Some(at(0, 3));
        all[2].zeros_to_prove = true;
        all[3].zeros_to_prove = true;
        let mut shown = Shown::default();
        let stuffed: Vec<u64> = all.iter().filter_map(|packet| shown.read(packet)).collect();
        assert_eq!(stuffed, [1, 2, 3]);
        assert_eq!(shown.decision(1), Some(Ok(())));
        assert_eq!(shown.decision(3), Some(Err(Unproven::TimeCode)));
    }

    #[test]
    fn a_sequence_end_code_ends_the_count_as_the_end_of_the_stream_does() {
        let mut first = packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 2, 1], &[1]);
        first[2].end_code = true;
        // The time code after the code belongs to another sequence, here one picture off.
        let all = [
            first.clone(),
            packets(Some(RATE_25_CODE), Some(at(0, 4)), &[0], &[]),
        ]
        .concat();
        let mut shown = Shown::default();
        shown.read(&all[0]);
        shown.read(&all[1]);
        // Decided with the packet: the code is in it.
        assert_eq!(shown.read(&all[2]), Some(2));
        assert_eq!(shown.decision(2), Some(Ok(())));
        // Zero bytes before the code, with the picture B2 missing there.
        let mut cut = packets(Some(RATE_25_CODE), Some(at(0, 0)), &[0, 3, 1], &[1]);
        cut[2].end_code = true;
        assert_eq!(decision(&cut), Err(Unproven::References));
        // An MPEG-2 sequence after the code starts where it likes.
        let second = packets(Some(RATE_25_CODE), None, &[7, 8], &[7]);
        let mut shown = Shown::default();
        for packet in &first {
            shown.read(packet);
        }
        assert_eq!(shown.read(&second[0]), Some(3));
        shown.read(&second[1]);
        shown.end_stream();
        assert_eq!(shown.decision(3), Some(Ok(())));
    }

    #[test]
    fn a_stream_without_zero_bytes_is_not_decided() {
        let mut shown = Shown::default();
        for packet in [
            packets(Some(RATE_25_CODE), Some(at(0, 0)), &[3, 3], &[]),
            packets(None, Some(at(0, 9)), &[0], &[]),
        ]
        .concat()
        {
            assert_eq!(shown.read(&packet), None);
        }
        shown.end_stream();
        assert!(shown.decided.is_empty());
    }

    /// The fewest zero bytes that need to be shown to be stuffing.
    const STUFFING: [u8; 4] = [0; 4];

    /// The packets of two groups of an MPEG-1 stream at 25 pictures per second: I, P and B
    /// pictures with the references 0, 2 and 1 in a group at 00:00:00:00, with zero bytes after
    /// the B picture, and an I picture in a group `next` pictures later.
    fn stream(next: u32) -> Vec<Vec<u8>> {
        vec![
            [
                mpeg1_headers(RATE_25, testing::Group::default()),
                mpeg1_picture(0, I),
            ]
            .concat(),
            mpeg1_picture(2, P),
            [mpeg1_picture(1, B), STUFFING.to_vec()].concat(),
            [
                mpeg1_headers(RATE_25, testing::Group::at(0, next)),
                mpeg1_picture(0, I),
            ]
            .concat(),
        ]
    }

    /// A packet sent whole, with no zero bytes to decide.
    const WHOLE: Sending = Sending {
        length: None,
        read_as_stuffing: false,
        grey_forward_reference: false,
    };

    /// A packet sent whole whose zero bytes are stuffing.
    const STUFFED: Sending = Sending {
        read_as_stuffing: true,
        ..WHOLE
    };

    #[test]
    fn a_held_packet_waits_until_its_zero_bytes_are_decided_and_the_packets_after_it_wait_too() {
        let all = stream(3);
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(all[0].clone());
        assert_eq!(held.release(), Some((all[0].clone(), Ok(WHOLE))));
        held.hold(all[1].clone());
        held.hold(all[2].clone());
        assert_eq!(held.release(), Some((all[1].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), None);
        held.hold(all[3].clone());
        assert_eq!(held.release(), Some((all[2].clone(), Ok(STUFFED))));
        assert_eq!(held.release(), Some((all[3].clone(), Ok(WHOLE))));
        assert!(held.is_empty());
    }

    #[test]
    fn the_start_time_code_is_the_one_of_the_group_header_before_the_first_picture() {
        let time_code = |group: testing::Group, reference| {
            let mut held = HeldPackets::mpeg(&[]);
            for pictures in [0, 1] {
                let next = testing::Group {
                    pictures: group.pictures + pictures,
                    ..group
                };
                held.hold([mpeg1_headers(RATE_25, next), mpeg1_picture(reference, I)].concat());
            }
            held.first_group_time_code()
        };
        // A group before every picture: the second group's header does not replace the first.
        assert_eq!(
            time_code(testing::Group::at(0, 5), 0).as_deref(),
            Some("00:00:00:05")
        );
        let dropping = testing::Group {
            drop_frame: true,
            minutes: 1,
            ..testing::Group::at(0, 2)
        };
        assert_eq!(time_code(dropping, 0).as_deref(), Some("00:01:00;02"));
        // The group's time code is that of the picture shown first in it, not this one.
        assert_eq!(time_code(testing::Group::at(0, 5), 2), None);
    }

    #[test]
    fn a_held_packet_whose_zero_bytes_are_not_shown_to_be_stuffing_is_refused() {
        let all = stream(4);
        let mut held = HeldPackets::mpeg(&[]);
        for packet in &all {
            held.hold(packet.clone());
        }
        let released: Vec<_> = std::iter::from_fn(|| held.release()).collect();
        assert_eq!(
            released,
            [
                (all[0].clone(), Ok(WHOLE)),
                (all[1].clone(), Ok(WHOLE)),
                (all[2].clone(), Err(Outside::UnprovenStuffing)),
                (all[3].clone(), Ok(WHOLE)),
            ]
        );
    }

    #[test]
    fn zero_bytes_after_the_last_picture_of_a_stream_are_decided_when_it_ends() {
        let all = &stream(3)[..3];
        let mut held = HeldPackets::mpeg(&[]);
        for packet in all {
            held.hold(packet.clone());
        }
        assert_eq!(held.release(), Some((all[0].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), Some((all[1].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), None);
        held.end();
        assert_eq!(held.release(), Some((all[2].clone(), Ok(STUFFED))));
        assert_eq!(held.release(), None);
    }

    #[test]
    fn zero_bytes_in_an_mpeg_2_stream_are_held_to_the_same_rule() {
        let all = [
            [mpeg2_headers(), mpeg2_picture(0, I), STUFFING.to_vec()].concat(),
            mpeg2_picture(2, P),
            mpeg2_picture(1, B),
        ];
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(all[0].clone());
        held.hold(all[1].clone());
        assert_eq!(held.release(), None);
        held.hold(all[2].clone());
        assert_eq!(held.release(), Some((all[0].clone(), Ok(STUFFED))));
        // The same stream without its P picture. The B picture decides nothing before the I
        // picture is shown, which the end of the stream does.
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(all[0].clone());
        held.hold(all[2].clone());
        assert_eq!(held.release(), None);
        held.end();
        assert_eq!(
            held.release(),
            Some((all[0].clone(), Err(Outside::UnprovenStuffing)))
        );
    }

    #[test]
    fn fewer_zero_bytes_than_an_element_has_hold_nothing_back() {
        let first = [mpeg2_headers(), mpeg2_picture(0, I), vec![0; 3]].concat();
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(first.clone());
        assert_eq!(held.release(), Some((first, Ok(WHOLE))));
    }

    #[test]
    fn packets_of_other_codecs_pass_straight_through() {
        // Not a packet of an MPEG stream inside the set, and with zero bytes at its end.
        let packet = [mpeg1_picture(0, I), STUFFING.to_vec()].concat();
        let mut held = HeldPackets::passing();
        held.hold(packet.clone());
        assert_eq!(held.release(), Some((packet, Ok(WHOLE))));
    }

    #[test]
    fn a_packet_outside_the_set_is_released_with_the_reason() {
        let mut held = HeldPackets::mpeg(&[]);
        let first = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        let two_pictures = [mpeg2_picture(1, P), mpeg2_picture(2, P)].concat();
        held.hold(first.clone());
        held.hold(two_pictures.clone());
        assert_eq!(held.release(), Some((first, Ok(WHOLE))));
        assert_eq!(
            held.release(),
            Some((two_pictures, Err(Outside::MoreThanOnePicture)))
        );
    }

    #[test]
    fn the_packets_of_a_cut_recording_before_its_first_sequence_header_are_left_out() {
        let kept = [
            [mpeg2_headers(), mpeg2_picture(0, I)].concat(),
            mpeg2_picture(1, P),
        ];
        // What a recording cut out of a longer stream starts with: the end of a picture, a P
        // and a B picture of a group whose start is gone, and an I picture without the
        // sequence header that sets its quantiser matrices.
        let lost = [
            vec![0xA5; 8],
            testing::slice(2, 0),
            mpeg2_picture(4, P),
            mpeg2_picture(3, B),
            mpeg2_picture(0, I),
        ];
        for (first, left_out) in [(0, 5), (1, 4), (2, 3), (3, 2), (4, 1)] {
            let mut held = HeldPackets::mpeg(&[]);
            for packet in &lost[first..] {
                held.hold(packet.clone());
                assert_eq!(held.release(), None);
                assert!(!held.is_empty());
            }
            held.hold(kept[0].clone());
            held.hold(kept[1].clone());
            assert_eq!(held.release(), Some((kept[0].clone(), Ok(WHOLE))));
            assert_eq!(held.release(), Some((kept[1].clone(), Ok(WHOLE))));
            assert_eq!(
                held.left_out(),
                LeftOut {
                    packets_before_the_first_sequence_header: left_out,
                    ..LeftOut::default()
                }
            );
        }
    }

    #[test]
    fn the_first_sequence_header_of_a_cut_recording_has_to_start_it() {
        // A sequence header may be repeated before a P picture, M2 6.1.1.6. Decoding cannot
        // start there, and FFmpeg has taken the decoder configuration and the frame rate from
        // that header while it opened the file. A later header may state other values, so the
        // stream is refused at the first.
        let mut held = HeldPackets::mpeg(&[]);
        let with_a_header = [mpeg2_headers(), mpeg2_picture(2, P)].concat();
        held.hold(mpeg2_picture(1, P));
        held.hold(with_a_header.clone());
        held.hold([mpeg2_headers(), mpeg2_picture(0, I)].concat());
        assert_eq!(
            held.release(),
            Some((with_a_header, Err(Outside::NoIPictureFirst)))
        );
    }

    #[test]
    fn a_packet_before_the_first_sequence_header_is_read_only_with_a_stored_configuration() {
        // The packet holds a whole I picture and no sequence header.
        let without_a_header = mpeg2_picture(0, I);
        let with_a_header = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        // FFmpeg took the configuration from the second packet: the first is left out.
        let mut held = HeldPackets::mpeg_configured_by_a_packet(&mpeg2_headers());
        held.hold(without_a_header.clone());
        held.hold(with_a_header.clone());
        assert_eq!(held.release(), Some((with_a_header, Ok(WHOLE))));
        assert_eq!(held.left_out().packets_before_the_first_sequence_header, 1);
        // So is a packet that the later header puts outside the set: an MPEG-1 picture
        // outside a group of pictures.
        let mpeg1_sequence_header = testing::Sequence::default().bytes();
        let mut held = HeldPackets::mpeg_configured_by_a_packet(&mpeg1_sequence_header);
        held.hold(mpeg1_picture(1, P));
        assert_eq!(held.release(), None);
        assert_eq!(held.left_out().packets_before_the_first_sequence_header, 1);
        // The container stores the configuration: the first packet is read with it.
        let mut held = HeldPackets::mpeg(&mpeg2_headers());
        held.hold(without_a_header.clone());
        assert_eq!(held.release(), Some((without_a_header, Ok(WHOLE))));
        assert_eq!(held.left_out().packets_before_the_first_sequence_header, 0);
    }

    #[test]
    fn a_sequence_header_inside_a_packet_of_a_cut_recording_is_not_left_out() {
        // A container may store a packet that starts with the end of a picture and goes on
        // with a sequence header. FFmpeg finds that header too.
        let mut held = HeldPackets::mpeg(&[]);
        let with_a_header = [vec![0xA5; 8], mpeg2_headers(), mpeg2_picture(0, I)].concat();
        held.hold(mpeg2_picture(1, P));
        held.hold(with_a_header.clone());
        assert_eq!(
            held.release(),
            Some((with_a_header, Err(Outside::StartsInsideAPicture)))
        );
    }

    #[test]
    fn a_packet_with_an_extension_of_a_sequence_header_is_not_left_out() {
        // FFmpeg's read-ahead takes the colours of the stream from a sequence display
        // extension and its frame delay from a sequence extension, in a packet without a
        // sequence header too.
        let low_delay = testing::SequenceExtension {
            low_delay: true,
            ..testing::SequenceExtension::default()
        };
        let bt2020 = 9;
        let whole = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        for extension in [
            testing::sequence_display_extension(Some(bt2020)),
            low_delay.bytes(),
        ] {
            let first = [extension.clone(), mpeg2_picture(1, P)].concat();
            let last = [mpeg2_picture(1, P), extension].concat();
            // As the stream's first packet, after a packet that is left out, and in a track
            // whose container stores the decoder configuration.
            for (mut held, with_the_extension, left_out_before) in [
                (HeldPackets::mpeg(&[]), &first, 0),
                (HeldPackets::mpeg(&[]), &last, 0),
                (HeldPackets::mpeg(&[]), &first, 1),
                (
                    HeldPackets::mpeg_configured_by_a_packet(&mpeg2_headers()),
                    &first,
                    1,
                ),
                (HeldPackets::mpeg(&mpeg2_headers()), &first, 0),
                (HeldPackets::mpeg(&mpeg2_headers()), &first, 1),
            ] {
                for _ in 0..left_out_before {
                    held.hold(mpeg2_picture(1, P));
                }
                held.hold(with_the_extension.clone());
                held.hold(whole.clone());
                assert_eq!(
                    held.release(),
                    Some((
                        with_the_extension.clone(),
                        Err(Outside::ExtensionBeforeTheFirstSequenceHeader)
                    ))
                );
            }
        }
    }

    #[test]
    fn a_recording_without_a_sequence_header_is_refused_for_the_way_it_starts() {
        let mut held = HeldPackets::mpeg(&[]);
        let first = mpeg2_picture(1, P);
        held.hold(first.clone());
        held.hold(mpeg2_picture(0, B));
        assert_eq!(held.release(), None);
        held.end();
        assert_eq!(
            held.release(),
            Some((first, Err(Outside::NoSequenceHeaderFirst)))
        );
        assert!(held.is_empty());
    }

    #[test]
    fn a_stream_that_starts_whole_and_is_outside_the_set_later_is_not_a_cut_recording() {
        // A P picture where a sequence starts anew after a sequence end code is refused: only
        // the stream's first packets are left out.
        let mut held = HeldPackets::mpeg(&[]);
        let first = [
            mpeg2_headers(),
            mpeg2_picture(0, I),
            SEQUENCE_END_CODE.to_vec(),
        ]
        .concat();
        let second = [mpeg2_headers(), mpeg2_picture(1, P)].concat();
        held.hold(first);
        held.hold(second.clone());
        assert!(held.release().is_some_and(|(_, sending)| sending.is_ok()));
        assert_eq!(
            held.release(),
            Some((second, Err(Outside::NoIPictureFirst)))
        );
        assert_eq!(held.left_out(), LeftOut::default());
    }

    #[test]
    fn the_b_pictures_ffmpeg_leaves_out_at_the_start_of_an_open_group_are_counted() {
        // Coded I2 B0 B1 P5 B3 B4: the first two B pictures predict from a picture before the
        // stream's first.
        let count = |group: testing::Group| {
            let mut held = HeldPackets::mpeg(&[]);
            held.hold([mpeg2_headers(), group.bytes(), mpeg2_picture(2, I)].concat());
            for (reference, coding_type) in [(0, B), (1, B), (5, P), (3, B), (4, B)] {
                held.hold(mpeg2_picture(reference, coding_type));
            }
            held.left_out()
        };
        assert_eq!(
            count(testing::Group::default()),
            LeftOut {
                b_pictures_without_a_forward_reference: 2,
                ..LeftOut::default()
            }
        );
        let closed = testing::Group {
            closed: true,
            ..testing::Group::default()
        };
        assert_eq!(count(closed), LeftOut::default());
    }

    /// A picture of `mpeg2_picture` without the slice of its second and last macroblock row.
    fn without_its_last_row(picture: &[u8]) -> &[u8] {
        &picture[..picture.len() - testing::slice(2, 0).len()]
    }

    #[test]
    fn a_last_picture_that_stops_before_its_last_row_is_left_out() {
        let first = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        let whole = mpeg2_picture(1, P);
        let cut = without_its_last_row(&whole).to_vec();
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(first.clone());
        held.hold(cut);
        assert_eq!(held.release(), Some((first, Ok(WHOLE))));
        // Whether the picture is the last shows when the next packet comes or the stream ends.
        assert_eq!(held.release(), None);
        assert!(!held.is_empty());
        held.end();
        assert_eq!(held.release(), None);
        assert!(held.is_empty());
        assert_eq!(
            held.left_out(),
            LeftOut {
                last_picture_cut_short: true,
                ..LeftOut::default()
            }
        );
    }

    #[test]
    fn a_last_frame_that_stops_inside_or_after_its_first_field_picture_is_left_out() {
        use testing::{BOTTOM, TOP, field, fields, interlaced_headers};
        let first = [interlaced_headers(), fields(0, I, P)].concat();
        let top = field(1, P, TOP);
        let bottom = field(1, P, BOTTOM);
        let row = testing::slice(2, 0).len();
        for cut in [
            // The recording stops between the two field pictures, inside the first, or inside
            // the second.
            top.clone(),
            top[..top.len() - row].to_vec(),
            [&top[..], &bottom[..bottom.len() - row]].concat(),
            // Zero bytes stand where the second was: the frames before are those of a
            // recording that stops there, ADR 0198.
            [&top[..], &[0; 64][..]].concat(),
        ] {
            let mut held = HeldPackets::mpeg(&[]);
            held.hold(first.clone());
            held.hold(cut);
            assert_eq!(held.release(), Some((first.clone(), Ok(WHOLE))));
            assert_eq!(held.release(), None);
            held.end();
            assert_eq!(held.release(), None);
            assert!(held.is_empty());
            assert_eq!(
                held.left_out(),
                LeftOut {
                    last_picture_cut_short: true,
                    ..LeftOut::default()
                }
            );
        }
        // Inside the stream, or before a sequence end code, a frame without its second field
        // picture is refused.
        for (lone, next) in [
            (top.clone(), Some(fields(2, P, P))),
            ([&top[..], &SEQUENCE_END_CODE[..]].concat(), None),
        ] {
            let mut held = HeldPackets::mpeg(&[]);
            held.hold(first.clone());
            held.hold(lone.clone());
            if let Some(next) = next {
                held.hold(next);
            }
            assert_eq!(held.release(), Some((first.clone(), Ok(WHOLE))));
            assert_eq!(held.release(), Some((lone, Err(Outside::OneFieldOfAFrame))));
            held.end();
            assert_eq!(held.left_out(), LeftOut::default());
        }
    }

    #[test]
    fn a_last_picture_without_its_last_row_before_an_end_code_is_damage() {
        let first = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        let whole = mpeg2_picture(1, P);
        // The code ends the packet, or zero bytes follow it.
        for after_the_code in [&[][..], &[0; 8][..]] {
            let cut = [
                without_its_last_row(&whole),
                &SEQUENCE_END_CODE[..],
                after_the_code,
            ]
            .concat();
            let mut held = HeldPackets::mpeg(&[]);
            held.hold(first.clone());
            held.hold(cut.clone());
            assert_eq!(held.release(), Some((first.clone(), Ok(WHOLE))));
            assert_eq!(
                held.release(),
                Some((cut, Err(Outside::LastRowWithoutASlice)))
            );
            held.end();
            assert_eq!(held.left_out(), LeftOut::default());
        }
    }

    #[test]
    fn a_picture_that_stops_before_its_last_row_inside_the_stream_is_damage() {
        let first = [mpeg2_headers(), mpeg2_picture(0, I)].concat();
        let whole = mpeg2_picture(1, P);
        let cut = without_its_last_row(&whole).to_vec();
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(first.clone());
        held.hold(cut.clone());
        held.hold(mpeg2_picture(2, P));
        assert_eq!(held.release(), Some((first, Ok(WHOLE))));
        assert_eq!(
            held.release(),
            Some((cut, Err(Outside::LastRowWithoutASlice)))
        );
        assert_eq!(held.release(), None);
        assert_eq!(held.left_out(), LeftOut::default());
    }

    #[test]
    fn zero_bytes_at_the_end_of_a_stream_that_stops_inside_a_group_are_its_end() {
        // Coded I2 B0, and the stream stops: the picture with the reference 1 never comes.
        let all = [
            [mpeg2_headers(), mpeg2_picture(2, I)].concat(),
            [mpeg2_picture(0, B), STUFFING.to_vec()].concat(),
        ];
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(all[0].clone());
        held.hold(all[1].clone());
        assert_eq!(held.release(), Some((all[0].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), None);
        held.end();
        // Sent with its zero bytes, which nothing shows to be stuffing.
        assert_eq!(held.release(), Some((all[1].clone(), Ok(WHOLE))));
        // Zero bytes before the last packet still need the pictures left to count on.
        let all = [
            [mpeg2_headers(), mpeg2_picture(0, I), STUFFING.to_vec()].concat(),
            [mpeg2_picture(3, P), STUFFING.to_vec()].concat(),
        ];
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(all[0].clone());
        held.hold(all[1].clone());
        held.end();
        assert_eq!(
            held.release(),
            Some((all[0].clone(), Err(Outside::UnprovenStuffing)))
        );
    }

    /// What is sent of a stream of an I picture with the reference 0, the packets `after_it`
    /// with zero bytes after the last of them, and `cut_short` without its last macroblock row.
    fn sent_before_a_cut_picture(
        after_it: &[Vec<u8>],
        cut_short: &[u8],
    ) -> Vec<Result<Sending, Outside>> {
        let mut held = HeldPackets::mpeg(&[]);
        held.hold([mpeg2_headers(), mpeg2_picture(0, I)].concat());
        let (last, others) = after_it.split_last().expect("a packet");
        for packet in others {
            held.hold(packet.clone());
        }
        held.hold([last.clone(), STUFFING.to_vec()].concat());
        held.hold(without_its_last_row(cut_short).to_vec());
        held.end();
        std::iter::from_fn(|| held.release())
            .map(|(_, sending)| sending)
            .collect()
    }

    #[test]
    fn zero_bytes_before_a_cut_b_picture_are_decided_by_its_temporal_reference() {
        // The B picture counts on from the I picture, so no picture is missing where the zero
        // bytes are.
        assert_eq!(
            sent_before_a_cut_picture(&[mpeg2_picture(3, P)], &mpeg2_picture(1, B)),
            [Ok(WHOLE), Ok(STUFFED)]
        );
        // The picture with the reference 1 is missing. It would be shown before the P picture,
        // which is analysed.
        assert_eq!(
            sent_before_a_cut_picture(&[mpeg2_picture(3, P)], &mpeg2_picture(2, B)),
            [Ok(WHOLE), Err(Outside::UnprovenStuffing)]
        );
    }

    #[test]
    fn zero_bytes_before_a_cut_reference_picture_end_the_stream_without_proof() {
        // A picture missing in the zero bytes would be shown after every picture analysed, as
        // one after the zero bytes of a last packet would. The zeros are not counted as
        // stuffing.
        assert_eq!(
            sent_before_a_cut_picture(&[mpeg2_picture(1, P)], &mpeg2_picture(2, P)),
            [Ok(WHOLE), Ok(WHOLE)]
        );
        let whole_pair = [
            mpeg2_picture(3, P),
            mpeg2_picture(1, B),
            mpeg2_picture(2, B),
        ];
        assert_eq!(
            sent_before_a_cut_picture(&whole_pair, &mpeg2_picture(6, P)),
            [Ok(WHOLE); 4]
        );
        // The picture with the reference 2 is missing. It would be shown before the P picture
        // with the reference 3, which is analysed.
        assert_eq!(
            sent_before_a_cut_picture(&whole_pair[..2], &mpeg2_picture(6, P)),
            [Ok(WHOLE), Ok(WHOLE), Err(Outside::UnprovenStuffing)]
        );
    }

    #[test]
    fn a_packet_outside_the_set_ends_the_wait_for_the_zero_bytes_before_it() {
        // A stream that stops inside a picture, as a recording cut short does: the picture
        // lacks its second slice. The zero bytes of the packet before wait for a picture that
        // is never read, and the file is refused for the cut, at the packet that has it.
        let first = [mpeg2_headers(), mpeg2_picture(0, I), STUFFING.to_vec()].concat();
        let whole = mpeg2_picture(1, P);
        let cut = without_its_last_row(&whole).to_vec();
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(first);
        assert_eq!(held.release(), None);
        held.hold(cut.clone());
        held.hold(mpeg2_picture(2, P));
        assert_eq!(
            held.release(),
            Some((cut, Err(Outside::LastRowWithoutASlice)))
        );
        assert!(held.is_empty());
    }

    #[test]
    fn a_sequence_end_code_is_left_out() {
        let first = [
            mpeg2_headers(),
            mpeg2_picture(0, I),
            SEQUENCE_END_CODE.to_vec(),
        ]
        .concat();
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(first.clone());
        // Decided at once: what follows the code is read when it comes. The packet is 55 bytes
        // long: a sequence header of 12, a sequence extension of 10, a picture header of 8, a
        // picture coding extension of 9, two slices of 6 and the code of 4. It is sent without
        // the code.
        assert_eq!(
            held.release(),
            Some((
                first.clone(),
                Ok(Sending {
                    length: Some(51),
                    ..WHOLE
                })
            ))
        );
        let next = mpeg2_picture(1, P);
        held.hold(next.clone());
        assert_eq!(
            held.release(),
            Some((next, Err(Outside::NoSequenceHeaderAfterAnEndCode)))
        );
    }

    #[test]
    fn zero_bytes_before_a_sequence_end_code_are_decided_with_their_packet() {
        let mut all = stream(4);
        all[2].extend(SEQUENCE_END_CODE);
        let mut held = HeldPackets::mpeg(&[]);
        for packet in &all[..3] {
            held.hold(packet.clone());
        }
        let last = std::iter::from_fn(|| held.release())
            .nth(2)
            .expect("a third packet");
        // The code is left out, and the zero bytes before it stay: a picture header of 9 bytes,
        // two slices of 6 and 4 zero bytes.
        assert_eq!(
            last,
            (
                all[2].clone(),
                Ok(Sending {
                    length: Some(25),
                    ..STUFFED
                })
            )
        );
    }

    #[test]
    fn a_b_picture_before_the_second_reference_picture_of_a_closed_group_is_sent_marked() {
        let closed = testing::Group {
            closed: true,
            ..testing::Group::default()
        };
        let mut held = HeldPackets::mpeg(&[]);
        held.hold([mpeg2_headers(), closed.bytes(), mpeg2_picture(0, I)].concat());
        held.hold(mpeg2_picture(1, B));
        held.hold(mpeg2_picture(2, P));
        held.hold(mpeg2_picture(3, B));
        let sent: Vec<_> = std::iter::from_fn(|| held.release())
            .map(|(_, sending)| sending)
            .collect();
        let grey = Sending {
            grey_forward_reference: true,
            ..WHOLE
        };
        assert_eq!(sent, [Ok(WHOLE), Ok(grey), Ok(WHOLE), Ok(WHOLE)]);
    }
}
