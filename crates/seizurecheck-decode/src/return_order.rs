//! Holds the pictures of an HEVC stream, as FFmpeg returns them, against the order they are shown in.
//!
//! A stream states how many pictures can come before one that is shown earlier, and how many the
//! decoder has to keep. FFmpeg returns the waiting picture that is shown first as soon as more wait
//! or are kept than that (`ff_hevc_output_frames` in `libavcodec/hevc/refs.c`). Where a stream states
//! too few, a picture comes back after one that is shown later, and FFmpeg does not say so. The same
//! happens where FFmpeg overlooks the end of a sequence. Why:
//! `docs/adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md`.
//!
//! Each packet gets a number that FFmpeg hands on to the frame it decodes from the packet, see
//! [`crate::sequence_starts`].

use std::collections::BTreeMap;
use std::fmt;

/// Where a picture is shown: the number of its coded video sequence and its picture order count.
type Place = (u64, i64);

/// The pictures sent to FFmpeg that have not come back, and the one that came back last.
#[derive(Debug, Default)]
pub(crate) struct ReturnOrder {
    /// The number of the coded video sequence read last.
    sequence: u64,
    /// The place of the picture of each packet, `None` where seizurecheck cannot read it. One that
    /// FFmpeg discards stays.
    awaited: BTreeMap<u64, Option<Place>>,
    last: Option<Place>,
}

/// Why the order of the frames FFmpeg returns is not the one they are shown in, or not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Misplaced {
    /// A frame came back after one that is shown later.
    TooLate,
    /// The slice header of a picture cannot be read as far as its order count, or a frame came back
    /// for which no picture was awaited.
    Unread,
}

impl fmt::Display for Misplaced {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooLate => {
                "an HEVC stream whose pictures FFmpeg returns in another order than they are shown in"
            }
            Self::Unread => {
                "an HEVC stream with a picture whose place in the order seizurecheck cannot read, so \
                 it cannot tell whether FFmpeg returns the pictures in the order they are shown in"
            }
        })
    }
}

impl ReturnOrder {
    /// Takes the start of a coded video sequence, which is shown after the whole sequence before it.
    pub(crate) fn start_sequence(&mut self) {
        self.sequence += 1;
    }

    /// Takes the picture of `packet`, which its header says is shown at `count` in its sequence.
    pub(crate) fn picture(&mut self, packet: u64, count: Option<i64>) {
        let place = count.map(|count| (self.sequence, count));
        self.awaited.insert(packet, place);
    }

    /// Takes the frame FFmpeg returned for `packet`. An error where it is shown before the frame
    /// returned last, or where that is not known.
    pub(crate) fn returned(&mut self, packet: u64) -> Result<(), Misplaced> {
        let place = self.awaited.remove(&packet).flatten();
        let place = place.ok_or(Misplaced::Unread)?;
        // No two pictures of a sequence have the same count (ITU-T H.265 8.3.1).
        if self.last.is_some_and(|last| place <= last) {
            return Err(Misplaced::TooLate);
        }
        self.last = Some(place);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Misplaced, ReturnOrder};

    /// Takes a sequence with pictures of the order counts `counts` in the packets from `packet` on.
    fn sequence(order: &mut ReturnOrder, packet: u64, counts: &[i64]) {
        order.start_sequence();
        for (packet, &count) in (packet..).zip(counts) {
            order.picture(packet, Some(count));
        }
    }

    #[test]
    fn a_picture_that_comes_back_after_one_shown_later_is_misplaced() {
        let mut order = ReturnOrder::default();
        sequence(&mut order, 1, &[0, 4, 2, 1, 3]);
        for packet in [1, 4, 3, 5, 2] {
            assert_eq!(order.returned(packet), Ok(()));
        }

        let mut order = ReturnOrder::default();
        sequence(&mut order, 1, &[0, 4, 2, 1, 3]);
        for packet in [1, 3] {
            assert_eq!(order.returned(packet), Ok(()));
        }
        assert_eq!(order.returned(4), Err(Misplaced::TooLate));
    }

    #[test]
    fn two_pictures_with_the_same_count_have_no_order() {
        let mut order = ReturnOrder::default();
        sequence(&mut order, 1, &[0, 1, 1]);
        for packet in [1, 2] {
            assert_eq!(order.returned(packet), Ok(()));
        }
        assert_eq!(order.returned(3), Err(Misplaced::TooLate));
    }

    #[test]
    fn the_count_of_a_new_sequence_starts_again() {
        let mut order = ReturnOrder::default();
        sequence(&mut order, 1, &[0, 4, 2]);
        sequence(&mut order, 4, &[0, 1]);
        // FFmpeg discarded the picture with the count 4.
        for packet in [1, 3, 4, 5] {
            assert_eq!(order.returned(packet), Ok(()));
        }
        assert_eq!(order.returned(2), Err(Misplaced::TooLate));
    }

    #[test]
    fn a_picture_without_a_place_ends_the_check_once_it_comes_back() {
        let mut order = ReturnOrder::default();
        sequence(&mut order, 1, &[0]);
        order.picture(2, None);
        assert_eq!(order.returned(1), Ok(()));
        assert_eq!(order.returned(2), Err(Misplaced::Unread));
        // A frame for which no picture was awaited.
        assert_eq!(order.returned(3), Err(Misplaced::Unread));
    }
}
