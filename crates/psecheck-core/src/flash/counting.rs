//! Counting: the runs of transitions each pixel saw, and the flash area they
//! add up to.
//!
//! A run is one or more consecutive transitions of a pixel in the same
//! direction. It counts once, at the frame of its first member. Each pixel
//! keeps its newest runs in a ring with one place more than the rule's
//! transition limit, newest first: a pixel is in the flash area exactly when
//! the oldest place of its ring holds a run that started inside the counting
//! window. The rules are decided in
//! `docs/adr/0044-count-runs-of-transitions-in-a-half-open-second.md` and
//! `docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md`.

use super::clock::{FrameNumber, LAST_FRAME_NUMBER};
use super::detection::Direction;

/// One run: the frame of its first member and its direction, packed into 32
/// bits so that a ring place costs four bytes per pixel. The memory per pixel
/// is measured in
/// `docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run(u32);

impl Run {
    /// An empty ring place. Frame numbers start at 1, so no run packs to 0,
    /// and an empty place is older than every counting window.
    const NONE: Self = Self(0);

    const FALLING_BIT: u32 = 1;

    fn new(frame: FrameNumber, direction: Direction) -> Self {
        debug_assert!((1..=LAST_FRAME_NUMBER).contains(&frame));
        let bit = match direction {
            Direction::Rising => 0,
            Direction::Falling => Self::FALLING_BIT,
        };
        Self(frame << 1 | bit)
    }

    /// The frame of the run's first member, or 0 for an empty place.
    fn frame(self) -> FrameNumber {
        self.0 >> 1
    }

    fn has_direction(self, direction: Direction) -> bool {
        self != Self::NONE
            && (self.0 & Self::FALLING_BIT == Self::FALLING_BIT)
                == (direction == Direction::Falling)
    }
}

/// The smallest rectangle around a set of pixels. `right` and `bottom` are
/// one past the last column and row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// The first column.
    pub left: u32,
    /// The first row.
    pub top: u32,
    /// One past the last column.
    pub right: u32,
    /// One past the last row.
    pub bottom: u32,
}

impl Bounds {
    fn of_pixel(column: u32, row: u32) -> Self {
        Self {
            left: column,
            top: row,
            right: column + 1,
            bottom: row + 1,
        }
    }

    /// The smallest rectangle around both.
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// The flash area at one frame: the pixels whose count exceeds the limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlashArea {
    /// How many pixels are in the flash area.
    pub(crate) pixels: u64,
    /// The smallest rectangle around them, when there are any.
    pub(crate) bounds: Option<Bounds>,
}

impl FlashArea {
    fn include(&mut self, column: u32, row: u32) {
        let pixel = Bounds::of_pixel(column, row);
        self.pixels += 1;
        self.bounds = Some(self.bounds.map_or(pixel, |bounds| bounds.union(pixel)));
    }
}

/// The run rings of every pixel for one transition limit and one merge rule.
#[derive(Clone, Debug)]
pub(crate) struct Counter {
    width: u32,
    /// One plane per ring place: `places[0]` holds each pixel's newest run,
    /// the last plane its oldest, and the places between are in the order of
    /// the runs' frames. Scanning for the flash area reads the last plane
    /// only.
    places: Vec<Vec<Run>>,
    /// The direction of each pixel's last transition.
    last: Vec<Option<Direction>>,
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// The newest frame of any run that ever reached the last place of a
    /// ring. While it is older than the counting window, no pixel is in the
    /// flash area.
    newest_in_last_place: FrameNumber,
}

impl Counter {
    /// Rings for a frame of `pixels` pixels in rows of `width` that can tell
    /// when a pixel has more than `transition_limit` runs.
    pub(crate) fn new(width: u32, pixels: usize, transition_limit: u32) -> Self {
        let places = usize::try_from(transition_limit).expect("a count fits in usize") + 1;
        Self {
            width,
            places: vec![vec![Run::NONE; pixels]; places],
            last: vec![None; pixels],
            merged: false,
            newest_in_last_place: 0,
        }
    }

    /// Whether any run merged into an earlier one as a fast flash.
    pub(crate) fn has_merged(&self) -> bool {
        self.merged
    }

    /// Takes the transitions of frame `now`.
    ///
    /// `merge_from` is the oldest frame within the merge interval of `now`,
    /// when the rule has one: a run that starts while the newest run of the
    /// same direction is that recent adds no run and takes the place of the
    /// earlier one, as the pixel's newest run. So a burst of fast flashes
    /// counts as two transitions for as long as it lasts, see
    /// `docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md`.
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        now: FrameNumber,
        merge_from: Option<FrameNumber>,
    ) {
        for (pixel, transition) in transitions.iter().enumerate() {
            let Some(direction) = *transition else {
                continue;
            };
            if self.last[pixel] == Some(direction) {
                // The same run goes on. It was counted at its first member.
                continue;
            }
            self.last[pixel] = Some(direction);
            let run = Run::new(now, direction);
            let merged_into =
                merge_from.and_then(|from| self.place_to_merge_into(pixel, direction, from));
            // A merge drops the run it refreshes, a new run the oldest.
            let dropped = merged_into.unwrap_or(self.places.len() - 1);
            self.merged |= merged_into.is_some();
            self.make_newest(pixel, run, dropped);
        }
    }

    /// The ring place of the newest run of `direction`, when that run is at
    /// least as new as frame `from`.
    fn place_to_merge_into(
        &self,
        pixel: usize,
        direction: Direction,
        from: FrameNumber,
    ) -> Option<usize> {
        let place = self
            .places
            .iter()
            .position(|plane| plane[pixel].has_direction(direction))?;
        (self.places[place][pixel].frame() >= from).then_some(place)
    }

    /// Makes `run` the pixel's newest run and drops the run at the place
    /// `dropped`: the runs newer than that one each move one place on, so the
    /// ring stays in the order of the runs' frames.
    fn make_newest(&mut self, pixel: usize, run: Run, dropped: usize) {
        let mut moving = run;
        for plane in &mut self.places[..=dropped] {
            moving = core::mem::replace(&mut plane[pixel], moving);
        }
        if dropped == self.places.len() - 1 {
            let oldest = self.places[dropped][pixel].frame();
            self.newest_in_last_place = self.newest_in_last_place.max(oldest);
        }
    }

    /// The oldest place of every pixel's ring. The places of a ring are in
    /// the order of their frames, so when the oldest run is inside the
    /// counting window, all of them are.
    fn oldest_runs(&self) -> &[Run] {
        self.places.last().expect("a ring has at least one place")
    }

    /// For every pixel in row order, whether it has more runs than the
    /// transition limit among the frames from `window_from` on.
    pub(crate) fn over_the_limit(&self, window_from: FrameNumber) -> impl Iterator<Item = bool> {
        self.oldest_runs()
            .iter()
            .map(move |run| run.frame() >= window_from)
    }

    /// The pixels with more runs than the transition limit among the frames
    /// from `window_from` on, the oldest frame inside the counting window.
    pub(crate) fn flash_area(&self, window_from: FrameNumber) -> FlashArea {
        let mut area = FlashArea::default();
        if self.newest_in_last_place < window_from {
            return area;
        }
        let oldest = self.oldest_runs();
        let width = usize::try_from(self.width).expect("a width fits in usize");
        for (row, runs) in (0_u32..).zip(oldest.chunks_exact(width)) {
            for (column, run) in (0_u32..).zip(runs) {
                if run.frame() >= window_from {
                    area.include(column, row);
                }
            }
        }
        area
    }
}
