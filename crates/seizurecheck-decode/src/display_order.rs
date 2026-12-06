//! Whether the pictures of an elementary stream leave a hole in display order near its end.
//!
//! A stream with pictures coded ahead of the ones shown before them, the B pictures of H.264,
//! HEVC and MPEG video, can be cut after such a picture and before the pictures it skipped. The
//! pictures before the cut then leave a hole in the order in which they are shown, which nothing
//! in the stream fills, while every picture decodes. Where the steps of the display order are
//! even everywhere else, such a hole shows that the stream lost its end. Why:
//! `docs/adr/0217-a-cut-at-a-frame-boundary-of-a-stream-that-states-no-length-is-named.md`.

/// The most pictures the decoded picture buffer holds: at most 16 frames in H.264 (`MaxDpbFrames`,
/// A.3.1, FFmpeg's `H264_MAX_DPB_FRAMES`) and 16 pictures in HEVC (`MaxDpbSize`, A.4.2, FFmpeg's
/// `HEVC_MAX_DPB_SIZE`). MPEG video holds back one I or P picture while the B pictures before it
/// are shown (FFmpeg's `mpeg12dec.c` sets `has_b_frames` to 1 at most).
pub(crate) const MOST_PICTURES_BUFFERED: u32 = 16;

/// How many steps of display order before the end a hole of a cut can be in: a picture is shown
/// at most this many pictures after pictures decoded later.
const REORDERED_PICTURES: usize = MOST_PICTURES_BUFFERED as usize;

/// How many even steps of display order a stream needs before its first hole, so that the step
/// of one picture can be told from a hole.
const EVEN_STEPS: usize = 2;

/// The places in display order of the pictures of a stream, sequence by sequence.
#[derive(Debug, Default)]
pub(crate) struct DisplayOrder {
    /// The pictures of each sequence: a coded video sequence of H.264 or HEVC, a group of
    /// pictures of MPEG video.
    sequences: Vec<Sequence>,
    /// Whether a picture's place could not be read, so that the order is not known.
    unknown: bool,
}

/// The pictures of one sequence.
#[derive(Debug, Default)]
struct Sequence {
    /// Where the first picture of the sequence is shown, when the stream says so: a temporal
    /// reference of MPEG video counts from 0 in each group.
    origin: Option<i64>,
    /// The places of the pictures in decoding order, in the stream's own unit, such as a picture
    /// order count.
    places: Vec<i64>,
}

impl DisplayOrder {
    /// Starts a sequence whose places count anew. `origin` is where its first picture is shown,
    /// when the stream says so.
    pub(crate) fn start_sequence(&mut self, origin: Option<i64>) {
        self.sequences.push(Sequence {
            origin,
            places: Vec::new(),
        });
    }

    /// Takes the place of the next picture in decoding order.
    pub(crate) fn take(&mut self, place: i64) {
        match self.sequences.last_mut() {
            Some(sequence) => sequence.places.push(place),
            None => self.sequences.push(Sequence {
                origin: None,
                places: vec![place],
            }),
        }
    }

    /// Forgets where the first picture of the sequence is shown, as when pictures before the
    /// first that is decoded are left out.
    pub(crate) fn forget_origin(&mut self) {
        if let Some(sequence) = self.sequences.last_mut() {
            sequence.origin = None;
        }
    }

    /// Notes a picture whose place seizurecheck cannot read.
    pub(crate) fn take_unknown(&mut self) {
        self.unknown = true;
    }

    /// The places taken so far, sequence by sequence.
    #[cfg(test)]
    pub(crate) fn places(&self) -> Vec<Vec<i64>> {
        self.sequences
            .iter()
            .map(|sequence| sequence.places.clone())
            .collect()
    }

    /// How many pictures are missing from a hole in display order near the end of the stream,
    /// or `None` when there is no such hole or the steps of display order are not even enough
    /// to tell.
    pub(crate) fn missing_at_the_end(&self) -> Option<u64> {
        if self.unknown {
            return None;
        }
        let mut steps: Vec<Vec<i64>> = Vec::with_capacity(self.sequences.len());
        let mut lead = 0;
        for sequence in &self.sequences {
            // An earlier sequence that does not start where it says leaves the origin in doubt.
            if lead != 0 {
                return None;
            }
            let mut sorted = sequence.places.clone();
            sorted.sort_unstable();
            let sequence_steps: Vec<i64> =
                sorted.windows(2).map(|pair| pair[1] - pair[0]).collect();
            // Two pictures at one place, such as the fields of a frame, have no order to follow.
            if sequence_steps.contains(&0) {
                return None;
            }
            // The places a sequence that says where it starts has before its first picture.
            lead = match (sequence.origin, sorted.first()) {
                (Some(origin), Some(&first)) => (first - origin).max(0),
                _ => 0,
            };
            steps.push(sequence_steps);
        }
        let step = steps.iter().flatten().copied().min()?;
        let (last, earlier) = steps.split_last()?;
        let end = last.len().saturating_sub(REORDERED_PICTURES);
        let (before_the_end, at_the_end) = last.split_at(end);
        let mut before = earlier.iter().flatten().chain(before_the_end);
        if !before.all(|&other| other == step)
            || lead % step != 0
            || at_the_end.iter().any(|&other| other % step != 0)
        {
            return None;
        }
        let first_hole = if lead > 0 {
            0
        } else {
            at_the_end.iter().position(|&other| other != step)?
        };
        let even_steps = steps.iter().map(Vec::len).sum::<usize>() - at_the_end.len() + first_hole;
        if even_steps < EVEN_STEPS {
            return None;
        }
        let missing: i64 = lead / step
            + at_the_end
                .iter()
                .map(|&other| other / step - 1)
                .sum::<i64>();
        u64::try_from(missing).ok()
    }
}

/// Follows a counter of `bits` bits that wraps around, as the picture order count of H.264 and
/// HEVC does: the highest bits go up or down by one turn where the low bits jump by more than
/// half a turn (8.2.1.1 of H.264, 8.3.1 of HEVC).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Unwrapped {
    /// The highest bits and the low bits of the counter the next value is held against.
    previous: (i64, i64),
}

impl Unwrapped {
    /// Starts the count again with the highest bits at 0, at the value `low`, which the next
    /// value is held against.
    pub(crate) fn start_at(&mut self, low: u32) -> i64 {
        self.previous = (0, i64::from(low));
        i64::from(low)
    }

    /// The full value of `low`, the low `bits` bits of a counter, held against the value
    /// before. `keep` says whether the next value is held against this one.
    pub(crate) fn value(&mut self, low: u32, bits: u32, keep: bool) -> i64 {
        let turn = 1_i64 << bits;
        let low = i64::from(low);
        let (high, previous) = self.previous;
        let high = if low < previous && previous - low >= turn / 2 {
            high + turn
        } else if low > previous && low - previous > turn / 2 {
            high - turn
        } else {
            high
        };
        if keep {
            self.previous = (high, low);
        }
        high + low
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(sequences: &[&[i64]]) -> DisplayOrder {
        let mut order = DisplayOrder::default();
        for places in sequences {
            order.start_sequence(None);
            for &place in *places {
                order.take(place);
            }
        }
        order
    }

    /// The picture order counts of x264's pictures in decoding order: an I picture, then a P
    /// picture and the two B pictures shown before it, again and again.
    const X264: [i64; 10] = [0, 6, 2, 4, 12, 8, 10, 18, 14, 16];

    #[test]
    fn a_complete_stream_has_no_hole() {
        assert_eq!(order(&[&X264]).missing_at_the_end(), None);
    }

    #[test]
    fn a_stream_cut_before_the_pictures_shown_before_its_last_one_has_a_hole() {
        // Cut after the P picture with count 18: the pictures 14 and 16 are missing.
        assert_eq!(order(&[&X264[..8]]).missing_at_the_end(), Some(2));
        assert_eq!(order(&[&X264[..9]]).missing_at_the_end(), Some(1));
    }

    #[test]
    fn a_hole_counts_only_in_the_last_sequence_and_against_the_steps_before_it() {
        assert_eq!(order(&[&X264, &[0, 6]]).missing_at_the_end(), Some(2));
        assert_eq!(order(&[&X264[..8], &X264]).missing_at_the_end(), None);
    }

    #[test]
    fn a_sequence_that_says_where_it_starts_misses_the_pictures_before_its_first() {
        // Groups of MPEG video: an I picture shown third, then two B pictures shown before it.
        let mut order = DisplayOrder::default();
        for group in [&[2, 0, 1, 5, 3, 4][..], &[2, 0, 1, 5, 3, 4], &[2]] {
            order.start_sequence(Some(0));
            for &place in group {
                order.take(place);
            }
        }
        assert_eq!(order.missing_at_the_end(), Some(2));
        order.take(0);
        order.take(1);
        assert_eq!(order.missing_at_the_end(), None);
    }

    #[test]
    fn groups_that_all_start_after_their_origin_tell_nothing() {
        let mut order = DisplayOrder::default();
        for group in [&[1, 2, 3, 4, 5, 6][..], &[1, 2, 3]] {
            order.start_sequence(Some(0));
            for &place in group {
                order.take(place);
            }
        }
        assert_eq!(order.missing_at_the_end(), None);
    }

    #[test]
    fn uneven_steps_tell_nothing() {
        assert_eq!(
            order(&[&[0, 2, 6, 8, 12, 14, 20]]).missing_at_the_end(),
            None
        );
        assert_eq!(order(&[&[0, 8, 4]]).missing_at_the_end(), None);
        assert_eq!(order(&[&[0, 6]]).missing_at_the_end(), None);
        assert_eq!(order(&[&[0, 2, 4, 7]]).missing_at_the_end(), None);
    }

    #[test]
    fn two_pictures_at_one_place_or_an_unknown_place_tell_nothing() {
        assert_eq!(order(&[&[0, 0, 4, 2]]).missing_at_the_end(), None);
        let mut unknown = order(&[&X264[..8]]);
        unknown.take_unknown();
        assert_eq!(unknown.missing_at_the_end(), None);
    }

    #[test]
    fn a_hole_further_from_the_end_than_any_picture_is_reordered_tells_nothing() {
        let mut places = vec![0, 2, 6];
        places.extend((4..=21).map(|place| place * 2));
        assert_eq!(order(&[&places]).missing_at_the_end(), None);
    }

    #[test]
    fn the_counter_goes_up_a_turn_where_its_low_bits_wrap() {
        let mut count = Unwrapped::default();
        assert_eq!(count.value(6, 4, true), 6);
        assert_eq!(count.value(14, 4, true), 14);
        assert_eq!(count.value(2, 4, true), 18);
        assert_eq!(count.value(15, 4, false), 15);
        assert_eq!(count.value(4, 4, true), 20);
        assert_eq!(count.start_at(12), 12);
        assert_eq!(count.value(2, 4, true), 18);
    }
}
