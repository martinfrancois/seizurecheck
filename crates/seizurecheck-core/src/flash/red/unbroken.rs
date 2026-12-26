//! The turning points of the red share under the reading that a reversal that is no red
//! transition changes nothing. The reading of [`ShareExtrema`] starts the sequence of transitions
//! again there. See
//! `docs/adr/0500-red-transitions-are-counted-a-second-time-without-starting-again.md`.
//!
//! The two readings are the same for a pixel until its sequence starts again. Only from there on
//! does [`Unbroken`] follow the pixel, and it stops once the two can no longer differ.

use core::cmp::Ordering;
use core::ops::Range;

use super::{
    BeyondCache, HotShare8, RedPlanes, RedShares, Sample, ShareExtrema, compare_shares,
    is_far_pair_8,
};
use super::{ColdShare8, PHASE_AFTER_FALLING, PHASE_AFTER_RISING, PHASE_FOLDED_FALL_BIT};
use super::{PHASE_BASE_MASK, Phase};
use crate::conversion::CodeValues;
use crate::flash::clock::FrameNumber;
use crate::flash::detection::Direction;
use crate::photometry::{Photometer, RedTest};
use crate::rule_set::ChromaticityDistance;

/// A pixel whose sequence starts again, as it was just before. The unbroken reading of the pixel
/// goes on from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Restart {
    pub(super) pixel: u32,
    extreme: [u16; 3],
    /// The last frame that showed `extreme`.
    extreme_frame: FrameNumber,
    pub(super) continuous_from: FrameNumber,
    direction: Direction,
}

/// Where a detector notes the pixels whose sequence starts again.
pub(crate) struct Restarts<'a> {
    /// The place of the detector's first pixel among those the notes count from.
    pub(crate) first: usize,
    pub(crate) found: &'a mut Vec<Restart>,
}

impl Restarts<'_> {
    /// Notes the pixel at `place` of the detector, whose last transition went in `direction`.
    #[cold]
    #[inline(never)]
    pub(super) fn note(
        &mut self,
        place: usize,
        direction: Direction,
        extreme: [u16; 3],
        extreme_frame: FrameNumber,
        continuous_from: FrameNumber,
    ) {
        self.found.push(Restart {
            pixel: u32::try_from(self.first + place).expect("a pixel number fits in 32 bits"),
            extreme,
            extreme_frame,
            continuous_from,
            direction,
        });
    }

    /// Notes a pixel in 8-bit states that shows another colour than `prior` at frame `number`.
    #[cold]
    #[inline(never)]
    pub(super) fn note_8(
        &mut self,
        place: usize,
        direction: Direction,
        cold: ColdShare8,
        prior: [u8; 3],
        number: FrameNumber,
    ) {
        let extreme_frame = if prior == cold.extreme {
            number - 1
        } else {
            cold.extreme_frame
        };
        self.note(
            place,
            direction,
            cold.extreme.map(u16::from),
            extreme_frame,
            cold.continuous_from,
        );
    }

    /// Notes a pixel whose state is `before`.
    pub(super) fn note_state(&mut self, place: usize, before: &ShareExtrema) {
        if let Phase::After { direction, .. } = before.phase {
            self.note(
                place,
                direction,
                before.extreme,
                before.extreme_frame,
                before.continuous_from,
            );
        }
    }
}

/// A red transition, the frame it starts at, and the newest break in its sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RedChange {
    pub(crate) direction: Direction,
    pub(crate) origin_frame: FrameNumber,
    pub(crate) continuous_from: FrameNumber,
}

/// What the reading with breaks says about a pixel.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Broken {
    /// The direction of the last transition and the extreme of the share since, once there was a
    /// transition.
    pub(crate) stands: Option<(Direction, [u16; 3])>,
    pub(crate) origin_frame: FrameNumber,
    pub(crate) continuous_from: FrameNumber,
}

impl Broken {
    pub(crate) fn of(state: &ShareExtrema) -> Self {
        Self {
            stands: match state.phase {
                Phase::After { direction, .. } => Some((direction, state.extreme)),
                Phase::Dark | Phase::Before { .. } => None,
            },
            origin_frame: state.origin_frame,
            continuous_from: state.continuous_from,
        }
    }

    pub(crate) fn of_8(hot: HotShare8, origin_frame: FrameNumber, cold: ColdShare8) -> Self {
        let stands = if hot.phase & PHASE_FOLDED_FALL_BIT != 0 {
            // The lowest share since a fall is then in the place of the turning point.
            Some((Direction::Falling, hot.turning))
        } else {
            match hot.phase & PHASE_BASE_MASK {
                phase if phase < PHASE_AFTER_RISING => None,
                phase if phase < PHASE_AFTER_FALLING => Some((Direction::Rising, cold.extreme)),
                _ => Some((Direction::Falling, cold.extreme)),
            }
        };
        Self {
            stands: stands.map(|(direction, extreme)| (direction, extreme.map(u16::from))),
            origin_frame,
            continuous_from: cold.continuous_from,
        }
    }
}

/// A pixel at which the two readings differ at a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    /// Its place in the band.
    pub(crate) pixel: u32,
    /// The transition of the unbroken reading, if it has one.
    pub(crate) unbroken: Option<RedChange>,
}

/// One pixel under the unbroken reading: the highest share since its last rise or the lowest since
/// its last fall.
#[derive(Clone, Copy, Debug)]
struct Track {
    of: Restart,
}

/// What a tracked pixel does at a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// The pixel has no light, where both readings start over.
    Dark,
    Change(RedChange),
    Nothing,
}

impl Track {
    /// Takes a sample that differs from the frame before. `is_far` says whether a colour is far
    /// enough from the sample.
    #[inline]
    fn advance(&mut self, sample: &Sample<'_>, mut is_far: impl FnMut([u16; 3]) -> bool) -> Step {
        let of = &mut self.of;
        let seen = sample.light(sample.now);
        if seen == [0; 3] {
            return Step::Dark;
        }
        if sample.before == of.extreme {
            of.extreme_frame = sample.number - 1;
        }
        let (back, across, reversed) = match of.direction {
            Direction::Rising => (Ordering::Less, !sample.now_red, Direction::Falling),
            Direction::Falling => (Ordering::Greater, sample.now_red, Direction::Rising),
        };
        let mut step = Step::Nothing;
        if compare_shares(seen, sample.light(of.extreme)) == back {
            if !across || !is_far(of.extreme) {
                return step;
            }
            of.direction = reversed;
            step = Step::Change(RedChange {
                direction: reversed,
                origin_frame: of.extreme_frame,
                continuous_from: of.continuous_from,
            });
        }
        of.extreme = sample.now;
        of.extreme_frame = sample.number;
        step
    }

    /// Whether both readings go on alike from this frame, where nothing older than `window_from`
    /// matters. They do from the same extreme on, unless the break of the other one still parts
    /// the next transition from this frame's or an earlier one.
    fn is_done(
        &self,
        broken: &Broken,
        [now_broken, now_unbroken]: [Option<RedChange>; 2],
        window_from: FrameNumber,
    ) -> bool {
        broken.stands == Some((self.of.direction, self.of.extreme))
            && (now_broken.is_some() && now_unbroken.is_some()
                || broken.continuous_from.max(window_from)
                    == self.of.continuous_from.max(window_from))
    }
}

/// The frame a band is taken to.
#[derive(Clone, Copy)]
pub(crate) struct UnbrokenFrame<'a> {
    pub(crate) number: FrameNumber,
    /// A frame no later than the first of the counting window.
    pub(crate) window_from: FrameNumber,
    pub(crate) shares: RedShares<'a>,
    pub(crate) distance: ChromaticityDistance,
}

/// The pixels of a band that the unbroken reading follows, by their place in the band.
#[derive(Debug, Default)]
pub(crate) struct Unbroken {
    tracks: Vec<Track>,
    /// The pixels whose sequence starts again at the frame that is being detected.
    restarts: Vec<Restart>,
    /// Where the two readings differ at frame `differ_at`, in the order of the pixels.
    differences: Vec<Difference>,
    differ_at: FrameNumber,
}

impl Unbroken {
    /// Whether the two readings are the same for the whole band at the detected frame.
    #[inline]
    pub(crate) fn is_idle(&self) -> bool {
        self.tracks.is_empty() && self.restarts.is_empty()
    }

    /// Takes the notes of a detector that starts at the pixel at `first` of the band.
    #[inline]
    pub(crate) fn restarts_from(&mut self, first: usize) -> Restarts<'_> {
        Restarts {
            first,
            found: &mut self.restarts,
        }
    }

    /// Where the two readings differ at frame `number`, in the order of the pixels.
    #[inline]
    pub(crate) fn differences(&self, number: FrameNumber) -> &[Difference] {
        if self.differ_at == number {
            &self.differences
        } else {
            &[]
        }
    }

    /// Takes the pixels in `range` to the frame that the reading with breaks has just taken them
    /// to. The ranges of a frame come in order. `colours` gives a pixel's code values at the frame
    /// before and at this one and whether it is a saturated red now, `broken` the reading with
    /// breaks, and `transition` its transition at this frame. Returns where the two readings differ
    /// in `range`.
    pub(crate) fn advance(
        &mut self,
        frame: UnbrokenFrame<'_>,
        range: Range<usize>,
        colours: impl Fn(usize) -> ([u16; 3], [u16; 3], bool),
        broken: impl Fn(usize) -> Broken,
        transition: impl Fn(usize) -> Option<Direction>,
    ) -> &[Difference] {
        if self.is_idle() {
            return &[];
        }
        if self.differ_at != frame.number {
            self.differ_at = frame.number;
            self.differences.clear();
        }
        let from = frame.window_from;
        let change_of = |pixel: usize, broken: &Broken| {
            transition(pixel).map(|direction| RedChange {
                direction,
                origin_frame: broken.origin_frame,
                continuous_from: broken.continuous_from,
            })
        };
        // What came before the window no longer breaks a sequence.
        let counted = |change: Option<RedChange>| {
            change.map(|of| (of.direction, of.origin_frame, of.continuous_from.max(from)))
        };
        let place = |track: &Track| track.of.pixel as usize;
        let known = self
            .tracks
            .partition_point(|track| place(track) < range.start)
            ..self
                .tracks
                .partition_point(|track| place(track) < range.end);
        // A track goes on through a break, so a further restart changes nothing for it.
        if !self.restarts.is_empty() {
            self.restarts.sort_unstable_by_key(|of| of.pixel);
            let tracks = &self.tracks[known.clone()];
            self.restarts.retain(|restart| {
                tracks
                    .binary_search_by_key(&restart.pixel, |track| track.of.pixel)
                    .is_err()
            });
        }
        let first_difference = self.differences.len();
        let mut kept = known.start;
        for at in known.clone() {
            let mut track = self.tracks[at];
            let pixel = place(&track);
            let stands = broken(pixel);
            let mut changes = [None; 2];
            let (before, now, now_red) = colours(pixel);
            if before != now {
                let sample = Sample {
                    before,
                    now,
                    now_red,
                    number: frame.number,
                    photometer: frame.shares.photometer,
                    test: frame.shares.test,
                    distance: frame.distance,
                };
                let unbroken = match track.advance(&sample, |state| sample.is_far_from(state)) {
                    Step::Dark => continue,
                    Step::Change(change) => Some(change),
                    Step::Nothing => None,
                };
                changes = [change_of(pixel, &stands), unbroken];
                if counted(changes[0]) != counted(changes[1]) {
                    self.differences.push(Difference {
                        pixel: track.of.pixel,
                        unbroken,
                    });
                }
            }
            if !track.is_done(&stands, changes, from) {
                self.tracks[kept] = track;
                kept += 1;
            }
        }
        if self.restarts.is_empty() {
            self.tracks.drain(kept..known.end);
            return &self.differences[first_difference..];
        }
        // The colour a sequence starts again at is a transition under the reading with breaks
        // alone.
        self.differences
            .extend(self.restarts.iter().map(|restart| Difference {
                pixel: restart.pixel,
                unbroken: None,
            }));
        self.differences[first_difference..].sort_unstable_by_key(|difference| difference.pixel);
        let end = kept + self.restarts.len();
        let started = self.restarts.drain(..).map(|of| Track { of });
        self.tracks.splice(kept..known.end, started);
        self.tracks[known.start..end].sort_unstable_by_key(|track| track.of.pixel);
        &self.differences[first_difference..]
    }

    /// [`Self::advance`] for pixels whose colours lie in planes that start at the first of `range`.
    pub(crate) fn advance_planes<C: CodeValues>(
        &mut self,
        frame: UnbrokenFrame<'_>,
        range: Range<usize>,
        before: &[C],
        now: RedPlanes<'_, C>,
        broken: impl Fn(usize) -> Broken,
        transition: impl Fn(usize) -> Option<Direction>,
    ) {
        let first = range.start;
        let colours = |pixel: usize| {
            let place = pixel - first;
            (
                before[place].rgb(),
                now.code_values[place].rgb(),
                now.saturated_red[place],
            )
        };
        self.advance(frame, range, colours, broken, transition);
    }
}

/// One pixel under both readings, from a state on that they share.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BothReadings {
    broken: ShareExtrema,
    /// The unbroken reading, once it can differ.
    unbroken: Option<Track>,
}

/// A sample of 8 bits in the content's own primaries that differs from the one before.
#[derive(Clone, Copy)]
pub(crate) struct Sample8<'a> {
    pub(crate) before: [u8; 3],
    pub(crate) now: [u8; 3],
    pub(crate) now_red: bool,
    pub(crate) number: FrameNumber,
    /// A frame no later than the first of the counting window.
    pub(crate) window_from: FrameNumber,
    pub(crate) photometer: &'a Photometer,
    pub(crate) table: &'a [u32; 256],
    pub(crate) distance: ChromaticityDistance,
}

impl BothReadings {
    pub(crate) fn from(state: ShareExtrema) -> Self {
        Self {
            broken: state,
            unbroken: None,
        }
    }

    /// Takes a sample and gives the transition of the reading with breaks and that of the unbroken
    /// one.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the kept colours are samples of 8 bits"
    )]
    pub(crate) fn advance(
        &mut self,
        of: Sample8<'_>,
        cache: &mut BeyondCache,
    ) -> [Option<RedChange>; 2] {
        let mut again = Vec::new();
        let mut restarts = Restarts {
            first: 0,
            found: &mut again,
        };
        let sample = Sample {
            before: of.before.map(u16::from),
            now: of.now.map(u16::from),
            now_red: of.now_red,
            number: of.number,
            photometer: of.photometer,
            test: RedTest::Own,
            distance: of.distance,
        };
        let mut is_far = |state: [u16; 3]| {
            let state = state.map(|code| code as u8);
            is_far_pair_8(of.photometer, of.table, of.distance, state, of.now, cache)
        };
        let found = self
            .broken
            .advance_with_far(&sample, &mut is_far, |before| {
                restarts.note_state(0, before);
            });
        let stands = Broken::of(&self.broken);
        let broken = found.map(|direction| RedChange {
            direction,
            origin_frame: stands.origin_frame,
            continuous_from: stands.continuous_from,
        });
        let Some(track) = &mut self.unbroken else {
            let Some(&restart) = again.first() else {
                return [broken; 2];
            };
            self.unbroken = Some(Track { of: restart });
            return [broken, None];
        };
        let changes = match track.advance(&sample, is_far) {
            Step::Dark => {
                self.unbroken = None;
                return [None; 2];
            }
            Step::Change(change) => [broken, Some(change)],
            Step::Nothing => [broken, None],
        };
        if track.is_done(&stands, changes, of.window_from) {
            self.unbroken = None;
        }
        changes
    }
}
