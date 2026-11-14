//! Motion: which transitions of a frame are balanced motion, and which
//! pixels a flashing patch takes along.
//!
//! An edge that moves across a pixel changes its luminance as a flash
//! does. In the neighbourhood the two differ: under motion about as many
//! pixels get brighter as get darker, under a flash the patch goes one way.
//! `docs/adr/0140-balanced-motion-is-not-counted.md` and
//! `docs/adr/0141-a-flashing-patch-takes-the-pixels-that-moved-with-it.md`
//! decide the two steps here.

use super::admission::{FrameSize, Scratch};
use super::detection::{DIRECTIONS, Direction};
use crate::rule_set::{MotionTest, PatchJoin};

/// How many pixels a box of `side` pixels holds once it is clipped to the
/// frame.
fn box_pixels(side: u32, frame: FrameSize) -> u64 {
    let clipped = |frame_side: usize| {
        let side = usize::try_from(side).map_or(frame_side, |side| side.min(frame_side));
        u64::try_from(side).expect("a frame side fits in 64 bits")
    };
    clipped(frame.width) * clipped(frame.height)
}

/// Fills the two sets of `scratch` with the rising and the falling
/// transitions.
fn fill_directions(transitions: &[Option<Direction>], frame: FrameSize, scratch: &mut Scratch) {
    let is = |direction: Direction| {
        transitions
            .iter()
            .map(move |&transition| transition == Some(direction))
    };
    scratch
        .set
        .fill(frame.width, frame.height, is(Direction::Rising));
    scratch
        .other_set
        .fill(frame.width, frame.height, is(Direction::Falling));
}

/// What the motion test did with the transitions of one frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    /// Whether any transition is left.
    pub(crate) any: bool,
    /// Whether the test dropped a transition.
    pub(crate) dropped: bool,
}

/// The motion test in pixels of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MotionFilter {
    /// The side of the motion box.
    pub(crate) box_side: u32,
    pub(crate) test: MotionTest,
}

impl MotionFilter {
    /// Copies the transitions of one frame to `kept` without those of
    /// balanced motion.
    ///
    /// A transition is kept when some position of the motion box that holds
    /// its pixel keeps its direction.
    pub(crate) fn keep(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        kept: &mut Vec<Option<Direction>>,
    ) -> Kept {
        kept.clear();
        kept.extend_from_slice(transitions);
        let has = |direction| transitions.contains(&Some(direction));
        let (rising, falling) = (has(Direction::Rising), has(Direction::Falling));
        // A box with transitions in one direction only keeps them, because a
        // balance limit is below 1, and every pixel lies in some box.
        if !rising || !falling {
            return Kept {
                any: rising || falling,
                dropped: false,
            };
        }
        fill_directions(transitions, frame, scratch);
        let box_pixels = box_pixels(self.box_side, frame);
        let mut outcome = Kept {
            any: false,
            dropped: false,
        };
        for direction in DIRECTIONS {
            let Scratch {
                set,
                other_set,
                cover,
            } = &mut *scratch;
            let (own, other) = match direction {
                Direction::Rising => (&*set, &*other_set),
                Direction::Falling => (&*other_set, &*set),
            };
            let any_box = cover.mark_two(own, other, self.box_side, |own, other| {
                self.test.keeps(own, other, box_pixels)
            });
            for (pixel, transition) in kept.iter_mut().enumerate() {
                if *transition != Some(direction) {
                    continue;
                }
                if any_box && cover.covers(pixel % frame.width, pixel / frame.width) {
                    outcome.any = true;
                } else {
                    *transition = None;
                    outcome.dropped = true;
                }
            }
        }
        outcome
    }
}

/// The join in pixels of the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PatchFilter {
    /// The side of the motion box, in which the join looks for patches.
    pub(crate) box_side: u32,
    pub(crate) join: PatchJoin,
}

impl PatchFilter {
    /// Gives every pixel without a transition in `kept` the transition of a
    /// flashing patch that holds it, when its luminance moved that way from
    /// `before` to `now`. Returns whether any pixel joined.
    ///
    /// The patches are found from `kept` as it comes in. A pixel moved one
    /// way only, so a pixel that joined one direction is never asked about
    /// the other, and writing in place is safe.
    pub(crate) fn join(
        self,
        now: &[u32],
        before: &[u32],
        frame: FrameSize,
        scratch: &mut Scratch,
        kept: &mut [Option<Direction>],
    ) -> bool {
        fill_directions(kept, frame, scratch);
        let box_pixels = box_pixels(self.box_side, frame);
        let Scratch {
            set,
            other_set,
            cover,
        } = scratch;
        let mut joined = false;
        for direction in DIRECTIONS {
            let (own, other) = match direction {
                Direction::Rising => (&*set, &*other_set),
                Direction::Falling => (&*other_set, &*set),
            };
            // A patch needs transitions of its direction, so a frame without
            // any has none.
            if own.total() == 0
                || !cover.mark_two(own, other, self.box_side, |own, other| {
                    self.join.is_a_patch(own, other, box_pixels)
                })
            {
                continue;
            }
            for (pixel, transition) in kept.iter_mut().enumerate() {
                if transition.is_some() {
                    continue;
                }
                let moved = match direction {
                    Direction::Rising => now[pixel] > before[pixel],
                    Direction::Falling => now[pixel] < before[pixel],
                };
                if moved && cover.covers(pixel % frame.width, pixel / frame.width) {
                    *transition = Some(direction);
                    joined = true;
                }
            }
        }
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rule_set::{BALANCED_MOTION_TEST, FLASHING_PATCH_JOIN};

    const RISING: Option<Direction> = Some(Direction::Rising);
    const FALLING: Option<Direction> = Some(Direction::Falling);

    /// A frame of `width` by `height` pixels whose transitions `of` gives by
    /// column and row.
    fn frame_of(
        width: usize,
        height: usize,
        of: impl Fn(usize, usize) -> Option<Direction>,
    ) -> (FrameSize, Vec<Option<Direction>>) {
        let transitions = (0..width * height)
            .map(|pixel| of(pixel % width, pixel / width))
            .collect();
        (FrameSize { width, height }, transitions)
    }

    fn kept_by(
        box_side: u32,
        frame: FrameSize,
        transitions: &[Option<Direction>],
    ) -> (Kept, Vec<Option<Direction>>) {
        let filter = MotionFilter {
            box_side,
            test: BALANCED_MOTION_TEST,
        };
        let mut kept = Vec::new();
        let outcome = filter.keep(transitions, frame, &mut Scratch::default(), &mut kept);
        (outcome, kept)
    }

    fn count(transitions: &[Option<Direction>], direction: Option<Direction>) -> usize {
        transitions
            .iter()
            .filter(|&&transition| transition == direction)
            .count()
    }

    #[test]
    fn a_frame_that_changes_in_one_direction_keeps_every_transition() {
        let (frame, transitions) = frame_of(40, 30, |column, _| {
            (column < 7).then_some(Direction::Rising)
        });
        let (outcome, kept) = kept_by(16, frame, &transitions);
        assert_eq!(kept, transitions);
        assert_eq!(
            outcome,
            Kept {
                any: true,
                dropped: false
            }
        );
    }

    #[test]
    fn a_frame_without_a_transition_keeps_nothing() {
        let (frame, transitions) = frame_of(8, 8, |_, _| None);
        let (outcome, kept) = kept_by(4, frame, &transitions);
        assert_eq!(kept, transitions);
        assert_eq!(
            outcome,
            Kept {
                any: false,
                dropped: false
            }
        );
    }

    /// One box of 8 by 8 pixels, which is the whole frame, with `up` rising
    /// and `down` falling transitions in its first pixels.
    fn one_box(up: usize, down: usize) -> (Kept, Vec<Option<Direction>>) {
        let (frame, transitions) = frame_of(8, 8, |column, row| {
            let pixel = row * 8 + column;
            if pixel < up {
                RISING
            } else if pixel < up + down {
                FALLING
            } else {
                None
            }
        });
        kept_by(8, frame, &transitions)
    }

    #[test]
    fn a_box_keeps_the_direction_with_more_than_five_thirds_of_the_other() {
        // 4 * (up - down) > up + down, the balance limit of 1/4: 15 against 9
        // is exactly 5/3 and balanced, 16 against 9 is not.
        let (outcome, kept) = one_box(15, 9);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (0, 0));
        assert_eq!(
            outcome,
            Kept {
                any: false,
                dropped: true
            }
        );

        let (outcome, kept) = one_box(16, 9);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (16, 0));
        assert_eq!(
            outcome,
            Kept {
                any: true,
                dropped: true
            }
        );
    }

    #[test]
    fn the_falling_direction_is_kept_by_the_same_rule() {
        let (_, kept) = one_box(9, 16);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (0, 16));
    }

    #[test]
    fn a_box_with_transitions_in_three_quarters_of_its_pixels_keeps_both_directions() {
        // 48 of 64 pixels is the dense share of 3/4, 47 is one below it.
        let (outcome, kept) = one_box(24, 24);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (24, 24));
        assert!(!outcome.dropped);

        let (outcome, kept) = one_box(24, 23);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (0, 0));
        assert!(outcome.dropped);
    }

    #[test]
    fn a_transition_is_kept_when_any_box_that_holds_it_keeps_its_direction() {
        // Columns 0 to 3 rise and columns 4 to 7 fall, in a frame 12 wide.
        // The box at columns 0 to 3 holds rising transitions only and keeps
        // them, although the box at columns 2 to 5 is balanced. The same
        // holds for the falling columns and the box at columns 4 to 7.
        let (frame, transitions) = frame_of(12, 4, |column, _| match column {
            0..4 => RISING,
            4..8 => FALLING,
            _ => None,
        });
        let (outcome, kept) = kept_by(4, frame, &transitions);
        assert_eq!(kept, transitions);
        assert!(!outcome.dropped);
    }

    #[test]
    fn alternating_columns_in_a_sparse_frame_are_balanced_motion() {
        // Every other column pair changes: a quarter of the pixels rise and
        // a quarter fall in every box, as under a pan across stripes.
        let (frame, transitions) = frame_of(32, 16, |column, _| match column % 4 {
            0 => RISING,
            2 => FALLING,
            _ => None,
        });
        let (outcome, kept) = kept_by(8, frame, &transitions);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (0, 0));
        assert_eq!(
            outcome,
            Kept {
                any: false,
                dropped: true
            }
        );
    }

    #[test]
    fn a_pattern_that_reverses_in_place_is_dense_and_stays() {
        let (frame, transitions) = frame_of(32, 16, |column, row| {
            if (column / 2 + row / 2) % 2 == 0 {
                RISING
            } else {
                FALLING
            }
        });
        let (outcome, kept) = kept_by(8, frame, &transitions);
        assert_eq!(kept, transitions);
        assert!(!outcome.dropped);
    }

    #[test]
    fn a_box_larger_than_the_frame_is_the_frame() {
        let (frame, transitions) = frame_of(6, 4, |column, _| match column {
            0..2 => RISING,
            2..4 => FALLING,
            _ => None,
        });
        // 8 rise and 8 fall of 24 pixels: balanced, and under 3/4.
        let (_, kept) = kept_by(128, frame, &transitions);
        assert_eq!((count(&kept, RISING), count(&kept, FALLING)), (0, 0));
    }

    fn joined_by(
        box_side: u32,
        frame: FrameSize,
        kept: &[Option<Direction>],
        now: &[u32],
        before: &[u32],
    ) -> (bool, Vec<Option<Direction>>) {
        let filter = PatchFilter {
            box_side,
            join: FLASHING_PATCH_JOIN,
        };
        let mut joined = kept.to_vec();
        let any = filter.join(now, before, frame, &mut Scratch::default(), &mut joined);
        (any, joined)
    }

    /// One box of 8 by 8 pixels with `up` rising and `down` falling
    /// transitions in its first pixels. Every other pixel got brighter by
    /// one unit.
    fn one_patch(up: usize, down: usize) -> (bool, Vec<Option<Direction>>) {
        let (frame, kept) = frame_of(8, 8, |column, row| {
            let pixel = row * 8 + column;
            if pixel < up {
                RISING
            } else if pixel < up + down {
                FALLING
            } else {
                None
            }
        });
        joined_by(8, frame, &kept, &[11; 64], &[10; 64])
    }

    #[test]
    fn a_box_is_a_patch_from_half_of_its_pixels_net() {
        // 2 * (up - down) >= 64: 32 net is the share, 31 is one below.
        let (any, joined) = one_patch(32, 0);
        assert!(any);
        assert_eq!(count(&joined, RISING), 64);

        let (any, joined) = one_patch(31, 0);
        assert!(!any);
        assert_eq!(count(&joined, RISING), 31);

        let (any, joined) = one_patch(36, 4);
        assert!(any);
        assert_eq!((count(&joined, RISING), count(&joined, FALLING)), (60, 4));

        let (any, joined) = one_patch(36, 5);
        assert!(!any);
        assert_eq!((count(&joined, RISING), count(&joined, FALLING)), (36, 5));
    }

    #[test]
    fn a_pixel_joins_only_in_the_direction_it_moved() {
        let (frame, kept) = frame_of(8, 8, |_, row| (row < 6).then_some(Direction::Rising));
        // Of the 16 pixels without a transition, the first 4 got brighter,
        // the next 4 did not change and the last 8 got darker.
        let mut now = vec![10_u32; 64];
        let before = vec![10_u32; 64];
        now[48..52].fill(11);
        now[56..64].fill(9);
        let (any, joined) = joined_by(8, frame, &kept, &now, &before);
        assert!(any);
        assert_eq!((count(&joined, RISING), count(&joined, FALLING)), (52, 0));
        assert_eq!(&joined[48..52], &[RISING; 4]);
        assert_eq!(&joined[52..64], &[None; 12]);
    }

    #[test]
    fn a_pixel_outside_every_patch_does_not_join() {
        // Columns 0 to 7 rise. Column 8 lies in boxes that hold up to 7 of 8
        // rising columns, which is over the share, and joins. Column 11 lies
        // in a box with 4 rising columns, exactly the share, and joins too.
        // Column 12 lies in boxes with at most 3 and does not.
        let (frame, kept) = frame_of(16, 8, |column, _| (column < 8).then_some(Direction::Rising));
        let (any, joined) = joined_by(8, frame, &kept, &[11; 128], &[10; 128]);
        assert!(any);
        for row in 0..8 {
            assert_eq!(joined[row * 16 + 8], RISING);
            assert_eq!(joined[row * 16 + 11], RISING);
            assert_eq!(joined[row * 16 + 12], None);
        }
    }

    #[test]
    fn still_pixels_around_a_sharp_flash_do_not_join() {
        let (frame, kept) = frame_of(16, 8, |column, _| (column < 8).then_some(Direction::Rising));
        let before = vec![10_u32; 128];
        let now: Vec<u32> = (0..128)
            .map(|pixel| if pixel % 16 < 8 { 90 } else { 10 })
            .collect();
        let (any, joined) = joined_by(8, frame, &kept, &now, &before);
        assert!(!any);
        assert_eq!(joined, kept);
    }

    #[test]
    fn a_frame_without_a_transition_has_no_patch() {
        let (frame, kept) = frame_of(8, 8, |_, _| None);
        let (any, joined) = joined_by(8, frame, &kept, &[11; 64], &[10; 64]);
        assert!(!any);
        assert_eq!(joined, kept);
    }
}
