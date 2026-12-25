//! Holds the pictures of a VVC (H.266) stream, as FFmpeg returns them, against the order they are shown
//! in.
//!
//! FFmpeg's VVC decoder logs the picture order count of each picture it returns
//! ([`LOG_FORMAT`]). The counts start again at each coded video sequence, so this module finds where a
//! sequence starts, by the types of the units in each packet (ITU-T H.266 7.4.2.2). The rest
//! is in [`crate::return_order`]. Why:
//! `docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.
//!
//! It also counts the pictures FFmpeg never returns, with [`crate::sequence_starts`]. Why:
//! `docs/adr/0625-the-pictures-of-a-vvc-stream-that-ffmpeg-does-not-return-are-counted.md`.
//!
//! The decoder has to return each picture in the call that logs its count. FFmpeg's does so with the
//! flag for low delay, which seizurecheck sets
//! (`docs/adr/0200-the-decoder-runs-on-one-thread.md`).

use std::collections::VecDeque;
use std::ffi::CStr;

use crate::h264::{split_at_start_codes, split_length, units};
use crate::info::LeadingPictures;
use crate::return_order::{Misplaced, ReturnOrder};
use crate::sequence_starts::{Dropped, SequenceStarts};

/// The format of the line FFmpeg logs for a picture it returns (`ff_vvc_output_frame` in
/// `libavcodec/vvc/refs.c`).
pub(crate) const LOG_FORMAT: &CStr = c"Output frame with POC %d.\n";

/// The picture order count in a line of FFmpeg's log, or `None` when the line is not one that
/// [`LOG_FORMAT`] writes.
pub(crate) fn logged_count(line: &str) -> Option<i64> {
    line.strip_prefix("Output frame with POC ")?
        .strip_suffix('.')?
        .parse()
        .ok()
}

/// Why a stream gets no verdict where FFmpeg overlooks the end of a sequence. The pictures that then come
/// back can be ones that are predicted from the sequence before, and that a decoder has to leave out
/// (RASL pictures, ITU-T H.266 7.4.2.2).
pub(crate) const OVERLOOKED_END: &str = "a VVC stream in which a sequence ends in the packet before a random access \
     picture, where FFmpeg overlooks it and can return pictures that are not to be shown";

/// Where the coded video sequences of a stream start, and the order of the pictures FFmpeg returns.
#[derive(Debug)]
pub(crate) struct PictureOrder {
    /// The size of the length before each unit of a packet, or 0 when the units follow start codes.
    length_size: usize,
    /// The packet of a unit that ends the sequence, where it came after the last picture.
    ended: Option<u64>,
    order: ReturnOrder,
    starts: SequenceStarts,
    /// Whether FFmpeg leaves out the RASL pictures that come next, because the random access picture
    /// before them starts a sequence.
    leading_skipped: bool,
    /// The packets of the pictures that start a sequence in which FFmpeg may leave out the pictures up to
    /// a recovery point, up to the first frame that comes back after each. FFmpeg goes on to leave them
    /// out where the next sequence starts before that point.
    refreshes: VecDeque<u64>,
    /// Whether FFmpeg may still hold a recovery point that it goes by again from the next start of a
    /// sequence on. A random access picture inside a sequence makes it return pictures before it reached
    /// that point, and it then forgets the point only at a later start (`decode_recovery_flag` and
    /// `decode_recovery_poc` in `libavcodec/vvc/ps.c`).
    recovery_point_held: bool,
    opening: Opening,
}

/// Whether the stream starts at a gradual decoding refresh picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Opening {
    /// It does not.
    Other,
    /// It does, and no frame has come back.
    Refresh,
    /// It does, and a frame came back.
    RefreshReturned,
}

impl PictureOrder {
    /// Starts with the decoder configuration the stream carries. A configuration record of MP4 states the
    /// size of the lengths in its first byte, which is not 0 (`cbs_h266_split_fragment` in
    /// `libavcodec/cbs_h266.c`).
    pub(crate) fn new(configuration: &[u8]) -> Self {
        let length_size = match configuration.first() {
            None | Some(0) => 0,
            Some(sizes) => usize::from(sizes >> 1 & 0b11) + 1,
        };
        Self {
            length_size,
            ended: None,
            order: ReturnOrder::default(),
            starts: SequenceStarts::default(),
            leading_skipped: false,
            refreshes: VecDeque::new(),
            recovery_point_held: false,
            opening: Opening::Other,
        }
    }

    /// Takes the next packet. An error where FFmpeg overlooks the end of a sequence: its decoder goes by an
    /// end in the packet of the next picture alone (`decode_nal_units` in `libavcodec/vvc/dec.c`).
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), &'static str> {
        self.starts.packet();
        let size = self.length_size;
        if size == 0 {
            units(data, split_at_start_codes).try_for_each(|unit| self.unit(unit))
        } else {
            units(data, |rest| split_length(rest, size)).try_for_each(|unit| self.unit(unit))
        }
    }

    /// Takes a unit. One that FFmpeg passes over changes nothing.
    fn unit(&mut self, unit: &[u8]) -> Result<(), &'static str> {
        /// A picture that can be predicted from pictures before the random access picture it follows and
        /// is shown before it.
        const RASL_PICTURE: u8 = 3;
        const IDR_PICTURES: [u8; 2] = [7, 8];
        const GRADUAL_DECODING_REFRESH_PICTURE: u8 = 10;
        /// A clean random access picture and a gradual decoding refresh picture.
        const RANDOM_ACCESS_PICTURES: [u8; 2] = [9, GRADUAL_DECODING_REFRESH_PICTURE];
        /// The end of a sequence and the end of the stream.
        const ENDS: [u8; 2] = [21, 22];

        let [first, second, ..] = unit else {
            return Ok(());
        };
        let kind = second >> 3;
        // The header FFmpeg refuses (`vvc_parse_nal_header` in `libavcodec/h2645_parse.c`): with the first bit
        // set, without a temporal layer, or of a random access picture above the lowest layer.
        let layer_plus_one = second & 0b111;
        if first >> 7 == 1 || layer_plus_one == 0 || (matches!(kind, 7..=11) && layer_plus_one > 1)
        {
            return Ok(());
        }
        // The other types up to 11 are reserved, and FFmpeg passes over them (`decode_nal_unit` in
        // `libavcodec/vvc/dec.c`).
        let is_slice = matches!(kind, 0..=3 | 7..=10);
        let packet = self.starts.number();
        if ENDS.contains(&kind) {
            self.ended = Some(packet);
        }
        if !is_slice || self.order.awaits(packet) {
            return Ok(());
        }
        let ended = self.ended.take();
        let random_access = RANDOM_ACCESS_PICTURES.contains(&kind);
        if random_access && ended.is_some_and(|end| end != packet) {
            return Err(OVERLOOKED_END);
        }
        let first = !self.starts.picture_read();
        // FFmpeg takes the opening of the stream for the end of a sequence, for the first packet alone.
        let ended = ended.is_some() || packet == 1;
        if IDR_PICTURES.contains(&kind) || (random_access && ended) {
            self.order.start_sequence();
            self.starts.start();
            self.leading_skipped = true;
            if kind == GRADUAL_DECODING_REFRESH_PICTURE {
                // It brings a recovery point of its own.
                self.recovery_point_held = false;
                self.refreshes.push_back(packet);
                if first {
                    self.opening = Opening::Refresh;
                }
            } else if self.recovery_point_held {
                self.refreshes.push_back(packet);
            }
        } else if random_access {
            self.leading_skipped = false;
            // A frame that came back since the last refresh shows that its recovery point was reached.
            self.recovery_point_held |= !self.refreshes.is_empty();
        }
        self.order.picture(packet, None);
        if kind == RASL_PICTURE && self.leading_skipped {
            self.starts.skipped(true);
        } else {
            self.starts.picture(true);
        }
        Ok(())
    }

    /// Takes a frame FFmpeg returned, with the number of its packet and the picture order count FFmpeg
    /// logged for it. An error where FFmpeg does not return the pictures in the order they are shown in,
    /// or where that is not known.
    pub(crate) fn returned(&mut self, packet: u64, count: Option<i64>) -> Result<(), Misplaced> {
        let mut refreshed = false;
        while self
            .refreshes
            .pop_front_if(|start| *start <= packet)
            .is_some()
        {
            refreshed = true;
        }
        if self.opening == Opening::Refresh {
            // What is missing here comes before every frame of the video.
            self.opening = Opening::RefreshReturned;
            self.starts.miss_before(packet);
        }
        self.starts.returned(packet);
        if refreshed {
            self.starts.miss_before(packet);
        }
        self.order.returned_at(packet, count)
    }

    /// What FFmpeg dropped where a coded video sequence starts after the first picture.
    pub(crate) fn sequence_starts(&mut self) -> &mut SequenceStarts {
        &mut self.starts
    }

    /// What FFmpeg dropped before the frame returned last where a coded video sequence starts.
    pub(crate) fn dropped_at_a_sequence_start(&self) -> Dropped {
        self.starts.dropped()
    }

    /// The pictures at the start of the stream that FFmpeg left out so far, because they can be
    /// predicted from pictures before it: the RASL pictures of the random access picture that starts it,
    /// and the pictures before the recovery point of a gradual decoding refresh.
    pub(crate) fn left_out_at_the_start(&self) -> Option<LeadingPictures> {
        let pictures = self.starts.left_out_at_the_start();
        match self.opening {
            Opening::Other => (pictures > 0).then_some(LeadingPictures::Counted(pictures)),
            Opening::Refresh => None,
            Opening::RefreshReturned => Some(LeadingPictures::BeforeTheRecoveryPoint(pictures)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{OVERLOOKED_END, PictureOrder, logged_count};
    use crate::info::LeadingPictures;
    use crate::return_order::Misplaced;
    use crate::sequence_starts::{Dropped, InEdits};

    const TRAIL: u8 = 0;
    const RADL: u8 = 2;
    const RASL: u8 = 3;
    const IDR: u8 = 7;
    const CLEAN_RANDOM_ACCESS: u8 = 9;
    const GRADUAL_REFRESH: u8 = 10;
    const PARAMETER_SET: u8 = 15;
    const END_OF_SEQUENCE: u8 = 21;
    const END_OF_STREAM: u8 = 22;

    /// A stream after these packets, each given by the types of its units, once with units after start
    /// codes and once after lengths of two bytes, as the record says.
    fn streams(packets: &[&[u8]]) -> [Result<PictureOrder, &'static str>; 2] {
        [&[][..], &[0b1111_1010]].map(|configuration| {
            let mut order = PictureOrder::new(configuration);
            for (number, kinds) in (1..).zip(packets) {
                let start: &[u8] = if configuration.is_empty() {
                    &[0, 0, 1]
                } else {
                    &[0, 3]
                };
                let data: Vec<u8> = kinds
                    .iter()
                    .flat_map(|kind| [start, &[0, kind << 3 | 1, 0x80]].concat())
                    .collect();
                order.packet(&data)?;
                assert_eq!(order.sequence_starts().number(), number);
            }
            Ok(order)
        })
    }

    /// Whether the frames, each given by the number of its packet and its order count, come back in
    /// order.
    fn order_of(packets: &[&[u8]], returned: &[(u64, i64)]) -> Result<(), Misplaced> {
        let [codes, lengths] = streams(packets).map(|order| {
            let mut order = order.expect("no end that FFmpeg overlooks");
            returned
                .iter()
                .try_for_each(|&(packet, count)| order.returned(packet, Some(count)))
        });
        assert_eq!(codes, lengths);
        codes
    }

    /// What was left out at the start of a stream and what FFmpeg dropped later, as pictures and
    /// places, once the frames of the packets `returned` came back and, with `ended`, the stream ended.
    /// Each frame has the next order count.
    fn left_out(
        packets: &[&[u8]],
        returned: &[u64],
        ended: bool,
    ) -> (Option<LeadingPictures>, (u64, u64)) {
        let [codes, lengths] = streams(packets).map(|order| {
            let mut order = order.expect("no end that FFmpeg overlooks");
            for (&packet, count) in returned.iter().zip(0..) {
                assert_eq!(order.returned(packet, Some(count)), Ok(()));
            }
            if ended {
                order.sequence_starts().end();
            }
            let Dropped { pictures, places } = order.dropped_at_a_sequence_start();
            (order.left_out_at_the_start(), (pictures, places))
        });
        assert_eq!(codes, lengths);
        codes
    }

    #[test]
    fn a_picture_that_waits_where_a_sequence_starts_and_never_comes_back_is_dropped() {
        let packets: [&[u8]; 5] = [&[IDR], &[TRAIL], &[TRAIL], &[IDR, IDR], &[TRAIL]];
        // Until a frame of the second sequence comes back, the two can still come.
        assert_eq!(left_out(&packets, &[1], false), (None, (0, 0)));
        assert_eq!(left_out(&packets, &[1, 4], false), (None, (2, 1)));
        assert_eq!(left_out(&packets, &[1, 4, 5], true), (None, (2, 1)));
        assert_eq!(left_out(&packets, &[1, 2, 3, 4, 5], true), (None, (0, 0)));
        // One that is missing at the end of the stream counts there.
        assert_eq!(left_out(&packets, &[1, 3, 4], true), (None, (2, 2)));
    }

    #[test]
    fn a_rasl_picture_counts_where_the_random_access_picture_before_it_starts_a_sequence() {
        let start: &[u8] = &[CLEAN_RANDOM_ACCESS];
        let ended: &[u8] = &[END_OF_SEQUENCE, CLEAN_RANDOM_ACCESS];
        let leading = |pictures| Some(LeadingPictures::Counted(pictures));
        for (packets, returned, expected) in [
            // At the start of the stream.
            (
                &[start, &[RASL, RASL], &[RADL], &[RASL], &[TRAIL]][..],
                &[3, 1, 5][..],
                (leading(2), (0, 0)),
            ),
            // After the end of a sequence, before and after the frame of the picture that starts one.
            (&[&[IDR], ended, &[RASL]], &[1, 2], (None, (1, 1))),
            // Behind a random access picture inside a sequence FFmpeg returns them.
            (&[&[IDR], start, &[RASL]], &[1, 3, 2], (None, (0, 0))),
            (
                &[start, &[RASL], start, &[RASL]],
                &[1, 4, 3],
                (leading(1), (0, 0)),
            ),
            // One that does not come back is missing like any other.
            (&[&[IDR], start, &[RASL]], &[1, 2], (None, (1, 1))),
        ] {
            assert_eq!(left_out(packets, returned, true), expected, "{packets:?}");
        }
    }

    #[test]
    fn the_pictures_before_the_recovery_point_are_left_out_at_the_start() {
        let refresh: &[u8] = &[GRADUAL_REFRESH];
        let picture: &[u8] = &[TRAIL];
        let before = |pictures| Some(LeadingPictures::BeforeTheRecoveryPoint(pictures));
        let packets = [refresh, picture, picture, picture, picture, &[IDR], picture];
        // Nothing is known until a frame comes back.
        assert_eq!(left_out(&packets, &[], false), (None, (0, 0)));
        assert_eq!(left_out(&packets, &[3], false), (before(2), (0, 0)));
        // The picture at the recovery point is shown after the first frame that comes back.
        assert_eq!(left_out(&packets, &[4], false), (before(3), (0, 0)));
        for ended in [false, true] {
            assert_eq!(
                left_out(&packets, &[4, 3, 5, 6, 7], ended),
                (before(2), (0, 0))
            );
            // Those after the recovery point that never come back were dropped.
            assert_eq!(left_out(&packets, &[3, 6, 7], ended), (before(2), (2, 1)));
        }
        // The first picture is the recovery point.
        assert_eq!(
            left_out(&packets, &[1, 2, 3, 4, 5, 6, 7], true),
            (before(0), (0, 0))
        );
        // No frame of the first sequence comes back, and FFmpeg goes on to the recovery point in the next.
        let packets = [refresh, picture, &[IDR], picture, picture];
        assert_eq!(left_out(&packets, &[3, 4, 5], true), (before(2), (0, 0)));
        assert_eq!(left_out(&packets, &[5], true), (before(4), (0, 0)));
        assert_eq!(left_out(&packets, &[4, 3, 5], true), (before(2), (0, 0)));
        // RASL pictures behind it count too.
        assert_eq!(
            left_out(&[refresh, &[RASL], picture, picture], &[3, 4], true),
            (before(2), (0, 0))
        );
        // A refresh inside a sequence leaves nothing out.
        assert_eq!(
            left_out(&[&[IDR], refresh, picture], &[1, 2, 3], true),
            (None, (0, 0))
        );
    }

    #[test]
    fn the_pictures_before_the_recovery_point_of_a_later_sequence_are_dropped_at_its_start() {
        let again: &[u8] = &[END_OF_SEQUENCE, GRADUAL_REFRESH];
        let picture: &[u8] = &[TRAIL];
        let packets: [&[u8]; 7] = [&[IDR], again, picture, picture, picture, &[IDR], picture];
        // Known as soon as a frame after the recovery point comes back.
        assert_eq!(left_out(&packets, &[1], false), (None, (0, 0)));
        for (returned, dropped) in [
            (&[1, 4][..], (2, 1)),
            // The picture at the recovery point can come back later.
            (&[1, 5], (3, 1)),
            (&[1, 5, 4], (2, 1)),
            (&[1, 4, 5, 6, 7], (2, 1)),
            // One that waits at the next sequence is dropped there.
            (&[1, 4, 6, 7], (3, 2)),
            // The next sequence starts before the recovery point, and its first picture is before it too.
            (&[1, 7], (5, 1)),
            // The refresh picture is the recovery point.
            (&[1, 2, 3, 4], (0, 0)),
        ] {
            assert_eq!(
                left_out(&packets, returned, false),
                (None, dropped),
                "{returned:?}"
            );
        }
        // Behind a refresh at the start of the stream too.
        let packets: [&[u8]; 5] = [&[GRADUAL_REFRESH], picture, again, picture, picture];
        let before = |pictures| Some(LeadingPictures::BeforeTheRecoveryPoint(pictures));
        assert_eq!(left_out(&packets, &[2, 5], false), (before(1), (2, 1)));
        // Nothing before the first frame that comes back is inside the video.
        assert_eq!(left_out(&packets, &[5], true), (before(4), (0, 0)));
        let rasl: &[u8] = &[RASL];
        let random_access: &[u8] = &[END_OF_SEQUENCE, CLEAN_RANDOM_ACCESS];
        let packets: [&[u8]; 6] = [
            &[GRADUAL_REFRESH],
            picture,
            random_access,
            rasl,
            rasl,
            picture,
        ];
        assert_eq!(left_out(&packets, &[6], true), (before(5), (0, 0)));
        assert_eq!(left_out(&packets, &[3, 6], true), (before(2), (2, 1)));
    }

    #[test]
    fn a_recovery_point_that_was_not_reached_counts_again_from_the_next_start_of_a_sequence() {
        let refresh: &[u8] = &[GRADUAL_REFRESH];
        let picture: &[u8] = &[TRAIL];
        let before = |pictures| Some(LeadingPictures::BeforeTheRecoveryPoint(pictures));
        for inside in [CLEAN_RANDOM_ACCESS, GRADUAL_REFRESH] {
            // The random access picture inside the sequence comes back before the recovery point.
            let packets = [
                refresh,
                &[inside],
                &[IDR],
                picture,
                picture,
                &[IDR],
                picture,
            ];
            for (returned, dropped) in [
                (&[2][..], (0, 0)),
                (&[2, 5], (2, 1)),
                (&[2, 5, 6, 7], (2, 1)),
                // The point can lie behind the next start too.
                (&[2, 7], (4, 1)),
                (&[2, 3, 4, 5, 6, 7], (0, 0)),
            ] {
                assert_eq!(
                    left_out(&packets, returned, false),
                    (before(1), dropped),
                    "{inside} {returned:?}"
                );
            }
        }
    }

    #[test]
    fn a_recovery_point_that_was_reached_does_not_count_again() {
        let mut order = PictureOrder::new(&[]);
        let mut take = |kind: u8, returned: &[(u64, i64)]| {
            assert_eq!(order.packet(&[0, 0, 1, 0, kind << 3 | 1, 0x80]), Ok(()));
            for &(packet, count) in returned {
                assert_eq!(order.returned(packet, Some(count)), Ok(()));
            }
            order.dropped_at_a_sequence_start()
        };
        // The recovery point is the first picture, and one of the second sequence is shown before the IDR
        // picture that starts it and is still to come.
        for (kind, returned) in [
            (GRADUAL_REFRESH, &[(1, 0)][..]),
            (CLEAN_RANDOM_ACCESS, &[(2, 1)]),
            (IDR, &[]),
            (RADL, &[(4, 0)]),
        ] {
            assert_eq!(take(kind, returned), Dropped::default(), "{kind}");
        }
    }

    #[test]
    fn a_packet_without_a_picture_at_the_start_takes_the_start_away_from_the_next_picture() {
        // FFmpeg then returns the pictures it leaves out at the start of a stream.
        let sets: &[u8] = &[PARAMETER_SET];
        for kind in [CLEAN_RANDOM_ACCESS, GRADUAL_REFRESH] {
            assert_eq!(
                left_out(&[sets, &[kind], &[RASL]], &[3, 2], true),
                (None, (0, 0)),
                "{kind}"
            );
        }
        // An IDR picture starts the first sequence in any case, and no second one.
        assert_eq!(
            left_out(&[sets, &[IDR], &[RASL]], &[2], true),
            (Some(LeadingPictures::Counted(1)), (0, 0))
        );
    }

    #[test]
    fn a_picture_that_the_edit_list_leaves_out_is_not_missing_before_the_recovery_point() {
        let mut order = PictureOrder::new(&[]);
        for (kind, in_edits) in [
            (GRADUAL_REFRESH, InEdits::LeftOut),
            (TRAIL, InEdits::Shown),
            (TRAIL, InEdits::Shown),
        ] {
            order.sequence_starts().next_in_edits(in_edits);
            assert_eq!(order.packet(&[0, 0, 1, 0, kind << 3 | 1, 0x80]), Ok(()));
        }
        assert_eq!(order.returned(3, Some(3)), Ok(()));
        order.sequence_starts().end();
        assert_eq!(
            order.left_out_at_the_start(),
            Some(LeadingPictures::BeforeTheRecoveryPoint(1))
        );
        assert_eq!(order.dropped_at_a_sequence_start(), Dropped::default());
    }

    #[test]
    fn a_line_of_the_log_gives_the_order_count() {
        assert_eq!(logged_count("Output frame with POC 12."), Some(12));
        assert_eq!(logged_count("Output frame with POC -3."), Some(-3));
        for line in ["Output frame with POC .", "Output frame with POC 12", "no"] {
            assert_eq!(logged_count(line), None, "{line}");
        }
    }

    #[test]
    fn a_count_that_falls_inside_a_sequence_is_out_of_order() {
        let packets: [&[u8]; 3] = [&[PARAMETER_SET, IDR, IDR], &[RADL], &[TRAIL]];
        assert_eq!(order_of(&packets, &[(2, 1), (1, 2), (3, 3)]), Ok(()));
        assert_eq!(
            order_of(&packets, &[(1, 2), (2, 1)]),
            Err(Misplaced::TooLate)
        );
        assert_eq!(
            order_of(&packets, &[(1, 2), (3, 2)]),
            Err(Misplaced::TooLate)
        );
    }

    #[test]
    fn the_counts_start_again_at_an_idr_picture() {
        let packets: [&[u8]; 3] = [&[IDR], &[TRAIL], &[IDR]];
        assert_eq!(order_of(&packets, &[(1, 0), (2, 8), (3, 0)]), Ok(()));
        // A picture of the first sequence after one of the second.
        assert_eq!(
            order_of(&packets, &[(1, 0), (3, 0), (2, 8)]),
            Err(Misplaced::TooLate)
        );
    }

    #[test]
    fn the_counts_start_again_at_another_random_access_picture_only_after_the_end_of_a_sequence() {
        let returned = [(1, 0), (2, 8), (3, 4)];
        for (packets, expected) in [
            (
                [&[IDR][..], &[TRAIL], &[CLEAN_RANDOM_ACCESS]],
                Err(Misplaced::TooLate),
            ),
            (
                [&[IDR], &[TRAIL], &[END_OF_SEQUENCE, CLEAN_RANDOM_ACCESS]],
                Ok(()),
            ),
            // The end belongs to the picture after it alone.
            (
                [
                    &[CLEAN_RANDOM_ACCESS],
                    &[END_OF_SEQUENCE, IDR],
                    &[CLEAN_RANDOM_ACCESS],
                ],
                Err(Misplaced::TooLate),
            ),
        ] {
            assert_eq!(order_of(&packets, &returned), expected, "{packets:?}");
        }
    }

    #[test]
    fn an_end_of_a_sequence_in_a_packet_before_a_random_access_picture_is_overlooked() {
        let first: &[u8] = &[IDR, END_OF_SEQUENCE];
        for (packets, overlooked) in [
            (&[first, &[CLEAN_RANDOM_ACCESS]][..], true),
            (&[first, &[GRADUAL_REFRESH]], true),
            (&[first, &[PARAMETER_SET], &[CLEAN_RANDOM_ACCESS]], true),
            (&[&[IDR], &[END_OF_STREAM], &[CLEAN_RANDOM_ACCESS]], true),
            // An IDR picture starts a sequence in any case.
            (&[first, &[IDR], &[CLEAN_RANDOM_ACCESS]], false),
            (&[&[IDR], &[END_OF_SEQUENCE, CLEAN_RANDOM_ACCESS]], false),
            (&[&[IDR], &[CLEAN_RANDOM_ACCESS]], false),
        ] {
            for stream in streams(packets) {
                let expected = if overlooked {
                    Some(OVERLOOKED_END)
                } else {
                    None
                };
                assert_eq!(stream.err(), expected, "{packets:?}");
            }
        }
    }

    #[test]
    fn units_ffmpeg_passes_over_change_nothing() {
        const RESERVED: [u8; 4] = [4, 5, 6, 11];

        /// A packet with these units, each given by its first two bytes.
        fn packet(units: &[[u8; 2]]) -> Vec<u8> {
            units
                .iter()
                .flat_map(|&[first, second]| [0, 0, 1, first, second, 0x80])
                .collect()
        }
        let unit = |kind: u8| [0, kind << 3 | 1];
        let passed_over = [
            [0x80, IDR << 3 | 1],
            [0, IDR << 3],
            [0, IDR << 3 | 2],
            [0, TRAIL << 3],
        ]
        .into_iter()
        .chain(RESERVED.map(unit));
        for other in passed_over {
            // Before a picture behind an end that FFmpeg overlooks.
            let mut order = PictureOrder::new(&[]);
            assert_eq!(
                order.packet(&packet(&[unit(IDR), unit(END_OF_SEQUENCE)])),
                Ok(())
            );
            assert_eq!(
                order.packet(&packet(&[other, unit(CLEAN_RANDOM_ACCESS)])),
                Err(OVERLOOKED_END),
                "{other:?}"
            );
            // Before a picture that starts a sequence, and before one that starts none.
            for (kind, expected) in [(IDR, Ok(())), (TRAIL, Err(Misplaced::TooLate))] {
                let mut order = PictureOrder::new(&[]);
                assert_eq!(order.packet(&packet(&[unit(IDR)])), Ok(()));
                assert_eq!(order.packet(&packet(&[other, unit(kind)])), Ok(()));
                assert_eq!(order.returned(1, Some(8)), Ok(()));
                assert_eq!(order.returned(2, Some(0)), expected, "{other:?} {kind}");
            }
        }
        // An end that FFmpeg passes over ends nothing.
        let mut order = PictureOrder::new(&[]);
        let end = [0x80, END_OF_SEQUENCE << 3 | 1];
        assert_eq!(order.packet(&packet(&[unit(IDR), end])), Ok(()));
        assert_eq!(order.packet(&packet(&[unit(CLEAN_RANDOM_ACCESS)])), Ok(()));
        assert_eq!(order.returned(1, Some(8)), Ok(()));
        assert_eq!(order.returned(2, Some(0)), Err(Misplaced::TooLate));
    }

    #[test]
    fn a_picture_of_a_higher_temporal_layer_counts() {
        let mut order = PictureOrder::new(&[]);
        assert_eq!(order.packet(&[0, 0, 1, 0, IDR << 3 | 1]), Ok(()));
        assert_eq!(order.packet(&[0, 0, 1, 0, TRAIL << 3 | 2]), Ok(()));
        assert_eq!(order.returned(2, Some(1)), Ok(()));
        assert_eq!(order.returned(1, Some(2)), Ok(()));
    }

    #[test]
    fn a_frame_without_a_logged_count_has_no_known_place() {
        let mut order = PictureOrder::new(&[]);
        assert_eq!(order.packet(&[0, 0, 1, 0, IDR << 3 | 1]), Ok(()));
        assert_eq!(order.returned(1, None), Err(Misplaced::Unread));
        // A frame of a packet without a picture.
        assert_eq!(order.returned(2, Some(1)), Err(Misplaced::Unread));
    }
}
