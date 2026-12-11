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
use super::detection::{Direction, transitions_mask};
use crate::bands::Bands;

/// One run, or a pixel's last transition: the frame of the run's first member
/// or of the transition, its direction, and whether it started after a pause,
/// packed into 32 bits so that a ring place costs four bytes per pixel. The
/// memory per pixel is measured in
/// `docs/adr/0065-run-rings-hold-frame-numbers-in-one-plane-per-ring-place.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Run(u32);

impl Run {
    /// An empty ring place. Frame numbers start at 1, so no run packs to 0,
    /// and an empty place is older than every counting window.
    const NONE: Self = Self(0);

    const FALLING_BIT: u32 = 1;

    /// Set on a run that a transition started only because the pixel's last
    /// direction had expired: its last transition had this run's direction
    /// and lay before the counting window. Under the lenient reading of
    /// `runs-in-a-half-open-second` that transition continues the run
    /// before, so the run is not counted, see
    /// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`.
    const AFTER_A_PAUSE_BIT: u32 = 2;

    /// The bits below the frame number.
    const FLAG_BITS: u32 = 2;

    fn new(frame: FrameNumber, direction: Direction) -> Self {
        Self::packed(frame, direction, false)
    }

    /// A run that started after a pause, as [`Self::AFTER_A_PAUSE_BIT`] says.
    fn after_a_pause(frame: FrameNumber, direction: Direction) -> Self {
        Self::packed(frame, direction, true)
    }

    fn packed(frame: FrameNumber, direction: Direction, after_a_pause: bool) -> Self {
        debug_assert!((1..=LAST_FRAME_NUMBER).contains(&frame));
        let falling = match direction {
            Direction::Rising => 0,
            Direction::Falling => Self::FALLING_BIT,
        };
        let pause = if after_a_pause {
            Self::AFTER_A_PAUSE_BIT
        } else {
            0
        };
        Self(frame << Self::FLAG_BITS | pause | falling)
    }

    /// The frame of the run's first member, or of the transition for a pixel's
    /// last transition, or 0 for an empty place.
    pub(crate) fn frame(self) -> FrameNumber {
        self.0 >> Self::FLAG_BITS
    }

    /// Whether the run started after a pause.
    pub(crate) fn started_after_a_pause(self) -> bool {
        self.0 & Self::AFTER_A_PAUSE_BIT != 0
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

/// The lenient readings of a pixel's runs that change which pixels are over
/// a limit, as `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`
/// decides them. The default is the reading seizurecheck applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RunReadings {
    /// A run that started after a pause is no run: its first transition
    /// continues the run before.
    pub(crate) direction_never_expires: bool,
    /// A pixel whose successive runs in one direction within the counting
    /// window are each far enough apart, as the counter's leading edges say,
    /// is not over the limit.
    pub(crate) leading_edges_apart: bool,
}

impl RunReadings {
    /// How many combinations there are.
    pub(crate) const COUNT: usize = 4;

    /// Every combination, the reading seizurecheck applies first, in the order
    /// of [`Self::index`].
    pub(crate) const ALL: [Self; Self::COUNT] = [
        Self {
            direction_never_expires: false,
            leading_edges_apart: false,
        },
        Self {
            direction_never_expires: true,
            leading_edges_apart: false,
        },
        Self {
            direction_never_expires: false,
            leading_edges_apart: true,
        },
        Self {
            direction_never_expires: true,
            leading_edges_apart: true,
        },
    ];

    /// The lenient reading of the direction alone.
    pub(crate) const WITHOUT_PAUSES: Self = Self::ALL[1];

    /// The place of the combination in [`Self::ALL`].
    pub(crate) const fn index(self) -> usize {
        self.direction_never_expires as usize + 2 * self.leading_edges_apart as usize
    }
}

/// The flash area at one frame: the pixels whose count exceeds the limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlashArea {
    /// How many pixels are in the flash area.
    pub(crate) pixels: u64,
    /// The smallest rectangle around them, when there are any.
    pub(crate) bounds: Option<Bounds>,
    /// How many of them are over the limit under each combination of
    /// [`RunReadings`], in its order. The first is `pixels`.
    pub(crate) under: [u64; RunReadings::COUNT],
}

impl FlashArea {
    /// Adds the pixel at `column` and `row`. Its count under each
    /// combination of readings is [`Self::count_under`]'s.
    pub(crate) fn include(&mut self, column: u32, row: u32) {
        let pixel = Bounds::of_pixel(column, row);
        self.pixels += 1;
        self.bounds = Some(self.bounds.map_or(pixel, |bounds| bounds.union(pixel)));
    }

    /// Adds the qualifying pixels in part of one row, given their bounds and count.
    fn include_row(&mut self, row: usize, left: usize, right: usize, count: usize) {
        let top = u32::try_from(row).expect("a row fits");
        let bounds = Bounds {
            top,
            bottom: top + 1,
            left: u32::try_from(left).expect("a column fits"),
            right: u32::try_from(right).expect("a width fits"),
        };
        self.bounds = Some(
            self.bounds
                .map_or(bounds, |previous| previous.union(bounds)),
        );
        self.pixels += u64::try_from(count).expect("a row fits");
    }

    /// Counts a pixel under each combination of readings that `kept` says
    /// it is over the limit under.
    pub(crate) fn count_under(&mut self, kept: [bool; RunReadings::COUNT]) {
        for (under, kept) in self.under.iter_mut().zip(kept) {
            *under += u64::from(kept);
        }
    }

    /// How many pixels are over the limit under `readings`.
    pub(crate) fn pixels_under(&self, readings: RunReadings) -> u64 {
        self.under[readings.index()]
    }

    /// The flash area of the pixels of both areas, which share no pixel.
    pub(crate) fn join(self, other: Self) -> Self {
        let mut under = self.under;
        for (under, other) in under.iter_mut().zip(other.under) {
            *under += other;
        }
        Self {
            pixels: self.pixels + other.pixels,
            bounds: match (self.bounds, other.bounds) {
                (Some(bounds), Some(other)) => Some(bounds.union(other)),
                (bounds, other) => bounds.or(other),
            },
            under,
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
    /// For each band, the blocks whose pixels have received identical transitions
    /// in every frame. Their rings and leading edges are identical by construction.
    uniform: Vec<Vec<bool>>,
    /// For each band and 64-pixel block, the newest frame recorded at each ring place.
    /// An older maximum proves that every pixel at that place is outside the window.
    block_newest: Vec<Vec<FrameNumber>>,
    /// For each band and ring place, the newest frame recorded anywhere in that band.
    /// An older maximum lets [`Self::area_of`] and coarse window tallies skip the band.
    band_newest: Vec<Vec<FrameNumber>>,
    /// Per-place, per-band cached as-applied flash areas (`[place][band]`), reused
    /// across frames while no new run enters that place and no active pixel expires.
    band_area_caches: Vec<Vec<BandAreaCache>>,
    /// Per-place active pixel histogram by run start frame, answering exact
    /// as-applied active pixel counts for any ring place in O(1).
    hist_valid: bool,
    hist_window_from: FrameNumber,
    hist_cap: usize,
    /// Flat `[place * hist_cap + (frame % hist_cap)]` count of pixels whose run
    /// at `place` started at `frame` (`frame >= hist_window_from`).
    hist_counts: Vec<u64>,
    /// Exact total number of pixels with `places[place][p].frame() >= hist_window_from`.
    hist_total: Vec<u64>,
    /// Each pixel's last transition, kept as a run of that transition
    /// alone: its frame and its direction in four bytes. Empty with
    /// `places`.
    last: Vec<Run>,
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// The ring places that answer the limits the rings were made for.
    asked: Vec<AskedPlace>,
    /// The newest frame of any run that started after a pause. While it is
    /// older than the counting window, no pixel's count changes under the
    /// lenient reading of the direction, and no pixel needs a look.
    newest_after_a_pause: FrameNumber,
    /// The leading edges of each pixel, for a rule set whose lenient reading
    /// accepts leading edges far enough apart.
    edges: Option<LeadingEdges>,
}

/// The newest two successive runs of a pixel in each direction that are
/// closer than a number of frames, for the lenient reading of
/// `nine-frames-are-360-ms`, see
/// `docs/adr/0165-a-failure-says-which-interpretations-it-rests-on.md`. A
/// flash's leading edge can be its rise or its fall, so the lenient reading
/// accepts a pixel whose runs in either direction are far enough apart.
#[derive(Clone, Debug)]
struct LeadingEdges {
    /// Two runs fewer frames apart than this are close.
    frames: u32,
    /// Per pixel and direction, in the order of [`Direction::index`], the
    /// older run of the newest close pair, or [`Run::NONE`]. Runs alternate
    /// within a counting window, so a pair found later has the newer older
    /// run: when this run is older than the window, no close pair in its
    /// direction lies within it. Empty with `places`.
    close: Vec<[Run; 2]>,
}

/// Cached per-band as-applied flash area for one ring place.
#[derive(Clone, Copy, Debug, Default)]
struct BandAreaCache {
    area: FlashArea,
    /// Smallest `run.frame()` among active pixels counted in `area`, or `u32::MAX` if empty.
    min_active_frame: FrameNumber,
    /// Set when [`Counter::record`] writes a run into the cached ring place in this band.
    dirty: bool,
    /// The `window_from` for which `area` and `min_active_frame` were computed.
    valid_for_window: FrameNumber,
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
    /// when a pixel has more runs than each of `limits`, and, when
    /// `leading_edges` names a number of frames, which pixels have two
    /// successive runs in one direction fewer frames apart.
    ///
    /// # Panics
    ///
    /// When `limits` is empty.
    pub(crate) fn new(
        width: u32,
        pixels: usize,
        limits: &[u32],
        leading_edges: Option<u32>,
    ) -> Self {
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
            uniform: Vec::new(),
            block_newest: Vec::new(),
            band_newest: Vec::new(),
            band_area_caches: Vec::new(),
            hist_valid: true,
            hist_window_from: 1,
            hist_cap: 64,
            hist_counts: vec![0; (highest + 1) * 64],
            hist_total: vec![0; highest + 1],
            last: Vec::new(),
            merged: false,
            // Whole-video charts query below-limit counts too. Keep an
            // empty-query shortcut for every retained place, without
            // increasing the per-pixel ring capacity.
            asked: (0..=highest)
                .map(|place| AskedPlace { place, newest: 0 })
                .collect(),
            newest_after_a_pause: 0,
            edges: leading_edges.map(|frames| LeadingEdges {
                frames,
                close: Vec::new(),
            }),
        }
    }

    /// The same rings, without the leading edges.
    pub(crate) fn without_leading_edges(mut self) -> Self {
        self.edges = None;
        self
    }

    /// Whether any run merged into an earlier one as a fast flash.
    pub(crate) fn has_merged(&self) -> bool {
        self.merged
    }

    /// Advances the per-place frame histogram to `window_from`, retiring expired
    /// frames from `hist_total` in `O(expired_frames * ring)`.
    fn advance_hist_window(&mut self, window_from: FrameNumber) {
        if !self.hist_valid || window_from <= self.hist_window_from {
            return;
        }
        let mask = self.hist_cap - 1;
        let step = window_from - self.hist_window_from;
        if usize::try_from(step).unwrap_or(usize::MAX) >= self.hist_cap {
            self.hist_counts.fill(0);
            self.hist_total.fill(0);
        } else {
            for f in self.hist_window_from..window_from {
                let slot = (f as usize) & mask;
                for place in 0..self.ring {
                    let idx = place * self.hist_cap + slot;
                    let expired = core::mem::take(&mut self.hist_counts[idx]);
                    self.hist_total[place] -= expired;
                }
            }
        }
        self.hist_window_from = window_from;
    }

    /// Grows `hist_cap` (a power of two) to cover at least `needed` frame slots.
    fn ensure_hist_cap(&mut self, needed: usize, now: FrameNumber) {
        if !self.hist_valid || needed <= self.hist_cap {
            return;
        }
        let old_cap = self.hist_cap;
        let mut new_cap = old_cap;
        while new_cap < needed {
            new_cap *= 2;
        }
        let old_mask = old_cap - 1;
        let new_mask = new_cap - 1;
        let mut new_counts = vec![0_u64; self.ring * new_cap];
        // The old slots hold `old_cap` frames from `hist_window_from` on; a later frame shares a
        // slot with one of them and has no count of its own yet.
        let held_until = now.min(
            self.hist_window_from + u32::try_from(old_cap).expect("a histogram cap fits in u32")
                - 1,
        );
        for f in self.hist_window_from..=held_until {
            let old_slot = (f as usize) & old_mask;
            let new_slot = (f as usize) & new_mask;
            for place in 0..self.ring {
                new_counts[place * new_cap + new_slot] =
                    self.hist_counts[place * old_cap + old_slot];
            }
        }
        self.hist_cap = new_cap;
        self.hist_counts = new_counts;
    }

    /// Exact number of pixels with at least `runs` runs inside `window_from..`,
    /// in O(1) when the monotonic frame histogram is valid.
    pub(crate) fn active_pixels(&mut self, runs: usize, window_from: FrameNumber) -> Option<u64> {
        let asked = self.asked_place(runs);
        if self.places.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return Some(0);
        }
        if !self.hist_valid || window_from < self.hist_window_from {
            return None;
        }
        self.advance_hist_window(window_from);
        Some(self.hist_total[asked.place])
    }

    /// Whether this counter has allocated its per-pixel ring buffers.
    pub(crate) fn is_initialized(&self) -> bool {
        !self.places.is_empty()
    }

    /// Prepares per-band ring handles for fused recording inside a caller's band loop.
    /// Returns `None` while the counter is still uninitialized (no transitions seen yet).
    pub(crate) fn prepare_fused_record(
        &mut self,
        now: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        bands: &Bands,
    ) -> Option<(BandRecordPlan, Vec<BandRing<'_>>)> {
        if self.places.is_empty() {
            return None;
        }
        assert!(
            self.edges.is_none() || merge_from.is_none(),
            "leading edges are kept only where no run merges"
        );
        let edge_frames = self.edges.as_ref().map(|edges| edges.frames);
        let keep_floor = match edge_frames {
            Some(frames) => window_from.min(now.saturating_sub(frames).saturating_add(1)),
            None => window_from,
        };
        let track_hist =
            if self.hist_valid && now >= window_from && window_from >= self.hist_window_from {
                let span = (now - window_from) as usize + 1;
                if span <= 4096 {
                    self.advance_hist_window(window_from);
                    self.ensure_hist_cap(span, now);
                    true
                } else {
                    self.hist_valid = false;
                    false
                }
            } else {
                self.hist_valid = false;
                false
            };
        let hist_span = if track_hist {
            (now - window_from) as usize + 1
        } else {
            0
        };
        let mut plane_bands: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        let mut close = self
            .edges
            .as_mut()
            .map(|edges| bands.of_mut(&mut edges.close));
        let rings = bands
            .of_mut(&mut self.last)
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .map(|((last, uniform), block_newest)| {
                let places = RingPlaces::from_iter(
                    plane_bands
                        .iter_mut()
                        .map(|plane| plane.next().expect("each plane has every band")),
                );
                let close = close
                    .as_mut()
                    .map(|close| close.next().expect("the edges have every band"));
                BandRing {
                    block_newest,
                    uniform,
                    places,
                    last,
                    close,
                }
            })
            .collect();
        Some((
            BandRecordPlan {
                now,
                window_from,
                keep_floor,
                merge_from,
                edge_frames,
                hist_span,
                track_hist,
            },
            rings,
        ))
    }

    /// Folds per-band results returned by [`BandRing::record`] into this counter's summaries.
    pub(crate) fn finish_fused_record(
        &mut self,
        plan: BandRecordPlan,
        recorded: impl IntoIterator<Item = (usize, Recorded)>,
    ) {
        let hist_mask = self.hist_cap - 1;
        for (band_idx, of_band) in recorded {
            let band_newest = &mut self.band_newest[band_idx];
            self.merged |= of_band.merged;
            if of_band.after_a_pause {
                self.newest_after_a_pause = plan.now;
            }
            if plan.track_hist && !of_band.hist_delta.is_empty() {
                for place in 0..self.ring {
                    let row = &of_band.hist_delta[place * plan.hist_span..][..plan.hist_span];
                    let base = place * self.hist_cap;
                    let mut total_delta = 0_i64;
                    for (offset, &d) in row.iter().enumerate() {
                        if d != 0 {
                            let f = plan.window_from + u32::try_from(offset).expect("span <= 4096");
                            let slot = base + ((f as usize) & hist_mask);
                            self.hist_counts[slot] = self.hist_counts[slot]
                                .checked_add_signed(i64::from(d))
                                .expect("histogram count stays non-negative");
                            total_delta += i64::from(d);
                        }
                    }
                    self.hist_total[place] = self.hist_total[place]
                        .checked_add_signed(total_delta)
                        .expect("histogram total stays non-negative");
                }
            }
            let newest_slice = of_band.newest.as_slice();
            for (place, &newest) in newest_slice.iter().enumerate() {
                if newest == 0 {
                    break;
                }
                if let Some(place_cache) = self.band_area_caches.get_mut(place)
                    && let Some(entry) = place_cache.get_mut(band_idx)
                {
                    entry.dirty = true;
                }
            }
            for ((asked, band_max), &newest) in self
                .asked
                .iter_mut()
                .zip(band_newest.iter_mut())
                .zip(newest_slice)
            {
                *band_max = (*band_max).max(newest);
                asked.newest = asked.newest.max(newest);
            }
        }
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
    /// Such a run is marked, so that the lenient reading of ADR 0165 can
    /// leave it out.
    ///
    /// `merge_from` is the oldest frame within the merge interval of `now`,
    /// when the rule has one: a run that starts while the newest run of the
    /// same direction is that recent adds no run and takes the place of the
    /// earlier one, as the pixel's newest run. So a burst of fast flashes
    /// counts as two transitions for as long as it lasts, see
    /// `docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md`.
    ///
    /// # Panics
    ///
    /// When the rings keep leading edges and the rule merges fast flashes:
    /// a merge would reorder the runs the edges are read from.
    #[expect(
        clippy::too_many_lines,
        reason = "splits the rings into band jobs, records the bands in parallel and folds their merges and histograms back in order; the steps share the borrowed band views"
    )]
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        band_any: Option<&[bool]>,
        now: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        bands: &Bands,
    ) {
        assert_eq!(transitions.len(), self.pixels, "one transition per pixel");
        assert!(
            self.edges.is_none() || merge_from.is_none(),
            "leading edges are kept only where no run merges"
        );
        if self.places.is_empty() {
            if transitions.iter().all(Option::is_none) {
                return;
            }
            self.places = vec![vec![Run::NONE; self.pixels]; self.ring];
            self.last = vec![Run::NONE; self.pixels];
            self.uniform = bands
                .of(transitions)
                .map(|band| vec![true; band.len().div_ceil(RING_BLOCK)])
                .collect();
            self.block_newest = self
                .uniform
                .iter()
                .map(|uniform| vec![0; uniform.len() * self.ring])
                .collect();
            self.band_newest = vec![vec![0; self.ring]; self.uniform.len()];
            if let Some(edges) = &mut self.edges {
                edges.close = vec![[Run::NONE; 2]; self.pixels];
            }
        }
        let edge_frames = self.edges.as_ref().map(|edges| edges.frames);
        let keep_floor = match edge_frames {
            Some(frames) => window_from.min(now.saturating_sub(frames).saturating_add(1)),
            None => window_from,
        };
        let track_hist =
            if self.hist_valid && now >= window_from && window_from >= self.hist_window_from {
                let span = (now - window_from) as usize + 1;
                if span <= 4096 {
                    self.advance_hist_window(window_from);
                    self.ensure_hist_cap(span, now);
                    true
                } else {
                    self.hist_valid = false;
                    false
                }
            } else {
                self.hist_valid = false;
                false
            };
        let hist_span = if track_hist {
            (now - window_from) as usize + 1
        } else {
            0
        };
        let mut plane_bands: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        let mut close = self
            .edges
            .as_mut()
            .map(|edges| bands.of_mut(&mut edges.close));
        let jobs: Vec<_> = bands
            .of_mut(&mut self.last)
            .zip(bands.of(transitions))
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .enumerate()
            .filter_map(
                |(band_idx, (((last, transitions), uniform), block_newest))| {
                    let places = RingPlaces::from_iter(
                        plane_bands
                            .iter_mut()
                            .map(|plane| plane.next().expect("each plane has every band")),
                    );
                    let close = close
                        .as_mut()
                        .map(|close| close.next().expect("the edges have every band"));
                    if band_any.is_some_and(|flags| !flags[band_idx]) {
                        return None;
                    }
                    Some((
                        band_idx,
                        RingBand {
                            block_newest,
                            uniform,
                            places,
                            last,
                            close,
                            transitions,
                        },
                    ))
                },
            )
            .collect();
        let recorded = bands.run(jobs, |(band_idx, band)| {
            (
                band_idx,
                band.record(
                    now,
                    window_from,
                    keep_floor,
                    merge_from,
                    edge_frames,
                    hist_span,
                ),
            )
        });
        // A merge anywhere and the newest frame anywhere: the order of the
        // bands does not matter, and it is kept all the same.
        let hist_mask = self.hist_cap - 1;
        for (band_idx, of_band) in recorded {
            let band_newest = &mut self.band_newest[band_idx];
            self.merged |= of_band.merged;
            if of_band.after_a_pause {
                self.newest_after_a_pause = now;
            }
            if track_hist && !of_band.hist_delta.is_empty() {
                for place in 0..self.ring {
                    let row = &of_band.hist_delta[place * hist_span..][..hist_span];
                    let base = place * self.hist_cap;
                    let mut total_delta = 0_i64;
                    for (offset, &d) in row.iter().enumerate() {
                        if d != 0 {
                            let f = window_from + u32::try_from(offset).expect("span <= 4096");
                            let slot = base + ((f as usize) & hist_mask);
                            self.hist_counts[slot] = self.hist_counts[slot]
                                .checked_add_signed(i64::from(d))
                                .expect("histogram count stays non-negative");
                            total_delta += i64::from(d);
                        }
                    }
                    self.hist_total[place] = self.hist_total[place]
                        .checked_add_signed(total_delta)
                        .expect("histogram total stays non-negative");
                }
            }
            let newest_slice = of_band.newest.as_slice();
            for (place, &newest) in newest_slice.iter().enumerate() {
                if newest == 0 {
                    break;
                }
                if let Some(place_cache) = self.band_area_caches.get_mut(place)
                    && let Some(entry) = place_cache.get_mut(band_idx)
                {
                    entry.dirty = true;
                }
            }
            for ((asked, band_max), &newest) in self
                .asked
                .iter_mut()
                .zip(band_newest.iter_mut())
                .zip(newest_slice)
            {
                *band_max = (*band_max).max(newest);
                asked.newest = asked.newest.max(newest);
            }
        }
    }

    /// Resolves `pixel` to its uniform block representative when its 64-pixel
    /// block has never diverged (so [`RingBand::fill_uniform_block`] runs lazily
    /// only on block splits).
    #[inline]
    fn representative(&self, pixel: usize) -> usize {
        if self.uniform.is_empty() {
            return pixel;
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let band = pixel / band_pixels;
        let in_band = pixel - band * band_pixels;
        let block = in_band / RING_BLOCK;
        if self.uniform[band][block] {
            band * band_pixels + block * RING_BLOCK
        } else {
            pixel
        }
    }

    /// The first frame of the run at `place` of the ring of `pixel`, where
    /// place 0 holds the newest run, or 0 when the ring has no run there.
    pub(crate) fn run_frame(&self, pixel: usize, place: usize) -> FrameNumber {
        self.places[place][self.representative(pixel)].frame()
    }

    /// Whether the run at `place` of the ring of `pixel` counts under
    /// `readings`: it is no run that started after a pause, when the
    /// direction never expires.
    pub(crate) fn run_counts_under(
        &self,
        pixel: usize,
        place: usize,
        readings: RunReadings,
    ) -> bool {
        !(readings.direction_never_expires && self.started_after_a_pause(pixel, place))
    }

    /// Whether the run at `place` of the ring of `pixel` started after a
    /// pause.
    pub(crate) fn started_after_a_pause(&self, pixel: usize, place: usize) -> bool {
        self.places[place][self.representative(pixel)].started_after_a_pause()
    }

    /// Whether a run that started after a pause can be inside the counting
    /// window that starts at `window_from`.
    pub(crate) fn pauses_matter(&self, window_from: FrameNumber) -> bool {
        self.newest_after_a_pause >= window_from
    }

    /// The ring place that tells whether a pixel has `runs` runs.
    ///
    /// # Panics
    ///
    /// When `runs` is zero or exceeds the retained ring capacity.
    fn asked_place(&self, runs: usize) -> AskedPlace {
        self.asked[runs.checked_sub(1).expect("at least one run")]
    }

    /// Whether the lenient readings of ADR 0165 can tell any pixel apart
    /// from the reading seizurecheck applies at a frame whose counting window
    /// starts at `window_from`: some run that started after a pause is inside
    /// the window, or the rings keep leading edges.
    fn readings_matter(&self, window_from: FrameNumber) -> bool {
        self.pauses_matter(window_from) || self.edges.is_some()
    }

    /// Calls `visit` with the index, the column and the row of every pixel
    /// that has at least `runs` runs among the frames from `window_from` on,
    /// the oldest frame inside the counting window, in row order.
    ///
    /// # Panics
    ///
    /// When `runs` is zero or exceeds the retained ring capacity.
    pub(crate) fn for_each_with_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
        mut visit: impl FnMut(usize, u32, u32),
    ) {
        let asked = self.asked_place(runs);
        if self.places.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return;
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        for (band_idx, band_slice) in self.places[asked.place].chunks(band_pixels).enumerate() {
            self.visit_band_with_runs(asked.place, band_idx, band_slice, window_from, &mut visit);
        }
    }

    /// [`Self::for_each_with_runs`] on the threads of `bands`: each band
    /// visits its own pixels in row order into a state that `init` makes,
    /// and the states come back in the order of the bands that have a
    /// pixel with the runs.
    ///
    /// # Panics
    ///
    /// When `runs` is zero or exceeds the retained ring capacity.
    pub(crate) fn fold_bands_with_runs<R: Send>(
        &self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
        init: impl Fn() -> R + Sync,
        visit: impl Fn(&mut R, usize, u32, u32) + Sync,
    ) -> Vec<R> {
        let asked = self.asked_place(runs);
        if self.places.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return Vec::new();
        }
        let jobs: Vec<_> = bands
            .of(&self.places[asked.place])
            .enumerate()
            .filter(|&(band_idx, _)| self.band_newest[band_idx][asked.place] >= window_from)
            .collect();
        bands.run(jobs, |(band_idx, band_slice)| {
            let mut state = init();
            self.visit_band_with_runs(
                asked.place,
                band_idx,
                band_slice,
                window_from,
                &mut |pixel, column, row| visit(&mut state, pixel, column, row),
            );
            state
        })
    }

    /// Calls `visit` for every pixel of the band at `band_idx`, whose runs
    /// at `place` are `band_slice`, that has a run there from `window_from`
    /// on, in row order.
    fn visit_band_with_runs(
        &self,
        place: usize,
        band_idx: usize,
        band_slice: &[Run],
        window_from: FrameNumber,
        visit: &mut impl FnMut(usize, u32, u32),
    ) {
        if self.band_newest[band_idx][place] < window_from {
            return;
        }
        let min_packed = window_from << Run::FLAG_BITS;
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let uniform_band = &self.uniform[band_idx];
        let num_blocks = uniform_band.len();
        let place_newest = &self.block_newest[band_idx][place * num_blocks..][..num_blocks];
        let band_base = band_idx * band_pixels;
        let first_row = Bands::first_row(band_idx);
        for (row_offset, row_runs) in band_slice.chunks_exact(width).enumerate() {
            let row = u32::try_from(first_row + row_offset).expect("a row fits in 32 bits");
            let mut col = 0_usize;
            while col < width {
                let in_band = row_offset * width + col;
                let len = (RING_BLOCK - in_band % RING_BLOCK).min(width - col);
                let block_idx = in_band / RING_BLOCK;
                if place_newest[block_idx] >= window_from {
                    if uniform_band[block_idx] {
                        let rep = band_slice[block_idx * RING_BLOCK];
                        if rep.0 >= min_packed {
                            for dx in 0..len {
                                let column =
                                    u32::try_from(col + dx).expect("a column fits in 32 bits");
                                visit(band_base + in_band + dx, column, row);
                            }
                        }
                    } else {
                        for (dx, &run) in row_runs[col..col + len].iter().enumerate() {
                            if run.0 >= min_packed {
                                let column =
                                    u32::try_from(col + dx).expect("a column fits in 32 bits");
                                visit(band_base + in_band + dx, column, row);
                            }
                        }
                    }
                }
                col += len;
            }
        }
    }

    /// Whether a pixel, given by its index in row order, has at least
    /// `runs` runs among the frames from `window_from` on, under `readings`.
    ///
    /// # Panics
    ///
    /// When `runs` is 0 or more than a ring holds.
    pub(crate) fn has_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
    ) -> impl Fn(usize) -> bool + Sync + '_ {
        let place = runs.checked_sub(1).expect("at least one run");
        // The reading applied keeps every pixel with the runs.
        let close = self.edges.as_ref().map(|edges| edges.close.as_slice());
        let lenient = readings != RunReadings::default();
        let ring_place = &self.places[place];
        let min_packed = window_from << Run::FLAG_BITS;
        move |pixel| {
            let rep = self.representative(pixel);
            let run = ring_place[rep];
            run.0 >= min_packed
                && (!lenient
                    || kept_under(run, close.map(|close| close[rep]), window_from)
                        [readings.index()])
        }
    }

    /// Tallies `16×16` coarse tile counts of pixels with at least `runs` runs
    /// inside the counting window under `readings`, skipping inactive bands and
    /// 64-pixel blocks.
    pub(crate) fn coarse_has_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
        bands: &Bands,
    ) -> super::window::CoarseTiles {
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let height = self.pixels / width;
        let tw = width.div_ceil(super::window::COARSE_TILE);
        let th = height.div_ceil(super::window::COARSE_TILE);
        let asked = self.asked_place(runs);
        if self.places.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return super::window::CoarseTiles::from_band_counts(
                width,
                height,
                &vec![vec![0_u32; tw]; th],
            );
        }
        let min_packed = window_from << Run::FLAG_BITS;
        let lenient = readings != RunReadings::default();
        let reading_idx = readings.index();
        let close_all = self.edges.as_ref().map(|edges| edges.close.as_slice());
        let band_pixels = width * crate::bands::BAND_ROWS;
        let jobs: Vec<_> = bands.of(&self.places[asked.place]).enumerate().collect();
        let band_counts: Vec<Vec<u32>> = bands.run(jobs, |(band_idx, band_runs)| {
            let mut counts = vec![0_u32; tw];
            if self.band_newest[band_idx][asked.place] < window_from {
                return counts;
            }
            let uniform_band = &self.uniform[band_idx];
            let num_blocks = uniform_band.len();
            let place_newest =
                &self.block_newest[band_idx][asked.place * num_blocks..][..num_blocks];
            let close_band = close_all.map(|c| &c[band_idx * band_pixels..][..band_runs.len()]);
            for (row_offset, row_runs) in band_runs.chunks_exact(width).enumerate() {
                let mut col = 0_usize;
                while col < width {
                    let in_band = row_offset * width + col;
                    let len = (RING_BLOCK - in_band % RING_BLOCK).min(width - col);
                    let block_idx = in_band / RING_BLOCK;
                    if place_newest[block_idx] >= window_from {
                        if uniform_band[block_idx] {
                            let rep = block_idx * RING_BLOCK;
                            let run = band_runs[rep];
                            let active = run.0 >= min_packed
                                && (!lenient
                                    || kept_under(run, close_band.map(|c| c[rep]), window_from)
                                        [reading_idx]);
                            if active {
                                let mut c = col;
                                let end = col + len;
                                while c < end {
                                    let tx = c / super::window::COARSE_TILE;
                                    let next_edge =
                                        ((tx + 1) * super::window::COARSE_TILE).min(end);
                                    counts[tx] += u32::try_from(next_edge - c).expect("fits");
                                    c = next_edge;
                                }
                            }
                        } else if !lenient {
                            for (dx, &run) in row_runs[col..col + len].iter().enumerate() {
                                counts[(col + dx) / super::window::COARSE_TILE] +=
                                    u32::from(run.0 >= min_packed);
                            }
                        } else {
                            for (dx, &run) in row_runs[col..col + len].iter().enumerate() {
                                if run.0 >= min_packed
                                    && kept_under(
                                        run,
                                        close_band.map(|c| c[in_band + dx]),
                                        window_from,
                                    )[reading_idx]
                                {
                                    counts[(col + dx) / super::window::COARSE_TILE] += 1;
                                }
                            }
                        }
                    }
                    col += len;
                }
            }
            counts
        });
        super::window::CoarseTiles::from_band_counts(width, height, &band_counts)
    }

    /// Which pixels have at least `runs` runs among the frames from
    /// `window_from` on, to read on bands of rows. `None` when none has.
    ///
    /// # Panics
    ///
    /// When `runs` is zero or exceeds the retained ring capacity.
    pub(crate) fn with_runs(&self, runs: usize, window_from: FrameNumber) -> Option<WithRuns<'_>> {
        let asked = self.asked_place(runs);
        let width = usize::try_from(self.width).expect("a width fits in usize");
        (asked.newest >= window_from).then(|| WithRuns {
            band_place: &self.places[asked.place],
            offset: 0,
            len: self.pixels,
            uniform_band: None,
            uniform_all: &self.uniform,
            band_pixels: width * crate::bands::BAND_ROWS,
            window_from,
        })
    }

    /// The pixels with at least `runs` runs among the frames from
    /// `window_from` on: the flash area of a rule that allows one run less,
    /// with how many of them are over under each combination of readings.
    ///
    /// # Panics
    ///
    /// When `runs` is zero or exceeds the retained ring capacity.
    pub(crate) fn flash_area(
        &self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> FlashArea {
        self.area_of(runs, window_from, bands, true)
    }

    /// [`Self::flash_area`] for a caller that reads no lenient reading: its
    /// counts under each combination of readings are the pixels under the
    /// readings seizurecheck applies.
    pub(crate) fn flash_area_as_applied(
        &self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> FlashArea {
        self.area_of(runs, window_from, bands, false)
    }

    /// [`Self::flash_area_as_applied`] with per-band caching across advancing
    /// counting windows: bands with no new run at `runs` and no expiring active
    /// pixel reuse their cached [`FlashArea`] in O(1).
    pub(crate) fn flash_area_as_applied_cached(
        &mut self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> FlashArea {
        let asked = self.asked_place(runs);
        if self.places.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return FlashArea::default();
        }
        let num_bands = self.uniform.len();
        if self.band_area_caches.len() < self.ring {
            self.band_area_caches.resize_with(self.ring, Vec::new);
        }
        let place_cache = &mut self.band_area_caches[asked.place];
        if place_cache.len() != num_bands {
            *place_cache = vec![
                BandAreaCache {
                    area: FlashArea::default(),
                    min_active_frame: FrameNumber::MAX,
                    dirty: true,
                    valid_for_window: 0,
                };
                num_bands
            ];
        }
        let min_packed = window_from << Run::FLAG_BITS;
        let width = usize::try_from(self.width).expect("a width fits in usize");
        assert_eq!(bands.width(), width, "bands of frames as wide as the rings");
        let aligned_blocks = width.is_multiple_of(RING_BLOCK);
        let mut jobs: Vec<(usize, &[Run])> = Vec::new();
        for (index, runs_of_band) in bands.of(&self.places[asked.place]).enumerate() {
            let entry = &mut place_cache[index];
            if self.band_newest[index][asked.place] < window_from {
                entry.area = FlashArea::default();
                entry.min_active_frame = FrameNumber::MAX;
                entry.dirty = false;
                entry.valid_for_window = window_from;
                continue;
            }
            if !entry.dirty
                && window_from >= entry.valid_for_window
                && (entry.area.pixels == 0 || entry.min_active_frame >= window_from)
            {
                entry.valid_for_window = window_from;
                continue;
            }
            jobs.push((index, runs_of_band));
        }
        if !jobs.is_empty() {
            let uniform = &self.uniform;
            let block_newest = &self.block_newest;
            let place = asked.place;
            let computed = bands.run(jobs, |(index, runs_of_band)| {
                let first_row = Bands::first_row(index);
                let uniform_band = &uniform[index];
                let num_blocks = uniform_band.len();
                let place_newest = &block_newest[index][place * num_blocks..][..num_blocks];
                let (mut area, min_active) = if aligned_blocks {
                    area_of_aligned_band_min(
                        runs_of_band,
                        uniform_band,
                        place_newest,
                        width,
                        first_row,
                        window_from,
                        min_packed,
                    )
                } else {
                    area_of_unaligned_band_min(
                        runs_of_band,
                        uniform_band,
                        place_newest,
                        width,
                        first_row,
                        window_from,
                        min_packed,
                    )
                };
                area.under = [area.pixels; RunReadings::COUNT];
                (index, area, min_active)
            });
            for (index, area, min_active) in computed {
                place_cache[index] = BandAreaCache {
                    area,
                    min_active_frame: min_active,
                    dirty: false,
                    valid_for_window: window_from,
                };
            }
        }
        place_cache
            .iter()
            .fold(FlashArea::default(), |acc, entry| acc.join(entry.area))
    }

    /// [`Self::flash_area`], with the counts under the lenient readings only
    /// when `count_under_readings` asks for them.
    fn area_of(
        &self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
        count_under_readings: bool,
    ) -> FlashArea {
        let asked = self.asked_place(runs);
        if self.places.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return FlashArea::default();
        }
        let min_packed = window_from << Run::FLAG_BITS;
        let width = usize::try_from(self.width).expect("a width fits in usize");
        assert_eq!(bands.width(), width, "bands of frames as wide as the rings");
        let mut close_bands = self.edges.as_ref().map(|edges| bands.of(&edges.close));
        let jobs: Vec<_> = bands
            .of(&self.places[asked.place])
            .enumerate()
            .filter_map(|(index, runs_of_band)| {
                let close = close_bands
                    .as_mut()
                    .map(|iter| iter.next().expect("every band"));
                (self.band_newest[index][asked.place] >= window_from).then_some((
                    index,
                    runs_of_band,
                    close,
                ))
            })
            .collect();
        if jobs.is_empty() {
            return FlashArea::default();
        }
        let readings_matter = count_under_readings && self.readings_matter(window_from);
        let aligned_blocks = width.is_multiple_of(RING_BLOCK);
        let areas = bands.run(jobs, |(index, runs_of_band, close)| {
            let first_row = Bands::first_row(index);
            let uniform_band = &self.uniform[index];
            let num_blocks = uniform_band.len();
            let place_newest = &self.block_newest[index][asked.place * num_blocks..][..num_blocks];
            let mut area = if aligned_blocks {
                area_of_aligned_band(
                    runs_of_band,
                    close,
                    uniform_band,
                    place_newest,
                    width,
                    first_row,
                    window_from,
                    min_packed,
                    readings_matter,
                )
            } else {
                area_of_unaligned_band(
                    runs_of_band,
                    close,
                    uniform_band,
                    place_newest,
                    width,
                    first_row,
                    window_from,
                    min_packed,
                    readings_matter,
                )
            };
            if !readings_matter {
                area.under = [area.pixels; RunReadings::COUNT];
            }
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
    /// is never later than it began, or, when `from_the_oldest_run`, from the
    /// oldest run of its ring, the lenient reading of
    /// `relaxed-duration-from-the-start-of-the-second`.
    ///
    /// Under `readings`, a pixel counts when it has the runs under them, and
    /// a run that does not count under them is not its oldest.
    pub(crate) fn flashing_since(
        &self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
        from_the_oldest_run: bool,
    ) -> Option<Since> {
        let mut since: Option<Since> = None;
        let place = runs - 1;
        self.for_each_with_runs(runs, window_from, |pixel, _, _| {
            if !self.run_counts_under(pixel, place, readings) {
                return;
            }
            let oldest = self.oldest_run_from(pixel, place, window_from, readings);
            let dated = match oldest {
                Some(frame) => frame,
                None if from_the_oldest_run => self.run_frame(pixel, self.ring - 1),
                None => window_from,
            };
            let since = since.get_or_insert(Since {
                frame: dated,
                ring_was_full: false,
            });
            since.frame = since.frame.min(dated);
            since.ring_was_full |= oldest.is_none();
        });
        since
    }

    /// The first frame of the oldest run from `window_from` on that counts
    /// under `readings` in the ring of `pixel`, whose run at `place` is such
    /// a run. `None` when the ring is full of them.
    fn oldest_run_from(
        &self,
        pixel: usize,
        place: usize,
        window_from: FrameNumber,
        readings: RunReadings,
    ) -> Option<FrameNumber> {
        let rep = self.representative(pixel);
        let older = self.places[place..]
            .iter()
            .position(|plane| plane[rep].frame() < window_from);
        let oldest = older.map_or(self.ring - 1, |older| place + older - 1);
        // A run that started after a pause is the oldest in any counting
        // window it is in, because the pixel had no transition in the second
        // before it, so no older run of the window was dropped. Under the
        // lenient reading it is no run, and the one after it is the oldest.
        if !self.run_counts_under(pixel, oldest, readings) {
            return Some(self.run_frame(pixel, oldest - 1));
        }
        older.map(|_| self.run_frame(pixel, oldest))
    }
}

/// Whether a pixel whose run `run` at the place of a limit is inside the
/// counting window from `window_from` is over the limit under each
/// combination of [`RunReadings`], in its order. `close` holds the older run
/// of the pixel's newest close pair in each direction, when the rings keep
/// leading edges; without them, no pixel is exempt for its edges. With them,
/// a pixel stays over the limit only when both directions have a close pair
/// inside the window.
///
/// A run that started after a pause is the oldest of its counting window, so
/// under the lenient reading of the direction the pixel has one run less in
/// the window exactly when the run at the place is such a run. A close pair
/// whose older run is such a run then does not count either.
fn kept_under(
    run: Run,
    close: Option<[Run; 2]>,
    window_from: FrameNumber,
) -> [bool; RunReadings::COUNT] {
    let without_pause = !run.started_after_a_pause();
    let (edges, edges_without_pause) = close.map_or((true, without_pause), |[rising, falling]| {
        let both_in_window = rising.frame().min(falling.frame()) >= window_from;
        let either_after_a_pause =
            rising.started_after_a_pause() || falling.started_after_a_pause();
        (
            both_in_window,
            without_pause && both_in_window && !either_after_a_pause,
        )
    });
    [true, without_pause, edges, edges_without_pause]
}

/// For each pixel of a frame, or of some of its rows, whether it has at least
/// some number of runs inside a counting window: one ring place of each
/// pixel, and the oldest frame of the window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WithRuns<'a> {
    band_place: &'a [Run],
    offset: usize,
    len: usize,
    uniform_band: Option<&'a [bool]>,
    uniform_all: &'a [Vec<bool>],
    band_pixels: usize,
    window_from: FrameNumber,
}

impl WithRuns<'_> {
    /// The same for each band of rows, in the order of the bands.
    pub(crate) fn bands(self, bands: &Bands) -> impl Iterator<Item = Self> {
        let window_from = self.window_from;
        let uniform_all = self.uniform_all;
        let band_pixels = self.band_pixels;
        bands
            .of(self.band_place)
            .enumerate()
            .map(move |(band_idx, band_place)| Self {
                band_place,
                offset: 0,
                len: band_place.len(),
                uniform_band: uniform_all.get(band_idx).map(Vec::as_slice),
                uniform_all: &[],
                band_pixels,
                window_from,
            })
    }

    /// The same for each `pixels` pixels in turn, the last with those left
    /// over.
    pub(crate) fn every(self, pixels: usize) -> impl Iterator<Item = Self> {
        (0..self.len).step_by(pixels).map(move |start| Self {
            offset: self.offset + start,
            len: pixels.min(self.len - start),
            ..self
        })
    }

    /// Whether the pixel at `index`, counted in row order, has the runs.
    pub(crate) fn has(self, index: usize) -> bool {
        let in_band = self.offset + index;
        let run = if let Some(uniform) = self.uniform_band {
            let block = in_band / RING_BLOCK;
            if uniform[block] {
                self.band_place[block * RING_BLOCK]
            } else {
                self.band_place[in_band]
            }
        } else if !self.uniform_all.is_empty() {
            let band = in_band / self.band_pixels;
            let pos = in_band - band * self.band_pixels;
            let block = pos / RING_BLOCK;
            if self.uniform_all[band][block] {
                self.band_place[band * self.band_pixels + block * RING_BLOCK]
            } else {
                self.band_place[in_band]
            }
        } else {
            self.band_place[in_band]
        };
        // The places of a ring are in the order of their frames, so when
        // the run at this place is inside the window, all the newer ones
        // are.
        run.frame() >= self.window_from
    }
}

// A block shares one update only while its complete transition history agrees.
// See docs/adr/0375-reuse-flash-measurements-while-their-inputs-agree.md.
const RING_BLOCK: usize = 64;
const RING_BLOCK_U64: u64 = 64;

fn area_of_aligned_band_min(
    runs_of_band: &[Run],
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
) -> (FlashArea, FrameNumber) {
    let mut area = FlashArea::default();
    let mut min_active = FrameNumber::MAX;
    let mut block_idx = 0;
    for (row, row_runs) in runs_of_band.chunks_exact(width).enumerate() {
        let mut col = 0;
        for block_arr in row_runs.as_chunks::<RING_BLOCK>().0 {
            if place_newest[block_idx] >= window_from {
                if uniform_band[block_idx] {
                    let run = block_arr[0];
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + RING_BLOCK, RING_BLOCK);
                        min_active = min_active.min(run.frame());
                    }
                } else {
                    let mask = super::mask_of(block_arr, |run| run.0 >= min_packed);
                    if mask != 0 {
                        let count = mask.count_ones() as usize;
                        let left = mask.trailing_zeros() as usize;
                        let right = RING_BLOCK - mask.leading_zeros() as usize;
                        area.include_row(first_row + row, col + left, col + right, count);
                        let mut bits = mask;
                        let mut block_min = FrameNumber::MAX;
                        while bits != 0 {
                            let offset = bits.trailing_zeros() as usize;
                            bits &= bits - 1;
                            block_min = block_min.min(block_arr[offset].0);
                        }
                        min_active = min_active.min(block_min >> Run::FLAG_BITS);
                    }
                }
            }
            block_idx += 1;
            col += RING_BLOCK;
        }
    }
    (area, min_active)
}

fn area_of_unaligned_band_min(
    runs_of_band: &[Run],
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
) -> (FlashArea, FrameNumber) {
    let mut area = FlashArea::default();
    let mut min_active = FrameNumber::MAX;
    for (row, row_runs) in runs_of_band.chunks_exact(width).enumerate() {
        let mut col = 0;
        while col < width {
            let first = row * width + col;
            let len = (RING_BLOCK - first % RING_BLOCK).min(width - col);
            let block_idx = first / RING_BLOCK;
            if place_newest[block_idx] >= window_from {
                if uniform_band[block_idx] {
                    let run = runs_of_band[block_idx * RING_BLOCK];
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + len, len);
                        min_active = min_active.min(run.frame());
                    }
                } else {
                    let block = &row_runs[col..col + len];
                    let mask = super::mask_of(block, |run| run.0 >= min_packed);
                    if mask != 0 {
                        let count = mask.count_ones() as usize;
                        let left = mask.trailing_zeros() as usize;
                        let right = RING_BLOCK - mask.leading_zeros() as usize;
                        area.include_row(first_row + row, col + left, col + right, count);
                        let mut bits = mask;
                        let mut block_min = FrameNumber::MAX;
                        while bits != 0 {
                            let offset = bits.trailing_zeros() as usize;
                            bits &= bits - 1;
                            block_min = block_min.min(block[offset].0);
                        }
                        min_active = min_active.min(block_min >> Run::FLAG_BITS);
                    }
                }
            }
            col += len;
        }
    }
    (area, min_active)
}

#[expect(
    clippy::too_many_arguments,
    reason = "band slices and window parameters for aligned 64-pixel block area scan"
)]
fn area_of_aligned_band(
    runs_of_band: &[Run],
    close: Option<&[[Run; 2]]>,
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
    readings_matter: bool,
) -> FlashArea {
    let mut area = FlashArea::default();
    let mut block_idx = 0;
    for (row, row_runs) in runs_of_band.chunks_exact(width).enumerate() {
        let mut col = 0;
        for block_arr in row_runs.as_chunks::<RING_BLOCK>().0 {
            if place_newest[block_idx] >= window_from {
                let first = row * width + col;
                if uniform_band[block_idx] {
                    let run = block_arr[0];
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + RING_BLOCK, RING_BLOCK);
                        if readings_matter {
                            let kept = kept_under(run, close.map(|c| c[first]), window_from);
                            for (under, kept) in area.under.iter_mut().zip(kept) {
                                if kept {
                                    *under += RING_BLOCK_U64;
                                }
                            }
                        }
                    }
                } else {
                    let mask = super::mask_of(block_arr, |run| run.0 >= min_packed);
                    if mask != 0 {
                        let count = mask.count_ones() as usize;
                        let left = mask.trailing_zeros() as usize;
                        let right = RING_BLOCK - mask.leading_zeros() as usize;
                        area.include_row(first_row + row, col + left, col + right, count);
                        if readings_matter {
                            let mut bits = mask;
                            while bits != 0 {
                                let offset = bits.trailing_zeros() as usize;
                                bits &= bits - 1;
                                area.count_under(kept_under(
                                    block_arr[offset],
                                    close.map(|c| c[first + offset]),
                                    window_from,
                                ));
                            }
                        }
                    }
                }
            }
            block_idx += 1;
            col += RING_BLOCK;
        }
    }
    area
}

#[expect(
    clippy::too_many_arguments,
    reason = "band slices and window parameters for general block area scan"
)]
fn area_of_unaligned_band(
    runs_of_band: &[Run],
    close: Option<&[[Run; 2]]>,
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
    readings_matter: bool,
) -> FlashArea {
    let mut area = FlashArea::default();
    for (row, row_runs) in runs_of_band.chunks_exact(width).enumerate() {
        let mut col = 0;
        while col < width {
            let first = row * width + col;
            let len = (RING_BLOCK - first % RING_BLOCK).min(width - col);
            let block_idx = first / RING_BLOCK;
            if place_newest[block_idx] < window_from {
                col += len;
                continue;
            }
            let block = &row_runs[col..col + len];
            if uniform_band[block_idx] {
                let rep = block_idx * RING_BLOCK;
                let run = runs_of_band[rep];
                if run.0 >= min_packed {
                    area.include_row(first_row + row, col, col + len, len);
                    if readings_matter {
                        let kept = kept_under(run, close.map(|c| c[rep]), window_from);
                        for (under, kept) in area.under.iter_mut().zip(kept) {
                            if kept {
                                *under += u64::try_from(len).expect("one ring block");
                            }
                        }
                    }
                }
            } else {
                let count: u32 = block.iter().map(|run| u32::from(run.0 >= min_packed)).sum();
                let count = usize::try_from(count).expect("a ring block fits");
                if count > 0 {
                    let (left, right) = if count == len {
                        (0, len)
                    } else {
                        let inside = |run: &Run| run.0 >= min_packed;
                        (
                            block.iter().position(inside).expect("an active pixel"),
                            block.iter().rposition(inside).expect("an active pixel") + 1,
                        )
                    };
                    area.include_row(first_row + row, col + left, col + right, count);
                    if readings_matter {
                        for (offset, &run) in block[left..right].iter().enumerate() {
                            if run.0 >= min_packed {
                                area.count_under(kept_under(
                                    run,
                                    close.map(|c| c[first + left + offset]),
                                    window_from,
                                ));
                            }
                        }
                    }
                }
            }
            col += len;
        }
    }
    area
}

/// Covers every published rule set (standard rings have 7 places, NHK/JBA relaxed tier has 11)
/// without per-band heap allocations.
const INLINE_RING: usize = 16;

#[expect(
    clippy::large_enum_variant,
    reason = "inline storage avoids per-band heap allocations for standard rings"
)]
enum RingPlaces<'a> {
    Inline {
        len: usize,
        slots: [&'a mut [Run]; INLINE_RING],
    },
    Wide(Vec<&'a mut [Run]>),
}

impl<'a> RingPlaces<'a> {
    fn from_iter(iter: impl ExactSizeIterator<Item = &'a mut [Run]>) -> Self {
        let len = iter.len();
        if len <= INLINE_RING {
            let mut slots: [&'a mut [Run]; INLINE_RING] = core::array::from_fn(|_| &mut [][..]);
            for (slot, slice) in slots.iter_mut().zip(iter) {
                *slot = slice;
            }
            Self::Inline { len, slots }
        } else {
            Self::Wide(iter.collect())
        }
    }

    fn as_slice(&self) -> &[&'a mut [Run]] {
        match self {
            Self::Inline { len, slots } => &slots[..*len],
            Self::Wide(vec) => vec.as_slice(),
        }
    }

    fn as_slice_mut(&mut self) -> &mut [&'a mut [Run]] {
        match self {
            Self::Inline { len, slots } => &mut slots[..*len],
            Self::Wide(vec) => vec.as_mut_slice(),
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Inline { len, .. } => *len,
            Self::Wide(vec) => vec.len(),
        }
    }
}

enum RingNewest {
    Inline {
        len: usize,
        slots: [FrameNumber; INLINE_RING],
    },
    Wide(Vec<FrameNumber>),
}

impl RingNewest {
    fn zeroes(len: usize) -> Self {
        if len <= INLINE_RING {
            Self::Inline {
                len,
                slots: [0; INLINE_RING],
            }
        } else {
            Self::Wide(vec![0; len])
        }
    }

    fn as_slice(&self) -> &[FrameNumber] {
        match self {
            Self::Inline { len, slots } => &slots[..*len],
            Self::Wide(vec) => vec.as_slice(),
        }
    }

    fn as_slice_mut(&mut self) -> &mut [FrameNumber] {
        match self {
            Self::Inline { len, slots } => &mut slots[..*len],
            Self::Wide(vec) => vec.as_mut_slice(),
        }
    }
}

/// Merges newly recorded per-place maxima into the `SoA` band array and folds
/// them into the band's frame maxima, touching only places that changed.
#[inline]
fn store_block_newest(
    blocks: &mut [FrameNumber],
    num_blocks: usize,
    index: usize,
    newest: &[FrameNumber],
    band_max: &mut [FrameNumber],
) {
    if newest.first().copied().unwrap_or(0) == 0 {
        return;
    }
    for (p, (&value, max_slot)) in newest.iter().zip(band_max).enumerate() {
        if value == 0 {
            break;
        }
        let slot = &mut blocks[p * num_blocks + index];
        if value > *slot {
            *slot = value;
        }
        *max_slot = (*max_slot).max(value);
    }
}

/// Parameters shared by every band during one frame's counter update.
#[derive(Clone, Copy, Debug)]
pub(crate) struct BandRecordPlan {
    now: FrameNumber,
    window_from: FrameNumber,
    keep_floor: FrameNumber,
    merge_from: Option<FrameNumber>,
    edge_frames: Option<u32>,
    hist_span: usize,
    track_hist: bool,
}

/// Mutable handle to one band of a [`Counter`] for fused per-band updates.
pub(crate) struct BandRing<'a> {
    block_newest: &'a mut [FrameNumber],
    uniform: &'a mut [bool],
    places: RingPlaces<'a>,
    last: &'a mut [Run],
    close: Option<&'a mut [[Run; 2]]>,
}

impl BandRing<'_> {
    /// Records `transitions` into this band's run rings in place.
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        plan: BandRecordPlan,
    ) -> Recorded {
        let mut band = RingBand {
            block_newest: core::mem::take(&mut self.block_newest),
            uniform: core::mem::take(&mut self.uniform),
            places: core::mem::replace(&mut self.places, RingPlaces::Wide(Vec::new())),
            last: core::mem::take(&mut self.last),
            close: self.close.take(),
            transitions,
        };
        let recorded = band.record_in_place(
            plan.now,
            plan.window_from,
            plan.keep_floor,
            plan.merge_from,
            plan.edge_frames,
            plan.hist_span,
        );
        self.block_newest = band.block_newest;
        self.uniform = band.uniform;
        self.places = band.places;
        self.last = band.last;
        self.close = band.close;
        recorded
    }

    /// Returns this band's newest-run plane (`places[0]`) and uniform-block flags.
    pub(crate) fn place0_and_uniform(&self) -> (&[Run], &[bool]) {
        (self.places.as_slice()[0], self.uniform)
    }
}

/// The rings of the pixels of one band, and the transitions of the newest
/// frame there.
struct RingBand<'a, 't> {
    /// Stored `SoA` as `place * num_blocks + block_idx` for contiguous scanning in [`Counter::area_of`].
    block_newest: &'a mut [FrameNumber],
    uniform: &'a mut [bool],
    /// One slice per ring place, as in [`Counter`].
    places: RingPlaces<'a>,
    last: &'a mut [Run],
    /// The older runs of the newest close pairs in each direction, when the
    /// rings keep leading edges.
    close: Option<&'a mut [[Run; 2]]>,
    transitions: &'t [Option<Direction>],
}

/// What recording a frame in one band found.
pub(crate) struct Recorded {
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// Whether any run started after a pause.
    after_a_pause: bool,
    /// The newest frame of any run that reached each asked place during this frame.
    newest: RingNewest,
    /// Per-place, per-frame delta `[place * span + (frame - window_from)]` for the
    /// active pixel histogram; empty if this band had no transitions or histogram tracking is off.
    hist_delta: Vec<i32>,
}

impl RingBand<'_, '_> {
    fn fill_uniform_block(&mut self, first: usize, len: usize) {
        let rest = first + 1..first + len;
        let last = self.last[first];
        self.last[rest.clone()].fill(last);
        for place in self.places.as_slice_mut() {
            let value = place[first];
            place[rest.clone()].fill(value);
        }
        if let Some(close) = self.close.as_deref_mut() {
            let edges = close[first];
            close[rest].fill(edges);
        }
    }

    /// Records the transitions of frame `now` as [`Counter::record`] says,
    /// for the ring places `asked`. Two runs in one direction fewer than
    /// `edge_frames` apart are a close pair, when that is given.
    fn record(
        mut self,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        merge_from: Option<FrameNumber>,
        edge_frames: Option<u32>,
        hist_span: usize,
    ) -> Recorded {
        self.record_in_place(
            now,
            window_from,
            keep_floor,
            merge_from,
            edge_frames,
            hist_span,
        )
    }

    fn record_in_place(
        &mut self,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        merge_from: Option<FrameNumber>,
        edge_frames: Option<u32>,
        hist_span: usize,
    ) -> Recorded {
        let ring = self.places.len();
        let num_blocks = self.uniform.len();
        let mut recorded = Recorded {
            merged: false,
            after_a_pause: false,
            newest: RingNewest::zeroes(ring),
            hist_delta: Vec::new(),
        };
        let blocks = core::mem::take(&mut self.block_newest);
        let mut local_newest = RingNewest::zeroes(ring);
        for (index, block) in self.transitions.chunks(RING_BLOCK).enumerate() {
            let mask = transitions_mask(block);
            if mask == 0 {
                continue;
            }
            if hist_span > 0 && recorded.hist_delta.is_empty() {
                recorded.hist_delta.resize(ring * hist_span, 0);
            }
            let first = index * RING_BLOCK;
            let transition = block[0];
            let newest = local_newest.as_slice_mut();
            newest.fill(0);
            if self.uniform[index] {
                let full_mask = if block.len() == RING_BLOCK {
                    !0_u64
                } else {
                    (1_u64 << block.len()) - 1
                };
                if mask == full_mask && block.iter().all(|&other| other == transition) {
                    if let Some(direction) = transition {
                        let weight = i32::try_from(block.len()).expect("block fits i32");
                        self.record_pixel(
                            first,
                            direction,
                            now,
                            window_from,
                            keep_floor,
                            merge_from,
                            edge_frames,
                            weight,
                            hist_span,
                            &mut recorded,
                            newest,
                        );
                        store_block_newest(
                            blocks,
                            num_blocks,
                            index,
                            newest,
                            recorded.newest.as_slice_mut(),
                        );
                    }
                    continue;
                }
                self.fill_uniform_block(first, block.len());
                self.uniform[index] = false;
            }
            self.record_mixed_block(
                first,
                block,
                mask,
                now,
                window_from,
                keep_floor,
                merge_from,
                edge_frames,
                hist_span,
                &mut recorded,
                newest,
            );
            store_block_newest(
                blocks,
                num_blocks,
                index,
                newest,
                recorded.newest.as_slice_mut(),
            );
        }
        self.block_newest = blocks;
        recorded
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "dispatches a non-uniform block to the branch-free per-pixel updater"
    )]
    fn record_mixed_block(
        &mut self,
        first: usize,
        block: &[Option<Direction>],
        mut mask: u64,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        merge_from: Option<FrameNumber>,
        edge_frames: Option<u32>,
        hist_span: usize,
        recorded: &mut Recorded,
        newest: &mut [FrameNumber],
    ) {
        match (edge_frames, merge_from) {
            (None, None) => {
                while mask != 0 {
                    let offset = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let direction = block[offset].expect("mask bit set for Some transition");
                    self.record_pixel_plain(
                        first + offset,
                        direction,
                        now,
                        window_from,
                        keep_floor,
                        1,
                        hist_span,
                        recorded,
                        newest,
                    );
                }
            }
            (Some(frames), None) => {
                while mask != 0 {
                    let offset = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let direction = block[offset].expect("mask bit set for Some transition");
                    self.record_pixel_with_edges(
                        first + offset,
                        direction,
                        now,
                        window_from,
                        keep_floor,
                        frames,
                        1,
                        hist_span,
                        recorded,
                        newest,
                    );
                }
            }
            (None, Some(merge)) => {
                while mask != 0 {
                    let offset = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let direction = block[offset].expect("mask bit set for Some transition");
                    self.record_pixel_with_merge(
                        first + offset,
                        direction,
                        now,
                        window_from,
                        keep_floor,
                        merge,
                        1,
                        hist_span,
                        recorded,
                        newest,
                    );
                }
            }
            (Some(_), Some(_)) => unreachable!("leading edges never combine with merge"),
        }
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "updates one pixel and its active-frame histogram delta"
    )]
    fn record_pixel_plain(
        &mut self,
        pixel: usize,
        direction: Direction,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        weight: i32,
        hist_span: usize,
        recorded: &mut Recorded,
        block_newest: &mut [FrameNumber],
    ) {
        let last = core::mem::replace(&mut self.last[pixel], Run::new(now, direction));
        let same_direction = last.has_direction(direction);
        if same_direction && last.frame() >= window_from {
            return;
        }
        let run = if same_direction {
            recorded.after_a_pause = true;
            Run::after_a_pause(now, direction)
        } else {
            Run::new(now, direction)
        };
        let dropped = self.places.len() - 1;
        self.make_newest(
            pixel,
            run,
            dropped,
            window_from,
            keep_floor,
            weight,
            hist_span,
            &mut recorded.hist_delta,
            block_newest,
        );
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "updates one pixel with close-leading-edge tracking"
    )]
    fn record_pixel_with_edges(
        &mut self,
        pixel: usize,
        direction: Direction,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        frames: u32,
        weight: i32,
        hist_span: usize,
        recorded: &mut Recorded,
        block_newest: &mut [FrameNumber],
    ) {
        let last = core::mem::replace(&mut self.last[pixel], Run::new(now, direction));
        let same_direction = last.has_direction(direction);
        if same_direction && last.frame() >= window_from {
            return;
        }
        let run = if same_direction {
            recorded.after_a_pause = true;
            Run::after_a_pause(now, direction)
        } else {
            Run::new(now, direction)
        };
        if let Some(close) = self.close.as_deref_mut() {
            for plane in self.places.as_slice() {
                let earlier = plane[pixel];
                if earlier == Run::NONE || now - earlier.frame() >= frames {
                    break;
                }
                if earlier.has_direction(direction) {
                    close[pixel][direction.index()] = earlier;
                    break;
                }
            }
        }
        let dropped = self.places.len() - 1;
        self.make_newest(
            pixel,
            run,
            dropped,
            window_from,
            keep_floor,
            weight,
            hist_span,
            &mut recorded.hist_delta,
            block_newest,
        );
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "updates one pixel with fast-flash merge tracking"
    )]
    fn record_pixel_with_merge(
        &mut self,
        pixel: usize,
        direction: Direction,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        merge_from: FrameNumber,
        weight: i32,
        hist_span: usize,
        recorded: &mut Recorded,
        block_newest: &mut [FrameNumber],
    ) {
        let last = core::mem::replace(&mut self.last[pixel], Run::new(now, direction));
        let same_direction = last.has_direction(direction);
        if same_direction && last.frame() >= window_from {
            return;
        }
        let run = if same_direction {
            recorded.after_a_pause = true;
            Run::after_a_pause(now, direction)
        } else {
            Run::new(now, direction)
        };
        let merged_into = self.place_to_merge_into(pixel, direction, merge_from);
        let dropped = merged_into.unwrap_or(self.places.len() - 1);
        recorded.merged |= merged_into.is_some();
        self.make_newest(
            pixel,
            run,
            dropped,
            window_from,
            keep_floor,
            weight,
            hist_span,
            &mut recorded.hist_delta,
            block_newest,
        );
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "updates one pixel using the frame's counting and merging windows"
    )]
    fn record_pixel(
        &mut self,
        pixel: usize,
        direction: Direction,
        now: FrameNumber,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        merge_from: Option<FrameNumber>,
        edge_frames: Option<u32>,
        weight: i32,
        hist_span: usize,
        recorded: &mut Recorded,
        block_newest: &mut [FrameNumber],
    ) {
        match (edge_frames, merge_from) {
            (None, None) => {
                self.record_pixel_plain(
                    pixel,
                    direction,
                    now,
                    window_from,
                    keep_floor,
                    weight,
                    hist_span,
                    recorded,
                    block_newest,
                );
            }
            (Some(frames), None) => self.record_pixel_with_edges(
                pixel,
                direction,
                now,
                window_from,
                keep_floor,
                frames,
                weight,
                hist_span,
                recorded,
                block_newest,
            ),
            (None, Some(merge)) => self.record_pixel_with_merge(
                pixel,
                direction,
                now,
                window_from,
                keep_floor,
                merge,
                weight,
                hist_span,
                recorded,
                block_newest,
            ),
            (Some(_), Some(_)) => unreachable!("leading edges never combine with merge"),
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
        for (place, plane) in self.places.as_slice().iter().enumerate() {
            let earlier = plane[pixel];
            if earlier.frame() < from {
                return None;
            }
            if earlier.has_direction(direction) {
                return Some(place);
            }
        }
        None
    }

    /// Makes `run` the pixel's newest run and drops the run at the place
    /// `dropped`: the runs newer than that one each move one place on, so the
    /// ring stays in the order of the runs' frames, updating `newest` per place.
    /// Stops once the displaced run is older than `keep_floor`, since rings are
    /// monotonically non-increasing and all older places are already expired.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "shifts the pixel's ring places and updates per-place maxima and histogram deltas"
    )]
    fn make_newest(
        &mut self,
        pixel: usize,
        run: Run,
        dropped: usize,
        window_from: FrameNumber,
        keep_floor: FrameNumber,
        weight: i32,
        hist_span: usize,
        hist_delta: &mut [i32],
        newest: &mut [FrameNumber],
    ) {
        let mut moving = run;
        for (place, (plane, newest_at)) in self.places.as_slice_mut()[..=dropped]
            .iter_mut()
            .zip(newest)
            .enumerate()
        {
            let m_frame = moving.frame();
            *newest_at = (*newest_at).max(m_frame);
            let old = core::mem::replace(&mut plane[pixel], moving);
            if hist_span > 0 {
                let row_base = place * hist_span;
                if m_frame >= window_from {
                    hist_delta[row_base + (m_frame - window_from) as usize] += weight;
                }
                let o_frame = old.frame();
                if o_frame >= window_from {
                    hist_delta[row_base + (o_frame - window_from) as usize] -= weight;
                }
            }
            moving = old;
            if moving.frame() < keep_floor {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_rings_split_when_one_pixel_changes_direction() {
        for width in [128_usize, 131] {
            let pixels = width * 17;
            let bands = Bands::new(width);
            for edges in [None, Some(5)] {
                let mut grouped =
                    Counter::new(u32::try_from(width).expect("width"), pixels, &[1, 3], edges);
                let mut separate = grouped.clone();
                // Pre-initialize `separate` with uniform tracking disabled so it always
                // updates every pixel independently as the reference oracle.
                separate.places = vec![vec![Run::NONE; pixels]; separate.ring];
                separate.last = vec![Run::NONE; pixels];
                separate.uniform = bands
                    .of(&separate.last)
                    .map(|band| vec![false; band.len().div_ceil(RING_BLOCK)])
                    .collect();
                separate.block_newest = separate
                    .uniform
                    .iter()
                    .map(|uniform| vec![0; uniform.len() * separate.ring])
                    .collect();
                separate.band_newest = vec![vec![0; separate.ring]; separate.uniform.len()];
                if let Some(edges) = &mut separate.edges {
                    edges.close = vec![[Run::NONE; 2]; pixels];
                }
                for number in 1_u32..=18 {
                    let direction = if number.is_multiple_of(2) {
                        Direction::Falling
                    } else {
                        Direction::Rising
                    };
                    let mut transitions = vec![Some(direction); pixels];
                    if number == 6 {
                        for index in [0, 63, 64, width - 1, width, 16 * width, pixels - 1] {
                            transitions[index] = None;
                        }
                    }
                    let window = number.saturating_sub(4).max(1);
                    let merge = edges.is_none().then_some(number.saturating_sub(1).max(1));
                    grouped.record(&transitions, None, number, window, merge, &bands);
                    separate.record(&transitions, None, number, window, merge, &bands);
                    for p in 0..pixels {
                        assert_eq!(grouped.run_frame(p, 0), separate.run_frame(p, 0));
                        assert_eq!(
                            grouped.started_after_a_pause(p, 0),
                            separate.started_after_a_pause(p, 0)
                        );
                    }
                    for runs in 1..=4 {
                        let mut expected = FlashArea::default();
                        for (pixel, &run) in separate.places[runs - 1].iter().enumerate() {
                            if run.frame() >= window {
                                expected.include(
                                    u32::try_from(pixel % width).expect("a test column"),
                                    u32::try_from(pixel / width).expect("a test row"),
                                );
                                let close = separate.edges.as_ref().map(|edges| edges.close[pixel]);
                                expected.count_under(kept_under(run, close, window));
                            }
                        }
                        assert_eq!(grouped.flash_area(runs, window, &bands), expected);
                        assert_eq!(grouped.active_pixels(runs, window), Some(expected.pixels));
                        expected.under = [expected.pixels; RunReadings::COUNT];
                        assert_eq!(
                            grouped.flash_area_as_applied(runs, window, &bands),
                            expected
                        );
                        assert_eq!(
                            grouped.flashing_since(runs, window, RunReadings::default(), false),
                            separate.flashing_since(runs, window, RunReadings::default(), false)
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_population_of_a_mixed_block_counts_at_the_window_boundary() {
        let width = RING_BLOCK + 1;
        let bands = Bands::new(width);
        let last_column = u32::try_from(RING_BLOCK).expect("one block");
        for count in 0..=RING_BLOCK {
            let mut counter = Counter::new(last_column + 1, width, &[0], None);
            let mut transitions = vec![None; width];
            transitions[0] = Some(Direction::Rising);
            counter.record(&transitions, None, 1, 1, None, &bands);

            transitions.fill(None);
            transitions[..count].fill(Some(Direction::Falling));
            // The last pixel keeps the frame active even when the first block is empty.
            transitions[RING_BLOCK] = Some(Direction::Falling);
            counter.record(&transitions, None, 2, 1, None, &bands);
            let area = counter.flash_area_as_applied(1, 2, &bands);
            assert_eq!(area.pixels, u64::try_from(count + 1).expect("one row"));
            assert_eq!(
                area.bounds,
                Some(Bounds {
                    left: if count == 0 { last_column } else { 0 },
                    right: last_column + 1,
                    top: 0,
                    bottom: 1,
                })
            );
        }
    }

    #[test]
    fn a_run_at_the_last_frame_number_keeps_its_frame_direction_and_mark() {
        for direction in [Direction::Rising, Direction::Falling] {
            let run = Run::after_a_pause(LAST_FRAME_NUMBER, direction);
            assert_eq!(run.frame(), LAST_FRAME_NUMBER);
            assert!(run.started_after_a_pause());
            assert!(run.has_direction(direction));
            let run = Run::new(LAST_FRAME_NUMBER, direction);
            assert_eq!(run.frame(), LAST_FRAME_NUMBER);
            assert!(!run.started_after_a_pause());
            assert!(run.has_direction(direction));
        }
    }
}
