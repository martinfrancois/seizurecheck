//! Admission: which transitions of a frame reach the counting stage.
//!
//! Most rule sets count every transition. WCAG 2.3.1 drops the transitions
//! of a fine, balanced pattern, and the Trace Center 2024 proposal counts a
//! transition only when enough of a window changes in step with it.

use std::collections::VecDeque;

use super::clock::FrameNumber;
use super::detection::Direction;
use super::window::{Cover, Integral};
use crate::rule_set::{AreaLimit, BalanceLimit};
use crate::viewing_condition::Window;

const DIRECTIONS: [Direction; 2] = [Direction::Rising, Direction::Falling];

/// Buffers in which the stages count pixels in windows. They are as large
/// as a frame, so one set serves every stage in turn.
#[derive(Clone, Debug, Default)]
pub(crate) struct Scratch {
    /// The pixels a stage is counting.
    pub(crate) set: Integral,
    /// A second set, for the test that compares two: the fine pattern test
    /// holds the rising transitions in `set` and the falling ones here.
    pub(crate) other_set: Integral,
    /// The window positions whose count passed a test.
    pub(crate) cover: Cover,
}

/// The size of a frame in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameSize {
    pub(crate) width: usize,
    pub(crate) height: usize,
}

/// The test of WCAG 2.3.1 for a fine, balanced pattern, in pixels of the
/// frame. `docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md`
/// decides it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FinePatternFilter {
    /// The side of the smallest square that is not fine.
    pub(crate) block: u32,
    /// The side of the box in which rising and falling transitions are
    /// compared.
    pub(crate) balance_box: u32,
    pub(crate) balance: BalanceLimit,
}

impl FinePatternFilter {
    /// Copies the transitions of one frame to `admitted` without those of a
    /// fine, balanced pattern, and returns whether it dropped any.
    ///
    /// A transition is dropped when the rising and falling transitions in
    /// the box around its pixel are in balance and no block that holds the
    /// pixel has a transition in the same direction in every pixel.
    pub(crate) fn admit(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
    ) -> bool {
        admitted.clear();
        admitted.extend_from_slice(transitions);
        let has = |direction| transitions.contains(&Some(direction));
        // A box without a transition in one of the two directions is never
        // in balance, because a balance limit is below 1.
        if !has(Direction::Rising) || !has(Direction::Falling) {
            return false;
        }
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

        let side = usize::try_from(self.balance_box).unwrap_or(usize::MAX);
        let before = side / 2;
        let mut balanced = [false; 2];
        for (pixel, transition) in admitted.iter_mut().enumerate() {
            let Some(direction) = *transition else {
                continue;
            };
            let (row, column) = (pixel / frame.width, pixel % frame.width);
            // The box starts half its side before the pixel and is clipped
            // to the frame.
            let left = column.saturating_sub(before);
            let top = row.saturating_sub(before);
            let right = column.saturating_add(side - before).min(frame.width);
            let bottom = row.saturating_add(side - before).min(frame.height);
            let rising = scratch.set.count(left, top, right, bottom);
            let falling = scratch.other_set.count(left, top, right, bottom);
            if self.balance.is_balanced(rising, falling) {
                // Dropped, unless the block test below takes it back.
                *transition = None;
                balanced[direction.index()] = true;
            }
        }

        let mut dropped = false;
        for direction in DIRECTIONS {
            if !balanced[direction.index()] {
                continue;
            }
            let set = match direction {
                Direction::Rising => &scratch.set,
                Direction::Falling => &scratch.other_set,
            };
            let block_pixels = u64::from(self.block) * u64::from(self.block);
            // A frame narrower or lower than a block holds no whole block.
            let fits = usize::try_from(self.block)
                .is_ok_and(|block| block <= frame.width && block <= frame.height);
            let any_block = fits
                && scratch.cover.mark(set, self.block, self.block, |count| {
                    u64::from(count) == block_pixels
                });
            for (pixel, (transition, kept)) in
                transitions.iter().zip(admitted.iter_mut()).enumerate()
            {
                if *transition != Some(direction) || kept.is_some() {
                    continue;
                }
                if any_block
                    && scratch
                        .cover
                        .covers(pixel % frame.width, pixel / frame.width)
                {
                    *kept = Some(direction);
                } else {
                    dropped = true;
                }
            }
        }
        dropped
    }
}

/// PROTOTYPE: the motion gate. `PSECHECK_MOTION=box,rnum,rden,xnum,xden`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MotionGate {
    pub(crate) side: u32,
    pub(crate) balance: (u64, u64),
    pub(crate) dense: (u64, u64),
}

impl MotionGate {
    pub(crate) fn from_env() -> Option<(u32, (u64, u64), (u64, u64))> {
        static PARAMS: std::sync::OnceLock<Option<(u32, (u64, u64), (u64, u64))>> =
            std::sync::OnceLock::new();
        *PARAMS.get_or_init(|| {
            let text = std::env::var("PSECHECK_MOTION").ok()?;
            let v: Vec<u64> = text.split(',').filter_map(|part| part.trim().parse().ok()).collect();
            (v.len() == 5).then(|| (u32::try_from(v[0]).unwrap_or(u32::MAX), (v[1], v[2]), (v[3], v[4])))
        })
    }

    /// PROTOTYPE: `PSECHECK_JOIN=box,num,den,least`.
    pub(crate) fn join_from_env() -> Option<(u32, (u64, u64), u64)> {
        static PARAMS: std::sync::OnceLock<Option<(u32, (u64, u64), u64)>> = std::sync::OnceLock::new();
        *PARAMS.get_or_init(|| {
            let text = std::env::var("PSECHECK_JOIN").ok()?;
            let v: Vec<u64> = text.split(',').filter_map(|part| part.trim().parse().ok()).collect();
            (v.len() == 4).then(|| (u32::try_from(v[0]).unwrap_or(u32::MAX), (v[1], v[2]), v[3]))
        })
    }

    /// PROTOTYPE: `PSECHECK_COARSE=box`.
    pub(crate) fn coarse_from_env() -> Option<u64> {
        static PARAMS: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
        *PARAMS.get_or_init(|| std::env::var("PSECHECK_COARSE").ok()?.trim().parse().ok())
    }

    /// Drops the transitions of balanced motion, then joins the pixels that
    /// moved with a flashing patch. Returns whether any transition is left.
    pub(crate) fn admit(
        self,
        transitions: &[Option<Direction>],
        moved: &[Option<Direction>],
        coarse: &[Option<Direction>],
        join: Option<(u32, (u64, u64), u64)>,
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
    ) -> bool {
        let mut any = self.gate(transitions, frame, scratch, admitted);
        if coarse.len() == admitted.len() && moved.len() == admitted.len() {
            for (pixel, slot) in admitted.iter_mut().enumerate() {
                if slot.is_none() && coarse[pixel].is_some() && coarse[pixel] == moved[pixel] {
                    *slot = coarse[pixel];
                    any = true;
                }
            }
        }
        let Some((side, (num, den), _)) = join else {
            return any;
        };
        if !any || moved.len() != admitted.len() {
            return any;
        }
        let side_w = usize::try_from(side).unwrap_or(usize::MAX).min(frame.width);
        let side_h = usize::try_from(side).unwrap_or(usize::MAX).min(frame.height);
        let box_pixels = (side_w as u64) * (side_h as u64);
        {
            let is = |wanted: Direction| {
                admitted
                    .iter()
                    .map(move |&transition| transition == Some(wanted))
            };
            scratch.set.fill(frame.width, frame.height, is(Direction::Rising));
            scratch.other_set.fill(frame.width, frame.height, is(Direction::Falling));
        }
        // The integrals hold the transitions before any pixel joined, so a
        // joined pixel never makes a patch for the other direction.
        let mut joined: Vec<(usize, Direction)> = Vec::new();
        for direction in DIRECTIONS {
            let (own, other) = match direction {
                Direction::Rising => (&scratch.set, &scratch.other_set),
                Direction::Falling => (&scratch.other_set, &scratch.set),
            };
            let marked = scratch.cover.mark_pair(own, other, side, side, |a, b| {
                let (a, b) = (u64::from(a), u64::from(b));
                a > b && den * (a - b) >= num * box_pixels
            });
            if !marked {
                continue;
            }
            for (pixel, slot) in admitted.iter().enumerate() {
                if slot.is_none()
                    && moved[pixel] == Some(direction)
                    && scratch.cover.covers(pixel % frame.width, pixel / frame.width)
                {
                    joined.push((pixel, direction));
                }
            }
        }
        for (pixel, direction) in joined {
            admitted[pixel] = Some(direction);
        }
        true
    }

    fn gate(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
    ) -> bool {
        admitted.clear();
        admitted.extend_from_slice(transitions);
        let has = |direction| transitions.contains(&Some(direction));
        if !has(Direction::Rising) || !has(Direction::Falling) {
            return true;
        }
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
        let side_w = usize::try_from(self.side).unwrap_or(usize::MAX).min(frame.width);
        let side_h = usize::try_from(self.side).unwrap_or(usize::MAX).min(frame.height);
        let window_pixels = (side_w as u64) * (side_h as u64);
        let (rnum, rden) = self.balance;
        let (xnum, xden) = self.dense;
        let mut any = false;
        for direction in DIRECTIONS {
            let (own, other) = match direction {
                Direction::Rising => (&scratch.set, &scratch.other_set),
                Direction::Falling => (&scratch.other_set, &scratch.set),
            };
            let marked = scratch.cover.mark_pair(own, other, self.side, self.side, |a, b| {
                let (a, b) = (u64::from(a), u64::from(b));
                (a > b && rden * (a - b) > rnum * (a + b))
                    || (xnum > 0 && xden * (a + b) >= xnum * window_pixels)
            });
            for (pixel, kept) in admitted.iter_mut().enumerate() {
                if *kept != Some(direction) {
                    continue;
                }
                if marked && scratch.cover.covers(pixel % frame.width, pixel / frame.width) {
                    any = true;
                } else {
                    *kept = None;
                }
            }
        }
        any
    }
}

/// One frame the synchrony gate holds.
#[derive(Clone, Debug)]
struct GateFrame<T> {
    number: FrameNumber,
    /// The oldest frame within the synchrony interval before this one.
    synchronised_from: FrameNumber,
    /// What the caller wants back with the admitted transitions.
    payload: T,
    transitions: Vec<Option<Direction>>,
    /// Whether a transition in each direction exists in the frame.
    has: [bool; 2],
    decided: bool,
}

/// The synchrony gate of the Trace Center 2024 proposal: a transition counts
/// when the pixels that change in the same direction within the synchrony
/// interval reach the area threshold in some window around its pixel.
/// `docs/adr/0046-trace-2024-admits-transitions-through-a-synchrony-gate.md`
/// decides it.
///
/// Transitions of later frames can be in step with a frame, so a frame is
/// decided once a frame further away than the synchrony interval has
/// arrived, or when the video ends.
#[derive(Clone, Debug)]
pub(crate) struct SynchronyGate<T> {
    window: Window,
    limit: AreaLimit,
    /// The frames from the oldest one a frame still to decide can be in step
    /// with, oldest first.
    frames: VecDeque<GateFrame<T>>,
    /// Planes of frames that left the gate, to be used again.
    spare: Vec<Vec<Option<Direction>>>,
}

impl<T: Copy> SynchronyGate<T> {
    /// A gate that admits a transition when the area in step with it breaks
    /// `limit` in a window of the size `window`.
    pub(crate) fn new(window: Window, limit: AreaLimit) -> Self {
        Self {
            window,
            limit,
            frames: VecDeque::new(),
            spare: Vec::new(),
        }
    }

    /// Takes the transitions of the frame `number`. `synchronised_from` is
    /// the oldest frame within the synchrony interval before it.
    pub(crate) fn push(
        &mut self,
        number: FrameNumber,
        synchronised_from: FrameNumber,
        payload: T,
        transitions: &[Option<Direction>],
    ) {
        let mut plane = self.spare.pop().unwrap_or_default();
        plane.clear();
        plane.extend_from_slice(transitions);
        self.frames.push_back(GateFrame {
            number,
            synchronised_from,
            payload,
            has: DIRECTIONS.map(|direction| transitions.contains(&Some(direction))),
            transitions: plane,
            decided: false,
        });
    }

    /// Decides the oldest frame that is ready, writes its admitted
    /// transitions to `admitted` and returns its number and payload. A frame
    /// is ready when the newest frame is no longer in step with it, and
    /// every frame is ready once the video has ended.
    pub(crate) fn next_decided(
        &mut self,
        ended: bool,
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
    ) -> Option<(FrameNumber, T)> {
        let newest_reaches_back_to = self.frames.back()?.synchronised_from;
        let index = self.frames.iter().position(|frame| !frame.decided)?;
        let (number, synchronised_from, payload, has) = {
            let frame = &self.frames[index];
            (
                frame.number,
                frame.synchronised_from,
                frame.payload,
                frame.has,
            )
        };
        if !ended && number >= newest_reaches_back_to {
            return None;
        }

        admitted.clear();
        admitted.resize(frame.width * frame.height, None);
        for direction in DIRECTIONS {
            if !has[direction.index()] {
                continue;
            }
            // The frames in step with this one: those it reaches back to,
            // and the later ones that reach back to it.
            let in_step: Vec<&[Option<Direction>]> = self
                .frames
                .iter()
                .filter(|other| {
                    other.has[direction.index()]
                        && other.number >= synchronised_from
                        && other.synchronised_from <= number
                })
                .map(|other| other.transitions.as_slice())
                .collect();
            let set = &mut scratch.set;
            set.fill(
                frame.width,
                frame.height,
                (0..frame.width * frame.height)
                    .map(|pixel| in_step.iter().any(|plane| plane[pixel] == Some(direction))),
            );
            let window_pixels = self.window.pixels();
            let limit = self.limit;
            // Where the whole area in step is too small, no window holds
            // enough of it.
            if !limit.is_exceeded(u64::from(set.total()), window_pixels) {
                continue;
            }
            let any = scratch
                .cover
                .mark(set, self.window.width, self.window.height, |count| {
                    limit.is_exceeded(u64::from(count), window_pixels)
                });
            if !any {
                continue;
            }
            let own = &self.frames[index].transitions;
            for (pixel, (transition, admitted)) in own.iter().zip(admitted.iter_mut()).enumerate() {
                if *transition == Some(direction)
                    && scratch
                        .cover
                        .covers(pixel % frame.width, pixel / frame.width)
                {
                    *admitted = Some(direction);
                }
            }
        }

        self.frames[index].decided = true;
        // A frame stays while a frame still to decide, or a frame still to
        // come, can be in step with it.
        let needed_from = self
            .frames
            .iter()
            .find(|frame| !frame.decided)
            .map_or(newest_reaches_back_to, |frame| {
                frame.synchronised_from.min(newest_reaches_back_to)
            });
        while let Some(oldest) = self.frames.pop_front_if(|frame| frame.number < needed_from) {
            self.spare.push(oldest.transitions);
        }
        Some((number, payload))
    }
}
