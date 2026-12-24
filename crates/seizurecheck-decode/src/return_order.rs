//! Holds the pictures of an HEVC or VVC stream, as FFmpeg returns them, against the order they are shown in.
//!
//! A stream states how many pictures can come before one that is shown earlier. FFmpeg returns the waiting
//! picture that is shown first as soon as more wait than that (`ff_hevc_output_frames` in
//! `libavcodec/hevc/refs.c`, `ff_vvc_output_frame` in `libavcodec/vvc/refs.c`), and for HEVC also as soon as it
//! keeps more pictures than the stream states. Where a stream states too few, a picture comes back after one that is shown
//! later, and FFmpeg does not say so. The same happens where FFmpeg overlooks the end of a sequence. Why:
//! `docs/adr/0616-an-hevc-stream-whose-pictures-ffmpeg-returns-out-of-order-gets-no-verdict.md` and
//! `docs/adr/0620-the-pictures-of-a-vvc-stream-are-held-against-the-order-counts-ffmpeg-logs.md`.
//!
//! Each packet gets a number that FFmpeg hands on to the frame it decodes from the packet, see
//! [`crate::sequence_starts`].

use std::collections::BTreeMap;

/// Where a picture is shown: the number of its coded video sequence and its picture order count.
type Place = (u64, i64);

/// The pictures sent to FFmpeg that have not come back, and the one that came back last.
#[derive(Debug, Default)]
pub(crate) struct ReturnOrder {
    /// The number of the coded video sequence read last.
    sequence: u64,
    /// The sequence of the picture of each packet and its picture order count, `None` where seizurecheck
    /// cannot read it. One that FFmpeg discards stays.
    awaited: BTreeMap<u64, (u64, Option<i64>)>,
    last: Option<Place>,
}

/// Why the order of the frames FFmpeg returns is not the one they are shown in, or not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Misplaced {
    /// A frame came back after one that is shown later.
    TooLate,
    /// The order count of a picture is not known, or a frame came back for which no picture was
    /// awaited.
    Unread,
}

impl Misplaced {
    /// The reason for a user. `stream` names the kind of stream, such as "an HEVC stream".
    pub(crate) fn reason(self, stream: &str) -> String {
        match self {
            Self::TooLate => format!(
                "{stream} whose pictures FFmpeg returns in another order than they are shown in"
            ),
            Self::Unread => format!(
                "{stream} with a picture whose place in the order seizurecheck cannot read, so it \
                 cannot tell whether FFmpeg returns the pictures in the order they are shown in"
            ),
        }
    }
}

impl ReturnOrder {
    /// Takes the start of a coded video sequence, which is shown after the whole sequence before it.
    pub(crate) fn start_sequence(&mut self) {
        self.sequence += 1;
    }

    /// Takes the picture of `packet`, which its header says is shown at `count` in its sequence.
    pub(crate) fn picture(&mut self, packet: u64, count: Option<i64>) {
        self.awaited.insert(packet, (self.sequence, count));
    }

    /// Whether the picture of `packet` was taken and has not come back.
    pub(crate) fn awaits(&self, packet: u64) -> bool {
        self.awaited.contains_key(&packet)
    }

    /// Takes the frame FFmpeg returned for `packet`. An error where it is shown before the frame
    /// returned last, or where that is not known.
    pub(crate) fn returned(&mut self, packet: u64) -> Result<(), Misplaced> {
        self.returned_at(packet, None)
    }

    /// As [`Self::returned`], for a picture whose order count is only known now that it came back.
    pub(crate) fn returned_at(&mut self, packet: u64, count: Option<i64>) -> Result<(), Misplaced> {
        let (sequence, read) = self.awaited.remove(&packet).ok_or(Misplaced::Unread)?;
        let place: Place = (sequence, read.or(count).ok_or(Misplaced::Unread)?);
        // No two pictures of a sequence have the same count (ITU-T H.265 and H.266, 8.3.1).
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
