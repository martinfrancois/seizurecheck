//! Holds the pictures of a VVC (H.266) stream, as FFmpeg returns them, against the order they are shown
//! in.
//!
//! FFmpeg's VVC decoder logs the picture order count of each picture it returns
//! ([`LOG_FORMAT`]). The counts start again at each coded video sequence, so this module finds where a
//! sequence starts, by the types of the units in each packet (ITU-T H.266 7.4.2.2). The rest
//! is in [`crate::return_order`]. Why:
//! `docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.
//!
//! The decoder has to return each picture in the call that logs its count. FFmpeg's does so with the
//! flag for low delay, which seizurecheck sets
//! (`docs/adr/0200-the-decoder-runs-on-one-thread.md`).

use std::ffi::CStr;

use crate::h264::{split_at_start_codes, split_length, units};
use crate::return_order::{Misplaced, ReturnOrder};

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
    /// How many packets were read.
    packets: u64,
    /// The packet of a unit that ends the sequence, where it came after the last picture.
    ended: Option<u64>,
    order: ReturnOrder,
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
            packets: 0,
            ended: None,
            order: ReturnOrder::default(),
        }
    }

    /// Takes the next packet. An error where FFmpeg overlooks the end of a sequence: its decoder goes by an
    /// end in the packet of the next picture alone (`decode_nal_units` in `libavcodec/vvc/dec.c`).
    pub(crate) fn packet(&mut self, data: &[u8]) -> Result<(), &'static str> {
        self.packets += 1;
        let size = self.length_size;
        if size == 0 {
            units(data, split_at_start_codes).try_for_each(|unit| self.unit(unit))
        } else {
            units(data, |rest| split_length(rest, size)).try_for_each(|unit| self.unit(unit))
        }
    }

    /// The number of the packet taken last.
    pub(crate) fn number(&self) -> u64 {
        self.packets
    }

    /// Takes a unit. One that FFmpeg passes over changes nothing.
    fn unit(&mut self, unit: &[u8]) -> Result<(), &'static str> {
        const IDR_PICTURES: [u8; 2] = [7, 8];
        /// A clean random access picture and a gradual decoding refresh picture.
        const RANDOM_ACCESS_PICTURES: [u8; 2] = [9, 10];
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
        if ENDS.contains(&kind) {
            self.ended = Some(self.packets);
        }
        if !is_slice || self.order.awaits(self.packets) {
            return Ok(());
        }
        let ended = self.ended.take();
        if IDR_PICTURES.contains(&kind) {
            self.order.start_sequence();
        } else if let (Some(end), true) = (ended, RANDOM_ACCESS_PICTURES.contains(&kind)) {
            if end != self.packets {
                return Err(OVERLOOKED_END);
            }
            self.order.start_sequence();
        }
        self.order.picture(self.packets, None);
        Ok(())
    }

    /// Takes a frame FFmpeg returned, with the number of its packet and the picture order count FFmpeg
    /// logged for it. An error where FFmpeg does not return the pictures in the order they are shown in,
    /// or where that is not known.
    pub(crate) fn returned(&mut self, packet: u64, count: Option<i64>) -> Result<(), Misplaced> {
        self.order.returned_at(packet, count)
    }
}

#[cfg(test)]
mod tests {
    use super::{OVERLOOKED_END, PictureOrder, logged_count};
    use crate::return_order::Misplaced;

    const TRAIL: u8 = 0;
    const RADL: u8 = 2;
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
                assert_eq!(order.number(), number);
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
