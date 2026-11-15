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
//! The clause numbers follow the text of the Draft International Standard of ISO/IEC 11172-2;
//! the published edition of 1993 was not at hand to compare.

use std::collections::{BTreeMap, VecDeque};

/// The prefix every start code begins with, 2.4.2.1.
const START_CODE_PREFIX: [u8; 3] = [0, 0, 1];

/// The start code values this module reads, 2.4.2.1.
mod code {
    use std::ops::RangeInclusive;

    pub(super) const PICTURE: u8 = 0x00;
    pub(super) const SLICES: RangeInclusive<u8> = 0x01..=0xAF;
    pub(super) const SEQUENCE_HEADER: u8 = 0xB3;
    pub(super) const GROUP: u8 = 0xB8;
}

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
    /// Whether `picture_coding_type` is 3, a B picture. The decoder shows a B picture as soon as
    /// it decodes it, and an I, P or D picture only once it decodes the next one of those or the
    /// group ends, because B pictures in between are shown before it.
    bidirectional: bool,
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
            if picture.bidirectional {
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
        let mut at = 0;
        while let Some(found) = find_start_code(&data[at..]) {
            at += found + START_CODE_PREFIX.len();
            let fields = &data[at..];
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

/// Packets read and not yet sent. In an MPEG-1 video stream a packet with zero bytes at its end
/// waits until its group of pictures has ended, and the packets after it wait behind it. Packets
/// of other codecs pass straight through.
#[derive(Debug)]
pub(crate) struct HeldPackets<P> {
    /// The groups of pictures of an MPEG-1 video stream, and `None` for any other codec.
    groups: Option<Groups>,
    queue: VecDeque<(P, Option<Stuffed>)>,
}

impl<P: AsRef<[u8]>> HeldPackets<P> {
    /// Packets of an MPEG-1 video stream, which wait for their group of pictures.
    pub(crate) fn mpeg1() -> Self {
        Self {
            groups: Some(Groups::default()),
            queue: VecDeque::new(),
        }
    }

    /// Packets of any other video stream, which pass straight through.
    pub(crate) fn passing() -> Self {
        Self {
            groups: None,
            queue: VecDeque::new(),
        }
    }

    /// Holds the next packet of the stream.
    pub(crate) fn hold(&mut self, packet: P) {
        let stuffed = self
            .groups
            .as_mut()
            .and_then(|groups| groups.read(packet.as_ref()));
        self.queue.push_back((packet, stuffed));
    }

    /// Ends the last group of pictures: the stream has no more packets.
    pub(crate) fn end(&mut self) {
        if let Some(groups) = &mut self.groups {
            groups.end();
        }
    }

    /// Whether no packet waits.
    pub(crate) fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// The first packet, when it may be sent, with the length to send of it when the zero bytes
    /// at its end are stuffing. A packet whose group is not shown complete is sent whole.
    pub(crate) fn release(&mut self) -> Option<(P, Option<usize>)> {
        let length = match self.queue.front()? {
            (_, None) => None,
            (_, Some(stuffed)) => self
                .groups
                .as_ref()
                .expect("only the groups of an MPEG-1 stream find zero bytes to leave out")
                .decision(*stuffed)?
                .ok()
                .map(|()| stuffed.length),
        };
        let (packet, _) = self.queue.pop_front().expect("the front packet is there");
        Some((packet, length))
    }
}

/// Reads a picture header's 10 bits of `temporal_reference` and 3 bits of
/// `picture_coding_type` after the start code, 2.4.2.5. Gives `None` for a coding type that is
/// forbidden (0) or reserved (5 to 7), 2.4.3.4.
fn picture(bits: &[u8]) -> Option<Picture> {
    let reference = (u16::from(bits[0]) << 2) | u16::from(bits[1] >> 6);
    match (bits[1] >> 3) & 0b111 {
        coding_type @ 1..=4 => Some(Picture {
            reference,
            bidirectional: coding_type == 3,
        }),
        _ => None,
    }
}

/// Whether a packet may follow zero bytes that are stuffing: it starts with a picture header or a
/// sequence header, so the zeros cannot stand where a sequence header was.
fn may_follow_stuffing(data: &[u8]) -> bool {
    data.strip_prefix(&START_CODE_PREFIX[..])
        .and_then(<[u8]>::first)
        .is_some_and(|&code| code == code::PICTURE || code == code::SEQUENCE_HEADER)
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
    let zero_bytes = data.iter().rev().take_while(|&&byte| byte == 0).count();
    let set = data.len() - zero_bytes;
    // The code byte of the last start code must be among the set bytes: a start code at the
    // very end whose code is 0 is no slice.
    let last_code = data[..set]
        .windows(START_CODE_PREFIX.len())
        .rposition(|prefix| prefix == START_CODE_PREFIX)
        .and_then(|at| data[..set].get(at + START_CODE_PREFIX.len()));
    if zero_bytes < FEWEST_STUFFING_BYTES
        || !last_code.is_some_and(|code| code::SLICES.contains(code))
    {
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
        let user_data = [0, 0, 1, 0xb2, 0x55];
        for (second, expected) in [
            ([sequence_header(RATE_25), group(at(0, 2))].concat(), Ok(())),
            (group(at(0, 2)), Err(Unproven::NextPacket)),
            (
                [&user_data[..], &group(at(0, 2))].concat(),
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
        let mut held = HeldPackets::mpeg1();
        held.hold(all[0].clone());
        assert_eq!(held.release(), Some((all[0].clone(), None)));
        held.hold(all[1].clone());
        held.hold(all[2].clone());
        assert_eq!(held.release(), Some((all[1].clone(), None)));
        assert_eq!(held.release(), None);
        held.hold(all[3].clone());
        // A picture header of 8 bytes and a slice of 6.
        assert_eq!(held.release(), Some((all[2].clone(), Some(14))));
        assert_eq!(held.release(), Some((all[3].clone(), None)));
        assert!(held.is_empty());
    }

    #[test]
    fn a_held_packet_whose_group_is_not_shown_complete_is_sent_whole() {
        let all = two_groups(at(0, 0), &[0, 2, 1], 1, at(0, 4));
        let mut held = HeldPackets::mpeg1();
        for packet in &all {
            held.hold(packet.clone());
        }
        let released: Vec<_> = std::iter::from_fn(|| held.release()).collect();
        assert_eq!(
            released,
            all.into_iter()
                .map(|packet| (packet, None))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn stuffing_in_the_last_group_is_sent_whole_when_the_stream_ends() {
        let header = [sequence_header(RATE_25), group(at(0, 0))].concat();
        let all = packets(&header, &[0, 1], &[0]);
        let mut held = HeldPackets::mpeg1();
        for packet in &all {
            held.hold(packet.clone());
        }
        assert_eq!(held.release(), None);
        held.end();
        assert_eq!(held.release(), Some((all[0].clone(), None)));
        assert_eq!(held.release(), Some((all[1].clone(), None)));
        assert_eq!(held.release(), None);
    }

    #[test]
    fn packets_of_other_codecs_pass_straight_through() {
        let packet = coded_picture(0, I, true);
        let mut held = HeldPackets::passing();
        held.hold(packet.clone());
        assert_eq!(held.release(), Some((packet, None)));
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
