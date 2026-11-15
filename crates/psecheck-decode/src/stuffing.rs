//! Holds the packets of an MPEG-1 or MPEG-2 video stream while psecheck reads them, and finds
//! whether the zero bytes a packet carries after its last slice are stuffing.
//!
//! Every packet goes through [`Syntax`], which reads its start codes, headers and slice starts
//! and refuses a stream outside the set psecheck gives a verdict for. Why:
//! `docs/adr/0186-mpeg-video-gets-a-verdict-only-inside-a-set-psecheck-reads-itself.md`.
//!
//! ISO/IEC 11172-2 lets an encoder put any number of zero bytes before a start code
//! (`next_start_code()`, 2.3). FFmpeg's decoder, with the error detection `bitstream` that
//! psecheck sets, reports more than 8 bits after the last macroblock of a picture as an error.
//! A picture overwritten with zeros looks the same to it: FFmpeg's parser joins the zeros to the
//! packet before. So the zero bytes count as stuffing only in a group of pictures of an MPEG-1
//! stream whose temporal references number its pictures 0 to n - 1 in the order they are shown
//! and whose next group's time code is n pictures later, and only when the packet after them
//! starts with a picture or a sequence header. The decoder holds back a packet with zero bytes at
//! its end until its group is decided, leaves the zeros out when they are shown to be stuffing,
//! and refuses the file when they are not. Why:
//! `docs/adr/0172-zero-stuffing-after-the-last-slice-of-an-mpeg-1-picture-is-left-out.md`.
//!
//! A sequence end code at the end of a packet counts among the bits after the last macroblock
//! too, because FFmpeg's parser puts the code into the packet of the picture before it. The code
//! carries no picture, and the decoder leaves it out. [`Syntax`] refuses the stream when what
//! follows the code is not a sequence that every decoder shows the same way. Why:
//! `docs/adr/0174-a-sequence-end-code-after-the-last-slice-of-a-picture-is-left-out.md`.
//!
//! The clause numbers follow the text of the Draft International Standard of ISO/IEC 11172-2;
//! the published edition of 1993 was not at hand to compare.

use std::collections::{BTreeMap, VecDeque};

use crate::mpeg_video::{
    CodingType, FRAME_RATE_CODES, GroupHeader, Outside, PacketFacts, SEQUENCE_END_CODE, Syntax,
};

/// The most pictures a group can number: `temporal_reference` has 10 bits, 2.4.2.5. A group
/// with more packets is not shown complete, which also bounds how many packets the decoder holds
/// back.
const MOST_PICTURES: usize = 1 << 10;

/// The pictures per second a time code counts for each `picture_rate` of the sequence header,
/// 2.4.3.2, rounded to whole pictures as the semantics of `time_code` in 2.4.3.3 say. The index
/// is the code; 0 is forbidden, and a stream with a code past the table is refused before.
const TIME_CODE_RATES: [Option<u64>; *FRAME_RATE_CODES.end() as usize + 1] = [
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
    /// The group's time code cannot be counted.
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
    /// The stream is MPEG-2, whose zero bytes psecheck has no rule for.
    Mpeg2,
}

/// Where a group starts, counted in pictures from 00:00:00:00, by the time code and
/// `broken_link` of its header, 2.4.2.4 and 2.4.3.3. `None` when the stream does not let it be
/// counted: a drop-frame time code, which leaves out picture numbers, or a broken link, after
/// which the group may follow an edit.
fn group_start(header: GroupHeader, rate: Option<u64>) -> Option<u64> {
    let rate = rate.filter(|_| !header.drop_frame && !header.broken_link)?;
    let seconds =
        (u64::from(header.hours) * 60 + u64::from(header.minutes)) * 60 + u64::from(header.seconds);
    Some(seconds * rate + u64::from(header.pictures))
}

/// What a picture header says, 2.4.2.5 and 2.4.3.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Picture {
    /// `temporal_reference`: where the picture is shown in its group, modulo 1024.
    reference: u16,
    coding_type: CodingType,
}

/// The pictures of one group, in the order the stream stores them.
#[derive(Debug, Default)]
struct Group {
    /// The group's number in the stream, from 0.
    number: u64,
    /// Where it starts, when its header can be counted.
    start: Option<u64>,
    /// The pictures per second its time code counts.
    rate: Option<u64>,
    pictures: Vec<Picture>,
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
    /// Takes in what the next packet holds. Gives the zero bytes at its end that are stuffing
    /// if their group turns out complete, or `None` when the packet has none to leave out.
    fn read(&mut self, facts: &PacketFacts) -> Option<Stuffed> {
        // A packet that starts with a group header may stand after zeros that were a sequence
        // header.
        let bare_group = facts.group.is_some() && facts.rate.is_none();
        if std::mem::take(&mut self.after_stuffing) && bare_group {
            self.group.bare_group_after_stuffing = true;
        }
        if let Some(rate) = facts.rate {
            self.rate = TIME_CODE_RATES.get(usize::from(rate)).copied().flatten();
        }
        if let Some(header) = facts.group {
            let next = Group {
                number: self.group.number + 1,
                start: group_start(header, self.rate),
                rate: self.rate,
                ..Group::default()
            };
            self.end_group(Some(&next));
            self.group = next;
        }
        self.group.pictures.push(Picture {
            reference: facts.reference,
            coding_type: facts.coding_type,
        });
        self.group.packets += 1;
        if self.group.packets > MOST_PICTURES {
            self.decide(Err(Unproven::References));
        }
        let length = facts.without_stuffing?;
        self.group.stuffed = true;
        self.after_stuffing = true;
        if facts.mpeg2 {
            self.decide(Err(Unproven::Mpeg2));
        }
        Some(Stuffed {
            length,
            group: self.group.number,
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

/// What a held packet of an MPEG stream inside the set ends in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Ending {
    /// The packet's length without the sequence end code it ends in.
    without_end_code: Option<usize>,
    /// The zero bytes after its last slice, before the end code if it has one.
    stuffed: Option<Stuffed>,
    /// Whether its picture rests on `closed_gop`.
    rests_on_closed_gop: bool,
}

/// How a packet goes to FFmpeg.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sending {
    /// The bytes sent, from the start of the packet, when bytes at its end are left out: a
    /// sequence end code, zero stuffing or both.
    pub(crate) length: Option<usize>,
    /// Whether zero stuffing is among the bytes left out.
    pub(crate) stuffing: bool,
    /// Whether the packet holds a B picture that FFmpeg decodes without its forward reference
    /// because its group is marked `closed_gop`.
    pub(crate) rests_on_closed_gop: bool,
}

/// Packets read and not yet sent. In an MPEG-1 or MPEG-2 video stream a packet with zero bytes
/// after its last slice waits until its group of pictures has ended, and the packets after it
/// wait behind it. Packets of other codecs pass straight through.
#[derive(Debug)]
pub(crate) struct HeldPackets<P> {
    /// The syntax and the groups of pictures of an MPEG-1 or MPEG-2 video stream, and `None`
    /// for any other codec.
    stream: Option<(Syntax, Groups)>,
    queue: VecDeque<(P, Result<Ending, Outside>)>,
}

impl<P: AsRef<[u8]>> HeldPackets<P> {
    /// Packets of an MPEG-1 or MPEG-2 video stream whose decoder is opened with `configuration`,
    /// the decoder configuration the container stores for the stream.
    pub(crate) fn mpeg(configuration: &[u8]) -> Self {
        Self {
            stream: Some((Syntax::opened_with(configuration), Groups::default())),
            queue: VecDeque::new(),
        }
    }

    /// Packets of any other video stream, which pass straight through.
    pub(crate) fn passing() -> Self {
        Self {
            stream: None,
            queue: VecDeque::new(),
        }
    }

    /// Holds the next packet of the stream.
    pub(crate) fn hold(&mut self, packet: P) {
        let data = packet.as_ref();
        let ending = match &mut self.stream {
            None => Ok(Ending {
                without_end_code: None,
                stuffed: None,
                rests_on_closed_gop: false,
            }),
            Some((syntax, groups)) => syntax.packet(data).map(|facts| Ending {
                without_end_code: facts.end_code.then(|| data.len() - SEQUENCE_END_CODE.len()),
                stuffed: groups.read(&facts),
                rests_on_closed_gop: facts.rests_on_closed_gop,
            }),
        };
        self.queue.push_back((packet, ending));
    }

    /// Ends the stream: it has no more packets.
    pub(crate) fn end(&mut self) {
        if let Some((_, groups)) = &mut self.stream {
            groups.end();
        }
    }

    /// Why the first packet that waits puts the stream outside the set, when it does.
    pub(crate) fn first_outside(&self) -> Option<Outside> {
        self.queue.front().and_then(|(_, ending)| ending.err())
    }

    /// Whether no packet waits.
    pub(crate) fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// The first packet, when it may be sent, with how to send it, or with why the stream is
    /// outside the set psecheck gives a verdict for. `None` while the group of a packet with
    /// zero bytes at its end is not decided.
    pub(crate) fn release(&mut self) -> Option<(P, Result<Sending, Outside>)> {
        let (_, ending) = self.queue.front()?;
        let sending = self.sending(*ending)?;
        let (packet, _) = self.queue.pop_front().expect("the front packet is there");
        Some((packet, sending))
    }

    /// How a packet with this ending is sent: `None` while that is undecided.
    fn sending(&self, ending: Result<Ending, Outside>) -> Option<Result<Sending, Outside>> {
        let ending = match ending {
            Ok(ending) => ending,
            Err(outside) => return Some(Err(outside)),
        };
        let stuffing = match ending.stuffed {
            None => None,
            Some(stuffed) => {
                let (_, groups) = self
                    .stream
                    .as_ref()
                    .expect("only an MPEG stream finds zero bytes to leave out");
                if groups.decision(stuffed)?.is_err() {
                    return Some(Err(Outside::UnprovenStuffing));
                }
                Some(stuffed.length)
            }
        };
        Some(Ok(Sending {
            length: stuffing.or(ending.without_end_code),
            stuffing: stuffing.is_some(),
            rests_on_closed_gop: ending.rests_on_closed_gop,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mpeg_video::testing::{
        self, B, I, P, RATE_25, mpeg1_headers, mpeg1_picture, mpeg2_headers, mpeg2_picture,
    };

    /// `picture_rate` codes of 2.4.3.2.
    const RATE_24_CODE: u8 = 2;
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

    /// What an MPEG-1 packet with one picture holds, with stuffing after it or not.
    fn picture(reference: u16, coding_type: CodingType, stuffed: bool) -> PacketFacts {
        PacketFacts {
            mpeg2: false,
            rate: None,
            group: None,
            reference,
            coding_type,
            without_stuffing: stuffed.then_some(14),
            end_code: false,
            rests_on_closed_gop: false,
        }
    }

    /// The packets of a group: a sequence header with the rate code `rate` and the group header
    /// `header` before its first picture, a picture per reference, and stuffing after the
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

    /// What is decided for the first stuffed packet of a stream.
    fn decision(packets: &[PacketFacts]) -> Result<(), Unproven> {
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
    fn stuffing_in_a_group_that_the_next_group_confirms_is_left_out() {
        let all = two_groups(at(0, 0), &[0, 2, 1], 2, at(0, 3));
        let mut groups = Groups::default();
        let stuffed: Vec<Option<Stuffed>> = all.iter().map(|packet| groups.read(packet)).collect();
        let first = stuffed[1].expect("the second packet has stuffing");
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
    fn temporal_references_in_the_order_the_pictures_are_shown_complete_a_group() {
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
        let mut groups = Groups::default();
        let mut all = packets(Some(RATE_25_CODE), Some(at(0, 0)), &references, &[0]);
        let first = groups.read(&all.remove(0)).expect("stuffing");
        for packet in &all {
            groups.read(packet);
        }
        // 1,024 pictures can still be complete.
        assert_eq!(groups.decision(first), None);
        groups.read(&picture(0, Intra, false));
        assert_eq!(groups.decision(first), Some(Err(Unproven::References)));
    }

    #[test]
    fn a_drop_frame_time_code_proves_nothing() {
        let dropping = |pictures| GroupHeader {
            drop_frame: true,
            ..at(0, pictures)
        };
        let groups = |first, second| {
            [
                packets(Some(RATE_29_97_CODE), Some(first), &[0, 1], &[1]),
                packets(Some(RATE_29_97_CODE), Some(second), &[0], &[]),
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
        let broken = |pictures| GroupHeader {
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
        let all = [
            packets(Some(RATE_29_97_CODE), Some(at(0, 29)), &[0], &[0]),
            packets(Some(RATE_29_97_CODE), Some(at(1, 0)), &[0], &[]),
        ]
        .concat();
        assert_eq!(decision(&all), Ok(()));
    }

    #[test]
    fn a_rate_that_changes_between_groups_proves_nothing() {
        // 24 pictures at 25 per second end at 00:00:00:24, and at 24 per second at 00:00:01:00.
        let references: Vec<u16> = (0..24).collect();
        for (rate, next, expected) in [
            (RATE_25_CODE, at(0, 24), Ok(())),
            (RATE_24_CODE, at(1, 0), Err(Unproven::NextNotCounted)),
        ] {
            let all = [
                packets(Some(RATE_25_CODE), Some(at(0, 0)), &references, &[23]),
                packets(Some(rate), Some(next), &[0], &[]),
            ]
            .concat();
            assert_eq!(decision(&all), expected);
        }
    }

    #[test]
    fn stuffing_proves_nothing_unless_a_picture_or_a_sequence_header_follows_it() {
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
    }

    #[test]
    fn a_picture_outside_a_group_proves_nothing() {
        let all = [
            packets(Some(RATE_25_CODE), None, &[0], &[0]),
            packets(Some(RATE_25_CODE), Some(at(0, 1)), &[0], &[]),
        ]
        .concat();
        assert_eq!(decision(&all), Err(Unproven::NoCount));
    }

    #[test]
    fn stuffing_in_the_last_group_proves_nothing() {
        assert_eq!(
            decision(&packets(
                Some(RATE_25_CODE),
                Some(at(0, 0)),
                &[0, 2, 1],
                &[2]
            )),
            Err(Unproven::LastGroup)
        );
    }

    #[test]
    fn a_time_code_that_wraps_proves_nothing() {
        // Two pictures after 23:59:59:23 at 25 pictures per second is 00:00:00:00 of the next
        // day.
        let late = |hours| GroupHeader {
            hours,
            minutes: 59,
            ..at(59, 23)
        };
        let next = |hours| GroupHeader { hours, ..at(0, 0) };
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
        let dropping = GroupHeader {
            drop_frame: true,
            ..at(0, 0)
        };
        let mut groups = Groups::default();
        for packet in [
            packets(Some(RATE_25_CODE), Some(dropping), &[3, 3], &[]),
            packets(None, Some(at(0, 0)), &[0], &[]),
        ]
        .concat()
        {
            assert_eq!(groups.read(&packet), None);
        }
        groups.end();
        assert!(groups.decided.is_empty());
    }

    #[test]
    fn zero_bytes_in_an_mpeg_2_stream_are_not_shown_to_be_stuffing() {
        let mut all = two_groups(at(0, 0), &[0, 2, 1], 2, at(0, 3));
        for packet in &mut all {
            packet.mpeg2 = true;
        }
        let mut groups = Groups::default();
        groups.read(&all[0]);
        let stuffed = groups.read(&all[1]).expect("stuffing");
        // Decided at once: no later packet can change it.
        assert_eq!(groups.decision(stuffed), Some(Err(Unproven::Mpeg2)));
    }

    /// Zero bytes enough to be left out.
    const STUFFING: [u8; 4] = [0; 4];

    /// The packets of two groups of an MPEG-1 stream at 25 pictures per second: I, P and B
    /// pictures with the references 0, 2 and 1 in a group at 00:00:00:00, with stuffing after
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

    /// A packet sent whole.
    const WHOLE: Sending = Sending {
        length: None,
        stuffing: false,
        rests_on_closed_gop: false,
    };

    #[test]
    fn a_held_packet_waits_for_its_group_and_the_packets_after_it_wait_behind_it() {
        let all = stream(3);
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(all[0].clone());
        assert_eq!(held.release(), Some((all[0].clone(), Ok(WHOLE))));
        held.hold(all[1].clone());
        held.hold(all[2].clone());
        assert_eq!(held.release(), Some((all[1].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), None);
        held.hold(all[3].clone());
        // A picture header of 9 bytes, two slices of 6 and the byte after the last set bit.
        assert_eq!(
            held.release(),
            Some((
                all[2].clone(),
                Ok(Sending {
                    length: Some(22),
                    stuffing: true,
                    rests_on_closed_gop: false,
                })
            ))
        );
        assert_eq!(held.release(), Some((all[3].clone(), Ok(WHOLE))));
        assert!(held.is_empty());
    }

    #[test]
    fn a_held_packet_whose_group_is_not_shown_complete_is_refused() {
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
    fn stuffing_in_the_last_group_is_refused_when_the_stream_ends() {
        let all = &stream(3)[..3];
        let mut held = HeldPackets::mpeg(&[]);
        for packet in all {
            held.hold(packet.clone());
        }
        assert_eq!(held.release(), Some((all[0].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), Some((all[1].clone(), Ok(WHOLE))));
        assert_eq!(held.release(), None);
        held.end();
        assert_eq!(
            held.release(),
            Some((all[2].clone(), Err(Outside::UnprovenStuffing)))
        );
        assert_eq!(held.release(), None);
    }

    #[test]
    fn zero_bytes_in_an_mpeg_2_stream_are_refused_without_waiting() {
        let first = [mpeg2_headers(), mpeg2_picture(0, I), STUFFING.to_vec()].concat();
        let mut held = HeldPackets::mpeg(&[]);
        held.hold(first.clone());
        assert_eq!(
            held.release(),
            Some((first, Err(Outside::UnprovenStuffing)))
        );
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
        let packet = mpeg1_picture(0, I);
        held.hold(packet.clone());
        assert_eq!(
            held.release(),
            Some((packet, Err(Outside::NoSequenceHeaderFirst)))
        );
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
        // Decided at once: what follows the code is read when it comes.
        assert_eq!(
            held.release(),
            Some((
                first.clone(),
                Ok(Sending {
                    length: Some(first.len() - 4),
                    stuffing: false,
                    rests_on_closed_gop: false,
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
    fn zero_stuffing_before_a_sequence_end_code_needs_its_group_shown_complete() {
        let ended = |next| {
            let mut all = stream(next);
            all[2].extend(SEQUENCE_END_CODE);
            all
        };
        let last_of_the_first_group = |all: Vec<Vec<u8>>| {
            let mut held = HeldPackets::mpeg(&[]);
            for packet in all {
                held.hold(packet);
            }
            held.end();
            std::iter::from_fn(|| held.release())
                .nth(2)
                .expect("a third packet")
                .1
        };
        // The stuffing and the code after it are both left out.
        assert_eq!(
            last_of_the_first_group(ended(3)),
            Ok(Sending {
                length: Some(22),
                stuffing: true,
                rests_on_closed_gop: false,
            })
        );
        assert_eq!(
            last_of_the_first_group(ended(4)),
            Err(Outside::UnprovenStuffing)
        );
        // At the end of the stream no group follows.
        assert_eq!(
            last_of_the_first_group(ended(3)[..3].to_vec()),
            Err(Outside::UnprovenStuffing)
        );
    }

    #[test]
    fn a_b_picture_that_rests_on_closed_gop_is_sent_with_that_note() {
        let closed = testing::Group {
            closed: true,
            ..testing::Group::default()
        };
        let mut held = HeldPackets::mpeg(&[]);
        held.hold([mpeg2_headers(), closed.bytes(), mpeg2_picture(0, I)].concat());
        held.hold(mpeg2_picture(1, B));
        let sent: Vec<_> = std::iter::from_fn(|| held.release())
            .map(|(_, sending)| sending)
            .collect();
        assert_eq!(
            sent,
            [
                Ok(WHOLE),
                Ok(Sending {
                    rests_on_closed_gop: true,
                    ..WHOLE
                })
            ]
        );
    }
}
