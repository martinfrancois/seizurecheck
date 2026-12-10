//! Admission: which transitions of a frame reach the counting stage.
//!
//! Most rule sets count every transition. WCAG 2.3.1 drops the transitions
//! of a fine, balanced pattern, and the Trace Center 2024 proposal counts a
//! transition only when enough of a window changes in step with it.

use std::collections::VecDeque;

use super::clock::FrameNumber;
use super::detection::Direction;
use super::window::{Cover, Integral};
use crate::bands::Bands;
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
    /// Marks the events supported by a solid block of their own direction.
    /// These pixels survive the fine-pattern exception even if a different
    /// colour trajectory in the surrounding picture supplied opposite events.
    pub(crate) fn coarse_events(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> bool {
        admitted.clear();
        admitted.resize(transitions.len(), None);
        let side = usize::try_from(self.block).unwrap_or(usize::MAX);
        if side > frame.width || side > frame.height {
            return false;
        }
        if side <= 1 {
            admitted.copy_from_slice(transitions);
            return transitions.iter().any(Option::is_some);
        }
        let mut any = false;
        for direction in DIRECTIONS {
            if !transitions.contains(&Some(direction)) {
                continue;
            }
            scratch.set.fill(frame.width, frame.height, bands, |i| {
                transitions[i] == Some(direction)
            });
            if scratch
                .cover
                .mark(&scratch.set, self.block, self.block, bands, |n| {
                    u64::from(n) == u64::from(self.block).pow(2)
                })
            {
                any = true;
                bands.map(admitted, |first, pixels| {
                    for (i, kept) in pixels.iter_mut().enumerate() {
                        let i = first + i;
                        if scratch.cover.covers(i % frame.width, i / frame.width) {
                            *kept = Some(direction);
                        }
                    }
                });
            }
        }
        any
    }

    /// Copies the transitions of one frame to `admitted` without those of a
    /// fine, balanced pattern, and returns whether it dropped any. The
    /// integral images it tests with are counted, and its pixels tested, on
    /// the threads of `bands`.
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
        bands: &Bands,
    ) -> bool {
        admitted.clear();
        admitted.extend_from_slice(transitions);
        let has = |direction| transitions.contains(&Some(direction));
        // A box without a transition in one of the two directions is never
        // in balance, because a balance limit is below 1.
        if !has(Direction::Rising) || !has(Direction::Falling) {
            return false;
        }
        let balanced = self.drop_balanced(transitions, frame, scratch, admitted, bands);
        let mut dropped = false;
        for direction in DIRECTIONS {
            if !balanced[direction.index()] {
                continue;
            }
            dropped |=
                self.restore_in_blocks(direction, transitions, frame, scratch, admitted, bands);
        }
        dropped
    }

    /// The balance test: drops from `admitted` every transition whose box
    /// holds rising and falling transitions in balance, and returns for each
    /// direction whether it dropped one. It leaves the pixels with a rising
    /// transition counted in `scratch.set` and those with a falling one in
    /// `scratch.other_set`, where [`Self::restore_in_blocks`] reads them.
    fn drop_balanced(
        self,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut [Option<Direction>],
        bands: &Bands,
    ) -> [bool; 2] {
        let is = |direction: Direction| move |pixel: usize| transitions[pixel] == Some(direction);
        let (set, other_set) = (&mut scratch.set, &mut scratch.other_set);
        bands.join(
            || set.fill(frame.width, frame.height, bands, is(Direction::Rising)),
            || other_set.fill(frame.width, frame.height, bands, is(Direction::Falling)),
        );

        let side = usize::try_from(self.balance_box).unwrap_or(usize::MAX);
        let before = side / 2;
        let (rising_set, falling_set) = (&scratch.set, &scratch.other_set);
        let width = frame.width;
        let height = frame.height;
        let of_bands = bands.map(admitted, |first, of_band| {
            let mut balanced = [false; 2];
            let first_row = first / width;
            for (row_offset, row_slice) in of_band.chunks_exact_mut(width).enumerate() {
                let row = first_row + row_offset;
                let top = row.saturating_sub(before);
                let bottom = row.saturating_add(side - before).min(height);
                for (column, transition) in row_slice.iter_mut().enumerate() {
                    let Some(direction) = *transition else {
                        continue;
                    };
                    let left = column.saturating_sub(before);
                    let right = column.saturating_add(side - before).min(width);
                    let rising = rising_set.count(left, top, right, bottom);
                    let falling = falling_set.count(left, top, right, bottom);
                    if self.balance.is_balanced(rising, falling) {
                        // Dropped, unless the block test takes it back.
                        *transition = None;
                        balanced[direction.index()] = true;
                    }
                }
            }
            balanced
        });
        let mut balanced = [false; 2];
        for of_band in &of_bands {
            for (any, in_band) in balanced.iter_mut().zip(of_band) {
                *any |= in_band;
            }
        }
        balanced
    }

    /// The block test for one direction: puts back into `admitted` every
    /// transition in `direction` that the balance test dropped and that a
    /// block with a transition in that direction in every pixel holds.
    /// Returns whether a transition in `direction` stays dropped.
    fn restore_in_blocks(
        self,
        direction: Direction,
        transitions: &[Option<Direction>],
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut [Option<Direction>],
        bands: &Bands,
    ) -> bool {
        let set = match direction {
            Direction::Rising => &scratch.set,
            Direction::Falling => &scratch.other_set,
        };
        let block_pixels = u64::from(self.block) * u64::from(self.block);
        // A frame narrower or lower than a block holds no whole block.
        let fits = usize::try_from(self.block)
            .is_ok_and(|block| block <= frame.width && block <= frame.height);
        let any_block = fits
            && scratch
                .cover
                .mark(set, self.block, self.block, bands, |count| {
                    u64::from(count) == block_pixels
                });
        let cover = &scratch.cover;
        let dropped_of_bands = bands.map(admitted, |first, of_band| {
            let mut dropped = false;
            let transitions_of_band = &transitions[first..][..of_band.len()];
            for (offset, (transition, kept)) in transitions_of_band
                .iter()
                .zip(of_band.iter_mut())
                .enumerate()
            {
                if *transition != Some(direction) || kept.is_some() {
                    continue;
                }
                let pixel = first + offset;
                if any_block && cover.covers(pixel % frame.width, pixel / frame.width) {
                    *kept = Some(direction);
                } else {
                    dropped = true;
                }
            }
            dropped
        });
        dropped_of_bands.contains(&true)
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
        has_transitions: bool,
    ) {
        let (plane, has) = if has_transitions {
            let mut plane = self.spare.pop().unwrap_or_default();
            plane.clear();
            plane.extend_from_slice(transitions);
            let has = DIRECTIONS.map(|direction| transitions.contains(&Some(direction)));
            (plane, has)
        } else {
            (Vec::new(), [false; 2])
        };
        self.frames.push_back(GateFrame {
            number,
            synchronised_from,
            payload,
            has,
            transitions: plane,
            decided: false,
        });
    }

    /// Decides the oldest frame that is ready, writes its admitted
    /// transitions to `admitted` (when any are admitted) and returns its
    /// number, payload, and whether any transition was admitted. A frame
    /// is ready when the newest frame is no longer in step with it, and
    /// every frame is ready once the video has ended. The integral images
    /// of the windows are counted on the threads of `bands`.
    pub(crate) fn next_decided(
        &mut self,
        ended: bool,
        frame: FrameSize,
        scratch: &mut Scratch,
        admitted: &mut Vec<Option<Direction>>,
        bands: &Bands,
    ) -> Option<(FrameNumber, T, bool)> {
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

        let mut admitted_cleared = false;
        let mut any_admitted = false;
        if has != [false; 2] {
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
                set.fill(frame.width, frame.height, bands, |pixel| {
                    in_step.iter().any(|plane| plane[pixel] == Some(direction))
                });
                let window_pixels = self.window.pixels();
                let limit = self.limit;
                // Where the whole area in step is too small, no window holds
                // enough of it.
                if !limit.is_exceeded(u64::from(set.total()), window_pixels) {
                    continue;
                }
                let any = scratch.cover.mark(
                    set,
                    self.window.width,
                    self.window.height,
                    bands,
                    |count| limit.is_exceeded(u64::from(count), window_pixels),
                );
                if !any {
                    continue;
                }
                if !admitted_cleared {
                    admitted.clear();
                    admitted.resize(frame.width * frame.height, None);
                    admitted_cleared = true;
                }
                let own = &self.frames[index].transitions;
                let cover = &scratch.cover;
                let width = frame.width;
                let wrote = bands.map(admitted.as_mut_slice(), |first, out_band| {
                    let mut wrote_band = false;
                    let first_row = first / width;
                    let own_band = &own[first..][..out_band.len()];
                    for (row_offset, (own_row, out_row)) in own_band
                        .chunks_exact(width)
                        .zip(out_band.chunks_exact_mut(width))
                        .enumerate()
                    {
                        let row = first_row + row_offset;
                        for (column, (transition, out)) in
                            own_row.iter().zip(out_row.iter_mut()).enumerate()
                        {
                            if *transition == Some(direction) && cover.covers(column, row) {
                                *out = Some(direction);
                                wrote_band = true;
                            }
                        }
                    }
                    wrote_band
                });
                any_admitted |= wrote.contains(&true);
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
            if oldest.transitions.capacity() > 0 {
                self.spare.push(oldest.transitions);
            }
        }
        Some((number, payload, any_admitted))
    }
}
