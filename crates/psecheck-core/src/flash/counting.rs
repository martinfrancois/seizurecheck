//! Counting: the runs of transitions each pixel saw, and the flash area they
//! add up to.
//!
//! A run is one or more consecutive transitions of a pixel in the same
//! direction, each inside the counting window that ends at the next. It
//! counts once, at the frame of its first member. Each pixel keeps its newest
//! runs in a ring with one place more than the highest transition limit a
//! rule asks about, newest first: a pixel has more runs than a limit exactly
//! when the place of its ring that many runs back holds a run that started
//! inside the counting window. The rules are decided in
//! `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`
//! and
//! `docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md`.

use super::clock::{FrameNumber, LAST_FRAME_NUMBER};
use super::detection::Direction;
use crate::bands::Bands;

/// One run, or a pixel's last transition: the frame of the run's first member
/// or of the transition, and its direction, packed into 32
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

    /// The frame of the run's first member, or of the transition for a pixel's
    /// last transition, or 0 for an empty place.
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
    /// Adds the pixel at `column` and `row`.
    pub(crate) fn include(&mut self, column: u32, row: u32) {
        let pixel = Bounds::of_pixel(column, row);
        self.pixels += 1;
        self.bounds = Some(self.bounds.map_or(pixel, |bounds| bounds.union(pixel)));
    }

    /// The flash area of the pixels of both areas, which share no pixel.
    fn join(self, other: Self) -> Self {
        Self {
            pixels: self.pixels + other.pixels,
            bounds: match (self.bounds, other.bounds) {
                (Some(bounds), Some(other)) => Some(bounds.union(other)),
                (bounds, other) => bounds.or(other),
            },
        }
    }
}

/// The frame the flashing of a set of pixels is dated from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Since {
    /// The first frame of the oldest run inside the counting window that
    /// the rings of the pixels hold, or the first frame of the window when
    /// `ring_was_full`.
    pub(crate) frame: FrameNumber,
    /// Whether all the places of some pixel's ring held runs inside the
    /// window, so that the pixel may have had older ones in it.
    pub(crate) ring_was_full: bool,
}

/// The run rings of every pixel for one ring size and one merge rule.
#[derive(Clone, Debug)]
pub(crate) struct Counter {
    width: u32,
    /// The pixels of a frame.
    pixels: usize,
    /// How many places a ring has.
    ring: usize,
    /// One plane per ring place: `places[0]` holds each pixel's newest run,
    /// the last plane its oldest, and the places between are in the order of
    /// the runs' frames. Scanning for the pixels with a number of runs reads
    /// one plane only.
    ///
    /// Empty until the first transition: rings without a run hold nothing a
    /// count can find, and many videos never have a red transition, so the
    /// memory is taken only once a run needs it.
    places: Vec<Vec<Run>>,
    /// Each pixel's last transition, kept as a run of that transition
    /// alone: its frame and its direction in four bytes. Empty with
    /// `places`.
    last: Vec<Run>,
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// The ring places that answer the limits the rings were made for.
    asked: Vec<AskedPlace>,
}

/// A ring place that tells whether a pixel has more runs than one limit.
#[derive(Clone, Copy, Debug)]
struct AskedPlace {
    place: usize,
    /// The newest frame of any run that ever reached the place. While it is
    /// older than the counting window, no pixel has that many runs inside
    /// the window, and no scan is needed to know it.
    newest: FrameNumber,
}

impl Counter {
    /// Rings for a frame of `pixels` pixels in rows of `width` that can tell
    /// when a pixel has more runs than each of `limits`.
    ///
    /// # Panics
    ///
    /// When `limits` is empty.
    pub(crate) fn new(width: u32, pixels: usize, limits: &[u32]) -> Self {
        // A pixel has more runs than a limit when the place that many runs
        // back holds one, so a limit is also the index of its place.
        let mut places: Vec<usize> = limits
            .iter()
            .map(|&limit| usize::try_from(limit).expect("a count fits in usize"))
            .collect();
        places.sort_unstable();
        places.dedup();
        let highest = *places.last().expect("at least one limit");
        Self {
            width,
            pixels,
            ring: highest + 1,
            places: Vec::new(),
            last: Vec::new(),
            merged: false,
            asked: places
                .into_iter()
                .map(|place| AskedPlace { place, newest: 0 })
                .collect(),
        }
    }

    /// Whether any run merged into an earlier one as a fast flash.
    pub(crate) fn has_merged(&self) -> bool {
        self.merged
    }

    /// Takes the transitions of frame `now`.
    ///
    /// `window_from` is the oldest frame inside the counting window that ends
    /// at `now`. A transition continues the run before it only when the
    /// pixel's last transition has its direction and is that recent. After a
    /// longer pause it starts a run, so whether a transition counts depends
    /// on the counting window before it and on nothing older. Without the
    /// test of the frame, a change minutes earlier decides a count, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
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
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        bands: &Bands,
    ) {
        assert_eq!(transitions.len(), self.pixels, "one transition per pixel");
        if self.places.is_empty() {
            if transitions.iter().all(Option::is_none) {
                return;
            }
            self.places = vec![vec![Run::NONE; self.pixels]; self.ring];
            self.last = vec![Run::NONE; self.pixels];
        }
        let mut planes: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        let jobs = bands
            .of_mut(&mut self.last)
            .zip(bands.of(transitions))
            .map(|(last, transitions)| RingBand {
                places: planes
                    .iter_mut()
                    .map(|plane| plane.next().expect("each plane has every band"))
                    .collect(),
                last,
                transitions,
            })
            .collect();
        let asked: Vec<usize> = self.asked.iter().map(|asked| asked.place).collect();
        let recorded = bands.run(jobs, |band| {
            band.record(now, window_from, merge_from, &asked)
        });
        // A merge anywhere and the newest frame anywhere: the order of the
        // bands does not matter, and it is kept all the same.
        for of_band in recorded {
            self.merged |= of_band.merged;
            for (asked, newest) in self.asked.iter_mut().zip(of_band.newest) {
                asked.newest = asked.newest.max(newest);
            }
        }
    }

    /// The first frame of the run at `place` of the ring of `pixel`, where
    /// place 0 holds the newest run, or 0 when the ring has no run there.
    pub(crate) fn run_frame(&self, pixel: usize, place: usize) -> FrameNumber {
        self.places[place][pixel].frame()
    }

    /// The ring place that tells whether a pixel has `runs` runs.
    ///
    /// # Panics
    ///
    /// When `runs` is not one more than a limit the rings were made for.
    fn asked_place(&self, runs: usize) -> AskedPlace {
        *self
            .asked
            .iter()
            .find(|asked| asked.place + 1 == runs)
            .expect("a limit the rings were made for")
    }

    /// Calls `visit` with the index, the column and the row of every pixel
    /// that has at least `runs` runs among the frames from `window_from` on,
    /// the oldest frame inside the counting window, in row order.
    ///
    /// # Panics
    ///
    /// When `runs` is not one more than a limit the rings were made for.
    pub(crate) fn for_each_with_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
        visit: impl FnMut(usize, u32, u32),
    ) {
        let asked = self.asked_place(runs);
        if asked.newest < window_from {
            return;
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        visit_runs_from(&self.places[asked.place], width, 0, window_from, visit);
    }

    /// For every pixel in row order, whether it has at least `runs` runs
    /// among the frames from `window_from` on.
    ///
    /// # Panics
    ///
    /// When `runs` is 0 or more than a ring holds.
    pub(crate) fn has_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
    ) -> impl Iterator<Item = bool> + '_ {
        let place = runs.checked_sub(1).expect("at least one run");
        self.places[place]
            .iter()
            .map(move |run| run.frame() >= window_from)
    }

    /// Which pixels have at least `runs` runs among the frames from
    /// `window_from` on, to read on bands of rows. `None` when none has.
    ///
    /// # Panics
    ///
    /// When `runs` is not one more than a limit the rings were made for.
    pub(crate) fn with_runs(&self, runs: usize, window_from: FrameNumber) -> Option<WithRuns<'_>> {
        let asked = self.asked_place(runs);
        (asked.newest >= window_from).then(|| WithRuns {
            place: &self.places[asked.place],
            window_from,
        })
    }

    /// The pixels with at least `runs` runs among the frames from
    /// `window_from` on: the flash area of a rule that allows one run less.
    ///
    /// # Panics
    ///
    /// When `runs` is not one more than a limit the rings were made for.
    pub(crate) fn flash_area(
        &self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> FlashArea {
        let asked = self.asked_place(runs);
        if asked.newest < window_from {
            return FlashArea::default();
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        assert_eq!(bands.width(), width, "bands of frames as wide as the rings");
        let jobs = bands.of(&self.places[asked.place]).enumerate().collect();
        let areas = bands.run(jobs, |(index, runs_of_band)| {
            let mut area = FlashArea::default();
            let first_row = Bands::first_row(index);
            visit_runs_from(
                runs_of_band,
                width,
                first_row,
                window_from,
                |_, column, row| {
                    area.include(column, row);
                },
            );
            area
        });
        // Pixel counts add up and rectangles join the same way in any order;
        // the bands are combined in theirs.
        areas
            .into_iter()
            .fold(FlashArea::default(), FlashArea::join)
    }

    /// The frame the flashing of the pixels with at least `runs` runs from
    /// `window_from` on is dated from: the first frame of the oldest such
    /// run of any of them. `None` when there is no such pixel.
    ///
    /// A ring keeps no more runs than it has places. A pixel whose places
    /// all hold runs from `window_from` on may have had older ones inside
    /// the window, so its flashing is dated from `window_from` itself, which
    /// is never later than it began.
    pub(crate) fn flashing_since(&self, runs: usize, window_from: FrameNumber) -> Option<Since> {
        let mut since: Option<Since> = None;
        self.for_each_with_runs(runs, window_from, |pixel, _, _| {
            let oldest = self.oldest_run_from(pixel, runs - 1, window_from);
            let since = since.get_or_insert(Since {
                frame: oldest.unwrap_or(window_from),
                ring_was_full: false,
            });
            since.frame = since.frame.min(oldest.unwrap_or(window_from));
            since.ring_was_full |= oldest.is_none();
        });
        since
    }

    /// The first frame of the oldest run from `window_from` on in the ring
    /// of `pixel`, whose run at `place` is such a run. `None` when the ring
    /// is full of them.
    fn oldest_run_from(
        &self,
        pixel: usize,
        place: usize,
        window_from: FrameNumber,
    ) -> Option<FrameNumber> {
        self.places[place..]
            .iter()
            .map(|plane| plane[pixel].frame())
            .position(|frame| frame < window_from)
            .map(|older| self.places[place + older - 1][pixel].frame())
    }
}

/// For each pixel of a frame, or of some of its rows, whether it has at least
/// some number of runs inside a counting window: one ring place of each
/// pixel, and the oldest frame of the window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WithRuns<'a> {
    place: &'a [Run],
    window_from: FrameNumber,
}

impl<'a> WithRuns<'a> {
    /// The same for each band of rows, in the order of the bands.
    pub(crate) fn bands(self, bands: &Bands) -> impl Iterator<Item = Self> {
        self.chunks(bands.of(self.place))
    }

    /// The same for each `pixels` pixels in turn, the last with those left
    /// over.
    pub(crate) fn every(self, pixels: usize) -> impl Iterator<Item = Self> {
        self.chunks(self.place.chunks(pixels))
    }

    fn chunks(self, places: core::slice::Chunks<'a, Run>) -> impl Iterator<Item = Self> {
        let window_from = self.window_from;
        places.map(move |place| Self { place, window_from })
    }

    /// Whether the pixel at `index`, counted in row order, has the runs.
    pub(crate) fn has(self, index: usize) -> bool {
        // The places of a ring are in the order of their frames, so when
        // the run at this place is inside the window, all the newer ones
        // are.
        self.place[index].frame() >= self.window_from
    }
}

/// Calls `visit` with the index in `runs`, the column and the row of every
/// run of `runs` from `window_from` on, in row order. `runs` is one ring
/// place of whole rows of `width` pixels, the first of them row `first_row`.
fn visit_runs_from(
    runs: &[Run],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    mut visit: impl FnMut(usize, u32, u32),
) {
    let mut pixel = 0;
    for (row, runs_of_row) in (first_row..).zip(runs.chunks_exact(width)) {
        let row = u32::try_from(row).expect("a row fits in 32 bits");
        for (column, run) in (0_u32..).zip(runs_of_row) {
            // The places of a ring are in the order of their frames, so when
            // the run at this place is inside the window, all the newer ones
            // are.
            if run.frame() >= window_from {
                visit(pixel, column, row);
            }
            pixel += 1;
        }
    }
}

/// The rings of the pixels of one band, and the transitions of the newest
/// frame there.
struct RingBand<'a> {
    /// One slice per ring place, as in [`Counter`].
    places: Vec<&'a mut [Run]>,
    last: &'a mut [Run],
    transitions: &'a [Option<Direction>],
}

/// What recording a frame in one band found.
struct Recorded {
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// The newest frame of any run that reached each asked place.
    newest: Vec<FrameNumber>,
}

impl RingBand<'_> {
    /// Records the transitions of frame `now` as [`Counter::record`] says,
    /// for the ring places `asked`.
    fn record(
        mut self,
        now: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        asked: &[usize],
    ) -> Recorded {
        let mut recorded = Recorded {
            merged: false,
            newest: vec![0; asked.len()],
        };
        for (pixel, transition) in self.transitions.iter().enumerate() {
            let Some(direction) = *transition else {
                continue;
            };
            let run = Run::new(now, direction);
            let last = core::mem::replace(&mut self.last[pixel], run);
            if last.has_direction(direction) && last.frame() >= window_from {
                // The same run goes on. It was counted at its first member.
                continue;
            }
            let merged_into =
                merge_from.and_then(|from| self.place_to_merge_into(pixel, direction, from));
            // A merge drops the run it refreshes, a new run the oldest.
            let dropped = merged_into.unwrap_or(self.places.len() - 1);
            recorded.merged |= merged_into.is_some();
            self.make_newest(pixel, run, dropped);
            for (newest, &place) in recorded.newest.iter_mut().zip(asked) {
                if place <= dropped {
                    *newest = (*newest).max(self.places[place][pixel].frame());
                }
            }
        }
        recorded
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
    }
}
