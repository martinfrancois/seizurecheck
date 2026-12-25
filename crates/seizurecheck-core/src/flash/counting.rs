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

mod fallen;
mod iso;
pub(crate) mod tally;

use fallen::FallenStarts;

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
    pub(super) const NONE: Self = Self(0);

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

    pub(super) fn packed(frame: FrameNumber, direction: Direction, after_a_pause: bool) -> Self {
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
    pub(crate) fn include_row(&mut self, row: usize, left: usize, right: usize, count: usize) {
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

/// One pixel's newest run (`head`, i.e. ring place 0) interleaved with its packed start
/// history (or unpacked last transition) in a single 8-byte slot so sparse updates and
/// packed reads touch one cache line instead of two separate 8.3 MB planes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct HeadSlot {
    pub(crate) head: Run,
    pub(crate) last: Run,
}

impl HeadSlot {
    const NONE: Self = Self {
        head: Run::NONE,
        last: Run::NONE,
    };
}

/// Result of 1D per-band histogram pruning for windowed flash checks.
pub(crate) enum WindowBandCheck {
    /// No window anywhere in the frame can exceed the threshold.
    NoneExceeds,
    /// By pigeonhole principle, at least one window is guaranteed to exceed the threshold.
    DefinitelyExceeds,
    /// Only bands with `true` overlap a strip whose total exceeds the threshold.
    ActiveBands(Vec<bool>),
    /// Per-band histogram unavailable; caller must scan all bands.
    Unknown,
}

/// The run rings of every pixel for one ring size and one merge rule.
#[derive(Clone, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent runtime capability, validity, and mode flags on Counter"
)]
pub(crate) struct Counter {
    iso: Option<Box<iso::Plain>>,
    width: u32,
    /// The pixels of a frame.
    pixels: usize,
    /// How many places a ring has.
    ring: usize,
    /// Interleaved `(place 0 head, packed history / last transition)` per pixel.
    /// Empty until the first transition (or eager allocation for batched recording).
    heads: Vec<HeadSlot>,
    /// Extended 15-bit run-start history (offsets 24..=38 before `head.frame()`) plus
    /// bit 15 (`SPILL_PAUSE`) for packed `direct == 1` counters, enabling exact historical
    /// queries at any frame `f <= now` inside a multi-frame batch without rollback.
    spill: Vec<u16>,
    /// Per-band, per-64-pixel-block flag (`0` = all 64 `spill` words in this block are zero),
    /// keeping `spill` out of L1/L2 on blocks that never spill beyond offset 23.
    spill_active: Vec<Vec<u8>>,
    /// Whether `spill` holds an exact gap-free 39-frame run-start history (true while
    /// `direct == 1` and every recorded frame had `window_from == 1 || hist_span >= 24`).
    spill_valid: bool,
    /// One plane per older ring place (`places[0]` is always empty because place 0 lives in
    /// `heads`; `places[1..ring]` are populated when direct/unpacked).
    places: Vec<Vec<Run>>,
    /// Directly readable ring places. When nonzero, `heads[p].last`
    /// stores start bits for 26 frames relative to the newest run.
    direct: u32,
    decoded: Vec<std::sync::OnceLock<Vec<Run>>>,
    decoded_close: std::sync::OnceLock<Vec<[Run; 2]>>,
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
    /// Upper bound on pixels that started a run after a pause on each frame slot
    /// (`frame >= hist_window_from`), proving `under[1]` exceeds in O(1).
    hist_paused_counts: Vec<u64>,
    /// Sum of `hist_paused_counts` across `[hist_window_from, now]`, saturating at `u64::MAX`.
    hist_paused_total: u64,
    /// Per-band active-pixel histogram (enabled for windowed-only counters like WCAG/Trace)
    /// to skip `coarse_has_runs` scans when 1D band strips prove no window can exceed (or
    /// when a pigeonhole lower bound proves some window must exceed).
    band_hist_enabled: bool,
    /// Flat `[(band * ring + place) * hist_cap + (frame % hist_cap)]` per-band counts.
    band_hist_counts: Vec<u32>,
    /// Flat `[band * ring + place]` exact active pixel count in `band` at `place`.
    band_hist_total: Vec<u32>,
    /// Per-place bitmask of active bands (`band_hist_total[b * ring + p] > 0`) in bit-sliced
    /// mode for `num_bands <= 128`, turning the 748-iter/frame `band_newest` scan into O(active).
    bs_band_active_mask: [u128; 11],
    /// Cached per-band, per-place `16×16` coarse tile sums (`[(band * ring + place) * tw + tx]`)
    /// for `readings == RunReadings::default()` when `band_hist_enabled` is active.
    band_coarse_tiles: Vec<u16>,
    /// Dirty bit per `(band * ring + place)` for [`Self::band_coarse_tiles`].
    band_coarse_dirty: Vec<bool>,
    /// Tile-row width cached in [`Self::band_coarse_tiles`].
    band_coarse_tw: usize,
    /// `window_from` for which non-dirty entries in [`Self::band_coarse_tiles`] are valid.
    band_coarse_window: FrameNumber,
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// What the last places held before the newest frame, for [`Self::settle_the_last_place`].
    leaving: LeavingPlaces,
    /// The starts inside the counting window that unpacked rings have no place for any more.
    fallen: FallenStarts,
    /// The ring places that answer the limits the rings were made for.
    asked: Vec<AskedPlace>,
    /// The newest frame of any run that started after a pause. While it is
    /// older than the counting window, no pixel's count changes under the
    /// lenient reading of the direction, and no pixel needs a look.
    newest_after_a_pause: FrameNumber,
    /// The leading edges of each pixel, for a rule set whose lenient reading
    /// accepts leading edges far enough apart.
    edges: Option<LeadingEdges>,
    /// Whether this counter uses bit-sliced 64-pixel `u64` storage (`BitSlicedBand`) in `direct == 1` mode.
    bs_mode: bool,
    /// Opt-in flag enabling incremental forward `16×16` tile-histogram tracking on each
    /// [`super::counting_bs::BitSlicedBand`] (used by WCAG Phase 1b; `false` for all other counters).
    bs_track_tile_hist: bool,
    /// Per-band bit-sliced storage (non-empty when allocated in `bs_mode`).
    bs: Vec<super::counting_bs::BitSlicedBand>,
    /// Last frame number recorded into this counter (for exact `heads -> bs` conversion).
    last_recorded_frame: FrameNumber,
}

/// The frames between leading edges that `nine-frames-are-360-ms` weighs
/// against 360 ms. At 24 and 25 frames per second two runs fewer frames
/// apart than this are also the ones less than 334 ms or 360 ms apart, see
/// [`Clock::frames_last`](super::clock::Clock::frames_last).
pub(crate) const PACING_FRAMES: u32 = 9;

/// The runs a pixel over a limit of 6 transitions needs for its verdict
/// under the time between leading edges. With 8 runs in a counting window,
/// each direction has 4 within less than a second, so two of them are less
/// than a third of a second apart. With 7, only the direction of the second
/// newest run is open, whose 3 runs the rings hold.
const PACED_RUNS: usize = 8;

/// The allowances for leading edges far enough apart that a rule set reads
/// leniently, see
/// `docs/adr/0449-the-leading-edge-allowance-is-read-leniently-in-either-direction.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum EdgeAllowance {
    /// Leading edges a time apart.
    Time,
    /// Leading edges a time apart, and a number of frames apart.
    TimeAndFrames,
}

/// How many pixels over the limit stay over it under the lenient readings of
/// the time and of the frames between leading edges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PacedPixels {
    /// Under each combination of [`RunReadings`], in its order, with
    /// `leading_edges_apart` read as a time.
    pub(crate) by_time: [u64; RunReadings::COUNT],
    /// The same with the allowance weighed in frames of the video too: alone,
    /// a pixel leaves the flash area when its runs in both directions are
    /// [`PACING_FRAMES`] apart, and together with the time when those of
    /// either direction are apart by the time or by the frames.
    pub(crate) by_frames: [u64; RunReadings::COUNT],
}

impl PacedPixels {
    fn join(mut self, other: Self) -> Self {
        for (kept, other) in self
            .by_time
            .iter_mut()
            .chain(&mut self.by_frames)
            .zip(other.by_time.iter().chain(&other.by_frames))
        {
            *kept += other;
        }
        self
    }
}

/// The runs at the last ring place of one block of pixels before a frame was
/// recorded. A pixel that starts a run in the frame drops the one here.
#[derive(Clone, Debug)]
struct LeavingRuns {
    block: usize,
    runs: [Run; RING_BLOCK],
}

/// The last ring places of the blocks that had a pixel over the limit before
/// frame `at`, whose counting window starts at `window_from`.
#[derive(Clone, Debug, Default)]
struct LeavingPlaces {
    at: FrameNumber,
    window_from: FrameNumber,
    /// The blocks of each band that has any.
    bands: Vec<(usize, Vec<LeavingRuns>)>,
}

/// What the rings keep about the leading edges of each pixel for the lenient
/// readings of [`EdgeAllowance`]. A flash's leading edge can be its rise or
/// its fall, so those readings accept a pixel whose runs in either direction
/// are far enough apart.
#[derive(Clone, Debug)]
struct LeadingEdges {
    allowance: EdgeAllowance,
    /// Two runs fewer frames apart than this are close.
    frames: u32,
    /// The run each pixel dropped last from the last of its 7 places, written
    /// only while the pixel's block has a pixel over the limit. Any run a
    /// block dropped otherwise was outside the counting window. Empty until
    /// the first such block, and with more than 7 places.
    dropped: Vec<Run>,
    /// Per pixel and direction, in the order of [`Direction::index`], the
    /// older run of the newest close pair, or [`Run::NONE`]. Runs alternate
    /// within a counting window, so a pair found later has the newer older
    /// run: when this run is older than the window, no close pair in its
    /// direction lies within it. Empty with `places`, and without
    /// [`EdgeAllowance::TimeAndFrames`].
    close: Vec<[Run; 2]>,
}

impl LeadingEdges {
    /// Sets up planes of no runs for `pixels`, the one of the dropped runs
    /// only when `keep_dropped`.
    fn empty_planes(&mut self, pixels: usize, keep_dropped: bool) {
        if self.pair_frames().is_some() {
            self.close = vec![[Run::NONE; 2]; pixels];
        }
        self.dropped = vec![Run::NONE; if keep_dropped { pixels } else { 0 }];
    }

    fn new(allowance: EdgeAllowance, frames: u32) -> Self {
        Self {
            allowance,
            frames,
            dropped: Vec::new(),
            close: Vec::new(),
        }
    }

    /// The frames below which two runs are close, when unpacked rings keep
    /// the close pairs.
    fn pair_frames(&self) -> Option<u32> {
        (self.allowance == EdgeAllowance::TimeAndFrames).then_some(self.frames)
    }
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

/// Bit zero is the newest run. Older set bits mark frame offsets
/// from it. Only the oldest retained run can follow a pause.
const PAUSE: u32 = 1 << 31;
const STARTS: u32 = (1 << 26) - 1;
const CONTINUED: u32 = 31 << 26;
const SPILL_BASE: u32 = 24;
const SPILL_LIMIT: u32 = SPILL_BASE + 15;
const SPILL_LOW_MASK: u32 = (1 << SPILL_BASE) - 1;
const SPILL_STARTS: u16 = 0x7fff;
const SPILL_PAUSE: u16 = 1 << 15;

/// Whether the oldest of the runs of `history` in the window, `in_window`,
/// started after a pause. The mark belongs to the oldest run of the history,
/// so it says nothing once that run has left the window.
const fn starts_after_a_pause(history: u32, in_window: u32) -> bool {
    history & PAUSE != 0 && in_window == history & STARTS
}

/// Computes the shifted `spill` word when the previous `spill` word is known to be `0`
/// (zero memory reads on the common non-spilling path).
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "masked strictly to 15-bit SPILL_STARTS"
)]
fn shift_spill_from_zero(old: Run, raw: u32, age: u32) -> u16 {
    if old.0 == 0 || (raw & 1) == 0 || age >= SPILL_LIMIT {
        return 0;
    }
    let raw_starts = raw & STARTS;
    let masked = raw_starts & SPILL_LOW_MASK;
    let new_bits = if age < SPILL_BASE {
        ((masked >> (SPILL_BASE - age)) as u16) & SPILL_STARTS
    } else {
        ((masked.wrapping_shl(age - SPILL_BASE)) as u16) & SPILL_STARTS
    };
    if new_bits == 0 {
        return 0;
    }
    let mut pause_flag = 0_u16;
    if (raw & PAUSE) != 0 && raw_starts != 0 {
        let pos = raw_starts.ilog2() + age;
        if (SPILL_BASE..SPILL_LIMIT).contains(&pos) {
            pause_flag = SPILL_PAUSE;
        }
    }
    new_bits | pause_flag
}

/// Saves the low 15 run-start bits (plus pause flag) of `raw` into `spill` when a same-direction
/// continuation compacts `slot.last` at `age >= 32`, preserving exact historical window queries
/// across `k <= 12` frames (`last_frame - first_window_from <= 38`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "tiny bitmask helper; masked strictly to 15-bit SPILL_STARTS"
)]
fn compact_spill(raw: u32) -> u16 {
    let rs = raw & STARTS;
    let p = if (raw & PAUSE) != 0 && rs != 0 && rs.ilog2() < 15 {
        SPILL_PAUSE
    } else {
        0
    };
    ((rs as u16) & SPILL_STARTS) | p
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "inline cold spill-pause check avoids a call inside record_packed_direct1_block64_spill that clobbers all 9 caller-saved GPRs"
)]
fn shift_spill_pause_slow(old_sp: u16, raw: u32, age: u32, new_bits: u16) -> u16 {
    let old_bits = u64::from(old_sp & SPILL_STARTS);
    let raw_starts = raw & STARTS;
    let mut pause_flag = 0_u16;
    if (old_sp & SPILL_PAUSE) != 0 && old_bits != 0 && (old_bits.ilog2() + age) < 15 {
        pause_flag = SPILL_PAUSE;
    } else if (raw & PAUSE) != 0 && raw_starts != 0 {
        let pos = raw_starts.ilog2() + age;
        if (SPILL_BASE..SPILL_LIMIT).contains(&pos) {
            pause_flag = SPILL_PAUSE;
        }
    }
    new_bits | pause_flag
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "inline rare spill continuation avoids a call inside record_packed_direct1_block64_spill; masked to 15-bit SPILL_STARTS"
)]
fn shift_spill_non_standard(old_sp: u16, old: Run, age: u32) -> u16 {
    if old.0 == 0 || age >= SPILL_LIMIT {
        return 0;
    }
    let old_bits = u64::from(old_sp & SPILL_STARTS);
    if old_bits == 0 || age < SPILL_BASE {
        return 0;
    }
    let new_bits = ((old_bits << (age - SPILL_BASE)) as u16) & SPILL_STARTS;
    if new_bits == 0 {
        return 0;
    }
    let pause_flag = if (old_sp & SPILL_PAUSE) != 0 && (old_bits.ilog2() + age) < SPILL_LIMIT {
        SPILL_PAUSE
    } else {
        0
    };
    new_bits | pause_flag
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "masked strictly to 15-bit SPILL_STARTS"
)]
fn shift_spill(old_sp: u16, old: Run, raw: u32, age: u32) -> u16 {
    if old_sp == 0 {
        return shift_spill_from_zero(old, raw, age);
    }
    if old.0 == 0 || age >= SPILL_LIMIT {
        return 0;
    }
    let old_bits = u64::from(old_sp & SPILL_STARTS);
    if (raw & 1) == 0 {
        // Compacted continuation: `old_sp` holds offsets `0..=14` before `old.frame()`,
        // and `age >= 32 > SPILL_BASE = 24`.
        if old_bits == 0 || age < SPILL_BASE {
            return 0;
        }
        let new_bits = ((old_bits << (age - SPILL_BASE)) as u16) & SPILL_STARTS;
        if new_bits == 0 {
            return 0;
        }
        let pause_flag = if (old_sp & SPILL_PAUSE) != 0 && (old_bits.ilog2() + age) < SPILL_LIMIT {
            SPILL_PAUSE
        } else {
            0
        };
        return new_bits | pause_flag;
    }
    let raw_starts = raw & STARTS;
    let full = (old_bits << SPILL_BASE) | u64::from(raw_starts & SPILL_LOW_MASK);
    let new_bits = ((full.wrapping_shl(age) >> SPILL_BASE) as u16) & SPILL_STARTS;
    if new_bits == 0 {
        return 0;
    }
    let mut pause_flag = 0_u16;
    if (old_sp & SPILL_PAUSE) != 0 && old_bits != 0 && (old_bits.ilog2() + age) < 15 {
        pause_flag = SPILL_PAUSE;
    } else if (raw & PAUSE) != 0 && raw_starts != 0 {
        let pos = raw_starts.ilog2() + age;
        if (SPILL_BASE..SPILL_LIMIT).contains(&pos) {
            pause_flag = SPILL_PAUSE;
        }
    }
    new_bits | pause_flag
}

/// Extracts `in_win_bits` (without pause-frame `ilog2`) for a pixel at historical frame
/// `target_frame <= now` with counting window `[target_wf, target_frame]`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::cast_possible_truncation,
    reason = "hot historical bitmask extraction without pause check; masked to <= 26 bits"
)]
fn starts_in_win_bits_only(
    slot: HeadSlot,
    sp: u16,
    target_frame: FrameNumber,
    target_wf: FrameNumber,
) -> u32 {
    let head_frame = slot.head.frame();
    let raw = slot.last.0;
    if head_frame < target_wf {
        return 0;
    }
    if (raw & 1) == 0 {
        let sp_starts = u32::from(sp & SPILL_STARTS);
        if sp_starts == 0 {
            return 0;
        }
        let a_lo = head_frame.saturating_sub(target_frame);
        if a_lo >= 15 {
            return 0;
        }
        let max_off = (head_frame - a_lo) - target_wf;
        let mask = (1_u32 << (max_off.min(14) + 1)) - 1;
        return (sp_starts >> a_lo) & mask;
    }
    let a_lo = head_frame.saturating_sub(target_frame);
    if a_lo >= SPILL_LIMIT {
        return 0;
    }
    let raw_starts = raw & STARTS;
    let sp_starts = sp & SPILL_STARTS;
    let full: u64 = (u64::from(sp_starts) << SPILL_BASE) | u64::from(raw_starts);
    let shifted = full >> a_lo;
    let max_off = (head_frame - a_lo) - target_wf;
    let mask = (1_u32 << (max_off.min(25) + 1)) - 1;
    (shifted as u32) & mask
}

/// Extracts `(in_win_bits, paused_in_win)` for a pixel at historical frame `target_frame <= now`
/// with counting window `[target_wf, target_frame]` (`target_frame - target_wf <= 25`),
/// given its packed `HeadSlot` and 15-bit+pause `spill` word at `now`.
#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "masked strictly to <= 26 bits"
)]
fn starts_in_win_at_frame(
    slot: HeadSlot,
    sp: u16,
    target_frame: FrameNumber,
    target_wf: FrameNumber,
) -> (u32, bool) {
    let head_frame = slot.head.frame();
    let raw = slot.last.0;
    if head_frame < target_wf {
        return (0, false);
    }
    if (raw & 1) == 0 {
        let sp_starts = u32::from(sp & SPILL_STARTS);
        if sp_starts == 0 {
            return (0, false);
        }
        let a_lo = head_frame.saturating_sub(target_frame);
        if a_lo >= 15 {
            return (0, false);
        }
        let max_off = (head_frame - a_lo) - target_wf;
        let mask = (1_u32 << (max_off.min(14) + 1)) - 1;
        let in_win = (sp_starts >> a_lo) & mask;
        if in_win == 0 {
            return (0, false);
        }
        let mut paused = false;
        if (sp & SPILL_PAUSE) != 0 {
            let pf = head_frame - sp_starts.ilog2();
            if pf >= target_wf && pf <= target_frame {
                paused = true;
            }
        }
        return (in_win, paused);
    }
    let a_lo = head_frame.saturating_sub(target_frame);
    if a_lo >= SPILL_LIMIT {
        return (0, false);
    }
    let raw_starts = raw & STARTS;
    let sp_starts = sp & SPILL_STARTS;
    let full: u64 = (u64::from(sp_starts) << SPILL_BASE) | u64::from(raw_starts);
    let shifted = full >> a_lo;
    let max_off = (head_frame - a_lo) - target_wf;
    let mask = (1_u32 << (max_off.min(25) + 1)) - 1;
    let in_win = (shifted as u32) & mask;
    if in_win == 0 {
        return (0, false);
    }
    let mut paused = false;
    if (raw & PAUSE) != 0 && raw_starts != 0 {
        let pf = head_frame - raw_starts.ilog2();
        if pf >= target_wf && pf <= target_frame {
            paused = true;
        }
    }
    if !paused && (sp & SPILL_PAUSE) != 0 && sp_starts != 0 {
        let pf = head_frame - SPILL_BASE - sp_starts.ilog2();
        if pf >= target_wf && pf <= target_frame {
            paused = true;
        }
    }
    (in_win, paused)
}

#[inline]
fn unpack_close_from_bits(
    newest_frame: FrameNumber,
    newest_dir: usize,
    mut starts: u32,
    paused: bool,
    edge_frames: u32,
) -> [Run; 2] {
    let mut prev_age: [Option<u32>; 2] = [None; 2];
    let mut close = [Run::NONE; 2];
    let mut rank = 0_usize;
    while starts != 0 {
        let age = starts.trailing_zeros();
        let dir = newest_dir ^ (rank & 1);
        if let Some(newer_age) = prev_age[dir]
            && close[dir] == Run::NONE
            && age - newer_age < edge_frames
        {
            let pause = paused && starts.is_power_of_two();
            close[dir] =
                Run(((newest_frame - age) << 2) | u32::from(dir != 0) | (u32::from(pause) << 1));
            if close[0] != Run::NONE && close[1] != Run::NONE {
                break;
            }
        }
        prev_age[dir] = Some(age);
        starts &= starts.wrapping_sub(1);
        rank += 1;
    }
    close
}

/// While the head is live, five spare bits store the elapsed frames
/// to the last transition. Once the head expires no earlier start can
/// matter again. A cleared bit zero then tags an absolute timestamp.
#[inline]
fn last_transition(head: Run, history: Run) -> Run {
    let last = if history.0 & 1 == 0 {
        history.0 >> 1
    } else {
        head.frame() + ((history.0 & CONTINUED) >> 26)
    };
    Run((last << 2) | (head.0 & 1))
}

#[inline]
fn unpack_run(head: Run, history: Run, place: usize) -> Run {
    if history.0 & 1 == 0 {
        return Run::NONE;
    }
    let mut starts = history.0 & STARTS;
    for _ in 0..place {
        starts &= starts.wrapping_sub(1);
    }
    if starts == 0 {
        return Run::NONE;
    }
    let frame = head.frame() - starts.trailing_zeros();
    let dir = (head.0 & 1) ^ u32::from(!place.is_multiple_of(2));
    let pause = history.0 & PAUSE != 0 && starts.is_power_of_two();
    Run((frame << 2) | dir | (u32::from(pause) << 1))
}

#[inline]
const fn ofcom_pigeonhole_close(active_runs: u32, d: u32, ef: u32) -> bool {
    active_runs >= 7
        && d <= (active_runs / 2 - 1) * ef
            + if (active_runs & 1) != 0 && ef >= 2 {
                1
            } else {
                0
            }
}

fn unpack_close(head: Run, history: Run, edge_frames: u32) -> [Run; 2] {
    if history.0 & 1 == 0 {
        return [Run::NONE; 2];
    }
    let mut starts = history.0 & STARTS;
    let marked = history.0 & PAUSE != 0;
    let head_frame = head.frame();
    let head_dir = (head.0 & 1) as usize;
    let mut prev_age: [Option<u32>; 2] = [None; 2];
    let mut close = [Run::NONE; 2];
    let mut rank = 0_usize;
    while starts != 0 {
        let age = starts.trailing_zeros();
        let dir = head_dir ^ (rank & 1);
        if let Some(newer_age) = prev_age[dir]
            && close[dir] == Run::NONE
            && age - newer_age < edge_frames
        {
            let pause = marked && starts.is_power_of_two();
            close[dir] =
                Run(((head_frame - age) << 2) | u32::from(dir != 0) | (u32::from(pause) << 1));
            if close[0] != Run::NONE && close[1] != Run::NONE {
                break;
            }
        }
        prev_age[dir] = Some(age);
        starts &= starts.wrapping_sub(1);
        rank += 1;
    }
    close
}

#[derive(Clone, Copy)]
enum CloseSource<'a> {
    None,
    Plane(&'a [[Run; 2]]),
    Packed { slots: &'a [HeadSlot], frames: u32 },
}

impl CloseSource<'_> {
    #[inline]
    fn get(self, index: usize) -> Option<[Run; 2]> {
        match self {
            Self::None => None,
            Self::Plane(plane) => Some(plane[index]),
            Self::Packed { slots, frames } => {
                let s = slots[index];
                Some(unpack_close(s.head, s.last, frames))
            }
        }
    }

    #[inline]
    fn band_at(self, start: usize, len: usize) -> Self {
        match self {
            Self::None => Self::None,
            Self::Plane(plane) => Self::Plane(&plane[start..start + len]),
            Self::Packed { slots, frames } => Self::Packed {
                slots: &slots[start..start + len],
                frames,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum RunSource<'a> {
    Heads(&'a [HeadSlot]),
    Plane(&'a [Run]),
    Packed { slots: &'a [HeadSlot], place: usize },
}

#[inline]
fn unpack_block_64_const<const PLACE: usize>(
    slots: &[HeadSlot; RING_BLOCK],
    window_from: FrameNumber,
    scratch: &mut [Run; RING_BLOCK],
) {
    let dir_flip = u32::from(!PLACE.is_multiple_of(2));
    let min_packed = window_from << Run::FLAG_BITS;
    let min_bits: u32 = if PLACE < 31 {
        (1_u32 << (PLACE + 1)) - 1
    } else {
        u32::MAX
    };
    for i in 0..RING_BLOCK {
        let head = slots[i].head;
        let hist = slots[i].last.0;
        let mut starts = hist & STARTS;
        if head.0 < min_packed || starts < min_bits || hist & 1 == 0 {
            scratch[i] = Run::NONE;
            continue;
        }
        for _ in 0..PLACE {
            starts &= starts.wrapping_sub(1);
        }
        if starts == 0 {
            scratch[i] = Run::NONE;
            continue;
        }
        let frame = head.frame() - starts.trailing_zeros();
        let dir = (head.0 & 1) ^ dir_flip;
        let pause = hist & PAUSE != 0 && starts.is_power_of_two();
        scratch[i] = Run((frame << 2) | dir | (u32::from(pause) << 1));
    }
}

#[inline]
fn active_mask_64_const<const PLACE: usize>(
    slots: &[HeadSlot; RING_BLOCK],
    window_from: FrameNumber,
) -> (u64, FrameNumber) {
    let mut flags = [0_u8; RING_BLOCK];
    let mut block_min = FrameNumber::MAX;
    let min_packed = window_from << Run::FLAG_BITS;
    let min_bits: u32 = if PLACE < 31 {
        (1_u32 << (PLACE + 1)) - 1
    } else {
        u32::MAX
    };
    for i in 0..RING_BLOCK {
        let head = slots[i].head;
        let hist = slots[i].last.0;
        let mut starts = hist & STARTS;
        if head.0 < min_packed || starts < min_bits || hist & 1 == 0 {
            continue;
        }
        for _ in 0..PLACE {
            starts &= starts.wrapping_sub(1);
        }
        if starts == 0 {
            continue;
        }
        let head_frame = head.frame();
        let age = starts.trailing_zeros();
        if head_frame.saturating_sub(age) < window_from {
            continue;
        }
        let frame = head_frame - age;
        flags[i] = 1;
        block_min = block_min.min(frame);
    }
    (
        super::detection::pack_flags_64(&flags, RING_BLOCK),
        block_min,
    )
}

#[inline]
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "const-unrolled place 0..=6 active-mask kernel; place < 32 fits in u32"
)]
fn packed_active_mask_64(
    slots: &[HeadSlot; RING_BLOCK],
    place: usize,
    window_from: FrameNumber,
) -> u64 {
    let min_packed = window_from << Run::FLAG_BITS;
    let mut flags = [0_u8; RING_BLOCK];
    match place {
        0 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                flags[i] = u8::from(s.head.0 >= min_packed && (s.last.0 & 1) != 0);
            }
        }
        1 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                if s.head.0 >= min_packed && (s.last.0 & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let w = (s.last.0 & STARTS) << (31 - d);
                    flags[i] = u8::from((w & w.wrapping_sub(1)) != 0);
                }
            }
        }
        2 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                if s.head.0 >= min_packed && (s.last.0 & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let mut w = (s.last.0 & STARTS) << (31 - d);
                    w &= w.wrapping_sub(1);
                    flags[i] = u8::from((w & w.wrapping_sub(1)) != 0);
                }
            }
        }
        3 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                let hist = s.last.0;
                if s.head.0 >= min_packed && (hist & STARTS) >= 0x0F && (hist & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let mut w = (hist & STARTS) << (31 - d);
                    w &= w.wrapping_sub(1);
                    w &= w.wrapping_sub(1);
                    w &= w.wrapping_sub(1);
                    flags[i] = u8::from(w != 0);
                }
            }
        }
        4 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                let hist = s.last.0;
                if s.head.0 >= min_packed && (hist & STARTS) >= 0x1F && (hist & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let mut w = (hist & STARTS) << (31 - d);
                    w &= w.wrapping_sub(1);
                    w &= w.wrapping_sub(1);
                    w &= w.wrapping_sub(1);
                    w &= w.wrapping_sub(1);
                    flags[i] = u8::from(w != 0);
                }
            }
        }
        5 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                let hist = s.last.0;
                if s.head.0 >= min_packed && (hist & STARTS) >= 0x3F && (hist & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let mut w = (hist & STARTS) << (31 - d);
                    for _ in 0..5 {
                        w &= w.wrapping_sub(1);
                    }
                    flags[i] = u8::from(w != 0);
                }
            }
        }
        6 => {
            for i in 0..RING_BLOCK {
                let s = slots[i];
                let hist = s.last.0;
                if s.head.0 >= min_packed && (hist & STARTS) >= 0x7F && (hist & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let mut w = (hist & STARTS) << (31 - d);
                    for _ in 0..6 {
                        w &= w.wrapping_sub(1);
                    }
                    flags[i] = u8::from(w != 0);
                }
            }
        }
        _ => {
            let need = place as u32;
            let min_bits = (1_u32 << (need + 1)) - 1;
            for i in 0..RING_BLOCK {
                let s = slots[i];
                let hist = s.last.0;
                if s.head.0 >= min_packed && (hist & STARTS) >= min_bits && (hist & 1) != 0 {
                    let d = (s.head.frame() - window_from).min(31);
                    let active_runs = ((hist & STARTS) << (31 - d)).count_ones();
                    flags[i] = u8::from(active_runs > need);
                }
            }
        }
    }
    super::detection::pack_flags_64(&flags, RING_BLOCK)
}

impl<'a> RunSource<'a> {
    #[inline]
    fn len(self) -> usize {
        match self {
            Self::Heads(slots) | Self::Packed { slots, .. } => slots.len(),
            Self::Plane(plane) => plane.len(),
        }
    }

    #[inline]
    fn get(self, index: usize) -> Run {
        match self {
            Self::Heads(slots) => slots[index].head,
            Self::Plane(plane) => plane[index],
            Self::Packed { slots, place } => {
                let s = slots[index];
                unpack_run(s.head, s.last, place)
            }
        }
    }

    #[inline]
    fn active_mask_64_only(self, offset: usize, window_from: FrameNumber) -> u64 {
        let min_packed = window_from << Run::FLAG_BITS;
        match self {
            Self::Heads(slots) => {
                let s: &[HeadSlot; RING_BLOCK] =
                    slots[offset..offset + RING_BLOCK].try_into().unwrap();
                let mut flags = [0_u8; RING_BLOCK];
                for i in 0..RING_BLOCK {
                    flags[i] = u8::from(s[i].head.0 >= min_packed);
                }
                super::detection::pack_flags_64(&flags, RING_BLOCK)
            }
            Self::Plane(plane) => {
                let p: &[Run; RING_BLOCK] = plane[offset..offset + RING_BLOCK].try_into().unwrap();
                let mut flags = [0_u8; RING_BLOCK];
                for i in 0..RING_BLOCK {
                    flags[i] = u8::from(p[i].0 >= min_packed);
                }
                super::detection::pack_flags_64(&flags, RING_BLOCK)
            }
            Self::Packed { slots, place } => {
                let s: &[HeadSlot; RING_BLOCK] =
                    slots[offset..offset + RING_BLOCK].try_into().unwrap();
                packed_active_mask_64(s, place, window_from)
            }
        }
    }

    #[inline]
    fn band_at(self, start: usize, len: usize) -> Self {
        match self {
            Self::Heads(slots) => Self::Heads(&slots[start..start + len]),
            Self::Plane(plane) => Self::Plane(&plane[start..start + len]),
            Self::Packed { slots, place } => Self::Packed {
                slots: &slots[start..start + len],
                place,
            },
        }
    }

    #[inline]
    fn block_64<'b>(
        self,
        offset: usize,
        window_from: FrameNumber,
        scratch: &'b mut [Run; RING_BLOCK],
    ) -> &'b [Run; RING_BLOCK]
    where
        'a: 'b,
    {
        match self {
            Self::Heads(slots) => {
                let s: &[HeadSlot; RING_BLOCK] = (&slots[offset..offset + RING_BLOCK])
                    .try_into()
                    .expect("64 pixels");
                for i in 0..RING_BLOCK {
                    scratch[i] = s[i].head;
                }
                scratch
            }
            Self::Plane(plane) => (&plane[offset..offset + RING_BLOCK])
                .try_into()
                .expect("64 pixels"),
            Self::Packed { slots, place } => {
                let s: &[HeadSlot; RING_BLOCK] = (&slots[offset..offset + RING_BLOCK])
                    .try_into()
                    .expect("64 pixels");
                match place {
                    3 => unpack_block_64_const::<3>(s, window_from, scratch),
                    6 => unpack_block_64_const::<6>(s, window_from, scratch),
                    10 => unpack_block_64_const::<10>(s, window_from, scratch),
                    _ => {
                        for i in 0..RING_BLOCK {
                            let head = s[i].head;
                            let hist = s[i].last;
                            scratch[i] = if head.frame() >= window_from && hist.0 & 1 != 0 {
                                unpack_run(head, hist, place)
                            } else {
                                Run::NONE
                            };
                        }
                    }
                }
                scratch
            }
        }
    }

    /// Computes the 64-bit active mask (`run.frame() >= window_from`) and minimum active
    /// start frame in one pass, avoiding `Run` repacking in packed mode.
    #[inline]
    fn active_mask_64(
        self,
        offset: usize,
        window_from: FrameNumber,
        min_packed: u32,
    ) -> (u64, FrameNumber) {
        match self {
            Self::Heads(slots) => {
                let block_arr: &[HeadSlot; RING_BLOCK] = (&slots[offset..offset + RING_BLOCK])
                    .try_into()
                    .expect("64 pixels");
                let mask = super::mask_of(block_arr, |slot| slot.head.0 >= min_packed);
                if mask == 0 {
                    return (0, FrameNumber::MAX);
                }
                let mut bits = mask;
                let mut block_min = FrameNumber::MAX;
                while bits != 0 {
                    let i = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    block_min = block_min.min(block_arr[i].head.0);
                }
                (mask, block_min >> Run::FLAG_BITS)
            }
            Self::Plane(plane) => {
                let block_arr: &[Run; RING_BLOCK] = (&plane[offset..offset + RING_BLOCK])
                    .try_into()
                    .expect("64 pixels");
                let mask = super::mask_of(block_arr, |run| run.0 >= min_packed);
                if mask == 0 {
                    return (0, FrameNumber::MAX);
                }
                let mut bits = mask;
                let mut block_min = FrameNumber::MAX;
                while bits != 0 {
                    let i = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    block_min = block_min.min(block_arr[i].0);
                }
                (mask, block_min >> Run::FLAG_BITS)
            }
            Self::Packed { slots, place } => {
                let s: &[HeadSlot; RING_BLOCK] = (&slots[offset..offset + RING_BLOCK])
                    .try_into()
                    .expect("64 pixels");
                match place {
                    3 => active_mask_64_const::<3>(s, window_from),
                    4 => active_mask_64_const::<4>(s, window_from),
                    5 => active_mask_64_const::<5>(s, window_from),
                    6 => active_mask_64_const::<6>(s, window_from),
                    10 => active_mask_64_const::<10>(s, window_from),
                    _ => {
                        let mut flags = [0_u8; RING_BLOCK];
                        let mut block_min = FrameNumber::MAX;
                        for i in 0..RING_BLOCK {
                            let head = s[i].head;
                            let hist = s[i].last;
                            if head.frame() >= window_from && hist.0 & 1 != 0 {
                                let run = unpack_run(head, hist, place);
                                if run.0 >= min_packed {
                                    flags[i] = 1;
                                    block_min = block_min.min(run.frame());
                                }
                            }
                        }
                        (
                            super::detection::pack_flags_64(&flags, RING_BLOCK),
                            block_min,
                        )
                    }
                }
            }
        }
    }

    #[inline]
    fn slice<'b>(
        self,
        offset: usize,
        len: usize,
        window_from: FrameNumber,
        scratch: &'b mut [Run; RING_BLOCK],
    ) -> &'b [Run]
    where
        'a: 'b,
    {
        match self {
            Self::Heads(slots) => {
                let out = &mut scratch[..len];
                for (dst, slot) in out.iter_mut().zip(&slots[offset..offset + len]) {
                    *dst = slot.head;
                }
                out
            }
            Self::Plane(plane) => &plane[offset..offset + len],
            Self::Packed { slots, place } => {
                let out = &mut scratch[..len];
                for (dst, slot) in out.iter_mut().zip(&slots[offset..offset + len]) {
                    *dst = if slot.head.frame() >= window_from && slot.last.0 & 1 != 0 {
                        unpack_run(slot.head, slot.last, place)
                    } else {
                        Run::NONE
                    };
                }
                out
            }
        }
    }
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
        leading_edges: Option<EdgeAllowance>,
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
            iso: None,
            heads: Vec::new(),
            spill: Vec::new(),
            spill_active: Vec::new(),
            spill_valid: true,
            places: Vec::new(),
            direct: 0,
            decoded: Vec::new(),
            decoded_close: std::sync::OnceLock::new(),
            uniform: Vec::new(),
            block_newest: Vec::new(),
            band_newest: Vec::new(),
            band_area_caches: Vec::new(),
            hist_valid: true,
            hist_window_from: 1,
            hist_cap: 64,
            hist_counts: vec![0; (highest + 1) * 64],
            hist_total: vec![0; highest + 1],
            hist_paused_counts: vec![0; 64],
            hist_paused_total: 0,
            band_hist_enabled: false,
            band_hist_counts: Vec::new(),
            band_hist_total: Vec::new(),
            bs_band_active_mask: [0; 11],
            band_coarse_tiles: Vec::new(),
            band_coarse_dirty: Vec::new(),
            band_coarse_tw: 0,
            band_coarse_window: 0,
            merged: false,
            leaving: LeavingPlaces::default(),
            fallen: FallenStarts::default(),
            // Whole-video charts query below-limit counts too. Keep an
            // empty-query shortcut for every retained place, without
            // increasing the per-pixel ring capacity.
            asked: (0..=highest)
                .map(|place| AskedPlace { place, newest: 0 })
                .collect(),
            newest_after_a_pause: 0,
            edges: leading_edges.map(|allowance| LeadingEdges::new(allowance, PACING_FRAMES)),
            bs_mode: false,
            bs_track_tile_hist: false,
            bs: Vec::new(),
            last_recorded_frame: 0,
        }
    }

    /// Opt-in forward `16×16` WCAG tile-histogram tracking on bit-sliced bands.
    /// Returns `true` iff this counter's bit-sliced bands now actively maintain `tile_hist`.
    pub(crate) fn enable_bs_tile_hist(&mut self) -> bool {
        let Ok(width) = usize::try_from(self.width) else {
            return false;
        };
        if !self.is_bitsliced()
            || self.ring != 7
            || !width.is_multiple_of(RING_BLOCK)
            || crate::bands::BAND_ROWS != super::window::COARSE_TILE
        {
            return false;
        }
        self.bs_track_tile_hist = true;
        if self.bs.is_empty() {
            return false;
        }
        if !self.bs[0].has_tile_hist() {
            for b in &mut self.bs {
                b.enable_tile_hist(width);
            }
        }
        true
    }

    /// Returns whether [`Self::enable_or_convert_bitsliced`] will leave this counter in bit-sliced
    /// mode, without mutating the counter.
    pub(crate) fn can_enable_bitsliced(&self) -> bool {
        !self.bs.is_empty()
            || (self.direct == 1
                && self.hist_valid
                && self.spill_valid
                && (self.ring == 7 || self.ring == 11)
                && usize::try_from(self.width).is_ok_and(|w| w.is_multiple_of(RING_BLOCK)))
    }

    /// Enables bit-sliced 64-pixel `u64` storage (`BitSlicedBand`) in compact `direct == 1` mode
    /// on 64-pixel-aligned frames, converting an existing `direct == 1` `heads` allocation losslessly.
    ///
    /// `window_from` is the window of the next frame this counter records. Runs before it leave
    /// the count first. A still stretch records nothing, so the histogram can hold runs that are
    /// older than the ring of the bit slices reaches back, and the frames of a batch would take
    /// their places before they are counted out.
    #[expect(
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "lossless direct-1 heads to bit-sliced conversion; BS_RING_W == 64 fits in u32"
    )]
    pub(crate) fn enable_or_convert_bitsliced(&mut self, bands: &Bands, window_from: FrameNumber) {
        if !self.bs.is_empty() {
            return;
        }
        if self.direct != 1
            || !self.hist_valid
            || !self.spill_valid
            || (self.ring != 7 && self.ring != 11)
            || !usize::try_from(self.width).is_ok_and(|w| w.is_multiple_of(RING_BLOCK))
        {
            return;
        }
        self.advance_hist_window(window_from);
        self.bs_mode = true;
        if self.heads.is_empty() {
            self.ensure_allocated(bands);
            let wf = self.hist_window_from;
            let now = self.last_recorded_frame;
            for b in &mut self.bs {
                b.cur_wf = wf;
                b.last_now = now;
            }
            return;
        }
        let width = usize::try_from(self.width).expect("width fits usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let num_bands = self.pixels.div_ceil(band_pixels);
        let wf = self.hist_window_from;
        let now = self.last_recorded_frame;
        let min_ring_f = now
            .saturating_sub(super::counting_bs::BS_RING_W as u32 - 1)
            .max(1);
        let mut bs_bands: Vec<super::counting_bs::BitSlicedBand> = (0..num_bands)
            .map(|b| {
                let len = band_pixels.min(self.pixels - b * band_pixels);
                let tb = bs_tile_blocks_for_band(width, len);
                let mut band = super::counting_bs::BitSlicedBand::new_tiled(len, tb);
                band.cur_wf = wf;
                band.last_now = now;
                band
            })
            .collect();
        for (b, bs) in bs_bands.iter_mut().enumerate() {
            let b_px0 = b * band_pixels;
            let num_blocks = bs.num_blocks;
            for blk in 0..num_blocks {
                let is_uni = self.uniform[b][blk];
                let blk_px0 = b_px0 + blk * RING_BLOCK;
                let blk_len = RING_BLOCK.min(self.pixels - blk_px0);
                let has_sp = !self.spill.is_empty() && self.spill_active[b][blk] != 0;
                for bit in 0..blk_len {
                    let p = if is_uni { blk_px0 } else { blk_px0 + bit };
                    let slot = self.heads[p];
                    if slot.head == Run::NONE {
                        continue;
                    }
                    let hf = slot.head.frame();
                    let bit_m = 1_u64 << bit;
                    let core = &mut bs.core[blk];
                    core.has_dir |= bit_m;
                    if (slot.head.0 & 1) != 0 {
                        core.last_dir |= bit_m;
                    }
                    let last_tr_f = last_transition(slot.head, slot.last).frame();
                    if bs.band_epoch == 0 {
                        bs.band_epoch = wf;
                    }
                    if last_tr_f >= bs.band_epoch {
                        let off = (last_tr_f - bs.band_epoch + 1).min(63);
                        super::counting_bs::set_const_u6(&mut core.last_tr_off, bit_m, off);
                    }
                    let raw = slot.last.0;
                    let sp = if has_sp { self.spill[p] } else { 0 };
                    let raw_starts = if (raw & 1) != 0 { raw & STARTS } else { 0 };
                    let sp_starts = u64::from(sp & SPILL_STARTS);
                    let mut full: u64 = if (raw & 1) != 0 {
                        (sp_starts << SPILL_BASE) | u64::from(raw_starts)
                    } else {
                        sp_starts
                    };
                    while full != 0 {
                        let age = full.trailing_zeros();
                        full &= full - 1;
                        let t = hf.saturating_sub(age);
                        if t >= min_ring_f && t <= now {
                            let prev = bs.starts_at(t, blk);
                            bs.store_starts(t, blk, prev | bit_m);
                            if t >= wf {
                                super::counting_bs::inc_u6(&mut bs.core[blk].cnt, bit_m);
                            }
                        }
                    }
                    let pause_f = if (raw & 1) != 0 && (raw & PAUSE) != 0 && raw_starts != 0 {
                        Some(hf - raw_starts.ilog2())
                    } else if (sp & SPILL_PAUSE) != 0 && sp_starts != 0 {
                        if (raw & 1) != 0 {
                            Some(hf - SPILL_BASE - sp_starts.ilog2())
                        } else {
                            Some(hf - sp_starts.ilog2())
                        }
                    } else {
                        None
                    };
                    if let Some(pf) = pause_f
                        && pf >= min_ring_f
                    {
                        bs.core[blk].blk_newest_pause = bs.core[blk].blk_newest_pause.max(pf);
                        bs.band_newest_pause = bs.band_newest_pause.max(pf);
                        bs.core[blk].pause_any |= bit_m;
                        if bs.pause_blocks.is_empty() {
                            bs.pause_blocks = vec![[0_u64; 6]; num_blocks];
                        }
                        let ep = bs.band_epoch;
                        if ep != 0 && pf >= ep {
                            let p_off = (pf - ep + 1).min(63);
                            super::counting_bs::set_const_u6(
                                &mut bs.pause_blocks[blk],
                                bit_m,
                                p_off,
                            );
                        }
                    }
                }
            }
        }
        if self.bs_track_tile_hist
            && self.ring == 7
            && crate::bands::BAND_ROWS == super::window::COARSE_TILE
        {
            for b in &mut bs_bands {
                b.enable_tile_hist(width);
            }
        }
        self.bs = bs_bands;
        self.heads = Vec::new();
        self.spill = Vec::new();
        self.spill_active = Vec::new();
        self.uniform = Vec::new();
        self.block_newest.clear();
        self.band_newest = vec![vec![0; self.ring]; num_bands];
        self.band_hist_total = vec![0_u32; num_bands * self.ring];
        self.bs_band_active_mask = [0; 11];
        self.recompute_bs_hist_totals(None);
    }

    /// Whether the ring of the bit slices still holds every counted run when frames up to
    /// `last_frame` take their places in it.
    pub(crate) fn bit_slices_reach(&self, last_frame: FrameNumber) -> bool {
        self.hist_total.first().is_none_or(|&runs| runs == 0)
            || self.bs.iter().all(|band| {
                (last_frame.saturating_sub(band.cur_wf) as usize) < super::counting_bs::BS_RING_W
            })
    }

    /// Recomputes exact `band_hist_total`, `hist_total`, `band_newest`, and `asked.newest`
    /// directly from bit-sliced `cnt` (resolving attached blocks from `parent` for twin children).
    pub(crate) fn recompute_bs_hist_totals(&mut self, parent: Option<(&Self, &[Vec<u64>])>) {
        if self.bs.is_empty() {
            return;
        }
        if let Some((p, _)) = parent {
            self.last_recorded_frame = self.last_recorded_frame.max(p.last_recorded_frame);
            for (dst, src) in self.bs.iter_mut().zip(&p.bs) {
                dst.cur_wf = src.cur_wf;
                dst.last_now = src.last_now;
            }
        }
        let ring = self.ring;
        let num_bands = self.bs.len();
        let now = self.last_recorded_frame;
        self.band_hist_total.resize(num_bands * ring, 0);
        self.band_hist_total.fill(0);
        self.bs_band_active_mask = [0; 11];
        self.hist_total.fill(0);
        for (b, bs) in self.bs.iter().enumerate() {
            let bt_base = b * ring;
            for blk in 0..bs.num_blocks {
                let src = match parent {
                    Some((p, det)) if (det[b][blk >> 6] >> (blk & 63)) & 1 == 0 => &p.bs[b],
                    _ => bs,
                };
                let c = &src.core[blk].cnt;
                let any = c[0] | c[1] | c[2] | c[3] | c[4] | c[5];
                if any == 0 {
                    continue;
                }
                for p in 0..ring {
                    let m = super::counting_bs::cnt_ge_mask(c, p + 1);
                    if m != 0 {
                        let cnt = m.count_ones();
                        self.band_hist_total[bt_base + p] += cnt;
                        self.hist_total[p] += u64::from(cnt);
                    }
                }
            }
            for p in 0..ring {
                if self.band_hist_total[bt_base + p] > 0 {
                    if b < 128 && p < 11 {
                        self.bs_band_active_mask[p] |= 1_u128 << b;
                    }
                    if now > 0 {
                        self.band_newest[b][p] = self.band_newest[b][p].max(now);
                        self.asked[p].newest = self.asked[p].newest.max(now);
                    }
                }
            }
        }
    }

    /// Whether this counter is configured for or actively using bit-sliced `BitSlicedBand` storage.
    pub(crate) fn is_bitsliced(&self) -> bool {
        self.bs_mode || !self.bs.is_empty()
    }

    /// Losslessly converts an active bit-sliced counter into unpacked `direct == 0` storage
    /// so legacy single-frame or end-of-stream paths can read `heads`/`places`/`edges.close`.
    pub(crate) fn materialize_from_bs(&mut self) {
        self.materialize_from_bs_in(None);
    }

    /// Parallel-capable variant of [`Self::materialize_from_bs`]: unpacks all bands concurrently
    /// when `bands` is provided.
    pub(crate) fn materialize_from_bs_in(&mut self, bands: Option<&Bands>) {
        if self.bs.is_empty() {
            self.bs_mode = false;
            return;
        }
        self.save_bit_sliced_starts();
        self.fallen = FallenStarts::of_bit_slices(&self.bs, self.ring);
        let num_bands = self.bs.len();
        let width = usize::try_from(self.width).expect("width fits usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let edge_frames = self.edges.as_ref().and_then(LeadingEdges::pair_frames);
        let ring = self.ring;
        let from = self.bs[0].cur_wf;
        let keep_dropped = self.has_over_limit_to_drop(from);
        self.heads = vec![HeadSlot::NONE; self.pixels];
        self.places = (0..ring)
            .map(|place| {
                if place > 0 {
                    vec![Run::NONE; self.pixels]
                } else {
                    Vec::new()
                }
            })
            .collect();
        if let Some(edges) = &mut self.edges {
            edges.empty_planes(self.pixels, keep_dropped);
        }
        let blocks = self.bs.iter().map(|band| band.num_blocks);
        self.uniform = blocks.map(|blocks| vec![false; blocks]).collect();
        self.block_newest = (0..num_bands)
            .map(|b| {
                let n = self.bs[b].num_blocks;
                let mut bn = vec![0; n * ring];
                for p in 0..ring {
                    let v = self.band_newest[b][p];
                    bn[p * n..(p + 1) * n].fill(v);
                }
                bn
            })
            .collect();
        let (close, dropped): (&mut [[Run; 2]], &mut [Run]) = match &mut self.edges {
            Some(edges) => (&mut edges.close, &mut edges.dropped),
            None => (&mut [], &mut []),
        };
        let close_chunks = close.chunks_mut(band_pixels).map(Some);
        let mut place_iters: Vec<Vec<&mut [Run]>> = self
            .places
            .iter_mut()
            .map(|v| {
                if v.is_empty() {
                    Vec::new()
                } else {
                    v.chunks_mut(band_pixels).collect()
                }
            })
            .collect();
        let mut band_places: Vec<Vec<&mut [Run]>> =
            (0..num_bands).map(|_| Vec::with_capacity(ring)).collect();
        for p_chunks in &mut place_iters {
            if p_chunks.is_empty() {
                for bp in &mut band_places {
                    bp.push(&mut []);
                }
            } else {
                for (bp, ch) in band_places.iter_mut().zip(p_chunks.drain(..)) {
                    bp.push(ch);
                }
            }
        }
        // The run after the last place, which no ring of 7 places keeps.
        for (places, dropped) in band_places.iter_mut().zip(dropped.chunks_mut(band_pixels)) {
            places.push(dropped);
        }
        let unpacked = ring + usize::from(keep_dropped);
        let jobs: Vec<_> = self
            .bs
            .iter()
            .zip(self.heads.chunks_mut(band_pixels))
            .zip(band_places)
            .zip(close_chunks.chain(core::iter::repeat_with(|| None)))
            .map(|(((bs_band, h), pl), cl)| (bs_band, h, pl, cl))
            .collect();
        if let Some(bands) = bands {
            bands.run(jobs, |(bs_band, h, mut pl, cl)| {
                bs_band.unpack_to_dense(unpacked, edge_frames, h, &mut pl, cl);
            });
        } else {
            for (bs_band, h, mut pl, cl) in jobs {
                bs_band.unpack_to_dense(unpacked, edge_frames, h, &mut pl, cl);
            }
        }
        self.forget_decoded();
        self.spill.clear();
        self.spill_active.clear();
        self.spill_valid = false;
        self.hist_valid = false;
        self.direct = 0;
        self.bs.clear();
        self.bs_mode = false;
        self.bs_track_tile_hist = false;
    }

    /// Forgets the planes that were unpacked for reading, which the starts no longer match.
    fn forget_decoded(&mut self) {
        for cache in &mut self.decoded {
            cache.take();
        }
        self.decoded_close.take();
    }

    pub(crate) fn compact(mut self, _limits: &[u32], _local: bool) -> Self {
        if (3..=16).contains(&self.ring) {
            self.direct = 1;
            self.decoded = vec![std::sync::OnceLock::new(); self.ring];
        }
        self
    }

    /// The runs `pixel` has since the frame `from`, newest first, and how many of them are kept
    /// at most. Each has its first frame and whether it started after a pause, where the layout
    /// says so for each run. A block that is not in `detached` of a counter with a `parent` has
    /// its runs there.
    #[cfg(test)]
    pub(crate) fn runs_since(
        &self,
        pixel: usize,
        from: FrameNumber,
        parent: Option<(&Self, &[Vec<u64>])>,
    ) -> (Vec<(FrameNumber, Option<bool>)>, usize) {
        let band_pixels = self.width as usize * crate::bands::BAND_ROWS;
        let (band, in_band) = (pixel / band_pixels, pixel % band_pixels);
        let block = in_band / RING_BLOCK;
        let shares = |detached: &[Vec<u64>]| (detached[band][block >> 6] >> (block & 63)) & 1 == 0;
        let of = match parent {
            Some((parent, detached)) if shares(detached) => parent,
            _ => self,
        };
        if let Some(bits) = of.bs.get(band) {
            let mask = 1_u64 << (in_band % RING_BLOCK);
            let runs = (from..=bits.last_now)
                .rev()
                .filter(|&frame| bits.starts_at(frame, block) & mask != 0)
                .take(self.ring);
            return (runs.map(|frame| (frame, None)).collect(), self.ring);
        }
        if of.heads.is_empty() {
            return (Vec::new(), self.ring);
        }
        let pixel = of.representative(pixel);
        let run = |place| {
            if place < of.ring {
                of.run_at(pixel, place)
            } else {
                let slot = of.heads[pixel];
                unpack_run(slot.head, slot.last, place)
            }
        };
        let runs = (0..self.ring)
            .map(run)
            .take_while(|&run| run != Run::NONE && run.frame() >= from)
            .map(|run| (run.frame(), Some(run.started_after_a_pause())));
        (runs.collect(), self.ring)
    }

    /// What the kept histograms say that a recount of the runs doesn't, or nothing when the
    /// counter keeps none any more. A block that is not in `detached` of a counter with a
    /// `parent` has its runs there.
    #[cfg(test)]
    #[expect(
        clippy::too_many_lines,
        reason = "one recount in every layout of the rings, held against each histogram"
    )]
    pub(crate) fn histogram_error(&self, parent: Option<(&Self, &[Vec<u64>])>) -> Option<String> {
        if !self.hist_valid {
            return None;
        }
        let from = self.hist_window_from;
        let band_pixels = self.width as usize * crate::bands::BAND_ROWS;
        let num_bands = self.pixels.div_ceil(band_pixels);
        let ring = self.ring;
        let newest = parent.map_or(0, |(parent, _)| parent.last_recorded_frame);
        let newest = newest.max(self.last_recorded_frame).max(from);
        let span = (newest - from) as usize + 1;
        let mut starts = vec![0_u64; num_bands * ring * span];
        let mut totals = vec![0_u64; num_bands * ring];
        let mut paused = 0_u64;
        for pixel in 0..self.pixels {
            let (band, in_band) = (pixel / band_pixels, pixel % band_pixels);
            let block = in_band / RING_BLOCK;
            let of = match parent {
                Some((parent, detached))
                    if (detached[band][block >> 6] >> (block & 63)) & 1 == 0 =>
                {
                    parent
                }
                _ => self,
            };
            if let Some(bits) = of.bs.get(band) {
                let mask = 1_u64 << (in_band % RING_BLOCK);
                let runs = (from..=bits.last_now)
                    .filter(|&frame| bits.starts_at(frame, block) & mask != 0)
                    .count();
                for total in &mut totals[band * ring..][..runs.min(ring)] {
                    *total += 1;
                }
                let marked = bits.paused_in_win_mask(block, bits.last_now, from);
                paused += u64::from(marked & mask != 0);
                continue;
            }
            if of.heads.is_empty() {
                continue;
            }
            let pixel = of.representative(pixel);
            for place in 0..ring {
                let run = if place < of.ring {
                    of.run_at(pixel, place)
                } else {
                    let slot = of.heads[pixel];
                    unpack_run(slot.head, slot.last, place)
                };
                if run == Run::NONE || run.frame() < from {
                    break;
                }
                starts[(band * ring + place) * span + (run.frame() - from) as usize] += 1;
                totals[band * ring + place] += 1;
                paused += u64::from(run.started_after_a_pause());
            }
        }
        for place in 0..ring {
            let total: u64 = (0..num_bands).map(|band| totals[band * ring + place]).sum();
            if self.hist_total[place] != total {
                return Some(format!(
                    "place {place}: total {} for {total} pixels",
                    self.hist_total[place]
                ));
            }
        }
        if !self.band_hist_total.is_empty() {
            for (at, &total) in totals.iter().enumerate() {
                if u64::from(self.band_hist_total[at]) != total {
                    return Some(format!(
                        "band {} place {}: total {} for {total} pixels",
                        at / ring,
                        at % ring,
                        self.band_hist_total[at]
                    ));
                }
            }
        }
        if self.hist_paused_total < paused {
            return Some(format!(
                "{} runs after a pause for {paused}",
                self.hist_paused_total
            ));
        }
        if !self.bs.is_empty() || parent.is_some_and(|(parent, _)| !parent.bs.is_empty()) {
            return None;
        }
        let mask = self.hist_cap - 1;
        for age in 0..span {
            let slot = (from as usize + age) & mask;
            for place in 0..ring {
                let of_band = |band: usize| starts[(band * ring + place) * span + age];
                let count: u64 = (0..num_bands).map(of_band).sum();
                let kept = self.hist_counts[place * self.hist_cap + slot];
                if kept != count {
                    let frame = from as usize + age;
                    return Some(format!(
                        "place {place} frame {frame}: {kept} for {count} pixels"
                    ));
                }
                if self.band_hist_counts.is_empty() {
                    continue;
                }
                for band in 0..num_bands {
                    let at = (band * ring + place) * self.hist_cap + slot;
                    if u64::from(self.band_hist_counts[at]) != of_band(band) {
                        return Some(format!(
                            "band {band} place {place} age {age}: {} for {} pixels",
                            self.band_hist_counts[at],
                            of_band(band)
                        ));
                    }
                }
            }
        }
        None
    }

    fn is_direct(&self, place: usize) -> bool {
        self.direct == 0 || (self.direct & (1 << place)) != 0
    }

    fn run_source(&self, place: usize) -> RunSource<'_> {
        if place == 0 {
            RunSource::Heads(&self.heads)
        } else if self.is_direct(place) {
            RunSource::Plane(&self.places[place])
        } else {
            RunSource::Packed {
                slots: &self.heads,
                place,
            }
        }
    }

    fn close_source(&self) -> CloseSource<'_> {
        let Some(edges) = self.edges.as_ref() else {
            return CloseSource::None;
        };
        if self.direct == 0 {
            if edges.pair_frames().is_some() {
                CloseSource::Plane(&edges.close)
            } else {
                CloseSource::None
            }
        } else {
            CloseSource::Packed {
                slots: &self.heads,
                frames: edges.frames,
            }
        }
    }

    /// Usually only the head and the requested area limits need planes.
    /// A caller scanning any other place gets that plane on demand.
    #[cfg(test)]
    fn plane_for(&self, place: usize) -> &[Run] {
        if place == 0 {
            return self.decoded[0]
                .get_or_init(|| self.heads.iter().map(|slot| slot.head).collect())
                .as_slice();
        }
        if self.is_direct(place) {
            return &self.places[place];
        }
        self.decoded[place]
            .get_or_init(|| {
                self.heads
                    .iter()
                    .map(|slot| unpack_run(slot.head, slot.last, place))
                    .collect()
            })
            .as_slice()
    }

    fn run_at(&self, pixel: usize, place: usize) -> Run {
        if place == 0 {
            self.heads[pixel].head
        } else if self.is_direct(place) {
            self.places[place][pixel]
        } else {
            let slot = self.heads[pixel];
            unpack_run(slot.head, slot.last, place)
        }
    }

    #[cfg(test)]
    fn close_plane(&self) -> Option<&[[Run; 2]]> {
        let edges = self.edges.as_ref()?;
        if self.direct == 0 {
            return Some(&edges.close);
        }
        Some(
            self.decoded_close
                .get_or_init(|| {
                    let frames = edges.frames;
                    self.heads
                        .iter()
                        .map(|slot| unpack_close(slot.head, slot.last, frames))
                        .collect()
                })
                .as_slice(),
        )
    }

    fn prepare_history(
        &mut self,
        span: usize,
        keep: FrameNumber,
        from: FrameNumber,
        merging: bool,
    ) {
        if !self.bs.is_empty() {
            self.materialize_from_bs();
            return;
        }
        for cache in &mut self.decoded {
            cache.take();
        }
        if self.direct == 0 {
            return;
        }
        self.decoded_close.take();
        if (1..=26).contains(&span) && keep == from && !merging {
            return;
        }
        self.save_packed_starts(from);
        self.fallen = self.fallen_from_packed(from);
        // Rebuild older places and close leading-edge pairs once when variable timestamps
        // exceed the bit window, or a merge or edge rule needs a wider history.
        for place in (1..self.ring).rev() {
            if !self.is_direct(place) {
                self.places[place].resize(self.pixels, Run::NONE);
                for (dst, slot) in self.places[place].iter_mut().zip(&self.heads) {
                    *dst = unpack_run(slot.head, slot.last, place);
                }
            }
        }
        let keep_dropped = self.has_over_limit_to_drop(from);
        let last_place = self.ring - 1;
        if let Some(edges) = &mut self.edges {
            if let Some(frames) = edges.pair_frames() {
                edges.close.resize(self.pixels, [Run::NONE; 2]);
                for (dst, slot) in edges.close.iter_mut().zip(&self.heads) {
                    *dst = unpack_close(slot.head, slot.last, frames);
                }
            }
            if keep_dropped {
                edges.dropped = self
                    .heads
                    .iter()
                    .map(|slot| unpack_run(slot.head, slot.last, last_place + 1))
                    .collect();
                let band_pixels =
                    usize::try_from(self.width).expect("a width fits") * crate::bands::BAND_ROWS;
                for (dropped, uniform) in edges.dropped.chunks_mut(band_pixels).zip(&self.uniform) {
                    for (block, _) in dropped
                        .chunks_mut(RING_BLOCK)
                        .zip(uniform)
                        .filter(|&(_, &uniform)| uniform)
                    {
                        let run = block[0];
                        block.fill(run);
                    }
                }
            }
        }
        for slot in &mut self.heads {
            slot.last = last_transition(slot.head, slot.last);
        }
        self.spill.clear();
        self.spill_active.clear();
        self.spill_valid = false;
        self.direct = 0;
    }

    /// Whether some pixel may be over the limit in the counting window from
    /// `window_from` on while the rings have no place for its eighth run.
    fn has_over_limit_to_drop(&self, window_from: FrameNumber) -> bool {
        self.edges.is_some()
            && self.ring < PACED_RUNS
            && self.asked[self.ring - 1].newest >= window_from
    }

    /// Looks at the last place of every block with a pixel over the limit
    /// before frame `now` is recorded, because a run that starts there drops
    /// the run at that place. Does nothing while no pixel is over the limit.
    fn watch_the_last_place(&mut self, now: FrameNumber, window_from: FrameNumber, bands: &Bands) {
        if self.direct != 0 {
            return;
        }
        self.settle_the_last_place(bands);
        self.fallen.expire(window_from);
        let last = self.ring - 1;
        if self.asked[last].newest < window_from {
            return;
        }
        let jobs: Vec<_> = bands
            .of(&self.places[last])
            .zip(&self.uniform)
            .zip(&self.block_newest)
            .enumerate()
            .filter(|&(band, _)| self.band_newest[band][last] >= window_from)
            .collect();
        let leaving = bands.run(jobs, |(band, ((runs, uniform), newest))| {
            let newest = &newest[last * uniform.len()..][..uniform.len()];
            let blocks = runs
                .chunks(RING_BLOCK)
                .zip(uniform)
                .zip(newest)
                .enumerate()
                .filter(|&(_, (_, &newest))| newest >= window_from)
                .map(|(block, ((runs, &uniform), _))| {
                    let mut kept = [runs[0]; RING_BLOCK];
                    if !uniform {
                        kept[..runs.len()].copy_from_slice(runs);
                    }
                    LeavingRuns { block, runs: kept }
                })
                .collect();
            (band, blocks)
        });
        self.leaving = LeavingPlaces {
            at: now,
            window_from,
            bands: leaving,
        };
    }

    /// Writes down the runs that pixels dropped in the frame
    /// [`Self::watch_the_last_place`] looked at: the last one of each pixel
    /// where the leading edges need it, and the starts inside the counting
    /// window for the tally.
    pub(crate) fn settle_the_last_place(&mut self, bands: &Bands) {
        let LeavingPlaces {
            at,
            window_from,
            bands: leaving,
        } = core::mem::take(&mut self.leaving);
        if leaving.is_empty() {
            return;
        }
        let paced = self.ring < PACED_RUNS;
        let mut dropped = self.edges.as_mut().filter(|_| paced).map(|edges| {
            edges.dropped.resize(self.pixels, Run::NONE);
            bands.of_mut(&mut edges.dropped)
        });
        let mut leaving = leaving.into_iter().peekable();
        let jobs: Vec<_> = self
            .fallen
            .bands_mut(self.uniform.len())
            .zip(bands.of(&self.heads))
            .zip(bands.of(&self.places[self.ring - 1]))
            .zip(&self.uniform)
            .enumerate()
            .filter_map(|(band, rest)| {
                let dropped = dropped.as_mut().and_then(Iterator::next);
                leaving
                    .next_if(|&(of, _)| of == band)
                    .map(|(_, blocks)| (blocks, dropped, rest))
            })
            .collect();
        bands.run(
            jobs,
            |(blocks, mut dropped, (((fallen, heads), last), uniform))| {
                for LeavingRuns { block, runs } in blocks {
                    let first = block * RING_BLOCK;
                    let end = (first + RING_BLOCK).min(heads.len());
                    let (heads, last) = (&heads[first..end], &last[first..end]);
                    // The pixels of a uniform block share the runs of its first.
                    let of = |pixel: usize| if uniform[block] { 0 } else { pixel };
                    if let Some(dropped) = &mut dropped {
                        for (pixel, dropped) in dropped[first..end].iter_mut().enumerate() {
                            if heads[of(pixel)].head.frame() == at {
                                *dropped = runs[pixel];
                            }
                        }
                    }
                    // A run that merges leaves the last place alone.
                    let left = |&(pixel, run): &(usize, Run)| {
                        run.frame() >= window_from && last[of(pixel)] != run
                    };
                    let left = runs[..end - first].iter().copied().enumerate().filter(left);
                    fallen.add(
                        uniform.len(),
                        block,
                        left.map(|(pixel, run)| (pixel, run.frame())),
                    );
                }
            },
        );
    }

    /// The eighth newest run of `pixel`, or an older one or none when it is
    /// outside the counting window.
    fn eighth_run(&self, pixel: usize) -> Run {
        let place = PACED_RUNS - 1;
        if self.direct != 0 || self.ring > place {
            return self.run_at(pixel, place);
        }
        self.edges
            .as_ref()
            .and_then(|edges| edges.dropped.get(pixel))
            .copied()
            .unwrap_or(Run::NONE)
    }

    /// Whether the rings hold the runs of a counting window as bits, so that
    /// [`Self::flash_area`] answers for leading edges less than
    /// [`PACING_FRAMES`] apart.
    pub(crate) fn is_packed(&self) -> bool {
        self.direct != 0
    }

    /// How many of the pixels with 7 runs or more from `window_from` on stay
    /// over the limit under the lenient readings of [`EdgeAllowance`].
    /// `closest` holds, for each frame from `window_from` on, the oldest
    /// frame less than the time between leading edges before it.
    pub(crate) fn paced_pixels(
        &mut self,
        window_from: FrameNumber,
        closest: &[FrameNumber],
        bands: &Bands,
    ) -> PacedPixels {
        self.materialize_from_bs_in(Some(bands));
        self.settle_the_last_place(bands);
        let last = PACED_RUNS - 2;
        if self.heads.is_empty() || self.asked[last].newest < window_from {
            return PacedPixels::default();
        }
        let this = &*self;
        let band_pixels =
            usize::try_from(self.width).expect("a width fits") * crate::bands::BAND_ROWS;
        let jobs: Vec<_> = bands
            .of(&self.heads)
            .enumerate()
            .filter(|&(band, _)| self.band_newest[band][last] >= window_from)
            .map(|(band, heads)| (band, heads.len()))
            .collect();
        bands
            .run(jobs, |(band, len)| {
                let uniform = &this.uniform[band];
                let newest = &this.block_newest[band][last * uniform.len()..][..uniform.len()];
                let mut kept = PacedPixels::default();
                for (block, &uniform) in uniform.iter().enumerate() {
                    if newest[block] < window_from {
                        continue;
                    }
                    let first = band * band_pixels + block * RING_BLOCK;
                    let pixels = RING_BLOCK.min(len - block * RING_BLOCK);
                    // The pixels of a uniform block share the runs of its first.
                    let (looked_at, weight) = if uniform { (1, pixels) } else { (pixels, 1) };
                    for pixel in first..first + looked_at {
                        this.count_paced(pixel, weight as u64, window_from, closest, &mut kept);
                    }
                }
                kept
            })
            .into_iter()
            .fold(PacedPixels::default(), PacedPixels::join)
    }

    /// Adds `weight` pixels with the runs of `pixel` to each count of `kept`
    /// under whose readings they are over the limit.
    fn count_paced(
        &self,
        pixel: usize,
        weight: u64,
        window_from: FrameNumber,
        closest: &[FrameNumber],
        kept: &mut PacedPixels,
    ) {
        let seventh = self.run_at(pixel, PACED_RUNS - 2);
        if seventh.frame() < window_from {
            return;
        }
        // A run that started after a pause is the oldest of its counting
        // window, and under the lenient reading of the direction it is none.
        let without_pause = !seventh.started_after_a_pause();
        let close = |older: Run, newer: Run| {
            older.frame() >= closest[(newer.frame() - window_from) as usize]
        };
        let [second, fourth, sixth] = [1, 3, 5].map(|place| self.run_at(pixel, place));
        let eighth = self.eighth_run(pixel);
        let has_eighth = eighth.frame() >= window_from;
        // The 4 runs in the direction of the newest one always hold a close
        // pair, and so do the 4 in the other direction with an eighth run.
        let newer_close = close(fourth, second) || close(sixth, fourth);
        let time = newer_close || has_eighth;
        let time_without_pause =
            without_pause && (newer_close || (has_eighth && !eighth.started_after_a_pause()));
        let add = |under: &mut [u64; RunReadings::COUNT], over: [bool; RunReadings::COUNT]| {
            for (under, over) in under.iter_mut().zip(over) {
                *under += if over { weight } else { 0 };
            }
        };
        add(
            &mut kept.by_time,
            [true, without_pause, time, time_without_pause],
        );
        let Some(pairs) = self.close_source().get(pixel) else {
            return;
        };
        let [rising, falling] = pairs.map(|older| older.frame() >= window_from);
        let [rising_counts, falling_counts] = [
            rising && !pairs[0].started_after_a_pause(),
            falling && !pairs[1].started_after_a_pause(),
        ];
        add(
            &mut kept.by_frames,
            [
                rising || falling,
                without_pause && (rising_counts || falling_counts),
                time && rising && falling,
                time_without_pause && rising_counts && falling_counts,
            ],
        );
    }

    /// The same rings, which keep the pairs of runs of one direction less
    /// than `frames` frames apart, when given.
    #[cfg(test)]
    pub(crate) fn with_pair_frames(mut self, frames: Option<u32>) -> Self {
        self.edges = frames.map(|frames| LeadingEdges::new(EdgeAllowance::TimeAndFrames, frames));
        self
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

    /// Releases heavy per-pixel run-ring storage once no more frames will be counted on this
    /// stage, while preserving `self.merged` for [`Self::has_merged`].
    pub(crate) fn release_pass1_buffers(&mut self) {
        self.iso = None;
        self.leaving = LeavingPlaces::default();
        self.fallen = FallenStarts::default();
        self.heads = Vec::new();
        self.spill = Vec::new();
        self.spill_active = Vec::new();
        self.places = Vec::new();
        self.decoded = Vec::new();
        self.decoded_close = std::sync::OnceLock::new();
        self.uniform = Vec::new();
        self.block_newest = Vec::new();
        self.band_newest = Vec::new();
        self.band_area_caches = Vec::new();
        self.hist_counts = Vec::new();
        self.hist_total = Vec::new();
        self.hist_paused_counts = Vec::new();
        self.band_hist_counts = Vec::new();
        self.band_hist_total = Vec::new();
        self.band_coarse_tiles = Vec::new();
        self.band_coarse_dirty = Vec::new();
        self.edges = None;
        self.bs = Vec::new();
        self.bs_track_tile_hist = false;
    }

    /// Advances the per-place frame histogram to `window_from`, retiring expired
    /// frames from `hist_total` in `O(expired_frames * ring)`.
    fn advance_hist_window(&mut self, window_from: FrameNumber) {
        if !self.hist_valid || window_from <= self.hist_window_from {
            return;
        }
        let mask = self.hist_cap - 1;
        let step = window_from - self.hist_window_from;
        let has_band_hist = self.band_hist_enabled && !self.band_hist_counts.is_empty();
        let num_bands = self.band_newest.len();
        if usize::try_from(step).unwrap_or(usize::MAX) >= self.hist_cap {
            self.hist_counts.fill(0);
            self.hist_total.fill(0);
            self.hist_paused_counts.fill(0);
            self.hist_paused_total = 0;
            if has_band_hist {
                self.band_hist_counts.fill(0);
                self.band_hist_total.fill(0);
                self.band_coarse_dirty.fill(true);
            }
        } else {
            for f in self.hist_window_from..window_from {
                let slot = (f as usize) & mask;
                for place in 0..self.ring {
                    let idx = place * self.hist_cap + slot;
                    let expired = core::mem::take(&mut self.hist_counts[idx]);
                    self.hist_total[place] -= expired;
                }
                let p_exp = core::mem::take(&mut self.hist_paused_counts[slot]);
                if self.hist_paused_total != u64::MAX {
                    self.hist_paused_total = self.hist_paused_total.saturating_sub(p_exp);
                }
            }
            if self.newest_after_a_pause < window_from {
                self.hist_paused_total = 0;
            }
            if has_band_hist {
                let stride = self.hist_cap;
                let ring = self.ring;
                let track_coarse = !self.band_coarse_dirty.is_empty()
                    && self.band_coarse_window == self.hist_window_from;
                if !self.band_coarse_dirty.is_empty() && !track_coarse {
                    self.band_coarse_dirty.fill(true);
                }
                for f in self.hist_window_from..window_from {
                    let slot = (f as usize) & mask;
                    for b in 0..num_bands {
                        let bt_base = b * ring;
                        for place in 0..ring {
                            let idx = (bt_base + place) * stride + slot;
                            let expired = core::mem::take(&mut self.band_hist_counts[idx]);
                            if expired != 0 {
                                self.band_hist_total[bt_base + place] -= expired;
                                if track_coarse {
                                    self.band_coarse_dirty[bt_base + place] = true;
                                }
                            }
                        }
                    }
                }
                if !self.band_coarse_dirty.is_empty() {
                    self.band_coarse_window = window_from;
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
        let mut new_paused = vec![0_u64; new_cap];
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
            new_paused[new_slot] = self.hist_paused_counts[old_slot];
        }
        if self.band_hist_enabled && !self.band_hist_counts.is_empty() {
            let num_bands = self.band_newest.len();
            let ring = self.ring;
            let mut new_band_counts = vec![0_u32; num_bands * ring * new_cap];
            for f in self.hist_window_from..=held_until {
                let old_slot = (f as usize) & old_mask;
                let new_slot = (f as usize) & new_mask;
                for bp in 0..num_bands * ring {
                    new_band_counts[bp * new_cap + new_slot] =
                        self.band_hist_counts[bp * old_cap + old_slot];
                }
            }
            self.band_hist_counts = new_band_counts;
        }
        self.hist_cap = new_cap;
        self.hist_counts = new_counts;
        self.hist_paused_counts = new_paused;
    }

    /// Enables per-band histogram tracking (must be called before recording any frames).
    pub(crate) fn enable_band_hist(&mut self) {
        if self.heads.is_empty() {
            self.band_hist_enabled = true;
        }
    }

    /// Uses the per-band exact active-pixel histogram to prune `coarse_has_runs` for
    /// windowed flash checks (`readings == RunReadings::default()`):
    /// - `NoneExceeds`: every strip of `max_span` bands has sum `<= threshold`.
    /// - `DefinitelyExceeds`: when `allow_pigeonhole` is true, some `min_span`-band strip
    ///   has sum large enough that by pigeonhole principle at least one window must exceed.
    /// - `ActiveBands(mask)`: only bands overlapping a qualifying strip need scanning.
    pub(crate) fn window_band_bounds(
        &mut self,
        runs: usize,
        window_from: FrameNumber,
        window_width: u32,
        window_height: u32,
        allow_pigeonhole: bool,
        exceeds: &impl Fn(u32) -> bool,
    ) -> WindowBandCheck {
        let asked = self.asked_place(runs);
        if (!self.is_initialized()) || asked.newest < window_from || window_from > LAST_FRAME_NUMBER
        {
            return WindowBandCheck::NoneExceeds;
        }
        if !self.hist_valid
            || !self.band_hist_enabled
            || self.band_hist_total.is_empty()
            || window_from < self.hist_window_from
            || (!self.bs.is_empty() && window_from != self.hist_window_from)
            || window_width == 0
            || window_height == 0
        {
            return WindowBandCheck::Unknown;
        }
        self.advance_hist_window(window_from);
        let num_bands = self.band_newest.len();
        let place = asked.place;
        let ring = self.ring;
        let bh = crate::bands::BAND_ROWS;
        let h = usize::try_from(window_height).expect("window height fits");
        let w = usize::try_from(window_width).expect("window width fits");
        let width = usize::try_from(self.width).expect("width fits");
        // Lower bound (pigeonhole): `min_span` consecutive bands fit vertically inside one window
        // (even at the bottom where the last band has <= `bh` rows), and horizontally the frame
        // is covered by `h_cols = ceil(width / w)` windows.
        if allow_pigeonhole {
            let min_span = (h / bh).min(num_bands);
            if min_span >= 1 {
                let h_cols = u32::try_from(width.div_ceil(w)).expect("cols fit");
                let mut sum = 0_u32;
                for b in 0..min_span {
                    sum += self.band_hist_total[b * ring + place];
                }
                if exceeds(sum.div_ceil(h_cols)) {
                    return WindowBandCheck::DefinitelyExceeds;
                }
                for b in min_span..num_bands {
                    sum += self.band_hist_total[b * ring + place];
                    sum -= self.band_hist_total[(b - min_span) * ring + place];
                    if exceeds(sum.div_ceil(h_cols)) {
                        return WindowBandCheck::DefinitelyExceeds;
                    }
                }
            }
        }
        // Upper bound: any `h`-row window intersects at most `max_span` consecutive bands.
        let max_span = if h <= 1 {
            1
        } else {
            ((h - 2) / bh + 2).min(num_bands)
        };
        let mut active = vec![false; num_bands];
        let mut any = false;
        let mut sum = 0_u32;
        for b in 0..max_span {
            sum += self.band_hist_total[b * ring + place];
        }
        if exceeds(sum) {
            any = true;
            active[..max_span].fill(true);
        }
        for b in max_span..num_bands {
            sum += self.band_hist_total[b * ring + place];
            sum -= self.band_hist_total[(b - max_span) * ring + place];
            if exceeds(sum) {
                any = true;
                active[b + 1 - max_span..=b].fill(true);
            }
        }
        if any {
            WindowBandCheck::ActiveBands(active)
        } else {
            WindowBandCheck::NoneExceeds
        }
    }

    /// Exact number of pixels with at least `runs` runs inside `window_from..`,
    /// in O(1) when the monotonic frame histogram is valid.
    pub(crate) fn active_pixels(&mut self, runs: usize, window_from: FrameNumber) -> Option<u64> {
        let asked = self.asked_place(runs);
        if (!self.is_initialized()) || asked.newest < window_from || window_from > LAST_FRAME_NUMBER
        {
            return Some(0);
        }
        if !self.bs.is_empty() {
            if self.hist_valid && self.hist_window_from == window_from {
                return Some(self.hist_total[asked.place]);
            }
            return None;
        }
        if !self.hist_valid || window_from < self.hist_window_from {
            return None;
        }
        self.advance_hist_window(window_from);
        Some(self.hist_total[asked.place])
    }

    /// Whether this counter has allocated its per-pixel ring buffers.
    pub(crate) fn is_initialized(&self) -> bool {
        !self.heads.is_empty() || !self.bs.is_empty()
    }

    /// Prepares per-band ring handles for fused recording inside a caller's band loop.
    /// Returns `None` while the counter is still uninitialized (no transitions seen yet).
    #[expect(
        clippy::too_many_lines,
        reason = "prepares per-band ring handles across bit-sliced, packed, and unpacked modes"
    )]
    pub(crate) fn prepare_fused_record(
        &mut self,
        now: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        bands: &Bands,
    ) -> Option<(BandRecordPlan, Vec<BandRing<'_>>)> {
        if !self.bs.is_empty() {
            self.materialize_from_bs();
        }
        if self.heads.is_empty() {
            return None;
        }
        assert!(
            self.edges.is_none() || merge_from.is_none(),
            "leading edges are kept only where no run merges"
        );
        let edge_frames = self.edges.as_ref().and_then(LeadingEdges::pair_frames);
        let keep_floor = self.keep_floor(now, window_from);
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
        let merge_from = merge_from.filter(|&start| self.direct == 0 || start < now);
        self.prepare_history(hist_span, keep_floor, window_from, merge_from.is_some());
        self.watch_the_last_place(now, window_from, bands);
        let direct = self.direct;
        let record_edge_frames = if direct != 0 { None } else { edge_frames };
        let mut plane_bands: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        let mut close = if direct != 0 {
            None
        } else {
            self.edges
                .as_mut()
                .filter(|edges| edges.pair_frames().is_some())
                .map(|edges| bands.of_mut(&mut edges.close))
        };
        let mut spill_bands = if direct == 1 && !self.spill.is_empty() {
            Some(bands.of_mut(&mut self.spill))
        } else {
            None
        };
        let mut spill_active_bands = if direct == 1 && !self.spill_active.is_empty() {
            Some(self.spill_active.iter_mut())
        } else {
            None
        };
        let ring = self.ring;
        let rings = bands
            .of_mut(&mut self.heads)
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .map(|((heads, uniform), block_newest)| {
                let spill = spill_bands
                    .as_mut()
                    .and_then(Iterator::next)
                    .unwrap_or_default();
                let spill_active = spill_active_bands
                    .as_mut()
                    .and_then(Iterator::next)
                    .map_or(&mut [][..], Vec::as_mut_slice);
                let places = RingPlaces::from_iter(
                    plane_bands
                        .iter_mut()
                        .map(|plane| plane.next().unwrap_or_default()),
                );
                let close = close
                    .as_mut()
                    .map(|close| close.next().expect("the edges have every band"));
                BandRing {
                    direct,
                    block_newest,
                    uniform,
                    heads,
                    spill,
                    spill_active,
                    places,
                    close,
                    bs: None,
                    bs_blk0: 0,
                    bs_blk1: 0,
                    bs_cur_wf: 1,
                    bs_last_now: 0,
                    bs_ring: ring,
                    bs_band_newest: [0; 11],
                    bs_det_state: BS_DET_UNKNOWN,
                }
            })
            .collect();
        Some((
            BandRecordPlan {
                now,
                window_from,
                keep_floor,
                merge_from,
                edge_frames: record_edge_frames,
                hist_span,
                track_hist,
            },
            rings,
        ))
    }

    /// Newest frame recorded at ring `place` in `band`, or 0 if none.
    pub(crate) fn band_newest_at(&self, band: usize, place: usize) -> FrameNumber {
        self.band_newest
            .get(band)
            .and_then(|row| row.get(place))
            .copied()
            .unwrap_or(0)
    }

    /// Whether this counter can participate in packed multi-frame band-persistent batching.
    pub(crate) fn is_packed_batch_ready(&self) -> bool {
        self.direct != 0 && self.hist_valid
    }

    /// Whether this counter stores its entire run history inside packed 8-byte `HeadSlot`s
    /// (`direct == 1`) with an active exact histogram, eligible for block-shared twin recording.
    pub(crate) fn is_packed_direct_only(&self) -> bool {
        self.direct == 1 && self.hist_valid && (self.ring == 7 || self.ring == 11)
    }

    /// Whether the leading edges and the window let this counter record frame `now` in the packed
    /// `HeadSlot`s. Leading edges closer than some number of frames need older runs once the
    /// counting window holds fewer frames than that, and the counter then unpacks its runs. A
    /// merge interval unpacks them too, which the caller has to rule out.
    pub(crate) fn stays_packed(&self, now: FrameNumber, window_from: FrameNumber) -> bool {
        self.is_packed_direct_only()
            && window_from >= self.hist_window_from
            && self.keep_floor(now, window_from) == window_from
    }

    /// The oldest frame whose runs matter when frame `now` is recorded.
    fn keep_floor(&self, now: FrameNumber, window_from: FrameNumber) -> FrameNumber {
        match self.edges.as_ref().and_then(LeadingEdges::pair_frames) {
            Some(frames) => window_from.min(now.saturating_sub(frames).saturating_add(1)),
            None => window_from,
        }
    }

    /// Whether this counter's 41-frame `spill` extension is valid for zero-rollback historical
    /// batch queries (`direct == 1`, `hist_valid`, `spill_valid`).
    pub(crate) fn is_spill_ready(&self) -> bool {
        self.direct == 1
            && self.hist_valid
            && self.spill_valid
            && (!self.spill.is_empty() || !self.bs.is_empty())
    }

    /// Whether the packed runs can answer for the counting window of `target_frame`. An earlier
    /// frame needs the runs that have left the window since. The newest one doesn't.
    fn answers_at(&self, target_frame: FrameNumber) -> bool {
        self.is_spill_ready() || (self.direct == 1 && target_frame >= self.last_recorded_frame)
    }

    /// Whether this counter will have a valid 41-frame `spill` extension once allocated.
    pub(crate) fn is_spill_eligible(&self) -> bool {
        self.direct == 1 && self.hist_valid && self.spill_valid
    }

    /// The newest frame at which any pixel started a run after a pause.
    pub(crate) fn newest_after_a_pause(&self) -> FrameNumber {
        self.newest_after_a_pause
    }

    /// Upper bound on pixels that started a run after a pause within `[hist_window_from, now]`.
    pub(crate) fn hist_paused_total(&self) -> u64 {
        if !self.hist_valid {
            return u64::MAX;
        }
        if self.newest_after_a_pause < self.hist_window_from {
            return 0;
        }
        self.hist_paused_total
    }

    /// Synchronizes attached 64-pixel blocks of `band_idx` from `parent` into `self` so
    /// pixel-level queries (`area_of`, `tier_frame`, `flashing_since`, etc.) observe the
    /// complete state without detaching those blocks for future frames.
    pub(crate) fn sync_twin_band_from(
        &mut self,
        parent: &Self,
        band_idx: usize,
        detached: &[u64],
        bands: &Bands,
    ) {
        assert!(
            self.direct == 1
                && parent.direct == 1
                && self.bs.is_empty() == parent.bs.is_empty()
                && self.heads.is_empty() == parent.heads.is_empty(),
            "counters share runs only while both keep them packed in the same way"
        );
        if !self.bs.is_empty() {
            self.bs[band_idx].sync_attached_blocks_from(&parent.bs[band_idx], detached);
            return;
        }
        if self.heads.is_empty() {
            return;
        }
        let band_pixels = bands.width() * crate::bands::BAND_ROWS;
        let first = band_idx * band_pixels;
        let end = (first + band_pixels).min(self.pixels);
        let len = end - first;
        let num_blocks = len.div_ceil(RING_BLOCK);
        let dst_heads = &mut self.heads[first..end];
        let src_heads = &parent.heads[first..end];
        let has_spill = !self.spill.is_empty() && !parent.spill.is_empty();
        let dst_uni = &mut self.uniform[band_idx];
        let src_uni = &parent.uniform[band_idx];
        let mut any_copied = false;
        for blk in 0..num_blocks {
            if (detached[blk >> 6] >> (blk & 63)) & 1 != 0 {
                continue;
            }
            let b0 = blk * RING_BLOCK;
            let b1 = (b0 + RING_BLOCK).min(len);
            dst_heads[b0..b1].copy_from_slice(&src_heads[b0..b1]);
            if has_spill {
                let p_act = parent.spill_active[band_idx][blk];
                if p_act != 0 {
                    self.spill[first + b0..first + b1]
                        .copy_from_slice(&parent.spill[first + b0..first + b1]);
                    self.spill_active[band_idx][blk] = 1;
                } else if self.spill_active[band_idx][blk] != 0 {
                    self.spill[first + b0..first + b1].fill(0);
                    self.spill_active[band_idx][blk] = 0;
                }
            }
            dst_uni[blk] = src_uni[blk];
            any_copied = true;
        }
        if any_copied {
            self.forget_decoded();
            for caches in &mut self.band_area_caches {
                if let Some(slot) = caches.get_mut(band_idx) {
                    slot.dirty = true;
                }
            }
            if !self.band_coarse_dirty.is_empty() {
                let start = band_idx * self.ring;
                self.band_coarse_dirty[start..start + self.ring].fill(true);
            }
        }
    }

    /// Whether `band_idx` has any run at `place` (or any lower place) at or after `window_from`.
    pub(crate) fn band_active_at(
        &self,
        band_idx: usize,
        place: usize,
        window_from: FrameNumber,
    ) -> bool {
        self.band_newest
            .get(band_idx)
            .and_then(|v| v.get(place))
            .is_some_and(|&newest| newest >= window_from)
    }

    /// Number of bands allocated in `band_newest`.
    pub(crate) fn num_bands(&self) -> usize {
        self.band_newest.len()
    }

    /// Leading-edge frame span if configured on this counter.
    pub(crate) fn leading_edge_frames(&self) -> Option<u32> {
        self.edges.as_ref().map(|e| e.frames)
    }

    /// Allocates ring storage if still lazily empty, so batched band handles can borrow it.
    pub(crate) fn ensure_allocated(&mut self, bands: &Bands) {
        if self.is_initialized() {
            return;
        }
        let band_pixels = bands.width() * crate::bands::BAND_ROWS;
        let num_bands = self.pixels.div_ceil(band_pixels);
        if self.bs_mode && self.direct == 1 {
            let width = bands.width();
            let track_th = self.bs_track_tile_hist
                && self.ring == 7
                && width.is_multiple_of(RING_BLOCK)
                && crate::bands::BAND_ROWS == super::window::COARSE_TILE;
            self.bs = (0..num_bands)
                .map(|b| {
                    let len = band_pixels.min(self.pixels - b * band_pixels);
                    let tb = bs_tile_blocks_for_band(width, len);
                    let mut band = super::counting_bs::BitSlicedBand::new_tiled(len, tb);
                    if track_th {
                        band.enable_tile_hist(width);
                    }
                    band
                })
                .collect();
            self.band_newest = vec![vec![0; self.ring]; num_bands];
            self.band_hist_total = vec![0_u32; num_bands * self.ring];
            self.bs_band_active_mask = [0; 11];
            return;
        }
        self.heads = vec![HeadSlot::NONE; self.pixels];
        if self.direct == 1 {
            self.spill = vec![0_u16; self.pixels];
        } else {
            self.spill_valid = false;
        }
        self.places = (0..self.ring)
            .map(|place| {
                if place > 0 && self.is_direct(place) {
                    vec![Run::NONE; self.pixels]
                } else {
                    Vec::new()
                }
            })
            .collect();
        self.uniform = (0..num_bands)
            .map(|b| {
                let len = band_pixels.min(self.pixels - b * band_pixels);
                vec![true; len.div_ceil(RING_BLOCK)]
            })
            .collect();
        if self.direct == 1 {
            self.spill_active = self
                .uniform
                .iter()
                .map(|uniform| vec![0_u8; uniform.len()])
                .collect();
        }
        self.block_newest = self
            .uniform
            .iter()
            .map(|uniform| vec![0; uniform.len() * self.ring])
            .collect();
        self.band_newest = vec![vec![0; self.ring]; num_bands];
    }

    /// Exact count of pixels currently active at ring `place` (0-indexed: `runs - 1`),
    /// when histogram tracking is valid.
    pub(crate) fn hist_total_at(&self, place: usize) -> Option<u64> {
        if !self.hist_valid || place >= self.hist_total.len() {
            return None;
        }
        Some(self.hist_total[place])
    }

    /// Splits this counter into per-band mutable handles without mutating frame metadata,
    /// for multi-frame band-persistent batch recording.
    pub(crate) fn band_rings_raw(&mut self, bands: &Bands) -> Vec<BandRing<'_>> {
        if !self.bs.is_empty() {
            let ring = self.ring;
            return self
                .bs
                .iter_mut()
                .zip(&self.band_newest)
                .map(|(bs_band, bn)| {
                    let num_blocks = bs_band.num_blocks;
                    let cur_wf = bs_band.cur_wf;
                    let last_now = bs_band.last_now;
                    let mut bs_band_newest = [0_u32; 11];
                    for (dst, &src) in bs_band_newest.iter_mut().zip(bn) {
                        *dst = src;
                    }
                    BandRing {
                        direct: 1,
                        block_newest: &mut [],
                        uniform: &mut [],
                        heads: &mut [],
                        spill: &mut [],
                        spill_active: &mut [],
                        places: RingPlaces::Wide(Vec::new()),
                        close: None,
                        bs: Some(bs_band),
                        bs_blk0: 0,
                        bs_blk1: num_blocks,
                        bs_cur_wf: cur_wf,
                        bs_last_now: last_now,
                        bs_ring: ring,
                        bs_band_newest,
                        bs_det_state: BS_DET_UNKNOWN,
                    }
                })
                .collect();
        }
        let direct = self.direct;
        let mut plane_bands: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        let mut spill_bands = if direct == 1 && !self.spill.is_empty() {
            Some(bands.of_mut(&mut self.spill))
        } else {
            None
        };
        let mut spill_active_bands = if direct == 1 && !self.spill_active.is_empty() {
            Some(self.spill_active.iter_mut())
        } else {
            None
        };
        let ring = self.ring;
        bands
            .of_mut(&mut self.heads)
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .map(|((heads, uniform), block_newest)| {
                let spill = spill_bands
                    .as_mut()
                    .and_then(Iterator::next)
                    .unwrap_or_default();
                let spill_active = spill_active_bands
                    .as_mut()
                    .and_then(Iterator::next)
                    .map_or(&mut [][..], Vec::as_mut_slice);
                let places = RingPlaces::from_iter(
                    plane_bands
                        .iter_mut()
                        .map(|plane| plane.next().unwrap_or_default()),
                );
                BandRing {
                    direct,
                    block_newest,
                    uniform,
                    heads,
                    spill,
                    spill_active,
                    places,
                    close: None,
                    bs: None,
                    bs_blk0: 0,
                    bs_blk1: 0,
                    bs_cur_wf: 1,
                    bs_last_now: 0,
                    bs_ring: ring,
                    bs_band_newest: [0; 11],
                    bs_det_state: BS_DET_UNKNOWN,
                }
            })
            .collect()
    }

    /// Advances histogram state for one frame inside a batch and folds its per-band records.
    pub(crate) fn apply_batch_frame_record(
        &mut self,
        plan: BandRecordPlan,
        recorded: impl IntoIterator<Item = (usize, Recorded)>,
    ) {
        self.last_recorded_frame = self.last_recorded_frame.max(plan.now);
        if !self.bs.is_empty() {
            let hist_mask = self.hist_cap - 1;
            if plan.window_from > self.hist_window_from {
                for f in self.hist_window_from..plan.window_from {
                    let pslot = (f as usize) & hist_mask;
                    let c = self.hist_paused_counts[pslot];
                    if c > 0 {
                        self.hist_paused_counts[pslot] = 0;
                        self.hist_paused_total = self.hist_paused_total.saturating_sub(c);
                    }
                }
                self.hist_window_from = plan.window_from;
            }
            let ring = self.ring;
            let mut frame_paused_starts = 0_u64;
            for (band_idx, of_band) in recorded {
                self.merged |= of_band.merged;
                if of_band.after_a_pause {
                    self.newest_after_a_pause = plan.now;
                    frame_paused_starts = frame_paused_starts.saturating_add(of_band.paused_starts);
                }
                if let Some(delta) = of_band.bs_delta {
                    let bt_base = band_idx * ring;
                    for (p, &d) in delta.iter().enumerate().take(ring) {
                        if d != 0 {
                            let next_val = self.band_hist_total[bt_base + p]
                                .checked_add_signed(d)
                                .expect("bs band hist total stays non-negative");
                            self.band_hist_total[bt_base + p] = next_val;
                            if band_idx < 128 && p < 11 {
                                let bit = 1_u128 << band_idx;
                                if next_val > 0 {
                                    self.bs_band_active_mask[p] |= bit;
                                } else {
                                    self.bs_band_active_mask[p] &= !bit;
                                }
                            }
                            self.hist_total[p] = self.hist_total[p]
                                .checked_add_signed(i64::from(d))
                                .expect("bs hist total stays non-negative");
                        }
                    }
                }
            }
            // Refresh `band_newest` and `asked.newest` from exact per-band active totals.
            let num_bands = self.band_newest.len();
            if num_bands <= 128 && ring <= 11 {
                for p in 0..ring {
                    let mut m = self.bs_band_active_mask[p];
                    if m != 0 {
                        self.asked[p].newest = self.asked[p].newest.max(plan.now);
                        while m != 0 {
                            let b = m.trailing_zeros() as usize;
                            m &= m - 1;
                            self.band_newest[b][p] = plan.now;
                        }
                    }
                }
            } else {
                for b in 0..num_bands {
                    let bt_base = b * ring;
                    for p in 0..ring {
                        if self.band_hist_total[bt_base + p] > 0 {
                            self.band_newest[b][p] = plan.now;
                            self.asked[p].newest = self.asked[p].newest.max(plan.now);
                        }
                    }
                }
            }
            if frame_paused_starts > 0 {
                let pslot = (plan.now as usize) & hist_mask;
                self.hist_paused_counts[pslot] =
                    self.hist_paused_counts[pslot].saturating_add(frame_paused_starts);
                self.hist_paused_total = self.hist_paused_total.saturating_add(frame_paused_starts);
            }
            return;
        }
        if plan.track_hist {
            self.advance_hist_window(plan.window_from);
            self.ensure_hist_cap(plan.hist_span, plan.now);
        }
        self.finish_fused_record(plan, recorded);
    }

    /// Advances histogram state for an entire batch of frames in one pass, deferring
    /// `band_newest[b][p]` updates on BS counters to `1 -> 0` active-bit transitions plus
    /// one final stamp at `f = k - 1` (~20× fewer `band_newest` writes, bit-exact).
    pub(crate) fn apply_batch_frames_bs<R, I, F>(
        &mut self,
        plans: &[BandRecordPlan],
        per_frame_records: I,
        mut on_frame: F,
    ) where
        I: IntoIterator<Item = R>,
        R: IntoIterator<Item = (usize, Recorded)>,
        F: FnMut(&Self, usize, BandRecordPlan),
    {
        let num_bands = self.band_newest.len();
        let ring = self.ring;
        if self.bs.is_empty() || num_bands > 128 || ring > 11 || plans.is_empty() {
            for (f, records) in per_frame_records.into_iter().enumerate() {
                let plan = plans[f];
                self.apply_batch_frame_record(plan, records);
                on_frame(self, f, plan);
            }
            return;
        }

        let hist_mask = self.hist_cap - 1;
        let mut prev_now = 0_u32;
        let mut last_now = 0_u32;
        for (f, records) in per_frame_records.into_iter().enumerate() {
            let plan = plans[f];
            self.last_recorded_frame = self.last_recorded_frame.max(plan.now);
            if plan.window_from > self.hist_window_from {
                for frame_no in self.hist_window_from..plan.window_from {
                    let pslot = (frame_no as usize) & hist_mask;
                    let c = self.hist_paused_counts[pslot];
                    if c > 0 {
                        self.hist_paused_counts[pslot] = 0;
                        self.hist_paused_total = self.hist_paused_total.saturating_sub(c);
                    }
                }
                self.hist_window_from = plan.window_from;
            }
            let prev_mask = self.bs_band_active_mask;
            let mut frame_paused_starts = 0_u64;
            for (band_idx, of_band) in records {
                self.merged |= of_band.merged;
                if of_band.after_a_pause {
                    self.newest_after_a_pause = plan.now;
                    frame_paused_starts = frame_paused_starts.saturating_add(of_band.paused_starts);
                }
                if let Some(delta) = of_band.bs_delta {
                    let bt_base = band_idx * ring;
                    let bit = 1_u128 << band_idx;
                    for (p, &d) in delta.iter().enumerate().take(ring) {
                        if d != 0 {
                            let next_val = self.band_hist_total[bt_base + p]
                                .checked_add_signed(d)
                                .expect("bs band hist total stays non-negative");
                            self.band_hist_total[bt_base + p] = next_val;
                            if next_val > 0 {
                                self.bs_band_active_mask[p] |= bit;
                            } else {
                                self.bs_band_active_mask[p] &= !bit;
                            }
                            self.hist_total[p] = self.hist_total[p]
                                .checked_add_signed(i64::from(d))
                                .expect("bs hist total stays non-negative");
                        }
                    }
                }
            }
            for (p, (&prev_m, &cur_mask)) in prev_mask
                .iter()
                .zip(&self.bs_band_active_mask)
                .enumerate()
                .take(ring)
            {
                if f > 0 {
                    let mut cleared = prev_m & !cur_mask;
                    while cleared != 0 {
                        let b = cleared.trailing_zeros() as usize;
                        cleared &= cleared - 1;
                        self.band_newest[b][p] = prev_now;
                    }
                }
                if cur_mask != 0 {
                    self.asked[p].newest = self.asked[p].newest.max(plan.now);
                }
            }
            if frame_paused_starts > 0 {
                let pslot = (plan.now as usize) & hist_mask;
                self.hist_paused_counts[pslot] =
                    self.hist_paused_counts[pslot].saturating_add(frame_paused_starts);
                self.hist_paused_total = self.hist_paused_total.saturating_add(frame_paused_starts);
            }
            prev_now = plan.now;
            last_now = plan.now;
            on_frame(self, f, plan);
        }
        // Stamp remaining active bands once at the batch's final frame.
        for p in 0..ring {
            let mut m = self.bs_band_active_mask[p];
            while m != 0 {
                let b = m.trailing_zeros() as usize;
                m &= m - 1;
                self.band_newest[b][p] = last_now;
            }
        }
    }

    /// Folds per-band results returned by [`BandRing::record`] into this counter's summaries.
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        reason = "folds per-band histogram deltas and newest stamps into Counter"
    )]
    pub(crate) fn finish_fused_record(
        &mut self,
        plan: BandRecordPlan,
        recorded: impl IntoIterator<Item = (usize, Recorded)>,
    ) {
        self.last_recorded_frame = self.last_recorded_frame.max(plan.now);
        if self.direct != 1
            || plan.merge_from.is_some()
            || !plan.track_hist
            || (plan.window_from > 1 && plan.hist_span < 24)
        {
            self.spill_valid = false;
        }
        // Bands cover disjoint pixels. Add contiguous rows before indexing the
        // circular frame slots, so each slot is checked once per frame.
        let mut sums = Vec::<i64>::new();
        let hist_mask = self.hist_cap - 1;
        let update_band_hist = self.band_hist_enabled && plan.track_hist && self.hist_valid;
        if update_band_hist && self.band_hist_counts.is_empty() && !self.band_newest.is_empty() {
            let num_bands = self.band_newest.len();
            self.band_hist_counts = vec![0_u32; num_bands * self.ring * self.hist_cap];
            self.band_hist_total = vec![0_u32; num_bands * self.ring];
        }
        let has_band_hist = update_band_hist && !self.band_hist_counts.is_empty();
        let mut frame_paused_starts = 0_u64;
        for (band_idx, of_band) in recorded {
            let band_newest = &mut self.band_newest[band_idx];
            self.merged |= of_band.merged;
            if of_band.after_a_pause {
                self.newest_after_a_pause = plan.now;
                frame_paused_starts = frame_paused_starts.saturating_add(of_band.paused_starts);
            }
            if plan.track_hist && !of_band.hist_delta.is_empty() {
                let dlen = of_band.hist_delta.len();
                if sums.len() < dlen {
                    sums.resize(dlen, 0);
                }
                for (sum, &d) in sums.iter_mut().zip(&of_band.hist_delta) {
                    *sum += i64::from(d);
                }
                if has_band_hist {
                    let ring = self.ring;
                    let stride = self.hist_cap;
                    let bt_base = band_idx * ring;
                    let places = dlen / plan.hist_span;
                    for place in 0..places {
                        let row = &of_band.hist_delta[place * plan.hist_span..][..plan.hist_span];
                        let bc_base = (bt_base + place) * stride;
                        let mut total_delta = 0_i32;
                        let mut any_delta = false;
                        for (offset, &d) in row.iter().enumerate() {
                            if d != 0 {
                                any_delta = true;
                                let f =
                                    plan.window_from + u32::try_from(offset).expect("span <= 4096");
                                let slot = bc_base + ((f as usize) & hist_mask);
                                self.band_hist_counts[slot] = self.band_hist_counts[slot]
                                    .checked_add_signed(d)
                                    .expect("band histogram count stays non-negative");
                                total_delta += d;
                            }
                        }
                        if any_delta && !self.band_coarse_dirty.is_empty() {
                            self.band_coarse_dirty[bt_base + place] = true;
                        }
                        self.band_hist_total[bt_base + place] = self.band_hist_total
                            [bt_base + place]
                            .checked_add_signed(total_delta)
                            .expect("band histogram total stays non-negative");
                    }
                }
            }
            let newest_slice = of_band.newest.as_slice();
            if !self.band_coarse_dirty.is_empty() {
                let dirty_band = &mut self.band_coarse_dirty[band_idx * self.ring..][..self.ring];
                if of_band.merged {
                    dirty_band.fill(true);
                } else {
                    for (place, &newest) in newest_slice.iter().enumerate() {
                        if newest == 0 {
                            break;
                        }
                        dirty_band[place] = true;
                    }
                }
            }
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
        if plan.track_hist && self.hist_valid && frame_paused_starts > 0 {
            let pslot = (plan.now as usize) & hist_mask;
            self.hist_paused_counts[pslot] =
                self.hist_paused_counts[pslot].saturating_add(frame_paused_starts);
            self.hist_paused_total = self.hist_paused_total.saturating_add(frame_paused_starts);
        }
        if !sums.is_empty() {
            let places = sums.len() / plan.hist_span;
            for place in 0..places {
                let row = &sums[place * plan.hist_span..][..plan.hist_span];
                let base = place * self.hist_cap;
                let mut total_delta = 0_i64;
                for (offset, &d) in row.iter().enumerate() {
                    if d != 0 {
                        let f = plan.window_from + u32::try_from(offset).expect("span <= 4096");
                        let slot = base + ((f as usize) & hist_mask);
                        self.hist_counts[slot] = self.hist_counts[slot]
                            .checked_add_signed(d)
                            .expect("histogram count stays non-negative");
                        total_delta += d;
                    }
                }
                self.hist_total[place] = self.hist_total[place]
                    .checked_add_signed(total_delta)
                    .expect("histogram total stays non-negative");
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
        if !self.bs.is_empty() {
            self.materialize_from_bs();
        }
        assert_eq!(transitions.len(), self.pixels, "one transition per pixel");
        assert!(
            self.edges.is_none() || merge_from.is_none(),
            "leading edges are kept only where no run merges"
        );
        self.last_recorded_frame = self.last_recorded_frame.max(now);
        if self.heads.is_empty() {
            if transitions.iter().all(Option::is_none) {
                return;
            }
            // Allocate interleaved head/history slots and any direct older planes.
            self.heads = vec![HeadSlot::NONE; self.pixels];
            if self.direct == 1 {
                self.spill = vec![0_u16; self.pixels];
            } else {
                self.spill_valid = false;
            }
            self.places = (0..self.ring)
                .map(|place| {
                    if place > 0 && self.is_direct(place) {
                        vec![Run::NONE; self.pixels]
                    } else {
                        Vec::new()
                    }
                })
                .collect();
            self.uniform = bands
                .of(transitions)
                .map(|band| vec![true; band.len().div_ceil(RING_BLOCK)])
                .collect();
            if self.direct == 1 {
                self.spill_active = self
                    .uniform
                    .iter()
                    .map(|uniform| vec![0_u8; uniform.len()])
                    .collect();
            }
            self.block_newest = self
                .uniform
                .iter()
                .map(|uniform| vec![0; uniform.len() * self.ring])
                .collect();
            self.band_newest = vec![vec![0; self.ring]; self.uniform.len()];
            if let Some(edges) = &mut self.edges
                && edges.pair_frames().is_some()
                && self.direct == 0
            {
                edges.close = vec![[Run::NONE; 2]; self.pixels];
            }
        }
        let edge_frames = self.edges.as_ref().and_then(LeadingEdges::pair_frames);
        let keep_floor = self.keep_floor(now, window_from);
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
        let merge_from = merge_from.filter(|&start| self.direct == 0 || start < now);
        self.prepare_history(hist_span, keep_floor, window_from, merge_from.is_some());
        self.watch_the_last_place(now, window_from, bands);
        let direct = self.direct;
        let record_edge_frames = if direct != 0 { None } else { edge_frames };
        let mut plane_bands: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        let mut close = if direct != 0 {
            None
        } else {
            self.edges
                .as_mut()
                .filter(|edges| edges.pair_frames().is_some())
                .map(|edges| bands.of_mut(&mut edges.close))
        };
        let mut spill_bands = if direct == 1 && !self.spill.is_empty() {
            Some(bands.of_mut(&mut self.spill))
        } else {
            None
        };
        let mut spill_active_bands = if direct == 1 && !self.spill_active.is_empty() {
            Some(self.spill_active.iter_mut())
        } else {
            None
        };
        if self.direct != 1
            || merge_from.is_some()
            || !track_hist
            || (window_from > 1 && hist_span < 24)
        {
            self.spill_valid = false;
        }
        let jobs: Vec<_> = bands
            .of_mut(&mut self.heads)
            .zip(bands.of(transitions))
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .enumerate()
            .filter_map(
                |(band_idx, (((heads, transitions), uniform), block_newest))| {
                    let spill = spill_bands
                        .as_mut()
                        .and_then(Iterator::next)
                        .unwrap_or_default();
                    let spill_active = spill_active_bands
                        .as_mut()
                        .and_then(Iterator::next)
                        .map_or(&mut [][..], Vec::as_mut_slice);
                    let places = RingPlaces::from_iter(
                        plane_bands
                            .iter_mut()
                            .map(|plane| plane.next().unwrap_or_default()),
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
                            direct,
                            block_newest,
                            uniform,
                            heads,
                            spill,
                            spill_active,
                            places,
                            close,
                            transitions,
                            tr_masks: None,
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
                    record_edge_frames,
                    hist_span,
                ),
            )
        });
        self.finish_fused_record(
            BandRecordPlan {
                now,
                window_from,
                keep_floor,
                merge_from,
                edge_frames: record_edge_frames,
                hist_span,
                track_hist,
            },
            recorded,
        );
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

    /// Gives the newest run of a pixel by its place in the block of 64 pixels that begins at
    /// `first`. For a whole block this takes much less than to look for the block of each pixel.
    pub(crate) fn newest_runs(&self, first: usize) -> impl Fn(usize) -> Run + use<'_> {
        let heads = &self.heads[first..(first + RING_BLOCK).min(self.heads.len())];
        let shared = heads.len() > 1 && self.representative(first + 1) == first;
        move |place| heads[if shared { 0 } else { place }].head
    }

    /// The first frame of the run at `place` of the ring of `pixel`, where
    /// place 0 holds the newest run, or 0 when the ring has no run there.
    pub(crate) fn run_frame(&self, pixel: usize, place: usize) -> FrameNumber {
        self.run_at(self.representative(pixel), place).frame()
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
        self.run_at(self.representative(pixel), place)
            .started_after_a_pause()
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
    #[cfg(test)]
    pub(crate) fn for_each_with_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
        mut visit: impl FnMut(usize, u32, u32),
    ) {
        let asked = self.asked_place(runs);
        if self.heads.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return;
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let runs_all = self.run_source(asked.place);
        for (band_idx, head_band) in self.heads.chunks(band_pixels).enumerate() {
            let band_runs = runs_all.band_at(band_idx * band_pixels, head_band.len());
            self.visit_band_with_runs(asked.place, band_idx, band_runs, window_from, &mut visit);
        }
    }

    /// Each band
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
        if self.heads.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return Vec::new();
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let runs_all = self.run_source(asked.place);
        let jobs: Vec<_> = bands
            .of(&self.heads)
            .enumerate()
            .filter(|&(band_idx, _)| self.band_newest[band_idx][asked.place] >= window_from)
            .map(|(band_idx, head_band)| {
                (
                    band_idx,
                    runs_all.band_at(band_idx * band_pixels, head_band.len()),
                )
            })
            .collect();
        bands.run(jobs, |(band_idx, band_runs)| {
            let mut state = init();
            self.visit_band_with_runs(
                asked.place,
                band_idx,
                band_runs,
                window_from,
                &mut |pixel, column, row| visit(&mut state, pixel, column, row),
            );
            state
        })
    }

    /// Calls `visit` for every pixel of the band at `band_idx`, whose runs
    /// at `place` are `band_runs`, that has a run there from `window_from`
    /// on, in row order.
    fn visit_band_with_runs(
        &self,
        place: usize,
        band_idx: usize,
        band_runs: RunSource<'_>,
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
        let rows = band_runs.len() / width;
        let mut scratch = [Run::NONE; RING_BLOCK];
        for row_offset in 0..rows {
            let row = u32::try_from(first_row + row_offset).expect("a row fits in 32 bits");
            let mut col = 0_usize;
            while col < width {
                let in_band = row_offset * width + col;
                let len = (RING_BLOCK - in_band % RING_BLOCK).min(width - col);
                let block_idx = in_band / RING_BLOCK;
                if place_newest[block_idx] >= window_from {
                    if uniform_band[block_idx] {
                        let rep = band_runs.get(block_idx * RING_BLOCK);
                        if rep.0 >= min_packed {
                            for dx in 0..len {
                                let column =
                                    u32::try_from(col + dx).expect("a column fits in 32 bits");
                                visit(band_base + in_band + dx, column, row);
                            }
                        }
                    } else {
                        let block = band_runs.slice(in_band, len, window_from, &mut scratch);
                        for (dx, &run) in block.iter().enumerate() {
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
        let lenient = readings != RunReadings::default();
        let close = if lenient {
            self.close_source()
        } else {
            CloseSource::None
        };
        let ring_place = self.run_source(place);
        let min_packed = window_from << Run::FLAG_BITS;
        move |pixel| {
            let rep = self.representative(pixel);
            let run = ring_place.get(rep);
            run.0 >= min_packed
                && (!lenient || kept_under(run, close.get(rep), window_from)[readings.index()])
        }
    }

    /// Read a row of a cropped frame without dividing each pixel index by the band size.
    pub(crate) fn has_runs_at(
        &self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
    ) -> impl Fn(usize, usize) -> bool + Sync + '_ {
        let plane = self.run_source(runs - 1);
        let lenient = readings != RunReadings::default();
        let close = if lenient {
            self.close_source()
        } else {
            CloseSource::None
        };
        let threshold = window_from << Run::FLAG_BITS;
        let width = usize::try_from(self.width).expect("a width fits in usize");
        move |x, y| {
            let pos = (y % crate::bands::BAND_ROWS) * width + x;
            let block = pos / RING_BLOCK;
            let mut rep = y * width + x;
            if !self.uniform.is_empty() && self.uniform[y / crate::bands::BAND_ROWS][block] {
                rep -= pos % RING_BLOCK;
            }
            let run = plane.get(rep);
            run.0 >= threshold
                && (!lenient || kept_under(run, close.get(rep), window_from)[readings.index()])
        }
    }

    #[inline]
    #[expect(
        clippy::needless_range_loop,
        reason = "4x16 coarse tile accumulation loop over fixed 4-element cells"
    )]
    fn sum_packed_block_4x16<const PLACE: usize>(
        slots: &[HeadSlot; RING_BLOCK],
        window_from: FrameNumber,
        min_packed: u32,
        cells: &mut [u32; 4],
    ) {
        let min_bits = (1_u32 << (PLACE + 1)) - 1;
        for q in 0..4 {
            let mut sum = 0_u32;
            let base = q * 16;
            for i in 0..16 {
                let s = slots[base + i];
                let hist = s.last.0;
                if s.head.0 >= min_packed && (hist & 1) != 0 && (hist & STARTS) >= min_bits {
                    let d = (s.head.frame() - window_from).min(31);
                    let mut w = (hist & STARTS) << (31 - d);
                    for _ in 0..PLACE {
                        w &= w.wrapping_sub(1);
                    }
                    sum += u32::from(w != 0);
                }
            }
            cells[q] += sum;
        }
    }

    #[expect(
        clippy::needless_range_loop,
        clippy::cast_possible_truncation,
        reason = "4x16 aligned tile accumulation loops; place < 32 fits in u32"
    )]
    fn count_aligned_tiles(
        band_runs: RunSource<'_>,
        width: usize,
        uniform_band: &[bool],
        place_newest: &[FrameNumber],
        window_from: FrameNumber,
        counts: &mut [u32],
    ) {
        let min_packed = window_from << Run::FLAG_BITS;
        let row_blocks = width / 64;
        for (idx, &newest) in place_newest.iter().enumerate() {
            if newest < window_from {
                continue;
            }
            let base = (idx % row_blocks) * 4;
            let cells: &mut [u32; 4] = (&mut counts[base..base + 4])
                .try_into()
                .expect("4 aligned coarse tiles per 64-pixel block");
            let offset = idx * RING_BLOCK;
            if uniform_band[idx] {
                if band_runs.get(offset).0 >= min_packed {
                    for c in cells {
                        *c += 16;
                    }
                }
                continue;
            }
            match band_runs {
                RunSource::Heads(slots) => {
                    let s: &[HeadSlot; RING_BLOCK] = slots[offset..offset + RING_BLOCK]
                        .try_into()
                        .expect("64-pixel block");
                    for q in 0..4 {
                        let mut sum = 0_u32;
                        let qb = q * 16;
                        for i in 0..16 {
                            sum += u32::from(s[qb + i].head.0 >= min_packed);
                        }
                        cells[q] += sum;
                    }
                }
                RunSource::Plane(plane) => {
                    let p: &[Run; RING_BLOCK] = plane[offset..offset + RING_BLOCK]
                        .try_into()
                        .expect("64-pixel block");
                    for q in 0..4 {
                        let mut sum = 0_u32;
                        let qb = q * 16;
                        for i in 0..16 {
                            sum += u32::from(p[qb + i].0 >= min_packed);
                        }
                        cells[q] += sum;
                    }
                }
                RunSource::Packed { slots, place } => {
                    let s: &[HeadSlot; RING_BLOCK] = slots[offset..offset + RING_BLOCK]
                        .try_into()
                        .expect("64-pixel block");
                    match place {
                        0 => {
                            for q in 0..4 {
                                let mut sum = 0_u32;
                                let qb = q * 16;
                                for i in 0..16 {
                                    let slot = s[qb + i];
                                    sum += u32::from(
                                        slot.head.0 >= min_packed && (slot.last.0 & 1) != 0,
                                    );
                                }
                                cells[q] += sum;
                            }
                        }
                        1 => Self::sum_packed_block_4x16::<1>(s, window_from, min_packed, cells),
                        2 => Self::sum_packed_block_4x16::<2>(s, window_from, min_packed, cells),
                        3 => Self::sum_packed_block_4x16::<3>(s, window_from, min_packed, cells),
                        4 => Self::sum_packed_block_4x16::<4>(s, window_from, min_packed, cells),
                        5 => Self::sum_packed_block_4x16::<5>(s, window_from, min_packed, cells),
                        6 => Self::sum_packed_block_4x16::<6>(s, window_from, min_packed, cells),
                        _ => {
                            let need = place as u32;
                            let min_bits = (1_u32 << (need + 1)) - 1;
                            for q in 0..4 {
                                let mut sum = 0_u32;
                                let qb = q * 16;
                                for i in 0..16 {
                                    let slot = s[qb + i];
                                    let hist = slot.last.0;
                                    if slot.head.0 >= min_packed
                                        && (hist & 1) != 0
                                        && (hist & STARTS) >= min_bits
                                    {
                                        let d = (slot.head.frame() - window_from).min(31);
                                        let active_runs =
                                            ((hist & STARTS) << (31 - d)).count_ones();
                                        sum += u32::from(active_runs > need);
                                    }
                                }
                                cells[q] += sum;
                            }
                        }
                    }
                }
            }
        }
    }

    /// Tallies `16×16` coarse tile counts of pixels with at least `runs` runs
    /// inside the counting window under `readings`, skipping inactive bands and
    /// 64-pixel blocks.
    pub(crate) fn coarse_has_runs(
        &mut self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
        bands: &Bands,
    ) -> super::window::CoarseTiles {
        self.coarse_has_runs_masked(runs, window_from, readings, None, bands)
    }

    /// Like [`Self::coarse_has_runs`], skipping bands where `active_bands` is `Some` and `false`.
    #[expect(
        clippy::too_many_lines,
        reason = "parallel per-band coarse tile accumulation for aligned and unaligned widths with per-band cache"
    )]
    pub(crate) fn coarse_has_runs_masked(
        &mut self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
        active_bands: Option<&[bool]>,
        bands: &Bands,
    ) -> super::window::CoarseTiles {
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let height = self.pixels / width;
        let tw = width.div_ceil(super::window::COARSE_TILE);
        let th = height.div_ceil(super::window::COARSE_TILE);
        let asked = self.asked_place(runs);
        if self.heads.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return super::window::CoarseTiles::from_band_counts(
                width,
                height,
                &vec![vec![0_u32; tw]; th],
            );
        }
        let min_packed = window_from << Run::FLAG_BITS;
        let lenient = readings != RunReadings::default();
        let reading_idx = readings.index();
        let use_band_cache = !lenient
            && self.band_hist_enabled
            && self.hist_valid
            && !self.band_hist_total.is_empty()
            && width.is_multiple_of(64)
            && super::window::COARSE_TILE == 16
            && window_from >= self.hist_window_from;
        if use_band_cache {
            self.advance_hist_window(window_from);
            let num_bands = self.band_newest.len();
            let slots = num_bands * self.ring;
            if self.band_coarse_dirty.len() != slots || self.band_coarse_tw != tw {
                self.band_coarse_tiles = vec![0_u16; slots * tw];
                self.band_coarse_dirty = vec![true; slots];
                self.band_coarse_tw = tw;
                self.band_coarse_window = window_from;
            } else if self.band_coarse_window != window_from {
                self.band_coarse_dirty.fill(true);
                self.band_coarse_window = window_from;
            }
        }
        let mut band_counts = vec![vec![0_u32; tw]; th];
        let close_all = if lenient {
            self.close_source()
        } else {
            CloseSource::None
        };
        let runs_all = self.run_source(asked.place);
        let band_pixels = width * crate::bands::BAND_ROWS;
        let ring = self.ring;
        let mut jobs: Vec<(usize, usize)> = Vec::new();
        for (band_idx, head_band) in bands.of(&self.heads).enumerate() {
            if self.band_newest[band_idx][asked.place] < window_from
                || (self.band_hist_enabled
                    && self.hist_valid
                    && !self.band_hist_total.is_empty()
                    && self.band_hist_total[band_idx * ring + asked.place] == 0)
                || active_bands.is_some_and(|mask| !mask[band_idx])
            {
                continue;
            }
            if use_band_cache {
                let bp = band_idx * ring + asked.place;
                if !self.band_coarse_dirty[bp] {
                    let cached = &self.band_coarse_tiles[bp * tw..][..tw];
                    let dst = &mut band_counts[band_idx];
                    for (d, &c) in dst.iter_mut().zip(cached) {
                        *d = u32::from(c);
                    }
                    continue;
                }
            }
            jobs.push((band_idx, head_band.len()));
        }
        if !jobs.is_empty() {
            let uniform = &self.uniform;
            let block_newest = &self.block_newest;
            let active_counts: Vec<(usize, Vec<u32>)> = bands.run(jobs, |(band_idx, band_len)| {
                let mut counts = vec![0_u32; tw];
                let band_start = band_idx * band_pixels;
                let band_runs = runs_all.band_at(band_start, band_len);
                let uniform_band = &uniform[band_idx];
                let num_blocks = uniform_band.len();
                let place_newest =
                    &block_newest[band_idx][asked.place * num_blocks..][..num_blocks];
                let close_band = close_all.band_at(band_start, band_len);
                if !lenient && width.is_multiple_of(64) && super::window::COARSE_TILE == 16 {
                    Self::count_aligned_tiles(
                        band_runs,
                        width,
                        uniform_band,
                        place_newest,
                        window_from,
                        &mut counts,
                    );
                    return (band_idx, counts);
                }
                let rows = band_len / width;
                let mut scratch = [Run::NONE; RING_BLOCK];
                for row_offset in 0..rows {
                    let mut col = 0_usize;
                    while col < width {
                        let in_band = row_offset * width + col;
                        let len = (RING_BLOCK - in_band % RING_BLOCK).min(width - col);
                        let block_idx = in_band / RING_BLOCK;
                        if place_newest[block_idx] >= window_from {
                            if uniform_band[block_idx] {
                                let rep = block_idx * RING_BLOCK;
                                let run = band_runs.get(rep);
                                let active = run.0 >= min_packed
                                    && (!lenient
                                        || kept_under(run, close_band.get(rep), window_from)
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
                                let block =
                                    band_runs.slice(in_band, len, window_from, &mut scratch);
                                for (dx, &run) in block.iter().enumerate() {
                                    counts[(col + dx) / super::window::COARSE_TILE] +=
                                        u32::from(run.0 >= min_packed);
                                }
                            } else {
                                let block =
                                    band_runs.slice(in_band, len, window_from, &mut scratch);
                                for (dx, &run) in block.iter().enumerate() {
                                    if run.0 >= min_packed
                                        && kept_under(
                                            run,
                                            close_band.get(in_band + dx),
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
                (band_idx, counts)
            });
            for (band_idx, counts) in active_counts {
                if use_band_cache {
                    let bp = band_idx * ring + asked.place;
                    let dst = &mut self.band_coarse_tiles[bp * tw..][..tw];
                    for (d, &c) in dst.iter_mut().zip(&counts) {
                        *d = u16::try_from(c).expect("16x16 coarse tile count <= 256 fits in u16");
                    }
                    self.band_coarse_dirty[bp] = false;
                }
                band_counts[band_idx] = counts;
            }
        }
        super::window::CoarseTiles::from_band_counts(width, height, &band_counts)
    }

    /// Which pixels have at least `runs` runs among the frames from
    /// `window_from` on, to read on bands of rows. `None` when none has.
    ///
    /// # Panics
    ///
    /// When `runs` is zero or exceeds the retained ring capacity.
    pub(crate) fn with_runs(
        &self,
        runs: usize,
        window_from: FrameNumber,
        merged_pixels: u64,
    ) -> Option<WithRuns<'_>> {
        let asked = self.asked_place(runs);
        let width = usize::try_from(self.width).expect("a width fits in usize");
        let plain = self.winning_plain_counts(runs, merged_pixels);
        (plain.is_some() || asked.newest >= window_from).then(|| WithRuns {
            plain,
            band_runs: self.run_source(asked.place),
            offset: 0,
            len: self.pixels,
            uniform_band: None,
            uniform_all: &self.uniform,
            band_newest_all: &self.band_newest,
            block_newest_all: &self.block_newest,
            place: asked.place,
            band_newest: asked.newest,
            place_newest_band: None,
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
    /// pixel reuse their cached [`FlashArea`] in O(1). When the exact pixel count
    /// is already tracked by the monotonic frame histogram, only the outer
    /// bounding box edges are scanned, skipping the interior completely.
    #[expect(
        clippy::too_many_lines,
        reason = "combines O(boundary) bounding-box scan when histogram count is known with the general cached band fallback"
    )]
    pub(crate) fn flash_area_as_applied_cached(
        &mut self,
        runs: usize,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> FlashArea {
        let asked = self.asked_place(runs);
        if !self.bs.is_empty() {
            if asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
                return FlashArea::default();
            }
            let mut area = self.flash_area_at_frame_parallel(
                None,
                asked.place,
                None,
                self.last_recorded_frame,
                window_from,
                bands,
            );
            area.under = [area.pixels; RunReadings::COUNT];
            return area;
        }
        if self.heads.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return FlashArea::default();
        }
        let width = usize::try_from(self.width).expect("a width fits in usize");
        assert_eq!(bands.width(), width, "bands of frames as wide as the rings");
        let aligned_blocks = width.is_multiple_of(RING_BLOCK);
        if aligned_blocks && let Some(pixels) = self.active_pixels(runs, window_from) {
            if pixels == 0 {
                return FlashArea::default();
            }
            if let Some(bounds) = self.active_bounds_aligned(asked.place, window_from) {
                return FlashArea {
                    pixels,
                    bounds: Some(bounds),
                    under: [pixels; RunReadings::COUNT],
                };
            }
        }
        let is_direct = self.is_direct(asked.place);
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
        let band_pixels = width * crate::bands::BAND_ROWS;
        let runs_all = if asked.place == 0 {
            RunSource::Heads(&self.heads)
        } else if is_direct {
            RunSource::Plane(&self.places[asked.place])
        } else {
            RunSource::Packed {
                slots: &self.heads,
                place: asked.place,
            }
        };
        let mut jobs: Vec<(usize, RunSource<'_>)> = Vec::new();
        for (index, head_band) in bands.of(&self.heads).enumerate() {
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
            jobs.push((
                index,
                runs_all.band_at(index * band_pixels, head_band.len()),
            ));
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

    /// Computes the exact bounding box of all active pixels at `place` for `window_from`
    /// by scanning inward from the four edges instead of traversing the interior.
    #[expect(
        clippy::too_many_lines,
        reason = "four-edge early-exit bounding box search over aligned 64-pixel blocks"
    )]
    fn active_bounds_aligned(&self, place: usize, window_from: FrameNumber) -> Option<Bounds> {
        #[inline]
        fn block_mask(
            runs: RunSource<'_>,
            uniform_band: &[bool],
            place_newest: &[FrameNumber],
            block_idx: usize,
            first: usize,
            window_from: FrameNumber,
            min_packed: u32,
        ) -> u64 {
            if place_newest[block_idx] < window_from {
                return 0;
            }
            if uniform_band[block_idx] {
                if runs.get(first).0 >= min_packed {
                    u64::MAX
                } else {
                    0
                }
            } else {
                runs.active_mask_64_only(first, window_from)
            }
        }

        let width = usize::try_from(self.width).expect("a width fits in usize");
        let blocks_per_row = width / RING_BLOCK;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let num_bands = self.uniform.len();
        let min_packed = window_from << Run::FLAG_BITS;
        let runs_all = self.run_source(place);

        let mut top_band = 0_usize;
        let mut top = usize::MAX;
        let mut left = usize::MAX;
        let mut right = 0_usize;

        'find_top: for band_idx in 0..num_bands {
            if self.band_newest[band_idx][place] < window_from {
                continue;
            }
            let band_start = band_idx * band_pixels;
            let band_len = band_pixels.min(self.pixels - band_start);
            let rows = band_len / width;
            let first_row = Bands::first_row(band_idx);
            let runs = runs_all.band_at(band_start, band_len);
            let uniform_band = &self.uniform[band_idx];
            let num_blocks = uniform_band.len();
            let place_newest = &self.block_newest[band_idx][place * num_blocks..][..num_blocks];
            for row in 0..rows {
                let row_blk = row * blocks_per_row;
                for blk in 0..blocks_per_row {
                    let mask = block_mask(
                        runs,
                        uniform_band,
                        place_newest,
                        row_blk + blk,
                        row * width + blk * RING_BLOCK,
                        window_from,
                        min_packed,
                    );
                    if mask != 0 {
                        top_band = band_idx;
                        top = first_row + row;
                        left = blk * RING_BLOCK + mask.trailing_zeros() as usize;
                        right = blk * RING_BLOCK + RING_BLOCK - mask.leading_zeros() as usize;
                        for rblk in (blk + 1..blocks_per_row).rev() {
                            let rmask = block_mask(
                                runs,
                                uniform_band,
                                place_newest,
                                row_blk + rblk,
                                row * width + rblk * RING_BLOCK,
                                window_from,
                                min_packed,
                            );
                            if rmask != 0 {
                                right =
                                    rblk * RING_BLOCK + RING_BLOCK - rmask.leading_zeros() as usize;
                                break;
                            }
                        }
                        break 'find_top;
                    }
                }
            }
        }
        if top == usize::MAX {
            return None;
        }

        let mut bottom_band = top_band;
        let mut bottom = top + 1;

        'find_bottom: for band_idx in (top_band..num_bands).rev() {
            if self.band_newest[band_idx][place] < window_from {
                continue;
            }
            let band_start = band_idx * band_pixels;
            let band_len = band_pixels.min(self.pixels - band_start);
            let rows = band_len / width;
            let first_row = Bands::first_row(band_idx);
            let runs = runs_all.band_at(band_start, band_len);
            let uniform_band = &self.uniform[band_idx];
            let num_blocks = uniform_band.len();
            let place_newest = &self.block_newest[band_idx][place * num_blocks..][..num_blocks];
            for row in (0..rows).rev() {
                let global_row = first_row + row;
                if global_row <= top {
                    break 'find_bottom;
                }
                let row_blk = row * blocks_per_row;
                for blk in 0..blocks_per_row {
                    let mask = block_mask(
                        runs,
                        uniform_band,
                        place_newest,
                        row_blk + blk,
                        row * width + blk * RING_BLOCK,
                        window_from,
                        min_packed,
                    );
                    if mask != 0 {
                        bottom_band = band_idx;
                        bottom = global_row + 1;
                        left = left.min(blk * RING_BLOCK + mask.trailing_zeros() as usize);
                        right = right
                            .max(blk * RING_BLOCK + RING_BLOCK - mask.leading_zeros() as usize);
                        let min_rblk = (right / RING_BLOCK).max(blk + 1);
                        for rblk in (min_rblk..blocks_per_row).rev() {
                            let rmask = block_mask(
                                runs,
                                uniform_band,
                                place_newest,
                                row_blk + rblk,
                                row * width + rblk * RING_BLOCK,
                                window_from,
                                min_packed,
                            );
                            if rmask != 0 {
                                right = right.max(
                                    rblk * RING_BLOCK + RING_BLOCK - rmask.leading_zeros() as usize,
                                );
                                break;
                            }
                        }
                        break 'find_bottom;
                    }
                }
            }
        }

        if left > 0 || right < width {
            'find_lr: for band_idx in top_band..=bottom_band {
                if self.band_newest[band_idx][place] < window_from {
                    continue;
                }
                let band_start = band_idx * band_pixels;
                let band_len = band_pixels.min(self.pixels - band_start);
                let rows = band_len / width;
                let first_row = Bands::first_row(band_idx);
                let runs = runs_all.band_at(band_start, band_len);
                let uniform_band = &self.uniform[band_idx];
                let num_blocks = uniform_band.len();
                let place_newest = &self.block_newest[band_idx][place * num_blocks..][..num_blocks];
                for row in 0..rows {
                    let global_row = first_row + row;
                    if global_row <= top || global_row + 1 >= bottom {
                        continue;
                    }
                    let row_blk = row * blocks_per_row;
                    if left > 0 {
                        let max_blk = left.div_ceil(RING_BLOCK);
                        for blk in 0..max_blk {
                            let mask = block_mask(
                                runs,
                                uniform_band,
                                place_newest,
                                row_blk + blk,
                                row * width + blk * RING_BLOCK,
                                window_from,
                                min_packed,
                            );
                            if mask != 0 {
                                left = left.min(blk * RING_BLOCK + mask.trailing_zeros() as usize);
                                break;
                            }
                        }
                    }
                    if right < width {
                        let min_blk = right / RING_BLOCK;
                        for rblk in (min_blk..blocks_per_row).rev() {
                            let rmask = block_mask(
                                runs,
                                uniform_band,
                                place_newest,
                                row_blk + rblk,
                                row * width + rblk * RING_BLOCK,
                                window_from,
                                min_packed,
                            );
                            if rmask != 0 {
                                right = right.max(
                                    rblk * RING_BLOCK + RING_BLOCK - rmask.leading_zeros() as usize,
                                );
                                break;
                            }
                        }
                    }
                    if left == 0 && right == width {
                        break 'find_lr;
                    }
                }
            }
        }

        Some(Bounds {
            top: u32::try_from(top).expect("row fits u32"),
            bottom: u32::try_from(bottom).expect("row fits u32"),
            left: u32::try_from(left).expect("col fits u32"),
            right: u32::try_from(right).expect("col fits u32"),
        })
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
        if !self.bs.is_empty() {
            if asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
                return FlashArea::default();
            }
            let edge_frames = if count_under_readings {
                self.leading_edge_frames()
            } else {
                None
            };
            let mut area = self.flash_area_at_frame_parallel(
                None,
                asked.place,
                edge_frames,
                self.bs[0].last_now,
                window_from,
                bands,
            );
            if !count_under_readings {
                area.under = [area.pixels; RunReadings::COUNT];
            }
            return area;
        }
        if self.heads.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
            return FlashArea::default();
        }
        let min_packed = window_from << Run::FLAG_BITS;
        let width = usize::try_from(self.width).expect("a width fits in usize");
        assert_eq!(bands.width(), width, "bands of frames as wide as the rings");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let readings_matter = count_under_readings && self.readings_matter(window_from);
        let close_all = if readings_matter {
            self.close_source()
        } else {
            CloseSource::None
        };
        let runs_all = self.run_source(asked.place);
        let jobs: Vec<_> = bands
            .of(&self.heads)
            .enumerate()
            .filter(|&(index, _)| self.band_newest[index][asked.place] >= window_from)
            .map(|(index, head_band)| {
                let start = index * band_pixels;
                let len = head_band.len();
                (
                    index,
                    runs_all.band_at(start, len),
                    close_all.band_at(start, len),
                )
            })
            .collect();
        if jobs.is_empty() {
            return FlashArea::default();
        }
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
    pub(crate) fn flashing_since_parallel(
        &self,
        runs: usize,
        window_from: FrameNumber,
        readings: RunReadings,
        from_the_oldest_run: bool,
        bands: &Bands,
    ) -> Option<Since> {
        let place = runs - 1;
        self.fold_bands_with_runs(
            runs,
            window_from,
            bands,
            || None::<Since>,
            |since, pixel, _, _| {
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
            },
        )
        .into_iter()
        .flatten()
        .reduce(|a, b| Since {
            frame: a.frame.min(b.frame),
            ring_was_full: a.ring_was_full || b.ring_was_full,
        })
    }

    #[cfg(test)]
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
        let older = (place..self.ring).position(|p| self.run_at(rep, p).frame() < window_from);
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
    /// Counts in the plain ISO window when it supplied the reported area.
    plain: Option<&'a [u32]>,
    band_runs: RunSource<'a>,
    offset: usize,
    len: usize,
    uniform_band: Option<&'a [bool]>,
    uniform_all: &'a [Vec<bool>],
    band_newest_all: &'a [Vec<FrameNumber>],
    block_newest_all: &'a [Vec<FrameNumber>],
    place: usize,
    band_newest: FrameNumber,
    place_newest_band: Option<&'a [FrameNumber]>,
    band_pixels: usize,
    window_from: FrameNumber,
}

impl WithRuns<'_> {
    /// The same for each band of rows, in the order of the bands.
    pub(crate) fn bands(self, bands: &Bands) -> impl Iterator<Item = Self> {
        let window_from = self.window_from;
        let uniform_all = self.uniform_all;
        let band_newest_all = self.band_newest_all;
        let block_newest_all = self.block_newest_all;
        let place = self.place;
        let band_pixels = self.band_pixels;
        let band_runs = self.band_runs;
        let step = bands.width() * crate::bands::BAND_ROWS;
        (0..self.len)
            .step_by(step)
            .enumerate()
            .map(move |(band_idx, start)| {
                let len = step.min(self.len - start);
                let uniform_band = uniform_all.get(band_idx).map(Vec::as_slice);
                let band_newest = band_newest_all
                    .get(band_idx)
                    .and_then(|v| v.get(place))
                    .copied()
                    .unwrap_or(window_from);
                let place_newest_band = uniform_band.and_then(|u| {
                    let n = u.len();
                    block_newest_all
                        .get(band_idx)
                        .and_then(|v| v.get(place * n..(place + 1) * n))
                });
                Self {
                    plain: self.plain.map(|counts| &counts[start..start + len]),
                    band_runs: band_runs.band_at(start, len),
                    offset: 0,
                    len,
                    uniform_band,
                    uniform_all: &[],
                    band_newest_all: &[],
                    block_newest_all: &[],
                    place,
                    band_newest,
                    place_newest_band,
                    band_pixels,
                    window_from,
                }
            })
    }

    /// Whether no pixel in this band has enough runs inside the counting window.
    #[inline]
    pub(crate) fn band_inactive(self) -> bool {
        self.plain.is_none() && self.band_newest < self.window_from
    }

    /// Returns the 64-bit active mask for 64-pixel aligned block `block` within this band.
    #[inline]
    pub(crate) fn block_active_mask_64(self, block: usize) -> u64 {
        if self.plain.is_some() {
            let base = block * RING_BLOCK;
            return (0..RING_BLOCK.min(self.len - base)).fold(0, |mask, bit| {
                mask | (u64::from(self.has(base + bit)) << bit)
            });
        }
        if let Some(newest) = self.place_newest_band
            && newest[block] < self.window_from
        {
            return 0;
        }
        let base = block * RING_BLOCK;
        if let Some(uniform) = self.uniform_band
            && uniform[block]
        {
            return if self.band_runs.get(base).frame() >= self.window_from {
                u64::MAX
            } else {
                0
            };
        }
        self.band_runs.active_mask_64_only(base, self.window_from)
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
        if let Some(counts) = self.plain {
            let count = counts[in_band];
            return count as usize > self.place && count < crate::rule_set::ISO_UNCOUNTED_RUNS;
        }
        let run = if let Some(uniform) = self.uniform_band {
            let block = in_band / RING_BLOCK;
            if uniform[block] {
                self.band_runs.get(block * RING_BLOCK)
            } else {
                self.band_runs.get(in_band)
            }
        } else if !self.uniform_all.is_empty() {
            let band = in_band / self.band_pixels;
            let pos = in_band - band * self.band_pixels;
            let block = pos / RING_BLOCK;
            if self.uniform_all[band][block] {
                self.band_runs
                    .get(band * self.band_pixels + block * RING_BLOCK)
            } else {
                self.band_runs.get(in_band)
            }
        } else {
            self.band_runs.get(in_band)
        };
        // The places of a ring are in the order of their frames, so when
        // the run at this place is inside the window, all the newer ones
        // are.
        run.frame() >= self.window_from
    }
}

// A block shares one update only while its complete transition history agrees.
// See docs/adr/0375-reuse-flash-measurements-while-their-inputs-agree.md.
pub(super) const RING_BLOCK: usize = 64;
const RING_BLOCK_U64: u64 = 64;

fn area_of_aligned_band_only(
    runs_of_band: RunSource<'_>,
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
) -> FlashArea {
    let mut area = FlashArea::default();
    let mut block_idx = 0;
    let rows = runs_of_band.len() / width;
    let blocks_per_row = width / RING_BLOCK;
    for row in 0..rows {
        let mut col = 0;
        for _ in 0..blocks_per_row {
            if place_newest[block_idx] >= window_from {
                let first = row * width + col;
                if uniform_band[block_idx] {
                    let run = runs_of_band.get(first);
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + RING_BLOCK, RING_BLOCK);
                    }
                } else {
                    let mask = runs_of_band.active_mask_64_only(first, window_from);
                    if mask != 0 {
                        let count = mask.count_ones() as usize;
                        let left = mask.trailing_zeros() as usize;
                        let right = RING_BLOCK - mask.leading_zeros() as usize;
                        area.include_row(first_row + row, col + left, col + right, count);
                    }
                }
            }
            block_idx += 1;
            col += RING_BLOCK;
        }
    }
    area
}

fn area_of_aligned_band_min(
    runs_of_band: RunSource<'_>,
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
    let rows = runs_of_band.len() / width;
    let blocks_per_row = width / RING_BLOCK;
    for row in 0..rows {
        let mut col = 0;
        for _ in 0..blocks_per_row {
            if place_newest[block_idx] >= window_from {
                let first = row * width + col;
                if uniform_band[block_idx] {
                    let run = runs_of_band.get(first);
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + RING_BLOCK, RING_BLOCK);
                        min_active = min_active.min(run.frame());
                    }
                } else {
                    let (mask, block_min) =
                        runs_of_band.active_mask_64(first, window_from, min_packed);
                    if mask != 0 {
                        let count = mask.count_ones() as usize;
                        let left = mask.trailing_zeros() as usize;
                        let right = RING_BLOCK - mask.leading_zeros() as usize;
                        area.include_row(first_row + row, col + left, col + right, count);
                        min_active = min_active.min(block_min);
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
    runs_of_band: RunSource<'_>,
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
) -> (FlashArea, FrameNumber) {
    let mut area = FlashArea::default();
    let mut min_active = FrameNumber::MAX;
    let rows = runs_of_band.len() / width;
    let mut scratch = [Run::NONE; RING_BLOCK];
    for row in 0..rows {
        let mut col = 0;
        while col < width {
            let first = row * width + col;
            let len = (RING_BLOCK - first % RING_BLOCK).min(width - col);
            let block_idx = first / RING_BLOCK;
            if place_newest[block_idx] >= window_from {
                if uniform_band[block_idx] {
                    let run = runs_of_band.get(block_idx * RING_BLOCK);
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + len, len);
                        min_active = min_active.min(run.frame());
                    }
                } else {
                    let block = runs_of_band.slice(first, len, window_from, &mut scratch);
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
    runs_of_band: RunSource<'_>,
    close: CloseSource<'_>,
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
    let rows = runs_of_band.len() / width;
    let blocks_per_row = width / RING_BLOCK;
    let mut scratch = [Run::NONE; RING_BLOCK];
    for row in 0..rows {
        let mut col = 0;
        for _ in 0..blocks_per_row {
            if place_newest[block_idx] >= window_from {
                let first = row * width + col;
                if uniform_band[block_idx] {
                    let run = runs_of_band.get(first);
                    if run.0 >= min_packed {
                        area.include_row(first_row + row, col, col + RING_BLOCK, RING_BLOCK);
                        if readings_matter {
                            let kept = kept_under(run, close.get(first), window_from);
                            for (under, kept) in area.under.iter_mut().zip(kept) {
                                if kept {
                                    *under += RING_BLOCK_U64;
                                }
                            }
                        }
                    }
                } else {
                    let block_arr = runs_of_band.block_64(first, window_from, &mut scratch);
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
                                    close.get(first + offset),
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
    runs_of_band: RunSource<'_>,
    close: CloseSource<'_>,
    uniform_band: &[bool],
    place_newest: &[FrameNumber],
    width: usize,
    first_row: usize,
    window_from: FrameNumber,
    min_packed: u32,
    readings_matter: bool,
) -> FlashArea {
    let mut area = FlashArea::default();
    let rows = runs_of_band.len() / width;
    let mut scratch = [Run::NONE; RING_BLOCK];
    for row in 0..rows {
        let mut col = 0;
        while col < width {
            let first = row * width + col;
            let len = (RING_BLOCK - first % RING_BLOCK).min(width - col);
            let block_idx = first / RING_BLOCK;
            if place_newest[block_idx] < window_from {
                col += len;
                continue;
            }
            if uniform_band[block_idx] {
                let rep = block_idx * RING_BLOCK;
                let run = runs_of_band.get(rep);
                if run.0 >= min_packed {
                    area.include_row(first_row + row, col, col + len, len);
                    if readings_matter {
                        let kept = kept_under(run, close.get(rep), window_from);
                        for (under, kept) in area.under.iter_mut().zip(kept) {
                            if kept {
                                *under += u64::try_from(len).expect("one ring block");
                            }
                        }
                    }
                }
            } else {
                let block = runs_of_band.slice(first, len, window_from, &mut scratch);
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
                                    close.get(first + left + offset),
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
    pub(crate) now: FrameNumber,
    pub(crate) window_from: FrameNumber,
    keep_floor: FrameNumber,
    merge_from: Option<FrameNumber>,
    edge_frames: Option<u32>,
    hist_span: usize,
    track_hist: bool,
}

impl BandRecordPlan {
    /// Builds a packed-mode recording plan for one frame in a multi-frame batch.
    pub(crate) const fn for_packed(
        now: FrameNumber,
        window_from: FrameNumber,
        hist_span: usize,
    ) -> Self {
        Self {
            now,
            window_from,
            keep_floor: window_from,
            merge_from: None,
            edge_frames: None,
            hist_span,
            track_hist: true,
        }
    }

    /// Whether this recording plan tracks a non-empty per-frame histogram.
    #[inline]
    pub(crate) const fn tracks_hist(&self) -> bool {
        self.track_hist && self.hist_span > 0
    }
}

const BS_DET_UNKNOWN: u8 = 0;
const BS_DET_NONE: u8 = 1;
const BS_DET_ALL: u8 = 2;
const BS_DET_MIXED: u8 = 3;

#[inline]
fn compute_det_state(detached: &[u64], blk0: usize, blk1: usize) -> u8 {
    let bw0 = blk0 >> 6;
    let bw1 = (blk1 - 1) >> 6;
    let mut all_detached = true;
    let mut none_detached = true;
    for (bw, &det_w) in detached.iter().enumerate().take(bw1 + 1).skip(bw0) {
        let word_start = bw * 64;
        let mut need = !0_u64;
        if blk0 > word_start {
            need &= !0_u64 << (blk0 - word_start);
        }
        if blk1 < word_start + 64 {
            need &= (1_u64 << (blk1 - word_start)) - 1;
        }
        let d = det_w & need;
        if d != need {
            all_detached = false;
        }
        if d != 0 {
            none_detached = false;
        }
    }
    if none_detached {
        BS_DET_NONE
    } else if all_detached {
        BS_DET_ALL
    } else {
        BS_DET_MIXED
    }
}

/// Mutable handle to one band of a [`Counter`] for fused per-band updates.
pub(crate) struct BandRing<'a> {
    direct: u32,
    block_newest: &'a mut [FrameNumber],
    uniform: &'a mut [bool],
    heads: &'a mut [HeadSlot],
    spill: &'a mut [u16],
    spill_active: &'a mut [u8],
    places: RingPlaces<'a>,
    close: Option<&'a mut [[Run; 2]]>,
    bs: Option<&'a mut super::counting_bs::BitSlicedBand>,
    bs_blk0: usize,
    bs_blk1: usize,
    bs_cur_wf: FrameNumber,
    bs_last_now: FrameNumber,
    bs_ring: usize,
    bs_band_newest: [FrameNumber; 11],
    bs_det_state: u8,
}

/// Reusable per-worker scratch buffers for zero-allocation packed departure accumulation
/// across 2-row tiles in [`BandRing::record_twin_group_into`] and [`BandRing::record_into`].
#[derive(Debug, Default)]
pub(crate) struct TwinDepScratch {
    shared: [[i32; 32]; 11],
    p_det: [[i32; 32]; 11],
    t_det: [[[i32; 32]; 11]; 4],
}

/// Cached per-block active/without-pause/under masks produced by a twin parent's
/// [`BandRing::over_snapshot_tile`] so attached children skip rescanning `parent.heads`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SnapBlockCache {
    pub(super) active_mask: u64,
    pub(super) wo_mask: u64,
    pub(super) under: [u64; 4],
}

/// One twin counter band paired with a parent [`BandRing`] using compact 64-pixel `(rise, fall)`
/// bitsets directly.
pub(crate) struct TwinBandBits<'a, 'r, 't> {
    pub(crate) ring: &'a mut BandRing<'r>,
    pub(crate) rise: &'t [u64],
    pub(crate) fall: &'t [u64],
    pub(crate) any: bool,
    /// Optional non-zero block bitmap (`bit b = (rise[b] | fall[b]) != 0` when tile has `<= 64` blocks).
    pub(crate) nz_blocks: Option<u64>,
    /// True when the detector already proved `rise == parent_rise && fall == parent_fall` on this tile.
    pub(crate) known_same_inputs: bool,
    pub(crate) detached: &'a mut [u64],
}

/// One twin counter band paired with a parent [`BandRing`] for block-shared packed recording.
pub(crate) struct TwinBand<'a, 'r, 't> {
    pub(crate) ring: &'a mut BandRing<'r>,
    pub(crate) transitions: &'t [Option<Direction>],
    pub(crate) tr_masks: Option<&'t [u64]>,
    pub(crate) any: bool,
    pub(crate) detached: &'a mut [u64],
    /// When `true`, equal 64-pixel transition bitmasks guarantee identical transition directions
    /// on any block where `split` (if provided) is zero.
    pub(crate) mask_eq_sufficient: bool,
}

impl BandRing<'_> {
    /// Whether this band handle uses packed `direct == 1` `HeadSlot` storage.
    #[inline]
    pub(crate) const fn is_packed_direct(&self) -> bool {
        self.direct == 1
    }

    /// Copies block `block_idx` (`heads`, `spill`, and `uniform`) from `parent` before `parent` is mutated.
    #[inline]
    fn copy_block_from(
        &mut self,
        parent_heads: &[HeadSlot],
        parent_spill: &[u16],
        parent_spill_active: &[u8],
        parent_uniform: &[bool],
        block_idx: usize,
        range: core::ops::Range<usize>,
    ) {
        self.heads[range.clone()].copy_from_slice(&parent_heads[range.clone()]);
        if !self.spill.is_empty() && !parent_spill.is_empty() {
            let p_act = parent_spill_active[block_idx];
            if p_act != 0 {
                self.spill[range.clone()].copy_from_slice(&parent_spill[range]);
                self.spill_active[block_idx] = 1;
            } else if self.spill_active[block_idx] != 0 {
                self.spill[range].fill(0);
                self.spill_active[block_idx] = 0;
            }
        }
        self.uniform[block_idx] = parent_uniform[block_idx];
    }

    /// Records a parent [`BandRing`] together with up to 4 block-shared packed (`direct == 1`)
    /// twin [`BandRing`]s in a single pass, accumulating departures directly into `out_slots`
    /// without per-tile heap allocations.
    #[expect(
        clippy::too_many_arguments,
        reason = "block-shared packed twin recording shares block transition masks, parent updates, and per-twin departure histograms"
    )]
    pub(crate) fn record_twin_group_into(
        &mut self,
        parent_tr: &[Option<Direction>],
        parent_masks: Option<&[u64]>,
        parent_any: bool,
        split: Option<&[u64]>,
        blk_base: usize,
        twins: &mut [TwinBand<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
        dep_scratch: &mut TwinDepScratch,
    ) {
        debug_assert!(twins.len() <= 4);
        if self.bs.is_some() {
            self.record_twin_group_bs(
                parent_tr,
                parent_masks,
                parent_any,
                blk_base,
                twins,
                plan,
                out_slots,
                parent_bpos,
                child_bpos,
            );
            return;
        }
        let any_twin = twins.iter().any(|t| t.any);
        if !parent_any && !any_twin {
            return;
        }
        let max_ring = twins
            .iter()
            .map(|t| t.ring.places.len())
            .fold(self.places.len(), usize::max);
        if max_ring <= 7 {
            self.record_twin_group_const::<7>(
                parent_tr,
                parent_masks,
                parent_any,
                split,
                blk_base,
                twins,
                plan,
                out_slots,
                parent_bpos,
                child_bpos,
                dep_scratch,
            );
        } else {
            self.record_twin_group_const::<11>(
                parent_tr,
                parent_masks,
                parent_any,
                split,
                blk_base,
                twins,
                plan,
                out_slots,
                parent_bpos,
                child_bpos,
                dep_scratch,
            );
        }
    }

    /// Zero-allocation standalone packed (`direct == 1`) tile recording directly into `out_slot`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::if_not_else,
        clippy::similar_names,
        reason = "monomorphized MAX_RING=7/11 block-shared packed recording loop"
    )]
    fn record_twin_group_const<const MAX_RING: usize>(
        &mut self,
        parent_tr: &[Option<Direction>],
        parent_masks: Option<&[u64]>,
        parent_any: bool,
        split: Option<&[u64]>,
        blk_base: usize,
        twins: &mut [TwinBand<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
        dep_scratch: &mut TwinDepScratch,
    ) {
        let now = plan.now;
        let window_from = plan.window_from;
        let span = plan.hist_span;
        let live_mask = (1_u32 << span) - 1;
        let num_blocks = self.uniform.len();
        let parent_ring = self.places.len();
        let num_twins = twins.len();

        let block_mask_of =
            |tr: &[Option<Direction>], masks: Option<&[u64]>, idx: usize, any: bool| -> u64 {
                if !any {
                    return 0;
                }
                if let Some(ms) = masks {
                    return ms[idx];
                }
                let first = idx * RING_BLOCK;
                let blk = &tr[first..(first + RING_BLOCK).min(tr.len())];
                if let Ok(array) = <&[Option<Direction>; 64]>::try_from(blk) {
                    if *array == [None; 64] {
                        return 0;
                    }
                    let flags = array.map(|e| u8::from(e.is_some()));
                    super::detection::pack_flags_64(&flags, 64)
                } else {
                    super::mask_of(blk, Option::is_some)
                }
            };

        if num_twins == 1 {
            // Zero-allocation 1-twin path using caller-owned `TwinDepScratch`, lazily zeroing
            // only active `[0..MAX_RING][0..span]` slices when a block actually fires.
            let shared_dep = &mut dep_scratch.shared;
            let p_det_dep = &mut dep_scratch.p_det;
            let t0_det_dep = &mut dep_scratch.t_det[0];
            let mut p_ins = 0_i32;
            let mut p_paused = 0_u64;
            let mut p_band_max = [0_u32; MAX_RING];
            let mut t0_ins = 0_i32;
            let mut t0_paused = 0_u64;
            let mut t0_band_max = [0_u32; MAX_RING];
            let mut t0_had_work = false;
            let t0_ring = twins[0].ring.places.len();
            let t0_any = twins[0].any;
            let t0_mask_eq = twins[0].mask_eq_sufficient;
            let mut any_shared = false;
            let mut any_p_det = false;
            let mut any_t0_det = false;
            for index in 0..num_blocks {
                let pm = block_mask_of(parent_tr, parent_masks, index, parent_any);
                let tm = block_mask_of(twins[0].transitions, twins[0].tr_masks, index, t0_any);
                if pm == 0 && tm == 0 {
                    continue;
                }
                let first = index * RING_BLOCK;
                let end = (first + RING_BLOCK).min(parent_tr.len());
                let range = first..end;
                let gidx = blk_base + index;
                let word_i = gidx >> 6;
                let bit = 1_u64 << (gidx & 63);
                let is_detached = (twins[0].detached[word_i] & bit) != 0;
                let attached = if !is_detached {
                    let block_split = split.map_or(0, |s| s[index]);
                    let equal = tm == pm
                        && ((t0_mask_eq && block_split == 0)
                            || crate::bands::same(
                                &twins[0].transitions[range.clone()],
                                &parent_tr[range.clone()],
                            ));
                    if equal {
                        true
                    } else {
                        twins[0].detached[word_i] |= bit;
                        twins[0].ring.copy_block_from(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            range.clone(),
                        );
                        false
                    }
                } else {
                    false
                };
                if attached {
                    if !any_shared {
                        any_shared = true;
                        for row in &mut shared_dep[..MAX_RING] {
                            row[..span].fill(0);
                        }
                    }
                    let (starts, paused, newest) = record_packed_direct1_block::<MAX_RING>(
                        self.heads,
                        self.spill,
                        self.spill_active,
                        self.uniform,
                        index,
                        &parent_tr[range.clone()],
                        pm,
                        now,
                        window_from,
                        live_mask,
                        span,
                        |rank, age, weight| {
                            shared_dep[rank][age] += weight;
                        },
                    );
                    p_ins += starts;
                    p_paused += paused;
                    t0_had_work = true;
                    t0_ins += starts;
                    t0_paused += paused;
                    store_block_newest(
                        self.block_newest,
                        num_blocks,
                        index,
                        &newest[..parent_ring],
                        &mut p_band_max[..parent_ring],
                    );
                    store_block_newest(
                        twins[0].ring.block_newest,
                        num_blocks,
                        index,
                        &newest[..t0_ring],
                        &mut t0_band_max[..t0_ring],
                    );
                } else {
                    if pm != 0 {
                        if !any_p_det {
                            any_p_det = true;
                            for row in &mut p_det_dep[..parent_ring] {
                                row[..span].fill(0);
                            }
                        }
                        let (starts, paused, newest) = record_packed_direct1_block::<MAX_RING>(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            &parent_tr[range.clone()],
                            pm,
                            now,
                            window_from,
                            live_mask,
                            span,
                            |rank, age, weight| {
                                p_det_dep[rank][age] += weight;
                            },
                        );
                        p_ins += starts;
                        p_paused += paused;
                        store_block_newest(
                            self.block_newest,
                            num_blocks,
                            index,
                            &newest[..parent_ring],
                            &mut p_band_max[..parent_ring],
                        );
                    }
                    if tm != 0 {
                        t0_had_work = true;
                        if !any_t0_det {
                            any_t0_det = true;
                            for row in &mut t0_det_dep[..t0_ring] {
                                row[..span].fill(0);
                            }
                        }
                        let (starts, paused, newest) = record_packed_direct1_block::<MAX_RING>(
                            twins[0].ring.heads,
                            twins[0].ring.spill,
                            twins[0].ring.spill_active,
                            twins[0].ring.uniform,
                            index,
                            &twins[0].transitions[range.clone()],
                            tm,
                            now,
                            window_from,
                            live_mask,
                            span,
                            |rank, age, weight| {
                                t0_det_dep[rank][age] += weight;
                            },
                        );
                        t0_ins += starts;
                        t0_paused += paused;
                        store_block_newest(
                            twins[0].ring.block_newest,
                            num_blocks,
                            index,
                            &newest[..t0_ring],
                            &mut t0_band_max[..t0_ring],
                        );
                    }
                }
            }
            if parent_any {
                if !any_p_det {
                    if any_shared {
                        Recorded::accumulate_departures(
                            &mut out_slots[parent_bpos],
                            parent_ring,
                            span,
                            p_ins,
                            p_paused,
                            &p_band_max,
                            &shared_dep[..parent_ring],
                        );
                    }
                } else {
                    if any_shared && p_ins > 0 {
                        let max_r = p_band_max[..parent_ring]
                            .iter()
                            .rposition(|&f| f > 0)
                            .map_or(0, |i| i + 1);
                        for rank in 0..max_r {
                            for age in 0..span {
                                p_det_dep[rank][age] += shared_dep[rank][age];
                            }
                        }
                    }
                    Recorded::accumulate_departures(
                        &mut out_slots[parent_bpos],
                        parent_ring,
                        span,
                        p_ins,
                        p_paused,
                        &p_band_max,
                        &p_det_dep[..parent_ring],
                    );
                }
            }
            if t0_had_work {
                if !any_t0_det {
                    if any_shared {
                        Recorded::accumulate_departures(
                            &mut out_slots[child_bpos[0]],
                            t0_ring,
                            span,
                            t0_ins,
                            t0_paused,
                            &t0_band_max,
                            &shared_dep[..t0_ring],
                        );
                    }
                } else {
                    if any_shared && t0_ins > 0 {
                        let max_r = t0_band_max[..t0_ring]
                            .iter()
                            .rposition(|&f| f > 0)
                            .map_or(0, |i| i + 1);
                        for rank in 0..max_r {
                            for age in 0..span {
                                t0_det_dep[rank][age] += shared_dep[rank][age];
                            }
                        }
                    }
                    Recorded::accumulate_departures(
                        &mut out_slots[child_bpos[0]],
                        t0_ring,
                        span,
                        t0_ins,
                        t0_paused,
                        &t0_band_max,
                        &t0_det_dep[..t0_ring],
                    );
                }
            }
            return;
        }

        let all_twins_mask = (1_u8 << num_twins) - 1;
        let shared_dep = &mut dep_scratch.shared;
        let p_dep = &mut dep_scratch.p_det;
        let t_dep = &mut dep_scratch.t_det;
        let mut any_shared = false;
        let mut any_p_det = false;
        let mut any_t_det = [false; 4];
        let mut p_ins = 0_i32;
        let mut p_paused = 0_u64;
        let mut p_band_max = [0_u32; MAX_RING];
        let mut t_ins = [0_i32; 4];
        let mut t_paused = [0_u64; 4];
        let mut t_band_max = [[0_u32; MAX_RING]; 4];
        let mut t_had_work = [false; 4];

        for index in 0..num_blocks {
            let pm = block_mask_of(parent_tr, parent_masks, index, parent_any);
            let first = index * RING_BLOCK;
            let end = (first + RING_BLOCK).min(parent_tr.len());
            let range = first..end;
            let block_split = split.map_or(0, |s| s[index]);

            let mut attached_mask = 0_u8;
            let mut tm_arr = [0_u64; 4];
            let mut any_work_this_block = pm != 0;
            for ti in 0..num_twins {
                let tm = block_mask_of(
                    twins[ti].transitions,
                    twins[ti].tr_masks,
                    index,
                    twins[ti].any,
                );
                tm_arr[ti] = tm;
                let gidx = blk_base + index;
                let word_i = gidx >> 6;
                let bit = 1_u64 << (gidx & 63);
                let is_detached = (twins[ti].detached[word_i] & bit) != 0;
                if !is_detached {
                    let equal = tm == pm
                        && (pm == 0
                            || (twins[ti].mask_eq_sufficient && block_split == 0)
                            || crate::bands::same(
                                &twins[ti].transitions[range.clone()],
                                &parent_tr[range.clone()],
                            ));
                    if equal {
                        attached_mask |= 1_u8 << ti;
                    } else {
                        twins[ti].detached[word_i] |= bit;
                        twins[ti].ring.copy_block_from(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            range.clone(),
                        );
                        any_work_this_block |= tm != 0;
                    }
                } else {
                    any_work_this_block |= tm != 0;
                }
            }
            if !any_work_this_block {
                continue;
            }

            if pm != 0 {
                if attached_mask == all_twins_mask {
                    if !any_shared {
                        any_shared = true;
                        for row in &mut shared_dep[..MAX_RING] {
                            row[..span].fill(0);
                        }
                    }
                    let (starts, paused, newest) = record_packed_direct1_block::<MAX_RING>(
                        self.heads,
                        self.spill,
                        self.spill_active,
                        self.uniform,
                        index,
                        &parent_tr[range.clone()],
                        pm,
                        now,
                        window_from,
                        live_mask,
                        span,
                        |rank, age, weight| {
                            shared_dep[rank][age] += weight;
                        },
                    );
                    p_ins += starts;
                    p_paused += paused;
                    store_block_newest(
                        self.block_newest,
                        num_blocks,
                        index,
                        &newest[..parent_ring],
                        &mut p_band_max[..parent_ring],
                    );
                    for ti in 0..num_twins {
                        t_had_work[ti] = true;
                        t_ins[ti] += starts;
                        t_paused[ti] += paused;
                        let tring = twins[ti].ring.places.len();
                        store_block_newest(
                            twins[ti].ring.block_newest,
                            num_blocks,
                            index,
                            &newest[..tring],
                            &mut t_band_max[ti][..tring],
                        );
                    }
                } else {
                    if !any_p_det {
                        any_p_det = true;
                        for row in &mut p_dep[..parent_ring] {
                            row[..span].fill(0);
                        }
                    }
                    let mut am_init = attached_mask;
                    while am_init != 0 {
                        let ti = am_init.trailing_zeros() as usize;
                        am_init &= am_init - 1;
                        if !any_t_det[ti] {
                            any_t_det[ti] = true;
                            let tring = twins[ti].ring.places.len();
                            for row in &mut t_dep[ti][..tring] {
                                row[..span].fill(0);
                            }
                        }
                    }
                    let (starts, paused, newest) = record_packed_direct1_block::<MAX_RING>(
                        self.heads,
                        self.spill,
                        self.spill_active,
                        self.uniform,
                        index,
                        &parent_tr[range.clone()],
                        pm,
                        now,
                        window_from,
                        live_mask,
                        span,
                        |rank, age, weight| {
                            p_dep[rank][age] += weight;
                            let mut am = attached_mask;
                            while am != 0 {
                                let ti = am.trailing_zeros() as usize;
                                am &= am - 1;
                                t_dep[ti][rank][age] += weight;
                            }
                        },
                    );
                    p_ins += starts;
                    p_paused += paused;
                    store_block_newest(
                        self.block_newest,
                        num_blocks,
                        index,
                        &newest[..parent_ring],
                        &mut p_band_max[..parent_ring],
                    );
                    let mut am = attached_mask;
                    while am != 0 {
                        let ti = am.trailing_zeros() as usize;
                        am &= am - 1;
                        t_had_work[ti] = true;
                        t_ins[ti] += starts;
                        t_paused[ti] += paused;
                        let tring = twins[ti].ring.places.len();
                        store_block_newest(
                            twins[ti].ring.block_newest,
                            num_blocks,
                            index,
                            &newest[..tring],
                            &mut t_band_max[ti][..tring],
                        );
                    }
                }
            }

            for ti in 0..num_twins {
                if (attached_mask & (1_u8 << ti)) != 0 || tm_arr[ti] == 0 {
                    continue;
                }
                t_had_work[ti] = true;
                let tring = twins[ti].ring.places.len();
                if !any_t_det[ti] {
                    any_t_det[ti] = true;
                    for row in &mut t_dep[ti][..tring] {
                        row[..span].fill(0);
                    }
                }
                let (starts, paused, newest) = record_packed_direct1_block::<MAX_RING>(
                    twins[ti].ring.heads,
                    twins[ti].ring.spill,
                    twins[ti].ring.spill_active,
                    twins[ti].ring.uniform,
                    index,
                    &twins[ti].transitions[range.clone()],
                    tm_arr[ti],
                    now,
                    window_from,
                    live_mask,
                    span,
                    |rank, age, weight| {
                        t_dep[ti][rank][age] += weight;
                    },
                );
                t_ins[ti] += starts;
                t_paused[ti] += paused;
                store_block_newest(
                    twins[ti].ring.block_newest,
                    num_blocks,
                    index,
                    &newest[..tring],
                    &mut t_band_max[ti][..tring],
                );
            }
        }

        if parent_any {
            if !any_p_det {
                if any_shared {
                    Recorded::accumulate_departures(
                        &mut out_slots[parent_bpos],
                        parent_ring,
                        span,
                        p_ins,
                        p_paused,
                        &p_band_max,
                        &shared_dep[..parent_ring],
                    );
                }
            } else {
                if any_shared && p_ins > 0 {
                    for rank in 0..parent_ring {
                        for age in 0..span {
                            p_dep[rank][age] += shared_dep[rank][age];
                        }
                    }
                }
                Recorded::accumulate_departures(
                    &mut out_slots[parent_bpos],
                    parent_ring,
                    span,
                    p_ins,
                    p_paused,
                    &p_band_max,
                    &p_dep[..parent_ring],
                );
            }
        }
        for ti in 0..num_twins {
            if t_had_work[ti] {
                let tring = twins[ti].ring.places.len();
                if !any_t_det[ti] {
                    if any_shared {
                        Recorded::accumulate_departures(
                            &mut out_slots[child_bpos[ti]],
                            tring,
                            span,
                            t_ins[ti],
                            t_paused[ti],
                            &t_band_max[ti],
                            &shared_dep[..tring],
                        );
                    }
                } else {
                    if any_shared && t_ins[ti] > 0 {
                        for rank in 0..tring {
                            for age in 0..span {
                                t_dep[ti][rank][age] += shared_dep[rank][age];
                            }
                        }
                    }
                    Recorded::accumulate_departures(
                        &mut out_slots[child_bpos[ti]],
                        tring,
                        span,
                        t_ins[ti],
                        t_paused[ti],
                        &t_band_max[ti],
                        &t_dep[ti][..tring],
                    );
                }
            }
        }
    }

    /// Zero-allocation standalone packed (`direct == 1`) tile recording directly from compact
    /// 64-pixel `(rise, fall)` bitsets into `out_slot`.
    #[inline(never)]
    pub(crate) fn record_bits_into(
        &mut self,
        rise: &[u64],
        fall: &[u64],
        plan: BandRecordPlan,
        out_slot: &mut Option<Recorded>,
        dep_scratch: &mut TwinDepScratch,
    ) {
        self.record_bits_into_nz(rise, fall, None, plan, out_slot, dep_scratch);
    }

    #[inline(never)]
    pub(crate) fn record_bits_into_nz(
        &mut self,
        rise: &[u64],
        fall: &[u64],
        nz_blocks: Option<u64>,
        plan: BandRecordPlan,
        out_slot: &mut Option<Recorded>,
        dep_scratch: &mut TwinDepScratch,
    ) {
        if self.bs.is_some() {
            self.record_bits_bs(rise, fall, nz_blocks, plan, out_slot);
            return;
        }
        let ring_len = self.places.len();
        debug_assert_eq!(self.direct, 1);
        debug_assert!(ring_len <= 11);
        debug_assert!(plan.edge_frames.is_none() && plan.merge_from.is_none());
        if ring_len <= 7 {
            self.record_direct1_into_const_bits::<7>(rise, fall, plan, out_slot, dep_scratch);
        } else {
            self.record_direct1_into_const_bits::<11>(rise, fall, plan, out_slot, dep_scratch);
        }
    }

    #[inline(never)]
    fn record_direct1_into_const_bits<const MAX_RING: usize>(
        &mut self,
        rise: &[u64],
        fall: &[u64],
        plan: BandRecordPlan,
        out_slot: &mut Option<Recorded>,
        dep_scratch: &mut TwinDepScratch,
    ) {
        let now = plan.now;
        let window_from = plan.window_from;
        let span = plan.hist_span;
        let live_mask = (1_u32 << span) - 1;
        let num_blocks = self.uniform.len();
        let total_len = self.heads.len();
        let ring = self.places.len();
        let dep = &mut dep_scratch.shared;
        let mut any_work = false;
        let mut ins = 0_i32;
        let mut paused = 0_u64;
        let mut band_max = [0_u32; MAX_RING];
        for index in 0..num_blocks {
            let rw = rise[index];
            let fw = fall[index];
            if (rw | fw) == 0 {
                continue;
            }
            if !any_work {
                any_work = true;
                for row in &mut dep[..ring] {
                    row[..span].fill(0);
                }
            }
            let first = index * RING_BLOCK;
            let block_len = (first + RING_BLOCK).min(total_len) - first;
            let (starts, blk_paused, newest) = record_packed_direct1_block_bits::<MAX_RING>(
                self.heads,
                self.spill,
                self.spill_active,
                self.uniform,
                index,
                block_len,
                rw,
                fw,
                now,
                window_from,
                live_mask,
                span,
                dep,
            );
            ins += starts;
            paused += blk_paused;
            store_block_newest(
                self.block_newest,
                num_blocks,
                index,
                &newest[..ring],
                &mut band_max[..ring],
            );
        }
        if any_work {
            Recorded::accumulate_departures(
                out_slot,
                ring,
                span,
                ins,
                paused,
                &band_max,
                &dep[..ring],
            );
        }
    }

    /// Block-shared packed recording directly from compact 64-pixel `(rise, fall)` bitsets.
    /// Like [`Self::record_twin_group_bits_into`] for a 1-child twin pair, additionally writing
    /// the child's `(new_start, paused_new)` bitmasks into `out_child_ns_pn` when running in
    /// bit-sliced mode (eliminating redundant `bs_starts_and_paused_at` scans for NHK tiers).
    ///
    /// Sparse-write contract: `out_child_ns_pn` is populated ONLY at block indices `b` where
    /// `(twin.rise[b] | twin.fall[b]) != 0` (stale words may remain at inactive blocks).
    /// Returns `true` iff `out_child_ns_pn` was `Some` and populated.
    #[expect(
        clippy::too_many_arguments,
        reason = "block-shared 1-child twin pair recording with direct (ns, pn) forwarding for tiers"
    )]
    #[inline(never)]
    pub(crate) fn record_twin_pair_bits_into_with_ns_pn(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        parent_nz_blocks: Option<u64>,
        blk_base: usize,
        twin: &mut TwinBandBits<'_, '_, '_>,
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: usize,
        dep_scratch: &mut TwinDepScratch,
        out_child_ns_pn: Option<(&mut [u64], &mut [u64])>,
    ) -> bool {
        debug_assert_eq!(self.direct, 1);
        debug_assert!(plan.edge_frames.is_none() && plan.merge_from.is_none());
        if self.bs.is_some() {
            let pr = self.bs_ring;
            let cr = twin.ring.bs_ring;
            let has_out = out_child_ns_pn.is_some();
            if pr <= 11 && cr <= 11 {
                self.record_twin_pair_bits_bs(
                    parent_rise,
                    parent_fall,
                    parent_any,
                    parent_nz_blocks,
                    blk_base,
                    twin,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos,
                    out_child_ns_pn,
                );
                return has_out;
            }
        }
        let mut tb = [TwinBandBits {
            ring: twin.ring,
            rise: twin.rise,
            fall: twin.fall,
            any: twin.any,
            nz_blocks: twin.nz_blocks,
            known_same_inputs: twin.known_same_inputs,
            detached: twin.detached,
        }];
        self.record_twin_group_bits_into_nz(
            parent_rise,
            parent_fall,
            parent_any,
            parent_nz_blocks,
            blk_base,
            &mut tb,
            plan,
            out_slots,
            parent_bpos,
            &[child_bpos],
            dep_scratch,
        );
        false
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "block-shared packed recording across parent and up to 4 twin rings from 2-bit bitsets"
    )]
    #[inline(never)]
    pub(crate) fn record_twin_group_bits_into(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        blk_base: usize,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
        dep_scratch: &mut TwinDepScratch,
    ) {
        self.record_twin_group_bits_into_nz(
            parent_rise,
            parent_fall,
            parent_any,
            None,
            blk_base,
            twins,
            plan,
            out_slots,
            parent_bpos,
            child_bpos,
            dep_scratch,
        );
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "block-shared packed recording across parent and up to 4 twin rings with optional parent nz_blocks"
    )]
    #[inline(never)]
    pub(crate) fn record_twin_group_bits_into_nz(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        parent_nz_blocks: Option<u64>,
        blk_base: usize,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
        dep_scratch: &mut TwinDepScratch,
    ) {
        debug_assert_eq!(self.direct, 1);
        debug_assert!(plan.edge_frames.is_none() && plan.merge_from.is_none());
        debug_assert!(!twins.is_empty() && twins.len() <= 4);
        if self.bs.is_some() {
            self.record_twin_group_bits_bs(
                parent_rise,
                parent_fall,
                parent_any,
                parent_nz_blocks,
                blk_base,
                twins,
                plan,
                out_slots,
                parent_bpos,
                child_bpos,
            );
            return;
        }
        if !parent_any && twins.iter().all(|t| !t.any) {
            return;
        }
        let max_ring = twins
            .iter()
            .map(|t| t.ring.places.len())
            .fold(self.places.len(), usize::max);
        if max_ring <= 7 {
            self.record_twin_group_const_bits::<7>(
                parent_rise,
                parent_fall,
                parent_any,
                blk_base,
                twins,
                plan,
                out_slots,
                parent_bpos,
                child_bpos,
                dep_scratch,
            );
        } else {
            self.record_twin_group_const_bits::<11>(
                parent_rise,
                parent_fall,
                parent_any,
                blk_base,
                twins,
                plan,
                out_slots,
                parent_bpos,
                child_bpos,
                dep_scratch,
            );
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::if_not_else,
        clippy::similar_names,
        reason = "monomorphized MAX_RING=7/11 block-shared packed recording loop over 2-bit bitsets"
    )]
    fn record_twin_group_const_bits<const MAX_RING: usize>(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        blk_base: usize,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
        dep_scratch: &mut TwinDepScratch,
    ) {
        let now = plan.now;
        let window_from = plan.window_from;
        let span = plan.hist_span;
        let live_mask = (1_u32 << span) - 1;
        let num_blocks = self.uniform.len();
        let total_len = self.heads.len();
        let parent_ring = self.places.len();
        let num_twins = twins.len();

        if num_twins == 1 {
            let shared_dep = &mut dep_scratch.shared;
            let p_det_dep = &mut dep_scratch.p_det;
            let t0_det_dep = &mut dep_scratch.t_det[0];
            let mut p_ins = 0_i32;
            let mut p_paused = 0_u64;
            let mut p_band_max = [0_u32; MAX_RING];
            let mut t0_ins = 0_i32;
            let mut t0_paused = 0_u64;
            let mut t0_band_max = [0_u32; MAX_RING];
            let mut t0_had_work = false;
            let t0_ring = twins[0].ring.places.len();
            let t0_any = twins[0].any;
            let mut any_shared = false;
            let mut any_p_det = false;
            let mut any_t0_det = false;
            for index in 0..num_blocks {
                let (pr, pf) = if parent_any {
                    (parent_rise[index], parent_fall[index])
                } else {
                    (0, 0)
                };
                let (tr, tf) = if t0_any {
                    (twins[0].rise[index], twins[0].fall[index])
                } else {
                    (0, 0)
                };
                let pm = pr | pf;
                let tm = tr | tf;
                if (pm | tm) == 0 {
                    continue;
                }
                let first = index * RING_BLOCK;
                let end = (first + RING_BLOCK).min(total_len);
                let block_len = end - first;
                let gidx = blk_base + index;
                let word_i = gidx >> 6;
                let bit = 1_u64 << (gidx & 63);
                let is_detached = (twins[0].detached[word_i] & bit) != 0;
                let attached = if !is_detached {
                    if tr == pr && tf == pf {
                        true
                    } else {
                        twins[0].detached[word_i] |= bit;
                        twins[0].ring.copy_block_from(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            first..end,
                        );
                        false
                    }
                } else {
                    false
                };
                if attached {
                    if !any_shared {
                        any_shared = true;
                        for row in &mut shared_dep[..MAX_RING] {
                            row[..span].fill(0);
                        }
                    }
                    let (starts, paused, newest) = record_packed_direct1_block_bits::<MAX_RING>(
                        self.heads,
                        self.spill,
                        self.spill_active,
                        self.uniform,
                        index,
                        block_len,
                        pr,
                        pf,
                        now,
                        window_from,
                        live_mask,
                        span,
                        shared_dep,
                    );
                    p_ins += starts;
                    p_paused += paused;
                    t0_had_work = true;
                    t0_ins += starts;
                    t0_paused += paused;
                    store_block_newest(
                        self.block_newest,
                        num_blocks,
                        index,
                        &newest[..parent_ring],
                        &mut p_band_max[..parent_ring],
                    );
                    store_block_newest(
                        twins[0].ring.block_newest,
                        num_blocks,
                        index,
                        &newest[..t0_ring],
                        &mut t0_band_max[..t0_ring],
                    );
                } else {
                    if pm != 0 {
                        if !any_p_det {
                            any_p_det = true;
                            for row in &mut p_det_dep[..parent_ring] {
                                row[..span].fill(0);
                            }
                        }
                        if MAX_RING > 7 && parent_ring <= 7 {
                            let (starts, paused, newest) = record_packed_direct1_block_bits::<7>(
                                self.heads,
                                self.spill,
                                self.spill_active,
                                self.uniform,
                                index,
                                block_len,
                                pr,
                                pf,
                                now,
                                window_from,
                                live_mask,
                                span,
                                p_det_dep,
                            );
                            p_ins += starts;
                            p_paused += paused;
                            store_block_newest(
                                self.block_newest,
                                num_blocks,
                                index,
                                &newest[..parent_ring],
                                &mut p_band_max[..parent_ring],
                            );
                        } else {
                            let (starts, paused, newest) =
                                record_packed_direct1_block_bits::<MAX_RING>(
                                    self.heads,
                                    self.spill,
                                    self.spill_active,
                                    self.uniform,
                                    index,
                                    block_len,
                                    pr,
                                    pf,
                                    now,
                                    window_from,
                                    live_mask,
                                    span,
                                    p_det_dep,
                                );
                            p_ins += starts;
                            p_paused += paused;
                            store_block_newest(
                                self.block_newest,
                                num_blocks,
                                index,
                                &newest[..parent_ring],
                                &mut p_band_max[..parent_ring],
                            );
                        }
                    }
                    if tm != 0 {
                        t0_had_work = true;
                        if !any_t0_det {
                            any_t0_det = true;
                            for row in &mut t0_det_dep[..t0_ring] {
                                row[..span].fill(0);
                            }
                        }
                        if MAX_RING > 7 && t0_ring <= 7 {
                            let (starts, paused, newest) = record_packed_direct1_block_bits::<7>(
                                twins[0].ring.heads,
                                twins[0].ring.spill,
                                twins[0].ring.spill_active,
                                twins[0].ring.uniform,
                                index,
                                block_len,
                                tr,
                                tf,
                                now,
                                window_from,
                                live_mask,
                                span,
                                t0_det_dep,
                            );
                            t0_ins += starts;
                            t0_paused += paused;
                            store_block_newest(
                                twins[0].ring.block_newest,
                                num_blocks,
                                index,
                                &newest[..t0_ring],
                                &mut t0_band_max[..t0_ring],
                            );
                        } else {
                            let (starts, paused, newest) =
                                record_packed_direct1_block_bits::<MAX_RING>(
                                    twins[0].ring.heads,
                                    twins[0].ring.spill,
                                    twins[0].ring.spill_active,
                                    twins[0].ring.uniform,
                                    index,
                                    block_len,
                                    tr,
                                    tf,
                                    now,
                                    window_from,
                                    live_mask,
                                    span,
                                    t0_det_dep,
                                );
                            t0_ins += starts;
                            t0_paused += paused;
                            store_block_newest(
                                twins[0].ring.block_newest,
                                num_blocks,
                                index,
                                &newest[..t0_ring],
                                &mut t0_band_max[..t0_ring],
                            );
                        }
                    }
                }
            }
            if parent_any {
                if !any_p_det {
                    if any_shared {
                        Recorded::accumulate_departures(
                            &mut out_slots[parent_bpos],
                            parent_ring,
                            span,
                            p_ins,
                            p_paused,
                            &p_band_max,
                            &shared_dep[..parent_ring],
                        );
                    }
                } else {
                    if any_shared && p_ins > 0 {
                        let max_r = p_band_max[..parent_ring]
                            .iter()
                            .rposition(|&f| f > 0)
                            .map_or(0, |i| i + 1);
                        for rank in 0..max_r {
                            for age in 0..span {
                                p_det_dep[rank][age] += shared_dep[rank][age];
                            }
                        }
                    }
                    Recorded::accumulate_departures(
                        &mut out_slots[parent_bpos],
                        parent_ring,
                        span,
                        p_ins,
                        p_paused,
                        &p_band_max,
                        &p_det_dep[..parent_ring],
                    );
                }
            }
            if t0_had_work {
                if !any_t0_det {
                    if any_shared {
                        Recorded::accumulate_departures(
                            &mut out_slots[child_bpos[0]],
                            t0_ring,
                            span,
                            t0_ins,
                            t0_paused,
                            &t0_band_max,
                            &shared_dep[..t0_ring],
                        );
                    }
                } else {
                    if any_shared && t0_ins > 0 {
                        let max_r = t0_band_max[..t0_ring]
                            .iter()
                            .rposition(|&f| f > 0)
                            .map_or(0, |i| i + 1);
                        for rank in 0..max_r {
                            for age in 0..span {
                                t0_det_dep[rank][age] += shared_dep[rank][age];
                            }
                        }
                    }
                    Recorded::accumulate_departures(
                        &mut out_slots[child_bpos[0]],
                        t0_ring,
                        span,
                        t0_ins,
                        t0_paused,
                        &t0_band_max,
                        &t0_det_dep[..t0_ring],
                    );
                }
            }
            return;
        }

        let shared_dep = &mut dep_scratch.shared;
        let p_dep = &mut dep_scratch.p_det;
        let t_dep = &mut dep_scratch.t_det;
        let mut any_shared = false;
        let mut shared_mask = 0_u8;
        let mut shared_ring = 0_usize;
        let mut any_p_det = false;
        let mut any_t_det = [false; 4];
        let mut p_ins = 0_i32;
        let mut p_paused = 0_u64;
        let mut p_band_max = [0_u32; MAX_RING];
        let mut t_ins = [0_i32; 4];
        let mut t_paused = [0_u64; 4];
        let mut t_band_max = [[0_u32; MAX_RING]; 4];
        let mut t_had_work = [false; 4];

        for index in 0..num_blocks {
            let (pr, pf) = if parent_any {
                (parent_rise[index], parent_fall[index])
            } else {
                (0, 0)
            };
            let pm = pr | pf;
            let mut tr_arr = [0_u64; 4];
            let mut tf_arr = [0_u64; 4];
            let mut any_tm = pm;
            for ti in 0..num_twins {
                if twins[ti].any {
                    let tr = twins[ti].rise[index];
                    let tf = twins[ti].fall[index];
                    tr_arr[ti] = tr;
                    tf_arr[ti] = tf;
                    any_tm |= tr | tf;
                }
            }
            if any_tm == 0 {
                continue;
            }
            let first = index * RING_BLOCK;
            let end = (first + RING_BLOCK).min(total_len);
            let block_len = end - first;
            let gidx = blk_base + index;
            let word_i = gidx >> 6;
            let bit = 1_u64 << (gidx & 63);

            let mut attached_mask = 0_u8;
            let mut eff_ring = parent_ring;
            for ti in 0..num_twins {
                let is_detached = (twins[ti].detached[word_i] & bit) != 0;
                if !is_detached {
                    if tr_arr[ti] == pr && tf_arr[ti] == pf {
                        attached_mask |= 1_u8 << ti;
                        eff_ring = eff_ring.max(twins[ti].ring.places.len());
                    } else {
                        twins[ti].detached[word_i] |= bit;
                        twins[ti].ring.copy_block_from(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            first..end,
                        );
                    }
                }
            }

            if pm != 0 {
                if attached_mask == 0 {
                    if !any_p_det {
                        any_p_det = true;
                        for row in &mut p_dep[..parent_ring] {
                            row[..span].fill(0);
                        }
                    }
                    if MAX_RING > 7 && parent_ring <= 7 {
                        let (starts, paused, newest) = record_packed_direct1_block_bits::<7>(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            block_len,
                            pr,
                            pf,
                            now,
                            window_from,
                            live_mask,
                            span,
                            p_dep,
                        );
                        p_ins += starts;
                        p_paused += paused;
                        store_block_newest(
                            self.block_newest,
                            num_blocks,
                            index,
                            &newest[..parent_ring],
                            &mut p_band_max[..parent_ring],
                        );
                    } else {
                        let (starts, paused, newest) = record_packed_direct1_block_bits::<MAX_RING>(
                            self.heads,
                            self.spill,
                            self.spill_active,
                            self.uniform,
                            index,
                            block_len,
                            pr,
                            pf,
                            now,
                            window_from,
                            live_mask,
                            span,
                            p_dep,
                        );
                        p_ins += starts;
                        p_paused += paused;
                        store_block_newest(
                            self.block_newest,
                            num_blocks,
                            index,
                            &newest[..parent_ring],
                            &mut p_band_max[..parent_ring],
                        );
                    }
                } else {
                    if !any_shared {
                        any_shared = true;
                        shared_mask = attached_mask;
                        shared_ring = eff_ring;
                        for row in &mut shared_dep[..eff_ring] {
                            row[..span].fill(0);
                        }
                    } else if attached_mask != shared_mask {
                        // Flush previous shared_mask into p_dep and its attached twins once.
                        if !any_p_det {
                            any_p_det = true;
                            for row in &mut p_dep[..parent_ring] {
                                row[..span].fill(0);
                            }
                        }
                        for rank in 0..parent_ring.min(shared_ring) {
                            for age in 0..span {
                                p_dep[rank][age] += shared_dep[rank][age];
                            }
                        }
                        let mut old_m = shared_mask;
                        while old_m != 0 {
                            let ti = old_m.trailing_zeros() as usize;
                            old_m &= old_m - 1;
                            let tring = twins[ti].ring.places.len();
                            if !any_t_det[ti] {
                                any_t_det[ti] = true;
                                for row in &mut t_dep[ti][..tring] {
                                    row[..span].fill(0);
                                }
                            }
                            for rank in 0..tring.min(shared_ring) {
                                for age in 0..span {
                                    t_dep[ti][rank][age] += shared_dep[rank][age];
                                }
                            }
                        }
                        shared_mask = attached_mask;
                        shared_ring = eff_ring;
                        for row in &mut shared_dep[..eff_ring] {
                            row[..span].fill(0);
                        }
                    }
                    let (starts, paused, newest) = record_packed_direct1_block_bits::<MAX_RING>(
                        self.heads,
                        self.spill,
                        self.spill_active,
                        self.uniform,
                        index,
                        block_len,
                        pr,
                        pf,
                        now,
                        window_from,
                        live_mask,
                        span,
                        shared_dep,
                    );
                    p_ins += starts;
                    p_paused += paused;
                    store_block_newest(
                        self.block_newest,
                        num_blocks,
                        index,
                        &newest[..parent_ring],
                        &mut p_band_max[..parent_ring],
                    );
                    let mut am = attached_mask;
                    while am != 0 {
                        let ti = am.trailing_zeros() as usize;
                        am &= am - 1;
                        t_had_work[ti] = true;
                        t_ins[ti] += starts;
                        t_paused[ti] += paused;
                        let tring = twins[ti].ring.places.len();
                        store_block_newest(
                            twins[ti].ring.block_newest,
                            num_blocks,
                            index,
                            &newest[..tring],
                            &mut t_band_max[ti][..tring],
                        );
                    }
                }
            }

            for ti in 0..num_twins {
                let tm = tr_arr[ti] | tf_arr[ti];
                if (attached_mask & (1_u8 << ti)) != 0 || tm == 0 {
                    continue;
                }
                t_had_work[ti] = true;
                let tring = twins[ti].ring.places.len();
                if !any_t_det[ti] {
                    any_t_det[ti] = true;
                    for row in &mut t_dep[ti][..tring] {
                        row[..span].fill(0);
                    }
                }
                if MAX_RING > 7 && tring <= 7 {
                    let (starts, paused, newest) = record_packed_direct1_block_bits::<7>(
                        twins[ti].ring.heads,
                        twins[ti].ring.spill,
                        twins[ti].ring.spill_active,
                        twins[ti].ring.uniform,
                        index,
                        block_len,
                        tr_arr[ti],
                        tf_arr[ti],
                        now,
                        window_from,
                        live_mask,
                        span,
                        &mut t_dep[ti],
                    );
                    t_ins[ti] += starts;
                    t_paused[ti] += paused;
                    store_block_newest(
                        twins[ti].ring.block_newest,
                        num_blocks,
                        index,
                        &newest[..tring],
                        &mut t_band_max[ti][..tring],
                    );
                } else {
                    let (starts, paused, newest) = record_packed_direct1_block_bits::<MAX_RING>(
                        twins[ti].ring.heads,
                        twins[ti].ring.spill,
                        twins[ti].ring.spill_active,
                        twins[ti].ring.uniform,
                        index,
                        block_len,
                        tr_arr[ti],
                        tf_arr[ti],
                        now,
                        window_from,
                        live_mask,
                        span,
                        &mut t_dep[ti],
                    );
                    t_ins[ti] += starts;
                    t_paused[ti] += paused;
                    store_block_newest(
                        twins[ti].ring.block_newest,
                        num_blocks,
                        index,
                        &newest[..tring],
                        &mut t_band_max[ti][..tring],
                    );
                }
            }
        }

        if parent_any {
            if !any_p_det {
                if any_shared {
                    Recorded::accumulate_departures(
                        &mut out_slots[parent_bpos],
                        parent_ring,
                        span,
                        p_ins,
                        p_paused,
                        &p_band_max,
                        &shared_dep[..parent_ring],
                    );
                }
            } else {
                if any_shared && p_ins > 0 {
                    for rank in 0..parent_ring.min(shared_ring) {
                        for age in 0..span {
                            p_dep[rank][age] += shared_dep[rank][age];
                        }
                    }
                }
                Recorded::accumulate_departures(
                    &mut out_slots[parent_bpos],
                    parent_ring,
                    span,
                    p_ins,
                    p_paused,
                    &p_band_max,
                    &p_dep[..parent_ring],
                );
            }
        }
        for ti in 0..num_twins {
            if t_had_work[ti] {
                let tring = twins[ti].ring.places.len();
                let in_shared = any_shared && (shared_mask & (1_u8 << ti)) != 0;
                if !any_t_det[ti] {
                    if in_shared {
                        Recorded::accumulate_departures(
                            &mut out_slots[child_bpos[ti]],
                            tring,
                            span,
                            t_ins[ti],
                            t_paused[ti],
                            &t_band_max[ti],
                            &shared_dep[..tring],
                        );
                    }
                } else {
                    if in_shared && t_ins[ti] > 0 {
                        for rank in 0..tring.min(shared_ring) {
                            for age in 0..span {
                                t_dep[ti][rank][age] += shared_dep[rank][age];
                            }
                        }
                    }
                    Recorded::accumulate_departures(
                        &mut out_slots[child_bpos[ti]],
                        tring,
                        span,
                        t_ins[ti],
                        t_paused[ti],
                        &t_band_max[ti],
                        &t_dep[ti][..tring],
                    );
                }
            }
        }
    }

    /// Records `transitions` into this band's run rings in place.
    /// When `tr_masks` is provided, each entry gives the exact 64-pixel transition bitmask
    /// for the corresponding block, avoiding a rescan of `transitions`.
    pub(crate) fn record(
        &mut self,
        transitions: &[Option<Direction>],
        tr_masks: Option<&[u64]>,
        plan: BandRecordPlan,
    ) -> Recorded {
        let mut band = RingBand {
            direct: self.direct,
            block_newest: core::mem::take(&mut self.block_newest),
            uniform: core::mem::take(&mut self.uniform),
            heads: core::mem::take(&mut self.heads),
            spill: core::mem::take(&mut self.spill),
            spill_active: core::mem::take(&mut self.spill_active),
            places: core::mem::replace(&mut self.places, RingPlaces::Wide(Vec::new())),
            close: self.close.take(),
            transitions,
            tr_masks,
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
        self.heads = band.heads;
        self.spill = band.spill;
        self.spill_active = band.spill_active;
        self.places = band.places;
        self.close = band.close;
        recorded
    }

    /// Whether this band ring is backed by bit-sliced 64-pixel `u64` storage.
    pub(crate) fn is_bitsliced(&self) -> bool {
        self.bs.is_some()
    }

    /// Underlying bit-sliced band storage when this band ring is in bit-sliced mode.
    #[inline]
    pub(crate) fn bs_ref(&self) -> Option<&super::counting_bs::BitSlicedBand> {
        self.bs.as_deref()
    }

    /// Number of pixels covered by this band ring (or tile view).
    pub(crate) fn pixel_len(&self) -> usize {
        if let Some(bs) = self.bs.as_deref() {
            if self.bs_blk0 == 0 && self.bs_blk1 == bs.num_blocks {
                bs.pixels
            } else {
                (self.bs_blk1 - self.bs_blk0) * RING_BLOCK
            }
        } else {
            self.heads.len()
        }
    }

    /// Clears `slot_frame` and `blk_has_start` for upcoming batch frames `first_frame..=last_frame`.
    pub(crate) fn begin_batch_frames(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
    ) {
        if let Some(bs) = self.bs.as_deref_mut() {
            bs.begin_batch_frames(first_frame, last_frame, first_wf);
        }
    }

    /// Variant of [`Self::begin_batch_frames`] controlling whether historical `pause_undo` entries
    /// are recorded during the batch.
    pub(crate) fn begin_batch_frames_with_undo(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
        record_undo: bool,
    ) {
        if let Some(bs) = self.bs.as_deref_mut() {
            bs.begin_batch_frames_with_undo(first_frame, last_frame, first_wf, record_undo);
        }
    }

    /// Returns this band ring's current bit-sliced epoch (`0` if non-bit-sliced or uninitialized).
    #[inline]
    pub(crate) fn bs_band_epoch(&self) -> FrameNumber {
        self.bs
            .as_deref()
            .map_or(0, super::counting_bs::BitSlicedBand::band_epoch)
    }

    /// Aligns this band ring's bit-sliced epoch up to `target_epoch.min(first_wf)` so twin
    /// families share an identical epoch before re-attachment and batch recording.
    #[inline]
    pub(crate) fn align_twin_epoch_bs(
        &mut self,
        target_epoch: FrameNumber,
        first_wf: FrameNumber,
        all_attached: bool,
    ) {
        if let Some(bs) = self.bs.as_deref_mut() {
            bs.align_twin_epoch(target_epoch, first_wf, all_attached);
        }
    }

    /// Advances bit-sliced cursor metadata `(bs_cur_wf, bs_last_now)` for an empty frame on a
    /// band whose active pixel total at level 0 is already zero (zero starts can expire).
    #[inline]
    pub(crate) fn advance_empty_frame_bs(&mut self, plan: BandRecordPlan) {
        self.bs_cur_wf = plan.window_from;
        self.bs_last_now = plan.now;
    }

    /// Re-attaches detached blocks in `child` whose live bit-sliced state is 100% identical to
    /// `self` (parent) for all upcoming frames `>= self.bs_last_now + 1` with `window_from >= first_wf`.
    pub(crate) fn try_reattach_detached_blocks_bs(
        &self,
        child: &Self,
        detached: &mut [u64],
        first_wf: FrameNumber,
    ) -> usize {
        if let (Some(p_bs), Some(c_bs)) = (self.bs.as_deref(), child.bs.as_deref()) {
            p_bs.try_reattach_detached_blocks(c_bs, detached, first_wf)
        } else {
            0
        }
    }

    /// Commits final `(last_now, last_wf)` onto the underlying [`super::counting_bs::BitSlicedBand`]
    /// after all tiles of the band have completed the batch.
    pub(crate) fn finish_batch_frames(&mut self, last_now: FrameNumber, last_wf: FrameNumber) {
        if let Some(bs) = self.bs.as_deref_mut() {
            bs.last_now = last_now;
            bs.cur_wf = last_wf;
            self.bs_last_now = last_now;
            self.bs_cur_wf = last_wf;
        }
    }

    /// Advances an empty bit-sliced band (`band_hist_total_at(b, 0) == 0` and zero events across
    /// `first_frame..=last_frame`) inline without per-frame scanning or Rayon dispatch.
    #[inline]
    pub(crate) fn advance_empty_bs_band(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
        last_wf: FrameNumber,
    ) {
        if let Some(bs) = self.bs.as_deref_mut() {
            bs.advance_empty_batch(first_frame, last_frame, first_wf, last_wf);
            self.bs_cur_wf = last_wf;
            self.bs_last_now = last_frame;
        }
    }

    /// Clears the underlying bit-sliced band's per-frame `tile_hist` dirty-level mask.
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "single byte clear on BitSlicedBand")]
    pub(crate) fn clear_bs_tile_hist_dirty(&mut self) {
        if let Some(bs) = self.bs.as_deref_mut() {
            bs.clear_tile_hist_dirty();
        }
    }

    /// Reads the underlying bit-sliced band's per-frame `tile_hist` dirty-level mask.
    #[inline(always)]
    #[expect(clippy::inline_always, reason = "single byte read on BitSlicedBand")]
    pub(crate) fn bs_tile_hist_dirty(&self) -> u8 {
        self.bs
            .as_deref()
            .map_or(0, super::counting_bs::BitSlicedBand::tile_hist_dirty)
    }

    /// Returns `(new_start, paused_new)` for tile-relative block `t_blk` on frame `now`
    /// (reading from `parent` if attached). Used by `RunStrengths::record_band_bits_bs`.
    #[inline]
    pub(crate) fn bs_starts_and_paused_at(
        &self,
        parent: Option<(&Self, &[u64])>,
        t_blk: usize,
        now: FrameNumber,
    ) -> (u64, u64) {
        let blk = self.bs_blk0 + t_blk;
        let src = match parent {
            Some((p, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => {
                p.bs.as_deref().expect("parent bs")
            }
            _ => self.bs.as_deref().expect("self bs"),
        };
        let ns = src.starts_at(now, blk);
        let pn = if ns != 0 && src.core[blk].blk_newest_pause == now {
            src.paused_in_win_mask(blk, now, now)
        } else {
            0
        };
        (ns, pn)
    }

    /// Finds `(start_frame, started_after_a_pause)` for the newest run of tile-relative
    /// pixel `(t_blk, bit)` on frame `now` (reading from `parent` if attached).
    #[inline]
    pub(crate) fn find_current_run_bs(
        &self,
        parent: Option<(&Self, &[u64])>,
        t_blk: usize,
        bit: usize,
        now: FrameNumber,
    ) -> Option<(FrameNumber, bool)> {
        let blk = self.bs_blk0 + t_blk;
        let src = match parent {
            Some((p, det)) if (det[blk >> 6] >> (blk & 63)) & 1 == 0 => {
                p.bs.as_deref().expect("parent bs")
            }
            _ => self.bs.as_deref().expect("self bs"),
        };
        src.find_current_run(blk, bit, now)
    }

    /// Returns `true` iff this bit-sliced tile has zero expiring run starts in `bs_cur_wf..plan.window_from`,
    /// allowing callers with zero transitions to advance `(bs_cur_wf, bs_last_now)` inline.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hot empty-tile fast-skip predicate in batch_all6"
    )]
    pub(crate) fn can_skip_empty_tile_bs(&self, plan: BandRecordPlan) -> bool {
        let Some(bs) = self.bs.as_deref() else {
            return false;
        };
        let old_wf = self.bs_cur_wf;
        let new_wf = plan.window_from;
        new_wf <= old_wf
            || (new_wf == old_wf + 1 && !bs.has_tile_starts_at(self.bs_blk0, self.bs_blk1, old_wf))
    }

    /// Advances `(bs_cur_wf, bs_last_now)` after [`Self::can_skip_empty_tile_bs`] proved no expirations.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "2-field state advance on empty-tile fast skip"
    )]
    pub(crate) fn advance_empty_tile_bs(&mut self, plan: BandRecordPlan) {
        self.bs_cur_wf = plan.window_from;
        self.bs_last_now = plan.now;
    }

    /// Attempts inline empty-tile fast skip for a standalone bit-sliced counter.
    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "inline empty-tile fast skip avoids expire_tile_bs call"
    )]
    pub(crate) fn try_skip_empty_tile_bs(&mut self, plan: BandRecordPlan) -> bool {
        if self.can_skip_empty_tile_bs(plan) {
            self.advance_empty_tile_bs(plan);
            true
        } else {
            false
        }
    }

    /// Expires frames `self.bs_cur_wf..plan.window_from` across this tile when there are zero transitions.
    pub(crate) fn expire_tile_bs(&mut self, plan: BandRecordPlan, out_slot: &mut Option<Recorded>) {
        let old_wf = self.bs_cur_wf;
        let new_wf = plan.window_from;
        let blk0 = self.bs_blk0;
        let blk1 = self.bs_blk1;
        let ring = self.bs_ring;
        let mut delta = [0_i32; 11];
        if new_wf > old_wf {
            let bs = self.bs.as_deref_mut().expect("bs mode");
            if new_wf != old_wf + 1 || bs.has_tile_starts_at(blk0, blk1, old_wf) {
                bs.expire_tile(blk0, blk1, old_wf, new_wf, ring, &mut delta);
            }
        }
        self.bs_cur_wf = new_wf;
        self.bs_last_now = plan.now;
        if delta[..ring].iter().any(|&d| d != 0) {
            Recorded::accumulate_bs_delta(out_slot, ring, plan.now, 0, 0, &delta);
        }
    }

    /// Expires frames `self.bs_cur_wf..plan.window_from` across a whole band (for WCAG/Trace P1b).
    pub(crate) fn expire_band_packed(&mut self, plan: BandRecordPlan) -> Option<Recorded> {
        let mut slot = None;
        self.expire_tile_bs(plan, &mut slot);
        slot
    }

    #[inline(never)]
    fn record_bits_bs(
        &mut self,
        rise: &[u64],
        fall: &[u64],
        nz_blocks: Option<u64>,
        plan: BandRecordPlan,
        out_slot: &mut Option<Recorded>,
    ) {
        let now = plan.now;
        let old_wf = self.bs_cur_wf;
        let new_wf = plan.window_from;
        let blk0 = self.bs_blk0;
        let blk1 = self.bs_blk1;
        let ring = self.bs_ring;
        let bs = self.bs.as_deref_mut().expect("bs mode");
        let (delta, paused_total, newest_mask) = record_bs_tile::<false>(
            bs,
            blk0,
            blk1,
            rise,
            fall,
            nz_blocks,
            now,
            old_wf,
            new_wf,
            ring,
            &mut [],
            &mut [],
        );
        self.bs_cur_wf = new_wf;
        self.bs_last_now = now;
        if newest_mask != 0 || paused_total != 0 || delta[..ring].iter().any(|&d| d != 0) {
            Recorded::accumulate_bs_delta(out_slot, ring, now, paused_total, newest_mask, &delta);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "block-shared bit-sliced recording from Option<Direction> slices"
    )]
    fn record_twin_group_bs(
        &mut self,
        parent_tr: &[Option<Direction>],
        parent_masks: Option<&[u64]>,
        parent_any: bool,
        blk_base: usize,
        twins: &mut [TwinBand<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
    ) {
        let tile_blocks = self.bs_blk1 - self.bs_blk0;
        let mut p_rise_buf = [0_u64; 128];
        let mut p_fall_buf = [0_u64; 128];
        let mut p_rise_vec = Vec::new();
        let mut p_fall_vec = Vec::new();
        let (p_rise, p_fall): (&mut [u64], &mut [u64]) = if tile_blocks <= 128 {
            (
                &mut p_rise_buf[..tile_blocks],
                &mut p_fall_buf[..tile_blocks],
            )
        } else {
            p_rise_vec.resize(tile_blocks, 0);
            p_fall_vec.resize(tile_blocks, 0);
            (&mut p_rise_vec, &mut p_fall_vec)
        };
        if parent_any {
            pack_opt_dir_bits(parent_tr, parent_masks, p_rise, p_fall);
        }
        let n_twins = twins.len();
        let mut c_rise_vecs: [Vec<u64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let mut c_fall_vecs: [Vec<u64>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for ti in 0..n_twins {
            c_rise_vecs[ti].resize(tile_blocks, 0);
            c_fall_vecs[ti].resize(tile_blocks, 0);
            if twins[ti].any {
                pack_opt_dir_bits(
                    twins[ti].transitions,
                    twins[ti].tr_masks,
                    &mut c_rise_vecs[ti],
                    &mut c_fall_vecs[ti],
                );
            }
        }
        let [cr0, cr1, cr2, cr3] = &c_rise_vecs;
        let [cf0, cf1, cf2, cf3] = &c_fall_vecs;
        match twins {
            [t0] => {
                let mut tb = [TwinBandBits {
                    ring: t0.ring,
                    rise: cr0,
                    fall: cf0,
                    any: t0.any,
                    nz_blocks: None,
                    known_same_inputs: false,
                    detached: t0.detached,
                }];
                self.record_twin_group_bits_bs(
                    p_rise,
                    p_fall,
                    parent_any,
                    None,
                    blk_base,
                    &mut tb,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos,
                );
            }
            [t0, t1] => {
                let mut tb = [
                    TwinBandBits {
                        ring: t0.ring,
                        rise: cr0,
                        fall: cf0,
                        any: t0.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t0.detached,
                    },
                    TwinBandBits {
                        ring: t1.ring,
                        rise: cr1,
                        fall: cf1,
                        any: t1.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t1.detached,
                    },
                ];
                self.record_twin_group_bits_bs(
                    p_rise,
                    p_fall,
                    parent_any,
                    None,
                    blk_base,
                    &mut tb,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos,
                );
            }
            [t0, t1, t2] => {
                let mut tb = [
                    TwinBandBits {
                        ring: t0.ring,
                        rise: cr0,
                        fall: cf0,
                        any: t0.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t0.detached,
                    },
                    TwinBandBits {
                        ring: t1.ring,
                        rise: cr1,
                        fall: cf1,
                        any: t1.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t1.detached,
                    },
                    TwinBandBits {
                        ring: t2.ring,
                        rise: cr2,
                        fall: cf2,
                        any: t2.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t2.detached,
                    },
                ];
                self.record_twin_group_bits_bs(
                    p_rise,
                    p_fall,
                    parent_any,
                    None,
                    blk_base,
                    &mut tb,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos,
                );
            }
            [t0, t1, t2, t3] => {
                let mut tb = [
                    TwinBandBits {
                        ring: t0.ring,
                        rise: cr0,
                        fall: cf0,
                        any: t0.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t0.detached,
                    },
                    TwinBandBits {
                        ring: t1.ring,
                        rise: cr1,
                        fall: cf1,
                        any: t1.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t1.detached,
                    },
                    TwinBandBits {
                        ring: t2.ring,
                        rise: cr2,
                        fall: cf2,
                        any: t2.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t2.detached,
                    },
                    TwinBandBits {
                        ring: t3.ring,
                        rise: cr3,
                        fall: cf3,
                        any: t3.any,
                        nz_blocks: None,
                        known_same_inputs: false,
                        detached: t3.detached,
                    },
                ];
                self.record_twin_group_bits_bs(
                    p_rise,
                    p_fall,
                    parent_any,
                    None,
                    blk_base,
                    &mut tb,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos,
                );
            }
            _ => unreachable!("twin group <= 4 children"),
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "dispatches bit-sliced twin recording by max ring size"
    )]
    fn record_twin_group_bits_bs(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        parent_nz_blocks: Option<u64>,
        blk_base: usize,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
    ) {
        if let [child] = twins {
            let pr = self.bs_ring;
            let cr = child.ring.bs_ring;
            if pr <= 11 && cr <= 11 {
                self.record_twin_pair_bits_bs(
                    parent_rise,
                    parent_fall,
                    parent_any,
                    parent_nz_blocks,
                    blk_base,
                    child,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos[0],
                    None,
                );
                return;
            }
        }
        self.record_twin_group_bits_bs_nz(
            parent_rise,
            parent_fall,
            parent_any,
            parent_nz_blocks,
            blk_base,
            twins,
            plan,
            out_slots,
            parent_bpos,
            child_bpos,
        );
    }

    /// Specialized 1-child bit-sliced twin kernel (de-monomorphized across ring sizes `<= 11`,
    /// halving hot `p1_cnt` L1I footprint to fit inside 32 KiB E-core L1I): zero `n_twins` loops
    /// and hoisted `EpochMasks`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::if_not_else,
        reason = "specialized 1-child twin kernel with hoisted epoch masks and zero-loop fast path"
    )]
    #[inline(never)]
    fn record_twin_pair_bits_bs(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        parent_nz_blocks: Option<u64>,
        blk_base: usize,
        twin: &mut TwinBandBits<'_, '_, '_>,
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: usize,
        out_child_ns_pn: Option<(&mut [u64], &mut [u64])>,
    ) {
        let now = plan.now;
        let old_wf = self.bs_cur_wf;
        let new_wf = plan.window_from;
        let blk0 = self.bs_blk0;
        let blk1 = self.bs_blk1;
        debug_assert_eq!(blk0, blk_base);
        let p_ring = self.bs_ring;
        let c_ring = twin.ring.bs_ring;
        let shared_ring = p_ring.max(c_ring);
        let child_any = twin.any;
        let any_tr = parent_any || child_any;

        let mut p_delta = [0_i32; 11];
        let mut p_paused = 0_u64;
        let mut p_newest = 0_u16;
        let mut c_delta = [0_i32; 11];
        let mut c_paused = 0_u64;
        let mut c_newest = 0_u16;

        let parent = self.bs.as_deref_mut().expect("parent bs");
        let child = twin.ring.bs.as_deref_mut().expect("child bs");
        let detached = &mut *twin.detached;
        let mut det_state = twin.ring.bs_det_state;
        if det_state == BS_DET_UNKNOWN {
            det_state = compute_det_state(detached, blk0, blk1);
            twin.ring.bs_det_state = det_state;
        }
        debug_assert_eq!(det_state, compute_det_state(detached, blk0, blk1));
        let all_detached = det_state == BS_DET_ALL;
        let none_detached = det_state == BS_DET_NONE;

        if !any_tr {
            if new_wf > old_wf {
                if none_detached {
                    if new_wf != old_wf + 1 || parent.has_tile_starts_at(blk0, blk1, old_wf) {
                        let mut shared_delta = [0_i32; 11];
                        parent.expire_tile(
                            blk0,
                            blk1,
                            old_wf,
                            new_wf,
                            shared_ring,
                            &mut shared_delta,
                        );
                        for p in 0..p_ring {
                            p_delta[p] += shared_delta[p];
                        }
                        for p in 0..c_ring {
                            c_delta[p] += shared_delta[p];
                        }
                    }
                } else if all_detached {
                    if new_wf != old_wf + 1 || parent.has_tile_starts_at(blk0, blk1, old_wf) {
                        parent.expire_tile(blk0, blk1, old_wf, new_wf, p_ring, &mut p_delta);
                    }
                    if new_wf != old_wf + 1 || child.has_tile_starts_at(blk0, blk1, old_wf) {
                        child.expire_tile(blk0, blk1, old_wf, new_wf, c_ring, &mut c_delta);
                    }
                } else {
                    let single_empty = new_wf == old_wf + 1
                        && !parent.has_tile_starts_at(blk0, blk1, old_wf)
                        && !child.has_tile_starts_at(blk0, blk1, old_wf);
                    if !single_empty && blk0 < blk1 {
                        let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
                        let mut p_acc = super::counting_bs::BsDeltaAcc::ZERO;
                        let mut c_acc = super::counting_bs::BsDeltaAcc::ZERO;
                        let mut any_shared = false;
                        let mut any_p = false;
                        let mut any_c = false;
                        let p_tb = parent.tile_blocks;
                        let p_tbw = parent.tile_bmp_words;
                        let p_tile0 = parent.tile_of(blk0);
                        let p_tile1 = parent.tile_of(blk1 - 1);
                        let c_tb = child.tile_blocks;
                        let c_tbw = child.tile_bmp_words;
                        let c_tile0 = child.tile_of(blk0);
                        let c_tile1 = child.tile_of(blk1 - 1);
                        for f in old_wf..new_wf {
                            let slot = (f as usize) & super::counting_bs::BS_RING_MASK;
                            if parent.slot_frame[slot] == f {
                                for tile in p_tile0..=p_tile1 {
                                    let tile_blk0 = tile * p_tb;
                                    let sub0 = blk0.max(tile_blk0) - tile_blk0;
                                    let sub1 = blk1.min(tile_blk0 + p_tb) - tile_blk0;
                                    let ts = tile * super::counting_bs::BS_RING_W + slot;
                                    let bmp_base = ts * p_tbw;
                                    let ring_base = ts * p_tb;
                                    let tw0 = sub0 >> 6;
                                    let tw1 = (sub1 - 1) >> 6;
                                    for tw in tw0..=tw1 {
                                        let mut m = parent.tile_has_start[bmp_base + tw];
                                        if m == 0 {
                                            continue;
                                        }
                                        let ws = tw * 64;
                                        if sub0 > ws {
                                            m &= !0_u64 << (sub0 - ws);
                                        }
                                        if sub1 < ws + 64 {
                                            m &= (1_u64 << (sub1 - ws)) - 1;
                                        }
                                        while m != 0 {
                                            let bit = m.trailing_zeros() as usize;
                                            m &= m - 1;
                                            let t_blk = ws + bit;
                                            let blk = tile_blk0 + t_blk;
                                            let exp = parent.start_ring[ring_base + t_blk];
                                            if exp != 0 {
                                                if (detached[blk >> 6] & (1_u64 << (blk & 63))) == 0
                                                {
                                                    any_shared = true;
                                                    parent.dec_block_exp_acc(
                                                        blk,
                                                        exp,
                                                        shared_ring,
                                                        &mut shared_acc,
                                                    );
                                                } else {
                                                    any_p = true;
                                                    parent.dec_block_exp_acc(
                                                        blk, exp, p_ring, &mut p_acc,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            if child.slot_frame[slot] == f {
                                for tile in c_tile0..=c_tile1 {
                                    let tile_blk0 = tile * c_tb;
                                    let sub0 = blk0.max(tile_blk0) - tile_blk0;
                                    let sub1 = blk1.min(tile_blk0 + c_tb) - tile_blk0;
                                    let ts = tile * super::counting_bs::BS_RING_W + slot;
                                    let bmp_base = ts * c_tbw;
                                    let ring_base = ts * c_tb;
                                    let tw0 = sub0 >> 6;
                                    let tw1 = (sub1 - 1) >> 6;
                                    for tw in tw0..=tw1 {
                                        let mut m = child.tile_has_start[bmp_base + tw];
                                        if m == 0 {
                                            continue;
                                        }
                                        let ws = tw * 64;
                                        if sub0 > ws {
                                            m &= !0_u64 << (sub0 - ws);
                                        }
                                        if sub1 < ws + 64 {
                                            m &= (1_u64 << (sub1 - ws)) - 1;
                                        }
                                        while m != 0 {
                                            let bit = m.trailing_zeros() as usize;
                                            m &= m - 1;
                                            let t_blk = ws + bit;
                                            let blk = tile_blk0 + t_blk;
                                            if (detached[blk >> 6] & (1_u64 << (blk & 63))) != 0 {
                                                let exp = child.start_ring[ring_base + t_blk];
                                                if exp != 0 {
                                                    any_c = true;
                                                    child.dec_block_exp_acc(
                                                        blk, exp, c_ring, &mut c_acc,
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if any_p {
                            p_acc.flush_dec_into(&mut p_delta);
                        }
                        if any_c {
                            c_acc.flush_dec_into(&mut c_delta);
                        }
                        if any_shared {
                            let mut shared_delta = [0_i32; 11];
                            shared_acc.flush_dec_into(&mut shared_delta);
                            for p in 0..p_ring {
                                p_delta[p] += shared_delta[p];
                            }
                            for p in 0..c_ring {
                                c_delta[p] += shared_delta[p];
                            }
                        }
                    }
                }
            }
        } else {
            let n = blk1 - blk0;
            let c_rise = twin.rise;
            let c_fall = twin.fall;
            let known_same = twin.known_same_inputs;
            #[cfg(debug_assertions)]
            if known_same {
                debug_assert_eq!(parent_any, child_any);
                if parent_any {
                    debug_assert_eq!(parent_rise[..n], c_rise[..n]);
                    debug_assert_eq!(parent_fall[..n], c_fall[..n]);
                }
            }
            let all_attached = none_detached
                && parent_any
                && child_any
                && (known_same
                    || (parent_nz_blocks
                        .zip(twin.nz_blocks)
                        .is_none_or(|(pnz, cnz)| pnz == cnz)
                        && parent_rise.len() >= n
                        && parent_fall.len() >= n
                        && c_rise.len() >= n
                        && c_fall.len() >= n
                        && parent_rise[..n] == c_rise[..n]
                        && parent_fall[..n] == c_fall[..n]));

            if all_attached {
                let (sd, sp, sn) = record_bs_tile_opt_ns_pn(
                    parent,
                    blk0,
                    blk1,
                    parent_rise,
                    parent_fall,
                    parent_nz_blocks,
                    now,
                    old_wf,
                    new_wf,
                    shared_ring,
                    out_child_ns_pn,
                );
                self.bs_cur_wf = new_wf;
                self.bs_last_now = now;
                let p_sn = sn & ((1_u16 << p_ring) - 1);
                if p_sn != 0 || sp != 0 || sd[..p_ring].iter().any(|&d| d != 0) {
                    Recorded::accumulate_bs_delta(
                        &mut out_slots[parent_bpos],
                        p_ring,
                        now,
                        sp,
                        p_sn,
                        &sd,
                    );
                }
                twin.ring.bs_cur_wf = new_wf;
                twin.ring.bs_last_now = now;
                let c_sn = sn & ((1_u16 << c_ring) - 1);
                if c_sn != 0 || sp != 0 || sd[..c_ring].iter().any(|&d| d != 0) {
                    Recorded::accumulate_bs_delta(
                        &mut out_slots[child_bpos],
                        c_ring,
                        now,
                        sp,
                        c_sn,
                        &sd,
                    );
                }
                return;
            }

            if all_detached {
                if parent_any {
                    (p_delta, p_paused, p_newest) = record_bs_tile::<false>(
                        parent,
                        blk0,
                        blk1,
                        parent_rise,
                        parent_fall,
                        parent_nz_blocks,
                        now,
                        old_wf,
                        new_wf,
                        p_ring,
                        &mut [],
                        &mut [],
                    );
                } else if new_wf > old_wf
                    && (new_wf != old_wf + 1 || parent.has_tile_starts_at(blk0, blk1, old_wf))
                {
                    parent.expire_tile(blk0, blk1, old_wf, new_wf, p_ring, &mut p_delta);
                }
                if child_any {
                    (c_delta, c_paused, c_newest) = record_bs_tile_opt_ns_pn(
                        child,
                        blk0,
                        blk1,
                        c_rise,
                        c_fall,
                        twin.nz_blocks,
                        now,
                        old_wf,
                        new_wf,
                        c_ring,
                        out_child_ns_pn,
                    );
                } else if new_wf > old_wf
                    && (new_wf != old_wf + 1 || child.has_tile_starts_at(blk0, blk1, old_wf))
                {
                    child.expire_tile(blk0, blk1, old_wf, new_wf, c_ring, &mut c_delta);
                }
            } else {
                let (pd, pp, pn, cd, cp, cn, newly_det) = record_twin_pair_mixed_bs(
                    parent,
                    child,
                    detached,
                    blk0,
                    blk1,
                    p_ring,
                    c_ring,
                    parent_rise,
                    parent_fall,
                    parent_any,
                    parent_nz_blocks,
                    c_rise,
                    c_fall,
                    child_any,
                    twin.nz_blocks,
                    known_same,
                    now,
                    old_wf,
                    new_wf,
                    self.bs_last_now,
                    out_child_ns_pn,
                );
                if newly_det {
                    twin.ring.bs_det_state = BS_DET_UNKNOWN;
                }
                p_delta = pd;
                p_paused = pp;
                p_newest = pn;
                c_delta = cd;
                c_paused = cp;
                c_newest = cn;
            }
        }

        self.bs_cur_wf = new_wf;
        self.bs_last_now = now;
        if p_newest != 0 || p_paused != 0 || p_delta[..p_ring].iter().any(|&d| d != 0) {
            Recorded::accumulate_bs_delta(
                &mut out_slots[parent_bpos],
                p_ring,
                now,
                p_paused,
                p_newest,
                &p_delta,
            );
        }
        twin.ring.bs_cur_wf = new_wf;
        twin.ring.bs_last_now = now;
        if c_newest != 0 || c_paused != 0 || c_delta[..c_ring].iter().any(|&d| d != 0) {
            Recorded::accumulate_bs_delta(
                &mut out_slots[child_bpos],
                c_ring,
                now,
                c_paused,
                c_newest,
                &c_delta,
            );
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "thin wrapper forwarding to bitmap-jump bit-sliced twin-group recorder"
    )]
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "used by direct bit-sliced twin-group unit tests")
    )]
    fn record_twin_group_bits_bs_inner(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        blk_base: usize,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
    ) {
        self.record_twin_group_bits_bs_nz(
            parent_rise,
            parent_fall,
            parent_any,
            None,
            blk_base,
            twins,
            plan,
            out_slots,
            parent_bpos,
            child_bpos,
        );
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        clippy::if_not_else,
        reason = "u64 bitmap-jump bit-sliced recording across parent and up to 4 twins with tile-level BsDeltaAcc"
    )]
    #[inline(never)]
    fn record_twin_group_bits_bs_nz(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        parent_nz_blocks: Option<u64>,
        blk_base: usize,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
    ) {
        let now = plan.now;
        let old_wf = self.bs_cur_wf;
        let new_wf = plan.window_from;
        let blk0 = self.bs_blk0;
        let blk1 = self.bs_blk1;
        debug_assert_eq!(blk0, blk_base);
        let n = blk1 - blk0;
        let p_ring = self.bs_ring;
        let max_ring = twins
            .iter()
            .map(|t| t.ring.bs_ring)
            .fold(p_ring, usize::max);
        let n_twins = twins.len();
        debug_assert!(n_twins <= 4);
        let any_tr = parent_any || twins.iter().any(|t| t.any);

        let mut p_delta = [0_i32; 11];
        let mut p_paused = 0_u64;
        let mut p_newest = 0_u16;
        let mut c_deltas = [[0_i32; 11]; 4];
        let mut c_paused = [0_u64; 4];
        let mut c_newest = [0_u16; 4];

        let parent = self.bs.as_deref_mut().expect("parent bs");
        let tb = parent.tile_blocks;
        let single_tile = n > 0
            && n <= 64
            && parent.tile_of(blk0) == parent.tile_of(blk1 - 1)
            && twins
                .iter()
                .all(|t| t.ring.bs.as_deref().expect("child bs").tile_blocks == tb);

        if !any_tr {
            if new_wf > old_wf && blk0 < blk1 {
                if single_tile && new_wf == old_wf + 1 {
                    let (tile, local0) = parent.tile_pos(blk0);
                    let old_slot = (old_wf as usize) & super::counting_bs::BS_RING_MASK;
                    let old_ring_base = (tile * super::counting_bs::BS_RING_W + old_slot) * tb;
                    let n_mask = if n == 64 { !0_u64 } else { (1_u64 << n) - 1 };
                    let mut det_masks = [0_u64; 4];
                    let mut any_det_mask = 0_u64;
                    let mut all_det_mask = if n_twins > 0 { n_mask } else { 0_u64 };
                    for ti in 0..n_twins {
                        let dm = tile_bitmap_u64(twins[ti].detached, blk0, n);
                        det_masks[ti] = dm;
                        any_det_mask |= dm;
                        all_det_mask &= dm;
                    }
                    if parent.slot_frame[old_slot] == old_wf {
                        let p_exp_mask = parent.tile_local_bitmap_u64(tile, old_slot, local0, n);
                        if p_exp_mask != 0 {
                            let mut shared_exp = p_exp_mask & !any_det_mask;
                            if shared_exp != 0 {
                                let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
                                let mut any_shared = false;
                                while shared_exp != 0 {
                                    let i = shared_exp.trailing_zeros() as usize;
                                    shared_exp &= shared_exp - 1;
                                    let exp = parent.start_ring[old_ring_base + local0 + i];
                                    if exp != 0 {
                                        any_shared = true;
                                        parent.dec_block_exp_acc(
                                            blk0 + i,
                                            exp,
                                            max_ring,
                                            &mut shared_acc,
                                        );
                                    }
                                }
                                if any_shared {
                                    let mut sd = [0_i32; 11];
                                    shared_acc.flush_dec_into(&mut sd);
                                    for p in 0..p_ring {
                                        p_delta[p] += sd[p];
                                    }
                                    for ti in 0..n_twins {
                                        let cr = twins[ti].ring.bs_ring;
                                        for p in 0..cr {
                                            c_deltas[ti][p] += sd[p];
                                        }
                                    }
                                }
                            }
                            let mut p_only_exp = p_exp_mask & all_det_mask;
                            if p_only_exp != 0 {
                                let mut p_acc = super::counting_bs::BsDeltaAcc::ZERO;
                                let mut any_p = false;
                                while p_only_exp != 0 {
                                    let i = p_only_exp.trailing_zeros() as usize;
                                    p_only_exp &= p_only_exp - 1;
                                    let exp = parent.start_ring[old_ring_base + local0 + i];
                                    if exp != 0 {
                                        any_p = true;
                                        parent.dec_block_exp_acc(
                                            blk0 + i,
                                            exp,
                                            max_ring,
                                            &mut p_acc,
                                        );
                                    }
                                }
                                if any_p {
                                    p_acc.flush_dec_into(&mut p_delta);
                                }
                            }
                            let mut partial_exp = p_exp_mask & any_det_mask & !all_det_mask;
                            while partial_exp != 0 {
                                let i = partial_exp.trailing_zeros() as usize;
                                partial_exp &= partial_exp - 1;
                                let exp = parent.start_ring[old_ring_base + local0 + i];
                                if exp != 0 {
                                    let mut blk_acc = super::counting_bs::BsDeltaAcc::ZERO;
                                    parent.dec_block_exp_acc(blk0 + i, exp, max_ring, &mut blk_acc);
                                    let mut blk_d = [0_i32; 11];
                                    blk_acc.flush_dec_into(&mut blk_d);
                                    for p in 0..p_ring {
                                        p_delta[p] += blk_d[p];
                                    }
                                    let ibit = 1_u64 << i;
                                    for ti in 0..n_twins {
                                        if (det_masks[ti] & ibit) == 0 {
                                            let cr = twins[ti].ring.bs_ring;
                                            for p in 0..cr {
                                                c_deltas[ti][p] += blk_d[p];
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    for ti in 0..n_twins {
                        let c_det = det_masks[ti];
                        if c_det == 0 {
                            continue;
                        }
                        let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                        if child.slot_frame[old_slot] != old_wf {
                            continue;
                        }
                        let mut c_exp =
                            child.tile_local_bitmap_u64(tile, old_slot, local0, n) & c_det;
                        if c_exp == 0 {
                            continue;
                        }
                        let mut c_acc = super::counting_bs::BsDeltaAcc::ZERO;
                        let mut any_c = false;
                        while c_exp != 0 {
                            let i = c_exp.trailing_zeros() as usize;
                            c_exp &= c_exp - 1;
                            let exp = child.start_ring[old_ring_base + local0 + i];
                            if exp != 0 {
                                any_c = true;
                                child.dec_block_exp_acc(blk0 + i, exp, max_ring, &mut c_acc);
                            }
                        }
                        if any_c {
                            c_acc.flush_dec_into(&mut c_deltas[ti]);
                        }
                    }
                } else {
                    // Multi-frame or multi-tile bitmap-only expiry with tile-level BsDeltaAcc.
                    let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
                    let mut p_det_acc = super::counting_bs::BsDeltaAcc::ZERO;
                    let mut c_accs = [super::counting_bs::BsDeltaAcc::ZERO; 4];
                    let mut any_shared = false;
                    let mut any_p_det = false;
                    let mut any_c = [false; 4];
                    let p_tb = parent.tile_blocks;
                    let p_tbw = parent.tile_bmp_words;
                    let p_tile0 = parent.tile_of(blk0);
                    let p_tile1 = parent.tile_of(blk1 - 1);
                    for f in old_wf..new_wf {
                        let slot = (f as usize) & super::counting_bs::BS_RING_MASK;
                        if parent.slot_frame[slot] == f {
                            for tile in p_tile0..=p_tile1 {
                                let tile_blk0 = tile * p_tb;
                                let sub0 = blk0.max(tile_blk0) - tile_blk0;
                                let sub1 = blk1.min(tile_blk0 + p_tb) - tile_blk0;
                                let ts = tile * super::counting_bs::BS_RING_W + slot;
                                let bmp_base = ts * p_tbw;
                                let ring_base = ts * p_tb;
                                let tw0 = sub0 >> 6;
                                let tw1 = (sub1 - 1) >> 6;
                                for tw in tw0..=tw1 {
                                    let mut m = parent.tile_has_start[bmp_base + tw];
                                    if m == 0 {
                                        continue;
                                    }
                                    let ws = tw * 64;
                                    if sub0 > ws {
                                        m &= !0_u64 << (sub0 - ws);
                                    }
                                    if sub1 < ws + 64 {
                                        m &= (1_u64 << (sub1 - ws)) - 1;
                                    }
                                    while m != 0 {
                                        let bit = m.trailing_zeros() as usize;
                                        m &= m - 1;
                                        let t_blk = ws + bit;
                                        let blk = tile_blk0 + t_blk;
                                        let exp = parent.start_ring[ring_base + t_blk];
                                        if exp == 0 {
                                            continue;
                                        }
                                        let blk_word = blk >> 6;
                                        let blk_mask = 1_u64 << (blk & 63);
                                        let mut has_detached = false;
                                        let mut every_detached = n_twins > 0;
                                        for twin in twins.iter() {
                                            let d = (twin.detached[blk_word] & blk_mask) != 0;
                                            has_detached |= d;
                                            every_detached &= d;
                                        }
                                        if !has_detached {
                                            any_shared = true;
                                            parent.dec_block_exp_acc(
                                                blk,
                                                exp,
                                                max_ring,
                                                &mut shared_acc,
                                            );
                                        } else if every_detached {
                                            any_p_det = true;
                                            parent.dec_block_exp_acc(
                                                blk,
                                                exp,
                                                max_ring,
                                                &mut p_det_acc,
                                            );
                                        } else {
                                            let mut blk_acc = super::counting_bs::BsDeltaAcc::ZERO;
                                            parent.dec_block_exp_acc(
                                                blk,
                                                exp,
                                                max_ring,
                                                &mut blk_acc,
                                            );
                                            let mut blk_d = [0_i32; 11];
                                            blk_acc.flush_dec_into(&mut blk_d);
                                            for p in 0..p_ring {
                                                p_delta[p] += blk_d[p];
                                            }
                                            for ti in 0..n_twins {
                                                if (twins[ti].detached[blk_word] & blk_mask) == 0 {
                                                    let cr = twins[ti].ring.bs_ring;
                                                    for p in 0..cr {
                                                        c_deltas[ti][p] += blk_d[p];
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        for ti in 0..n_twins {
                            let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                            if child.slot_frame[slot] != f {
                                continue;
                            }
                            let c_tb = child.tile_blocks;
                            let c_tbw = child.tile_bmp_words;
                            let c_tile0 = child.tile_of(blk0);
                            let c_tile1 = child.tile_of(blk1 - 1);
                            for tile in c_tile0..=c_tile1 {
                                let tile_blk0 = tile * c_tb;
                                let sub0 = blk0.max(tile_blk0) - tile_blk0;
                                let sub1 = blk1.min(tile_blk0 + c_tb) - tile_blk0;
                                let ts = tile * super::counting_bs::BS_RING_W + slot;
                                let bmp_base = ts * c_tbw;
                                let ring_base = ts * c_tb;
                                let tw0 = sub0 >> 6;
                                let tw1 = (sub1 - 1) >> 6;
                                for tw in tw0..=tw1 {
                                    let mut m = child.tile_has_start[bmp_base + tw];
                                    if m == 0 {
                                        continue;
                                    }
                                    let ws = tw * 64;
                                    if sub0 > ws {
                                        m &= !0_u64 << (sub0 - ws);
                                    }
                                    if sub1 < ws + 64 {
                                        m &= (1_u64 << (sub1 - ws)) - 1;
                                    }
                                    while m != 0 {
                                        let bit = m.trailing_zeros() as usize;
                                        m &= m - 1;
                                        let t_blk = ws + bit;
                                        let blk = tile_blk0 + t_blk;
                                        if (twins[ti].detached[blk >> 6] & (1_u64 << (blk & 63)))
                                            != 0
                                        {
                                            let exp = child.start_ring[ring_base + t_blk];
                                            if exp != 0 {
                                                any_c[ti] = true;
                                                child.dec_block_exp_acc(
                                                    blk,
                                                    exp,
                                                    max_ring,
                                                    &mut c_accs[ti],
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if any_p_det {
                        p_det_acc.flush_dec_into(&mut p_delta);
                    }
                    for ti in 0..n_twins {
                        if any_c[ti] {
                            c_accs[ti].flush_dec_into(&mut c_deltas[ti]);
                        }
                    }
                    if any_shared {
                        let mut sd = [0_i32; 11];
                        shared_acc.flush_dec_into(&mut sd);
                        for p in 0..p_ring {
                            p_delta[p] += sd[p];
                        }
                        for ti in 0..n_twins {
                            let cr = twins[ti].ring.bs_ring;
                            for p in 0..cr {
                                c_deltas[ti][p] += sd[p];
                            }
                        }
                    }
                }
            }
        } else {
            let multi_exp = new_wf > old_wf && new_wf != old_wf + 1;
            if multi_exp || !single_tile {
                self.record_twin_group_bits_bs_slow(
                    parent_rise,
                    parent_fall,
                    parent_any,
                    twins,
                    plan,
                    out_slots,
                    parent_bpos,
                    child_bpos,
                );
                return;
            }

            let (tile, local0) = parent.tile_pos(blk0);
            let p_em = parent.ensure_tile_epoch(tile, now, new_wf);
            let mut c_em = [p_em; 4];
            let copy_to = self.bs_last_now;
            let copy_from = now
                .saturating_sub(super::counting_bs::BS_RING_W as u32 - 1)
                .max(1);
            let single_exp = new_wf == old_wf + 1;
            let old_slot = (old_wf as usize) & super::counting_bs::BS_RING_MASK;
            let old_ring_base = (tile * super::counting_bs::BS_RING_W + old_slot) * tb;
            let p_has_old_slot = single_exp && parent.slot_frame[old_slot] == old_wf;
            let mut c_has_old_slot = [false; 4];
            let mut det_masks = [0_u64; 4];
            for ti in 0..n_twins {
                let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                c_em[ti] = child.ensure_tile_epoch(tile, now, new_wf);
                c_has_old_slot[ti] = single_exp && child.slot_frame[old_slot] == old_wf;
                det_masks[ti] = tile_bitmap_u64(twins[ti].detached, blk0, n);
            }

            let p_tr_mask = if !parent_any {
                0
            } else if let Some(nz) = parent_nz_blocks {
                #[cfg(debug_assertions)]
                {
                    let mut chk = 0_u64;
                    for i in 0..n {
                        chk |= u64::from((parent_rise[i] | parent_fall[i]) != 0) << i;
                    }
                    debug_assert_eq!(nz, chk, "twin-group parent nz_blocks mismatch");
                }
                nz
            } else {
                let mut m = 0_u64;
                for i in 0..n {
                    m |= u64::from((parent_rise[i] | parent_fall[i]) != 0) << i;
                }
                m
            };

            let mut c_tr_masks = [0_u64; 4];
            for ti in 0..n_twins {
                #[cfg(debug_assertions)]
                if twins[ti].known_same_inputs {
                    debug_assert_eq!(parent_any, twins[ti].any);
                    if parent_any {
                        debug_assert_eq!(parent_rise[..n], twins[ti].rise[..n]);
                        debug_assert_eq!(parent_fall[..n], twins[ti].fall[..n]);
                    }
                }
                c_tr_masks[ti] = if !twins[ti].any {
                    0
                } else if twins[ti].known_same_inputs {
                    p_tr_mask
                } else if let Some(nz) = twins[ti].nz_blocks {
                    #[cfg(debug_assertions)]
                    {
                        let mut chk = 0_u64;
                        for i in 0..n {
                            chk |= u64::from((twins[ti].rise[i] | twins[ti].fall[i]) != 0) << i;
                        }
                        debug_assert_eq!(nz, chk, "twin-group child nz_blocks mismatch");
                    }
                    nz
                } else {
                    let mut m = 0_u64;
                    for i in 0..n {
                        m |= u64::from((twins[ti].rise[i] | twins[ti].fall[i]) != 0) << i;
                    }
                    m
                };
            }

            // 1. Detach any attached block where parent and child transitions differ BEFORE
            // mutating `parent`.
            for ti in 0..n_twins {
                let mut newly_det_cand = if twins[ti].known_same_inputs {
                    0
                } else {
                    (p_tr_mask | c_tr_masks[ti]) & !det_masks[ti]
                };
                if newly_det_cand != 0 {
                    let mut any_newly_det = false;
                    let c_any = twins[ti].any;
                    let c_rise = twins[ti].rise;
                    let c_fall = twins[ti].fall;
                    let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                    while newly_det_cand != 0 {
                        let i = newly_det_cand.trailing_zeros() as usize;
                        newly_det_cand &= newly_det_cand - 1;
                        let pr = if parent_any { parent_rise[i] } else { 0 };
                        let pf = if parent_any { parent_fall[i] } else { 0 };
                        let cr = if c_any { c_rise[i] } else { 0 };
                        let cf = if c_any { c_fall[i] } else { 0 };
                        if cr != pr || cf != pf {
                            let blk = blk0 + i;
                            child.copy_block_from(parent, blk, copy_from, copy_to);
                            c_em[ti] = child.ensure_tile_epoch(tile, now, new_wf);
                            c_has_old_slot[ti] = single_exp && child.slot_frame[old_slot] == old_wf;
                            twins[ti].detached[blk >> 6] |= 1_u64 << (blk & 63);
                            det_masks[ti] |= 1_u64 << i;
                            any_newly_det = true;
                        }
                    }
                    if any_newly_det {
                        twins[ti].ring.bs_det_state = BS_DET_UNKNOWN;
                    }
                }
            }

            // 2. Partition blocks into all-attached (`shared`), all-detached (`all_det`), and
            // mixed (`partial`) using single-word bitmasks.
            let p_exp_mask = if p_has_old_slot {
                parent.tile_local_bitmap_u64(tile, old_slot, local0, n)
            } else {
                0
            };
            let n_mask = if n == 64 { !0_u64 } else { (1_u64 << n) - 1 };
            let mut any_det_mask = 0_u64;
            let mut all_det_mask = if n_twins > 0 { n_mask } else { 0_u64 };
            for dm in det_masks.iter().take(n_twins) {
                any_det_mask |= *dm;
                all_det_mask &= *dm;
            }
            let shared_mask = !any_det_mask & n_mask;
            let partial_mask = any_det_mask & !all_det_mask;

            let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
            let mut p_det_acc = super::counting_bs::BsDeltaAcc::ZERO;
            let mut any_shared_blk = false;
            let mut any_p_det_blk = false;
            let mut shared_newest = 0_u16;

            // 3. Mutate `parent` strictly on active `(tr_mask | exp_mask)` blocks via bitmap jumps.
            let mut shared_pure_exp = shared_mask & p_exp_mask & !p_tr_mask;
            while shared_pure_exp != 0 {
                let i = shared_pure_exp.trailing_zeros() as usize;
                shared_pure_exp &= shared_pure_exp - 1;
                let exp = parent.start_ring[old_ring_base + local0 + i];
                if exp != 0 {
                    any_shared_blk = true;
                    parent.dec_block_exp_acc(blk0 + i, exp, max_ring, &mut shared_acc);
                }
            }
            let shared_tr = shared_mask & p_tr_mask;
            if shared_tr != 0 {
                any_shared_blk = true;
                run_bs_masked_tr::<false>(
                    parent,
                    blk0,
                    local0,
                    old_ring_base,
                    shared_tr,
                    p_exp_mask,
                    parent_rise,
                    parent_fall,
                    now,
                    &p_em,
                    max_ring,
                    &mut shared_acc,
                    &mut shared_newest,
                    &mut [],
                    &mut [],
                );
            }

            let mut p_det_pure_exp = all_det_mask & p_exp_mask & !p_tr_mask;
            while p_det_pure_exp != 0 {
                let i = p_det_pure_exp.trailing_zeros() as usize;
                p_det_pure_exp &= p_det_pure_exp - 1;
                let exp = parent.start_ring[old_ring_base + local0 + i];
                if exp != 0 {
                    any_p_det_blk = true;
                    parent.dec_block_exp_acc(blk0 + i, exp, max_ring, &mut p_det_acc);
                }
            }
            let p_det_tr = all_det_mask & p_tr_mask;
            if p_det_tr != 0 {
                any_p_det_blk = true;
                run_bs_masked_tr::<false>(
                    parent,
                    blk0,
                    local0,
                    old_ring_base,
                    p_det_tr,
                    p_exp_mask,
                    parent_rise,
                    parent_fall,
                    now,
                    &p_em,
                    max_ring,
                    &mut p_det_acc,
                    &mut p_newest,
                    &mut [],
                    &mut [],
                );
            }

            let mut partial_active = partial_mask & (p_tr_mask | p_exp_mask);
            while partial_active != 0 {
                let i = partial_active.trailing_zeros() as usize;
                partial_active &= partial_active - 1;
                let ibit = 1_u64 << i;
                let blk = blk0 + i;
                let l_blk = local0 + i;
                let exp = if (p_exp_mask & ibit) != 0 {
                    parent.start_ring[old_ring_base + l_blk]
                } else {
                    0
                };
                if (p_tr_mask & ibit) != 0 {
                    let mut blk_acc = super::counting_bs::BsDeltaAcc::ZERO;
                    let (ns, _pn) = parent.record_block_tile_with_exp_em_acc(
                        blk,
                        l_blk,
                        parent_rise[i],
                        parent_fall[i],
                        exp,
                        now,
                        &p_em,
                        max_ring,
                        &mut blk_acc,
                    );
                    let (blk_d, p_cnt) = blk_acc.flush();
                    let nm = if ns != 0 {
                        bs_active_levels_mask(&parent.core[blk].cnt, max_ring)
                    } else {
                        0
                    };
                    for p in 0..p_ring {
                        p_delta[p] += blk_d[p];
                    }
                    p_paused = p_paused.saturating_add(p_cnt);
                    p_newest |= nm;
                    for ti in 0..n_twins {
                        if (det_masks[ti] & ibit) == 0 {
                            let cr = twins[ti].ring.bs_ring;
                            for p in 0..cr {
                                c_deltas[ti][p] += blk_d[p];
                            }
                            c_paused[ti] = c_paused[ti].saturating_add(p_cnt);
                            c_newest[ti] |= nm;
                        }
                    }
                } else if exp != 0 {
                    let mut blk_acc = super::counting_bs::BsDeltaAcc::ZERO;
                    parent.dec_block_exp_acc(blk, exp, max_ring, &mut blk_acc);
                    let mut blk_d = [0_i32; 11];
                    blk_acc.flush_dec_into(&mut blk_d);
                    for p in 0..p_ring {
                        p_delta[p] += blk_d[p];
                    }
                    for ti in 0..n_twins {
                        if (det_masks[ti] & ibit) == 0 {
                            let cr = twins[ti].ring.bs_ring;
                            for p in 0..cr {
                                c_deltas[ti][p] += blk_d[p];
                            }
                        }
                    }
                }
            }

            // 4. Mutate each detached child strictly on its active `(tr_mask | exp_mask)` blocks.
            for ti in 0..n_twins {
                let c_det = det_masks[ti];
                if c_det == 0 {
                    continue;
                }
                let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                let c_exp_mask = if c_has_old_slot[ti] {
                    child.tile_local_bitmap_u64(tile, old_slot, local0, n)
                } else {
                    0
                };
                let c_tr = c_tr_masks[ti];
                let mut c_det_pure_exp = c_det & c_exp_mask & !c_tr;
                let c_det_tr = c_det & c_tr;
                if c_det_pure_exp == 0 && c_det_tr == 0 {
                    continue;
                }
                let mut c_acc = super::counting_bs::BsDeltaAcc::ZERO;
                let mut any_c = false;
                while c_det_pure_exp != 0 {
                    let i = c_det_pure_exp.trailing_zeros() as usize;
                    c_det_pure_exp &= c_det_pure_exp - 1;
                    let exp = child.start_ring[old_ring_base + local0 + i];
                    if exp != 0 {
                        any_c = true;
                        child.dec_block_exp_acc(blk0 + i, exp, max_ring, &mut c_acc);
                    }
                }
                if c_det_tr != 0 {
                    any_c = true;
                    run_bs_masked_tr::<false>(
                        child,
                        blk0,
                        local0,
                        old_ring_base,
                        c_det_tr,
                        c_exp_mask,
                        twins[ti].rise,
                        twins[ti].fall,
                        now,
                        &c_em[ti],
                        max_ring,
                        &mut c_acc,
                        &mut c_newest[ti],
                        &mut [],
                        &mut [],
                    );
                }
                if any_c {
                    c_acc.flush_into(&mut c_deltas[ti], &mut c_paused[ti]);
                }
            }

            if any_p_det_blk {
                p_det_acc.flush_into(&mut p_delta, &mut p_paused);
            }
            if any_shared_blk {
                let (shared_delta, shared_paused) = shared_acc.flush();
                if shared_newest != 0
                    || shared_paused != 0
                    || shared_delta[..max_ring.min(11)].iter().any(|&d| d != 0)
                {
                    for p in 0..p_ring {
                        p_delta[p] += shared_delta[p];
                    }
                    p_paused = p_paused.saturating_add(shared_paused);
                    p_newest |= shared_newest;
                    for ti in 0..n_twins {
                        let cr = twins[ti].ring.bs_ring;
                        for p in 0..cr {
                            c_deltas[ti][p] += shared_delta[p];
                        }
                        c_paused[ti] = c_paused[ti].saturating_add(shared_paused);
                        c_newest[ti] |= shared_newest;
                    }
                }
            }
        }

        self.bs_cur_wf = new_wf;
        self.bs_last_now = now;
        if p_newest != 0 || p_paused != 0 || p_delta[..p_ring].iter().any(|&d| d != 0) {
            Recorded::accumulate_bs_delta(
                &mut out_slots[parent_bpos],
                p_ring,
                now,
                p_paused,
                p_newest,
                &p_delta,
            );
        }
        for ti in 0..n_twins {
            twins[ti].ring.bs_cur_wf = new_wf;
            twins[ti].ring.bs_last_now = now;
            let cr = twins[ti].ring.bs_ring;
            if c_newest[ti] != 0 || c_paused[ti] != 0 || c_deltas[ti][..cr].iter().any(|&d| d != 0)
            {
                Recorded::accumulate_bs_delta(
                    &mut out_slots[child_bpos[ti]],
                    cr,
                    now,
                    c_paused[ti],
                    c_newest[ti],
                    &c_deltas[ti],
                );
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::cast_possible_truncation,
        reason = "dense fallback for rare multi-frame expiry or >64-block/cross-tile bit-sliced twin groups"
    )]
    #[inline(never)]
    fn record_twin_group_bits_bs_slow(
        &mut self,
        parent_rise: &[u64],
        parent_fall: &[u64],
        parent_any: bool,
        twins: &mut [TwinBandBits<'_, '_, '_>],
        plan: BandRecordPlan,
        out_slots: &mut [Option<Recorded>],
        parent_bpos: usize,
        child_bpos: &[usize],
    ) {
        let now = plan.now;
        let old_wf = self.bs_cur_wf;
        let new_wf = plan.window_from;
        let blk0 = self.bs_blk0;
        let blk1 = self.bs_blk1;
        let p_ring = self.bs_ring;
        let max_ring = twins
            .iter()
            .map(|t| t.ring.bs_ring)
            .fold(p_ring, usize::max);
        let n_twins = twins.len();

        let mut p_delta = [0_i32; 11];
        let mut p_paused = 0_u64;
        let mut p_newest = 0_u16;
        let mut c_deltas = [[0_i32; 11]; 4];
        let mut c_paused = [0_u64; 4];
        let mut c_newest = [0_u16; 4];

        let parent = self.bs.as_deref_mut().expect("parent bs");
        let p_em = parent.ensure_band_epoch(now, new_wf);
        let mut c_em = [p_em; 4];
        let copy_to = self.bs_last_now;
        let copy_from = now
            .saturating_sub(super::counting_bs::BS_RING_W as u32 - 1)
            .max(1);
        let single_exp = new_wf == old_wf + 1;
        let any_exp = new_wf > old_wf;
        let p_multi_exp = any_exp && !single_exp;
        let old_slot = (old_wf as usize) & super::counting_bs::BS_RING_MASK;
        let p_has_old_slot = single_exp && parent.slot_frame[old_slot] == old_wf;
        let mut c_has_old_slot = [false; 4];
        for ti in 0..n_twins {
            let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
            c_em[ti] = child.ensure_band_epoch(now, new_wf);
            c_has_old_slot[ti] = single_exp && child.slot_frame[old_slot] == old_wf;
        }
        let all_levels = bs_all_levels_mask(max_ring);
        let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
        let mut p_det_acc = super::counting_bs::BsDeltaAcc::ZERO;
        let mut c_accs = [super::counting_bs::BsDeltaAcc::ZERO; 4];
        let mut any_shared_blk = false;
        let mut any_p_det_blk = false;
        let mut any_c_blk = [false; 4];
        let mut shared_newest = 0_u16;
        for t_blk in 0..(blk1 - blk0) {
            let blk = blk0 + t_blk;
            let bw = blk >> 6;
            let bbit = 1_u64 << (blk & 63);
            let pr = if parent_any { parent_rise[t_blk] } else { 0 };
            let pf = if parent_any { parent_fall[t_blk] } else { 0 };
            let p_tr = pr | pf;

            let mut is_det = [false; 4];
            let mut any_det = false;
            let mut all_det_blk = n_twins > 0;
            for ti in 0..n_twins {
                let mut det = (twins[ti].detached[bw] & bbit) != 0;
                if !det {
                    let cr = if twins[ti].any {
                        twins[ti].rise[t_blk]
                    } else {
                        0
                    };
                    let cf = if twins[ti].any {
                        twins[ti].fall[t_blk]
                    } else {
                        0
                    };
                    if cr != pr || cf != pf {
                        let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                        child.copy_block_from(parent, blk, copy_from, copy_to);
                        c_em[ti] = child.ensure_band_epoch(now, new_wf);
                        c_has_old_slot[ti] = single_exp && child.slot_frame[old_slot] == old_wf;
                        twins[ti].detached[bw] |= bbit;
                        twins[ti].ring.bs_det_state = BS_DET_UNKNOWN;
                        det = true;
                    }
                }
                is_det[ti] = det;
                any_det |= det;
                all_det_blk &= det;
            }

            let p_single_exp = if p_has_old_slot {
                parent.starts_at(old_wf, blk)
            } else {
                0
            };
            if p_tr != 0 || p_single_exp != 0 || p_multi_exp {
                if !any_det {
                    any_shared_blk = true;
                    let (ns, _pn) = if p_multi_exp {
                        parent.record_block_acc(
                            blk,
                            pr,
                            pf,
                            now,
                            old_wf,
                            new_wf,
                            max_ring,
                            &mut shared_acc,
                        )
                    } else {
                        parent.record_block_with_exp_em_acc(
                            blk,
                            pr,
                            pf,
                            p_single_exp,
                            now,
                            &p_em,
                            max_ring,
                            &mut shared_acc,
                        )
                    };
                    if ns != 0 && shared_newest != all_levels {
                        shared_newest |= bs_active_levels_mask(&parent.core[blk].cnt, max_ring);
                    }
                } else if all_det_blk {
                    any_p_det_blk = true;
                    let (ns, _pn) = if p_multi_exp {
                        parent.record_block_acc(
                            blk,
                            pr,
                            pf,
                            now,
                            old_wf,
                            new_wf,
                            max_ring,
                            &mut p_det_acc,
                        )
                    } else {
                        parent.record_block_with_exp_em_acc(
                            blk,
                            pr,
                            pf,
                            p_single_exp,
                            now,
                            &p_em,
                            max_ring,
                            &mut p_det_acc,
                        )
                    };
                    if ns != 0 && p_newest != all_levels {
                        p_newest |= bs_active_levels_mask(&parent.core[blk].cnt, max_ring);
                    }
                } else {
                    let mut blk_acc = super::counting_bs::BsDeltaAcc::ZERO;
                    let (ns, _pn) = if p_multi_exp {
                        parent.record_block_acc(
                            blk,
                            pr,
                            pf,
                            now,
                            old_wf,
                            new_wf,
                            max_ring,
                            &mut blk_acc,
                        )
                    } else {
                        parent.record_block_with_exp_em_acc(
                            blk,
                            pr,
                            pf,
                            p_single_exp,
                            now,
                            &p_em,
                            max_ring,
                            &mut blk_acc,
                        )
                    };
                    let (blk_d, p_cnt) = blk_acc.flush();
                    let nm = if ns != 0 {
                        bs_active_levels_mask(&parent.core[blk].cnt, max_ring)
                    } else {
                        0
                    };
                    for p in 0..p_ring {
                        p_delta[p] += blk_d[p];
                    }
                    p_paused = p_paused.saturating_add(p_cnt);
                    p_newest |= nm;
                    for ti in 0..n_twins {
                        if !is_det[ti] {
                            let cr = twins[ti].ring.bs_ring;
                            for p in 0..cr {
                                c_deltas[ti][p] += blk_d[p];
                            }
                            c_paused[ti] = c_paused[ti].saturating_add(p_cnt);
                            c_newest[ti] |= nm;
                        }
                    }
                }
            }

            if any_det {
                for ti in 0..n_twins {
                    if !is_det[ti] {
                        continue;
                    }
                    let cr = if twins[ti].any {
                        twins[ti].rise[t_blk]
                    } else {
                        0
                    };
                    let cf = if twins[ti].any {
                        twins[ti].fall[t_blk]
                    } else {
                        0
                    };
                    let child = twins[ti].ring.bs.as_deref_mut().expect("child bs");
                    let c_single_exp = if c_has_old_slot[ti] {
                        child.starts_at(old_wf, blk)
                    } else {
                        0
                    };
                    if (cr | cf) != 0 || c_single_exp != 0 || p_multi_exp {
                        any_c_blk[ti] = true;
                        let (ns, _pn) = if p_multi_exp {
                            child.record_block_acc(
                                blk,
                                cr,
                                cf,
                                now,
                                old_wf,
                                new_wf,
                                max_ring,
                                &mut c_accs[ti],
                            )
                        } else {
                            child.record_block_with_exp_em_acc(
                                blk,
                                cr,
                                cf,
                                c_single_exp,
                                now,
                                &c_em[ti],
                                max_ring,
                                &mut c_accs[ti],
                            )
                        };
                        if ns != 0 && c_newest[ti] != all_levels {
                            c_newest[ti] |= bs_active_levels_mask(&child.core[blk].cnt, max_ring);
                        }
                    }
                }
            }
        }
        if any_p_det_blk {
            p_det_acc.flush_into(&mut p_delta, &mut p_paused);
        }
        for ti in 0..n_twins {
            if any_c_blk[ti] {
                c_accs[ti].flush_into(&mut c_deltas[ti], &mut c_paused[ti]);
            }
        }
        if any_shared_blk {
            let (shared_delta, shared_paused) = shared_acc.flush();
            if shared_newest != 0
                || shared_paused != 0
                || shared_delta[..max_ring.min(11)].iter().any(|&d| d != 0)
            {
                for p in 0..p_ring {
                    p_delta[p] += shared_delta[p];
                }
                p_paused = p_paused.saturating_add(shared_paused);
                p_newest |= shared_newest;
                for ti in 0..n_twins {
                    let cr = twins[ti].ring.bs_ring;
                    for p in 0..cr {
                        c_deltas[ti][p] += shared_delta[p];
                    }
                    c_paused[ti] = c_paused[ti].saturating_add(shared_paused);
                    c_newest[ti] |= shared_newest;
                }
            }
        }

        self.bs_cur_wf = new_wf;
        self.bs_last_now = now;
        if p_newest != 0 || p_paused != 0 || p_delta[..p_ring].iter().any(|&d| d != 0) {
            Recorded::accumulate_bs_delta(
                &mut out_slots[parent_bpos],
                p_ring,
                now,
                p_paused,
                p_newest,
                &p_delta,
            );
        }
        for ti in 0..n_twins {
            twins[ti].ring.bs_cur_wf = new_wf;
            twins[ti].ring.bs_last_now = now;
            let cr = twins[ti].ring.bs_ring;
            if c_newest[ti] != 0 || c_paused[ti] != 0 || c_deltas[ti][..cr].iter().any(|&d| d != 0)
            {
                Recorded::accumulate_bs_delta(
                    &mut out_slots[child_bpos[ti]],
                    cr,
                    now,
                    c_paused[ti],
                    c_newest[ti],
                    &c_deltas[ti],
                );
            }
        }
    }

    /// Returns this band's interleaved head slots (`place 0`) and uniform-block flags.
    pub(crate) fn place0_and_uniform(&self) -> (&[HeadSlot], &[bool]) {
        (self.heads, self.uniform)
    }

    /// Number of ring places in this band ring.
    pub(crate) fn ring_len(&self) -> usize {
        if self.bs.is_some() {
            self.bs_ring
        } else {
            self.places.len()
        }
    }

    /// Borrows a contiguous sub-tile `[px0..px1)` (`[blk0..blk1)` blocks) of a packed
    /// (`direct == 1`) band ring backed by caller-owned `tile_newest` (`ring * tile_blocks`),
    /// copying initial `block_newest` values into `tile_newest`.
    pub(crate) fn slice_tile<'t>(
        &'t mut self,
        px0: usize,
        px1: usize,
        blk0: usize,
        blk1: usize,
        tile_newest: &'t mut [FrameNumber],
    ) -> BandRing<'t> {
        if let Some(bs) = self.bs.as_deref_mut() {
            return BandRing {
                direct: 1,
                block_newest: &mut [],
                uniform: &mut [],
                heads: &mut [],
                spill: &mut [],
                spill_active: &mut [],
                places: RingPlaces::Wide(Vec::new()),
                close: None,
                bs: Some(bs),
                bs_blk0: blk0,
                bs_blk1: blk1,
                bs_cur_wf: self.bs_cur_wf,
                bs_last_now: self.bs_last_now,
                bs_ring: self.bs_ring,
                bs_band_newest: self.bs_band_newest,
                bs_det_state: BS_DET_UNKNOWN,
            };
        }
        debug_assert_eq!(self.direct, 1);
        let ring = self.places.len();
        let band_blocks = self.uniform.len();
        let tile_blocks = blk1 - blk0;
        let dst = &mut tile_newest[..ring * tile_blocks];
        for p in 0..ring {
            dst[p * tile_blocks..(p + 1) * tile_blocks].copy_from_slice(
                &self.block_newest[p * band_blocks + blk0..p * band_blocks + blk1],
            );
        }
        BandRing {
            direct: self.direct,
            block_newest: dst,
            uniform: &mut self.uniform[blk0..blk1],
            heads: &mut self.heads[px0..px1],
            spill: if self.spill.is_empty() {
                &mut []
            } else {
                &mut self.spill[px0..px1]
            },
            spill_active: if self.spill_active.is_empty() {
                &mut []
            } else {
                &mut self.spill_active[blk0..blk1]
            },
            places: RingPlaces::from_iter((0..ring).map(|_| &mut [][..])),
            close: None,
            bs: None,
            bs_blk0: 0,
            bs_blk1: 0,
            bs_cur_wf: 1,
            bs_last_now: 0,
            bs_ring: ring,
            bs_band_newest: [0; 11],
            bs_det_state: BS_DET_UNKNOWN,
        }
    }

    /// Writes updated per-tile `block_newest` entries back to this band ring after all
    /// `K` frames of a tile finish.
    pub(crate) fn commit_tile_newest(
        &mut self,
        blk0: usize,
        blk1: usize,
        tile_newest: &[FrameNumber],
    ) {
        if self.bs.is_some() {
            return;
        }
        let ring = self.places.len();
        let band_blocks = self.uniform.len();
        let tile_blocks = blk1 - blk0;
        for p in 0..ring {
            self.block_newest[p * band_blocks + blk0..p * band_blocks + blk1]
                .copy_from_slice(&tile_newest[p * tile_blocks..(p + 1) * tile_blocks]);
        }
    }

    /// Records 64-pixel-aligned `(rise_words, fall_words)` packed bitsets directly into a
    /// packed `direct == 1` `BandRing` (`ring == 7`, no merge/edges), avoiding `Option<Direction>`
    /// unpacking on WCAG fine-pattern bands. Returns `None` if preconditions do not hold.
    pub(crate) fn record_packed_bits(
        &mut self,
        rise_words: &[u64],
        fall_words: &[u64],
        plan: BandRecordPlan,
    ) -> Option<Recorded> {
        const N: usize = 7;
        if self.bs.is_some() {
            let mut slot = None;
            self.record_bits_bs(rise_words, fall_words, None, plan, &mut slot);
            return slot;
        }
        if self.direct != 1
            || self.places.len() != N
            || plan.merge_from.is_some()
            || plan.edge_frames.is_some()
            || !plan.track_hist
            || self.heads.len() != rise_words.len() * RING_BLOCK
            || rise_words.len() != fall_words.len()
        {
            return None;
        }
        let now = plan.now;
        let window_from = plan.window_from;
        let span = plan.hist_span;
        let live_mask = (1_u32 << span) - 1;
        let mut departures = [[0_i32; 32]; N];
        let mut dep_inited = false;
        let mut inserts = 0_i32;
        let mut recorded = Recorded {
            merged: false,
            after_a_pause: false,
            paused_starts: 0,
            newest: RingNewest::zeroes(N),
            hist_delta: Vec::new(),
            bs_delta: None,
        };
        let num_blocks = self.uniform.len();
        for (index, (&r_word, &f_word)) in rise_words.iter().zip(fall_words).enumerate() {
            if (r_word | f_word) == 0 {
                continue;
            }
            if !dep_inited {
                dep_inited = true;
                for row in &mut departures {
                    row[..span].fill(0);
                }
            }
            let (starts, blk_paused, newest) = record_packed_direct1_block_bits::<N>(
                self.heads,
                self.spill,
                self.spill_active,
                self.uniform,
                index,
                RING_BLOCK,
                r_word,
                f_word,
                now,
                window_from,
                live_mask,
                span,
                &mut departures,
            );
            inserts += starts;
            if blk_paused > 0 {
                recorded.after_a_pause = true;
                recorded.paused_starts = recorded.paused_starts.saturating_add(blk_paused);
            }
            store_block_newest(
                self.block_newest,
                num_blocks,
                index,
                &newest,
                recorded.newest.as_slice_mut(),
            );
        }
        if inserts > 0 {
            recorded.hist_delta.resize(N * span, 0);
            for (k, row) in recorded.hist_delta.chunks_exact_mut(span).enumerate() {
                for (age, dst) in row.iter_mut().rev().enumerate() {
                    *dst = if k == 0 {
                        -departures[k][age]
                    } else {
                        departures[k - 1][age] - departures[k][age]
                    };
                }
            }
            recorded.hist_delta[span - 1] += inserts;
        }
        Some(recorded)
    }

    /// Computes this band's exact [`FlashArea`] at ring `place` for `window_from` while
    /// the band's run rings are hot in cache.
    pub(crate) fn area_of(
        &self,
        place: usize,
        window_from: FrameNumber,
        width: usize,
        first_row: usize,
    ) -> FlashArea {
        if let Some(bs) = self.bs.as_deref() {
            let rows = self.pixel_len() / width;
            return bs.area_of_tile(None, self.bs_blk0, place, width, first_row, rows);
        }
        let num_blocks = self.uniform.len();
        let place_newest = &self.block_newest[place * num_blocks..][..num_blocks];
        let min_packed = window_from << Run::FLAG_BITS;
        let runs = if place == 0 {
            RunSource::Heads(self.heads)
        } else if self.direct == 0 || (self.direct & (1 << place)) != 0 {
            RunSource::Plane(self.places.as_slice()[place])
        } else {
            RunSource::Packed {
                slots: self.heads,
                place,
            }
        };
        let mut area = if width.is_multiple_of(RING_BLOCK) {
            area_of_aligned_band_only(
                runs,
                self.uniform,
                place_newest,
                width,
                first_row,
                window_from,
                min_packed,
            )
        } else {
            area_of_unaligned_band_min(
                runs,
                self.uniform,
                place_newest,
                width,
                first_row,
                window_from,
                min_packed,
            )
            .0
        };
        area.under = [area.pixels; RunReadings::COUNT];
        area
    }

    /// Like [`Self::area_of`], reading attached 64-pixel blocks from `parent` so
    /// inline near-area queries on a twin counter need zero block copies.
    #[expect(
        clippy::too_many_arguments,
        reason = "parent ring, detached bitset, tile block base, ring place, window, width and first row"
    )]
    pub(crate) fn area_of_twin(
        &self,
        parent: &Self,
        detached: &[u64],
        blk_base: usize,
        place: usize,
        window_from: FrameNumber,
        width: usize,
        first_row: usize,
    ) -> FlashArea {
        if let Some(bs) = self.bs.as_deref() {
            let p_bs = parent.bs.as_deref().expect("parent bs");
            let rows = self.pixel_len() / width;
            return bs.area_of_tile(
                Some((p_bs, detached)),
                self.bs_blk0,
                place,
                width,
                first_row,
                rows,
            );
        }
        let num_blocks = self.uniform.len();
        let place_newest = &self.block_newest[place * num_blocks..][..num_blocks];
        let min_packed = window_from << Run::FLAG_BITS;
        let len = self.heads.len();
        let rows = len / width;
        let mut area = FlashArea::default();
        let mut scratch = [Run::NONE; RING_BLOCK];
        for row in 0..rows {
            let mut col = 0;
            while col < width {
                let first = row * width + col;
                let span = (RING_BLOCK - first % RING_BLOCK).min(width - col);
                let block_idx = first / RING_BLOCK;
                if place_newest[block_idx] >= window_from {
                    let gidx = blk_base + block_idx;
                    let is_detached = (detached[gidx >> 6] >> (gidx & 63)) & 1 != 0;
                    let (heads, uniform) = if is_detached {
                        (self.heads as &[HeadSlot], self.uniform as &[bool])
                    } else {
                        (parent.heads as &[HeadSlot], parent.uniform as &[bool])
                    };
                    let runs = if place == 0 {
                        RunSource::Heads(heads)
                    } else {
                        RunSource::Packed {
                            slots: heads,
                            place,
                        }
                    };
                    if uniform[block_idx] {
                        let run = runs.get(block_idx * RING_BLOCK);
                        if run.0 >= min_packed {
                            area.include_row(first_row + row, col, col + span, span);
                        }
                    } else if span == RING_BLOCK {
                        let mask = runs.active_mask_64_only(first, window_from);
                        if mask != 0 {
                            let count = mask.count_ones() as usize;
                            let left = mask.trailing_zeros() as usize;
                            let right = RING_BLOCK - mask.leading_zeros() as usize;
                            area.include_row(first_row + row, col + left, col + right, count);
                        }
                    } else {
                        let block = runs.slice(first, span, window_from, &mut scratch);
                        let mask = super::mask_of(block, |run| run.0 >= min_packed);
                        if mask != 0 {
                            let count = mask.count_ones() as usize;
                            let left = mask.trailing_zeros() as usize;
                            let right = RING_BLOCK - mask.leading_zeros() as usize;
                            area.include_row(first_row + row, col + left, col + right, count);
                        }
                    }
                }
                col += span;
            }
        }
        area.under = [area.pixels; RunReadings::COUNT];
        area
    }

    /// Maximum recorded frame across all blocks in this tile at ring `place`.
    pub(crate) fn max_newest_at(&self, place: usize) -> FrameNumber {
        if self.bs.is_some() {
            return self.bs_band_newest.get(place).copied().unwrap_or(0);
        }
        let num_blocks = self.uniform.len();
        self.block_newest[place * num_blocks..][..num_blocks]
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
    }

    /// Read the current tile while the runs still describe this frame. Later
    /// changes in the same batch can displace runs in the packed history.
    pub(crate) fn tier_pixel(
        &self,
        pixel: usize,
        place: usize,
        number: FrameNumber,
        from: FrameNumber,
    ) -> Option<bool> {
        if let Some(bs) = self.bs.as_deref() {
            return bs.tier_pixel(self.bs_blk0 * RING_BLOCK + pixel, place + 1, number, from);
        }
        let block = pixel / RING_BLOCK;
        let index = if self.uniform[block] {
            block * RING_BLOCK
        } else {
            pixel
        };
        let slot = self.heads[index];
        let run = unpack_run(slot.head, slot.last, place);
        (run.frame() >= from).then(|| run.started_after_a_pause())
    }

    /// Captures the exact tile-local failure snapshot (`area` with all four `under`
    /// lenient counts, optional `Boxes` transition counts, and optional NHK relaxed-tier
    /// fast area, strengths, run-start flags, and all four `flashing_since` dates) while
    /// this packed (`direct == 1`) tile's rings and strengths are L2-resident.
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "single-pass vectorized tile snapshot combines flash area, lenient readings, balanced boxes, and NHK relaxed tier"
    )]
    pub(crate) fn over_snapshot_tile(
        &self,
        parent: Option<(&Self, &[u64], usize)>,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, super::tier::TierStrongRef<'_>, FrameNumber, bool)>,
        boxes: Option<(super::balance::Boxes, &[u64], &[u64])>,
        window_from: FrameNumber,
        width: usize,
        first_row: usize,
        write_cache: Option<&mut [SnapBlockCache]>,
        read_cache: Option<(&[SnapBlockCache], Option<u32>)>,
    ) -> Option<BatchOverSnap> {
        if let Some(bs) = self.bs.as_deref() {
            let p_arg = parent.map(|(p, det, _)| (p.bs.as_deref().expect("parent bs"), det));
            let rows = self.pixel_len() / width;
            return bs.over_snapshot_tile(
                p_arg,
                self.bs_blk0,
                self.bs_blk1,
                self.bs_ring,
                place,
                edge_frames,
                tier,
                boxes,
                self.bs_last_now,
                window_from,
                width,
                first_row,
                rows,
                write_cache,
                read_cache,
            );
        }
        let tier = tier.map(|(fp, sr, now, ns)| {
            let super::tier::TierStrongRef::Dense(slots) = sr else {
                unreachable!("non-bitsliced BandRing requires dense StrengthSlot tier");
            };
            (fp, slots, now, ns)
        });
        debug_assert_eq!(self.direct, 1);
        let num_blocks = self.uniform.len();
        let mut write_cache = write_cache;
        let place_newest = &self.block_newest[place * num_blocks..][..num_blocks];
        if !place_newest.iter().any(|&f| f >= window_from) {
            if let Some(wc) = write_cache.as_deref_mut() {
                wc[..num_blocks].fill(SnapBlockCache::default());
            }
            return None;
        }
        let ring = self.places.len();
        let place_u32 = u32::try_from(place).expect("place fits u32");
        let len = self.heads.len();
        let rows = len / width;
        let mut area = FlashArea::default();

        let first_box_row = boxes.map_or(0, |(b, _, _)| first_row / b.side());
        let box_cols = boxes.map_or(0, |(b, _, _)| b.columns());
        let box_rows = boxes.map_or(0, |(b, _, _)| {
            (first_row + rows).div_ceil(b.side()) - first_box_row
        });
        let mut box_counts: Vec<[u32; 2]> = Vec::new();

        let mut tier_fast = FlashArea::default();
        let mut tier_strong = FlashArea::default();
        let mut tier_run_started = false;
        let mut tier_run_started_without = false;
        let mut tier_since: [Option<Since>; 4] = [None; 4];
        let mut since_saturated = !tier.is_some_and(|(_, _, _, need_since)| need_since);

        let mut update_since =
            |slot: HeadSlot, active_runs: usize, total_runs: usize, without: bool| {
                if since_saturated {
                    return;
                }
                let head_run = slot.head;
                let head_frame = head_run.frame();
                let hist = slot.last.0;
                let start_bits = hist & STARTS;
                let has_pause = (hist & PAUSE) != 0;
                let d = (head_frame - window_from).min(31);
                let in_win_bits = start_bits & (u32::MAX >> (31 - d));
                let ring_full = active_runs >= ring;
                let oldest_frame = if ring_full {
                    unpack_run(head_run, slot.last, ring - 1).frame()
                } else {
                    head_frame - in_win_bits.ilog2()
                };
                if ring_full {
                    merge_since(&mut tier_since[0], window_from, true);
                    merge_since(&mut tier_since[2], oldest_frame, true);
                } else {
                    merge_since(&mut tier_since[0], oldest_frame, false);
                    merge_since(&mut tier_since[2], oldest_frame, false);
                }
                if without {
                    if has_pause && active_runs == total_runs && total_runs <= ring {
                        let without_msb = in_win_bits ^ (1_u32 << in_win_bits.ilog2());
                        let dated = head_frame - without_msb.ilog2();
                        merge_since(&mut tier_since[1], dated, false);
                        merge_since(&mut tier_since[3], dated, false);
                    } else if ring_full {
                        merge_since(&mut tier_since[1], window_from, true);
                        merge_since(&mut tier_since[3], oldest_frame, true);
                    } else {
                        merge_since(&mut tier_since[1], oldest_frame, false);
                        merge_since(&mut tier_since[3], oldest_frame, false);
                    }
                }
                if tier_since
                    .iter()
                    .all(|s| matches!(s, Some(v) if v.frame == window_from && v.ring_was_full))
                {
                    since_saturated = true;
                }
            };

        for row in 0..rows {
            let row_y = first_row + row;
            let mut col = 0;
            while col < width {
                let first = row * width + col;
                let span = (RING_BLOCK - first % RING_BLOCK).min(width - col);
                let block_idx = first / RING_BLOCK;
                if let Some(wc) = write_cache.as_deref_mut() {
                    wc[block_idx] = SnapBlockCache::default();
                }
                if place_newest[block_idx] >= window_from {
                    let (heads, uniform, is_attached) =
                        if let Some((p_ring, detached, blk_base)) = parent {
                            let gidx = blk_base + block_idx;
                            if (detached[gidx >> 6] >> (gidx & 63)) & 1 != 0 {
                                (self.heads as &[HeadSlot], self.uniform as &[bool], false)
                            } else {
                                (p_ring.heads as &[HeadSlot], p_ring.uniform as &[bool], true)
                            }
                        } else {
                            (self.heads as &[HeadSlot], self.uniform as &[bool], false)
                        };

                    if uniform[block_idx] {
                        let slot = heads[block_idx * RING_BLOCK];
                        let head_run = slot.head;
                        let head_frame = head_run.frame();
                        let hist = slot.last.0;
                        if head_frame >= window_from && (hist & 1) != 0 {
                            let d = (head_frame - window_from).min(31);
                            let start_bits = hist & STARTS;
                            let active_runs = (start_bits << (31 - d)).count_ones();
                            if active_runs > place_u32 {
                                let has_pause = (hist & PAUSE) != 0;
                                let total_runs = if has_pause {
                                    start_bits.count_ones()
                                } else {
                                    0
                                };
                                let without = !has_pause || total_runs != place_u32 + 1;
                                area.include_row(row_y, col, col + span, span);
                                let mut block_under = [0_u64; 4];
                                if let Some(ef) = edge_frames {
                                    let s64 = span as u64;
                                    if !has_pause && ofcom_pigeonhole_close(active_runs, d, ef) {
                                        block_under = [s64; 4];
                                        for dst in &mut area.under {
                                            *dst += s64;
                                        }
                                    } else {
                                        let run = unpack_run(head_run, slot.last, place);
                                        let close = unpack_close(head_run, slot.last, ef);
                                        let kept = kept_under(run, Some(close), window_from);
                                        for ((dst, bu), &k) in
                                            area.under.iter_mut().zip(&mut block_under).zip(&kept)
                                        {
                                            if k {
                                                *dst += s64;
                                                *bu = s64;
                                            }
                                        }
                                    }
                                } else if without {
                                    let s64 = span as u64;
                                    area.under[1] += s64;
                                    block_under[1] = s64;
                                }
                                if let Some(wc) = write_cache.as_deref_mut() {
                                    let full_m = if span == 64 {
                                        !0_u64
                                    } else {
                                        (1_u64 << span) - 1
                                    };
                                    wc[block_idx] = SnapBlockCache {
                                        active_mask: full_m,
                                        wo_mask: if without { full_m } else { 0 },
                                        under: block_under,
                                    };
                                }

                                if let Some((fast_place, strengths, now, _)) = tier {
                                    let fast_u32 =
                                        u32::try_from(fast_place).expect("place fits u32");
                                    if active_runs > fast_u32 {
                                        tier_fast.include_row(row_y, col, col + span, span);
                                        if !has_pause || total_runs != fast_u32 + 1 {
                                            tier_fast.under[1] += span as u64;
                                        }
                                    }
                                    let begins = head_frame == now;
                                    tier_run_started |= begins;
                                    tier_run_started_without |=
                                        begins && without && !head_run.started_after_a_pause();
                                    update_since(
                                        slot,
                                        active_runs as usize,
                                        total_runs as usize,
                                        without,
                                    );
                                    let s_blk = &strengths[first..first + span];
                                    let mut strong_mask = 0_u64;
                                    let mut strong_wo = 0_u32;
                                    for (k, &s_slot) in s_blk.iter().enumerate() {
                                        if s_slot.strong_frame() >= window_from {
                                            strong_mask |= 1_u64 << k;
                                            if without && !s_slot.after_pause() {
                                                strong_wo += 1;
                                            }
                                        }
                                    }
                                    if strong_mask != 0 {
                                        let left = col + strong_mask.trailing_zeros() as usize;
                                        let right =
                                            col + RING_BLOCK - strong_mask.leading_zeros() as usize;
                                        tier_strong.include_row(
                                            row_y,
                                            left,
                                            right,
                                            strong_mask.count_ones() as usize,
                                        );
                                        tier_strong.under[1] += u64::from(strong_wo);
                                    }
                                }

                                if let Some((b, tr_rise, tr_fall)) = boxes {
                                    let side = b.side();
                                    let box_row = row_y / side - first_box_row;
                                    if width.is_multiple_of(64)
                                        && side.is_multiple_of(64)
                                        && span == RING_BLOCK
                                    {
                                        let r_cnt = tr_rise[block_idx].count_ones();
                                        let f_cnt = tr_fall[block_idx].count_ones();
                                        if (r_cnt | f_cnt) != 0 {
                                            if box_counts.is_empty() {
                                                box_counts.resize(box_cols * box_rows, [0, 0]);
                                            }
                                            let slot =
                                                &mut box_counts[box_row * box_cols + col / side];
                                            slot[0] += r_cnt;
                                            slot[1] += f_cnt;
                                        }
                                    } else {
                                        for k in 0..span {
                                            let px = first + k;
                                            let w = px >> 6;
                                            let bit = 1_u64 << (px & 63);
                                            let is_r = (tr_rise[w] & bit) != 0;
                                            let is_f = (tr_fall[w] & bit) != 0;
                                            if is_r || is_f {
                                                if box_counts.is_empty() {
                                                    box_counts.resize(box_cols * box_rows, [0, 0]);
                                                }
                                                box_counts
                                                    [box_row * box_cols + (col + k) / side]
                                                    [usize::from(is_f)] += 1;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if span == RING_BLOCK {
                        let h_blk: &[HeadSlot; 64] =
                            heads[first..first + 64].try_into().expect("64-pixel block");
                        let cached_entry = if is_attached {
                            read_cache.map(|(rc, p_ef)| (rc[block_idx], p_ef))
                        } else {
                            None
                        };
                        let mut active_mask = 0_u64;
                        let mut wo_mask = 0_u64;
                        let mut pigeon_mask = 0_u64;
                        let mut fast_mask = 0_u64;
                        let mut fast_wo_mask = 0_u64;
                        let mut strong_mask = 0_u64;
                        let mut strong_wo_mask = 0_u64;
                        let mut cached_under: Option<[u64; 4]> = None;

                        if let Some((ce, p_ef)) = cached_entry {
                            active_mask = ce.active_mask;
                            wo_mask = ce.wo_mask;
                            if active_mask == 0 {
                                col += span;
                                continue;
                            }
                            if tier.is_none() && p_ef == edge_frames {
                                cached_under = Some(ce.under);
                            } else if let Some((fast_place, strengths, now, _)) = tier {
                                let fast_u32 = u32::try_from(fast_place).expect("place fits u32");
                                let mut cm = active_mask;
                                while cm != 0 {
                                    let k = cm.trailing_zeros() as usize;
                                    cm &= cm - 1;
                                    let bit = 1_u64 << k;
                                    let without = (wo_mask & bit) != 0;
                                    let slot = h_blk[k];
                                    let head_run = slot.head;
                                    let head_frame = head_run.frame();
                                    let hist = slot.last.0;
                                    let d = (head_frame - window_from).min(31);
                                    let start_bits = hist & STARTS;
                                    let active_runs = (start_bits << (31 - d)).count_ones();
                                    let has_pause = (hist & PAUSE) != 0;
                                    let total_runs = if has_pause {
                                        start_bits.count_ones()
                                    } else {
                                        0
                                    };
                                    if active_runs > fast_u32 {
                                        fast_mask |= bit;
                                        if !has_pause || total_runs != fast_u32 + 1 {
                                            fast_wo_mask |= bit;
                                        }
                                    }
                                    let begins = head_frame == now;
                                    tier_run_started |= begins;
                                    tier_run_started_without |=
                                        begins && without && !head_run.started_after_a_pause();
                                    update_since(
                                        slot,
                                        active_runs as usize,
                                        total_runs as usize,
                                        without,
                                    );
                                    let s_slot = strengths[first + k];
                                    if s_slot.strong_frame() >= window_from {
                                        strong_mask |= bit;
                                        if without && !s_slot.after_pause() {
                                            strong_wo_mask |= bit;
                                        }
                                    }
                                }
                            } else if let Some(ef) = edge_frames {
                                let mut cm = active_mask;
                                while cm != 0 {
                                    let k = cm.trailing_zeros() as usize;
                                    cm &= cm - 1;
                                    let slot = h_blk[k];
                                    let hist = slot.last.0;
                                    if (hist & PAUSE) == 0 {
                                        let d = (slot.head.frame() - window_from).min(31);
                                        let start_bits = hist & STARTS;
                                        let active_runs = (start_bits << (31 - d)).count_ones();
                                        if ofcom_pigeonhole_close(active_runs, d, ef) {
                                            pigeon_mask |= 1_u64 << k;
                                        }
                                    }
                                }
                            }
                        } else {
                            let min_packed = window_from << Run::FLAG_BITS;
                            let min_bits: u32 = (1_u32 << (place_u32 + 1)) - 1;
                            let mut cand_flags = [0_u8; 64];
                            let mut any_cand = 0_u8;
                            for k in 0..64 {
                                let slot = h_blk[k];
                                let c = u8::from(
                                    slot.head.0 >= min_packed && (slot.last.0 & STARTS) >= min_bits,
                                );
                                cand_flags[k] = c;
                                any_cand |= c;
                            }
                            if any_cand == 0 {
                                col += span;
                                continue;
                            }
                            let mut cm = super::detection::pack_flags_64(&cand_flags, 64);
                            if let Some((fast_place, strengths, now, _)) = tier {
                                let fast_u32 = u32::try_from(fast_place).expect("place fits u32");
                                while cm != 0 {
                                    let k = cm.trailing_zeros() as usize;
                                    cm &= cm - 1;
                                    let slot = h_blk[k];
                                    let head_run = slot.head;
                                    let head_frame = head_run.frame();
                                    let hist = slot.last.0;
                                    if (hist & 1) == 0 {
                                        continue;
                                    }
                                    let d = (head_frame - window_from).min(31);
                                    let start_bits = hist & STARTS;
                                    let active_runs = (start_bits << (31 - d)).count_ones();
                                    if active_runs <= place_u32 {
                                        continue;
                                    }
                                    let bit = 1_u64 << k;
                                    active_mask |= bit;
                                    let has_pause = (hist & PAUSE) != 0;
                                    let total_runs = if has_pause {
                                        start_bits.count_ones()
                                    } else {
                                        0
                                    };
                                    let without = !has_pause || total_runs != place_u32 + 1;
                                    if without {
                                        wo_mask |= bit;
                                    }
                                    if active_runs > fast_u32 {
                                        fast_mask |= bit;
                                        if !has_pause || total_runs != fast_u32 + 1 {
                                            fast_wo_mask |= bit;
                                        }
                                    }
                                    let begins = head_frame == now;
                                    tier_run_started |= begins;
                                    tier_run_started_without |=
                                        begins && without && !head_run.started_after_a_pause();
                                    update_since(
                                        slot,
                                        active_runs as usize,
                                        total_runs as usize,
                                        without,
                                    );
                                    let s_slot = strengths[first + k];
                                    if s_slot.strong_frame() >= window_from {
                                        strong_mask |= bit;
                                        if without && !s_slot.after_pause() {
                                            strong_wo_mask |= bit;
                                        }
                                    }
                                }
                            } else if let Some(ef) = edge_frames {
                                while cm != 0 {
                                    let k = cm.trailing_zeros() as usize;
                                    cm &= cm - 1;
                                    let slot = h_blk[k];
                                    let head_frame = slot.head.frame();
                                    let hist = slot.last.0;
                                    if (hist & 1) == 0 {
                                        continue;
                                    }
                                    let d = (head_frame - window_from).min(31);
                                    let start_bits = hist & STARTS;
                                    let active_runs = (start_bits << (31 - d)).count_ones();
                                    if active_runs <= place_u32 {
                                        continue;
                                    }
                                    let bit = 1_u64 << k;
                                    active_mask |= bit;
                                    let has_pause = (hist & PAUSE) != 0;
                                    if !has_pause {
                                        wo_mask |= bit;
                                        if ofcom_pigeonhole_close(active_runs, d, ef) {
                                            pigeon_mask |= bit;
                                        }
                                    } else if start_bits.count_ones() != place_u32 + 1 {
                                        wo_mask |= bit;
                                    }
                                }
                            } else {
                                while cm != 0 {
                                    let k = cm.trailing_zeros() as usize;
                                    cm &= cm - 1;
                                    let slot = h_blk[k];
                                    let head_frame = slot.head.frame();
                                    let hist = slot.last.0;
                                    if (hist & 1) == 0 {
                                        continue;
                                    }
                                    let d = (head_frame - window_from).min(31);
                                    let start_bits = hist & STARTS;
                                    let active_runs = (start_bits << (31 - d)).count_ones();
                                    if active_runs <= place_u32 {
                                        continue;
                                    }
                                    let bit = 1_u64 << k;
                                    active_mask |= bit;
                                    let has_pause = (hist & PAUSE) != 0;
                                    if !has_pause || start_bits.count_ones() != place_u32 + 1 {
                                        wo_mask |= bit;
                                    }
                                }
                            }
                        }
                        if active_mask != 0 {
                            let left = col + active_mask.trailing_zeros() as usize;
                            let right = col + RING_BLOCK - active_mask.leading_zeros() as usize;
                            area.include_row(row_y, left, right, active_mask.count_ones() as usize);
                            let mut block_under = [0_u64; 4];
                            if let Some(cu) = cached_under {
                                block_under = cu;
                                for (dst, &u) in area.under.iter_mut().zip(&cu) {
                                    *dst += u;
                                }
                            } else if let Some(ef) = edge_frames {
                                let pcnt = u64::from(pigeon_mask.count_ones());
                                if pcnt > 0 {
                                    block_under = [pcnt; 4];
                                }
                                let mut m = active_mask & !pigeon_mask;
                                while m != 0 {
                                    let k = m.trailing_zeros() as usize;
                                    m &= m - 1;
                                    let slot = h_blk[k];
                                    let run = unpack_run(slot.head, slot.last, place);
                                    let close = unpack_close(slot.head, slot.last, ef);
                                    let kept = kept_under(run, Some(close), window_from);
                                    for (bu, &flag) in block_under.iter_mut().zip(&kept) {
                                        *bu += u64::from(flag);
                                    }
                                }
                                for (dst, &u) in area.under.iter_mut().zip(&block_under) {
                                    *dst += u;
                                }
                            } else {
                                let wo = u64::from(wo_mask.count_ones());
                                area.under[1] += wo;
                                block_under[1] = wo;
                            }
                            if let Some(wc) = write_cache.as_deref_mut() {
                                wc[block_idx] = SnapBlockCache {
                                    active_mask,
                                    wo_mask,
                                    under: block_under,
                                };
                            }
                            if fast_mask != 0 {
                                let fl = col + fast_mask.trailing_zeros() as usize;
                                let fr = col + RING_BLOCK - fast_mask.leading_zeros() as usize;
                                tier_fast.include_row(
                                    row_y,
                                    fl,
                                    fr,
                                    fast_mask.count_ones() as usize,
                                );
                                tier_fast.under[1] += u64::from(fast_wo_mask.count_ones());
                            }
                            if strong_mask != 0 {
                                let sl = col + strong_mask.trailing_zeros() as usize;
                                let sr = col + RING_BLOCK - strong_mask.leading_zeros() as usize;
                                tier_strong.include_row(
                                    row_y,
                                    sl,
                                    sr,
                                    strong_mask.count_ones() as usize,
                                );
                                tier_strong.under[1] += u64::from(strong_wo_mask.count_ones());
                            }
                            if let Some((b, tr_rise, tr_fall)) = boxes {
                                let side = b.side();
                                let box_row = row_y / side - first_box_row;
                                if width.is_multiple_of(64) && side.is_multiple_of(64) {
                                    let r_cnt = (tr_rise[block_idx] & active_mask).count_ones();
                                    let f_cnt = (tr_fall[block_idx] & active_mask).count_ones();
                                    if (r_cnt | f_cnt) != 0 {
                                        if box_counts.is_empty() {
                                            box_counts.resize(box_cols * box_rows, [0, 0]);
                                        }
                                        let slot = &mut box_counts[box_row * box_cols + col / side];
                                        slot[0] += r_cnt;
                                        slot[1] += f_cnt;
                                    }
                                } else {
                                    let mut m = active_mask;
                                    while m != 0 {
                                        let k = m.trailing_zeros() as usize;
                                        m &= m - 1;
                                        let px = first + k;
                                        let w = px >> 6;
                                        let bit = 1_u64 << (px & 63);
                                        let is_r = (tr_rise[w] & bit) != 0;
                                        let is_f = (tr_fall[w] & bit) != 0;
                                        if is_r || is_f {
                                            if box_counts.is_empty() {
                                                box_counts.resize(box_cols * box_rows, [0, 0]);
                                            }
                                            box_counts[box_row * box_cols + (col + k) / side]
                                                [usize::from(is_f)] += 1;
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        let mut active_mask = 0_u64;
                        let mut fast_mask = 0_u64;
                        let mut strong_mask = 0_u64;
                        let mut wo_count = 0_u32;
                        let mut fast_wo = 0_u32;
                        let mut strong_wo = 0_u32;
                        for k in 0..span {
                            let px = first + k;
                            let slot = heads[px];
                            let head_run = slot.head;
                            let head_frame = head_run.frame();
                            let hist = slot.last.0;
                            if head_frame < window_from || (hist & 1) == 0 {
                                continue;
                            }
                            let d = (head_frame - window_from).min(31);
                            let start_bits = hist & STARTS;
                            let active_runs = (start_bits << (31 - d)).count_ones();
                            if active_runs <= place_u32 {
                                continue;
                            }
                            active_mask |= 1_u64 << k;
                            let has_pause = (hist & PAUSE) != 0;
                            let total_runs = if has_pause {
                                start_bits.count_ones()
                            } else {
                                0
                            };
                            let without = !has_pause || total_runs != place_u32 + 1;
                            if let Some(ef) = edge_frames {
                                let run = unpack_run(head_run, slot.last, place);
                                let close = unpack_close(head_run, slot.last, ef);
                                let kept = kept_under(run, Some(close), window_from);
                                for (dst, &flag) in area.under.iter_mut().zip(&kept) {
                                    *dst += u64::from(flag);
                                }
                            } else {
                                wo_count += u32::from(without);
                            }
                            if let Some((fast_place, strengths, now, _)) = tier {
                                let fast_u32 = u32::try_from(fast_place).expect("place fits u32");
                                if active_runs > fast_u32 {
                                    fast_mask |= 1_u64 << k;
                                    fast_wo += u32::from(!has_pause || total_runs != fast_u32 + 1);
                                }
                                let begins = head_frame == now;
                                tier_run_started |= begins;
                                tier_run_started_without |=
                                    begins && without && !head_run.started_after_a_pause();
                                update_since(
                                    slot,
                                    active_runs as usize,
                                    total_runs as usize,
                                    without,
                                );
                                let s_slot = strengths[px];
                                if s_slot.strong_frame() >= window_from {
                                    strong_mask |= 1_u64 << k;
                                    strong_wo += u32::from(without && !s_slot.after_pause());
                                }
                            }
                        }
                        if active_mask != 0 {
                            let left = col + active_mask.trailing_zeros() as usize;
                            let right = col + RING_BLOCK - active_mask.leading_zeros() as usize;
                            area.include_row(row_y, left, right, active_mask.count_ones() as usize);
                            if edge_frames.is_none() {
                                area.under[1] += u64::from(wo_count);
                            }
                            if fast_mask != 0 {
                                let fl = col + fast_mask.trailing_zeros() as usize;
                                let fr = col + RING_BLOCK - fast_mask.leading_zeros() as usize;
                                tier_fast.include_row(
                                    row_y,
                                    fl,
                                    fr,
                                    fast_mask.count_ones() as usize,
                                );
                                tier_fast.under[1] += u64::from(fast_wo);
                            }
                            if strong_mask != 0 {
                                let sl = col + strong_mask.trailing_zeros() as usize;
                                let sr = col + RING_BLOCK - strong_mask.leading_zeros() as usize;
                                tier_strong.include_row(
                                    row_y,
                                    sl,
                                    sr,
                                    strong_mask.count_ones() as usize,
                                );
                                tier_strong.under[1] += u64::from(strong_wo);
                            }
                            if let Some((b, tr_rise, tr_fall)) = boxes {
                                let side = b.side();
                                let box_row = row_y / side - first_box_row;
                                let mut m = active_mask;
                                while m != 0 {
                                    let k = m.trailing_zeros() as usize;
                                    m &= m - 1;
                                    let px = first + k;
                                    let w = px >> 6;
                                    let bit = 1_u64 << (px & 63);
                                    let is_r = (tr_rise[w] & bit) != 0;
                                    let is_f = (tr_fall[w] & bit) != 0;
                                    if is_r || is_f {
                                        if box_counts.is_empty() {
                                            box_counts.resize(box_cols * box_rows, [0, 0]);
                                        }
                                        box_counts[box_row * box_cols + (col + k) / side]
                                            [usize::from(is_f)] += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                col += span;
            }
        }
        if area.pixels == 0 {
            return None;
        }
        if edge_frames.is_none() {
            area.under = [area.pixels, area.under[1], area.pixels, area.under[1]];
        }
        let tier_snap = tier.map(|_| {
            tier_fast.under = [
                tier_fast.pixels,
                tier_fast.under[1],
                tier_fast.pixels,
                tier_fast.under[1],
            ];
            tier_strong.under = [
                tier_strong.pixels,
                tier_strong.under[1],
                tier_strong.pixels,
                tier_strong.under[1],
            ];
            BatchTierSnap {
                fast_area: tier_fast,
                flashing: super::tier::Flashing {
                    strong: tier_strong,
                    run_started: tier_run_started,
                    run_started_without_pauses: tier_run_started_without,
                },
                since: tier_since,
            }
        });
        Some(BatchOverSnap {
            area,
            first_box_row,
            box_counts,
            tier: tier_snap,
        })
    }
}

impl Counter {
    /// Snapshots per-band histogram totals (`num_bands * ring`) when valid.
    pub(crate) fn snapshot_band_hist_totals(&self) -> Vec<u32> {
        if self.hist_valid && self.band_hist_enabled && !self.band_hist_total.is_empty() {
            self.band_hist_total.clone()
        } else {
            Vec::new()
        }
    }

    /// Evaluates pigeonhole / strip-sum window bounds directly from a snapshotted
    /// `band_hist_total` array without mutating `Counter`.
    #[expect(
        clippy::too_many_arguments,
        reason = "band histogram slice, geometry, place, window dimensions and area predicate"
    )]
    pub(crate) fn window_band_bounds_from_totals(
        totals: &[u32],
        ring: usize,
        num_bands: usize,
        width: usize,
        place: usize,
        window_width: u32,
        window_height: u32,
        allow_pigeonhole: bool,
        exceeds: &impl Fn(u32) -> bool,
    ) -> WindowBandCheck {
        if totals.len() < num_bands * ring || window_width == 0 || window_height == 0 {
            return WindowBandCheck::Unknown;
        }
        let bh = crate::bands::BAND_ROWS;
        let h = usize::try_from(window_height).expect("window height fits");
        let w = usize::try_from(window_width).expect("window width fits");
        if allow_pigeonhole {
            let min_span = (h / bh).min(num_bands);
            if min_span >= 1 {
                let h_cols = u32::try_from(width.div_ceil(w)).expect("cols fit");
                let mut sum = 0_u32;
                for b in 0..min_span {
                    sum += totals[b * ring + place];
                }
                if exceeds(sum.div_ceil(h_cols)) {
                    return WindowBandCheck::DefinitelyExceeds;
                }
                for b in min_span..num_bands {
                    sum += totals[b * ring + place];
                    sum -= totals[(b - min_span) * ring + place];
                    if exceeds(sum.div_ceil(h_cols)) {
                        return WindowBandCheck::DefinitelyExceeds;
                    }
                }
            }
        }
        let max_span = if h <= 1 {
            1
        } else {
            ((h - 2) / bh + 2).min(num_bands)
        };
        let mut active = vec![false; num_bands];
        let mut any = false;
        let mut sum = 0_u32;
        for b in 0..max_span {
            sum += totals[b * ring + place];
        }
        if exceeds(sum) {
            any = true;
            active[..max_span].fill(true);
        }
        for b in max_span..num_bands {
            sum += totals[b * ring + place];
            sum -= totals[(b - max_span) * ring + place];
            if exceeds(sum) {
                any = true;
                active[b + 1 - max_span..=b].fill(true);
            }
        }
        if any {
            WindowBandCheck::ActiveBands(active)
        } else {
            WindowBandCheck::NoneExceeds
        }
    }

    /// Advances `cur_wf`, `last_now`, and clears `slot_frame`/`blk_has_start` across all bands
    /// when a bit-sliced counter has zero active runs and zero events during a batch.
    pub(crate) fn advance_empty_bs_window(
        &mut self,
        first_frame: FrameNumber,
        last_frame: FrameNumber,
        first_wf: FrameNumber,
        last_wf: FrameNumber,
    ) {
        for b in &mut self.bs {
            b.advance_empty_batch(first_frame, last_frame, first_wf, last_wf);
        }
    }

    /// Computes exact `16×16` [`CoarseTiles`] for a single run level `place` (`0..ring`)
    /// at historical frame `target_frame <= now`, scanning ONLY bands enabled by
    /// `active_bands` whose `band_hist` (when provided) and `band_newest[band][place]` can
    /// contribute, and ONLY 64-pixel blocks with `block_newest[place] >= target_wf`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "single-level historical coarse tile scan over active bands"
    )]
    pub(crate) fn coarse_tiles_at_frame_level(
        &self,
        place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        is_latest: bool,
        active_bands: Option<&[bool]>,
        band_hist: &[u32],
        bands: &Bands,
    ) -> super::window::CoarseTiles {
        debug_assert!(self.is_spill_ready());
        let width = usize::try_from(self.width).expect("width fits usize");
        let height = self.pixels / width;
        let num_bands = self.band_newest.len();
        let tw = width.div_ceil(16);
        let band_pixels = width * crate::bands::BAND_ROWS;
        let blocks_per_row = width / RING_BLOCK;
        let has_hist = band_hist.len() >= num_bands * self.ring;
        if !self.bs.is_empty() {
            let thresh = place + 1;
            let scan_bs = |band: usize| -> Vec<u32> {
                let mut out = vec![0_u32; tw];
                if active_bands.is_some_and(|ab| !ab[band])
                    || self.band_newest[band][place] < target_wf
                    || (has_hist && band_hist[band * self.ring + place] == 0)
                {
                    return out;
                }
                let bs = &self.bs[band];
                let dp = bs.build_delta_plan(target_frame, target_wf);
                let rows = bs.pixels / width;
                for row in 0..rows {
                    let row_blk = row * blocks_per_row;
                    for bx in 0..blocks_per_row {
                        let m = bs.active_mask_with_plan(row_blk + bx, &dp, thresh);
                        if m != 0 {
                            let base_tile = bx * 4;
                            out[base_tile] += (m & 0xFFFF).count_ones();
                            out[base_tile + 1] += ((m >> 16) & 0xFFFF).count_ones();
                            out[base_tile + 2] += ((m >> 32) & 0xFFFF).count_ones();
                            out[base_tile + 3] += (m >> 48).count_ones();
                        }
                    }
                }
                out
            };
            let per_band: Vec<Vec<u32>> = if num_bands >= 2 && !bands.is_single_threaded() {
                bands.run((0..num_bands).collect(), scan_bs)
            } else {
                (0..num_bands).map(scan_bs).collect()
            };
            return super::window::CoarseTiles::from_band_counts(width, height, &per_band);
        }
        let scan_band = |band: usize| -> Vec<u32> {
            let mut out = vec![0_u32; tw];
            if active_bands.is_some_and(|ab| !ab[band])
                || self.band_newest[band][place] < target_wf
                || (has_hist && band_hist[band * self.ring + place] == 0)
            {
                return out;
            }
            let b_px0 = band * band_pixels;
            let b_len = band_pixels.min(self.pixels - b_px0);
            let rows = b_len / width;
            let heads = &self.heads[b_px0..b_px0 + b_len];
            let spill = &self.spill[b_px0..b_px0 + b_len];
            let sp_act = &self.spill_active[band];
            let uni = &self.uniform[band];
            let num_blocks = uni.len();
            let place_bn = &self.block_newest[band][place * num_blocks..][..num_blocks];
            let min_packed = target_wf << Run::FLAG_BITS;
            for row in 0..rows {
                let row_blk = row * blocks_per_row;
                for bx in 0..blocks_per_row {
                    let block_idx = row_blk + bx;
                    if place_bn[block_idx] < target_wf {
                        continue;
                    }
                    let first = block_idx * RING_BLOCK;
                    let base_tile = bx * 4;
                    let has_sp = !is_latest && sp_act[block_idx] != 0;
                    let place_u32 = u32::try_from(place).expect("place fits u32");
                    if uni[block_idx] {
                        let slot = heads[first];
                        if slot.head.0 >= min_packed && ((slot.last.0 & 1) != 0 || has_sp) {
                            let hf = slot.head.frame();
                            let w = if is_latest
                                || ((slot.last.0 & 1) != 0
                                    && hf <= target_frame
                                    && hf - target_wf <= 25)
                            {
                                let d = (hf - target_wf).min(25);
                                (slot.last.0 & STARTS) & ((1_u32 << (d + 1)) - 1)
                            } else {
                                let sp = if has_sp { spill[first] } else { 0 };
                                starts_in_win_bits_only(slot, sp, target_frame, target_wf)
                            };
                            if w.count_ones() > place_u32 {
                                for t in 0..4 {
                                    out[base_tile + t] += 16;
                                }
                            }
                        }
                    } else {
                        let h_blk: &[HeadSlot; 64] =
                            heads[first..first + 64].try_into().expect("64-pixel block");
                        let mut live_flags = [0_u8; 64];
                        let mut any_live = 0_u8;
                        for k in 0..64 {
                            let c = u8::from(
                                h_blk[k].head.0 >= min_packed
                                    && ((h_blk[k].last.0 & 1) != 0 || has_sp),
                            );
                            live_flags[k] = c;
                            any_live |= c;
                        }
                        if any_live == 0 {
                            continue;
                        }
                        let live_mask = super::detection::pack_flags_64(&live_flags, 64);
                        for t in 0..4 {
                            let mut sub = (live_mask >> (t * 16)) & 0xFFFF;
                            if sub == 0 {
                                continue;
                            }
                            let base_k = t * 16;
                            let mut cnt = 0_u32;
                            if place == 0 && is_latest {
                                cnt = sub.count_ones();
                            } else {
                                while sub != 0 {
                                    let bit = sub.trailing_zeros() as usize;
                                    sub &= sub - 1;
                                    let idx = base_k + bit;
                                    let slot = h_blk[idx];
                                    let hf = slot.head.frame();
                                    let w = if is_latest
                                        || ((slot.last.0 & 1) != 0
                                            && hf <= target_frame
                                            && hf - target_wf <= 25)
                                    {
                                        let d = (hf - target_wf).min(25);
                                        (slot.last.0 & STARTS) & ((1_u32 << (d + 1)) - 1)
                                    } else {
                                        let sp = if has_sp { spill[first + idx] } else { 0 };
                                        starts_in_win_bits_only(slot, sp, target_frame, target_wf)
                                    };
                                    cnt += u32::from(w.count_ones() > place_u32);
                                }
                            }
                            out[base_tile + t] += cnt;
                        }
                    }
                }
            }
            out
        };
        let mut active_indices = Vec::new();
        for band in 0..num_bands {
            if active_bands.is_none_or(|ab| ab[band])
                && self.band_newest[band][place] >= target_wf
                && (!has_hist || band_hist[band * self.ring + place] > 0)
            {
                active_indices.push(band);
            }
        }
        let mut band_counts: Vec<Vec<u32>> = (0..num_bands).map(|_| vec![0_u32; tw]).collect();
        if active_indices.len() >= 2 && !bands.is_single_threaded() {
            let computed = bands.run(active_indices.clone(), scan_band);
            for (band, counts) in active_indices.into_iter().zip(computed) {
                band_counts[band] = counts;
            }
        } else {
            for band in active_indices {
                band_counts[band] = scan_band(band);
            }
        }
        super::window::CoarseTiles::from_band_counts(width, height, &band_counts)
    }

    /// Computes exact [`super::window::CoarseTiles`] across up to 12 frames and all 7 levels
    /// (`0..7`) in ONE single L2-resident band-outer pass over active bands, with exact
    /// frame-to-frame band reuse whenever a band had zero writes and identical `band_hist`.
    #[expect(
        clippy::too_many_lines,
        clippy::similar_names,
        clippy::cast_possible_truncation,
        reason = "fused band-outer multi-frame multi-level coarse tile scan keeps band heads+spill in L2"
    )]
    pub(crate) fn coarse_tiles_batch_multi_level<const N: usize>(
        &self,
        frame_windows: &[(FrameNumber, FrameNumber)],
        frame_lvls: &[u8],
        band_frame_mask: &[u32],
        band_hist_f: &[Vec<u32>],
        band_wrote: &[[bool; N]],
        bands: &Bands,
    ) -> Vec<[Option<super::window::CoarseTiles>; 7]> {
        type BandRowsOut = (usize, Vec<(u8, u8, Vec<u16>)>);
        type BandTileGrid = [Option<Vec<Option<Vec<u16>>>>; 7];
        let k = frame_windows.len();
        let width = usize::try_from(self.width).expect("width fits usize");
        let height = self.pixels / width;
        let mut results: Vec<[Option<super::window::CoarseTiles>; 7]> =
            (0..k).map(|_| core::array::from_fn(|_| None)).collect();
        if k == 0 || !self.is_spill_ready() || !width.is_multiple_of(RING_BLOCK) {
            // Fallback to single-frame calls when packed spill layout is not active.
            for f in 0..k {
                let lvls = frame_lvls[f];
                if lvls == 0 {
                    continue;
                }
                let (tf, twf) = frame_windows[f];
                let is_latest = f + 1 == k;
                for (lvl, slot) in results[f].iter_mut().enumerate() {
                    if (lvls >> lvl) & 1 != 0 {
                        *slot = Some(self.coarse_tiles_at_frame_level(
                            lvl,
                            tf,
                            twf,
                            is_latest,
                            None,
                            &band_hist_f[f],
                            bands,
                        ));
                    }
                }
            }
            return results;
        }
        let num_bands = self.band_newest.len();
        let tw = width.div_ceil(super::window::COARSE_TILE);
        let band_pixels = width * crate::bands::BAND_ROWS;
        let blocks_per_row = width / RING_BLOCK;
        let ring = self.ring;
        debug_assert!(ring >= 7 && k <= N);

        // Identify bands that need at least one frame scanned.
        let mut active_bands: Vec<usize> = Vec::with_capacity(num_bands);
        for (band, &fmask) in band_frame_mask.iter().enumerate().take(num_bands) {
            if fmask == 0 {
                continue;
            }
            let mut min_lvl = 7_usize;
            let mut min_wf = u32::MAX;
            let mut fm = fmask;
            while fm != 0 {
                let f = fm.trailing_zeros() as usize;
                fm &= fm - 1;
                let lvls = frame_lvls[f];
                if lvls != 0 {
                    min_lvl = min_lvl.min(lvls.trailing_zeros() as usize);
                    min_wf = min_wf.min(frame_windows[f].1);
                }
            }
            if min_lvl < 7 && self.band_newest[band][min_lvl] >= min_wf {
                active_bands.push(band);
            }
        }

        // Band-outer parallel scan: each band's state is loaded ONCE into L1D/L2.
        if !self.bs.is_empty() {
            let scan_bs_band = |band: usize| -> Vec<(u8, u8, Vec<u16>)> {
                let bs = &self.bs[band];
                let rows = bs.pixels / width;
                bs.coarse_tiles_band_multi_level::<N>(
                    band,
                    width,
                    rows,
                    ring,
                    frame_windows,
                    frame_lvls,
                    band_frame_mask[band],
                    band_hist_f,
                    band_wrote,
                )
            };
            let per_band: Vec<BandRowsOut> =
                if active_bands.len() >= 2 && !bands.is_single_threaded() {
                    let computed = bands.run(active_bands.clone(), scan_bs_band);
                    active_bands.into_iter().zip(computed).collect()
                } else {
                    active_bands
                        .into_iter()
                        .map(|b| (b, scan_bs_band(b)))
                        .collect()
                };
            let mut grid: Vec<BandTileGrid> = (0..k)
                .map(|f| {
                    let lvls = frame_lvls[f];
                    core::array::from_fn(|lvl| {
                        ((lvls >> lvl) & 1 != 0).then(|| vec![None; num_bands])
                    })
                })
                .collect();
            for (band, rows_out) in per_band {
                for (f_u8, lvl_u8, row) in rows_out {
                    if let Some(bands_vec) = &mut grid[usize::from(f_u8)][usize::from(lvl_u8)] {
                        bands_vec[band] = Some(row);
                    }
                }
            }
            for (f, lvls_grid) in grid.iter().enumerate() {
                for (lvl, opt_bands) in lvls_grid.iter().enumerate() {
                    if let Some(bands_vec) = opt_bands {
                        let refs: Vec<Option<&[u16]>> =
                            bands_vec.iter().map(|o| o.as_deref()).collect();
                        results[f][lvl] = Some(super::window::CoarseTiles::from_band_counts_u16(
                            width, height, &refs,
                        ));
                    }
                }
            }
            return results;
        }
        let scan_band = |band: usize| -> Vec<(u8, u8, Vec<u16>)> {
            let fmask = band_frame_mask[band];
            let mut active_f = [0_usize; N];
            let mut n_act = 0_usize;
            let mut fm = fmask;
            while fm != 0 {
                let f = fm.trailing_zeros() as usize;
                fm &= fm - 1;
                if frame_lvls[f] != 0 {
                    active_f[n_act] = f;
                    n_act += 1;
                }
            }
            if n_act == 0 {
                return Vec::new();
            }

            // Partition active frames into unique scan representatives vs exact zero-write copies.
            // Copy invariant: if no writes hit `band` in `(prev_f+1)..=f` and all 7 `band_hist`
            // totals match, every pixel in `band` has the exact same clamped run count `min(c, 7)`.
            let mut scan_f = [0_usize; N];
            let mut n_scan = 0_usize;
            let mut copy_from = [0_usize; N]; // index into `0..n_scan`
            let mut min_lvl = 7_usize;
            let mut min_wf = u32::MAX;
            let h_off = band * ring;
            for ai in 0..n_act {
                let f = active_f[ai];
                let lvls = frame_lvls[f];
                min_lvl = min_lvl.min(lvls.trailing_zeros() as usize);
                let mut reused = None;
                if n_scan > 0 {
                    let prev_idx = n_scan - 1;
                    let pf = scan_f[prev_idx];
                    let no_write = !band_wrote[band][pf + 1..=f].iter().any(|&w| w);
                    if no_write
                        && band_hist_f[f].len() >= h_off + 7
                        && band_hist_f[pf].len() >= h_off + 7
                        && band_hist_f[f][h_off..h_off + 7] == band_hist_f[pf][h_off..h_off + 7]
                    {
                        reused = Some(prev_idx);
                    }
                }
                if let Some(si) = reused {
                    copy_from[ai] = si;
                } else {
                    let si = n_scan;
                    scan_f[si] = f;
                    copy_from[ai] = si;
                    n_scan += 1;
                    min_wf = min_wf.min(frame_windows[f].1);
                }
            }
            if min_lvl >= 7 || self.band_newest[band][min_lvl] < min_wf {
                return Vec::new();
            }

            // Per-scan-frame exact histogram `counts[si * 7 * tw + (c - 1) * tw + tile]` in L1D,
            // plus a batch-constant histogram folded into all `n_scan` frames once at band end.
            let mut exact = vec![0_u16; n_scan * 7 * tw];
            let mut const_exact = vec![0_u16; 7 * tw];
            let mut any_const = false;
            let b_px0 = band * band_pixels;
            let b_len = band_pixels.min(self.pixels - b_px0);
            let rows = b_len / width;
            let heads = &self.heads[b_px0..b_px0 + b_len];
            let spill = &self.spill[b_px0..b_px0 + b_len];
            let sp_act = &self.spill_active[band];
            let uni = &self.uniform[band];
            let num_blocks = uni.len();
            let place_bn = &self.block_newest[band][min_lvl * num_blocks..][..num_blocks];
            let min_packed = min_wf << Run::FLAG_BITS;
            let any_non_latest = scan_f[..n_scan].iter().any(|&f| f + 1 != k);
            let mut win_tf = [0_u32; N];
            let mut win_wf = [0_u32; N];
            let mut win_latest = [false; N];
            for si in 0..n_scan {
                let f = scan_f[si];
                win_tf[si] = frame_windows[f].0;
                win_wf[si] = frame_windows[f].1;
                win_latest[si] = f + 1 == k;
            }
            let first_tf = win_tf[0];
            let last_wf = win_wf[n_scan - 1];
            let min_lvl_u32 = u32::try_from(min_lvl).expect("min_lvl <= 6");
            let frame_stride = 7 * tw;

            for row in 0..rows {
                let row_blk = row * blocks_per_row;
                for bx in 0..blocks_per_row {
                    let block_idx = row_blk + bx;
                    if place_bn[block_idx] < min_wf {
                        continue;
                    }
                    let first = block_idx * RING_BLOCK;
                    let base_tile = bx * 4;
                    let has_sp = any_non_latest && sp_act[block_idx] != 0;
                    if uni[block_idx] {
                        let slot = heads[first];
                        if slot.head.0 >= min_packed && ((slot.last.0 & 1) != 0 || has_sp) {
                            let hf = slot.head.frame();
                            let raw = slot.last.0;
                            let is_live = (raw & 1) != 0;
                            let raw_starts = raw & STARTS;
                            if is_live && hf <= first_tf && hf >= last_wf {
                                let oldest_off = raw_starts.ilog2();
                                if hf - oldest_off >= last_wf {
                                    let c = raw_starts.count_ones();
                                    if c > min_lvl_u32 {
                                        let bucket = (c.min(7) - 1) as usize;
                                        let row_off = bucket * tw + base_tile;
                                        const_exact[row_off] += 16;
                                        const_exact[row_off + 1] += 16;
                                        const_exact[row_off + 2] += 16;
                                        const_exact[row_off + 3] += 16;
                                        any_const = true;
                                    }
                                    continue;
                                }
                            }
                            let sp = if has_sp { spill[first] } else { 0 };
                            let full: u64 = if is_live {
                                (u64::from(sp & SPILL_STARTS) << SPILL_BASE) | u64::from(raw_starts)
                            } else {
                                u64::from(sp & SPILL_STARTS)
                            };
                            if full.count_ones() <= min_lvl_u32 {
                                continue;
                            }
                            let mut prev_w = u32::MAX;
                            let mut prev_c = 0_u32;
                            for si in 0..n_scan {
                                let twf = win_wf[si];
                                if hf < twf {
                                    break;
                                }
                                let tf = win_tf[si];
                                let w = if is_live {
                                    if win_latest[si] || (hf <= tf && hf - twf <= 25) {
                                        let d = (hf - twf).min(25);
                                        raw_starts & ((1_u32 << (d + 1)) - 1)
                                    } else {
                                        let a_lo = hf.saturating_sub(tf);
                                        if a_lo >= SPILL_LIMIT {
                                            0
                                        } else {
                                            let max_off = (hf - a_lo) - twf;
                                            let m = (1_u32 << (max_off.min(25) + 1)) - 1;
                                            ((full >> a_lo) as u32) & m
                                        }
                                    }
                                } else {
                                    let a_lo = hf.saturating_sub(tf);
                                    if a_lo >= 15 {
                                        0
                                    } else {
                                        let max_off = (hf - a_lo) - twf;
                                        let m = (1_u32 << (max_off.min(14) + 1)) - 1;
                                        ((full as u32) >> a_lo) & m
                                    }
                                };
                                let c = if w == prev_w {
                                    prev_c
                                } else {
                                    prev_w = w;
                                    prev_c = w.count_ones();
                                    prev_c
                                };
                                if c > min_lvl_u32 {
                                    let bucket = (c.min(7) - 1) as usize;
                                    let row_off = si * frame_stride + bucket * tw + base_tile;
                                    exact[row_off] += 16;
                                    exact[row_off + 1] += 16;
                                    exact[row_off + 2] += 16;
                                    exact[row_off + 3] += 16;
                                }
                            }
                        }
                    } else {
                        let h_blk: &[HeadSlot; 64] =
                            heads[first..first + 64].try_into().expect("64-pixel block");
                        let mut live_flags = [0_u8; 64];
                        let mut any_live = 0_u8;
                        for idx in 0..64 {
                            let c = u8::from(
                                h_blk[idx].head.0 >= min_packed
                                    && ((h_blk[idx].last.0 & 1) != 0 || has_sp),
                            );
                            live_flags[idx] = c;
                            any_live |= c;
                        }
                        if any_live == 0 {
                            continue;
                        }
                        let mut live_mask = super::detection::pack_flags_64(&live_flags, 64);
                        while live_mask != 0 {
                            let idx = live_mask.trailing_zeros() as usize;
                            live_mask &= live_mask - 1;
                            let slot = h_blk[idx];
                            let hf = slot.head.frame();
                            let raw = slot.last.0;
                            let is_live = (raw & 1) != 0;
                            let raw_starts = raw & STARTS;
                            let tile = base_tile + (idx >> 4);
                            if is_live && hf <= first_tf && hf >= last_wf {
                                let oldest_off = raw_starts.ilog2();
                                if hf - oldest_off >= last_wf {
                                    let c = raw_starts.count_ones();
                                    if c > min_lvl_u32 {
                                        let bucket = (c.min(7) - 1) as usize;
                                        const_exact[bucket * tw + tile] += 1;
                                        any_const = true;
                                    }
                                    continue;
                                }
                            }
                            let sp = if has_sp { spill[first + idx] } else { 0 };
                            let full: u64 = if is_live {
                                (u64::from(sp & SPILL_STARTS) << SPILL_BASE) | u64::from(raw_starts)
                            } else {
                                u64::from(sp & SPILL_STARTS)
                            };
                            if full.count_ones() <= min_lvl_u32 {
                                continue;
                            }
                            let mut prev_w = u32::MAX;
                            let mut prev_c = 0_u32;
                            for si in 0..n_scan {
                                let twf = win_wf[si];
                                if hf < twf {
                                    break;
                                }
                                let tf = win_tf[si];
                                let w = if is_live {
                                    if win_latest[si] || (hf <= tf && hf - twf <= 25) {
                                        let d = (hf - twf).min(25);
                                        raw_starts & ((1_u32 << (d + 1)) - 1)
                                    } else {
                                        let a_lo = hf.saturating_sub(tf);
                                        if a_lo >= SPILL_LIMIT {
                                            0
                                        } else {
                                            let max_off = (hf - a_lo) - twf;
                                            let m = (1_u32 << (max_off.min(25) + 1)) - 1;
                                            ((full >> a_lo) as u32) & m
                                        }
                                    }
                                } else {
                                    let a_lo = hf.saturating_sub(tf);
                                    if a_lo >= 15 {
                                        0
                                    } else {
                                        let max_off = (hf - a_lo) - twf;
                                        let m = (1_u32 << (max_off.min(14) + 1)) - 1;
                                        ((full as u32) >> a_lo) & m
                                    }
                                };
                                let c = if w == prev_w {
                                    prev_c
                                } else {
                                    prev_w = w;
                                    prev_c = w.count_ones();
                                    prev_c
                                };
                                if c > min_lvl_u32 {
                                    let bucket = (c.min(7) - 1) as usize;
                                    exact[si * frame_stride + bucket * tw + tile] += 1;
                                }
                            }
                        }
                    }
                }
            }

            if any_const {
                for si in 0..n_scan {
                    let base = si * frame_stride;
                    for (d, &s) in exact[base..base + frame_stride]
                        .iter_mut()
                        .zip(&const_exact)
                    {
                        *d += s;
                    }
                }
            }

            // Suffix-sum `bucket = 5..=min_lvl` in place so `exact[si][lvl]` holds exact `>= lvl + 1` counts.
            for si in 0..n_scan {
                let base = si * frame_stride;
                for lvl in (min_lvl..6).rev() {
                    let (lo_part, hi_part) =
                        exact[base..base + frame_stride].split_at_mut((lvl + 1) * tw);
                    let dst = &mut lo_part[lvl * tw..];
                    let src = &hi_part[..tw];
                    for (d, &s) in dst.iter_mut().zip(src) {
                        *d += s;
                    }
                }
            }

            // Emit only requested `(f, lvl)` band rows with non-zero counts.
            let mut emitted: Vec<(u8, u8, Vec<u16>)> = Vec::new();
            for ai in 0..n_act {
                let f = active_f[ai];
                let si = copy_from[ai];
                let mut lvls = frame_lvls[f];
                let base = si * frame_stride;
                while lvls != 0 {
                    let lvl = lvls.trailing_zeros() as usize;
                    lvls &= lvls - 1;
                    let slice = &exact[base + lvl * tw..base + (lvl + 1) * tw];
                    if slice.iter().any(|&v| v != 0) {
                        emitted.push((
                            u8::try_from(f).expect("f < 12"),
                            u8::try_from(lvl).expect("lvl < 7"),
                            slice.to_vec(),
                        ));
                    }
                }
            }
            emitted
        };

        let per_band: Vec<BandRowsOut> = if active_bands.len() >= 2 && !bands.is_single_threaded() {
            let computed = bands.run(active_bands.clone(), scan_band);
            active_bands.into_iter().zip(computed).collect()
        } else {
            active_bands
                .into_iter()
                .map(|b| (b, scan_band(b)))
                .collect()
        };

        // Scatter band rows into per-`(f, lvl)` tables and build `CoarseTiles`.
        let mut grid: Vec<BandTileGrid> = (0..k)
            .map(|f| {
                let lvls = frame_lvls[f];
                core::array::from_fn(|lvl| ((lvls >> lvl) & 1 != 0).then(|| vec![None; num_bands]))
            })
            .collect();
        for (band, rows_out) in per_band {
            for (f_u8, lvl_u8, row) in rows_out {
                if let Some(bands_vec) = &mut grid[usize::from(f_u8)][usize::from(lvl_u8)] {
                    bands_vec[band] = Some(row);
                }
            }
        }
        for (f, lvls_grid) in grid.iter().enumerate() {
            for (lvl, opt_bands) in lvls_grid.iter().enumerate() {
                if let Some(bands_vec) = opt_bands {
                    let refs: Vec<Option<&[u16]>> =
                        bands_vec.iter().map(|o| o.as_deref()).collect();
                    results[f][lvl] = Some(super::window::CoarseTiles::from_band_counts_u16(
                        width, height, &refs,
                    ));
                }
            }
        }
        results
    }

    /// Computes an exact [`BatchOverSnap`] in parallel across all active bands of this
    /// packed (`direct == 1`) counter (supporting optional twin parent and NHK tier
    /// strengths) lazily in Phase 2 ONLY when `hist_total_at(place)` actually exceeds
    /// the rule's area limit on the final frame of a batch.
    pub(crate) fn over_snapshot_parallel(
        &mut self,
        parent: Option<(&mut Self, &[Vec<u64>])>,
        place: usize,
        tier: Option<(usize, &[super::tier::StrengthSlot], FrameNumber, bool)>,
        window_from: FrameNumber,
        bands: &Bands,
    ) -> Option<BatchOverSnap> {
        let width = self.width as usize;
        let edge_frames = self.leading_edge_frames();
        let band_pixels = width * crate::bands::BAND_ROWS;
        let active_mask: Vec<bool> = (0..self.band_newest.len())
            .map(|b| {
                self.band_newest[b][place] >= window_from
                    || parent
                        .as_ref()
                        .is_some_and(|(p, _)| p.band_newest[b][place] >= window_from)
            })
            .collect();
        if !active_mask.iter().any(|&v| v) {
            return None;
        }
        let rings = self.band_rings_raw(bands);
        let parts: Vec<Option<BatchOverSnap>> = if let Some((p_ctr, detached)) = parent {
            let p_rings = p_ctr.band_rings_raw(bands);
            let jobs: Vec<_> = rings
                .into_iter()
                .zip(p_rings)
                .enumerate()
                .filter(|(band, _)| active_mask[*band])
                .collect();
            bands.run(jobs, |(band, (ring, p_ring))| {
                let first_row = band * crate::bands::BAND_ROWS;
                let t_px0 = band * band_pixels;
                let t_len = ring.pixel_len();
                let tier_arg = tier.map(|(fp, slots, now, need_since)| {
                    (
                        fp,
                        super::tier::TierStrongRef::Dense(&slots[t_px0..t_px0 + t_len]),
                        now,
                        need_since,
                    )
                });
                ring.over_snapshot_tile(
                    Some((&p_ring, detached[band].as_slice(), 0)),
                    place,
                    edge_frames,
                    tier_arg,
                    None,
                    window_from,
                    width,
                    first_row,
                    None,
                    None,
                )
            })
        } else {
            let jobs: Vec<_> = rings
                .into_iter()
                .enumerate()
                .filter(|(band, _)| active_mask[*band])
                .collect();
            bands.run(jobs, |(band, ring)| {
                let first_row = band * crate::bands::BAND_ROWS;
                let t_px0 = band * band_pixels;
                let t_len = ring.pixel_len();
                let tier_arg = tier.map(|(fp, slots, now, need_since)| {
                    (
                        fp,
                        super::tier::TierStrongRef::Dense(&slots[t_px0..t_px0 + t_len]),
                        now,
                        need_since,
                    )
                });
                ring.over_snapshot_tile(
                    None,
                    place,
                    edge_frames,
                    tier_arg,
                    None,
                    window_from,
                    width,
                    first_row,
                    None,
                    None,
                )
            })
        };
        let mut total: Option<BatchOverSnap> = None;
        for snap in parts.into_iter().flatten() {
            match &mut total {
                Some(existing) => existing.merge_from(snap, 1),
                slot @ None => *slot = Some(snap),
            }
        }
        total
    }

    /// Early-exiting check for whether ANY pixel in the frame has `>= place + 1` runs at
    /// `target_frame` in `[target_wf, target_frame]` when paused runs are excluded
    /// (`active_runs >= place + 2 || (active_runs == place + 1 && !paused)`).
    /// Returns immediately on the first matching pixel (< 1 µs on flash storms).
    pub(crate) fn any_without_pause_at_frame(
        &self,
        place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> bool {
        debug_assert!(self.is_spill_ready());
        if !self.bs.is_empty() {
            for (band_idx, bn_band) in self.band_newest.iter().enumerate() {
                if bn_band[place] < target_wf {
                    continue;
                }
                if self.bs[band_idx].any_without_pause_band(place, target_frame, target_wf) {
                    return true;
                }
            }
            return false;
        }
        let width = usize::try_from(self.width).expect("width fits usize");
        let height = self.pixels / width;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let place_u32 = u32::try_from(place).expect("place fits u32");
        let min_bits: u32 = if place < 31 {
            (1_u32 << (place + 1)) - 1
        } else {
            0
        };
        let min_packed = target_wf << Run::FLAG_BITS;
        for (band_idx, bn_band) in self.band_newest.iter().enumerate() {
            if bn_band[place] < target_wf {
                continue;
            }
            let first_row = band_idx * crate::bands::BAND_ROWS;
            let rows = crate::bands::BAND_ROWS.min(height - first_row);
            let b_px0 = band_idx * band_pixels;
            let b_px1 = (b_px0 + rows * width).min(self.pixels);
            let heads = &self.heads[b_px0..b_px1];
            let spill = &self.spill[b_px0..b_px1];
            let sp_act = &self.spill_active[band_idx];
            let uni = &self.uniform[band_idx];
            let num_blocks = uni.len();
            let place_bn = &self.block_newest[band_idx][place * num_blocks..][..num_blocks];
            for block_idx in 0..num_blocks {
                if place_bn[block_idx] < target_wf {
                    continue;
                }
                let has_sp = sp_act[block_idx] != 0;
                let first = block_idx * RING_BLOCK;
                let end = (first + RING_BLOCK).min(heads.len());
                if uni[block_idx] {
                    let slot = heads[first];
                    let sp = if has_sp { spill[first] } else { 0 };
                    let (in_win, paused) =
                        starts_in_win_at_frame(slot, sp, target_frame, target_wf);
                    if in_win >= min_bits {
                        let runs = in_win.count_ones();
                        if runs > place_u32 && (!paused || runs != place_u32 + 1) {
                            return true;
                        }
                    }
                } else {
                    for idx in first..end {
                        let slot = heads[idx];
                        if slot.head.0 < min_packed || ((slot.last.0 & 1) == 0 && !has_sp) {
                            continue;
                        }
                        let hf = slot.head.frame();
                        let (in_win, paused) = if !has_sp && hf <= target_frame {
                            let hist = slot.last.0;
                            let d = (hf - target_wf).min(31);
                            let iw = (hist & STARTS) & (u32::MAX >> (31 - d));
                            if iw < min_bits {
                                continue;
                            }
                            (iw, starts_after_a_pause(hist, iw))
                        } else {
                            let sp = if has_sp { spill[idx] } else { 0 };
                            let (iw, p) = starts_in_win_at_frame(slot, sp, target_frame, target_wf);
                            if iw < min_bits {
                                continue;
                            }
                            (iw, p)
                        };
                        let runs = in_win.count_ones();
                        if runs > place_u32 && (!paused || runs != place_u32 + 1) {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    /// Computes a single-band [`BatchOverSnap`] (including optional twin parent, NHK/Ofcom
    /// relaxed tier with band-local `strengths`, and optional fused [`super::balance::Boxes`]
    /// box counts from the exact same `active_mask`) at historical frame `target_frame <= now`
    /// with window `[target_wf, target_frame]`.
    /// Returns the exact count of pixels at `place` in `band` (or `1` if band totals are unavailable).
    #[inline]
    pub(crate) fn band_hist_total_at(&self, band: usize, place: usize) -> u32 {
        self.band_hist_total
            .get(band * self.ring + place)
            .copied()
            .unwrap_or(1)
    }

    /// Returns a reference to the bit-sliced band storage when BS mode is active.
    #[inline]
    pub(crate) fn bs_band(&self, band_idx: usize) -> Option<&super::counting_bs::BitSlicedBand> {
        self.bs.get(band_idx)
    }

    /// `ring` is how many runs per pixel the counter keeps that the snapshot is
    /// for. A batch can read them from the counter it was split from, which
    /// keeps fewer in its own ring.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "fused band-local historical snapshot with optional pre-stepped O(K) cur_cnt slices"
    )]
    pub(crate) fn over_snapshot_at_frame_band_with_cnt(
        &self,
        parent: Option<(&Self, &[Vec<u64>])>,
        self_cnt: Option<&[[u64; 6]]>,
        parent_cnt: Option<&[[u64; 6]]>,
        band_idx: usize,
        ring: usize,
        place: usize,
        edge_frames: Option<u32>,
        tier: Option<(usize, super::tier::TierStrongRef<'_>, bool)>,
        boxes_arg: Option<(super::balance::Boxes, &[u64], &[u64])>,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> Option<BatchOverSnap> {
        debug_assert!(self.is_spill_ready());
        let self_ok = self.band_newest[band_idx][place] >= target_wf;
        let parent_ok = parent.is_some_and(|(p, _)| p.band_newest[band_idx][place] >= target_wf);
        if !self_ok && !parent_ok {
            return None;
        }
        if !self.bs.is_empty() {
            let width = usize::try_from(self.width).expect("width fits usize");
            let height = self.pixels / width;
            let first_row = band_idx * crate::bands::BAND_ROWS;
            let rows = crate::bands::BAND_ROWS.min(height - first_row);
            let p_arg = parent.map(|(p, det)| (&p.bs[band_idx], det[band_idx].as_slice()));
            return self.bs[band_idx].over_snapshot_at_frame_band_with_cnt(
                p_arg,
                self_cnt,
                parent_cnt,
                ring,
                width,
                first_row,
                rows,
                place,
                edge_frames,
                tier,
                boxes_arg,
                target_frame,
                target_wf,
            );
        }
        let tier = tier.map(|(fp, sr, ns)| {
            let super::tier::TierStrongRef::Dense(slots) = sr else {
                unreachable!("non-bitsliced Counter requires dense StrengthSlot tier");
            };
            (fp, slots, ns)
        });
        let width = usize::try_from(self.width).expect("width fits usize");
        let height = self.pixels / width;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let place_u32 = u32::try_from(place).expect("place fits u32");
        let min_bits: u32 = if place < 31 {
            (1_u32 << (place + 1)) - 1
        } else {
            0
        };
        let first_row = band_idx * crate::bands::BAND_ROWS;
        let rows = crate::bands::BAND_ROWS.min(height - first_row);
        let b_px0 = band_idx * band_pixels;
        let b_px1 = (b_px0 + rows * width).min(self.pixels);
        let self_heads = &self.heads[b_px0..b_px1];
        let self_spill = &self.spill[b_px0..b_px1];
        let self_sp_act = &self.spill_active[band_idx];
        let self_uni = &self.uniform[band_idx];
        let self_bn = &self.block_newest[band_idx];
        let num_blocks = self_uni.len();
        let place_bn = &self_bn[place * num_blocks..][..num_blocks];
        let parent_band = parent.map(|(p, det)| {
            let p_bn = &p.block_newest[band_idx];
            (
                &p.heads[b_px0..b_px1],
                &p.spill[b_px0..b_px1],
                p.spill_active[band_idx].as_slice(),
                p.uniform[band_idx].as_slice(),
                &p_bn[place * num_blocks..][..num_blocks],
                det[band_idx].as_slice(),
            )
        });
        let mut area = FlashArea::default();
        let mut tier_fast = FlashArea::default();
        let mut tier_strong = FlashArea::default();
        let mut tier_run_started = false;
        let mut tier_run_started_without = false;
        let mut tier_since: [Option<Since>; 4] = [None; 4];
        let mut since_saturated = !tier.is_some_and(|(_, _, need_since)| need_since);

        let (first_box_row, mut box_counts, box_side, box_cols, box_aligned) =
            if let Some((b_cfg, _, _)) = boxes_arg {
                let side = b_cfg.side();
                let cols = b_cfg.columns();
                let fbr = first_row / side;
                let b_rows = (first_row + rows).div_ceil(side) - fbr;
                (
                    fbr,
                    vec![[0_u32; 2]; cols * b_rows],
                    side,
                    cols,
                    width.is_multiple_of(64) && side.is_multiple_of(64),
                )
            } else {
                (0, Vec::new(), 1, 0, false)
            };
        let words_per_row = width.div_ceil(64);
        let width_mul64 = width.is_multiple_of(64);

        let mut update_since_hist =
            |base_f: FrameNumber, in_win: u32, active_runs: usize, paused: bool, without: bool| {
                if since_saturated {
                    return;
                }
                let ring_full = active_runs >= ring;
                let oldest_frame = if ring_full {
                    let mut w = in_win;
                    for _ in 0..(ring - 1) {
                        w &= w.wrapping_sub(1);
                    }
                    base_f - w.trailing_zeros()
                } else {
                    base_f - in_win.ilog2()
                };
                if ring_full {
                    merge_since(&mut tier_since[0], target_wf, true);
                    merge_since(&mut tier_since[2], oldest_frame, true);
                } else {
                    merge_since(&mut tier_since[0], oldest_frame, false);
                    merge_since(&mut tier_since[2], oldest_frame, false);
                }
                if without {
                    if paused && active_runs <= ring {
                        let without_msb = in_win ^ (1_u32 << in_win.ilog2());
                        let dated = base_f - without_msb.ilog2();
                        merge_since(&mut tier_since[1], dated, false);
                        merge_since(&mut tier_since[3], dated, false);
                    } else if ring_full {
                        merge_since(&mut tier_since[1], target_wf, true);
                        merge_since(&mut tier_since[3], oldest_frame, true);
                    } else {
                        merge_since(&mut tier_since[1], oldest_frame, false);
                        merge_since(&mut tier_since[3], oldest_frame, false);
                    }
                }
                if tier_since
                    .iter()
                    .all(|s| matches!(s, Some(v) if v.frame == target_wf && v.ring_was_full))
                {
                    since_saturated = true;
                }
            };

        for row in 0..rows {
            let row_y = first_row + row;
            let box_row_off = if boxes_arg.is_some() {
                (row_y / box_side - first_box_row) * box_cols
            } else {
                0
            };
            let mut col = 0;
            while col < width {
                let first = row * width + col;
                let span = (RING_BLOCK - first % RING_BLOCK).min(width - col);
                let block_idx = first / RING_BLOCK;
                let (heads, spill, sp_act, uni, bn_ok) =
                    if let Some((ph, ps, psa, pu, pbn, det)) = parent_band {
                        if (det[block_idx >> 6] >> (block_idx & 63)) & 1 != 0 {
                            (
                                self_heads,
                                self_spill,
                                self_sp_act.as_slice(),
                                self_uni.as_slice(),
                                place_bn[block_idx] >= target_wf,
                            )
                        } else {
                            (ph, ps, psa, pu, pbn[block_idx] >= target_wf)
                        }
                    } else {
                        (
                            self_heads,
                            self_spill,
                            self_sp_act.as_slice(),
                            self_uni.as_slice(),
                            place_bn[block_idx] >= target_wf,
                        )
                    };
                if bn_ok {
                    let has_sp = sp_act[block_idx] != 0;
                    if uni[block_idx] {
                        let idx = block_idx * RING_BLOCK;
                        let slot = heads[idx];
                        let sp = if has_sp { spill[idx] } else { 0 };
                        let (in_win, paused) =
                            starts_in_win_at_frame(slot, sp, target_frame, target_wf);
                        if in_win != 0 {
                            let mut w = in_win;
                            for _ in 0..place {
                                w &= w.wrapping_sub(1);
                            }
                            if w != 0 {
                                let active_runs = in_win.count_ones();
                                let without = !paused || active_runs != place_u32 + 1;
                                area.include_row(row_y, col, col + span, span);
                                if let Some((_, rise_b, fall_b)) = boxes_arg {
                                    if box_aligned {
                                        let wi = row * words_per_row + (col >> 6);
                                        let of_box = &mut box_counts[box_row_off + col / box_side];
                                        of_box[0] += rise_b[wi].count_ones();
                                        of_box[1] += fall_b[wi].count_ones();
                                    } else if width_mul64 {
                                        let wi = row * words_per_row + (col >> 6);
                                        let mut rm = rise_b[wi];
                                        while rm != 0 {
                                            let b = rm.trailing_zeros() as usize;
                                            rm &= rm - 1;
                                            box_counts[box_row_off + (col + b) / box_side][0] += 1;
                                        }
                                        let mut fm = fall_b[wi];
                                        while fm != 0 {
                                            let b = fm.trailing_zeros() as usize;
                                            fm &= fm - 1;
                                            box_counts[box_row_off + (col + b) / box_side][1] += 1;
                                        }
                                    } else {
                                        for k in 0..span {
                                            let x = col + k;
                                            let wi = row * words_per_row + (x >> 6);
                                            let bit = 1_u64 << (x & 63);
                                            if (rise_b[wi] & bit) != 0 {
                                                box_counts[box_row_off + x / box_side][0] += 1;
                                            }
                                            if (fall_b[wi] & bit) != 0 {
                                                box_counts[box_row_off + x / box_side][1] += 1;
                                            }
                                        }
                                    }
                                }
                                if let Some(ef) = edge_frames {
                                    let newest_f = slot.head.frame().min(target_frame);
                                    let span_d = (newest_f - target_wf).min(31);
                                    let s64 = span as u64;
                                    if !paused && ofcom_pigeonhole_close(active_runs, span_d, ef) {
                                        for dst in &mut area.under {
                                            *dst += s64;
                                        }
                                    } else {
                                        let run =
                                            Run::packed(newest_f, Direction::Rising, !without);
                                        let close =
                                            unpack_close_from_bits(newest_f, 0, in_win, paused, ef);
                                        let kept = kept_under(run, Some(close), target_wf);
                                        for (dst, &k) in area.under.iter_mut().zip(&kept) {
                                            if k {
                                                *dst += s64;
                                            }
                                        }
                                    }
                                } else if without {
                                    area.under[1] += span as u64;
                                }
                                if let Some((fast_place, strengths, _)) = tier {
                                    let fast_u32 =
                                        u32::try_from(fast_place).expect("place fits u32");
                                    if active_runs > fast_u32 {
                                        tier_fast.include_row(row_y, col, col + span, span);
                                        if !paused || active_runs != fast_u32 + 1 {
                                            tier_fast.under[1] += span as u64;
                                        }
                                    }
                                    let base_f = slot.head.frame().min(target_frame);
                                    let begins =
                                        (in_win & 1) != 0 && slot.head.frame() >= target_frame;
                                    tier_run_started |= begins;
                                    tier_run_started_without |= begins && without;
                                    update_since_hist(
                                        base_f,
                                        in_win,
                                        active_runs as usize,
                                        paused,
                                        without,
                                    );
                                    let mut strong_mask = 0_u64;
                                    let mut strong_wo = 0_u64;
                                    for k in 0..span {
                                        let s_slot = strengths[first + k];
                                        if s_slot.strong_frame() >= target_wf {
                                            strong_mask |= 1_u64 << k;
                                            if without && !s_slot.after_pause() {
                                                strong_wo += 1;
                                            }
                                        }
                                    }
                                    if strong_mask != 0 {
                                        let sl = col + strong_mask.trailing_zeros() as usize;
                                        let sr = col + 64 - strong_mask.leading_zeros() as usize;
                                        tier_strong.include_row(
                                            row_y,
                                            sl,
                                            sr,
                                            strong_mask.count_ones() as usize,
                                        );
                                        tier_strong.under[1] += strong_wo;
                                    }
                                }
                            }
                        }
                    } else {
                        let mut active_mask = 0_u64;
                        let mut wo_count = 0_u64;
                        let mut fast_mask = 0_u64;
                        let mut fast_wo = 0_u64;
                        let mut strong_mask = 0_u64;
                        let mut strong_wo = 0_u64;
                        let min_packed = target_wf << Run::FLAG_BITS;
                        let mut cand_flags = [0_u8; 64];
                        let mut any_cand = 0_u8;
                        for k in 0..span {
                            let slot = heads[first + k];
                            let ok = u8::from(
                                slot.head.0 >= min_packed && ((slot.last.0 & 1) != 0 || has_sp),
                            );
                            cand_flags[k] = ok;
                            any_cand |= ok;
                        }
                        if any_cand == 0 {
                            col += span;
                            continue;
                        }
                        let mut cand_mask = super::detection::pack_flags_64(&cand_flags, span);
                        while cand_mask != 0 {
                            let k = cand_mask.trailing_zeros() as usize;
                            cand_mask &= cand_mask - 1;
                            let idx = first + k;
                            let slot = heads[idx];
                            let hf = slot.head.frame();
                            let (in_win, paused) = if !has_sp && hf <= target_frame {
                                let hist = slot.last.0;
                                let d = (hf - target_wf).min(31);
                                let iw = (hist & STARTS) & (u32::MAX >> (31 - d));
                                if iw < min_bits {
                                    continue;
                                }
                                (iw, starts_after_a_pause(hist, iw))
                            } else {
                                let sp = if has_sp { spill[idx] } else { 0 };
                                let (iw, p) =
                                    starts_in_win_at_frame(slot, sp, target_frame, target_wf);
                                if iw < min_bits {
                                    continue;
                                }
                                (iw, p)
                            };
                            let active_runs = in_win.count_ones();
                            if active_runs <= place_u32 {
                                continue;
                            }
                            let bit = 1_u64 << k;
                            active_mask |= bit;
                            let without = !paused || active_runs != place_u32 + 1;
                            if let Some(ef) = edge_frames {
                                let newest_f = hf.min(target_frame);
                                let span_d = (newest_f - target_wf).min(31);
                                if !paused && ofcom_pigeonhole_close(active_runs, span_d, ef) {
                                    for dst in &mut area.under {
                                        *dst += 1;
                                    }
                                } else {
                                    let run = Run::packed(newest_f, Direction::Rising, !without);
                                    let close =
                                        unpack_close_from_bits(newest_f, 0, in_win, paused, ef);
                                    let kept = kept_under(run, Some(close), target_wf);
                                    for (dst, &flag) in area.under.iter_mut().zip(&kept) {
                                        if flag {
                                            *dst += 1;
                                        }
                                    }
                                }
                            } else if without {
                                wo_count += 1;
                            }
                            if let Some((fast_place, strengths, _)) = tier {
                                let fast_u32 = u32::try_from(fast_place).expect("place fits u32");
                                if active_runs > fast_u32 {
                                    fast_mask |= bit;
                                    if !paused || active_runs != fast_u32 + 1 {
                                        fast_wo += 1;
                                    }
                                }
                                let base_f = hf.min(target_frame);
                                let begins = (in_win & 1) != 0 && hf >= target_frame;
                                tier_run_started |= begins;
                                tier_run_started_without |= begins && without;
                                update_since_hist(
                                    base_f,
                                    in_win,
                                    active_runs as usize,
                                    paused,
                                    without,
                                );
                                let s_slot = strengths[idx];
                                if s_slot.strong_frame() >= target_wf {
                                    strong_mask |= bit;
                                    if without && !s_slot.after_pause() {
                                        strong_wo += 1;
                                    }
                                }
                            }
                        }
                        if active_mask != 0 {
                            let left = col + active_mask.trailing_zeros() as usize;
                            let right = col + 64 - active_mask.leading_zeros() as usize;
                            area.include_row(row_y, left, right, active_mask.count_ones() as usize);
                            if let Some((_, rise_b, fall_b)) = boxes_arg {
                                if box_aligned {
                                    let wi = row * words_per_row + (col >> 6);
                                    let r_act = rise_b[wi] & active_mask;
                                    let f_act = fall_b[wi] & active_mask;
                                    if (r_act | f_act) != 0 {
                                        let of_box = &mut box_counts[box_row_off + col / box_side];
                                        of_box[0] += r_act.count_ones();
                                        of_box[1] += f_act.count_ones();
                                    }
                                } else if width_mul64 {
                                    let wi = row * words_per_row + (col >> 6);
                                    let mut rm = rise_b[wi] & active_mask;
                                    while rm != 0 {
                                        let b = rm.trailing_zeros() as usize;
                                        rm &= rm - 1;
                                        box_counts[box_row_off + (col + b) / box_side][0] += 1;
                                    }
                                    let mut fm = fall_b[wi] & active_mask;
                                    while fm != 0 {
                                        let b = fm.trailing_zeros() as usize;
                                        fm &= fm - 1;
                                        box_counts[box_row_off + (col + b) / box_side][1] += 1;
                                    }
                                } else {
                                    let mut am = active_mask;
                                    while am != 0 {
                                        let k = am.trailing_zeros() as usize;
                                        am &= am - 1;
                                        let x = col + k;
                                        let wi = row * words_per_row + (x >> 6);
                                        let bit = 1_u64 << (x & 63);
                                        if (rise_b[wi] & bit) != 0 {
                                            box_counts[box_row_off + x / box_side][0] += 1;
                                        }
                                        if (fall_b[wi] & bit) != 0 {
                                            box_counts[box_row_off + x / box_side][1] += 1;
                                        }
                                    }
                                }
                            }
                            if edge_frames.is_none() {
                                area.under[1] += wo_count;
                            }
                            if fast_mask != 0 {
                                let fl = col + fast_mask.trailing_zeros() as usize;
                                let fr = col + 64 - fast_mask.leading_zeros() as usize;
                                tier_fast.include_row(
                                    row_y,
                                    fl,
                                    fr,
                                    fast_mask.count_ones() as usize,
                                );
                                tier_fast.under[1] += fast_wo;
                            }
                            if strong_mask != 0 {
                                let sl = col + strong_mask.trailing_zeros() as usize;
                                let sr = col + 64 - strong_mask.leading_zeros() as usize;
                                tier_strong.include_row(
                                    row_y,
                                    sl,
                                    sr,
                                    strong_mask.count_ones() as usize,
                                );
                                tier_strong.under[1] += strong_wo;
                            }
                        }
                    }
                }
                col += span;
            }
        }
        if area.pixels == 0 {
            return None;
        }
        if edge_frames.is_none() {
            area.under[0] = area.pixels;
            area.under[2] = area.pixels;
            area.under[3] = area.under[1];
        }
        let tier_snap = tier.map(|_| {
            tier_fast.under = [
                tier_fast.pixels,
                tier_fast.under[1],
                tier_fast.pixels,
                tier_fast.under[1],
            ];
            tier_strong.under = [
                tier_strong.pixels,
                tier_strong.under[1],
                tier_strong.pixels,
                tier_strong.under[1],
            ];
            BatchTierSnap {
                fast_area: tier_fast,
                flashing: super::tier::Flashing {
                    strong: tier_strong,
                    run_started: tier_run_started,
                    run_started_without_pauses: tier_run_started_without,
                },
                since: tier_since,
            }
        });
        Some(BatchOverSnap {
            area,
            first_box_row,
            box_counts,
            tier: tier_snap,
        })
    }

    /// Computes exact [`FlashArea`] (including all 4 `under` readings) at historical frame
    /// `target_frame <= now` with window `[target_wf, target_frame]` directly from the
    /// 41-frame `(heads, spill)` arrays in parallel across `bands`.
    #[expect(
        clippy::too_many_lines,
        reason = "parallel per-band historical flash area query using 41-frame spill history"
    )]
    pub(crate) fn flash_area_at_frame_parallel(
        &self,
        parent: Option<(&Self, &[Vec<u64>])>,
        place: usize,
        edge_frames: Option<u32>,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        bands: &Bands,
    ) -> FlashArea {
        debug_assert!(self.is_spill_ready());
        let width = usize::try_from(self.width).expect("width fits usize");
        let height = self.pixels / width;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let num_bands = self.band_newest.len();
        let place_u32 = u32::try_from(place).expect("place fits u32");
        let mut active_bands = Vec::new();
        for b in 0..num_bands {
            let self_ok = self.band_newest[b][place] >= target_wf;
            let parent_ok = parent.is_some_and(|(p, _)| p.band_newest[b][place] >= target_wf);
            if self_ok || parent_ok {
                active_bands.push(b);
            }
        }
        if active_bands.is_empty() {
            return FlashArea::default();
        }
        if !self.bs.is_empty() {
            let areas: Vec<FlashArea> = bands.run(active_bands, |band_idx| {
                let first_row = band_idx * crate::bands::BAND_ROWS;
                let rows = crate::bands::BAND_ROWS.min(height - first_row);
                let p_arg = parent.map(|(p, det)| (&p.bs[band_idx], det[band_idx].as_slice()));
                self.bs[band_idx]
                    .over_snapshot_at_frame_band(
                        p_arg,
                        self.ring,
                        width,
                        first_row,
                        rows,
                        place,
                        edge_frames,
                        None,
                        None,
                        target_frame,
                        target_wf,
                    )
                    .map_or_else(FlashArea::default, |snap| snap.area)
            });
            return areas
                .into_iter()
                .fold(FlashArea::default(), FlashArea::join);
        }
        let areas: Vec<FlashArea> = bands.run(active_bands, |band_idx| {
            let first_row = band_idx * crate::bands::BAND_ROWS;
            let rows = crate::bands::BAND_ROWS.min(height - first_row);
            let b_px0 = band_idx * band_pixels;
            let b_px1 = (b_px0 + rows * width).min(self.pixels);
            let self_heads = &self.heads[b_px0..b_px1];
            let self_spill = &self.spill[b_px0..b_px1];
            let self_sp_act = &self.spill_active[band_idx];
            let self_uni = &self.uniform[band_idx];
            let self_bn = &self.block_newest[band_idx];
            let num_blocks = self_uni.len();
            let place_bn = &self_bn[place * num_blocks..][..num_blocks];
            let parent_band = parent.map(|(p, det)| {
                let p_bn = &p.block_newest[band_idx];
                (
                    &p.heads[b_px0..b_px1],
                    &p.spill[b_px0..b_px1],
                    p.spill_active[band_idx].as_slice(),
                    p.uniform[band_idx].as_slice(),
                    &p_bn[place * num_blocks..][..num_blocks],
                    det[band_idx].as_slice(),
                )
            });
            let mut area = FlashArea::default();
            for row in 0..rows {
                let row_y = first_row + row;
                let mut col = 0;
                while col < width {
                    let first = row * width + col;
                    let span = (RING_BLOCK - first % RING_BLOCK).min(width - col);
                    let block_idx = first / RING_BLOCK;
                    let (heads, spill, sp_act, uni, bn_ok) =
                        if let Some((ph, ps, psa, pu, pbn, det)) = parent_band {
                            if (det[block_idx >> 6] >> (block_idx & 63)) & 1 != 0 {
                                (
                                    self_heads,
                                    self_spill,
                                    self_sp_act.as_slice(),
                                    self_uni.as_slice(),
                                    place_bn[block_idx] >= target_wf,
                                )
                            } else {
                                (ph, ps, psa, pu, pbn[block_idx] >= target_wf)
                            }
                        } else {
                            (
                                self_heads,
                                self_spill,
                                self_sp_act.as_slice(),
                                self_uni.as_slice(),
                                place_bn[block_idx] >= target_wf,
                            )
                        };
                    if bn_ok {
                        let has_sp = sp_act[block_idx] != 0;
                        if uni[block_idx] {
                            let idx = block_idx * RING_BLOCK;
                            let slot = heads[idx];
                            let sp = if has_sp { spill[idx] } else { 0 };
                            let (in_win, paused) =
                                starts_in_win_at_frame(slot, sp, target_frame, target_wf);
                            if in_win != 0 {
                                let mut w = in_win;
                                for _ in 0..place {
                                    w &= w.wrapping_sub(1);
                                }
                                if w != 0 {
                                    area.include_row(row_y, col, col + span, span);
                                    let active_runs = in_win.count_ones();
                                    let without = !paused || active_runs != place_u32 + 1;
                                    if let Some(ef) = edge_frames {
                                        let newest_f = slot.head.frame().min(target_frame);
                                        let run =
                                            Run::packed(newest_f, Direction::Rising, !without);
                                        let close =
                                            unpack_close_from_bits(newest_f, 0, in_win, paused, ef);
                                        let kept = kept_under(run, Some(close), target_wf);
                                        let s64 = span as u64;
                                        for (dst, &k) in area.under.iter_mut().zip(&kept) {
                                            if k {
                                                *dst += s64;
                                            }
                                        }
                                    } else if without {
                                        area.under[1] += span as u64;
                                    }
                                }
                            }
                        } else {
                            let min_packed = target_wf << Run::FLAG_BITS;
                            let mut active_mask = 0_u64;
                            let mut wo_count = 0_u64;
                            let mut cand = if span == RING_BLOCK {
                                let h_blk: &[HeadSlot; 64] =
                                    heads[first..first + 64].try_into().expect("64-pixel block");
                                let mut flags = [0_u8; 64];
                                let mut any = 0_u8;
                                for k in 0..64 {
                                    let c = u8::from(
                                        h_blk[k].head.0 >= min_packed
                                            && ((h_blk[k].last.0 & 1) != 0 || has_sp),
                                    );
                                    flags[k] = c;
                                    any |= c;
                                }
                                if any == 0 {
                                    0
                                } else {
                                    super::detection::pack_flags_64(&flags, 64)
                                }
                            } else {
                                (1_u64 << span) - 1
                            };
                            while cand != 0 {
                                let k = cand.trailing_zeros() as usize;
                                cand &= cand - 1;
                                let idx = first + k;
                                let slot = heads[idx];
                                let hf = slot.head.frame();
                                if hf < target_wf || ((slot.last.0 & 1) == 0 && !has_sp) {
                                    continue;
                                }
                                let (in_win, paused) = if (slot.last.0 & 1) != 0
                                    && hf <= target_frame
                                    && hf - target_wf <= 25
                                {
                                    let raw = slot.last.0;
                                    let raw_starts = raw & STARTS;
                                    let d = hf - target_wf;
                                    let w = raw_starts & ((1_u32 << (d + 1)) - 1);
                                    let p = (raw & PAUSE) != 0
                                        && raw_starts != 0
                                        && hf - raw_starts.ilog2() >= target_wf;
                                    (w, p)
                                } else {
                                    let sp = if has_sp { spill[idx] } else { 0 };
                                    starts_in_win_at_frame(slot, sp, target_frame, target_wf)
                                };
                                let active_runs = in_win.count_ones();
                                if active_runs <= place_u32 {
                                    continue;
                                }
                                active_mask |= 1_u64 << k;
                                let without = !paused || active_runs != place_u32 + 1;
                                if let Some(ef) = edge_frames {
                                    let newest_f = hf.min(target_frame);
                                    let run = Run::packed(newest_f, Direction::Rising, !without);
                                    let close =
                                        unpack_close_from_bits(newest_f, 0, in_win, paused, ef);
                                    let kept = kept_under(run, Some(close), target_wf);
                                    for (dst, &flag) in area.under.iter_mut().zip(&kept) {
                                        if flag {
                                            *dst += 1;
                                        }
                                    }
                                } else if without {
                                    wo_count += 1;
                                }
                            }
                            if active_mask != 0 {
                                let left = col + active_mask.trailing_zeros() as usize;
                                let right = col + 64 - active_mask.leading_zeros() as usize;
                                area.include_row(
                                    row_y,
                                    left,
                                    right,
                                    active_mask.count_ones() as usize,
                                );
                                if edge_frames.is_none() {
                                    area.under[1] += wo_count;
                                }
                            }
                        }
                    }
                    col += span;
                }
            }
            if edge_frames.is_none() {
                area.under[0] = area.pixels;
                area.under[2] = area.pixels;
                area.under[3] = area.under[1];
            }
            area
        });
        areas
            .into_iter()
            .fold(FlashArea::default(), FlashArea::join)
    }

    /// Computes exact bounding box of pixels with `> place` runs in `[target_wf, target_frame]`
    /// using early-exiting top-down, bottom-up, and outer-column scans (typically ~2 bands
    /// instead of all 68 bands on full-frame flashes).
    #[expect(
        clippy::too_many_lines,
        reason = "early-exiting top/bottom/outer-column historical bounds scan across BS and heads/spill"
    )]
    pub(crate) fn bounds_at_frame(
        &self,
        parent: Option<(&Self, &[Vec<u64>])>,
        place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> Option<Bounds> {
        debug_assert!(self.is_spill_ready());
        let width = usize::try_from(self.width).expect("width fits usize");
        let height = self.pixels / width;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let num_bands = self.band_newest.len();
        let band_active = |b: usize| {
            self.band_newest[b][place] >= target_wf
                || parent.is_some_and(|(p, _)| p.band_newest[b][place] >= target_wf)
        };
        if !self.bs.is_empty() {
            let blocks_per_row = width / RING_BLOCK;
            let thresh = place + 1;
            let mut band_dps: Vec<
                Option<(
                    super::counting_bs::BandDeltaPlan,
                    Option<super::counting_bs::BandDeltaPlan>,
                )>,
            > = vec![None; num_bands];
            let mut block_mask = |b: usize, row: usize, bx: usize| -> u64 {
                let blk = row * blocks_per_row + bx;
                let (self_dp, parent_dp) = band_dps[b].get_or_insert_with(|| {
                    (
                        self.bs[b].build_delta_plan(target_frame, target_wf),
                        parent.map(|(p, _)| p.bs[b].build_delta_plan(target_frame, target_wf)),
                    )
                });
                match parent {
                    Some((p, det)) if (det[b][blk >> 6] >> (blk & 63)) & 1 == 0 => p.bs[b]
                        .active_mask_with_plan(
                            blk,
                            parent_dp.as_ref().expect("parent delta plan"),
                            thresh,
                        ),
                    _ => self.bs[b].active_mask_with_plan(blk, self_dp, thresh),
                }
            };
            // Pass 1: Top-down to find `top` and initial `(left, right)`.
            let mut top = usize::MAX;
            let mut left = width;
            let mut right = 0_usize;
            'top: for b in 0..num_bands {
                if !band_active(b) {
                    continue;
                }
                let first_row = b * crate::bands::BAND_ROWS;
                let rows = crate::bands::BAND_ROWS.min(height - first_row);
                for row in 0..rows {
                    for bx in 0..blocks_per_row {
                        let m = block_mask(b, row, bx);
                        if m != 0 {
                            top = first_row + row;
                            left = bx * RING_BLOCK + m.trailing_zeros() as usize;
                            right = bx * RING_BLOCK + (RING_BLOCK - m.leading_zeros() as usize);
                            for bx2 in (bx + 1..blocks_per_row).rev() {
                                let m2 = block_mask(b, row, bx2);
                                if m2 != 0 {
                                    right = bx2 * RING_BLOCK
                                        + (RING_BLOCK - m2.leading_zeros() as usize);
                                    break;
                                }
                            }
                            break 'top;
                        }
                    }
                }
            }
            if top == usize::MAX {
                return None;
            }
            // Pass 2: Bottom-up to find `bottom` and widen `(left, right)`.
            let mut bottom = top + 1;
            let top_band = top / crate::bands::BAND_ROWS;
            'bot: for b in (top_band..num_bands).rev() {
                if !band_active(b) {
                    continue;
                }
                let first_row = b * crate::bands::BAND_ROWS;
                let rows = crate::bands::BAND_ROWS.min(height - first_row);
                for row in (0..rows).rev() {
                    let y = first_row + row;
                    if y <= top {
                        break 'bot;
                    }
                    for bx in 0..blocks_per_row {
                        let m = block_mask(b, row, bx);
                        if m != 0 {
                            bottom = y + 1;
                            left = left.min(bx * RING_BLOCK + m.trailing_zeros() as usize);
                            right = right
                                .max(bx * RING_BLOCK + (RING_BLOCK - m.leading_zeros() as usize));
                            for bx2 in (bx + 1..blocks_per_row).rev() {
                                let m2 = block_mask(b, row, bx2);
                                if m2 != 0 {
                                    right = right.max(
                                        bx2 * RING_BLOCK
                                            + (RING_BLOCK - m2.leading_zeros() as usize),
                                    );
                                    break;
                                }
                            }
                            break 'bot;
                        }
                    }
                }
            }
            // Pass 3: Outer columns ONLY on interior rows `(top + 1)..(bottom - 1)`.
            if (left > 0 || right < width) && bottom > top + 2 {
                let first_mid_y = top + 1;
                let last_mid_y = bottom - 2;
                let b0 = first_mid_y / crate::bands::BAND_ROWS;
                let b1 = last_mid_y / crate::bands::BAND_ROWS;
                'mid: for b in b0..=b1 {
                    if !band_active(b) {
                        continue;
                    }
                    let first_row = b * crate::bands::BAND_ROWS;
                    let rows = crate::bands::BAND_ROWS.min(height - first_row);
                    let r0 = first_mid_y.saturating_sub(first_row);
                    let r1 = (last_mid_y + 1 - first_row).min(rows);
                    for row in r0..r1 {
                        if left > 0 {
                            let bx_end = left.div_ceil(RING_BLOCK);
                            for bx in 0..bx_end {
                                let m = block_mask(b, row, bx);
                                if m != 0 {
                                    left = left.min(bx * RING_BLOCK + m.trailing_zeros() as usize);
                                    break;
                                }
                            }
                        }
                        if right < width {
                            let bx_start = right / RING_BLOCK;
                            for bx in (bx_start..blocks_per_row).rev() {
                                let m = block_mask(b, row, bx);
                                if m != 0 {
                                    right = right.max(
                                        bx * RING_BLOCK + (RING_BLOCK - m.leading_zeros() as usize),
                                    );
                                    break;
                                }
                            }
                        }
                        if left == 0 && right == width {
                            break 'mid;
                        }
                    }
                }
            }
            return Some(Bounds {
                left: u32::try_from(left).expect("left fits u32"),
                top: u32::try_from(top).expect("top fits u32"),
                right: u32::try_from(right).expect("right fits u32"),
                bottom: u32::try_from(bottom).expect("bottom fits u32"),
            });
        }
        let row_span =
            |band_idx: usize, row: usize, col_lo: usize, col_hi: usize| -> Option<(usize, usize)> {
                let first_row = band_idx * crate::bands::BAND_ROWS;
                let rows = crate::bands::BAND_ROWS.min(height - first_row);
                let b_px0 = band_idx * band_pixels;
                let b_px1 = (b_px0 + rows * width).min(self.pixels);
                let self_heads = &self.heads[b_px0..b_px1];
                let self_spill = &self.spill[b_px0..b_px1];
                let self_sp_act = self.spill_active[band_idx].as_slice();
                let self_uni = self.uniform[band_idx].as_slice();
                let num_blocks = self_uni.len();
                let place_bn = &self.block_newest[band_idx][place * num_blocks..][..num_blocks];
                let parent_band = parent.map(|(p, det)| {
                    let p_bn = &p.block_newest[band_idx];
                    (
                        &p.heads[b_px0..b_px1],
                        &p.spill[b_px0..b_px1],
                        p.spill_active[band_idx].as_slice(),
                        p.uniform[band_idx].as_slice(),
                        &p_bn[place * num_blocks..][..num_blocks],
                        det[band_idx].as_slice(),
                    )
                });
                let mut min_x = usize::MAX;
                let mut max_x = 0_usize;
                let mut col = col_lo;
                while col < col_hi {
                    let first = row * width + col;
                    let block_idx = first / RING_BLOCK;
                    let blk_end_col = (col + (RING_BLOCK - first % RING_BLOCK)).min(col_hi);
                    let span = blk_end_col - col;
                    let (heads, spill, sp_act, uni, bn_ok) =
                        if let Some((ph, ps, psa, pu, pbn, det)) = parent_band {
                            if (det[block_idx >> 6] >> (block_idx & 63)) & 1 != 0 {
                                (
                                    self_heads,
                                    self_spill,
                                    self_sp_act,
                                    self_uni,
                                    place_bn[block_idx] >= target_wf,
                                )
                            } else {
                                (ph, ps, psa, pu, pbn[block_idx] >= target_wf)
                            }
                        } else {
                            (
                                self_heads,
                                self_spill,
                                self_sp_act,
                                self_uni,
                                place_bn[block_idx] >= target_wf,
                            )
                        };
                    if bn_ok {
                        let has_sp = sp_act[block_idx] != 0;
                        if uni[block_idx] {
                            let idx = block_idx * RING_BLOCK;
                            let sp = if has_sp { spill[idx] } else { 0 };
                            let (in_win, _) =
                                starts_in_win_at_frame(heads[idx], sp, target_frame, target_wf);
                            if in_win != 0 {
                                let mut w = in_win;
                                for _ in 0..place {
                                    w &= w.wrapping_sub(1);
                                }
                                if w != 0 {
                                    min_x = min_x.min(col);
                                    max_x = max_x.max(blk_end_col);
                                }
                            }
                        } else {
                            for k in 0..span {
                                let idx = first + k;
                                let sp = if has_sp { spill[idx] } else { 0 };
                                let (in_win, _) =
                                    starts_in_win_at_frame(heads[idx], sp, target_frame, target_wf);
                                if in_win == 0 {
                                    continue;
                                }
                                let mut w = in_win;
                                for _ in 0..place {
                                    w &= w.wrapping_sub(1);
                                }
                                if w != 0 {
                                    min_x = min_x.min(col + k);
                                    max_x = max_x.max(col + k + 1);
                                }
                            }
                        }
                    }
                    col = blk_end_col;
                }
                (min_x < max_x).then_some((min_x, max_x))
            };

        // 1. Find top active row.
        let mut top = usize::MAX;
        let mut top_band = 0_usize;
        let mut left = usize::MAX;
        let mut right = 0_usize;
        'find_top: for b in 0..num_bands {
            if !band_active(b) {
                continue;
            }
            let first_row = b * crate::bands::BAND_ROWS;
            let rows = crate::bands::BAND_ROWS.min(height - first_row);
            for r in 0..rows {
                if let Some((rl, rr)) = row_span(b, r, 0, width) {
                    top = first_row + r;
                    top_band = b;
                    left = rl;
                    right = rr;
                    break 'find_top;
                }
            }
        }
        if top == usize::MAX {
            return None;
        }

        // 2. Find bottom active row.
        let mut bottom = top + 1;
        let mut bot_band = top_band;
        'find_bot: for b in (top_band..num_bands).rev() {
            if !band_active(b) {
                continue;
            }
            let first_row = b * crate::bands::BAND_ROWS;
            let rows = crate::bands::BAND_ROWS.min(height - first_row);
            for r in (0..rows).rev() {
                let y = first_row + r;
                if y <= top {
                    break 'find_bot;
                }
                if let Some((rl, rr)) = row_span(b, r, 0, width) {
                    bottom = y + 1;
                    bot_band = b;
                    left = left.min(rl);
                    right = right.max(rr);
                    break 'find_bot;
                }
            }
        }

        // 3. Refine left & right on intermediate rows ONLY outside `[left, right)`.
        if left > 0 || right < width {
            'refine: for b in top_band..=bot_band {
                if !band_active(b) {
                    continue;
                }
                let first_row = b * crate::bands::BAND_ROWS;
                let rows = crate::bands::BAND_ROWS.min(height - first_row);
                for r in 0..rows {
                    let y = first_row + r;
                    if y <= top || y + 1 >= bottom {
                        continue;
                    }
                    if left > 0
                        && let Some((rl, _)) = row_span(b, r, 0, left)
                    {
                        left = rl;
                    }
                    if right < width
                        && let Some((_, rr)) = row_span(b, r, right, width)
                    {
                        right = rr;
                    }
                    if left == 0 && right == width {
                        break 'refine;
                    }
                }
            }
        }
        Some(Bounds {
            left: u32::try_from(left).expect("bounds fit u32"),
            top: u32::try_from(top).expect("bounds fit u32"),
            right: u32::try_from(right).expect("bounds fit u32"),
            bottom: u32::try_from(bottom).expect("bounds fit u32"),
        })
    }

    /// Populates `integral` over `crop` with exact pixel membership (`>= runs` runs in
    /// `[target_wf, target_frame]`, optionally excluding paused-only pixels) using band-skipping,
    /// block-skipping, uniform-block fast paths, and `spill_active`.
    #[expect(
        clippy::too_many_arguments,
        reason = "crop bounds, historical query parameters, target integral buffer and bands pool"
    )]
    pub(crate) fn fill_crop_at_frame(
        &self,
        crop: Bounds,
        runs: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        readings: RunReadings,
        integral: &mut super::window::Integral,
        bands: &Bands,
    ) {
        self.fill_crop_at_frame_with_hist(
            crop,
            runs,
            target_frame,
            target_wf,
            readings,
            None,
            integral,
            bands,
        );
    }

    /// Like [`Self::fill_crop_at_frame`], additionally skipping bands whose per-frame
    /// `band_hist` count at `runs - 1` is `0` without building a [`super::counting_bs::BandDeltaPlan`].
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        clippy::many_single_char_names,
        clippy::if_not_else,
        reason = "crop bounds, historical query parameters, optional band histogram, target integral and bands pool"
    )]
    pub(crate) fn fill_crop_at_frame_with_hist(
        &self,
        crop: Bounds,
        runs: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        readings: RunReadings,
        band_hist: Option<&[u32]>,
        integral: &mut super::window::Integral,
        bands: &Bands,
    ) {
        debug_assert!(self.is_spill_ready());
        let place = runs - 1;
        let width = usize::try_from(self.width).expect("width fits usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let check_pause = readings.direction_never_expires;
        let crop_l = crop.left as usize;
        let crop_t = crop.top as usize;
        let crop_w = (crop.right - crop.left) as usize;
        let crop_h = (crop.bottom - crop.top) as usize;
        let ring = self.ring;
        let band_active = |band: usize| -> bool {
            if self.band_newest[band][place] < target_wf {
                return false;
            }
            if let Some(bh) = band_hist
                && let Some(&c) = bh.get(band * ring + place)
                && c == 0
            {
                return false;
            }
            true
        };
        let bs_b0 = crop_t / crate::bands::BAND_ROWS;
        let bs_dps: Vec<Option<super::counting_bs::BandDeltaPlan>> =
            if !self.bs.is_empty() && crop_h > 0 {
                let bs_b1 = (crop_t + crop_h - 1) / crate::bands::BAND_ROWS;
                (bs_b0..=bs_b1)
                    .map(|band| {
                        band_active(band)
                            .then(|| self.bs[band].build_delta_plan(target_frame, target_wf))
                    })
                    .collect()
            } else {
                Vec::new()
            };
        integral.fill_rows(crop_w, crop_h, bands, |local_y, sums, above| {
            let y = crop_t + local_y;
            let band = y / crate::bands::BAND_ROWS;
            if !band_active(band) {
                if above.is_empty() {
                    sums.fill(0);
                } else {
                    sums.copy_from_slice(above);
                }
                return;
            }
            let local_row = y - band * crate::bands::BAND_ROWS;
            if !self.bs.is_empty() {
                let dp = bs_dps[band - bs_b0]
                    .as_ref()
                    .expect("active band delta plan");
                self.bs[band].fill_crop_row(
                    local_row,
                    width,
                    crop_l,
                    crop_w,
                    runs,
                    check_pause,
                    target_frame,
                    target_wf,
                    dp,
                    sums,
                    above,
                );
                return;
            }
            let b_px0 = band * band_pixels;
            let heads = &self.heads[b_px0..];
            let spill = &self.spill[b_px0..];
            let sp_act = &self.spill_active[band];
            let uni = &self.uniform[band];
            let num_blocks = uni.len();
            let place_bn = &self.block_newest[band][place * num_blocks..][..num_blocks];
            let mut prefix = 0_u32;
            let mut local_x = 0_usize;
            while local_x < crop_w {
                let x = crop_l + local_x;
                let first = local_row * width + x;
                let block_idx = first / RING_BLOCK;
                let span = (RING_BLOCK - first % RING_BLOCK).min(crop_w - local_x);
                if place_bn[block_idx] < target_wf {
                    if above.is_empty() {
                        sums[local_x..local_x + span].fill(prefix);
                    } else {
                        for k in 0..span {
                            sums[local_x + k] = prefix + above[local_x + k];
                        }
                    }
                    local_x += span;
                    continue;
                }
                let has_sp = sp_act[block_idx] != 0;
                if uni[block_idx] {
                    let idx = block_idx * RING_BLOCK;
                    let sp = if has_sp { spill[idx] } else { 0 };
                    let active = if check_pause {
                        let (in_win, paused) =
                            starts_in_win_at_frame(heads[idx], sp, target_frame, target_wf);
                        if in_win != 0 {
                            let need = place + usize::from(paused);
                            let mut w = in_win;
                            for _ in 0..need {
                                w &= w.wrapping_sub(1);
                            }
                            w != 0
                        } else {
                            false
                        }
                    } else {
                        let mut w =
                            starts_in_win_bits_only(heads[idx], sp, target_frame, target_wf);
                        for _ in 0..place {
                            w &= w.wrapping_sub(1);
                        }
                        w != 0
                    };
                    if active {
                        if above.is_empty() {
                            for k in 0..span {
                                prefix += 1;
                                sums[local_x + k] = prefix;
                            }
                        } else {
                            for k in 0..span {
                                prefix += 1;
                                sums[local_x + k] = prefix + above[local_x + k];
                            }
                        }
                    } else if above.is_empty() {
                        sums[local_x..local_x + span].fill(prefix);
                    } else {
                        for k in 0..span {
                            sums[local_x + k] = prefix + above[local_x + k];
                        }
                    }
                } else {
                    let min_packed = target_wf << Run::FLAG_BITS;
                    let place_u32 = u32::try_from(place).expect("place fits u32");
                    let cand_init = if span == RING_BLOCK {
                        let h_blk: &[HeadSlot; 64] =
                            heads[first..first + 64].try_into().expect("64-pixel block");
                        let mut flags = [0_u8; 64];
                        let mut any = 0_u8;
                        for k in 0..64 {
                            let c = u8::from(
                                h_blk[k].head.0 >= min_packed
                                    && ((h_blk[k].last.0 & 1) != 0 || has_sp),
                            );
                            flags[k] = c;
                            any |= c;
                        }
                        if any == 0 {
                            0
                        } else {
                            super::detection::pack_flags_64(&flags, 64)
                        }
                    } else {
                        (1_u64 << span) - 1
                    };
                    if cand_init == 0 {
                        if above.is_empty() {
                            sums[local_x..local_x + span].fill(prefix);
                        } else {
                            for k in 0..span {
                                sums[local_x + k] = prefix + above[local_x + k];
                            }
                        }
                    } else {
                        let mut act = [0_u8; 64];
                        let mut cand = cand_init;
                        while cand != 0 {
                            let k = cand.trailing_zeros() as usize;
                            cand &= cand - 1;
                            let idx = first + k;
                            let slot = heads[idx];
                            let hf = slot.head.frame();
                            if hf < target_wf || ((slot.last.0 & 1) == 0 && !has_sp) {
                                continue;
                            }
                            if !check_pause {
                                let w = if (slot.last.0 & 1) != 0
                                    && hf <= target_frame
                                    && hf - target_wf <= 25
                                {
                                    let d = hf - target_wf;
                                    (slot.last.0 & STARTS) & ((1_u32 << (d + 1)) - 1)
                                } else {
                                    let sp = if has_sp { spill[idx] } else { 0 };
                                    starts_in_win_bits_only(slot, sp, target_frame, target_wf)
                                };
                                act[k] = u8::from(w.count_ones() > place_u32);
                            } else {
                                let (in_win, paused) = if (slot.last.0 & 1) != 0
                                    && hf <= target_frame
                                    && hf - target_wf <= 25
                                {
                                    let raw = slot.last.0;
                                    let raw_starts = raw & STARTS;
                                    let d = hf - target_wf;
                                    let w = raw_starts & ((1_u32 << (d + 1)) - 1);
                                    let p = (raw & PAUSE) != 0
                                        && raw_starts != 0
                                        && hf - raw_starts.ilog2() >= target_wf;
                                    (w, p)
                                } else {
                                    let sp = if has_sp { spill[idx] } else { 0 };
                                    starts_in_win_at_frame(slot, sp, target_frame, target_wf)
                                };
                                act[k] =
                                    u8::from(in_win.count_ones() > place_u32 + u32::from(paused));
                            }
                        }
                        if above.is_empty() {
                            for k in 0..span {
                                prefix += u32::from(act[k]);
                                sums[local_x + k] = prefix;
                            }
                        } else {
                            for k in 0..span {
                                prefix += u32::from(act[k]);
                                sums[local_x + k] = prefix + above[local_x + k];
                            }
                        }
                    }
                }
                local_x += span;
            }
        });
    }

    /// Counts pixels inside one fixed `win_bounds` window (e.g. `341×256` = 4% of a 1080p frame)
    /// that qualify for `runs` under `direction_never_expires = true` (excluding single-paused runs),
    /// letting paused WCAG failures confirm `without_paused_exceeds` without building a second
    /// full-crop `Integral`.
    pub(crate) fn count_window_without_paused_at_frame(
        &self,
        win: Bounds,
        runs: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> u32 {
        debug_assert!(self.is_spill_ready());
        let width = usize::try_from(self.width).expect("width fits usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let place = runs - 1;
        let place_u32 = u32::try_from(place).expect("place fits u32");
        let min_packed = target_wf << Run::FLAG_BITS;
        let x0 = win.left as usize;
        let x1 = win.right as usize;
        let y0 = win.top as usize;
        let y1 = win.bottom as usize;
        let mut total = 0_u32;
        if !self.bs.is_empty() {
            if y0 < y1 {
                let b0 = y0 / crate::bands::BAND_ROWS;
                let b1 = (y1 - 1) / crate::bands::BAND_ROWS;
                for band in b0..=b1 {
                    if self.band_newest[band][place] < target_wf {
                        continue;
                    }
                    let dp = self.bs[band].build_delta_plan(target_frame, target_wf);
                    let band_y0 = band * crate::bands::BAND_ROWS;
                    let start_y = y0.max(band_y0);
                    let end_y = y1.min(band_y0 + crate::bands::BAND_ROWS);
                    for y in start_y..end_y {
                        total += self.bs[band].count_row_without_paused(
                            y - band_y0,
                            width,
                            x0,
                            x1,
                            runs,
                            target_frame,
                            target_wf,
                            &dp,
                        );
                    }
                }
            }
            return total;
        }
        for y in y0..y1 {
            let band = y / crate::bands::BAND_ROWS;
            if self.band_newest[band][place] < target_wf {
                continue;
            }
            let local_row = y - band * crate::bands::BAND_ROWS;
            let b_px0 = band * band_pixels;
            let heads = &self.heads[b_px0..];
            let spill = &self.spill[b_px0..];
            let sp_act = &self.spill_active[band];
            let uni = &self.uniform[band];
            let num_blocks = uni.len();
            let place_bn = &self.block_newest[band][place * num_blocks..][..num_blocks];
            let mut x = x0;
            while x < x1 {
                let first = local_row * width + x;
                let block_idx = first / RING_BLOCK;
                let span = (RING_BLOCK - first % RING_BLOCK).min(x1 - x);
                if place_bn[block_idx] >= target_wf {
                    let has_sp = sp_act[block_idx] != 0;
                    if uni[block_idx] {
                        let idx = block_idx * RING_BLOCK;
                        let slot = heads[idx];
                        let sp = if has_sp { spill[idx] } else { 0 };
                        let (in_win, paused) =
                            starts_in_win_at_frame(slot, sp, target_frame, target_wf);
                        if in_win.count_ones() > place_u32 + u32::from(paused) {
                            total += u32::try_from(span).expect("span fits u32");
                        }
                    } else {
                        for k in 0..span {
                            let idx = first + k;
                            let slot = heads[idx];
                            if slot.head.0 < min_packed || ((slot.last.0 & 1) == 0 && !has_sp) {
                                continue;
                            }
                            let hf = slot.head.frame();
                            let (in_win, paused) = if (slot.last.0 & 1) != 0
                                && hf <= target_frame
                                && hf - target_wf <= 25
                            {
                                let raw = slot.last.0;
                                let raw_starts = raw & STARTS;
                                let d = hf - target_wf;
                                let w = raw_starts & ((1_u32 << (d + 1)) - 1);
                                let p = (raw & PAUSE) != 0
                                    && raw_starts != 0
                                    && hf - raw_starts.ilog2() >= target_wf;
                                (w, p)
                            } else {
                                let sp = if has_sp { spill[idx] } else { 0 };
                                starts_in_win_at_frame(slot, sp, target_frame, target_wf)
                            };
                            total += u32::from(in_win.count_ones() > place_u32 + u32::from(paused));
                        }
                    }
                }
                x += span;
            }
        }
        total
    }

    /// Records a sparse list of `(pixel_index, Direction)` transitions directly without
    /// unpacking or scanning a full-frame `Vec<Option<Direction>>` (used for sparse WCAG red).
    #[expect(
        clippy::too_many_lines,
        reason = "band-grouped sparse transition recording without dense frame scan"
    )]
    pub(crate) fn record_sparse_events(
        &mut self,
        events: &[(usize, Direction)],
        now: FrameNumber,
        window_from: FrameNumber,
        merge_from: Option<FrameNumber>,
        bands: &Bands,
    ) {
        if events.is_empty() {
            return;
        }
        if !self.bs.is_empty() {
            self.materialize_from_bs();
        }
        self.ensure_allocated(bands);
        let band_pixels = bands.width() * crate::bands::BAND_ROWS;
        let ring = self.ring;
        let Some((plan, mut rings)) =
            self.prepare_fused_record(now, window_from, merge_from, bands)
        else {
            return;
        };
        let span = plan.hist_span;
        let mut results: Vec<(usize, Recorded)> = Vec::new();
        let mut i = 0;
        while i < events.len() {
            let band_idx = events[i].0 / band_pixels;
            let band_px0 = band_idx * band_pixels;
            let mut j = i + 1;
            while j < events.len() && events[j].0 / band_pixels == band_idx {
                j += 1;
            }
            let r = &mut rings[band_idx];
            let mut rb = RingBand {
                direct: r.direct,
                block_newest: core::mem::take(&mut r.block_newest),
                uniform: core::mem::take(&mut r.uniform),
                heads: core::mem::take(&mut r.heads),
                spill: core::mem::take(&mut r.spill),
                spill_active: core::mem::take(&mut r.spill_active),
                places: core::mem::replace(&mut r.places, RingPlaces::Wide(Vec::new())),
                close: r.close.take(),
                transitions: &[],
                tr_masks: None,
            };
            let mut recorded = Recorded {
                merged: false,
                after_a_pause: false,
                paused_starts: 0,
                newest: RingNewest::zeroes(ring),
                hist_delta: if span > 0 {
                    vec![0; ring * span]
                } else {
                    Vec::new()
                },
                bs_delta: None,
            };
            let num_blocks = rb.uniform.len();
            let band_len = rb.heads.len();
            let blocks = core::mem::take(&mut rb.block_newest);
            for &(px, dir) in &events[i..j] {
                let local_px = px - band_px0;
                let blk = local_px / RING_BLOCK;
                let first = blk * RING_BLOCK;
                if rb.uniform[blk] {
                    let len = RING_BLOCK.min(band_len - first);
                    rb.fill_uniform_block(first, len);
                    rb.uniform[blk] = false;
                }
                let mut newest = RingNewest::zeroes(ring);
                match (plan.edge_frames, plan.merge_from) {
                    (None, None) => rb.record_pixel_plain(
                        local_px,
                        dir,
                        plan.now,
                        plan.window_from,
                        plan.keep_floor,
                        1,
                        span,
                        &mut recorded,
                        newest.as_slice_mut(),
                    ),
                    (Some(frames), None) => rb.record_pixel_with_edges(
                        local_px,
                        dir,
                        plan.now,
                        plan.window_from,
                        plan.keep_floor,
                        frames,
                        1,
                        span,
                        &mut recorded,
                        newest.as_slice_mut(),
                    ),
                    (None, Some(merge)) => rb.record_pixel_with_merge(
                        local_px,
                        dir,
                        plan.now,
                        plan.window_from,
                        plan.keep_floor,
                        merge,
                        1,
                        span,
                        &mut recorded,
                        newest.as_slice_mut(),
                    ),
                    (Some(_), Some(_)) => unreachable!("leading edges never combine with merge"),
                }
                store_block_newest(
                    blocks,
                    num_blocks,
                    blk,
                    newest.as_slice(),
                    recorded.newest.as_slice_mut(),
                );
            }
            rb.block_newest = blocks;
            r.block_newest = rb.block_newest;
            r.uniform = rb.uniform;
            r.heads = rb.heads;
            r.spill = rb.spill;
            r.spill_active = rb.spill_active;
            r.places = rb.places;
            r.close = rb.close;
            results.push((band_idx, recorded));
            i = j;
        }
        self.finish_fused_record(plan, results);
    }

    /// Exact per-pixel predicate answering whether pixel `(x, y)` had at least `runs` runs
    /// inside `[target_wf, target_frame]` under `readings` (`target_frame <= now`), using the
    /// 39-frame `(heads, spill)` arrays for zero-rollback historical `WCAG Phase 1b` evaluation.
    /// A block that this counter shares with `parent` is read there.
    pub(crate) fn has_runs_at_frame<'a>(
        &'a self,
        parent: Option<(&'a Self, &'a [Vec<u64>])>,
        runs: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        readings: RunReadings,
    ) -> impl Fn(usize, usize) -> bool + Sync + 'a {
        debug_assert!(self.answers_at(target_frame));
        let place = runs - 1;
        let width = usize::try_from(self.width).expect("width fits usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let check_pause = readings.direction_never_expires;
        move |x: usize, y: usize| -> bool {
            let band = y / crate::bands::BAND_ROWS;
            let local_px = (y - band * crate::bands::BAND_ROWS) * width + x;
            let blk = local_px / RING_BLOCK;
            let of = match parent {
                Some((parent, detached)) if (detached[band][blk >> 6] >> (blk & 63)) & 1 == 0 => {
                    parent
                }
                _ => self,
            };
            if of.band_newest[band][place] < target_wf {
                return false;
            }
            if !of.bs.is_empty() {
                let bit = local_px & 63;
                let bs = &of.bs[band];
                let cnt = bs.cnt_at_frame_block(blk, target_frame, target_wf);
                let active = super::counting_bs::cnt_ge_mask(&cnt, runs);
                if (active >> bit) & 1 == 0 {
                    return false;
                }
                if !check_pause {
                    return true;
                }
                let paused = bs.paused_in_win_mask(blk, target_frame, target_wf);
                if (paused >> bit) & 1 == 0 {
                    return true;
                }
                return (super::counting_bs::cnt_ge_mask(&cnt, runs + 1) >> bit) & 1 != 0;
            }
            let p = if of.uniform[band][blk] {
                band * band_pixels + blk * RING_BLOCK
            } else {
                y * width + x
            };
            let sp = if of.spill_active[band][blk] != 0 {
                of.spill[p]
            } else {
                0
            };
            let (in_win, paused) = starts_in_win_at_frame(of.heads[p], sp, target_frame, target_wf);
            if in_win == 0 {
                return false;
            }
            let need = place + usize::from(check_pause && paused);
            let mut w = in_win;
            for _ in 0..need {
                w &= w.wrapping_sub(1);
            }
            w != 0
        }
    }

    /// Builds optional bit-sliced [`super::counting_bs::BandDeltaPlan`]s for `band` (and `parent`,
    /// when attached) so callers can query multiple blocks in `band` without repeated slot scans.
    pub(crate) fn build_band_delta_plans(
        &self,
        parent: Option<(&Self, &[Vec<u64>])>,
        band: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
    ) -> (
        Option<super::counting_bs::BandDeltaPlan>,
        Option<super::counting_bs::BandDeltaPlan>,
    ) {
        let self_dp =
            (!self.bs.is_empty()).then(|| self.bs[band].build_delta_plan(target_frame, target_wf));
        let parent_dp = parent.and_then(|(p, _)| {
            (!p.bs.is_empty()).then(|| p.bs[band].build_delta_plan(target_frame, target_wf))
        });
        (self_dp, parent_dp)
    }

    /// Returns the 64-bit active pixel mask (`> place` runs in `[target_wf, target_frame]`)
    /// for 64-pixel block `block_idx` inside `band`, using `(heads, spill)` or prebuilt
    /// bit-sliced delta plans at `target_frame <= now` (resolving attached twin blocks from
    /// `parent` when provided).
    #[expect(
        clippy::too_many_arguments,
        reason = "block active mask lookup with optional parent twin and precomputed band delta plans"
    )]
    pub(crate) fn block_active_mask_at_frame_64_with_plan(
        &self,
        parent: Option<(&Self, &[Vec<u64>])>,
        band: usize,
        block_idx: usize,
        place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        cand_mask: u64,
        plans: &(
            Option<super::counting_bs::BandDeltaPlan>,
            Option<super::counting_bs::BandDeltaPlan>,
        ),
    ) -> u64 {
        debug_assert!(self.answers_at(target_frame));
        if cand_mask == 0 {
            return 0;
        }
        let use_parent =
            parent.is_some_and(|(_, det)| (det[band][block_idx >> 6] >> (block_idx & 63)) & 1 == 0);
        let src = if use_parent {
            parent.expect("parent present").0
        } else {
            self
        };
        if !src.bs.is_empty() {
            let dp = if use_parent {
                plans.1.as_ref()
            } else {
                plans.0.as_ref()
            };
            if let Some(dp) = dp {
                return src.bs[band].active_mask_with_plan(block_idx, dp, place + 1) & cand_mask;
            }
            let cnt = src.bs[band].cnt_at_frame_block(block_idx, target_frame, target_wf);
            return super::counting_bs::cnt_ge_mask(&cnt, place + 1) & cand_mask;
        }
        self.block_active_mask_at_frame_64_unpacked(
            src,
            band,
            block_idx,
            place,
            target_frame,
            target_wf,
            cand_mask,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "unpacked heads/spill fallback for block_active_mask_at_frame_64"
    )]
    fn block_active_mask_at_frame_64_unpacked(
        &self,
        src: &Self,
        band: usize,
        block_idx: usize,
        place: usize,
        target_frame: FrameNumber,
        target_wf: FrameNumber,
        cand_mask: u64,
    ) -> u64 {
        let _ = self;
        let width = usize::try_from(src.width).expect("width fits usize");
        let band_pixels = width * crate::bands::BAND_ROWS;
        let num_blocks = src.uniform[band].len();
        if src.block_newest[band][place * num_blocks + block_idx] < target_wf {
            return 0;
        }
        let first = band * band_pixels + block_idx * RING_BLOCK;
        let has_sp = src.spill_active[band][block_idx] != 0;
        let place_u32 = u32::try_from(place).expect("place fits u32");
        if src.uniform[band][block_idx] {
            let slot = src.heads[first];
            let hf = slot.head.frame();
            if hf < target_wf || ((slot.last.0 & 1) == 0 && !has_sp) {
                return 0;
            }
            let in_win = if (slot.last.0 & 1) != 0 && hf <= target_frame && hf - target_wf <= 25 {
                let d = hf - target_wf;
                (slot.last.0 & STARTS) & ((1_u32 << (d + 1)) - 1)
            } else {
                let sp = if has_sp { src.spill[first] } else { 0 };
                starts_in_win_bits_only(slot, sp, target_frame, target_wf)
            };
            return if in_win.count_ones() > place_u32 {
                cand_mask
            } else {
                0
            };
        }
        let mut mask = 0_u64;
        let max_k = (src.pixels - first).min(RING_BLOCK);
        let mut rem = if max_k == 64 {
            cand_mask
        } else {
            cand_mask & ((1_u64 << max_k) - 1)
        };
        while rem != 0 {
            let k = rem.trailing_zeros() as usize;
            rem &= rem - 1;
            let slot = src.heads[first + k];
            let hf = slot.head.frame();
            if hf < target_wf || ((slot.last.0 & 1) == 0 && !has_sp) {
                continue;
            }
            let in_win = if (slot.last.0 & 1) != 0 && hf <= target_frame && hf - target_wf <= 25 {
                let d = hf - target_wf;
                (slot.last.0 & STARTS) & ((1_u32 << (d + 1)) - 1)
            } else {
                let sp = if has_sp { src.spill[first + k] } else { 0 };
                starts_in_win_bits_only(slot, sp, target_frame, target_wf)
            };
            if in_win.count_ones() > place_u32 {
                mask |= 1_u64 << k;
            }
        }
        mask
    }
}

#[inline]
fn merge_since(slot: &mut Option<Since>, dated: FrameNumber, ring_was_full: bool) {
    let s = slot.get_or_insert(Since {
        frame: dated,
        ring_was_full: false,
    });
    s.frame = s.frame.min(dated);
    s.ring_was_full |= ring_was_full;
}

/// Tile/band-local NHK relaxed-tier snapshot captured in Phase 1 while the
/// band rings and strengths are L2-hot.
#[derive(Clone, Debug)]
pub(crate) struct BatchTierSnap {
    pub(crate) fast_area: FlashArea,
    pub(crate) flashing: super::tier::Flashing,
    /// `[without_pauses as usize + 2 * from_oldest as usize]`.
    pub(crate) since: [Option<Since>; 4],
}

impl BatchTierSnap {
    fn merge_from(&mut self, other: &Self) {
        self.fast_area = self.fast_area.join(other.fast_area);
        self.flashing.strong = self.flashing.strong.join(other.flashing.strong);
        self.flashing.run_started |= other.flashing.run_started;
        self.flashing.run_started_without_pauses |= other.flashing.run_started_without_pauses;
        for (dst, &src) in self.since.iter_mut().zip(&other.since) {
            if let Some(s) = src {
                merge_since(dst, s.frame, s.ring_was_full);
            }
        }
    }
}

impl Counter {
    /// Evaluates exact bounds, balanced transitions, and without-pause stats across a batch
    /// of failing frames in ONE band-outer parallel pass using [`super::counting_bs::BandCntWalker`]
    /// and its `blk_ge4` sparse-block bitmap (requires bit-sliced mode and 64-aligned width).
    #[expect(
        clippy::too_many_lines,
        reason = "fused band-outer BandCntWalker pass for bounds, balance boxes, and pause stats"
    )]
    pub(crate) fn batch_failing_band_eval(
        &self,
        place: usize,
        boxes_val: super::balance::Boxes,
        queries: &[BatchFailingQuery<'_>],
        bands: &Bands,
    ) -> Vec<BatchFailingEval> {
        #[derive(Default)]
        struct BandQueryOut {
            bounds: Option<Bounds>,
            box_counts: Vec<[u32; 2]>,
            any_wo: bool,
            win_wo: u32,
            total_wo: u64,
            total_active: u64,
        }

        let n_q = queries.len();
        if n_q == 0 {
            return Vec::new();
        }
        let width = usize::try_from(self.width).expect("width fits usize");
        debug_assert!(!self.bs.is_empty() && width.is_multiple_of(RING_BLOCK));
        let num_bands = self.bs.len();
        let thresh = place + 1;
        let blocks_per_row = width / RING_BLOCK;
        let words_per_row = width.div_ceil(64);
        let box_side = boxes_val.side();
        let box_cols = boxes_val.columns();
        let box_aligned = box_side.is_multiple_of(64);
        let blocks_per_box = if box_aligned { box_side / 64 } else { 1 };

        let query_band_active = |q: &BatchFailingQuery<'_>, band: usize| -> bool {
            if self.band_newest[band][place] < q.target_wf {
                return false;
            }
            if !q.band_hist.is_empty() {
                let idx = band * q.band_hist_stride + q.band_hist_offset;
                if let Some(&c) = q.band_hist.get(idx)
                    && c == 0
                {
                    return false;
                }
            }
            true
        };

        let mut active_bands: Vec<usize> = Vec::with_capacity(num_bands);
        for band in 0..num_bands {
            if queries.iter().any(|q| query_band_active(q, band)) {
                active_bands.push(band);
            }
        }
        if active_bands.is_empty() {
            return vec![BatchFailingEval::default(); n_q];
        }

        let eval_band = |band: usize| -> (usize, Vec<BandQueryOut>) {
            let bs = &self.bs[band];
            let first_row = band * crate::bands::BAND_ROWS;
            let rows = bs.pixels / width;
            let fbr = first_row / box_side;
            let b_rows = (first_row + rows).div_ceil(box_side) - fbr;
            let b_len = box_cols * b_rows;
            let mut per_q: Vec<BandQueryOut> = (0..n_q).map(|_| BandQueryOut::default()).collect();
            let mut walker = super::counting_bs::BandCntWalker::new(bs);
            let max_blk = rows * blocks_per_row;
            let bmp_words = max_blk.div_ceil(64);

            for qi in (0..n_q).rev() {
                let q = &queries[qi];
                if !query_band_active(q, band) {
                    continue;
                }
                walker.step_to(q.target_frame, q.target_wf);
                let cnt = walker.cnt();
                let pause_cur = walker.pause_cur();
                let bal_src = if q.need_balance {
                    q.filtered
                        .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                        .or_else(|| {
                            q.packed
                                .and_then(|pk| pk.get(band).and_then(Option::as_ref))
                        })
                } else {
                    None
                };
                let (win_l, win_r, win_t, win_b) = match q.pause_window {
                    Some(w) => (
                        w.left as usize,
                        w.right as usize,
                        w.top as usize,
                        w.bottom as usize,
                    ),
                    None => (0, 0, 0, 0),
                };
                let has_pause_win = q.pause_window.is_some();
                let need_pause = q.need_pause;

                let mut min_left = width;
                let mut max_right = 0_usize;
                let mut min_top = usize::MAX;
                let mut max_bottom = 0_usize;
                let mut b_counts: Vec<[u32; 2]> = Vec::new();
                let mut any_wo = false;
                let mut win_wo = 0_u32;
                let mut total_wo = 0_u64;
                let mut total_active = 0_u64;

                let mut handle_block = |blk: usize, row: usize, bx: usize| {
                    let active = super::counting_bs::cnt_ge_mask(&cnt[blk], thresh);
                    if active == 0 {
                        return;
                    }
                    let col0 = bx * RING_BLOCK;
                    let y = first_row + row;
                    min_left = min_left.min(col0 + active.trailing_zeros() as usize);
                    max_right =
                        max_right.max(col0 + (RING_BLOCK - active.leading_zeros() as usize));
                    min_top = min_top.min(y);
                    max_bottom = max_bottom.max(y + 1);

                    if let Some((rise_b, fall_b)) = bal_src {
                        let w_idx = row * words_per_row + bx;
                        let r_mask = rise_b[w_idx];
                        let f_mask = fall_b[w_idx];
                        let ra = r_mask & active;
                        let fa = f_mask & active;
                        if (ra | fa) != 0 {
                            if b_counts.is_empty() {
                                b_counts.resize(b_len, [0_u32; 2]);
                            }
                            let box_row = y / box_side - fbr;
                            let of_row = &mut b_counts[box_row * box_cols..][..box_cols];
                            if box_aligned {
                                let of_box = &mut of_row[bx / blocks_per_box];
                                of_box[0] += ra.count_ones();
                                of_box[1] += fa.count_ones();
                            } else {
                                let mut rm = ra;
                                while rm != 0 {
                                    let b = rm.trailing_zeros() as usize;
                                    rm &= rm - 1;
                                    of_row[(col0 + b) / box_side][0] += 1;
                                }
                                let mut fm = fa;
                                while fm != 0 {
                                    let b = fm.trailing_zeros() as usize;
                                    fm &= fm - 1;
                                    of_row[(col0 + b) / box_side][1] += 1;
                                }
                            }
                        }
                    }

                    if need_pause {
                        if has_pause_win {
                            let paused = bs.paused_in_win_mask_with_cur(
                                blk,
                                q.target_frame,
                                q.target_wf,
                                pause_cur,
                            );
                            let wo = if paused == 0 {
                                active
                            } else {
                                active
                                    & !(paused & super::counting_bs::cnt_eq_mask(&cnt[blk], thresh))
                            };
                            total_active += u64::from(active.count_ones());
                            total_wo += u64::from(wo.count_ones());
                            if y >= win_t && y < win_b && col0 < win_r && col0 + RING_BLOCK > win_l
                            {
                                let lo = win_l.saturating_sub(col0);
                                let hi = (win_r - col0).min(RING_BLOCK);
                                let span = hi - lo;
                                let col_mask = if span == RING_BLOCK {
                                    !0_u64
                                } else {
                                    ((1_u64 << span) - 1) << lo
                                };
                                win_wo += (wo & col_mask).count_ones();
                            }
                        } else if !any_wo {
                            let paused = bs.paused_in_win_mask_with_cur(
                                blk,
                                q.target_frame,
                                q.target_wf,
                                pause_cur,
                            );
                            let wo = if paused == 0 {
                                active
                            } else {
                                active
                                    & !(paused & super::counting_bs::cnt_eq_mask(&cnt[blk], thresh))
                            };
                            if wo != 0 {
                                any_wo = true;
                            }
                        }
                    }
                };

                if thresh >= 4
                    && let Some(ge4) = walker.blk_ge4()
                {
                    let mut row = 0_usize;
                    let mut row_start = 0_usize;
                    let mut row_end = blocks_per_row;
                    for (bw, &word) in ge4[..bmp_words].iter().enumerate() {
                        let mut m = word;
                        while m != 0 {
                            let bit = m.trailing_zeros() as usize;
                            m &= m - 1;
                            let blk = (bw << 6) + bit;
                            if blk >= max_blk {
                                break;
                            }
                            while blk >= row_end {
                                row += 1;
                                row_start = row_end;
                                row_end += blocks_per_row;
                            }
                            handle_block(blk, row, blk - row_start);
                        }
                    }
                } else {
                    for row in 0..rows {
                        let row_base = row * blocks_per_row;
                        for bx in 0..blocks_per_row {
                            handle_block(row_base + bx, row, bx);
                        }
                    }
                }

                let bounds = (min_top != usize::MAX).then(|| Bounds {
                    left: u32::try_from(min_left).expect("fits u32"),
                    top: u32::try_from(min_top).expect("fits u32"),
                    right: u32::try_from(max_right).expect("fits u32"),
                    bottom: u32::try_from(max_bottom).expect("fits u32"),
                });
                per_q[qi] = BandQueryOut {
                    bounds,
                    box_counts: b_counts,
                    any_wo,
                    win_wo,
                    total_wo,
                    total_active,
                };
            }
            (fbr * box_cols, per_q)
        };

        let band_results: Vec<(usize, Vec<BandQueryOut>)> =
            if active_bands.len() >= 2 && !bands.is_single_threaded() {
                bands.run(active_bands, eval_band)
            } else {
                active_bands.into_iter().map(eval_band).collect()
            };

        let total_box_len = box_cols * boxes_val.rows();
        let mut all_boxes: Vec<Vec<[u32; 2]>> = (0..n_q).map(|_| Vec::new()).collect();
        let mut out = vec![BatchFailingEval::default(); n_q];
        for (first_box, per_q) in band_results {
            for (qi, item) in per_q.into_iter().enumerate() {
                let dst = &mut out[qi];
                if let Some(b) = item.bounds {
                    dst.bounds = Some(dst.bounds.map_or(b, |cur| cur.union(b)));
                }
                dst.any_without_pause |= item.any_wo;
                dst.window_without_pause += item.win_wo;
                dst.total_without_pause += item.total_wo;
                dst.total_active += item.total_active;
                if !item.box_counts.is_empty() {
                    let tb = &mut all_boxes[qi];
                    if tb.is_empty() {
                        tb.resize(total_box_len, [0_u32; 2]);
                    }
                    for (acc, src) in tb[first_box..].iter_mut().zip(item.box_counts) {
                        acc[0] += src[0];
                        acc[1] += src[1];
                    }
                }
            }
        }
        for (qi, tb) in all_boxes.iter().enumerate() {
            if !tb.is_empty() {
                out[qi].balanced = boxes_val.finalize(tb);
            }
        }
        out
    }
}

/// One failing-frame query for [`Counter::batch_failing_band_eval`].
pub(crate) struct BatchFailingQuery<'a> {
    pub(crate) target_frame: FrameNumber,
    pub(crate) target_wf: FrameNumber,
    pub(crate) need_pause: bool,
    /// When `Some(win)` (WCAG), counts non-paused pixels inside `win` plus total
    /// non-paused and total active pixels; when `None` (Trace), checks `any_without_pause`.
    pub(crate) pause_window: Option<Bounds>,
    pub(crate) need_balance: bool,
    pub(crate) packed: Option<&'a [Option<super::admission::PackedBandBits>]>,
    pub(crate) filtered: Option<&'a [Option<super::admission::PackedBandBits>]>,
    /// Per-band active count slice (`band * band_hist_stride + band_hist_offset`), or empty.
    pub(crate) band_hist: &'a [u32],
    pub(crate) band_hist_stride: usize,
    pub(crate) band_hist_offset: usize,
}

/// Band-outer exact result for one failing frame from [`Counter::batch_failing_band_eval`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BatchFailingEval {
    pub(crate) bounds: Option<Bounds>,
    pub(crate) balanced: Option<super::balance::BalancedTransitions>,
    /// Trace mode (`pause_window == None`): whether any pixel with `cnt >= thresh` survives without pause.
    pub(crate) any_without_pause: bool,
    /// WCAG mode (`pause_window == Some(win)`): non-paused pixels inside `win`.
    pub(crate) window_without_pause: u32,
    /// WCAG mode (`pause_window == Some(win)`): total non-paused pixels in frame (`area.under[1]`).
    pub(crate) total_without_pause: u64,
    /// WCAG mode (`pause_window == Some(win)`): total active pixels in frame (`area.pixels`).
    pub(crate) total_active: u64,
}

/// Tile/band-local flash-over-limit snapshot captured in Phase 1 while rings
/// are L2-hot, eliminating Phase-2 `Counter`/`Bands` queries on failing frames.
#[derive(Clone, Debug, Default)]
pub(crate) struct BatchOverSnap {
    pub(crate) area: FlashArea,
    pub(crate) first_box_row: usize,
    pub(crate) box_counts: Vec<[u32; 2]>,
    pub(crate) tier: Option<BatchTierSnap>,
}

impl BatchOverSnap {
    /// Merges another disjoint tile/band's snapshot into `self`.
    pub(crate) fn merge_from(&mut self, other: Self, box_cols: usize) {
        self.area = self.area.join(other.area);
        if !other.box_counts.is_empty() {
            if self.box_counts.is_empty() {
                self.first_box_row = other.first_box_row;
                self.box_counts = other.box_counts;
            } else {
                let self_rows = self.box_counts.len() / box_cols;
                let other_rows = other.box_counts.len() / box_cols;
                let min_row = self.first_box_row.min(other.first_box_row);
                let max_row =
                    (self.first_box_row + self_rows).max(other.first_box_row + other_rows);
                if min_row == self.first_box_row && max_row == self.first_box_row + self_rows {
                    let off = (other.first_box_row - self.first_box_row) * box_cols;
                    for (dst, &src) in self.box_counts[off..].iter_mut().zip(&other.box_counts) {
                        dst[0] += src[0];
                        dst[1] += src[1];
                    }
                } else {
                    let mut merged = vec![[0_u32; 2]; (max_row - min_row) * box_cols];
                    let off_s = (self.first_box_row - min_row) * box_cols;
                    for (dst, &src) in merged[off_s..].iter_mut().zip(&self.box_counts) {
                        dst[0] += src[0];
                        dst[1] += src[1];
                    }
                    let off_o = (other.first_box_row - min_row) * box_cols;
                    for (dst, &src) in merged[off_o..].iter_mut().zip(&other.box_counts) {
                        dst[0] += src[0];
                        dst[1] += src[1];
                    }
                    self.first_box_row = min_row;
                    self.box_counts = merged;
                }
            }
        }
        match (&mut self.tier, other.tier) {
            (Some(dst), Some(src)) => dst.merge_from(&src),
            (dst @ None, Some(src)) => *dst = Some(src),
            _ => {}
        }
    }
}

/// The rings of the pixels of one band, and the transitions of the newest
/// frame there.
struct RingBand<'a, 't> {
    direct: u32,
    /// Stored `SoA` as `place * num_blocks + block_idx` for contiguous scanning in [`Counter::area_of`].
    block_newest: &'a mut [FrameNumber],
    uniform: &'a mut [bool],
    /// Interleaved `(place 0 head, packed history / last transition)` per pixel in this band.
    heads: &'a mut [HeadSlot],
    /// Extended 15-bit run-start + pause spill words for `direct == 1` bands.
    spill: &'a mut [u16],
    /// Per-64-pixel-block active flag for `spill`.
    spill_active: &'a mut [u8],
    /// One slice per ring place, as in [`Counter`] (`places[0]` is empty).
    places: RingPlaces<'a>,
    /// The older runs of the newest close pairs in each direction, when the
    /// rings keep leading edges.
    close: Option<&'a mut [[Run; 2]]>,
    transitions: &'t [Option<Direction>],
    tr_masks: Option<&'t [u64]>,
}

/// What recording a frame in one band found.
pub(crate) struct Recorded {
    /// Whether any run merged into an earlier one.
    merged: bool,
    /// Whether any run started after a pause.
    after_a_pause: bool,
    /// Number of pixel runs that started after a pause in this band (`u64::MAX` if untracked).
    paused_starts: u64,
    /// The newest frame of any run that reached each asked place during this frame.
    newest: RingNewest,
    /// Per-place, per-frame delta `[place * span + (frame - window_from)]` for the
    /// active pixel histogram; empty if this band had no transitions or histogram tracking is off.
    hist_delta: Vec<i32>,
    /// Bit-sliced per-place active-pixel net delta (`Some` in `BitSlicedBand` mode; zero heap alloc).
    pub(crate) bs_delta: Option<[i32; 11]>,
}

impl Recorded {
    /// Newest frame recorded at ring `place`, or 0 if none.
    pub(crate) fn newest_at(&self, place: usize) -> FrameNumber {
        self.newest.as_slice().get(place).copied().unwrap_or(0)
    }

    /// Accumulates a bit-sliced sub-tile's per-place active delta directly into `slot` (zero heap alloc).
    pub(crate) fn accumulate_bs_delta(
        slot: &mut Option<Self>,
        ring: usize,
        now: FrameNumber,
        paused_starts: u64,
        newest_mask: u16,
        delta: &[i32; 11],
    ) {
        let target = slot.get_or_insert_with(|| Self {
            merged: false,
            after_a_pause: false,
            paused_starts: 0,
            newest: RingNewest::zeroes(ring),
            hist_delta: Vec::new(),
            bs_delta: Some([0; 11]),
        });
        if paused_starts > 0 {
            target.after_a_pause = true;
            target.paused_starts = target.paused_starts.saturating_add(paused_starts);
        }
        if newest_mask != 0 {
            let ns = target.newest.as_slice_mut();
            let mut m = newest_mask;
            while m != 0 {
                let p = m.trailing_zeros() as usize;
                m &= m - 1;
                if p < ring {
                    ns[p] = ns[p].max(now);
                }
            }
        }
        let dst = target.bs_delta.get_or_insert([0; 11]);
        for p in 0..ring {
            dst[p] += delta[p];
        }
    }

    /// Accumulates one sub-tile's departures directly into `slot`, allocating `hist_delta`
    /// only up to `active_places * span` (the highest ring place with a nonzero `band_max`).
    pub(crate) fn accumulate_departures(
        slot: &mut Option<Self>,
        ring: usize,
        span: usize,
        inserts: i32,
        paused_starts: u64,
        band_max: &[u32],
        dep: &[[i32; 32]],
    ) {
        let target = slot.get_or_insert_with(|| Self {
            merged: false,
            after_a_pause: false,
            paused_starts: 0,
            newest: RingNewest::zeroes(ring),
            hist_delta: Vec::new(),
            bs_delta: None,
        });
        if paused_starts > 0 {
            target.after_a_pause = true;
            target.paused_starts = target.paused_starts.saturating_add(paused_starts);
        }
        for (dst, &src) in target
            .newest
            .as_slice_mut()
            .iter_mut()
            .zip(&band_max[..ring])
        {
            *dst = (*dst).max(src);
        }
        if inserts > 0 {
            let active_places = band_max[..ring]
                .iter()
                .rposition(|&f| f > 0)
                .map_or(0, |i| i + 1);
            let need_len = active_places.max(1) * span;
            if target.hist_delta.len() < need_len {
                target.hist_delta.resize(need_len, 0);
            }
            if active_places > 1 {
                for (k, row) in target.hist_delta[..need_len]
                    .chunks_exact_mut(span)
                    .enumerate()
                {
                    for (age, dst) in row.iter_mut().rev().enumerate() {
                        *dst += if k == 0 {
                            -dep[k][age]
                        } else {
                            dep[k - 1][age] - dep[k][age]
                        };
                    }
                }
            }
            target.hist_delta[span - 1] += inserts;
        }
    }
}

/// Packs `Option<Direction>` blocks into 64-pixel `(rise, fall)` bitsets, skipping empty blocks.
#[inline]
fn pack_opt_dir_bits(
    transitions: &[Option<Direction>],
    tr_masks: Option<&[u64]>,
    rise: &mut [u64],
    fall: &mut [u64],
) {
    for (blk, chunk) in transitions.chunks(RING_BLOCK).enumerate() {
        let mut m = if let Some(masks) = tr_masks {
            masks[blk]
        } else {
            transitions_mask(chunk)
        };
        if m == 0 {
            rise[blk] = 0;
            fall[blk] = 0;
            continue;
        }
        let mut r = 0_u64;
        let mut f = 0_u64;
        while m != 0 {
            let bit = m.trailing_zeros() as usize;
            m &= m - 1;
            match chunk[bit] {
                Some(Direction::Rising) => r |= 1_u64 << bit,
                Some(Direction::Falling) => f |= 1_u64 << bit,
                None => {}
            }
        }
        rise[blk] = r;
        fall[blk] = f;
    }
}

/// Bitmask of all bits [`bs_active_levels_mask`] can ever set for `max_ring`.
/// Once `newest_mask == bs_all_levels_mask(max_ring)`, further calls are no-ops.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "branchless 2-op level saturation mask"
)]
const fn bs_all_levels_mask(max_ring: usize) -> u16 {
    if max_ring > 7 {
        (1_u16 << 5) | (1_u16 << 6) | (1_u16 << 7) | (1_u16 << 8) | (1_u16 << 9) | (1_u16 << 10)
    } else {
        (1_u16 << 5) | (1_u16 << 6)
    }
}

/// Extracts `n` (`1..=64`) contiguous block bits starting at `blk0` from a word-packed bitmap
/// into the low `n` bits of a single `u64`.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "2-op tile bitmap extract hoisted above sparse-tile active-block loops"
)]
fn tile_bitmap_u64(bmp: &[u64], blk0: usize, n: usize) -> u64 {
    debug_assert!((1..=64).contains(&n));
    let bw0 = blk0 >> 6;
    let shift = blk0 & 63;
    let mut bits = bmp[bw0] >> shift;
    if shift != 0 && shift + n > 64 {
        bits |= bmp[bw0 + 1] << (64 - shift);
    }
    let mask = if n == 64 { !0_u64 } else { (1_u64 << n) - 1 };
    bits & mask
}

/// Tile block stride for tile-major [`super::counting_bs::BitSlicedBand`] storage, matching
/// `batch_all6`'s 2-row tile granularity (`60` blocks at 1080p) when `width % 64 == 0`.
#[inline]
fn bs_tile_blocks_for_band(width: usize, band_len: usize) -> usize {
    let band_rows = band_len.checked_div(width).unwrap_or(0);
    if width.is_multiple_of(64) && crate::bands::BAND_ROWS == 16 && band_rows >= 2 {
        (2 * width) / RING_BLOCK
    } else {
        band_len.div_ceil(RING_BLOCK).max(1)
    }
}

/// Shared bitmask-driven transition loop for tile-major bit-sliced counters.
/// Outlining this single loop keeps `record_twin_pair_mixed_bs` compact in E-core L1I
/// instead of inlining 3 copies of `record_block_tile_with_exp_em_acc`.
#[expect(
    clippy::too_many_arguments,
    reason = "shared bitmask transition loop keeping mixed twin-pair L1I footprint compact"
)]
#[inline(never)]
fn run_bs_masked_tr<const WRITE_NS_PN: bool>(
    bs: &mut super::counting_bs::BitSlicedBand,
    blk0: usize,
    local0: usize,
    old_ring_base: usize,
    mut tr_mask: u64,
    exp_mask: u64,
    rise: &[u64],
    fall: &[u64],
    now: FrameNumber,
    em: &super::counting_bs::EpochMasks,
    max_ring: usize,
    acc: &mut super::counting_bs::BsDeltaAcc,
    newest: &mut u16,
    out_ns: &mut [u64],
    out_pn: &mut [u64],
) {
    if tr_mask == 0 {
        return;
    }
    let all_levels = bs_all_levels_mask(max_ring);
    let exp_in_tr = exp_mask & tr_mask;
    let slice_len = (bs.tile_blocks - local0).min(64);
    let now_base = em.now_ring_base + local0;
    let old_base = old_ring_base + local0;
    let mut start_ring = core::mem::take(&mut bs.start_ring);
    let (old_ring, now_ring): (&[u64], &mut [u64]) = if exp_in_tr == 0 {
        (&[], &mut start_ring[now_base..now_base + slice_len])
    } else if old_base < now_base {
        let (lo, hi) = start_ring.split_at_mut(now_base);
        (&lo[old_base..old_base + slice_len], &mut hi[..slice_len])
    } else if old_base > now_base {
        let (lo, hi) = start_ring.split_at_mut(old_base);
        (&hi[..slice_len], &mut lo[now_base..now_base + slice_len])
    } else {
        (&[], &mut start_ring[now_base..now_base + slice_len])
    };
    let mut new_bmp = 0_u64;
    while tr_mask != 0 {
        let i = tr_mask.trailing_zeros() as usize;
        tr_mask &= tr_mask - 1;
        let blk = blk0 + i;
        let exp = if (exp_in_tr & (1_u64 << i)) != 0 {
            if old_ring.is_empty() {
                now_ring[i]
            } else {
                old_ring[i]
            }
        } else {
            0
        };
        let (ns, pn, may_be_ge6) = bs.record_block_tile_no_store_acc_t::<false>(
            blk, rise[i], fall[i], exp, now, em, max_ring, acc,
        );
        if ns != 0 {
            now_ring[i] = ns;
            new_bmp |= 1_u64 << i;
            if may_be_ge6 && *newest != all_levels {
                *newest |= bs_active_levels_mask(&bs.core[blk].cnt, max_ring);
            }
        }
        if WRITE_NS_PN && i < out_ns.len() && i < out_pn.len() {
            out_ns[i] = ns;
            out_pn[i] = pn;
        }
    }
    bs.start_ring = start_ring;
    if new_bmp != 0 {
        bs.commit_tile_starts_bmp(now, em, local0, new_bmp);
    }
}

/// Tight single-counter bit-sliced tile recorder with 3-level CSA deferred popcounts,
/// hoisted tile-major `EpochMasks`, 1-word active-block bitmaps, optional precomputed
/// `nz_blocks` mask, pure-expiry fast path, hoisted `multi_exp` split, and saturated
/// `newest_mask` skip.
#[expect(
    clippy::too_many_arguments,
    reason = "tight single-band tile kernel shared by standalone, all-attached, and all-detached BS paths"
)]
#[inline]
fn record_bs_tile<const WRITE_NS_PN: bool>(
    bs: &mut super::counting_bs::BitSlicedBand,
    blk0: usize,
    blk1: usize,
    rise: &[u64],
    fall: &[u64],
    nz_blocks: Option<u64>,
    now: FrameNumber,
    old_wf: FrameNumber,
    new_wf: FrameNumber,
    max_ring: usize,
    out_ns: &mut [u64],
    out_pn: &mut [u64],
) -> ([i32; 11], u64, u16) {
    if max_ring <= 7 && !WRITE_NS_PN && bs.has_tile_hist() {
        return record_bs_tile_inner::<false, true>(
            bs, blk0, blk1, rise, fall, nz_blocks, now, old_wf, new_wf, max_ring, out_ns, out_pn,
        );
    }
    debug_assert!(
        !bs.has_tile_hist(),
        "tile_hist only supported on max_ring <= 7 standalone counters"
    );
    record_bs_tile_inner::<WRITE_NS_PN, false>(
        bs, blk0, blk1, rise, fall, nz_blocks, now, old_wf, new_wf, max_ring, out_ns, out_pn,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "tight single-band tile kernel monomorphized over optional forward tile_hist tracking"
)]
#[inline(never)]
fn record_bs_tile_inner<const WRITE_NS_PN: bool, const TRACK_TILE: bool>(
    bs: &mut super::counting_bs::BitSlicedBand,
    blk0: usize,
    blk1: usize,
    rise: &[u64],
    fall: &[u64],
    nz_blocks: Option<u64>,
    now: FrameNumber,
    old_wf: FrameNumber,
    new_wf: FrameNumber,
    max_ring: usize,
    out_ns: &mut [u64],
    out_pn: &mut [u64],
) -> ([i32; 11], u64, u16) {
    let n = blk1 - blk0;
    if n == 0 {
        return ([0; 11], 0, 0);
    }
    let rise = &rise[..n];
    let fall = &fall[..n];
    let (out_ns, out_pn) = if WRITE_NS_PN {
        (&mut out_ns[..n], &mut out_pn[..n])
    } else {
        (&mut out_ns[..0], &mut out_pn[..0])
    };
    let single_exp = new_wf == old_wf + 1;
    let any_exp = new_wf > old_wf;
    let multi_exp = any_exp && !single_exp;
    let all_levels = bs_all_levels_mask(max_ring);
    let mut acc = super::counting_bs::BsDeltaAcc::default();
    let mut newest_mask = 0_u16;

    if multi_exp {
        for t_blk in 0..n {
            let blk = blk0 + t_blk;
            let rw = rise[t_blk];
            let fw = fall[t_blk];
            let (ns, pn) =
                bs.record_block_acc(blk, rw, fw, now, old_wf, new_wf, max_ring, &mut acc);
            if WRITE_NS_PN {
                out_ns[t_blk] = ns;
                out_pn[t_blk] = pn;
            }
            if ns != 0 && newest_mask != all_levels {
                newest_mask |= bs_active_levels_mask(&bs.core[blk].cnt, max_ring);
            }
        }
    } else {
        let tb = bs.tile_blocks;
        let tbw = bs.tile_bmp_words;
        let tile0 = bs.tile_of(blk0);
        let tile1 = bs.tile_of(blk1 - 1);
        let mut em = bs.ensure_tile_epoch(tile0, now, new_wf);
        let old_slot = (old_wf as usize) & super::counting_bs::BS_RING_MASK;
        let has_old_slot = single_exp && bs.slot_frame[old_slot] == old_wf;
        // Sparse-write contract: consumers (`tier.rs`) read `out_ns[b]` / `out_pn[b]` only for
        // blocks `b` in `tr_mask` (`(rise[b] | fall[b]) != 0`), each written unconditionally below.
        for tile in tile0..=tile1 {
            if tile != tile0 {
                em = em.with_tile(tile, tb, tbw);
            }
            let tile_blk0 = tile * tb;
            let sub_blk0 = blk0.max(tile_blk0);
            let sub_blk1 = blk1.min(tile_blk0 + tb);
            let old_ring_base = (tile * super::counting_bs::BS_RING_W + old_slot) * tb;
            let mut sub_off = 0_usize;
            let sub_len = sub_blk1 - sub_blk0;
            while sub_off < sub_len {
                let chunk_n = (sub_len - sub_off).min(64);
                let chunk_blk0 = sub_blk0 + sub_off;
                let local0 = chunk_blk0 - tile_blk0;
                let slice_off = chunk_blk0 - blk0;
                let old_exp_mask = if has_old_slot {
                    bs.tile_local_bitmap_u64(tile, old_slot, local0, chunk_n)
                } else {
                    0
                };
                let tr_mask = if slice_off == 0
                    && chunk_n == n
                    && let Some(nz) = nz_blocks
                {
                    #[cfg(debug_assertions)]
                    {
                        let mut chk = 0_u64;
                        for i in 0..chunk_n {
                            chk |= u64::from((rise[i] | fall[i]) != 0) << i;
                        }
                        debug_assert_eq!(nz, chk, "record_bs_tile nz_blocks mismatch");
                    }
                    nz
                } else {
                    let mut m = 0_u64;
                    for i in 0..chunk_n {
                        m |= u64::from((rise[slice_off + i] | fall[slice_off + i]) != 0) << i;
                    }
                    m
                };
                let mut pure_exp = old_exp_mask & !tr_mask;
                while pure_exp != 0 {
                    let i = pure_exp.trailing_zeros() as usize;
                    pure_exp &= pure_exp - 1;
                    let exp = bs.start_ring[old_ring_base + local0 + i];
                    if exp != 0 {
                        bs.dec_block_exp_acc_t::<TRACK_TILE>(
                            chunk_blk0 + i,
                            exp,
                            max_ring,
                            &mut acc,
                        );
                    }
                }
                if tr_mask != 0 {
                    let exp_in_tr = old_exp_mask & tr_mask;
                    let now_base = em.now_ring_base + local0;
                    let old_base = old_ring_base + local0;
                    let mut start_ring = core::mem::take(&mut bs.start_ring);
                    let (old_ring, now_ring): (&[u64], &mut [u64]) = if exp_in_tr == 0 {
                        (&[], &mut start_ring[now_base..now_base + chunk_n])
                    } else if old_base < now_base {
                        let (lo, hi) = start_ring.split_at_mut(now_base);
                        (&lo[old_base..old_base + chunk_n], &mut hi[..chunk_n])
                    } else if old_base > now_base {
                        let (lo, hi) = start_ring.split_at_mut(old_base);
                        (&hi[..chunk_n], &mut lo[now_base..now_base + chunk_n])
                    } else {
                        (&[], &mut start_ring[now_base..now_base + chunk_n])
                    };
                    let mut new_bmp = 0_u64;
                    let mut tr = tr_mask;
                    while tr != 0 {
                        let i = tr.trailing_zeros() as usize;
                        tr &= tr - 1;
                        let t_blk = slice_off + i;
                        let blk = chunk_blk0 + i;
                        let rw = rise[t_blk];
                        let fw = fall[t_blk];
                        let exp = if (exp_in_tr & (1_u64 << i)) != 0 {
                            if old_ring.is_empty() {
                                now_ring[i]
                            } else {
                                old_ring[i]
                            }
                        } else {
                            0
                        };
                        let (ns, pn, may_be_ge6) = bs
                            .record_block_tile_no_store_acc_t::<TRACK_TILE>(
                                blk, rw, fw, exp, now, &em, max_ring, &mut acc,
                            );
                        if ns != 0 {
                            now_ring[i] = ns;
                            new_bmp |= 1_u64 << i;
                            if may_be_ge6 && newest_mask != all_levels {
                                newest_mask |= bs_active_levels_mask(&bs.core[blk].cnt, max_ring);
                            }
                        }
                        if WRITE_NS_PN {
                            out_ns[t_blk] = ns;
                            out_pn[t_blk] = pn;
                        }
                    }
                    bs.start_ring = start_ring;
                    if new_bmp != 0 {
                        bs.commit_tile_starts_bmp(now, &em, local0, new_bmp);
                    }
                }
                sub_off += chunk_n;
            }
        }
    }

    let (delta, paused_total) = acc.flush();
    (delta, paused_total, newest_mask)
}

#[expect(
    clippy::too_many_arguments,
    reason = "dispatches optional (out_ns, out_pn) forwarding into record_bs_tile"
)]
#[inline]
fn record_bs_tile_opt_ns_pn(
    bs: &mut super::counting_bs::BitSlicedBand,
    blk0: usize,
    blk1: usize,
    rise: &[u64],
    fall: &[u64],
    nz_blocks: Option<u64>,
    now: FrameNumber,
    old_wf: FrameNumber,
    new_wf: FrameNumber,
    max_ring: usize,
    out_ns_pn: Option<(&mut [u64], &mut [u64])>,
) -> ([i32; 11], u64, u16) {
    let n = blk1 - blk0;
    match out_ns_pn {
        Some((out_ns, out_pn)) if out_ns.len() >= n && out_pn.len() >= n => record_bs_tile::<true>(
            bs, blk0, blk1, rise, fall, nz_blocks, now, old_wf, new_wf, max_ring, out_ns, out_pn,
        ),
        Some((out_ns, out_pn)) => {
            let mut tmp_ns = vec![0_u64; n];
            let mut tmp_pn = vec![0_u64; n];
            let res = record_bs_tile::<true>(
                bs,
                blk0,
                blk1,
                rise,
                fall,
                nz_blocks,
                now,
                old_wf,
                new_wf,
                max_ring,
                &mut tmp_ns,
                &mut tmp_pn,
            );
            let k = out_ns.len().min(n);
            out_ns[..k].copy_from_slice(&tmp_ns[..k]);
            let kp = out_pn.len().min(n);
            out_pn[..kp].copy_from_slice(&tmp_pn[..kp]);
            res
        }
        None => record_bs_tile::<false>(
            bs,
            blk0,
            blk1,
            rise,
            fall,
            nz_blocks,
            now,
            old_wf,
            new_wf,
            max_ring,
            &mut [],
            &mut [],
        ),
    }
}

/// Out-of-line 1-word `u64` bitmap mixed attached/detached twin-pair kernel so
/// `record_twin_pair_bits_bs` stays tiny in L1I and skips empty blocks in 0 instructions.
/// Dispatches rare `multi_exp` / `n > 64` / cross-tile calls to [`record_twin_pair_mixed_bs_slow`].
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "1-word u64 bitmap mixed attached/detached bit-sliced twin-pair kernel"
)]
#[inline(never)]
fn record_twin_pair_mixed_bs(
    parent: &mut super::counting_bs::BitSlicedBand,
    child: &mut super::counting_bs::BitSlicedBand,
    detached: &mut [u64],
    blk0: usize,
    blk1: usize,
    p_ring: usize,
    c_ring: usize,
    parent_rise: &[u64],
    parent_fall: &[u64],
    parent_any: bool,
    parent_nz_blocks: Option<u64>,
    c_rise: &[u64],
    c_fall: &[u64],
    child_any: bool,
    child_nz_blocks: Option<u64>,
    known_same_inputs: bool,
    now: FrameNumber,
    old_wf: FrameNumber,
    new_wf: FrameNumber,
    copy_to: FrameNumber,
    mut out_child_ns_pn: Option<(&mut [u64], &mut [u64])>,
) -> ([i32; 11], u64, u16, [i32; 11], u64, u16, bool) {
    let n = blk1 - blk0;
    let multi_exp = new_wf > old_wf && new_wf != old_wf + 1;
    let tb = parent.tile_blocks;
    let single_tile = n > 0
        && n <= 64
        && tb == child.tile_blocks
        && parent.tile_of(blk0) == parent.tile_of(blk1 - 1);
    if multi_exp || !single_tile {
        return record_twin_pair_mixed_bs_slow(
            parent,
            child,
            detached,
            blk0,
            blk1,
            p_ring,
            c_ring,
            parent_rise,
            parent_fall,
            parent_any,
            c_rise,
            c_fall,
            child_any,
            now,
            old_wf,
            new_wf,
            copy_to,
            multi_exp,
            out_child_ns_pn,
        );
    }

    let (tile, local0) = parent.tile_pos(blk0);
    let copy_from = now
        .saturating_sub(super::counting_bs::BS_RING_W as u32 - 1)
        .max(1);
    let single_exp = new_wf == old_wf + 1;
    let old_slot = (old_wf as usize) & super::counting_bs::BS_RING_MASK;
    let p_has_old_slot = single_exp && parent.slot_frame[old_slot] == old_wf;
    let mut c_has_old_slot = single_exp && child.slot_frame[old_slot] == old_wf;
    let old_ring_base = (tile * super::counting_bs::BS_RING_W + old_slot) * tb;

    let mut det_mask = tile_bitmap_u64(detached, blk0, n);
    let p_tr_mask = if !parent_any {
        0
    } else if let Some(nz) = parent_nz_blocks {
        #[cfg(debug_assertions)]
        {
            let mut chk = 0_u64;
            for i in 0..n {
                chk |= u64::from((parent_rise[i] | parent_fall[i]) != 0) << i;
            }
            debug_assert_eq!(nz, chk, "mixed parent nz_blocks mismatch");
        }
        nz
    } else {
        let mut m = 0_u64;
        for i in 0..n {
            m |= u64::from((parent_rise[i] | parent_fall[i]) != 0) << i;
        }
        m
    };
    let c_tr_mask = if !child_any {
        0
    } else if let Some(nz) = child_nz_blocks {
        #[cfg(debug_assertions)]
        {
            let mut chk = 0_u64;
            for i in 0..n {
                chk |= u64::from((c_rise[i] | c_fall[i]) != 0) << i;
            }
            debug_assert_eq!(nz, chk, "mixed child nz_blocks mismatch");
        }
        nz
    } else {
        let mut m = 0_u64;
        for i in 0..n {
            m |= u64::from((c_rise[i] | c_fall[i]) != 0) << i;
        }
        m
    };

    // 1. Detach any attached block where parent and child transitions differ BEFORE mutating parent.
    let mut any_newly_detached = false;
    let mut newly_det_cand = if known_same_inputs {
        0
    } else {
        (p_tr_mask | c_tr_mask) & !det_mask
    };
    while newly_det_cand != 0 {
        let i = newly_det_cand.trailing_zeros() as usize;
        newly_det_cand &= newly_det_cand - 1;
        let pr = if parent_any { parent_rise[i] } else { 0 };
        let pf = if parent_any { parent_fall[i] } else { 0 };
        let cr = if child_any { c_rise[i] } else { 0 };
        let cf = if child_any { c_fall[i] } else { 0 };
        if cr != pr || cf != pf {
            let blk = blk0 + i;
            child.copy_block_from(parent, blk, copy_from, copy_to);
            c_has_old_slot = single_exp && child.slot_frame[old_slot] == old_wf;
            detached[blk >> 6] |= 1_u64 << (blk & 63);
            det_mask |= 1_u64 << i;
            any_newly_detached = true;
        }
    }

    // 2. Read single-word expiry bitmaps (AFTER newly detached blocks were copied to `child`).
    let p_exp_mask = if p_has_old_slot {
        parent.tile_local_bitmap_u64(tile, old_slot, local0, n)
    } else {
        0
    };
    let c_exp_mask = if c_has_old_slot {
        child.tile_local_bitmap_u64(tile, old_slot, local0, n)
    } else {
        0
    };
    // Sparse-write contract: after step 1 detaches every originally-shared block where parent and
    // child differ, `shared_tr | c_det_tr == c_tr_mask`, so every active child block
    // `(c_rise[b] | c_fall[b]) != 0` is written unconditionally by `run_bs_masked_tr::<true>`.

    let n_mask = if n == 64 { !0_u64 } else { (1_u64 << n) - 1 };
    let shared_mask = !det_mask & n_mask;
    let mut shared_pure_exp = shared_mask & p_exp_mask & !p_tr_mask;
    let shared_tr = shared_mask & p_tr_mask;
    let mut p_det_pure_exp = det_mask & p_exp_mask & !p_tr_mask;
    let p_det_tr = det_mask & p_tr_mask;
    let mut c_det_pure_exp = det_mask & c_exp_mask & !c_tr_mask;
    let c_det_tr = det_mask & c_tr_mask;

    let any_shared = (shared_pure_exp | shared_tr) != 0;
    let any_parent_det = (p_det_pure_exp | p_det_tr) != 0;
    let any_child_det = (c_det_pure_exp | c_det_tr) != 0;

    let mut p_delta = [0_i32; 11];
    let mut p_paused = 0_u64;
    let mut p_newest = 0_u16;
    let mut c_delta = [0_i32; 11];
    let mut c_paused = 0_u64;
    let mut c_newest = 0_u16;

    let p_em = if (shared_tr | p_det_tr) != 0 {
        Some(parent.ensure_tile_epoch(tile, now, new_wf))
    } else {
        None
    };

    let shared_ring = p_ring.max(c_ring);
    if any_shared {
        let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
        let mut shared_newest = 0_u16;
        while shared_pure_exp != 0 {
            let i = shared_pure_exp.trailing_zeros() as usize;
            shared_pure_exp &= shared_pure_exp - 1;
            let exp = parent.start_ring[old_ring_base + local0 + i];
            if exp != 0 {
                parent.dec_block_exp_acc(blk0 + i, exp, shared_ring, &mut shared_acc);
            }
        }
        if shared_tr != 0 {
            let em = p_em.as_ref().expect("p_em initialized when shared_tr != 0");
            if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut() {
                run_bs_masked_tr::<true>(
                    parent,
                    blk0,
                    local0,
                    old_ring_base,
                    shared_tr,
                    p_exp_mask,
                    parent_rise,
                    parent_fall,
                    now,
                    em,
                    shared_ring,
                    &mut shared_acc,
                    &mut shared_newest,
                    out_ns,
                    out_pn,
                );
            } else {
                run_bs_masked_tr::<false>(
                    parent,
                    blk0,
                    local0,
                    old_ring_base,
                    shared_tr,
                    p_exp_mask,
                    parent_rise,
                    parent_fall,
                    now,
                    em,
                    shared_ring,
                    &mut shared_acc,
                    &mut shared_newest,
                    &mut [],
                    &mut [],
                );
            }
        }
        let (shared_delta, shared_paused) = shared_acc.flush();
        if shared_newest != 0
            || shared_paused != 0
            || shared_delta[..shared_ring.min(11)].iter().any(|&d| d != 0)
        {
            for p in 0..p_ring {
                p_delta[p] += shared_delta[p];
            }
            p_paused = p_paused.saturating_add(shared_paused);
            p_newest |= shared_newest;
            for p in 0..c_ring {
                c_delta[p] += shared_delta[p];
            }
            c_paused = c_paused.saturating_add(shared_paused);
            c_newest |= shared_newest;
        }
    }

    if any_parent_det {
        let mut p_acc = super::counting_bs::BsDeltaAcc::ZERO;
        while p_det_pure_exp != 0 {
            let i = p_det_pure_exp.trailing_zeros() as usize;
            p_det_pure_exp &= p_det_pure_exp - 1;
            let exp = parent.start_ring[old_ring_base + local0 + i];
            if exp != 0 {
                parent.dec_block_exp_acc(blk0 + i, exp, p_ring, &mut p_acc);
            }
        }
        if p_det_tr != 0 {
            let em = p_em.as_ref().expect("p_em initialized when p_det_tr != 0");
            run_bs_masked_tr::<false>(
                parent,
                blk0,
                local0,
                old_ring_base,
                p_det_tr,
                p_exp_mask,
                parent_rise,
                parent_fall,
                now,
                em,
                p_ring,
                &mut p_acc,
                &mut p_newest,
                &mut [],
                &mut [],
            );
        }
        p_acc.flush_into(&mut p_delta, &mut p_paused);
    }

    let c_em = if c_det_tr != 0 || any_newly_detached {
        Some(child.ensure_tile_epoch(tile, now, new_wf))
    } else {
        None
    };

    if any_child_det {
        let mut c_acc = super::counting_bs::BsDeltaAcc::ZERO;
        while c_det_pure_exp != 0 {
            let i = c_det_pure_exp.trailing_zeros() as usize;
            c_det_pure_exp &= c_det_pure_exp - 1;
            let exp = child.start_ring[old_ring_base + local0 + i];
            if exp != 0 {
                child.dec_block_exp_acc(blk0 + i, exp, c_ring, &mut c_acc);
            }
        }
        if c_det_tr != 0 {
            let em = c_em.as_ref().expect("c_em initialized when c_det_tr != 0");
            if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut() {
                run_bs_masked_tr::<true>(
                    child,
                    blk0,
                    local0,
                    old_ring_base,
                    c_det_tr,
                    c_exp_mask,
                    c_rise,
                    c_fall,
                    now,
                    em,
                    c_ring,
                    &mut c_acc,
                    &mut c_newest,
                    out_ns,
                    out_pn,
                );
            } else {
                run_bs_masked_tr::<false>(
                    child,
                    blk0,
                    local0,
                    old_ring_base,
                    c_det_tr,
                    c_exp_mask,
                    c_rise,
                    c_fall,
                    now,
                    em,
                    c_ring,
                    &mut c_acc,
                    &mut c_newest,
                    &mut [],
                    &mut [],
                );
            }
        }
        c_acc.flush_into(&mut c_delta, &mut c_paused);
    }

    (
        p_delta,
        p_paused,
        p_newest,
        c_delta,
        c_paused,
        c_newest,
        any_newly_detached,
    )
}

#[cold]
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::if_not_else,
    reason = "cold fallback for multi-expiry, wide (>64-block), or cross-tile mixed twin-pair recording"
)]
fn record_twin_pair_mixed_bs_slow(
    parent: &mut super::counting_bs::BitSlicedBand,
    child: &mut super::counting_bs::BitSlicedBand,
    detached: &mut [u64],
    blk0: usize,
    blk1: usize,
    p_ring: usize,
    c_ring: usize,
    parent_rise: &[u64],
    parent_fall: &[u64],
    parent_any: bool,
    c_rise: &[u64],
    c_fall: &[u64],
    child_any: bool,
    now: FrameNumber,
    old_wf: FrameNumber,
    new_wf: FrameNumber,
    copy_to: FrameNumber,
    multi_exp: bool,
    mut out_child_ns_pn: Option<(&mut [u64], &mut [u64])>,
) -> ([i32; 11], u64, u16, [i32; 11], u64, u16, bool) {
    let n = blk1 - blk0;
    let p_em = parent.ensure_band_epoch(now, new_wf);
    let mut c_em = child.ensure_band_epoch(now, new_wf);
    let copy_from = now
        .saturating_sub(super::counting_bs::BS_RING_W as u32 - 1)
        .max(1);
    let single_exp = !multi_exp && new_wf == old_wf + 1;
    let old_slot = (old_wf as usize) & super::counting_bs::BS_RING_MASK;
    let p_has_old_slot = single_exp && parent.slot_frame[old_slot] == old_wf;
    let mut c_has_old_slot = single_exp && child.slot_frame[old_slot] == old_wf;

    let shared_ring = p_ring.max(c_ring);
    let p_all_levels = bs_all_levels_mask(p_ring);
    let c_all_levels = bs_all_levels_mask(c_ring);
    let shared_all_levels = bs_all_levels_mask(shared_ring);
    let mut shared_acc = super::counting_bs::BsDeltaAcc::ZERO;
    let mut p_acc = super::counting_bs::BsDeltaAcc::ZERO;
    let mut c_acc = super::counting_bs::BsDeltaAcc::ZERO;
    let mut shared_newest = 0_u16;
    let mut p_newest = 0_u16;
    let mut c_newest = 0_u16;
    let mut any_newly_detached = false;

    for t_blk in 0..n {
        let blk = blk0 + t_blk;
        let bw = blk >> 6;
        let bbit = 1_u64 << (blk & 63);
        let pr = if parent_any { parent_rise[t_blk] } else { 0 };
        let pf = if parent_any { parent_fall[t_blk] } else { 0 };
        let p_tr = pr | pf;
        let mut det = (detached[bw] & bbit) != 0;
        if !det {
            let cr = if child_any { c_rise[t_blk] } else { 0 };
            let cf = if child_any { c_fall[t_blk] } else { 0 };
            if cr != pr || cf != pf {
                child.copy_block_from(parent, blk, copy_from, copy_to);
                c_em = child.ensure_band_epoch(now, new_wf);
                c_has_old_slot = single_exp && child.slot_frame[old_slot] == old_wf;
                detached[bw] |= bbit;
                any_newly_detached = true;
                det = true;
            }
        }
        let p_single_exp = if !multi_exp && p_has_old_slot {
            parent.starts_at(old_wf, blk)
        } else {
            0
        };
        if !det {
            if !multi_exp && p_tr == 0 && p_single_exp != 0 {
                parent.dec_block_exp_acc(blk, p_single_exp, shared_ring, &mut shared_acc);
                if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut()
                    && t_blk < out_ns.len()
                {
                    out_ns[t_blk] = 0;
                    out_pn[t_blk] = 0;
                }
            } else if multi_exp || p_tr != 0 {
                let (ns, pn) = if multi_exp {
                    parent.record_block_acc(
                        blk,
                        pr,
                        pf,
                        now,
                        old_wf,
                        new_wf,
                        shared_ring,
                        &mut shared_acc,
                    )
                } else {
                    parent.record_block_with_exp_em_acc(
                        blk,
                        pr,
                        pf,
                        p_single_exp,
                        now,
                        &p_em,
                        shared_ring,
                        &mut shared_acc,
                    )
                };
                if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut()
                    && t_blk < out_ns.len()
                {
                    out_ns[t_blk] = ns;
                    out_pn[t_blk] = pn;
                }
                if ns != 0 && shared_newest != shared_all_levels {
                    shared_newest |= bs_active_levels_mask(&parent.core[blk].cnt, shared_ring);
                }
            } else if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut()
                && t_blk < out_ns.len()
            {
                out_ns[t_blk] = 0;
                out_pn[t_blk] = 0;
            }
        } else {
            if !multi_exp && p_tr == 0 && p_single_exp != 0 {
                parent.dec_block_exp_acc(blk, p_single_exp, p_ring, &mut p_acc);
            } else if multi_exp || p_tr != 0 {
                let (ns, _pn) = if multi_exp {
                    parent.record_block_acc(blk, pr, pf, now, old_wf, new_wf, p_ring, &mut p_acc)
                } else {
                    parent.record_block_with_exp_em_acc(
                        blk,
                        pr,
                        pf,
                        p_single_exp,
                        now,
                        &p_em,
                        p_ring,
                        &mut p_acc,
                    )
                };
                if ns != 0 && p_newest != p_all_levels {
                    p_newest |= bs_active_levels_mask(&parent.core[blk].cnt, p_ring);
                }
            }
            let cr = if child_any { c_rise[t_blk] } else { 0 };
            let cf = if child_any { c_fall[t_blk] } else { 0 };
            let c_tr = cr | cf;
            let c_single_exp = if !multi_exp && c_has_old_slot {
                child.starts_at(old_wf, blk)
            } else {
                0
            };
            if !multi_exp && c_tr == 0 && c_single_exp != 0 {
                child.dec_block_exp_acc(blk, c_single_exp, c_ring, &mut c_acc);
                if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut()
                    && t_blk < out_ns.len()
                {
                    out_ns[t_blk] = 0;
                    out_pn[t_blk] = 0;
                }
            } else if multi_exp || c_tr != 0 {
                let (ns, pn) = if multi_exp {
                    child.record_block_acc(blk, cr, cf, now, old_wf, new_wf, c_ring, &mut c_acc)
                } else {
                    child.record_block_with_exp_em_acc(
                        blk,
                        cr,
                        cf,
                        c_single_exp,
                        now,
                        &c_em,
                        c_ring,
                        &mut c_acc,
                    )
                };
                if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut()
                    && t_blk < out_ns.len()
                {
                    out_ns[t_blk] = ns;
                    out_pn[t_blk] = pn;
                }
                if ns != 0 && c_newest != c_all_levels {
                    c_newest |= bs_active_levels_mask(&child.core[blk].cnt, c_ring);
                }
            } else if let Some((out_ns, out_pn)) = out_child_ns_pn.as_mut()
                && t_blk < out_ns.len()
            {
                out_ns[t_blk] = 0;
                out_pn[t_blk] = 0;
            }
        }
    }

    let (mut p_delta, mut p_paused) = p_acc.flush();
    let (mut c_delta, mut c_paused) = c_acc.flush();
    let (shared_delta, shared_paused) = shared_acc.flush();
    if shared_newest != 0
        || shared_paused != 0
        || shared_delta[..shared_ring.min(11)].iter().any(|&d| d != 0)
    {
        for p in 0..p_ring {
            p_delta[p] += shared_delta[p];
        }
        p_paused = p_paused.saturating_add(shared_paused);
        p_newest |= shared_newest;
        for p in 0..c_ring {
            c_delta[p] += shared_delta[p];
        }
        c_paused = c_paused.saturating_add(shared_paused);
        c_newest |= shared_newest;
    }
    (
        p_delta,
        p_paused,
        p_newest,
        c_delta,
        c_paused,
        c_newest,
        any_newly_detached,
    )
}

/// Returns bitmask of places `p in 5..max_ring` that currently have at least one active pixel
/// (`cnt >= p + 1`). `Recorded::newest` leaves places `0..5` out in BS mode, so nothing may
/// read them there (`apply_batch_frame_record` refreshes `band_newest` from `band_hist_total`).
#[inline(always)]
#[expect(clippy::inline_always, reason = "4-op bit-sliced check for cnt >= 6")]
fn bs_active_levels_mask(cnt: &[u64; 6], max_ring: usize) -> u16 {
    let hi = cnt[3] | cnt[4] | cnt[5];
    let c21 = cnt[2] & cnt[1];
    if (c21 | hi) == 0 {
        return 0;
    }
    let mut m = 1_u16 << 5;
    if ((c21 & cnt[0]) | hi) != 0 {
        m |= 1_u16 << 6;
    }
    if max_ring > 7 && hi != 0 {
        let c0 = cnt[0];
        let c1 = cnt[1];
        let c2 = cnt[2];
        m |= 1 << 7;
        let hi2 = cnt[4] | cnt[5];
        if (hi2 | (cnt[3] & (c0 | c1 | c2))) != 0 {
            m |= 1 << 8;
            if (hi2 | (cnt[3] & (c1 | c2))) != 0 {
                m |= 1 << 9;
                if (hi2 | (cnt[3] & (c2 | (c1 & c0)))) != 0 {
                    m |= 1 << 10;
                }
            }
        }
    }
    m
}

/// Register-compact context for [`record_packed_direct1_block64_spill`] so all
/// 6 arguments (including hidden `sret`) pass in x86-64 GPRs with zero stack spills.
struct BlockRecCtx<'a, const MAX_RING: usize> {
    now: FrameNumber,
    window_from: FrameNumber,
    live_mask: u32,
    span_u32: u32,
    blk_spill: bool,
    dep: &'a mut [[i32; 32]; MAX_RING],
}

/// Hot-path specialized 64-pixel packed direct=1 block update with spill buffer:
/// compile-time `weight = 1`, zero bounds checks (`[HeadSlot; 64]`, `[u16; 64]`,
/// `[[i32; 32]; MAX_RING]`), inline 4-instruction common `shift_spill`, and no `.ilog2()`.
#[inline(never)]
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::if_not_else,
    clippy::similar_names,
    clippy::needless_range_loop,
    reason = "hot 64-pixel direct-1 spill block recording kernel"
)]
fn record_packed_direct1_block64_spill<const MAX_RING: usize>(
    slots: &mut [HeadSlot; RING_BLOCK],
    spills: &mut [u16; RING_BLOCK],
    rise: u64,
    fall: u64,
    ctx: &mut BlockRecCtx<'_, MAX_RING>,
) -> (i32, u64, [FrameNumber; MAX_RING]) {
    let now = ctx.now;
    let window_from = ctx.window_from;
    let live_mask = ctx.live_mask;
    let span_u32 = ctx.span_u32;
    let mut blk_spill = ctx.blk_spill;
    let dep = &mut *ctx.dep;
    let now_shifted = now << Run::FLAG_BITS;
    let mut mask = rise | fall;
    let mut newest = [0_u32; MAX_RING];
    let mut inserts = 0_i32;
    let mut paused_starts = 0_u64;
    while mask != 0 {
        let offset = (mask.trailing_zeros() as usize) & 63;
        mask &= mask - 1;
        let falling = (((rise >> offset) as u32) & 1) ^ 1;
        let slot = &mut slots[offset];
        let old = slot.head;
        let raw = slot.last.0;
        let pause = old.0 != 0 && (old.0 & Run::FALLING_BIT) == falling;
        let age = now - old.frame();
        let active = old.frame() >= window_from;
        if pause && (active || last_transition(old, Run(raw)).frame() >= window_from) {
            if age >= 32 {
                if (raw & 1) != 0 {
                    let new_sp = compact_spill(raw);
                    spills[offset] = new_sp;
                    if new_sp != 0 {
                        blk_spill = true;
                    }
                }
                slot.last = Run(now << 1);
            } else {
                slot.last = Run((raw & !CONTINUED) | (age << 26));
            }
            continue;
        }
        if !blk_spill {
            if (raw & 1) != 0 && age < SPILL_LIMIT {
                let new_bits = ((u64::from(raw & SPILL_LOW_MASK).wrapping_shl(age) >> SPILL_BASE)
                    as u16)
                    & SPILL_STARTS;
                if new_bits != 0 {
                    let new_sp = if (raw & PAUSE) != 0 {
                        shift_spill_pause_slow(0, raw, age, new_bits)
                    } else {
                        new_bits
                    };
                    spills[offset] = new_sp;
                    blk_spill = true;
                }
            }
        } else {
            let old_sp = spills[offset];
            let new_sp = if (raw & 1) != 0 && age < SPILL_LIMIT {
                let full = (u64::from(old_sp & SPILL_STARTS) << SPILL_BASE)
                    | u64::from(raw & SPILL_LOW_MASK);
                let new_bits = ((full.wrapping_shl(age) >> SPILL_BASE) as u16) & SPILL_STARTS;
                if new_bits != 0 && ((old_sp & SPILL_PAUSE) != 0 || (raw & PAUSE) != 0) {
                    shift_spill_pause_slow(old_sp, raw, age, new_bits)
                } else {
                    new_bits
                }
            } else if old_sp != 0 {
                shift_spill_non_standard(old_sp, old, age)
            } else {
                0
            };
            if new_sp != old_sp {
                spills[offset] = new_sp;
            }
        }
        if pause {
            paused_starts += 1;
        }
        let run = Run(now_shifted | (u32::from(pause) << 1) | falling);
        let mut prior = 0_u32;
        let mut marked = pause;
        if active {
            prior = (raw << age) & live_mask;
            if raw & PAUSE != 0 {
                marked = (raw & STARTS) < (1_u32 << (span_u32 - age));
            }
        }
        *slot = HeadSlot {
            head: run,
            last: Run(1 | prior | if marked { PAUSE } else { 0 }),
        };
        inserts += 1;
        newest[0] = now;
        if prior == 0 {
            continue;
        }
        let first_age = prior.trailing_zeros();
        dep[0][first_age as usize & 31] += 1;
        newest[1] |= prior;
        prior &= prior.wrapping_sub(1);
        if prior == 0 {
            continue;
        }
        let second_age = prior.trailing_zeros();
        dep[1][second_age as usize & 31] += 1;
        newest[2] |= prior;
        prior &= prior.wrapping_sub(1);
        for rank in 2..MAX_RING {
            if prior == 0 {
                break;
            }
            let age = prior.trailing_zeros();
            dep[rank][age as usize & 31] += 1;
            let place = rank + 1;
            if place == MAX_RING {
                break;
            }
            newest[place] |= prior;
            prior &= prior - 1;
        }
    }
    ctx.blk_spill = blk_spill;
    for v in &mut newest[1..] {
        if *v == 0 {
            break;
        }
        *v = now - v.trailing_zeros();
    }
    (inserts, paused_starts, newest)
}

/// Like [`record_packed_direct1_block`], reading transition directions directly from
/// compact 64-pixel `(rise, fall)` words without loading `[Option<Direction>; 64]`.
#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "single-block packed direct=1 bitset update shared by parent and twin counters"
)]
fn record_packed_direct1_block_bits<const MAX_RING: usize>(
    heads: &mut [HeadSlot],
    spill: &mut [u16],
    spill_active: &mut [u8],
    uniform: &mut [bool],
    block_idx: usize,
    block_len: usize,
    rise: u64,
    fall: u64,
    now: FrameNumber,
    window_from: FrameNumber,
    live_mask: u32,
    span: usize,
    dep: &mut [[i32; 32]],
) -> (i32, u64, [FrameNumber; MAX_RING]) {
    let first = block_idx * RING_BLOCK;
    if block_len == RING_BLOCK
        && !spill.is_empty()
        && (!uniform[block_idx] || (rise != !0_u64 && fall != !0_u64))
    {
        let blk_spill = spill_active[block_idx] != 0;
        if uniform[block_idx] {
            let slot = heads[first];
            heads[first + 1..first + RING_BLOCK].fill(slot);
            if blk_spill {
                let sp = spill[first];
                spill[first + 1..first + RING_BLOCK].fill(sp);
            }
            uniform[block_idx] = false;
        }
        let slots: &mut [HeadSlot; RING_BLOCK] = (&mut heads[first..first + RING_BLOCK])
            .try_into()
            .expect("64-pixel block");
        let spills: &mut [u16; RING_BLOCK] = (&mut spill[first..first + RING_BLOCK])
            .try_into()
            .expect("64-pixel spill block");
        let dep_arr: &mut [[i32; 32]; MAX_RING] =
            (&mut dep[..MAX_RING]).try_into().expect("dep >= MAX_RING");
        let mut ctx = BlockRecCtx {
            now,
            window_from,
            live_mask,
            span_u32: u32::try_from(span).expect("span fits"),
            blk_spill,
            dep: dep_arr,
        };
        let res =
            record_packed_direct1_block64_spill::<MAX_RING>(slots, spills, rise, fall, &mut ctx);
        if ctx.blk_spill && spill_active[block_idx] == 0 {
            spill_active[block_idx] = 1;
        }
        return res;
    }
    record_packed_direct1_block_bits_general::<MAX_RING>(
        heads,
        spill,
        spill_active,
        uniform,
        block_idx,
        block_len,
        rise,
        fall,
        now,
        window_from,
        live_mask,
        span,
        dep,
    )
}

#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_sign_loss,
    clippy::needless_range_loop,
    reason = "general fallback for uniform-full, tail, and non-spill blocks"
)]
fn record_packed_direct1_block_bits_general<const MAX_RING: usize>(
    heads: &mut [HeadSlot],
    spill: &mut [u16],
    spill_active: &mut [u8],
    uniform: &mut [bool],
    block_idx: usize,
    block_len: usize,
    rise: u64,
    fall: u64,
    now: FrameNumber,
    window_from: FrameNumber,
    live_mask: u32,
    span: usize,
    dep: &mut [[i32; 32]],
) -> (i32, u64, [FrameNumber; MAX_RING]) {
    let first = block_idx * RING_BLOCK;
    let mut mask = rise | fall;
    let mut weight = 1_i32;
    let has_spill = !spill.is_empty();
    let mut blk_spill = has_spill && spill_active[block_idx] != 0;
    let full_mask = if block_len == RING_BLOCK {
        !0_u64
    } else {
        (1_u64 << block_len) - 1
    };
    if uniform[block_idx] {
        if rise == full_mask || fall == full_mask {
            mask = 1;
            weight = i32::try_from(block_len).expect("block fits");
        } else {
            let slot = heads[first];
            heads[first + 1..first + block_len].fill(slot);
            if blk_spill {
                let sp = spill[first];
                spill[first + 1..first + block_len].fill(sp);
            }
            uniform[block_idx] = false;
        }
    }
    let mut newest = [0_u32; MAX_RING];
    let mut inserts = 0_i32;
    let mut paused_starts = 0_u64;
    let span_u32 = u32::try_from(span).expect("span fits");
    let slots = &mut heads[first..first + block_len];
    let spills = if has_spill {
        &mut spill[first..first + block_len]
    } else {
        &mut [][..]
    };
    while mask != 0 {
        let offset = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let direction = if (rise >> offset) & 1 != 0 {
            Direction::Rising
        } else {
            Direction::Falling
        };
        let slot = &mut slots[offset];
        let old = slot.head;
        let raw = slot.last.0;
        let pause = old.has_direction(direction);
        let age = now - old.frame();
        let active = old.frame() >= window_from;
        if pause && (active || last_transition(old, Run(raw)).frame() >= window_from) {
            if age >= 32 {
                if has_spill && (raw & 1) != 0 {
                    let new_sp = compact_spill(raw);
                    spills[offset] = new_sp;
                    if new_sp != 0 {
                        blk_spill = true;
                    }
                }
                slot.last = Run(now << 1);
            } else {
                slot.last = Run((raw & !CONTINUED) | (age << 26));
            }
            continue;
        }
        if has_spill {
            if blk_spill {
                let new_sp = shift_spill(spills[offset], old, raw, age);
                if new_sp != spills[offset] {
                    spills[offset] = new_sp;
                }
            } else {
                let new_sp = shift_spill_from_zero(old, raw, age);
                if new_sp != 0 {
                    spills[offset] = new_sp;
                    blk_spill = true;
                }
            }
        }
        if pause {
            paused_starts += weight as u64;
        }
        let run = Run::packed(now, direction, pause);
        let mut prior = 0_u32;
        let mut marked = pause;
        if active {
            prior = (raw << age) & live_mask;
            if raw & PAUSE != 0 {
                marked = (raw & STARTS).ilog2() + age < span_u32;
            }
        }
        *slot = HeadSlot {
            head: run,
            last: Run(1 | prior | if marked { PAUSE } else { 0 }),
        };
        inserts += weight;
        newest[0] = now;
        if prior == 0 {
            continue;
        }
        let first_age = prior.trailing_zeros();
        dep[0][first_age as usize & 31] += weight;
        newest[1] |= prior;
        prior &= prior.wrapping_sub(1);
        if prior == 0 {
            continue;
        }
        let second_age = prior.trailing_zeros();
        dep[1][second_age as usize & 31] += weight;
        newest[2] |= prior;
        prior &= prior.wrapping_sub(1);
        for rank in 2..MAX_RING {
            if prior == 0 {
                break;
            }
            let age = prior.trailing_zeros();
            dep[rank][age as usize & 31] += weight;
            let place = rank + 1;
            if place == MAX_RING {
                break;
            }
            newest[place] |= prior;
            prior &= prior - 1;
        }
    }
    if blk_spill && spill_active[block_idx] == 0 {
        spill_active[block_idx] = 1;
    }
    for v in &mut newest[1..] {
        if *v == 0 {
            break;
        }
        *v = now - v.trailing_zeros();
    }
    (inserts, paused_starts, newest)
}

impl RingBand<'_, '_> {
    fn fill_uniform_block(&mut self, first: usize, len: usize) {
        let rest = first + 1..first + len;
        let slot = self.heads[first];
        self.heads[rest.clone()].fill(slot);
        if !self.spill.is_empty() && self.spill_active[first / RING_BLOCK] != 0 {
            let sp = self.spill[first];
            self.spill[rest.clone()].fill(sp);
        }
        for place in self.places.as_slice_mut() {
            if place.is_empty() {
                continue;
            }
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
}

/// Records one 64-pixel block into a packed `direct == 1` `heads`/`uniform` slice, calling
/// `on_departure(rank, age, weight)` for each shifted run up to `MAX_RING`.
#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::cast_sign_loss,
    reason = "single-block packed direct=1 update shared by parent and twin counters"
)]
fn record_packed_direct1_block<const MAX_RING: usize>(
    heads: &mut [HeadSlot],
    spill: &mut [u16],
    spill_active: &mut [u8],
    uniform: &mut [bool],
    block_idx: usize,
    block: &[Option<Direction>],
    mut mask: u64,
    now: FrameNumber,
    window_from: FrameNumber,
    live_mask: u32,
    span: usize,
    mut on_departure: impl FnMut(usize, usize, i32),
) -> (i32, u64, [FrameNumber; MAX_RING]) {
    let first = block_idx * RING_BLOCK;
    let mut weight = 1_i32;
    let has_spill = !spill.is_empty();
    let mut blk_spill = has_spill && spill_active[block_idx] != 0;
    if uniform[block_idx] {
        let full_mask = if block.len() == RING_BLOCK {
            !0_u64
        } else {
            (1_u64 << block.len()) - 1
        };
        if mask == full_mask && block.iter().all(|&d| d == block[0]) {
            mask = 1;
            weight = i32::try_from(block.len()).expect("block fits");
        } else {
            let slot = heads[first];
            heads[first + 1..first + block.len()].fill(slot);
            if blk_spill {
                let sp = spill[first];
                spill[first + 1..first + block.len()].fill(sp);
            }
            uniform[block_idx] = false;
        }
    }
    let mut newest = [0_u32; MAX_RING];
    let mut inserts = 0_i32;
    let mut paused_starts = 0_u64;
    let slots = &mut heads[first..first + block.len()];
    let spills = if has_spill {
        &mut spill[first..first + block.len()]
    } else {
        &mut [][..]
    };
    while mask != 0 {
        let offset = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let direction = block[offset].expect("mask bit set for Some transition");
        let slot = &mut slots[offset];
        let old = slot.head;
        let raw = slot.last.0;
        let pause = old.has_direction(direction);
        let age = now - old.frame();
        let active = old.frame() >= window_from;
        if pause && (active || last_transition(old, Run(raw)).frame() >= window_from) {
            if age >= 32 {
                if has_spill && (raw & 1) != 0 {
                    spills[offset] = compact_spill(raw);
                    blk_spill = true;
                }
                slot.last = Run(now << 1);
            } else {
                slot.last = Run((raw & !CONTINUED) | (age << 26));
            }
            continue;
        }
        if has_spill {
            if blk_spill {
                let new_sp = shift_spill(spills[offset], old, raw, age);
                if new_sp != spills[offset] {
                    spills[offset] = new_sp;
                }
            } else {
                let new_sp = shift_spill_from_zero(old, raw, age);
                if new_sp != 0 {
                    spills[offset] = new_sp;
                    blk_spill = true;
                }
            }
        }
        if pause {
            paused_starts += weight as u64;
        }
        let run = Run::packed(now, direction, pause);
        let mut prior = 0_u32;
        let mut marked = pause;
        if active {
            prior = (raw << age) & live_mask;
            if raw & PAUSE != 0 {
                marked = (raw & STARTS).ilog2() + age < u32::try_from(span).expect("span fits");
            }
        }
        *slot = HeadSlot {
            head: run,
            last: Run(1 | prior | if marked { PAUSE } else { 0 }),
        };
        inserts += weight;
        newest[0] = now;
        if prior == 0 {
            continue;
        }
        let first_age = prior.trailing_zeros();
        on_departure(0, first_age as usize, weight);
        newest[1] |= prior;
        prior &= prior.wrapping_sub(1);
        if prior == 0 {
            continue;
        }
        let second_age = prior.trailing_zeros();
        on_departure(1, second_age as usize, weight);
        newest[2] |= prior;
        prior &= prior.wrapping_sub(1);
        for rank in 2..MAX_RING {
            if prior == 0 {
                break;
            }
            let age = prior.trailing_zeros();
            on_departure(rank, age as usize & 31, weight);
            let place = rank + 1;
            if place == MAX_RING {
                break;
            }
            newest[place] |= prior;
            prior &= prior - 1;
        }
    }
    if blk_spill && spill_active[block_idx] == 0 {
        spill_active[block_idx] = 1;
    }
    for v in &mut newest[1..] {
        if *v == 0 {
            break;
        }
        *v = now - v.trailing_zeros();
    }
    (inserts, paused_starts, newest)
}

impl RingBand<'_, '_> {
    // One departure from rank k also accounts for the arrival at k + 1.
    // Index by age in a fixed 32-frame array so the hot loop has no span stride.
    #[expect(
        clippy::too_many_lines,
        reason = "single hot loop for packed rings and their departure histograms"
    )]
    fn record_packed<const N: usize, const DIRECT: u32>(
        &mut self,
        now: FrameNumber,
        window_from: FrameNumber,
        edge_frames: Option<u32>,
        span: usize,
    ) -> Recorded {
        let direct = if DIRECT != 0 { DIRECT } else { self.direct };
        let mut departures = [[0_i32; 32]; N];
        let mut inserts = 0_i32;
        let mut recorded = Recorded {
            merged: false,
            after_a_pause: false,
            paused_starts: 0,
            newest: RingNewest::zeroes(N),
            hist_delta: Vec::new(),
            bs_delta: None,
        };
        let live_mask = (1_u32 << span) - 1;
        let blocks = core::mem::take(&mut self.block_newest);
        let num_blocks = self.uniform.len();
        let tr_masks = self.tr_masks;
        for (index, block) in self.transitions.chunks(RING_BLOCK).enumerate() {
            let mut mask = if let Some(masks) = tr_masks {
                let m = masks[index];
                if m == 0 {
                    continue;
                }
                m
            } else if let Ok(array) = <&[Option<Direction>; 64]>::try_from(block) {
                if *array == [None; 64] {
                    continue;
                }
                let flags = array.map(|event| u8::from(event.is_some()));
                super::detection::pack_flags_64(&flags, 64)
            } else {
                let m = super::mask_of(block, Option::is_some);
                if m == 0 {
                    continue;
                }
                m
            };
            let first = index * RING_BLOCK;
            let mut weight = 1;
            if self.uniform[index] {
                if mask.count_ones() as usize == block.len() && block.iter().all(|&d| d == block[0])
                {
                    mask = 1;
                    weight = i32::try_from(block.len()).expect("block fits");
                } else {
                    self.fill_uniform_block(first, block.len());
                    self.uniform[index] = false;
                }
            }
            let mut newest = [0_u32; N];
            let range = first..first + block.len();
            let [_, rest @ ..] = self.places.as_slice_mut() else {
                unreachable!()
            };
            let slots = &mut self.heads[range.clone()];
            let has_spill = DIRECT == 1 && !self.spill.is_empty();
            let mut blk_spill = has_spill && self.spill_active[index] != 0;
            let spills = if has_spill {
                &mut self.spill[range]
            } else {
                &mut [][..]
            };

            while mask != 0 {
                let offset = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let direction = block[offset].expect("mask bit set for Some transition");
                let slot = &mut slots[offset];
                let old = slot.head;
                let raw = slot.last.0;
                let pause = old.has_direction(direction);
                let age = now - old.frame();
                let active = old.frame() >= window_from;
                if pause && (active || last_transition(old, Run(raw)).frame() >= window_from) {
                    if age >= 32 {
                        if has_spill && (raw & 1) != 0 {
                            spills[offset] = compact_spill(raw);
                            blk_spill = true;
                        }
                        slot.last = Run(now << 1);
                    } else {
                        slot.last = Run((raw & !CONTINUED) | (age << 26));
                    }
                    continue;
                }
                if has_spill {
                    if blk_spill {
                        let new_sp = shift_spill(spills[offset], old, raw, age);
                        if new_sp != spills[offset] {
                            spills[offset] = new_sp;
                        }
                    } else {
                        let new_sp = shift_spill_from_zero(old, raw, age);
                        if new_sp != 0 {
                            spills[offset] = new_sp;
                            blk_spill = true;
                        }
                    }
                }
                if pause {
                    recorded.after_a_pause = true;
                    recorded.paused_starts = recorded
                        .paused_starts
                        .saturating_add(u64::from(weight.cast_unsigned()));
                }
                let run = Run::packed(now, direction, pause);
                let mut prior = 0_u32;
                let mut marked = pause;
                if active {
                    prior = (raw << age) & live_mask;
                    if raw & PAUSE != 0 {
                        marked =
                            (raw & STARTS).ilog2() + age < u32::try_from(span).expect("span fits");
                    }
                }
                *slot = HeadSlot {
                    head: run,
                    last: Run(1 | prior | if marked { PAUSE } else { 0 }),
                };
                inserts += weight;
                newest[0] = now;
                if prior == 0 {
                    continue;
                }
                let first_age = prior.trailing_zeros();
                departures[0][first_age as usize] += weight;
                newest[1] |= prior;
                prior &= prior.wrapping_sub(1);
                if direct & 2 != 0 {
                    let flag = marked && prior == 0;
                    rest[0][first + offset] =
                        Run(((now - first_age) << 2) | ((run.0 & 1) ^ 1) | (u32::from(flag) << 1));
                }
                if prior == 0 {
                    continue;
                }
                let second_age = prior.trailing_zeros();
                departures[1][second_age as usize] += weight;
                newest[2] |= prior;
                prior &= prior.wrapping_sub(1);
                if direct & 4 != 0 || edge_frames.is_some() {
                    let flag = marked && prior == 0;
                    let second =
                        Run(((now - second_age) << 2) | (run.0 & 1) | (u32::from(flag) << 1));
                    if direct & 4 != 0 {
                        rest[1][first + offset] = second;
                    }
                    if edge_frames.is_some_and(|frames| second_age < frames) {
                        self.close.as_deref_mut().expect("edge tracking")[first + offset]
                            [direction.index()] = second;
                    }
                }

                for (rank, row) in departures.iter_mut().enumerate().skip(2) {
                    if prior == 0 {
                        break;
                    }
                    let age = prior.trailing_zeros();
                    row[age as usize & 31] += weight;
                    let place = rank + 1;
                    if place == N {
                        break;
                    }
                    newest[place] |= prior;
                    prior &= prior - 1;
                    if direct & (1 << place) != 0 {
                        let flag = marked && prior == 0;
                        let dir = (run.0 & 1) ^ u32::from(!place.is_multiple_of(2));
                        rest[place - 1][first + offset] =
                            Run(((now - age) << 2) | dir | (u32::from(flag) << 1));
                    }
                }
            }
            if blk_spill && self.spill_active[index] == 0 {
                self.spill_active[index] = 1;
            }
            for v in &mut newest[1..] {
                if *v == 0 {
                    break;
                }
                *v = now - v.trailing_zeros();
            }
            store_block_newest(
                blocks,
                num_blocks,
                index,
                &newest,
                recorded.newest.as_slice_mut(),
            );
        }
        self.block_newest = blocks;
        if inserts > 0 {
            recorded.hist_delta.resize(N * span, 0);
            for (k, row) in recorded.hist_delta.chunks_exact_mut(span).enumerate() {
                for (age, dst) in row.iter_mut().rev().enumerate() {
                    *dst = if k == 0 {
                        -departures[k][age]
                    } else {
                        departures[k - 1][age] - departures[k][age]
                    };
                }
            }
            recorded.hist_delta[span - 1] += inserts;
        }
        recorded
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
        if self.direct != 0 {
            match ring {
                7 if self.direct == 1 && edge_frames.is_none() => {
                    return self.record_packed::<7, 1>(now, window_from, None, hist_span);
                }
                11 if self.direct == 1 && edge_frames.is_none() => {
                    return self.record_packed::<11, 1>(now, window_from, None, hist_span);
                }
                7 => return self.record_packed::<7, 0>(now, window_from, edge_frames, hist_span),
                11 => return self.record_packed::<11, 0>(now, window_from, edge_frames, hist_span),
                _ => {}
            }
        }
        let num_blocks = self.uniform.len();
        let mut recorded = Recorded {
            merged: false,
            after_a_pause: false,
            paused_starts: 0,
            newest: RingNewest::zeroes(ring),
            hist_delta: Vec::new(),
            bs_delta: None,
        };
        let blocks = core::mem::take(&mut self.block_newest);
        let mut local_newest = RingNewest::zeroes(ring);
        let tr_masks = self.tr_masks;
        for (index, block) in self.transitions.chunks(RING_BLOCK).enumerate() {
            let mask = if let Some(masks) = tr_masks {
                masks[index]
            } else {
                transitions_mask(block)
            };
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

    /// Active runs alternate in direction. New runs and up to twenty-five
    /// earlier starts fit in one word even when the frame rate varies.
    /// Keep the requested area planes current and derive all histogram
    /// changes from the set bits, without moving the intermediate runs.
    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "one inserted run, edge rule and per-band output"
    )]
    fn push_bits(
        &mut self,
        pixel: usize,
        direction: Direction,
        now: FrameNumber,
        window_from: FrameNumber,
        edge: Option<(u32, Direction)>,
        weight: i32,
        span: usize,
        recorded: &mut Recorded,
        newest: &mut [FrameNumber],
    ) {
        let planes = self.places.as_slice_mut();
        let slot = &mut self.heads[pixel];
        let old = slot.head;
        let word = slot.last;
        let mut pause = old.has_direction(direction);
        if pause && last_transition(old, word).frame() >= window_from {
            let offset = now - old.frame();
            if offset >= 32 {
                slot.last = Run(now << 1);
                if !self.spill.is_empty() && self.spill[pixel] != 0 {
                    self.spill[pixel] = 0;
                }
            } else {
                slot.last = Run((word.0 & !CONTINUED) | (offset << 26));
            }
            return;
        }
        if !self.spill.is_empty() {
            let blk = pixel / RING_BLOCK;
            let new_sp = if self.spill_active[blk] != 0 {
                shift_spill(self.spill[pixel], old, word.0, now - old.frame())
            } else {
                shift_spill_from_zero(old, word.0, now - old.frame())
            };
            if new_sp != self.spill[pixel] {
                self.spill[pixel] = new_sp;
                if new_sp != 0 {
                    self.spill_active[blk] = 1;
                }
            }
        }
        if pause {
            recorded.after_a_pause = true;
            recorded.paused_starts = recorded
                .paused_starts
                .saturating_add(u64::from(weight.cast_unsigned()));
        }
        let run = Run::packed(now, direction, pause);
        let mut prior = 0_u32;
        if old.frame() >= window_from {
            let history = word.0;
            let distance = now - old.frame();
            prior = ((history & STARTS) << distance) & ((1_u32 << span) - 1);
            if history & PAUSE != 0 {
                let oldest = (history & STARTS).ilog2();
                pause = oldest + distance < u32::try_from(span).expect("span fits");
            }
        }
        *slot = HeadSlot {
            head: run,
            last: Run(1 | prior | if pause { PAUSE } else { 0 }),
        };
        newest[0] = now;
        let deltas = &mut recorded.hist_delta;
        deltas[span - 1] += weight;
        let mut place = 0;
        while prior != 0 {
            let age = prior.trailing_zeros();
            prior &= prior - 1;
            let frame = now - age;
            let old_slot = (place + 1) * span - 1 - age as usize;
            deltas[old_slot] -= weight;
            place += 1;
            if place == planes.len() {
                break;
            }
            let flag = pause && prior == 0;
            if place == 2
                && let Some((frames, dir)) = edge
                && age < frames
            {
                self.close.as_deref_mut().expect("edge tracking")[pixel][dir.index()] =
                    Run::packed(frame, dir, flag);
            }
            deltas[old_slot + span] += weight;
            newest[place] = newest[place].max(frame);
            if self.direct & (1 << place) != 0 {
                let dir = (run.0 & 1) ^ u32::from(!place.is_multiple_of(2));
                planes[place][pixel] = Run((frame << 2) | dir | (u32::from(flag) << 1));
            }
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
        if self.direct != 0 {
            self.push_bits(
                pixel,
                direction,
                now,
                window_from,
                None,
                weight,
                hist_span,
                recorded,
                block_newest,
            );
            return;
        }
        let last = core::mem::replace(&mut self.heads[pixel].last, Run::new(now, direction));
        let same_direction = last.has_direction(direction);
        if same_direction && last.frame() >= window_from {
            return;
        }
        let run = if same_direction {
            recorded.after_a_pause = true;
            recorded.paused_starts = u64::MAX;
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
        if self.direct != 0 {
            self.push_bits(
                pixel,
                direction,
                now,
                window_from,
                Some((frames, direction)),
                weight,
                hist_span,
                recorded,
                block_newest,
            );
            return;
        }
        let last = core::mem::replace(&mut self.heads[pixel].last, Run::new(now, direction));
        let same_direction = last.has_direction(direction);
        if same_direction && last.frame() >= window_from {
            return;
        }
        let run = if same_direction {
            recorded.after_a_pause = true;
            recorded.paused_starts = u64::MAX;
            Run::after_a_pause(now, direction)
        } else {
            Run::new(now, direction)
        };

        if let Some(close) = self.close.as_deref_mut() {
            let head = self.heads[pixel].head;
            if head != Run::NONE && now - head.frame() < frames {
                if head.has_direction(direction) {
                    close[pixel][direction.index()] = head;
                } else {
                    for plane in &self.places.as_slice()[1..] {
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
        let last = core::mem::replace(&mut self.heads[pixel].last, Run::new(now, direction));
        let same_direction = last.has_direction(direction);
        if same_direction && last.frame() >= window_from {
            return;
        }
        let run = if same_direction {
            recorded.after_a_pause = true;
            recorded.paused_starts = u64::MAX;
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
        let head = self.heads[pixel].head;
        if head.frame() < from {
            return None;
        }
        if head.has_direction(direction) {
            return Some(0);
        }
        for (offset, plane) in self.places.as_slice()[1..].iter().enumerate() {
            let earlier = plane[pixel];
            if earlier.frame() < from {
                return None;
            }
            if earlier.has_direction(direction) {
                return Some(offset + 1);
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
        let m_frame = run.frame();
        newest[0] = newest[0].max(m_frame);
        let old = core::mem::replace(&mut self.heads[pixel].head, run);
        if hist_span > 0 {
            if m_frame >= window_from {
                hist_delta[(m_frame - window_from) as usize] += weight;
            }
            let o_frame = old.frame();
            if o_frame >= window_from {
                hist_delta[(o_frame - window_from) as usize] -= weight;
            }
        }
        let mut moving = old;
        if dropped == 0 || moving.frame() < keep_floor {
            return;
        }
        for (offset, (plane, newest_at)) in self.places.as_slice_mut()[1..=dropped]
            .iter_mut()
            .zip(&mut newest[1..=dropped])
            .enumerate()
        {
            let place = offset + 1;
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
    fn a_pause_counts_only_while_the_run_after_it_is_in_the_window() {
        // Runs 0, 3 and 9 frames before the newest, the oldest after a pause.
        let runs = 0b10_0000_1001;
        assert!(starts_after_a_pause(PAUSE | runs, runs));
        assert!(!starts_after_a_pause(PAUSE | runs, 0b1001));
        assert!(!starts_after_a_pause(runs, runs));
    }

    /// The pixels kept under the lenient readings of the leading edges, from
    /// every run of every pixel since the first frame, oldest first.
    fn paced_by_hand(
        history: &[Vec<Run>],
        from: FrameNumber,
        closest: &[FrameNumber],
    ) -> PacedPixels {
        let mut kept = PacedPixels::default();
        for runs in history {
            for without_pauses in [false, true] {
                let counted: Vec<FrameNumber> = runs
                    .iter()
                    .filter(|run| run.frame() >= from)
                    .filter(|run| !(without_pauses && run.started_after_a_pause()))
                    .map(|run| run.frame())
                    .collect();
                if counted.len() < 7 {
                    continue;
                }
                // Runs of one direction are every second run.
                let has_close = |direction: usize, close: &dyn Fn(u32, u32) -> bool| {
                    let runs: Vec<_> = counted.iter().skip(direction).step_by(2).collect();
                    runs.windows(2).any(|pair| close(*pair[0], *pair[1]))
                };
                let by_time = |older: u32, newer: u32| older >= closest[(newer - from) as usize];
                let by_frames = |older: u32, newer: u32| newer - older < PACING_FRAMES;
                let time = [0, 1].map(|direction| has_close(direction, &by_time));
                let frames = [0, 1].map(|direction| has_close(direction, &by_frames));
                let at = usize::from(without_pauses);
                kept.by_time[at] += 1;
                kept.by_time[at + 2] += u64::from(time[0] && time[1]);
                kept.by_frames[at] += u64::from(frames[0] || frames[1]);
                kept.by_frames[at + 2] += u64::from(time[0] && time[1] && frames[0] && frames[1]);
            }
        }
        kept
    }

    #[test]
    fn leading_edges_are_judged_the_same_in_every_layout_as_from_all_the_runs() {
        let mut seed = 77_130_419_u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            seed >> 16
        };
        let mut paced = [0_u32; 3];
        let mut bit_sliced_rings = 0_u32;
        for width in [64_usize, 67] {
            let pixels = width * 17;
            let bands = Bands::new(width);
            let narrow = u32::try_from(width).expect("width");
            // The window grows past 26 frames, so the packed rings unpack.
            for (first_span, span, apart) in [(30_u32, 30_u32, 11_u32), (24, 30, 10), (20, 20, 7)] {
                let both = Some(EdgeAllowance::TimeAndFrames);
                let mut rings = [
                    Counter::new(narrow, pixels, &[6], both),
                    Counter::new(narrow, pixels, &[6], Some(EdgeAllowance::Time)),
                    Counter::new(narrow, pixels, &[6], both).compact(&[6], false),
                    Counter::new(narrow, pixels, &[6, 10], both),
                ];
                let mut history = vec![Vec::<Run>::new(); pixels];
                let mut last = vec![(0_u32, Direction::Falling); pixels];
                let mut from = 1;
                for now in 1_u32..=150 {
                    let span = if now < 60 { first_span } else { span };
                    // A frame that has left the window stays out of it.
                    from = (now + 1).saturating_sub(span).max(from);
                    let mut transitions = vec![None; pixels];
                    for (pixel, transition) in transitions.iter_mut().enumerate() {
                        // Whole blocks change together until frame 90.
                        let block = pixel / RING_BLOCK;
                        let together = now < 90 && block.is_multiple_of(3);
                        let beat = if together {
                            u32::try_from(block).expect("a block")
                        } else {
                            random()
                        };
                        let since = now - last[pixel].0.min(now);
                        let due = match pixel % 3 {
                            _ if together => (now + beat).is_multiple_of(4),
                            0 => beat.is_multiple_of(3),
                            // One long time and one short one.
                            _ if last[pixel].1 == Direction::Rising => since >= apart - 1,
                            _ => since > beat % 2,
                        };
                        // Some pixels pause for more than a window and then
                        // change in the direction they changed in last.
                        let rests = now % 70 > 34 && pixel % 7 == 0;
                        let paused = last[pixel].0 != 0 && last[pixel].0 < from;
                        if due && !rests {
                            *transition = Some(if paused {
                                last[pixel].1
                            } else {
                                last[pixel].1.opposite()
                            });
                        }
                    }
                    for (pixel, transition) in transitions.iter().enumerate() {
                        let Some(direction) = *transition else {
                            continue;
                        };
                        let after_a_pause = last[pixel].0 != 0 && direction == last[pixel].1;
                        history[pixel].push(Run::packed(now, direction, after_a_pause));
                        last[pixel] = (now, direction);
                    }
                    let closest: Vec<_> = (from..=now)
                        .map(|frame| from.max((frame + 1).saturating_sub(apart)))
                        .collect();
                    let expected = paced_by_hand(&history, from, &closest);
                    paced[0] += u32::from(expected.by_time[2] < expected.by_time[0]);
                    paced[1] += u32::from(expected.by_frames[0] < expected.by_time[0]);
                    paced[2] += u32::from(expected.by_frames[2] < expected.by_time[2]);
                    for (index, ring) in rings.iter_mut().enumerate() {
                        ring.record(&transitions, None, now, from, None, &bands);
                        // Asking only now and then leaves dropped runs to the
                        // next frame.
                        if now % 5 < 3 {
                            let got = ring.paced_pixels(from, &closest, &bands);
                            assert_eq!(got.by_time, expected.by_time, "{index} at {now}");
                            if index != 1 {
                                assert_eq!(got.by_frames, expected.by_frames, "{index} at {now}");
                            }
                        }
                        let mut slices = ring.clone();
                        if index == 2 && now % 9 == 0 {
                            slices.enable_or_convert_bitsliced(&bands, 1);
                        }
                        if slices.is_bitsliced() {
                            bit_sliced_rings += 1;
                            let got = slices.paced_pixels(from, &closest, &bands);
                            assert_eq!(got, expected, "bit slices at {now}");
                        }
                    }
                }
            }
        }
        assert!(paced.iter().all(|&frames| frames > 0), "{paced:?}");
        assert!(bit_sliced_rings > 0);
    }

    #[test]
    fn identical_rings_split_when_one_pixel_changes_direction() {
        for width in [128_usize, 131] {
            let pixels = width * 17;
            let bands = Bands::new(width);
            for edges in [None, Some(5)] {
                let mut grouped =
                    Counter::new(u32::try_from(width).expect("width"), pixels, &[1, 3], None)
                        .with_pair_frames(edges);
                let mut separate = grouped.clone();
                // Pre-initialize `separate` with uniform tracking disabled so it always
                // updates every pixel independently as the reference oracle.
                separate.heads = vec![HeadSlot::NONE; pixels];
                separate.places = (0..separate.ring)
                    .map(|p| {
                        if p > 0 {
                            vec![Run::NONE; pixels]
                        } else {
                            Vec::new()
                        }
                    })
                    .collect();
                separate.uniform = bands
                    .of(&separate.heads)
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
                        for pixel in 0..pixels {
                            let run = separate.run_at(pixel, runs - 1);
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
                            grouped.flashing_since_parallel(
                                runs,
                                window,
                                RunReadings::default(),
                                false,
                                &bands
                            ),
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

impl Counter {
    /// Like the tile query, with the full counter available after a streaming frame.
    pub(crate) fn tier_pixel(
        &self,
        pixel: usize,
        place: usize,
        number: FrameNumber,
        from: FrameNumber,
    ) -> Option<bool> {
        if !self.bs.is_empty() {
            let len = self.width as usize * crate::bands::BAND_ROWS;
            return self.bs[pixel / len].tier_pixel(pixel % len, place + 1, number, from);
        }
        let run = self.run_at(self.representative(pixel), place);
        (run.frame() >= from).then(|| run.started_after_a_pause())
    }

    #[expect(
        clippy::too_many_lines,
        clippy::needless_bitwise_bool,
        reason = "one pass reads both tier ranks and the strength and pause planes; branchless bitwise logic preserves SSE2 auto-vectorization"
    )]
    pub(crate) fn tier_frame(
        &self,
        entry: usize,
        fast: usize,
        from: u32,
        now: u32,
        strengths: &[super::tier::StrengthSlot],
        bands: &Bands,
    ) -> Option<(FlashArea, FlashArea, super::tier::Flashing)> {
        let width = self.width as usize;
        if !width.is_multiple_of(64) || self.edges.is_some() || self.heads.is_empty() {
            return None;
        }
        let unit = width * crate::bands::BAND_ROWS;
        let blank = || ([FlashArea::default(); 3], false, false);
        let entry_source = self.run_source(entry);
        let fast_source = self.run_source(fast);
        let both_packed = matches!(
            (entry_source, fast_source),
            (RunSource::Packed { .. }, RunSource::Packed { .. })
        );
        let entry_u32 = u32::try_from(entry).expect("place fits u32");
        let fast_u32 = u32::try_from(fast).expect("place fits u32");
        let work: Vec<_> = bands.of(&self.heads).enumerate().collect();
        let parts = bands.run(work, |(band, head_plane)| {
            let (mut areas, mut start, mut clean) = blank();
            if self.band_newest[band][entry] < from {
                return (areas, start, clean);
            }
            let uniform = &self.uniform[band];
            let n = uniform.len();
            let live = &self.block_newest[band][entry * n..][..n];
            let mut entry_scratch = [Run::NONE; RING_BLOCK];
            let mut fast_scratch = [Run::NONE; RING_BLOCK];
            for (i, first) in head_plane.as_chunks::<64>().0.iter().enumerate() {
                if live[i] < from {
                    continue;
                }
                let base = unit * band + i * 64;
                let s_blk = &strengths[base..][..64];
                let mut marks = [[0_u8; 64]; 6];
                let mut starts = 0u32;
                let mut pure = 0u32;
                if both_packed {
                    for k in 0..64 {
                        let j = if uniform[i] { 0 } else { k };
                        let slot = first[j];
                        let head_run = slot.head;
                        let head_frame = head_run.frame();
                        let hist = slot.last.0;
                        let (active, without, rapid, rapid_without) = if head_frame >= from
                            && (hist & 1) != 0
                        {
                            let d = (head_frame - from).min(31);
                            let start_bits = hist & STARTS;
                            let active_runs = (start_bits << (31 - d)).count_ones();
                            let active = active_runs > entry_u32;
                            let rapid = active_runs > fast_u32;
                            let has_pause = (hist & PAUSE) != 0;
                            let total_runs = if has_pause && active {
                                start_bits.count_ones()
                            } else {
                                0
                            };
                            let without = active && (!has_pause || total_runs != entry_u32 + 1);
                            let rapid_without = rapid && (!has_pause || total_runs != fast_u32 + 1);
                            (active, without, rapid, rapid_without)
                        } else {
                            (false, false, false, false)
                        };
                        let begins = active & (head_frame == now);
                        starts |= u32::from(begins);
                        pure |= u32::from(begins & without & !head_run.started_after_a_pause());
                        let s_slot = s_blk[k];
                        let intense = active && s_slot.strong_frame() >= from;
                        marks[0][k] = u8::from(active);
                        marks[1][k] = u8::from(without);
                        marks[2][k] = u8::from(rapid);
                        marks[3][k] = u8::from(rapid_without);
                        marks[4][k] = u8::from(intense);
                        marks[5][k] = u8::from(intense && without && !s_slot.after_pause());
                    }
                } else {
                    let group = if uniform[i] {
                        entry_scratch[0] = entry_source.get(base);
                        &entry_scratch
                    } else {
                        entry_source.block_64(base, from, &mut entry_scratch)
                    };
                    let last = if uniform[i] {
                        fast_scratch[0] = fast_source.get(base);
                        &fast_scratch
                    } else {
                        fast_source.block_64(base, from, &mut fast_scratch)
                    };
                    for k in 0..64 {
                        let j = if uniform[i] { 0 } else { k };
                        let head_run = first[j].head;
                        let active = group[j].frame() >= from;
                        let without = active & !group[j].started_after_a_pause();
                        let begins = active & (head_run.frame() == now);
                        starts |= u32::from(begins);
                        pure |= u32::from(begins & without & !head_run.started_after_a_pause());
                        let rapid = last[j].frame() >= from;
                        let s_slot = s_blk[k];
                        let intense = active && s_slot.strong_frame() >= from;
                        marks[0][k] = u8::from(active);
                        marks[1][k] = u8::from(without);
                        marks[2][k] = u8::from(rapid);
                        marks[3][k] = u8::from(rapid && !last[j].started_after_a_pause());
                        marks[4][k] = u8::from(intense);
                        marks[5][k] = u8::from(intense && without && !s_slot.after_pause());
                    }
                }
                start |= starts != 0;
                clean |= pure != 0;
                let x = base % width;
                for (area, pair) in areas.iter_mut().zip(marks.as_chunks::<2>().0) {
                    let mask = super::detection::pack_flags_64(&pair[0], 64);
                    if mask != 0 {
                        let left = x + mask.trailing_zeros() as usize;
                        let right = x + 64 - mask.leading_zeros() as usize;
                        area.include_row(base / width, left, right, mask.count_ones() as usize);
                        area.under[1] +=
                            u64::from(super::detection::pack_flags_64(&pair[1], 64).count_ones());
                    }
                }
            }
            (areas, start, clean)
        });
        let (mut total, mut start, mut clean) = blank();
        for (areas, a, b) in parts {
            start |= a;
            clean |= b;
            for (t, p) in total.iter_mut().zip(areas) {
                *t = t.join(p);
            }
        }
        for a in &mut total {
            a.under = [a.pixels, a.under[1], a.pixels, a.under[1]];
        }
        let [entry, fast, strong] = total;
        Some((
            entry,
            fast,
            super::tier::Flashing {
                strong,
                run_started: start,
                run_started_without_pauses: clean,
            },
        ))
    }
}
#[cfg(test)]
fn check_coarse_counts(
    old: &Counter,
    packed: &mut Counter,
    place: usize,
    from: FrameNumber,
    bands: &Bands,
) {
    let width = bands.width();
    let pixels = old.pixels;
    let mut expected = vec![vec![0; width.div_ceil(16)]; 2];
    {
        let has = old.has_runs(place + 1, from, RunReadings::default());
        for pixel in 0..pixels {
            if has(pixel) {
                expected[pixel / width / 16][pixel % width / 16] += 1;
            }
        }
        let reference = super::window::CoarseTiles::from_band_counts(width, 17, &expected);
        let actual = packed.coarse_has_runs(place + 1, from, RunReadings::default(), bands);
        assert_eq!(format!("{actual:?}"), format!("{reference:?}"));
    }
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end differential test comparing packed and ordered planes across 100 frames"
)]
fn packed_histogram_and_coarse_counts_match_ordered_planes() {
    let mut seed = 583_960_243_u32;
    for (edge, local) in [(None, true), (None, false), (Some(9), false)] {
        for width in [9, 64, 67, 128] {
            let bands = Bands::new(width);
            let pixels = width * 17;
            for limits in [&[6][..], &[3, 6], &[5, 6], &[6, 10], &[4, 6, 10], &[4]] {
                let mut old = Counter::new(u32::try_from(width).unwrap(), pixels, limits, None)
                    .with_pair_frames(edge);
                let mut packed = old.clone().compact(limits, local);
                let mut transitions = vec![Some(Direction::Rising); pixels];
                for now in 1_u32..=121 {
                    let from = now
                        .saturating_sub(if now <= 74 { 24 } else { (now - 50).min(40) })
                        .max(1);
                    let merge = edge
                        .is_none()
                        .then_some(if now >= 94 { now - 3 } else { now });
                    for (index, t) in transitions.iter_mut().enumerate() {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let code = match index / 64 {
                            0 if now <= 9 => 1 + (now & 1),
                            1 if now % 32 == 0 || now == 1 => 1,
                            1 => 0,
                            2 => 1 + (now & 1),
                            3 if now < 37 => 0,
                            4 if now <= 38 => 1,
                            5 => u32::from(now % 4 == 0) * (1 + ((now / 4) & 1)),
                            _ => (seed >> 16) % 3,
                        };
                        *t = [None, Some(Direction::Rising), Some(Direction::Falling)]
                            [code as usize];
                    }
                    old.record(&transitions, None, now, from, merge, &bands);
                    if now % 2 == 0 {
                        let (plan, rings) = packed
                            .prepare_fused_record(now, from, merge, &bands)
                            .unwrap();
                        let records: Vec<_> = rings
                            .into_iter()
                            .zip(bands.of(&transitions))
                            .enumerate()
                            .map(|(band, (mut ring, tr))| (band, ring.record(tr, None, plan)))
                            .collect();
                        packed.finish_fused_record(plan, records);
                    } else {
                        packed.record(&transitions, None, now, from, merge, &bands);
                    }
                    if now == 70 {
                        assert_ne!(packed.direct, 0);
                    }
                    if now == 90 {
                        assert_eq!(packed.direct, 0);
                    }
                    assert_eq!(old.hist_total, packed.hist_total);
                    assert_eq!(old.hist_counts, packed.hist_counts);
                    assert_eq!(old.newest_after_a_pause, packed.newest_after_a_pause);
                    assert_eq!(old.merged, packed.merged);
                    if packed.direct == 0 {
                        assert_eq!(old.heads, packed.heads);
                    } else {
                        for pixel in 0..pixels {
                            assert_eq!(
                                old.heads[pixel].last,
                                last_transition(packed.heads[pixel].head, packed.heads[pixel].last)
                            );
                        }
                    }
                    assert_eq!(old.block_newest, packed.block_newest);
                    assert_eq!(old.band_newest, packed.band_newest);
                    if let (Some(old_edges), Some(packed_close)) =
                        (old.edges.as_ref(), packed.close_plane())
                    {
                        for (pixel, (&expected, &actual)) in
                            old_edges.close.iter().zip(packed_close).enumerate()
                        {
                            for dir in 0..2 {
                                if expected[dir].frame() >= from || actual[dir].frame() >= from {
                                    assert_eq!(
                                        expected[dir], actual[dir],
                                        "{edge:?} {width} {now} close {pixel} {dir}"
                                    );
                                }
                            }
                        }
                    }
                    for place in 0..old.ring {
                        let plane = packed.plane_for(place);
                        for (pixel, &packed_run) in plane.iter().enumerate().take(pixels) {
                            let run = old.run_at(pixel, place);
                            if run.frame() >= from || packed_run.frame() >= from || place == 0 {
                                assert_eq!(
                                    run, packed_run,
                                    "{edge:?} {width} {now} {place} {pixel}"
                                );
                            }
                        }
                        if now % 13 == 0 {
                            check_coarse_counts(&old, &mut packed, place, from, &bands);
                            assert_eq!(
                                old.flash_area(place + 1, from, &bands),
                                packed.flash_area(place + 1, from, &bands)
                            );
                            assert_eq!(
                                old.flash_area_as_applied_cached(place + 1, from, &bands),
                                packed.flash_area_as_applied_cached(place + 1, from, &bands)
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn band_ring_record_with_masks_and_area_of_match_counter() {
    for (width, height) in [(128_usize, 24_usize), (131, 17)] {
        let pixels = width * height;
        let width_u32 = u32::try_from(width).expect("width fits u32");
        let bands = Bands::new(width);
        let mut ref_counter = Counter::new(width_u32, pixels, &[7], None);
        let mut batch_counter = Counter::new(width_u32, pixels, &[7], None);
        batch_counter.ensure_allocated(&bands);

        let mut transitions = vec![None; pixels];
        let mut seed = 0x51a7_3c91_u32;
        for now in 1_u32..=30 {
            let from = now.saturating_sub(24).max(1);
            let hist_span = (now - from) as usize + 1;
            for (i, t) in transitions.iter_mut().enumerate() {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *t = if (i / 64 + now as usize).is_multiple_of(3) {
                    match (seed >> 24) % 4 {
                        0 => Some(Direction::Rising),
                        1 => Some(Direction::Falling),
                        _ => None,
                    }
                } else {
                    None
                };
            }
            ref_counter.record(&transitions, None, now, from, None, &bands);

            let plan = BandRecordPlan::for_packed(now, from, hist_span);
            let rings = batch_counter.band_rings_raw(&bands);
            let mut records = Vec::with_capacity(rings.len());
            let mut band_areas_place4 = FlashArea::default();
            for (band, (mut ring, tr)) in rings.into_iter().zip(bands.of(&transitions)).enumerate()
            {
                let mut tr_masks = vec![0_u64; tr.len().div_ceil(64)];
                for (bi, chunk) in tr.chunks(64).enumerate() {
                    let mut m = 0_u64;
                    for (j, t) in chunk.iter().enumerate() {
                        if t.is_some() {
                            m |= 1_u64 << j;
                        }
                    }
                    tr_masks[bi] = m;
                }
                let rec = ring.record(tr, Some(&tr_masks), plan);
                let a = ring.area_of(4, from, width, band * crate::bands::BAND_ROWS);
                band_areas_place4 = band_areas_place4.join(a);
                records.push((band, rec));
            }
            batch_counter.apply_batch_frame_record(plan, records);

            assert_eq!(
                band_areas_place4,
                ref_counter.flash_area_as_applied_cached(5, from, &bands),
                "BandRing::area_of mismatch at {width}x{height} frame {now}"
            );
            assert_eq!(
                batch_counter.flash_area_as_applied_cached(7, from, &bands),
                ref_counter.flash_area_as_applied_cached(7, from, &bands),
                "Counter fail_place mismatch at {width}x{height} frame {now}"
            );
        }
    }
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "multi-frame differential test comparing all_attached fast path vs mixed path across ring sizes and ns/pn forwarding"
)]
fn record_twin_pair_all_attached_matches_mixed_path_bit_exact() {
    use super::counting_bs::BitSlicedBand;

    fn make_ring(
        bs: &mut BitSlicedBand,
        ring: usize,
        blk0: usize,
        blk1: usize,
        cur_wf: FrameNumber,
        last_now: FrameNumber,
    ) -> BandRing<'_> {
        BandRing {
            heads: &mut [],
            spill: &mut [],
            spill_active: &mut [],
            uniform: &mut [],
            places: RingPlaces::Wide(Vec::new()),
            close: None,
            block_newest: &mut [],
            direct: 1,
            bs: Some(bs),
            bs_blk0: blk0,
            bs_blk1: blk1,
            bs_ring: ring,
            bs_cur_wf: cur_wf,
            bs_last_now: last_now,
            bs_band_newest: [0; 11],
            bs_det_state: BS_DET_UNKNOWN,
        }
    }

    for (p_ring, c_ring, with_ns_pn) in [
        (7_usize, 7_usize, false),
        (7_usize, 11_usize, false),
        (7_usize, 11_usize, true),
    ] {
        let num_blocks = 12_usize;
        let pixels = num_blocks * RING_BLOCK;
        let bmp_words = num_blocks.div_ceil(64);
        let blk0 = 2_usize;
        let blk1 = 10_usize;
        let n = blk1 - blk0;

        let mut p_fast = BitSlicedBand::new(pixels);
        let mut c_fast = BitSlicedBand::new(pixels);
        let mut det_fast = vec![0_u64; bmp_words];

        let mut p_ref = BitSlicedBand::new(pixels);
        let mut c_ref = BitSlicedBand::new(pixels);
        let mut det_ref = vec![0_u64; bmp_words];

        let mut state: u64 = 0x1234_5678_9ABC_DEF0 ^ (c_ring as u64) ^ u64::from(with_ns_pn);
        let mut next_u64 = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };

        let mut cur_wf = 1_u32;
        let mut last_now = 0_u32;
        let mut prev_rise = vec![0_u64; n];
        let mut prev_fall = vec![0_u64; n];

        for f in 1_u32..=120 {
            let wf = if f % 37 == 0 {
                f.saturating_sub(3).max(cur_wf)
            } else if f % 19 == 0 {
                f.saturating_sub(18).max(cur_wf)
            } else {
                f.saturating_sub(24).max(cur_wf)
            };
            p_fast.begin_batch_frames(f, f, wf);
            c_fast.begin_batch_frames(f, f, wf);
            p_ref.begin_batch_frames(f, f, wf);
            c_ref.begin_batch_frames(f, f, wf);

            let mode = f % 6;
            let (rise, fall, any) = if mode == 0 {
                (vec![0_u64; n], vec![0_u64; n], false)
            } else if mode == 1 {
                (prev_rise.clone(), prev_fall.clone(), true)
            } else {
                let mut r = vec![0_u64; n];
                let mut fl = vec![0_u64; n];
                for i in 0..n {
                    if mode == 2 {
                        r[i] = if f % 2 == 0 { !0_u64 } else { 0 };
                        fl[i] = if f % 2 == 1 { !0_u64 } else { 0 };
                    } else {
                        let rw = next_u64();
                        let fw = next_u64() & !rw;
                        r[i] = rw;
                        fl[i] = fw;
                    }
                }
                (r, fl, true)
            };
            prev_rise.clone_from(&rise);
            prev_fall.clone_from(&fall);

            let rise_clone = rise.clone();
            let fall_clone = fall.clone();

            let plan = BandRecordPlan::for_packed(f, wf, 1);

            let mut fast_slots: [Option<Recorded>; 2] = [None, None];
            let mut ref_slots: [Option<Recorded>; 2] = [None, None];
            let mut fast_ns = vec![0xAA_u64; n];
            let mut fast_pn = vec![0xBB_u64; n];
            let mut ref_ns = vec![0xAA_u64; n];
            let mut ref_pn = vec![0xBB_u64; n];

            {
                let mut p_ring_fast = make_ring(&mut p_fast, p_ring, blk0, blk1, cur_wf, last_now);
                let mut c_ring_fast = make_ring(&mut c_fast, c_ring, blk0, blk1, cur_wf, last_now);
                let mut twin_fast = TwinBandBits {
                    ring: &mut c_ring_fast,
                    rise: &rise,
                    fall: &fall,
                    any,
                    nz_blocks: None,
                    known_same_inputs: false,
                    detached: &mut det_fast,
                };
                let out_arg =
                    with_ns_pn.then_some((fast_ns.as_mut_slice(), fast_pn.as_mut_slice()));
                p_ring_fast.record_twin_pair_bits_bs(
                    &rise,
                    &fall,
                    any,
                    None,
                    blk0,
                    &mut twin_fast,
                    plan,
                    &mut fast_slots,
                    0,
                    1,
                    out_arg,
                );
            }

            {
                let mut p_ring_ref = make_ring(&mut p_ref, p_ring, blk0, blk1, cur_wf, last_now);
                let mut c_ring_ref = make_ring(&mut c_ref, c_ring, blk0, blk1, cur_wf, last_now);
                let mut twin_ref = TwinBandBits {
                    ring: &mut c_ring_ref,
                    rise: &rise_clone,
                    fall: &fall_clone,
                    any,
                    nz_blocks: None,
                    known_same_inputs: false,
                    detached: &mut det_ref,
                };
                let out_arg = with_ns_pn.then_some((ref_ns.as_mut_slice(), ref_pn.as_mut_slice()));
                p_ring_ref.record_twin_pair_bits_bs(
                    &rise,
                    &fall,
                    any,
                    None,
                    blk0,
                    &mut twin_ref,
                    plan,
                    &mut ref_slots,
                    0,
                    1,
                    out_arg,
                );
            }

            p_fast.cur_wf = wf;
            p_fast.last_now = f;
            p_ref.cur_wf = wf;
            p_ref.last_now = f;
            cur_wf = wf;
            last_now = f;

            assert_eq!(det_fast, det_ref, "f={f} detached mismatch");
            if with_ns_pn && any {
                assert_eq!(fast_ns, ref_ns, "f={f} out_ns mismatch");
                assert_eq!(fast_pn, ref_pn, "f={f} out_pn mismatch");
            }
            for slot_idx in 0..2 {
                match (&fast_slots[slot_idx], &ref_slots[slot_idx]) {
                    (None, None) => {}
                    (Some(a), Some(b)) => {
                        assert_eq!(a.bs_delta, b.bs_delta, "f={f} slot={slot_idx} bs_delta");
                        assert_eq!(
                            a.paused_starts, b.paused_starts,
                            "f={f} slot={slot_idx} paused_starts"
                        );
                        assert_eq!(
                            a.after_a_pause, b.after_a_pause,
                            "f={f} slot={slot_idx} after_a_pause"
                        );
                        assert_eq!(
                            a.newest.as_slice(),
                            b.newest.as_slice(),
                            "f={f} slot={slot_idx} newest"
                        );
                    }
                    (a, b) => panic!(
                        "f={f} slot={slot_idx} Some/None mismatch: {} vs {}",
                        a.is_some(),
                        b.is_some()
                    ),
                }
            }
            for blk in blk0..blk1 {
                assert_eq!(
                    p_fast.core[blk].cnt, p_ref.core[blk].cnt,
                    "f={f} blk={blk} cnt"
                );
                assert_eq!(
                    p_fast.core[blk].last_tr_off, p_ref.core[blk].last_tr_off,
                    "f={f} blk={blk} last_tr_off"
                );
                assert_eq!(
                    p_fast.core[blk].has_dir, p_ref.core[blk].has_dir,
                    "f={f} blk={blk} has_dir"
                );
                assert_eq!(
                    p_fast.core[blk].last_dir, p_ref.core[blk].last_dir,
                    "f={f} blk={blk} last_dir"
                );
                assert_eq!(
                    p_fast.core[blk].pause_any, p_ref.core[blk].pause_any,
                    "f={f} blk={blk} pause_any"
                );
            }
        }
    }
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "multi-batch differential test comparing deferred band_newest BS fold vs per-frame record"
)]
fn apply_batch_frames_bs_matches_per_frame_record() {
    let width = 320_usize;
    let height = 256_usize; // 16 bands
    let bands = Bands::new(width);
    let width_u32 = u32::try_from(width).unwrap();
    let mut c_ref = Counter::new(width_u32, width * height, &[6], None);
    let mut c_bs = Counter::new(width_u32, width * height, &[6], None);
    c_ref.direct = 1;
    c_bs.direct = 1;
    c_ref.enable_or_convert_bitsliced(&bands, 1);
    c_bs.enable_or_convert_bitsliced(&bands, 1);
    let num_bands = c_ref.band_newest.len();
    let ring = c_ref.ring;
    assert!(!c_ref.bs.is_empty());
    assert!(num_bands <= 128 && ring <= 11);

    // Track exact per-band totals so deltas stay non-negative and exercise 0->1, 1->1, 1->0.
    let mut totals = vec![vec![0_u32; ring]; num_bands];
    let mut seed = 0xD1B5_4A32_D192_ED03_u64;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    let mut frame_no = 1_u32;
    for _batch in 0..4 {
        let k = 16_usize;
        let mut plans = Vec::with_capacity(k);
        let mut per_frame_a: Vec<Vec<(usize, Recorded)>> = Vec::with_capacity(k);
        let mut per_frame_b: Vec<Vec<(usize, Recorded)>> = Vec::with_capacity(k);
        for _ in 0..k {
            let wf = frame_no.saturating_sub(24).max(1);
            plans.push(BandRecordPlan::for_packed(frame_no, wf, 25));
            let mut recs_a = Vec::new();
            let mut recs_b = Vec::new();
            for (b, b_totals) in totals.iter_mut().enumerate() {
                if next_u64().is_multiple_of(4) {
                    continue;
                }
                let mut delta = [0_i32; 11];
                let mut any_d = false;
                for p in 0..ring {
                    let r = next_u64() % 5;
                    let d = if r == 0 && b_totals[p] > 0 {
                        -i32::try_from(b_totals[p]).unwrap() // 1 -> 0 transition
                    } else if r == 1 {
                        3 // 0 -> 1 or 1 -> 1
                    } else if r == 2 && b_totals[p] > 1 {
                        -1
                    } else {
                        0
                    };
                    if d != 0 {
                        b_totals[p] = b_totals[p].checked_add_signed(d).unwrap();
                        delta[p] = d;
                        any_d = true;
                    }
                }
                let after_a_pause = next_u64().is_multiple_of(16);
                let paused_starts = if after_a_pause { 2 } else { 0 };
                let make_rec = || Recorded {
                    merged: false,
                    after_a_pause,
                    paused_starts,
                    newest: RingNewest::zeroes(ring),
                    hist_delta: Vec::new(),
                    bs_delta: any_d.then_some(delta),
                };
                recs_a.push((b, make_rec()));
                recs_b.push((b, make_rec()));
            }
            per_frame_a.push(recs_a);
            per_frame_b.push(recs_b);
            frame_no += 1;
        }

        let mut stats_ref = Vec::with_capacity(k);
        for (f, recs) in per_frame_a.into_iter().enumerate() {
            c_ref.apply_batch_frame_record(plans[f], recs);
            stats_ref.push((
                c_ref.hist_total.clone(),
                c_ref.hist_paused_total(),
                c_ref.newest_after_a_pause(),
            ));
        }
        let mut stats_bs = Vec::with_capacity(k);
        c_bs.apply_batch_frames_bs(&plans, per_frame_b, |counter, _f, _plan| {
            stats_bs.push((
                counter.hist_total.clone(),
                counter.hist_paused_total(),
                counter.newest_after_a_pause(),
            ));
        });

        assert_eq!(stats_bs, stats_ref);
        assert_eq!(c_bs.band_newest, c_ref.band_newest);
        assert_eq!(c_bs.band_hist_total, c_ref.band_hist_total);
        assert_eq!(c_bs.hist_total, c_ref.hist_total);
        assert_eq!(c_bs.bs_band_active_mask, c_ref.bs_band_active_mask);
        assert_eq!(c_bs.hist_paused_total, c_ref.hist_paused_total);
        assert_eq!(c_bs.newest_after_a_pause, c_ref.newest_after_a_pause);
        for p in 0..ring {
            assert_eq!(c_bs.asked[p].newest, c_ref.asked[p].newest);
        }
    }
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "differential test proving Wave 150 #3A all_attached slice equality and #3D twin group hoisted EpochMasks match independent counters"
)]
fn wave150_twin_pair_all_attached_3a_and_group_3d_match_independent_exact() {
    use super::counting_bs::BitSlicedBand;

    let blocks = 4_usize;
    let pixels = blocks * 64;
    let bands = Bands::new(256);
    let rec_eq = |a: &Option<Recorded>, b: &Option<Recorded>| -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(x), Some(y)) => {
                x.merged == y.merged
                    && x.after_a_pause == y.after_a_pause
                    && x.paused_starts == y.paused_starts
                    && x.newest.as_slice() == y.newest.as_slice()
                    && x.hist_delta == y.hist_delta
                    && x.bs_delta == y.bs_delta
            }
            _ => false,
        }
    };

    // 1) Twin pair (7, 11) with DISTINCT transition buffers that are equal on frames 1..=6
    //    (triggering #3A `all_attached` slice equality!) then diverge on frame 7 (mixed),
    //    then multi-frame expiry on frame 12.
    let mut p_pair = Counter::new(256, pixels, &[6], None);
    let mut c_pair = Counter::new(256, pixels, &[10], None);
    let mut p_indep = Counter::new(256, pixels, &[6], None);
    let mut c_indep = Counter::new(256, pixels, &[10], None);
    for c in [&mut p_pair, &mut c_pair, &mut p_indep, &mut c_indep] {
        c.direct = 1;
        c.enable_or_convert_bitsliced(&bands, 1);
    }

    let mut p_pair_rings = p_pair.band_rings_raw(&bands);
    let mut c_pair_rings = c_pair.band_rings_raw(&bands);
    let mut p_indep_rings = p_indep.band_rings_raw(&bands);
    let mut c_indep_rings = c_indep.band_rings_raw(&bands);
    p_pair_rings[0].begin_batch_frames(1, 20, 1);
    c_pair_rings[0].begin_batch_frames(1, 20, 1);
    p_indep_rings[0].begin_batch_frames(1, 20, 1);
    c_indep_rings[0].begin_batch_frames(1, 20, 1);

    let mut det_pair = vec![0_u64; blocks.div_ceil(64)];
    let frames: &[(FrameNumber, FrameNumber)] = &[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 2),
        (5, 3),
        (6, 4),
        (7, 4),
        (8, 5),
        (12, 9),
        (13, 10),
    ];

    for &(now, wf) in frames {
        let mut p_rise = vec![0_u64; blocks];
        let mut p_fall = vec![0_u64; blocks];
        let mut c_rise = vec![0_u64; blocks];
        let mut c_fall = vec![0_u64; blocks];
        match now {
            1 | 3 | 6 => {
                p_rise = vec![0x00FF_00FF_00FF_00FF, 0xAAAA_AAAA_AAAA_AAAA, 0, 1];
                c_rise = p_rise.clone();
            }
            2 | 4 => {
                p_fall = vec![0x00FF_00FF_00FF_00FF, 0xAAAA_AAAA_AAAA_AAAA, 0, 1];
                c_fall = p_fall.clone();
            }
            7 => {
                p_rise = vec![0x00FF_00FF_00FF_00FF, 0x0000_FFFF_0000_FFFF, 0, 0];
                c_rise = vec![0x00FF_00FF_00FF_00FF, 0xFFFF_0000_FFFF_0000, 0, 0];
            }
            8 | 12 => {
                p_fall = vec![0x00FF_00FF_00FF_00FF, 0x0000_FFFF_0000_FFFF, 0xFF, 0];
                c_fall = vec![0x00FF_00FF_00FF_00FF, 0xFFFF_0000_FFFF_0000, 0xFF, 0];
            }
            _ => {}
        }
        let p_any = p_rise.iter().chain(&p_fall).any(|&w| w != 0);
        let c_any = c_rise.iter().chain(&c_fall).any(|&w| w != 0);
        let plan = BandRecordPlan::for_packed(now, wf, (now - wf) as usize + 1);
        let mut slots_pair: [Option<Recorded>; 2] = [None, None];
        let mut ns_pair = vec![0_u64; blocks];
        let mut pause_new_pair = vec![0_u64; blocks];
        let mut twin = TwinBandBits {
            ring: &mut c_pair_rings[0],
            detached: &mut det_pair,
            rise: &c_rise,
            fall: &c_fall,
            any: c_any,
            nz_blocks: None,
            known_same_inputs: false,
        };
        p_pair_rings[0].record_twin_pair_bits_bs(
            &p_rise,
            &p_fall,
            p_any,
            None,
            0,
            &mut twin,
            plan,
            &mut slots_pair,
            0,
            1,
            Some((&mut ns_pair, &mut pause_new_pair)),
        );

        let mut slots_indep: [Option<Recorded>; 2] = [None, None];
        let mut ns_ref = vec![0_u64; blocks];
        let mut pn_ref = vec![0_u64; blocks];
        {
            let mut no_twins: [TwinBandBits<'_, '_, '_>; 0] = [];
            p_indep_rings[0].record_twin_group_bits_bs_inner(
                &p_rise,
                &p_fall,
                p_any,
                0,
                &mut no_twins,
                plan,
                &mut slots_indep,
                0,
                &[],
            );
        }
        let c_old_wf = c_indep_rings[0].bs_cur_wf;
        if c_any {
            let (cd, cp, cn) = record_bs_tile_opt_ns_pn(
                c_indep_rings[0].bs.as_deref_mut().unwrap(),
                0,
                blocks,
                &c_rise,
                &c_fall,
                None,
                now,
                c_old_wf,
                wf,
                11,
                Some((&mut ns_ref, &mut pn_ref)),
            );
            c_indep_rings[0].bs_cur_wf = wf;
            c_indep_rings[0].bs_last_now = now;
            if cn != 0 || cp != 0 || cd[..11].iter().any(|&d| d != 0) {
                Recorded::accumulate_bs_delta(&mut slots_indep[1], 11, now, cp, cn, &cd);
            }
        } else {
            let mut cd = [0_i32; 11];
            c_indep_rings[0]
                .bs
                .as_deref_mut()
                .unwrap()
                .expire_tile(0, blocks, c_old_wf, wf, 11, &mut cd);
            c_indep_rings[0].bs_cur_wf = wf;
            c_indep_rings[0].bs_last_now = now;
            if cd[..11].iter().any(|&d| d != 0) {
                Recorded::accumulate_bs_delta(&mut slots_indep[1], 11, now, 0, 0, &cd);
            }
        }

        assert!(
            rec_eq(&slots_pair[0], &slots_indep[0]),
            "parent Recorded mismatch now={now}"
        );
        assert!(
            rec_eq(&slots_pair[1], &slots_indep[1]),
            "child Recorded mismatch now={now}"
        );
        if c_any {
            assert_eq!(ns_pair, ns_ref, "out_child_ns mismatch now={now}");
            assert_eq!(pause_new_pair, pn_ref, "out_child_pn mismatch now={now}");
        }
    }
    assert_eq!(det_pair[0], 1_u64 << 1, "only block 1 should be detached");

    // 2) Twin group (1 parent + 2 children) exercising #3D hoisted EpochMasks + tile-scoped BsDeltaAcc!
    let mut gp = Counter::new(256, pixels, &[6], None);
    let mut gc1 = Counter::new(256, pixels, &[6], None);
    let mut gc2 = Counter::new(256, pixels, &[10], None);
    let mut rp = Counter::new(256, pixels, &[6], None);
    let mut rc1 = Counter::new(256, pixels, &[6], None);
    let mut rc2 = Counter::new(256, pixels, &[10], None);
    for c in [&mut gp, &mut gc1, &mut gc2, &mut rp, &mut rc1, &mut rc2] {
        c.direct = 1;
        c.enable_or_convert_bitsliced(&bands, 1);
    }
    let mut gp_r = gp.band_rings_raw(&bands);
    let mut gc1_r = gc1.band_rings_raw(&bands);
    let mut gc2_r = gc2.band_rings_raw(&bands);
    let mut rp_r = rp.band_rings_raw(&bands);
    let mut rc1_r = rc1.band_rings_raw(&bands);
    let mut rc2_r = rc2.band_rings_raw(&bands);
    for r in [
        &mut gp_r[0],
        &mut gc1_r[0],
        &mut gc2_r[0],
        &mut rp_r[0],
        &mut rc1_r[0],
        &mut rc2_r[0],
    ] {
        r.begin_batch_frames(1, 20, 1);
    }
    let mut det1 = vec![0_u64; 1];
    let mut det2 = vec![0_u64; 1];
    for &(now, wf) in frames {
        let pr = vec![if now & 1 != 0 { 0xFF } else { 0 }; blocks];
        let pf = vec![if now & 1 == 0 { 0xFF } else { 0 }; blocks];
        let c1r = if now >= 4 {
            vec![if now & 1 != 0 { 0xF0 } else { 0 }, 0x0F, 0, 0]
        } else {
            pr.clone()
        };
        let c1f = pf.clone();
        let c2r = if now >= 7 {
            vec![0, 0xFF, 0xFF, 0]
        } else {
            pr.clone()
        };
        let c2f = pf.clone();
        let p_any = pr.iter().chain(&pf).any(|&w| w != 0);
        let c1_any = c1r.iter().chain(&c1f).any(|&w| w != 0);
        let c2_any = c2r.iter().chain(&c2f).any(|&w| w != 0);
        let plan = BandRecordPlan::for_packed(now, wf, (now - wf) as usize + 1);
        let mut g_slots: [Option<Recorded>; 3] = [None, None, None];
        let mut twins = [
            TwinBandBits {
                ring: &mut gc1_r[0],
                detached: &mut det1,
                rise: &c1r,
                fall: &c1f,
                any: c1_any,
                nz_blocks: None,
                known_same_inputs: false,
            },
            TwinBandBits {
                ring: &mut gc2_r[0],
                detached: &mut det2,
                rise: &c2r,
                fall: &c2f,
                any: c2_any,
                nz_blocks: None,
                known_same_inputs: false,
            },
        ];
        gp_r[0].record_twin_group_bits_bs_inner(
            &pr,
            &pf,
            p_any,
            0,
            &mut twins,
            plan,
            &mut g_slots,
            0,
            &[1, 2],
        );

        let mut r_slots: [Option<Recorded>; 3] = [None, None, None];
        {
            let mut empty: [TwinBandBits<'_, '_, '_>; 0] = [];
            rp_r[0].record_twin_group_bits_bs_inner(
                &pr,
                &pf,
                p_any,
                0,
                &mut empty,
                plan,
                &mut r_slots,
                0,
                &[],
            );
            rc1_r[0].record_twin_group_bits_bs_inner(
                &c1r,
                &c1f,
                c1_any,
                0,
                &mut empty,
                plan,
                &mut r_slots,
                1,
                &[],
            );
            rc2_r[0].record_twin_group_bits_bs_inner(
                &c2r,
                &c2f,
                c2_any,
                0,
                &mut empty,
                plan,
                &mut r_slots,
                2,
                &[],
            );
        }
        for idx in 0..3 {
            assert!(
                rec_eq(&g_slots[idx], &r_slots[idx]),
                "twin group Recorded mismatch idx={idx} at now={now}"
            );
        }
    }
    let _ = BitSlicedBand::new(pixels);
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "multi-batch differential test proving twin_detached re-attachment matches independent BitSlicedBand bit-for-bit across detach, expiry, re-attach, pause, and re-detach"
)]
fn wave166_twin_detached_reattach_matches_independent_bit_exact() {
    use super::counting_bs::BitSlicedBand;

    // 4 blocks (256 pixels) across 10 batches of 20 frames (frames 1..=200, 25-frame window).
    // - Block 0: detaches on frame 5 (divergent transition), re-converges on frame 8, expires by
    //            batch 5 (frame 81), MUST re-attach, then receives shared transitions (fast path),
    //            then detaches AGAIN on frame 122, expires and re-attaches again!
    // - Block 1: detaches on frame 3 via parent-only first transition (has_dir differs) — MUST NOT
    //            re-attach while has_dir differs; once child also transitions on frame 30 and runs
    //            expire, MUST re-attach!
    // - Block 2: detaches via divergent paused run — MUST NOT re-attach while pause is live;
    //            once pause & ring expire, MUST re-attach, then gets new shared paused run!
    // - Block 3: stays continuously attached (control block), then detaches late and re-attaches.
    let blocks = 4_usize;
    let pixels = blocks * 64;
    let bands = Bands::new(256);
    let bmp_words = blocks.div_ceil(64);
    let rec_eq = |a: &Option<Recorded>, b: &Option<Recorded>| -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(x), Some(y)) => {
                x.merged == y.merged
                    && x.after_a_pause == y.after_a_pause
                    && x.paused_starts == y.paused_starts
                    && x.newest.as_slice() == y.newest.as_slice()
                    && x.hist_delta == y.hist_delta
                    && x.bs_delta == y.bs_delta
            }
            _ => false,
        }
    };

    let mut twin_parent = Counter::new(256, pixels, &[6], None);
    let mut twin_child = Counter::new(256, pixels, &[10], None);
    let mut ref_parent = Counter::new(256, pixels, &[6], None);
    let mut ref_child = Counter::new(256, pixels, &[10], None);
    for c in [
        &mut twin_parent,
        &mut twin_child,
        &mut ref_parent,
        &mut ref_child,
    ] {
        c.direct = 1;
        c.enable_or_convert_bitsliced(&bands, 1);
    }
    let mut detached = vec![0_u64; bmp_words];

    let batch_len = 20_u32;
    let num_batches = 10_u32;
    let mut total_reattached = 0_usize;
    let mut saw_all_reattached_after_detach = false;
    let mut had_any_detach = false;

    for batch in 0..num_batches {
        let first_num = batch * batch_len + 1;
        let last_num = first_num + batch_len - 1;
        let first_wf = first_num.saturating_sub(24).max(1);
        let last_wf = last_num.saturating_sub(24).max(1);

        let mut tp_r = twin_parent.band_rings_raw(&bands);
        let mut tc_r = twin_child.band_rings_raw(&bands);
        let mut rp_r = ref_parent.band_rings_raw(&bands);
        let mut rc_r = ref_child.band_rings_raw(&bands);

        for r in [&mut tp_r[0], &mut tc_r[0], &mut rp_r[0], &mut rc_r[0]] {
            r.begin_batch_frames_with_undo(first_num, last_num, first_wf, true);
        }

        // Run Wave 166 periodic twin re-attachment between batches!
        let re = tp_r[0].try_reattach_detached_blocks_bs(&tc_r[0], &mut detached, first_wf);
        total_reattached += re;
        if had_any_detach && detached.iter().all(|&w| w == 0) {
            saw_all_reattached_after_detach = true;
        }

        // Block 1 must NOT re-attach before frame 30 (while has_dir differs!).
        if first_num > 5 && first_num <= 30 {
            assert_ne!(
                detached[0] & (1_u64 << 1),
                0,
                "block 1 has differing has_dir and must NOT re-attach at batch starting {first_num}"
            );
        }

        for now in first_num..=last_num {
            let wf = now.saturating_sub(24).max(1);
            let mut pr = [0_u64; 4];
            let mut pf = [0_u64; 4];
            let mut cr = [0_u64; 4];
            let mut cf = [0_u64; 4];

            match now {
                1 => {
                    pr[0] = 0x00FF;
                    cr[0] = 0x00FF;
                    pr[2] = 0x000F;
                    cr[2] = 0x000F;
                    pr[3] = 0xFFFF;
                    cr[3] = 0xFFFF;
                }
                3 => {
                    // Block 1: parent-only first transition (diverges has_dir!)
                    pr[1] = 0x0001;
                }
                5 => {
                    // Block 0: divergent falling transition (detaches block 0)
                    pf[0] = 0x00FF;
                    cf[0] = 0x000F;
                }
                8 => {
                    // Block 0: shared rising transition re-aligns last_dir
                    pr[0] = 0x00FF;
                    cr[0] = 0x00FF;
                }
                10 => {
                    // Block 3: shared falling
                    pf[3] = 0xFFFF;
                    cf[3] = 0xFFFF;
                }
                30 => {
                    // Block 1: shared rising aligns has_dir & last_dir!
                    pr[1] = 0x0001;
                    cr[1] = 0x0001;
                    // Block 2: parent-only paused falling run (since frame 1 < wf=6!)
                    pf[2] = 0x000F;
                }
                32 => {
                    // Block 2: shared falling aligns last_dir
                    pf[2] = 0x000F;
                    cf[2] = 0x000F;
                }
                // Frames 33..=100: quiet expiry window so detached blocks 0, 1, 2 re-attach!
                105 => {
                    // All blocks should be re-attached; run shared alternating transitions
                    // (exercises all_attached fast path after re-attachment + pauses!).
                    pf[0] = 0x00FF;
                    cf[0] = 0x00FF;
                    pf[1] = 0x0001;
                    cf[1] = 0x0001;
                    pr[2] = 0x000F;
                    cr[2] = 0x000F;
                    pr[3] = 0xFFFF;
                    cr[3] = 0xFFFF;
                }
                108 => {
                    pr[0] = 0x00FF;
                    cr[0] = 0x00FF;
                    pr[1] = 0x0001;
                    cr[1] = 0x0001;
                    pf[2] = 0x000F;
                    cf[2] = 0x000F;
                    pf[3] = 0xFFFF;
                    cf[3] = 0xFFFF;
                }
                112 => {
                    pf[0] = 0x00FF;
                    cf[0] = 0x00FF;
                    pf[1] = 0x0001;
                    cf[1] = 0x0001;
                    pr[2] = 0x000F;
                    cr[2] = 0x000F;
                }
                122 => {
                    // Re-detach block 0 AND detach block 3 on divergent transitions!
                    pr[0] = 0x00FF;
                    cr[0] = 0x0055;
                    pr[3] = 0x00FF;
                    cr[3] = 0x000F;
                }
                125 => {
                    // Re-align directions on blocks 0 & 3
                    pf[0] = 0x00FF;
                    cf[0] = 0x00FF;
                    pf[3] = 0x00FF;
                    cf[3] = 0x00FF;
                }
                195 => {
                    // Post second re-attachment shared burst (paused!)
                    pr[0] = 0x00FF;
                    cr[0] = 0x00FF;
                    pr[3] = 0x00FF;
                    cr[3] = 0x00FF;
                }
                198 => {
                    pf[0] = 0x00FF;
                    cf[0] = 0x00FF;
                    pf[3] = 0x00FF;
                    cf[3] = 0x00FF;
                }
                _ => {}
            }

            let p_any = pr.iter().chain(&pf).any(|&m| m != 0);
            let c_any = cr.iter().chain(&cf).any(|&m| m != 0);
            let plan = BandRecordPlan::for_packed(now, wf, (now - wf) as usize + 1);

            let mut t_slots: [Option<Recorded>; 2] = [None, None];
            let mut ns_twin = [0_u64; 4];
            let mut pn_twin = [0_u64; 4];
            let mut dep_scratch = TwinDepScratch::default();
            let mut twin = TwinBandBits {
                ring: &mut tc_r[0],
                detached: &mut detached,
                rise: &cr,
                fall: &cf,
                any: c_any,
                nz_blocks: None,
                known_same_inputs: false,
            };
            tp_r[0].record_twin_pair_bits_into_with_ns_pn(
                &pr,
                &pf,
                p_any,
                None,
                0,
                &mut twin,
                plan,
                &mut t_slots,
                0,
                1,
                &mut dep_scratch,
                Some((&mut ns_twin, &mut pn_twin)),
            );
            if detached.iter().any(|&w| w != 0) {
                had_any_detach = true;
            }

            let mut r_slots: [Option<Recorded>; 2] = [None, None];
            let mut ns_ref = [0_u64; 4];
            let mut pn_ref = [0_u64; 4];
            {
                let mut empty: [TwinBandBits<'_, '_, '_>; 0] = [];
                rp_r[0].record_twin_group_bits_bs_inner(
                    &pr,
                    &pf,
                    p_any,
                    0,
                    &mut empty,
                    plan,
                    &mut r_slots,
                    0,
                    &[],
                );
            }
            let c_old_wf = rc_r[0].bs_cur_wf;
            if c_any {
                let (cd, cp, cn) = record_bs_tile_opt_ns_pn(
                    rc_r[0].bs.as_deref_mut().unwrap(),
                    0,
                    blocks,
                    &cr,
                    &cf,
                    None,
                    now,
                    c_old_wf,
                    wf,
                    11,
                    Some((&mut ns_ref, &mut pn_ref)),
                );
                rc_r[0].bs_cur_wf = wf;
                rc_r[0].bs_last_now = now;
                if cn != 0 || cp != 0 || cd[..11].iter().any(|&d| d != 0) {
                    Recorded::accumulate_bs_delta(&mut r_slots[1], 11, now, cp, cn, &cd);
                }
            } else {
                let mut cd = [0_i32; 11];
                rc_r[0]
                    .bs
                    .as_deref_mut()
                    .unwrap()
                    .expire_tile(0, blocks, c_old_wf, wf, 11, &mut cd);
                rc_r[0].bs_cur_wf = wf;
                rc_r[0].bs_last_now = now;
                if cd[..11].iter().any(|&d| d != 0) {
                    Recorded::accumulate_bs_delta(&mut r_slots[1], 11, now, 0, 0, &cd);
                }
            }

            assert_eq!(
                ns_twin, ns_ref,
                "child new_start mismatch at frame={now} (detached={detached:?})"
            );
            assert_eq!(
                pn_twin, pn_ref,
                "child paused_new mismatch at frame={now} (detached={detached:?})"
            );
            for idx in 0..2 {
                assert!(
                    rec_eq(&t_slots[idx], &r_slots[idx]),
                    "Recorded mismatch idx={idx} at frame={now} (detached={detached:?})"
                );
            }

            // Verify find_current_run_bs parity for every pixel on every frame!
            for blk in 0..blocks {
                for bit in 0..64 {
                    let got =
                        tc_r[0].find_current_run_bs(Some((&tp_r[0], &detached)), blk, bit, now);
                    let exp = rc_r[0].find_current_run_bs(None, blk, bit, now);
                    assert_eq!(
                        got, exp,
                        "find_current_run_bs mismatch blk={blk} bit={bit} frame={now} detached={detached:?}"
                    );
                }
            }
        }

        for r in [&mut tp_r[0], &mut tc_r[0], &mut rp_r[0], &mut rc_r[0]] {
            r.finish_batch_frames(last_num, last_wf);
        }
    }

    assert!(
        total_reattached >= 4,
        "expected >=4 block re-attachments across batches, got {total_reattached}"
    );
    assert!(
        saw_all_reattached_after_detach,
        "expected twin_detached to return to all-zero after expiry!"
    );
    let _ = BitSlicedBand::new(pixels);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "differential test of record_bs_tile active-block bitmap, pure-expiry fast path, and cached detached state"
)]
fn record_bs_tile_active_bitmap_pure_expiry_and_cached_det_match_ref() {
    use super::counting_bs::{BitSlicedBand, BsDeltaAcc};

    // 1. Verify `tile_bitmap_u64` across word boundaries, aligned, and short slices.
    let bmp = [
        0xDEAD_BEEF_CAFE_BABE_u64,
        0x0123_4567_89AB_CDEF_u64,
        0xF0E1_D2C3_B4A5_9687_u64,
    ];
    for (blk0, n) in [
        (0, 60),
        (60, 60),
        (64, 64),
        (60, 4),
        (63, 64),
        (1, 1),
        (127, 64),
    ] {
        let got = tile_bitmap_u64(&bmp, blk0, n);
        let mut exp = 0_u64;
        for i in 0..n {
            let b = blk0 + i;
            if ((bmp[b >> 6] >> (b & 63)) & 1) != 0 {
                exp |= 1_u64 << i;
            }
        }
        assert_eq!(got, exp, "tile_bitmap_u64 mismatch blk0={blk0} n={n}");
    }

    // 2. Differential `record_bs_tile` (sparse, pure-expiry, simultaneous exp+tr, word-crossing
    //    `blk0=60, n=60` AND multi-chunk `n=96 > 64`) vs scalar per-block `record_block_acc`.
    let mut seed = 0xC007_1730_u64;
    let mut next = || -> u64 {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        seed
    };

    for (total_blocks, blk0, blk1, write_ns_pn) in [
        (128_usize, 60_usize, 120_usize, false),
        (128_usize, 60_usize, 120_usize, true),
        (128_usize, 0_usize, 96_usize, true),
    ] {
        let n = blk1 - blk0;
        let pixels = total_blocks * RING_BLOCK;
        let mut bs_fast = BitSlicedBand::new(pixels);
        let mut bs_ref = BitSlicedBand::new(pixels);
        let mut cur_wf = 1_u32;
        let mut saw_pure_expiry = false;

        for frame in 1_u32..=80 {
            let new_wf = frame.saturating_sub(10).max(1);
            let mut rise = vec![0_u64; n];
            let mut fall = vec![0_u64; n];
            // Sparse transitions (~4 active blocks) so many blocks hit pure-expiry when `new_wf` advances.
            for _ in 0..4 {
                let t = usize::try_from(next() % (n as u64)).expect("fits");
                let bits = next() & 0x0F0F_0F0F_0F0F_0F0F;
                if (next() & 1) == 0 {
                    rise[t] |= bits;
                } else {
                    fall[t] |= bits & !rise[t];
                }
            }
            if frame >= 12 {
                // Force at least one pure-expiry frame where active blocks don't overlap old starts.
                if frame % 5 == 0 {
                    rise.fill(0);
                    fall.fill(0);
                    rise[0] = 1;
                    saw_pure_expiry = true;
                }
            }

            let mut fast_ns = vec![0xAA_u64; n];
            let mut fast_pn = vec![0xBB_u64; n];
            let (fd, fp, fnm) = if write_ns_pn {
                record_bs_tile::<true>(
                    &mut bs_fast,
                    blk0,
                    blk1,
                    &rise,
                    &fall,
                    None,
                    frame,
                    cur_wf,
                    new_wf,
                    11,
                    &mut fast_ns,
                    &mut fast_pn,
                )
            } else {
                record_bs_tile::<false>(
                    &mut bs_fast,
                    blk0,
                    blk1,
                    &rise,
                    &fall,
                    None,
                    frame,
                    cur_wf,
                    new_wf,
                    11,
                    &mut [],
                    &mut [],
                )
            };

            let mut ref_acc = BsDeltaAcc::default();
            let mut ref_ns = vec![0_u64; n];
            let mut ref_pn = vec![0_u64; n];
            let mut ref_newest = 0_u16;
            let all_levels = bs_all_levels_mask(11);
            for t in 0..n {
                let blk = blk0 + t;
                let (ns, pn) = bs_ref.record_block_acc(
                    blk,
                    rise[t],
                    fall[t],
                    frame,
                    cur_wf,
                    new_wf,
                    11,
                    &mut ref_acc,
                );
                ref_ns[t] = ns;
                ref_pn[t] = pn;
                if ns != 0 && ref_newest != all_levels {
                    ref_newest |= bs_active_levels_mask(&bs_ref.core[blk].cnt, 11);
                }
            }
            let (rd, rp) = ref_acc.flush();
            assert_eq!(fd, rd, "delta mismatch frame={frame} blk0={blk0} n={n}");
            assert_eq!(fp, rp, "paused mismatch frame={frame} blk0={blk0} n={n}");
            assert_eq!(
                fnm, ref_newest,
                "newest mismatch frame={frame} blk0={blk0} n={n}"
            );
            if write_ns_pn {
                for t in 0..n {
                    if (rise[t] | fall[t]) != 0 {
                        assert_eq!(
                            fast_ns[t], ref_ns[t],
                            "ns mismatch frame={frame} blk0={blk0} n={n} t={t}"
                        );
                        assert_eq!(
                            fast_pn[t], ref_pn[t],
                            "pn mismatch frame={frame} blk0={blk0} n={n} t={t}"
                        );
                    }
                }
            }
            cur_wf = new_wf;
        }
        assert!(saw_pure_expiry);
    }

    // 3. Reused tile `BandRing` verifying cached `bs_det_state` transitions:
    //    UNKNOWN -> NONE -> (newly detached) -> MIXED -> (all detached) -> ALL.
    let total_blocks = 128_usize;
    let blk0 = 60_usize;
    let blk1 = 120_usize;
    let n = blk1 - blk0;
    let pixels = total_blocks * RING_BLOCK;
    let mut p_cached = BitSlicedBand::new(pixels);
    let mut c_cached = BitSlicedBand::new(pixels);
    let mut p_fresh = BitSlicedBand::new(pixels);
    let mut c_fresh = BitSlicedBand::new(pixels);
    let mut det_cached = vec![0_u64; total_blocks.div_ceil(64)];
    let mut det_fresh = vec![0_u64; total_blocks.div_ceil(64)];

    let mut p_ring_cached = BandRing {
        heads: &mut [],
        spill: &mut [],
        spill_active: &mut [],
        uniform: &mut [],
        places: RingPlaces::Wide(Vec::new()),
        close: None,
        block_newest: &mut [],
        direct: 1,
        bs: Some(&mut p_cached),
        bs_blk0: blk0,
        bs_blk1: blk1,
        bs_ring: 7,
        bs_cur_wf: 1,
        bs_last_now: 0,
        bs_band_newest: [0; 11],
        bs_det_state: BS_DET_UNKNOWN,
    };
    let mut c_ring_cached = BandRing {
        heads: &mut [],
        spill: &mut [],
        spill_active: &mut [],
        uniform: &mut [],
        places: RingPlaces::Wide(Vec::new()),
        close: None,
        block_newest: &mut [],
        direct: 1,
        bs: Some(&mut c_cached),
        bs_blk0: blk0,
        bs_blk1: blk1,
        bs_ring: 11,
        bs_cur_wf: 1,
        bs_last_now: 0,
        bs_band_newest: [0; 11],
        bs_det_state: BS_DET_UNKNOWN,
    };

    let mut cur_wf = 1_u32;
    let mut last_now = 0_u32;
    for frame in 1_u32..=25 {
        let new_wf = frame.saturating_sub(6).max(1);
        let mut pr = vec![0_u64; n];
        let mut pf = vec![0_u64; n];
        let mut cr = vec![0_u64; n];
        let mut cf = vec![0_u64; n];
        if frame <= 6 {
            // All attached (`NONE`): identical parent & child transitions.
            pr[2] = 0x0F;
            cr[2] = 0x0F;
        } else if frame <= 14 {
            // Partially detached (`MIXED`): diverge on block 5.
            pr[2] = 0x0F;
            cr[2] = 0x0F;
            cr[5] = if frame % 2 == 0 { 0x30 } else { 0 };
            pf[5] = if frame % 2 == 1 { 0x03 } else { 0 };
        } else {
            // Diverge on every block so tile transitions to `ALL`.
            for t in 0..n {
                pr[t] = u64::from(frame % 2 == 0);
                cf[t] = if frame % 2 == 0 { 2 } else { 1 };
            }
        }
        let p_any = pr.iter().any(|&w| w != 0) || pf.iter().any(|&w| w != 0);
        let c_any = cr.iter().any(|&w| w != 0) || cf.iter().any(|&w| w != 0);
        let plan = BandRecordPlan {
            now: frame,
            window_from: new_wf,
            keep_floor: 0,
            merge_from: None,
            edge_frames: None,
            hist_span: 1,
            track_hist: true,
        };
        let mut slots_cached = [None, None];
        let mut slots_fresh = [None, None];
        let mut ns_c = vec![0_u64; n];
        let mut pn_c = vec![0_u64; n];
        let mut ns_f = vec![0_u64; n];
        let mut pn_f = vec![0_u64; n];
        {
            let mut twin = TwinBandBits {
                ring: &mut c_ring_cached,
                rise: &cr,
                fall: &cf,
                any: c_any,
                nz_blocks: None,
                known_same_inputs: false,
                detached: &mut det_cached,
            };
            p_ring_cached.record_twin_pair_bits_bs(
                &pr,
                &pf,
                p_any,
                None,
                blk0,
                &mut twin,
                plan,
                &mut slots_cached,
                0,
                1,
                Some((&mut ns_c, &mut pn_c)),
            );
        }
        {
            let mut p_ring_f = BandRing {
                heads: &mut [],
                spill: &mut [],
                spill_active: &mut [],
                uniform: &mut [],
                places: RingPlaces::Wide(Vec::new()),
                close: None,
                block_newest: &mut [],
                direct: 1,
                bs: Some(&mut p_fresh),
                bs_blk0: blk0,
                bs_blk1: blk1,
                bs_ring: 7,
                bs_cur_wf: cur_wf,
                bs_last_now: last_now,
                bs_band_newest: [0; 11],
                bs_det_state: BS_DET_UNKNOWN,
            };
            let mut c_ring_f = BandRing {
                heads: &mut [],
                spill: &mut [],
                spill_active: &mut [],
                uniform: &mut [],
                places: RingPlaces::Wide(Vec::new()),
                close: None,
                block_newest: &mut [],
                direct: 1,
                bs: Some(&mut c_fresh),
                bs_blk0: blk0,
                bs_blk1: blk1,
                bs_ring: 11,
                bs_cur_wf: cur_wf,
                bs_last_now: last_now,
                bs_band_newest: [0; 11],
                bs_det_state: BS_DET_UNKNOWN,
            };
            let mut twin = TwinBandBits {
                ring: &mut c_ring_f,
                rise: &cr,
                fall: &cf,
                any: c_any,
                nz_blocks: None,
                known_same_inputs: false,
                detached: &mut det_fresh,
            };
            p_ring_f.record_twin_pair_bits_bs(
                &pr,
                &pf,
                p_any,
                None,
                blk0,
                &mut twin,
                plan,
                &mut slots_fresh,
                0,
                1,
                Some((&mut ns_f, &mut pn_f)),
            );
        }
        assert_eq!(det_cached, det_fresh);
        assert_eq!(ns_c, ns_f);
        assert_eq!(pn_c, pn_f);
        assert_eq!(slots_cached[0].is_some(), slots_fresh[0].is_some());
        assert_eq!(slots_cached[1].is_some(), slots_fresh[1].is_some());
        if let (Some(a), Some(b)) = (&slots_cached[0], &slots_fresh[0]) {
            assert_eq!(a.bs_delta, b.bs_delta);
            assert_eq!(a.paused_starts, b.paused_starts);
            assert_eq!(a.newest.as_slice(), b.newest.as_slice());
        }
        if let (Some(a), Some(b)) = (&slots_cached[1], &slots_fresh[1]) {
            assert_eq!(a.bs_delta, b.bs_delta);
            assert_eq!(a.paused_starts, b.paused_starts);
            assert_eq!(a.newest.as_slice(), b.newest.as_slice());
        }
        cur_wf = new_wf;
        last_now = frame;
    }
    assert_eq!(c_ring_cached.bs_det_state, BS_DET_ALL);
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "differential test verifying lvl=6-only coarse tiles vs full multi-level coarse tiles across mixed counts and no-write frames"
)]
fn wave177_lvl6_only_coarse_tiles_matches_multi_level_bit_exact() {
    let width = 256_usize;
    let height = 128_usize; // 8 bands
    let num_bands = height / crate::bands::BAND_ROWS;
    let words_per_band = crate::bands::BAND_ROWS * (width / 64);
    let bands =
        Bands::with_threads(width, core::num::NonZeroUsize::new(4).expect("nz")).expect("pool");

    let mut counter = Counter::new(u32::try_from(width).unwrap(), width * height, &[6], None);
    counter.direct = 1;
    counter.enable_or_convert_bitsliced(&bands, 1);
    assert!(counter.is_bitsliced());

    let mut seed = 0x51A7_9C33_4421_BEEF_u64;
    let mut next_u64 = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };

    let mut frame_no = 1_u32;
    for batch in 0..3_usize {
        const K: usize = 16;
        type PackedBandFrame = Vec<Option<(Vec<u64>, Vec<u64>)>>;
        let mut plans = Vec::with_capacity(K);
        let mut windows = Vec::with_capacity(K);
        let mut band_wrote = vec![[false; K]; num_bands];
        let mut packed_frames: Vec<PackedBandFrame> = Vec::with_capacity(K);
        #[expect(
            clippy::needless_range_loop,
            reason = "test loop populates band_wrote[b][f] across frames and bands"
        )]
        for f in 0..K {
            let wf = frame_no.saturating_sub(24).max(1);
            plans.push(BandRecordPlan::for_packed(frame_no, wf, 25));
            windows.push((frame_no, wf));
            let mut per_band = Vec::with_capacity(num_bands);
            for b in 0..num_bands {
                // Leave some bands unwritten on intermediate frames to exercise per-level copy_from reuse.
                if (f == 4 || f == 5 || f == 10 || f == 11) && b % 2 == 0 {
                    per_band.push(None);
                    continue;
                }
                let mut rise = vec![0_u64; words_per_band];
                let mut fall = vec![0_u64; words_per_band];
                let mut any = false;
                for i in 0..words_per_band {
                    if b == 7 && batch == 0 {
                        continue; // Keep band 7 empty in batch 0.
                    }
                    let mask = next_u64() & next_u64();
                    if mask != 0 {
                        if frame_no % 2 == 1 {
                            rise[i] = mask;
                        } else {
                            fall[i] = mask;
                        }
                        any = true;
                    }
                }
                if any {
                    band_wrote[b][f] = true;
                    per_band.push(Some((rise, fall)));
                } else {
                    per_band.push(None);
                }
            }
            packed_frames.push(per_band);
            frame_no += 1;
        }

        let first_num = plans[0].now;
        let last_num = plans[K - 1].now;
        let first_wf = plans[0].window_from;
        let last_wf = plans[K - 1].window_from;
        let rings = counter.band_rings_raw(&bands);
        let jobs: Vec<_> = rings.into_iter().enumerate().collect();
        let band_recs = bands.run(jobs, |(b, mut ring)| {
            ring.begin_batch_frames(first_num, last_num, first_wf);
            let mut out = Vec::with_capacity(K);
            for f in 0..K {
                let rec = if let Some((ref r, ref fl)) = packed_frames[f][b] {
                    ring.record_packed_bits(r, fl, plans[f])
                } else {
                    ring.expire_band_packed(plans[f])
                };
                out.push(rec);
            }
            ring.finish_batch_frames(last_num, last_wf);
            out
        });
        let mut recs_by_f: Vec<Vec<(usize, Recorded)>> = (0..K).map(|_| Vec::new()).collect();
        for (b, per_f) in band_recs.into_iter().enumerate() {
            for (f, r) in per_f.into_iter().enumerate() {
                if let Some(rec) = r {
                    recs_by_f[f].push((b, rec));
                }
            }
        }
        let mut band_hist_f = Vec::with_capacity(K);
        for (f, recs) in recs_by_f.into_iter().enumerate() {
            counter.apply_batch_frame_record(plans[f], recs);
            band_hist_f.push(counter.snapshot_band_hist_totals());
        }

        let full_mask = vec![(1_u32 << K) - 1; num_bands];
        let lvls_all = vec![0x7F_u8; K];
        let lvls_only6 = vec![1_u8 << 6; K];
        let ct_all = counter.coarse_tiles_batch_multi_level::<K>(
            &windows,
            &lvls_all,
            &full_mask,
            &band_hist_f,
            &band_wrote,
            &bands,
        );
        let ct_only6 = counter.coarse_tiles_batch_multi_level::<K>(
            &windows,
            &lvls_only6,
            &full_mask,
            &band_hist_f,
            &band_wrote,
            &bands,
        );
        for f in 0..K {
            let a = ct_all[f][6].as_ref().expect("lvl 6 in all");
            let b = ct_only6[f][6].as_ref().expect("lvl 6 in only6");
            let ref_c = counter.coarse_tiles_at_frame_level(
                6,
                windows[f].0,
                windows[f].1,
                f + 1 == K,
                None,
                &band_hist_f[f],
                &bands,
            );
            assert_eq!(b.total(), a.total(), "batch={batch} f={f} total mismatch");
            assert_eq!(
                b.total(),
                ref_c.total(),
                "batch={batch} f={f} ref total mismatch"
            );
            for &(ww, wh) in &[(64_u32, 32_u32), (85, 48), (128, 64)] {
                assert_eq!(
                    b.max_window_bounds(ww, wh),
                    a.max_window_bounds(ww, wh),
                    "batch={batch} f={f} ({ww}x{wh}) bounds mismatch"
                );
                assert_eq!(
                    b.max_window_bounds(ww, wh),
                    ref_c.max_window_bounds(ww, wh),
                    "batch={batch} f={f} ({ww}x{wh}) ref bounds mismatch"
                );
                let lim = b.total() / 4;
                assert_eq!(
                    b.plan_densest_window(ww, wh, |n| n > lim),
                    a.plan_densest_window(ww, wh, |n| n > lim),
                    "batch={batch} f={f} ({ww}x{wh}) plan mismatch"
                );
            }
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "differential test comparing band-outer BandCntWalker failing-frame eval against per-frame WCAG and Trace reference paths"
)]
fn wave177_batch_failing_band_eval_matches_per_frame_wcag_and_trace() {
    for &(width, height) in &[(1920_usize, 144_usize), (256_usize, 128_usize)] {
        let num_bands = height / crate::bands::BAND_ROWS;
        let words_per_band = crate::bands::BAND_ROWS * (width / 64);
        let boxes_val = super::balance::Boxes::new(
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let bands =
            Bands::with_threads(width, core::num::NonZeroUsize::new(4).expect("nz")).expect("pool");
        let mut counter = Counter::new(u32::try_from(width).unwrap(), width * height, &[6], None);
        counter.direct = 1;
        counter.enable_or_convert_bitsliced(&bands, 1);

        let mut seed = 0xCAFE_BABE_1029_3847_u64 ^ (width as u64);
        let mut next_u64 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        // Run 2 batches so pixels reach cnt >= 7, with genuine pauses and pause_undo overwrites
        // (window span 12 frames so pixels idle for >12 frames receive paused runs, and a second
        // pause inside the same batch triggers `pause_undo`), plus filtered overrides.
        let mut frame_no = 1_u32;
        for batch in 0..3_usize {
            const K: usize = 14;
            type PackedFrameBands = Vec<Option<(Vec<u64>, Vec<u64>)>>;
            let mut plans = Vec::with_capacity(K);
            let mut packed_f: Vec<PackedFrameBands> = Vec::with_capacity(K);
            let mut filt_f: Vec<Option<PackedFrameBands>> = Vec::with_capacity(K);
            for f in 0..K {
                let wf = frame_no.saturating_sub(11).max(1);
                plans.push(BandRecordPlan::for_packed(frame_no, wf, 12));
                let mut per_band = Vec::with_capacity(num_bands);
                let mut filt_band = Vec::with_capacity(num_bands);
                let has_filt = f % 3 == 1;
                for b in 0..num_bands {
                    let mut rise = vec![0_u64; words_per_band];
                    let mut fall = vec![0_u64; words_per_band];
                    let mut any = false;
                    // Concentrate dense flashes on bands 1..num_bands-1 so band 0 stays empty;
                    // leave some words sparse so they go idle >12 frames and trigger paused runs.
                    if b > 0 && !(batch == 2 && f == 3) {
                        for i in 0..words_per_band {
                            let m = if i % 4 == 0 && !(2..=11).contains(&f) {
                                !0_u64
                            } else if i % 4 == 0 {
                                0
                            } else {
                                next_u64() | next_u64()
                            };
                            if m != 0 {
                                if frame_no % 2 == 1 {
                                    rise[i] = m;
                                } else {
                                    fall[i] = m;
                                }
                                any = true;
                            }
                        }
                    }
                    if any {
                        if has_filt && b == 2 {
                            let fr: Vec<u64> =
                                rise.iter().map(|&w| w & 0x0F0F_0F0F_0F0F_0F0F).collect();
                            let ff: Vec<u64> =
                                fall.iter().map(|&w| w & 0x0F0F_0F0F_0F0F_0F0F).collect();
                            filt_band.push(Some((fr, ff)));
                        } else {
                            filt_band.push(None);
                        }
                        per_band.push(Some((rise, fall)));
                    } else {
                        filt_band.push(None);
                        per_band.push(None);
                    }
                }
                packed_f.push(per_band);
                filt_f.push(has_filt.then_some(filt_band));
                frame_no += 1;
            }

            let first_num = plans[0].now;
            let last_num = plans[K - 1].now;
            let first_wf = plans[0].window_from;
            let last_wf = plans[K - 1].window_from;
            let rings = counter.band_rings_raw(&bands);
            let jobs: Vec<_> = rings.into_iter().enumerate().collect();
            let band_recs = bands.run(jobs, |(b, mut ring)| {
                ring.begin_batch_frames(first_num, last_num, first_wf);
                let mut out = Vec::with_capacity(K);
                for f in 0..K {
                    let src = filt_f[f]
                        .as_ref()
                        .and_then(|fb| fb[b].as_ref())
                        .or(packed_f[f][b].as_ref());
                    let rec = if let Some((r, fl)) = src {
                        ring.record_packed_bits(r, fl, plans[f])
                    } else {
                        ring.expire_band_packed(plans[f])
                    };
                    out.push(rec);
                }
                ring.finish_batch_frames(last_num, last_wf);
                out
            });
            let mut recs_by_f: Vec<Vec<(usize, Recorded)>> = (0..K).map(|_| Vec::new()).collect();
            for (b, per_f) in band_recs.into_iter().enumerate() {
                for (f, r) in per_f.into_iter().enumerate() {
                    if let Some(rec) = r {
                        recs_by_f[f].push((b, rec));
                    }
                }
            }
            let mut band_hist_f = Vec::with_capacity(K);
            let mut band_ge7_f = Vec::with_capacity(K);
            for (f, recs) in recs_by_f.into_iter().enumerate() {
                counter.apply_batch_frame_record(plans[f], recs);
                band_hist_f.push(counter.snapshot_band_hist_totals());
                band_ge7_f.push(
                    (0..num_bands)
                        .map(|b| counter.band_hist_total_at(b, 6))
                        .collect::<Vec<u32>>(),
                );
            }

            // Pick all frames that have at least one active pixel at place 6 (`cnt >= 7`).
            let active_fs: Vec<usize> = (0..K)
                .filter(|&f| band_ge7_f[f].iter().any(|&c| c > 0))
                .collect();
            if active_fs.is_empty() {
                continue;
            }

            // 1. Verify WCAG mode (`pause_window = Some(win)`, stride 7 offset 6, with `filtered`).
            let win = Bounds {
                left: 33,
                top: 19,
                right: u32::try_from((width / 2).max(97)).unwrap(),
                bottom: u32::try_from((height - 17).max(60)).unwrap(),
            };
            let wcag_queries: Vec<BatchFailingQuery<'_>> = active_fs
                .iter()
                .map(|&f| BatchFailingQuery {
                    target_frame: plans[f].now,
                    target_wf: plans[f].window_from,
                    need_pause: true,
                    pause_window: Some(win),
                    need_balance: true,
                    packed: Some(packed_f[f].as_slice()),
                    filtered: filt_f[f].as_deref(),
                    band_hist: band_hist_f[f].as_slice(),
                    band_hist_stride: 7,
                    band_hist_offset: 6,
                })
                .collect();
            let wcag_evals = counter.batch_failing_band_eval(6, boxes_val, &wcag_queries, &bands);
            for (&f, ev) in active_fs.iter().zip(&wcag_evals) {
                let tf = plans[f].now;
                let twf = plans[f].window_from;
                let ref_bounds = counter.bounds_at_frame(None, 6, tf, twf);
                let ref_bal = boxes_val.measure_packed_at_frame(
                    &counter,
                    None,
                    6,
                    tf,
                    twf,
                    &packed_f[f],
                    filt_f[f].as_deref(),
                    &bands,
                );
                let ref_win_wo = counter.count_window_without_paused_at_frame(win, 7, tf, twf);
                let ref_area = counter.flash_area_at_frame_parallel(None, 6, None, tf, twf, &bands);
                assert_eq!(
                    ev.bounds, ref_bounds,
                    "WCAG w={width} b={batch} f={f} bounds"
                );
                assert_eq!(
                    ev.balanced, ref_bal,
                    "WCAG w={width} b={batch} f={f} balanced"
                );
                assert_eq!(
                    ev.window_without_pause, ref_win_wo,
                    "WCAG w={width} b={batch} f={f} win_wo"
                );
                assert_eq!(
                    ev.total_without_pause, ref_area.under[1],
                    "WCAG w={width} b={batch} f={f} total_wo"
                );
                assert_eq!(
                    ev.total_active, ref_area.pixels,
                    "WCAG w={width} b={batch} f={f} total_active"
                );
            }

            // 2. Verify Trace mode (`pause_window = None`, stride 1 offset 0, `filtered = None`).
            let trace_queries: Vec<BatchFailingQuery<'_>> = active_fs
                .iter()
                .map(|&f| BatchFailingQuery {
                    target_frame: plans[f].now,
                    target_wf: plans[f].window_from,
                    need_pause: true,
                    pause_window: None,
                    need_balance: true,
                    packed: Some(packed_f[f].as_slice()),
                    filtered: None,
                    band_hist: band_ge7_f[f].as_slice(),
                    band_hist_stride: 1,
                    band_hist_offset: 0,
                })
                .collect();
            let trace_evals = counter.batch_failing_band_eval(6, boxes_val, &trace_queries, &bands);
            for (&f, ev) in active_fs.iter().zip(&trace_evals) {
                let tf = plans[f].now;
                let twf = plans[f].window_from;
                let ref_bounds = counter.bounds_at_frame(None, 6, tf, twf);
                let ref_bal = boxes_val.measure_packed_at_frame(
                    &counter,
                    None,
                    6,
                    tf,
                    twf,
                    &packed_f[f],
                    None,
                    &bands,
                );
                let ref_any_wo = counter.any_without_pause_at_frame(6, tf, twf);
                assert_eq!(
                    ev.bounds, ref_bounds,
                    "Trace w={width} b={batch} f={f} bounds"
                );
                assert_eq!(
                    ev.balanced, ref_bal,
                    "Trace w={width} b={batch} f={f} balanced"
                );
                assert_eq!(
                    ev.any_without_pause, ref_any_wo,
                    "Trace w={width} b={batch} f={f} any_wo"
                );
            }
        }
    }
}

/// Wave 181 differential test of `record_twin_pair_mixed_bs` (1-word `u64` bitmap path with
/// `nz_blocks` + `known_same_inputs` on tile-major `tile_blocks = 60` storage) AND inline
/// empty-tile fast skip (`can_skip_empty_tile_bs` / `try_skip_empty_tile_bs`) against
/// `record_twin_pair_mixed_bs_slow` across all attached/detached/re-attached/empty-tile cases.
#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "differential test of Wave 181 1-word u64 bitmap mixed twin path, known_same_inputs, and empty-tile fast skip"
)]
fn wave181_mixed_u64_bitmap_nz_known_same_and_empty_skip_match_slow_ref() {
    use super::counting_bs::BitSlicedBand;
    let width = 1920_usize;
    let tile_blocks = 60_usize; // 1080p 2-row tile!
    let num_tiles = 4_usize; // 240 blocks across 4 tiles
    let pixels = num_tiles * tile_blocks * RING_BLOCK;
    let num_blocks = pixels / RING_BLOCK;
    let _ = width;

    let mut p_fast = BitSlicedBand::new_tiled(pixels, tile_blocks);
    let mut c_fast = BitSlicedBand::new_tiled(pixels, tile_blocks);
    let mut p_slow = BitSlicedBand::new_tiled(pixels, tile_blocks);
    let mut c_slow = BitSlicedBand::new_tiled(pixels, tile_blocks);
    let mut det_fast = vec![0_u64; num_blocks.div_ceil(64)];
    let mut det_slow = vec![0_u64; num_blocks.div_ceil(64)];

    p_fast.begin_batch_frames(1, 50, 1);
    c_fast.begin_batch_frames(1, 50, 1);
    p_slow.begin_batch_frames(1, 50, 1);
    c_slow.begin_batch_frames(1, 50, 1);

    let mut seed = 0x181C_0077_9911_u64;
    let mut next_u64 = || -> u64 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        seed
    };
    let mut cur_wf = 1_u32;
    let mut last_now = 0_u32;
    let mut saw_empty_skip = false;
    let mut saw_known_same = false;
    let mut saw_mixed_fast = false;

    for frame in 1_u32..=45 {
        let new_wf = if frame <= 10 { 1 } else { frame - 9 };
        let plan = BandRecordPlan::for_packed(frame, new_wf, (frame - new_wf) as usize + 1);

        for tile in 0..num_tiles {
            let blk0 = tile * tile_blocks;
            let blk1 = blk0 + tile_blocks;
            let n = tile_blocks;

            let mut p_rise = vec![0_u64; n];
            let mut p_fall = vec![0_u64; n];
            let mut c_rise = vec![0_u64; n];
            let mut c_fall = vec![0_u64; n];

            // Mix of scenarios across frames and tiles:
            // - Empty tiles (some with expiring starts, some without!)
            // - Identical inputs (`known_same_inputs = true`)
            // - Partial divergence (newly detaching on both, parent-only, child-only)
            let mode = (frame as usize + tile) % 6;
            let known_same = match mode {
                0 => {
                    // Empty tile (0 transitions for both parent & child)
                    true
                }
                1 | 2 => {
                    // Identical sparse transitions
                    for i in (0..n).step_by(7) {
                        let m = next_u64();
                        if frame & 1 != 0 {
                            p_rise[i] = m;
                            c_rise[i] = m;
                        } else {
                            p_fall[i] = m;
                            c_fall[i] = m;
                        }
                    }
                    true
                }
                3 => {
                    // Mixed: some blocks equal, some diverge!
                    for i in (0..n).step_by(5) {
                        let m = next_u64();
                        p_rise[i] = m;
                        c_rise[i] = if i % 10 == 0 {
                            m
                        } else {
                            m & 0x00FF_00FF_00FF_00FF
                        };
                    }
                    false
                }
                4 => {
                    // Parent-only transitions (child empty!)
                    for i in (1..n).step_by(11) {
                        p_fall[i] = next_u64();
                    }
                    false
                }
                _ => {
                    // Child-only transitions (parent empty!)
                    for i in (2..n).step_by(13) {
                        c_rise[i] = next_u64();
                    }
                    false
                }
            };

            let mk_nz = |r: &[u64], f: &[u64]| -> u64 {
                let mut m = 0_u64;
                for i in 0..n {
                    if (r[i] | f[i]) != 0 {
                        m |= 1_u64 << i;
                    }
                }
                m
            };
            let p_nz = mk_nz(&p_rise, &p_fall);
            let c_nz = mk_nz(&c_rise, &c_fall);
            let p_any = p_nz != 0;
            let c_any = c_nz != 0;

            let mut fast_ns = vec![0xAA_u64; n];
            let mut fast_pn = vec![0xBB_u64; n];
            let mut slow_ns = vec![0xAA_u64; n];
            let mut slow_pn = vec![0xBB_u64; n];

            let mut fast_slots: [Option<Recorded>; 2] = [None, None];
            let mut slow_slots: [Option<Recorded>; 2] = [None, None];

            // Fast path: inline empty-tile fast skip OR `record_twin_pair_bits_bs` (with `nz_blocks` & `known_same_inputs`)!
            let mut p_ring_fast = BandRing {
                heads: &mut [],
                spill: &mut [],
                spill_active: &mut [],
                uniform: &mut [],
                places: RingPlaces::Wide(Vec::new()),
                close: None,
                block_newest: &mut [],
                direct: 1,
                bs: Some(&mut p_fast),
                bs_blk0: blk0,
                bs_blk1: blk1,
                bs_ring: 7,
                bs_cur_wf: cur_wf,
                bs_last_now: last_now,
                bs_band_newest: [0; 11],
                bs_det_state: BS_DET_UNKNOWN,
            };
            let mut c_ring_fast = BandRing {
                heads: &mut [],
                spill: &mut [],
                spill_active: &mut [],
                uniform: &mut [],
                places: RingPlaces::Wide(Vec::new()),
                close: None,
                block_newest: &mut [],
                direct: 1,
                bs: Some(&mut c_fast),
                bs_blk0: blk0,
                bs_blk1: blk1,
                bs_ring: 11,
                bs_cur_wf: cur_wf,
                bs_last_now: last_now,
                bs_band_newest: [0; 11],
                bs_det_state: BS_DET_UNKNOWN,
            };
            if !p_any
                && !c_any
                && p_ring_fast.can_skip_empty_tile_bs(plan)
                && c_ring_fast.can_skip_empty_tile_bs(plan)
            {
                saw_empty_skip = true;
                p_ring_fast.advance_empty_tile_bs(plan);
                c_ring_fast.advance_empty_tile_bs(plan);
            } else {
                if known_same && p_any && c_any {
                    saw_known_same = true;
                }
                let det_st = compute_det_state(&det_fast, blk0, blk1);
                if det_st == BS_DET_MIXED && (p_any || c_any) {
                    saw_mixed_fast = true;
                }
                let mut twin_fast = TwinBandBits {
                    ring: &mut c_ring_fast,
                    rise: &c_rise,
                    fall: &c_fall,
                    any: c_any,
                    nz_blocks: Some(c_nz),
                    known_same_inputs: known_same,
                    detached: &mut det_fast,
                };
                p_ring_fast.record_twin_pair_bits_bs(
                    &p_rise,
                    &p_fall,
                    p_any,
                    Some(p_nz),
                    blk0,
                    &mut twin_fast,
                    plan,
                    &mut fast_slots,
                    0,
                    1,
                    Some((&mut fast_ns, &mut fast_pn)),
                );
            }

            // Slow reference: `record_twin_pair_mixed_bs_slow` directly!
            let (pd, pp, pn, cd, cp, cn, _) = record_twin_pair_mixed_bs_slow(
                &mut p_slow,
                &mut c_slow,
                &mut det_slow,
                blk0,
                blk1,
                7,
                11,
                &p_rise,
                &p_fall,
                p_any,
                &c_rise,
                &c_fall,
                c_any,
                frame,
                cur_wf,
                new_wf,
                last_now,
                new_wf > cur_wf && new_wf != cur_wf + 1,
                Some((&mut slow_ns, &mut slow_pn)),
            );
            if pn != 0 || pp != 0 || pd[..7].iter().any(|&d| d != 0) {
                Recorded::accumulate_bs_delta(&mut slow_slots[0], 7, frame, pp, pn & 0x7F, &pd);
            }
            if cn != 0 || cp != 0 || cd[..11].iter().any(|&d| d != 0) {
                Recorded::accumulate_bs_delta(&mut slow_slots[1], 11, frame, cp, cn & 0x7FF, &cd);
            }

            assert_eq!(
                det_fast, det_slow,
                "detached mismatch frame={frame} tile={tile}"
            );
            for s in 0..2 {
                let ring_n = if s == 0 { 7 } else { 11 };
                match (&fast_slots[s], &slow_slots[s]) {
                    (None, None) => {}
                    (Some(a), Some(b)) => {
                        assert_eq!(a.bs_delta, b.bs_delta, "delta s={s} f={frame} t={tile}");
                        assert_eq!(
                            a.paused_starts, b.paused_starts,
                            "paused s={s} f={frame} t={tile}"
                        );
                        for p in 5..ring_n {
                            assert_eq!(
                                a.newest_at(p),
                                b.newest_at(p),
                                "newest s={s} p={p} f={frame} t={tile}"
                            );
                        }
                    }
                    (Some(_), None) | (None, Some(_)) => {
                        panic!("slot presence mismatch s={s} f={frame} t={tile}")
                    }
                }
            }
            if c_any {
                for t in 0..n {
                    if (c_rise[t] | c_fall[t]) != 0 {
                        assert_eq!(
                            fast_ns[t], slow_ns[t],
                            "ns mismatch f={frame} t={tile} b={t}"
                        );
                        assert_eq!(
                            fast_pn[t], slow_pn[t],
                            "pn mismatch f={frame} t={tile} b={t}"
                        );
                    }
                }
            }
            for blk in blk0..blk1 {
                assert_eq!(
                    p_fast.core[blk].cnt, p_slow.core[blk].cnt,
                    "parent cnt f={frame} blk={blk}"
                );
                if (det_fast[blk >> 6] >> (blk & 63)) & 1 != 0 {
                    assert_eq!(
                        c_fast.core[blk].cnt, c_slow.core[blk].cnt,
                        "child cnt f={frame} blk={blk}"
                    );
                }
            }
        }
        p_fast.cur_wf = new_wf;
        p_fast.last_now = frame;
        c_fast.cur_wf = new_wf;
        c_fast.last_now = frame;
        p_slow.cur_wf = new_wf;
        p_slow.last_now = frame;
        c_slow.cur_wf = new_wf;
        c_slow.last_now = frame;
        cur_wf = new_wf;
        last_now = frame;

        // Periodically re-attach identical detached blocks!
        if frame == 25 {
            let r_fast = p_fast.try_reattach_detached_blocks(&c_fast, &mut det_fast, new_wf);
            let r_slow = p_slow.try_reattach_detached_blocks(&c_slow, &mut det_slow, new_wf);
            assert_eq!(r_fast, r_slow);
            assert_eq!(det_fast, det_slow);
        }
    }
    assert!(saw_empty_skip, "expected inline empty-tile fast skip");
    assert!(saw_known_same, "expected known_same_inputs fast path");
    assert!(saw_mixed_fast, "expected 1-word u64 bitmap mixed fast path");
}

#[test]
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "multi-batch differential test of Counter fused tile_hist + advance_empty_bs_band vs coarse_tiles_batch_multi_level"
)]
fn wave199_counter_fused_tile_hist_and_empty_band_skip_match_coarse_batch_bit_exact() {
    use super::window::{COARSE_TILE, CoarseTiles};
    type PackedBand = (Vec<u64>, Vec<u64>);
    type FusedBandSnap = (Vec<u16>, Vec<[u32; 7]>);

    // Unaligned width (`width % 64 != 0`) cleanly declines fused `tile_hist`.
    let bands_unaligned = Bands::new(100);
    let mut c_unaligned = Counter::new(100, 100 * 32, &[6], None).compact(&[6], false);
    c_unaligned.enable_or_convert_bitsliced(&bands_unaligned, 1);
    assert!(!c_unaligned.enable_bs_tile_hist());

    // Multi-band aligned geometry including partial bottom band (`height = 40` => bands of 16, 16, 8 rows).
    let width = 320_usize;
    let height = 40_usize;
    let num_bands = height.div_ceil(crate::bands::BAND_ROWS);
    let tw = width / COARSE_TILE;
    let bands = Bands::new(width);
    let mut c_fused = Counter::new(u32::try_from(width).unwrap(), width * height, &[6], None)
        .compact(&[6], false);
    let mut c_ref = Counter::new(u32::try_from(width).unwrap(), width * height, &[6], None)
        .compact(&[6], false);
    c_fused.enable_band_hist();
    c_ref.enable_band_hist();
    c_fused.enable_or_convert_bitsliced(&bands, 1);
    c_ref.enable_or_convert_bitsliced(&bands, 1);

    let mut rng = 0x199C_00FF_EE42_1234_u64;
    let mut next_u64 = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    // Run 5 batches of 10 frames each:
    // - Batch 0: enable `tile_hist` AFTER batch 0 to also test mid-stream enable!
    // - Band 1 stays completely empty during batches 1..3 (exercising `advance_empty_bs_band`),
    //   then wakes up in batch 4.
    let mut saw_empty_band_skip = false;
    for batch in 0..5_u32 {
        if batch == 1 {
            assert!(c_fused.enable_bs_tile_hist());
        }
        let k = 10_usize;
        let f0 = batch * (k as u32) + 1;
        let plans: Vec<BandRecordPlan> = (0..k)
            .map(|i| {
                let f = f0 + i as u32;
                let wf = f.saturating_sub(14).max(1);
                BandRecordPlan::for_packed(f, wf, (f - wf) as usize + 1)
            })
            .collect();
        let frame_windows: Vec<(FrameNumber, FrameNumber)> =
            plans.iter().map(|p| (p.now, p.window_from)).collect();

        // Build per-frame per-band packed bitsets.
        let mut packed: Vec<Vec<Option<PackedBand>>> = Vec::with_capacity(k);
        let mut band_wrote = vec![[false; 10]; num_bands];
        for (fi, plan) in plans.iter().enumerate() {
            let mut per_b = Vec::with_capacity(num_bands);
            for (b, wrote_row) in band_wrote.iter_mut().enumerate() {
                let b_rows = crate::bands::BAND_ROWS.min(height - b * crate::bands::BAND_ROWS);
                let n_blk = (b_rows * width) / RING_BLOCK;
                let active = if b == 1 && (1..=3).contains(&batch) {
                    false
                } else {
                    !(fi + b + batch as usize).is_multiple_of(3)
                };
                if active {
                    wrote_row[fi] = true;
                    let mut rise = vec![0_u64; n_blk];
                    let mut fall = vec![0_u64; n_blk];
                    for blk in 0..n_blk {
                        let m = next_u64();
                        if (plan.now + blk as u32) & 1 != 0 {
                            rise[blk] = m;
                        } else {
                            fall[blk] = m;
                        }
                    }
                    per_b.push(Some((rise, fall)));
                } else {
                    per_b.push(None);
                }
            }
            packed.push(per_b);
        }

        let first_num = plans[0].now;
        let last_num = plans[k - 1].now;
        let first_wf = plans[0].window_from;
        let last_wf = plans[k - 1].window_from;

        // 1. Run fused counter with per-band empty skip + forward `tile_hist` snapshots.
        let use_th = batch >= 1;
        let init_ge: Vec<[i32; 7]> = (0..num_bands)
            .map(|b| core::array::from_fn(|l| c_fused.band_hist_total_at(b, l).cast_signed()))
            .collect();
        let mut fused_snaps: Vec<Option<FusedBandSnap>> = (0..num_bands).map(|_| None).collect();
        let mut recs_fused: Vec<Vec<(usize, Recorded)>> = (0..k).map(|_| Vec::new()).collect();
        for (b, mut ring) in c_fused.band_rings_raw(&bands).into_iter().enumerate() {
            let empty_band = init_ge[b][0] == 0 && !(0..k).any(|f| packed[f][b].is_some());
            if empty_band {
                saw_empty_band_skip = true;
                ring.advance_empty_bs_band(first_num, last_num, first_wf, last_wf);
                continue;
            }
            ring.begin_batch_frames(first_num, last_num, first_wf);
            let mut band_ge = init_ge[b];
            let mut buf = Vec::new();
            let mut offsets = vec![[u32::MAX; 7]; k];
            for fi in 0..k {
                if use_th {
                    ring.clear_bs_tile_hist_dirty();
                }
                let rec = if let Some((ref r, ref fl)) = packed[fi][b] {
                    ring.record_packed_bits(r, fl, plans[fi])
                } else {
                    ring.expire_band_packed(plans[fi])
                };
                if let Some(r) = rec {
                    if let Some(delta) = r.bs_delta {
                        for lvl in 0..7 {
                            band_ge[lvl] += delta[lvl];
                        }
                    }
                    recs_fused[fi].push((b, r));
                }
                if use_th {
                    let dirty = ring.bs_tile_hist_dirty();
                    let bs = ring.bs_ref().expect("bitsliced");
                    for lvl in 0..7 {
                        if band_ge[lvl] <= 0 {
                            continue;
                        }
                        if fi > 0 && ((dirty >> lvl) & 1) == 0 && offsets[fi - 1][lvl] != u32::MAX {
                            offsets[fi][lvl] = offsets[fi - 1][lvl];
                        } else {
                            let off = u32::try_from(buf.len()).unwrap();
                            bs.append_tile_hist_level_u16(lvl, &mut buf);
                            offsets[fi][lvl] = off;
                        }
                    }
                }
            }
            ring.finish_batch_frames(last_num, last_wf);
            if use_th {
                fused_snaps[b] = Some((buf, offsets));
            }
        }

        // 2. Run reference counter with full per-band stepping (no skip, no tile_hist).
        let mut recs_ref: Vec<Vec<(usize, Recorded)>> = (0..k).map(|_| Vec::new()).collect();
        for (b, mut ring) in c_ref.band_rings_raw(&bands).into_iter().enumerate() {
            ring.begin_batch_frames(first_num, last_num, first_wf);
            for fi in 0..k {
                let rec = if let Some((ref r, ref fl)) = packed[fi][b] {
                    ring.record_packed_bits(r, fl, plans[fi])
                } else {
                    ring.expire_band_packed(plans[fi])
                };
                if let Some(r) = rec {
                    recs_ref[fi].push((b, r));
                }
            }
            ring.finish_batch_frames(last_num, last_wf);
        }

        let mut band_hist_f = Vec::with_capacity(k);
        for fi in 0..k {
            c_fused.apply_batch_frame_record(plans[fi], core::mem::take(&mut recs_fused[fi]));
            c_ref.apply_batch_frame_record(plans[fi], core::mem::take(&mut recs_ref[fi]));
            let hf = c_fused.snapshot_band_hist_totals();
            let hr = c_ref.snapshot_band_hist_totals();
            assert_eq!(hf, hr, "band_hist mismatch batch={batch} fi={fi}");
            band_hist_f.push(hf);
        }

        if use_th {
            // Compare `CoarseTiles::from_band_counts_u16` from fused snapshots vs `coarse_tiles_batch_multi_level`!
            let frame_lvls = vec![0x7F_u8; k];
            let band_mask = vec![(1_u32 << k) - 1; num_bands];
            let ref_coarse = c_ref.coarse_tiles_batch_multi_level::<10>(
                &frame_windows,
                &frame_lvls,
                &band_mask,
                &band_hist_f,
                &band_wrote,
                &bands,
            );
            for fi in 0..k {
                for lvl in 0..7 {
                    let mut refs: Vec<Option<&[u16]>> = vec![None; num_bands];
                    for b in 0..num_bands {
                        if let Some((ref buf, ref offsets)) = fused_snaps[b] {
                            let off = offsets[fi][lvl];
                            if off != u32::MAX {
                                refs[b] = Some(&buf[off as usize..off as usize + tw]);
                            }
                        }
                    }
                    let got_ct = CoarseTiles::from_band_counts_u16(width, height, &refs);
                    let exp_ct = ref_coarse[fi][lvl].as_ref().expect("level computed");
                    assert_eq!(
                        got_ct.total(),
                        exp_ct.total(),
                        "CoarseTiles total mismatch batch={batch} fi={fi} lvl={lvl}"
                    );
                    assert_eq!(
                        got_ct.max_window_bounds(160, 20),
                        exp_ct.max_window_bounds(160, 20),
                        "CoarseTiles max_window_bounds mismatch batch={batch} fi={fi} lvl={lvl}"
                    );
                    assert_eq!(
                        got_ct.plan_densest_window(160, 20, |n| n >= 200),
                        exp_ct.plan_densest_window(160, 20, |n| n >= 200),
                        "CoarseTiles plan_densest_window mismatch batch={batch} fi={fi} lvl={lvl}"
                    );
                }
            }
        }
    }
    assert!(
        saw_empty_band_skip,
        "expected per-band empty skip to trigger"
    );
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "differential test verifying bitmap-jump record_twin_group_bits_bs_const_nz vs dense slow path across 0/sparse/dense/expiring/mixed/>64-block cases"
)]
fn wave204_record_twin_group_bits_bs_const_bitmap_jump_matches_dense_bit_exact() {
    use super::counting_bs::BitSlicedBand;

    let nz_mask_of = |rise: &[u64], fall: &[u64]| -> u64 {
        let mut m = 0_u64;
        for (i, (&r, &f)) in rise.iter().zip(fall).enumerate() {
            m |= u64::from((r | f) != 0) << i;
        }
        m
    };

    for (width, tile_blocks, n_blocks) in [
        (1920_usize, 60_usize, 60_usize), // 1080p 2-row tile (`<= 64` bitmap-jump path)
        (2560_usize, 80_usize, 80_usize), // `> 64` blocks (slow fallback path)
    ] {
        let height = 16_usize;
        let pixels = width * height;
        let width_u32 = u32::try_from(width).expect("width fits u32");
        let bands = Bands::new(width);

        // Bitmap-jump group: parent (ring 7) + 3 twin children (rings 7, 7, 11).
        let mut gp = Counter::new(width_u32, pixels, &[6], None).compact(&[6], false);
        let mut gc0 = Counter::new(width_u32, pixels, &[6], None).compact(&[6], false);
        let mut gc1 = Counter::new(width_u32, pixels, &[6], None).compact(&[6], false);
        let mut gc2 = Counter::new(width_u32, pixels, &[10], None).compact(&[10], false);

        // Reference dense/slow group with identical inputs.
        let mut dp = Counter::new(width_u32, pixels, &[6], None).compact(&[6], false);
        let mut dc0 = Counter::new(width_u32, pixels, &[6], None).compact(&[6], false);
        let mut dc1 = Counter::new(width_u32, pixels, &[6], None).compact(&[6], false);
        let mut dc2 = Counter::new(width_u32, pixels, &[10], None).compact(&[10], false);

        for c in [
            &mut gp, &mut gc0, &mut gc1, &mut gc2, &mut dp, &mut dc0, &mut dc1, &mut dc2,
        ] {
            c.enable_or_convert_bitsliced(&bands, 1);
            assert!(c.is_bitsliced());
        }

        let band_blocks = (width * height) / 64;
        let det_words = band_blocks.div_ceil(64);
        let mut g_det = [
            vec![0_u64; det_words],
            vec![0_u64; det_words],
            vec![0_u64; det_words],
        ];
        let mut d_det = [
            vec![0_u64; det_words],
            vec![0_u64; det_words],
            vec![0_u64; det_words],
        ];

        // Exercise 40 frames including 0-event, sparse, dense, partial detach, all detach,
        // single-frame expiry, and a multi-frame window jump on frame 35.
        let mut seed = 0x2040_cafe_u64 ^ (n_blocks as u64);
        let mut next_u64 = || -> u64 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        // Run in two batches (1..=20 and 21..=40).
        for batch in 0..2_u32 {
            let f0 = batch * 20 + 1;
            let f1 = f0 + 19;
            let first_wf = f0.saturating_sub(10).max(1);
            let mut gp_r = gp.band_rings_raw(&bands);
            let mut gc0_r = gc0.band_rings_raw(&bands);
            let mut gc1_r = gc1.band_rings_raw(&bands);
            let mut gc2_r = gc2.band_rings_raw(&bands);
            let mut dp_r = dp.band_rings_raw(&bands);
            let mut dc0_r = dc0.band_rings_raw(&bands);
            let mut dc1_r = dc1.band_rings_raw(&bands);
            let mut dc2_r = dc2.band_rings_raw(&bands);

            for r in [
                &mut gp_r[0],
                &mut gc0_r[0],
                &mut gc1_r[0],
                &mut gc2_r[0],
                &mut dp_r[0],
                &mut dc0_r[0],
                &mut dc1_r[0],
                &mut dc2_r[0],
            ] {
                r.begin_batch_frames(f0, f1, first_wf);
            }

            // Use sub-tile `tile_blocks..tile_blocks+n_blocks` on batch 1 to also test non-zero `blk0`!
            let blk0 = if batch == 0 { 0 } else { tile_blocks };
            let blk1 = blk0 + n_blocks;
            let px0 = blk0 * 64;
            let px1 = blk1 * 64;

            let mut last_wf = first_wf;
            for now in f0..=f1 {
                let wf = if now == 35 {
                    now.saturating_sub(6).max(1) // multi-frame expiry jump (`new_wf > old_wf + 1`)
                } else {
                    now.saturating_sub(10).max(1)
                };
                last_wf = wf;
                let plan = BandRecordPlan::for_packed(now, wf, (now - wf) as usize + 1);

                let mut pr = vec![0_u64; n_blocks];
                let mut pf = vec![0_u64; n_blocks];
                let mut c0r = vec![0_u64; n_blocks];
                let mut c0f = vec![0_u64; n_blocks];
                let mut c1r = vec![0_u64; n_blocks];
                let mut c1f = vec![0_u64; n_blocks];
                let mut c2r = vec![0_u64; n_blocks];
                let mut c2f = vec![0_u64; n_blocks];

                let mode = now % 6;
                // mode 0: 0 transitions (pure expiry / empty fast path)
                // mode 1: sparse identical (all attached + `known_same_inputs`)
                // mode 2: sparse partial detach (c1 diverges on a few blocks)
                // mode 3: dense mixed (c2 diverges on half the blocks, c0 stays identical)
                // mode 4: all diverge (c0, c1, c2 all detach on overlapping & disjoint blocks)
                // mode 5: sparse pure-parent or pure-child transitions
                if mode != 0 {
                    for i in 0..n_blocks {
                        let active = match mode {
                            1 | 2 | 5 => i % 11 == (now as usize % 11),
                            3 | 4 => true,
                            _ => false,
                        };
                        if !active {
                            continue;
                        }
                        let m1 = next_u64() & 0x0F0F_0F0F_0F0F_0F0F;
                        let m2 = next_u64() & !m1 & 0xF0F0_F0F0_F0F0_F0F0;
                        if mode != 5 || i % 2 == 0 {
                            pr[i] = m1;
                            pf[i] = m2;
                        }
                        c0r[i] = pr[i];
                        c0f[i] = pf[i];
                        c1r[i] = pr[i];
                        c1f[i] = pf[i];
                        c2r[i] = pr[i];
                        c2f[i] = pf[i];
                        if mode == 2 && i % 2 == 0 {
                            c1r[i] ^= 0x0000_00FF;
                            c1f[i] &= !c1r[i];
                        } else if mode == 3 && i < n_blocks / 2 {
                            c2f[i] ^= 0x00FF_0000;
                            c2r[i] &= !c2f[i];
                        } else if mode == 4 {
                            if i % 3 == 0 {
                                c0r[i] ^= 0x000F;
                                c0f[i] &= !c0r[i];
                            }
                            if i % 3 == 1 {
                                c1f[i] ^= 0x00F0;
                                c1r[i] &= !c1f[i];
                            }
                            if i % 3 == 2 {
                                c2r[i] ^= 0x0F00;
                                c2f[i] &= !c2r[i];
                            }
                        } else if mode == 5 && i % 2 == 1 {
                            c2r[i] = m1;
                            c2f[i] = m2;
                        }
                    }
                }

                let p_any = pr.iter().zip(&pf).any(|(&r, &f)| (r | f) != 0);
                let c0_any = c0r.iter().zip(&c0f).any(|(&r, &f)| (r | f) != 0);
                let c1_any = c1r.iter().zip(&c1f).any(|(&r, &f)| (r | f) != 0);
                let c2_any = c2r.iter().zip(&c2f).any(|(&r, &f)| (r | f) != 0);
                let pass_nz = n_blocks <= 64 && now % 2 == 1;
                let p_nz = (pass_nz && p_any).then(|| nz_mask_of(&pr, &pf));
                let c0_nz = (pass_nz && c0_any).then(|| nz_mask_of(&c0r, &c0f));
                let c1_nz = (pass_nz && c1_any).then(|| nz_mask_of(&c1r, &c1f));
                let c2_nz = (pass_nz && c2_any).then(|| nz_mask_of(&c2r, &c2f));
                let c0_same = mode == 1;

                let mut g_slots: [Option<Recorded>; 4] = [None, None, None, None];
                let mut d_slots: [Option<Recorded>; 4] = [None, None, None, None];
                {
                    let (mut tn0, mut tn1, mut tn2, mut tn3) =
                        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                    let mut gp_t = gp_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn0);
                    let mut gc0_t = gc0_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn1);
                    let mut gc1_t = gc1_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn2);
                    let mut gc2_t = gc2_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn3);
                    let [gd0, gd1, gd2] = &mut g_det;
                    let mut g_twins = [
                        TwinBandBits {
                            ring: &mut gc0_t,
                            rise: &c0r,
                            fall: &c0f,
                            any: c0_any,
                            nz_blocks: c0_nz,
                            known_same_inputs: c0_same,
                            detached: gd0,
                        },
                        TwinBandBits {
                            ring: &mut gc1_t,
                            rise: &c1r,
                            fall: &c1f,
                            any: c1_any,
                            nz_blocks: c1_nz,
                            known_same_inputs: false,
                            detached: gd1,
                        },
                        TwinBandBits {
                            ring: &mut gc2_t,
                            rise: &c2r,
                            fall: &c2f,
                            any: c2_any,
                            nz_blocks: c2_nz,
                            known_same_inputs: false,
                            detached: gd2,
                        },
                    ];
                    gp_t.record_twin_group_bits_bs_nz(
                        &pr,
                        &pf,
                        p_any,
                        p_nz,
                        blk0,
                        &mut g_twins,
                        plan,
                        &mut g_slots,
                        0,
                        &[1, 2, 3],
                    );
                }
                {
                    let (mut tn0, mut tn1, mut tn2, mut tn3) =
                        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
                    let mut dp_t = dp_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn0);
                    let mut dc0_t = dc0_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn1);
                    let mut dc1_t = dc1_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn2);
                    let mut dc2_t = dc2_r[0].slice_tile(px0, px1, blk0, blk1, &mut tn3);
                    let [dd0, dd1, dd2] = &mut d_det;
                    let mut d_twins = [
                        TwinBandBits {
                            ring: &mut dc0_t,
                            rise: &c0r,
                            fall: &c0f,
                            any: c0_any,
                            nz_blocks: None,
                            known_same_inputs: false,
                            detached: dd0,
                        },
                        TwinBandBits {
                            ring: &mut dc1_t,
                            rise: &c1r,
                            fall: &c1f,
                            any: c1_any,
                            nz_blocks: None,
                            known_same_inputs: false,
                            detached: dd1,
                        },
                        TwinBandBits {
                            ring: &mut dc2_t,
                            rise: &c2r,
                            fall: &c2f,
                            any: c2_any,
                            nz_blocks: None,
                            known_same_inputs: false,
                            detached: dd2,
                        },
                    ];
                    if p_any || c0_any || c1_any || c2_any {
                        dp_t.record_twin_group_bits_bs_slow(
                            &pr,
                            &pf,
                            p_any,
                            &mut d_twins,
                            plan,
                            &mut d_slots,
                            0,
                            &[1, 2, 3],
                        );
                    } else {
                        // Pure expiry reference via slow path as well: verify bit-exact match.
                        dp_t.record_twin_group_bits_bs_slow(
                            &pr,
                            &pf,
                            false,
                            &mut d_twins,
                            plan,
                            &mut d_slots,
                            0,
                            &[1, 2, 3],
                        );
                    }
                }
                // Advance parent/child ring cursors for next frame in this tile.
                for r in [
                    &mut gp_r[0],
                    &mut gc0_r[0],
                    &mut gc1_r[0],
                    &mut gc2_r[0],
                    &mut dp_r[0],
                    &mut dc0_r[0],
                    &mut dc1_r[0],
                    &mut dc2_r[0],
                ] {
                    r.bs_cur_wf = wf;
                    r.bs_last_now = now;
                }

                assert_eq!(
                    g_det, d_det,
                    "detached bitmap mismatch n={n_blocks} now={now}"
                );
                for slot_idx in 0..4 {
                    let gs = g_slots[slot_idx].as_ref();
                    let ds = d_slots[slot_idx].as_ref();
                    assert_eq!(
                        gs.map(|r| (
                            r.bs_delta,
                            r.paused_starts,
                            r.after_a_pause,
                            r.newest.as_slice().to_vec()
                        )),
                        ds.map(|r| (
                            r.bs_delta,
                            r.paused_starts,
                            r.after_a_pause,
                            r.newest.as_slice().to_vec()
                        )),
                        "Recorded mismatch n={n_blocks} now={now} slot={slot_idx}"
                    );
                }
            }

            for r in [
                &mut gp_r[0],
                &mut gc0_r[0],
                &mut gc1_r[0],
                &mut gc2_r[0],
                &mut dp_r[0],
                &mut dc0_r[0],
                &mut dc1_r[0],
                &mut dc2_r[0],
            ] {
                r.finish_batch_frames(f1, last_wf);
            }
        }

        // Verify bit-for-bit core state across parent and all 3 children.
        let assert_bs_eq = |a: &BitSlicedBand, b: &BitSlicedBand, label: &str| {
            for blk in 0..band_blocks {
                assert_eq!(a.core[blk].cnt, b.core[blk].cnt, "{label} cnt blk={blk}");
                assert_eq!(
                    a.core[blk].has_dir, b.core[blk].has_dir,
                    "{label} has_dir blk={blk}"
                );
                assert_eq!(
                    a.core[blk].last_dir, b.core[blk].last_dir,
                    "{label} last_dir blk={blk}"
                );
                assert_eq!(
                    a.core[blk].last_tr_off, b.core[blk].last_tr_off,
                    "{label} last_tr_off blk={blk}"
                );
                assert_eq!(
                    a.core[blk].pause_any, b.core[blk].pause_any,
                    "{label} pause_any blk={blk}"
                );
            }
        };
        assert_bs_eq(&gp.bs[0], &dp.bs[0], "parent");
        assert_bs_eq(&gc0.bs[0], &dc0.bs[0], "child0");
        assert_bs_eq(&gc1.bs[0], &dc1.bs[0], "child1");
        assert_bs_eq(&gc2.bs[0], &dc2.bs[0], "child2");
    }
}

#[cfg(test)]
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "Wave 229b differential test for hoisted store_starts, fused TRACK_TILE dec_and_inc_tile, may_be_ge6 exp==ns edge case, and lazy mixed_bs"
)]
fn wave229b_hoisted_store_starts_tile_hist_and_lazy_mixed_bs_bit_exact() {
    use super::counting_bs::{BitSlicedBand, BsDeltaAcc};

    // 1. Test `record_bs_tile` hoisted `now_ring`/`commit_tile_starts_bmp` on unaligned
    //    sub-tile (`tile_blocks = 100`, `blk0 = 20`, `blk1 = 88`, crossing bit 64 boundary!)
    //    AND exact `exp == new_start` (`dec == 0 && inc == 0`) with `cnt == 6` (`newest_mask`!)
    let num_blocks = 100_usize;
    let pixels = num_blocks * 64;
    let mut bs_fast = BitSlicedBand::new_tiled(pixels, 100);
    let mut bs_ref = BitSlicedBand::new_tiled(pixels, 100);
    bs_fast.begin_batch_frames(1, 30, 1);
    bs_ref.begin_batch_frames(1, 30, 1);

    let blk0 = 20_usize;
    let blk1 = 88_usize;
    let n = blk1 - blk0;
    let win = 6_u32;
    let mut prev_wf = 0_u32;
    for f in 1..=25_u32 {
        let wf = f.saturating_sub(win - 1).max(1);
        let mut rise = vec![0_u64; n];
        let mut fall = vec![0_u64; n];
        // Block index 0 (blk=20) and index 45 (blk=65, word 1): alternate every frame so
        // for `f >= 7`, `exp == new_start == !0` (`dec == 0 && inc == 0` while `cnt == 6`)!
        let (rw_alt, fw_alt) = if f & 1 == 1 { (!0_u64, 0) } else { (0, !0_u64) };
        rise[0] = rw_alt;
        fall[0] = fw_alt;
        rise[45] = rw_alt;
        fall[45] = fw_alt;
        // Sparse mixed lanes across the remaining blocks.
        if f % 3 == 0 {
            rise[10] = 0x0F0F_00FF_u64;
            fall[60] = 0xF0F0_FF00_u64;
        }
        let mut out_ns_f = vec![0_u64; n];
        let mut out_pn_f = vec![0_u64; n];
        let (df, pf, nf) = record_bs_tile::<true>(
            &mut bs_fast,
            blk0,
            blk1,
            &rise,
            &fall,
            None,
            f,
            prev_wf,
            wf,
            11,
            &mut out_ns_f,
            &mut out_pn_f,
        );

        let mut acc_r = BsDeltaAcc::ZERO;
        let mut nr = 0_u16;
        let mut out_ns_r = vec![0_u64; n];
        let mut out_pn_r = vec![0_u64; n];
        for i in 0..n {
            let blk = blk0 + i;
            let (ns, pn) =
                bs_ref.record_block_acc(blk, rise[i], fall[i], f, prev_wf, wf, 11, &mut acc_r);
            out_ns_r[i] = ns;
            out_pn_r[i] = pn;
            if ns != 0 {
                nr |= bs_active_levels_mask(&bs_ref.core[blk].cnt, 11);
            }
        }
        let (dr, pr) = acc_r.flush();
        assert_eq!(df, dr, "hoisted tile delta mismatch f={f}");
        assert_eq!(pf, pr, "hoisted tile paused mismatch f={f}");
        assert_eq!(
            nf, nr,
            "hoisted tile newest_mask mismatch f={f} (must handle exp==ns at cnt>=6)"
        );
        assert_eq!(out_ns_f, out_ns_r, "hoisted tile out_ns mismatch f={f}");
        assert_eq!(out_pn_f, out_pn_r, "hoisted tile out_pn mismatch f={f}");
        assert_eq!(
            bs_fast.slot_frame, bs_ref.slot_frame,
            "slot_frame mismatch f={f}"
        );
        assert_eq!(
            bs_fast.tile_has_start, bs_ref.tile_has_start,
            "tile_has_start mismatch f={f}"
        );
        if f >= 7 {
            assert_ne!(
                nf & (1_u16 << 5),
                0,
                "cnt==6 with exp==ns must still set level-5 newest bit"
            );
        }
        prev_wf = wf;
    }

    // 1b. Test `record_bs_tile::<false>` with `TRACK_TILE == true` (`enable_tile_hist`),
    //     exercising fused `dec_and_inc_tile` (simultaneous disjoint dec & inc, pure expiry,
    //     exp == ns at cnt >= 6, pauses, and multi-tile `tile_hist` maintenance)!
    let th_blocks = 60_usize;
    let mut bs_th_fast = BitSlicedBand::new_tiled(th_blocks * 64, 30);
    let mut bs_th_ref = BitSlicedBand::new_tiled(th_blocks * 64, 30);
    bs_th_fast.enable_tile_hist(30 * 64);
    bs_th_ref.enable_tile_hist(30 * 64);
    bs_th_fast.begin_batch_frames(1, 35, 1);
    bs_th_ref.begin_batch_frames(1, 35, 1);
    let mut rng_th = 0x229B_711E_1234_5678_u64;
    let mut next_th = || {
        rng_th ^= rng_th << 13;
        rng_th ^= rng_th >> 7;
        rng_th ^= rng_th << 17;
        rng_th
    };
    let mut th_prev_wf = 0_u32;
    for f in 1..=35_u32 {
        let wf = f.saturating_sub(5).max(1);
        let mut rise = vec![0_u64; th_blocks];
        let mut fall = vec![0_u64; th_blocks];
        // Block 0: alternating all lanes -> hits exp == new_start at cnt == 6.
        let (ra, fa) = if f & 1 == 1 { (!0_u64, 0) } else { (0, !0_u64) };
        rise[0] = ra;
        fall[0] = fa;
        // Blocks 1..60: randomized disjoint rise/fall across all four 16-pixel sub-tiles.
        for b in 1..th_blocks {
            if !(b + f as usize).is_multiple_of(3) {
                let m = next_th();
                let d = next_th();
                rise[b] = m & !d;
                fall[b] = m & d;
            }
        }
        let (df, pf, nf) = record_bs_tile::<false>(
            &mut bs_th_fast,
            0,
            th_blocks,
            &rise,
            &fall,
            None,
            f,
            th_prev_wf,
            wf,
            7,
            &mut [],
            &mut [],
        );
        let mut acc_r = BsDeltaAcc::ZERO;
        let mut nr = 0_u16;
        for blk in 0..th_blocks {
            let (ns, _pn) = bs_th_ref
                .record_block_acc(blk, rise[blk], fall[blk], f, th_prev_wf, wf, 7, &mut acc_r);
            if ns != 0 {
                nr |= bs_active_levels_mask(&bs_th_ref.core[blk].cnt, 7);
            }
        }
        let (dr, pr) = acc_r.flush();
        assert_eq!(df, dr, "TRACK_TILE delta mismatch f={f}");
        assert_eq!(pf, pr, "TRACK_TILE paused mismatch f={f}");
        assert_eq!(nf, nr, "TRACK_TILE newest_mask mismatch f={f}");
        assert_eq!(
            bs_th_fast.tile_hist, bs_th_ref.tile_hist,
            "TRACK_TILE tile_hist mismatch f={f}"
        );
        assert_eq!(
            bs_th_fast.tile_hist_dirty, bs_th_ref.tile_hist_dirty,
            "TRACK_TILE dirty mismatch f={f}"
        );
        assert_eq!(bs_th_fast.slot_frame, bs_th_ref.slot_frame);
        assert_eq!(bs_th_fast.tile_has_start, bs_th_ref.tile_has_start);
        bs_th_fast.clear_tile_hist_dirty();
        bs_th_ref.clear_tile_hist_dirty();
        th_prev_wf = wf;
    }

    // 2. Test lazy `record_twin_pair_mixed_bs` vs `record_twin_pair_mixed_bs_slow`
    //    across: shared-only (verifying `child.ensure_tile_epoch` is skipped!), p_det-only,
    //    c_det-only, all-three-active, empty, detach/reattach, and `cnt >= 11` overflow!
    let nb = 60_usize;
    let px = nb * 64;
    let mut p_fast = BitSlicedBand::new_tiled(px, 60);
    let mut c_fast = BitSlicedBand::new_tiled(px, 60);
    let mut det_fast = vec![0_u64; 1];

    let mut p_slow = BitSlicedBand::new_tiled(px, 60);
    let mut c_slow = BitSlicedBand::new_tiled(px, 60);
    let mut det_slow = vec![0_u64; 1];

    // First call with shared-only transitions & `child.band_epoch == 0`: lazy `mixed_bs` MUST
    // skip `child.ensure_tile_epoch` when `c_det_tr == 0 && !any_newly_detached`!
    let mut p_rise = vec![0_u64; nb];
    let mut p_fall = vec![0_u64; nb];
    p_rise[2] = 0xFFFF_u64;
    let c_rise_same = p_rise.clone();
    let c_fall_same = p_fall.clone();
    p_fast.begin_batch_frames(1, 20, 1);
    p_slow.begin_batch_frames(1, 20, 1);
    // Leave `c_fast.band_epoch == 0` intentionally to observe that `ensure_tile_epoch` is skipped.
    let mut out_ns_f = vec![0_u64; nb];
    let mut out_pn_f = vec![0_u64; nb];
    let mut out_ns_s = vec![0_u64; nb];
    let mut out_pn_s = vec![0_u64; nb];
    let r_fast = record_twin_pair_mixed_bs(
        &mut p_fast,
        &mut c_fast,
        &mut det_fast,
        0,
        nb,
        7,
        11,
        &p_rise,
        &p_fall,
        true,
        None,
        &c_rise_same,
        &c_fall_same,
        true,
        None,
        true,
        1,
        0,
        1,
        0,
        Some((&mut out_ns_f, &mut out_pn_f)),
    );
    let r_slow = record_twin_pair_mixed_bs_slow(
        &mut p_slow,
        &mut c_slow,
        &mut det_slow,
        0,
        nb,
        7,
        11,
        &p_rise,
        &p_fall,
        true,
        &c_rise_same,
        &c_fall_same,
        true,
        1,
        0,
        1,
        0,
        false,
        Some((&mut out_ns_s, &mut out_pn_s)),
    );
    assert_eq!(r_fast, r_slow, "shared-only lazy mixed_bs mismatch");
    assert_eq!(out_ns_f, out_ns_s);
    assert_eq!(out_pn_f, out_pn_s);
    assert_eq!(
        c_fast.band_epoch(),
        0,
        "lazy mixed_bs must skip child.ensure_tile_epoch when c_det_tr == 0 && !any_newly_detached"
    );

    // Now run 90 frames across batches exercising every combination of
    // (any_shared, any_p_det, any_c_det), detach, reattach, pauses, and cnt >= 11!
    c_fast.begin_batch_frames(2, 30, 1);
    c_slow.begin_batch_frames(2, 30, 1);
    let mut rng = 0xCAFE_229B_9876_5432_u64;
    let mut next_u64 = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let mut old_wf = 1_u32;
    for f in 2..=90_u32 {
        if f == 31 || f == 61 {
            let first_wf = f.saturating_sub(14).max(1);
            p_fast.last_now = f - 1;
            p_fast.cur_wf = old_wf;
            c_fast.last_now = f - 1;
            c_fast.cur_wf = old_wf;
            p_slow.last_now = f - 1;
            p_slow.cur_wf = old_wf;
            c_slow.last_now = f - 1;
            c_slow.cur_wf = old_wf;
            p_fast.begin_batch_frames(f, f + 29, first_wf);
            c_fast.begin_batch_frames(f, f + 29, first_wf);
            p_slow.begin_batch_frames(f, f + 29, first_wf);
            c_slow.begin_batch_frames(f, f + 29, first_wf);
            let tep_f = p_fast.band_epoch().max(c_fast.band_epoch()).min(first_wf);
            p_fast.align_twin_epoch(tep_f, first_wf, false);
            c_fast.align_twin_epoch(tep_f, first_wf, false);
            let tep_s = p_slow.band_epoch().max(c_slow.band_epoch()).min(first_wf);
            p_slow.align_twin_epoch(tep_s, first_wf, false);
            c_slow.align_twin_epoch(tep_s, first_wf, false);
            let rf = p_fast.try_reattach_detached_blocks(&c_fast, &mut det_fast, first_wf);
            let rs = p_slow.try_reattach_detached_blocks(&c_slow, &mut det_slow, first_wf);
            assert_eq!(rf, rs, "reattach count mismatch f={f}");
            assert_eq!(det_fast, det_slow, "detached bitmap mismatch f={f}");
        }
        let wf = f.saturating_sub(14).max(1);
        p_rise.fill(0);
        p_fall.fill(0);
        let mut c_rise = vec![0_u64; nb];
        let mut c_fall = vec![0_u64; nb];

        match f % 6 {
            0 => {
                // Empty transitions (pure expiry / empty accumulators)
            }
            1 => {
                // Shared-only alternating burst pushing cnt >= 11 on blk 3
                let (r, fl) = if f & 1 == 1 {
                    (0xFFFF_u64, 0)
                } else {
                    (0, 0xFFFF_u64)
                };
                p_rise[3] = r;
                p_fall[3] = fl;
                c_rise[3] = r;
                c_fall[3] = fl;
            }
            2 => {
                // p_det-only (blk 5 detached with differing parent input)
                p_rise[5] = next_u64();
                p_fall[5] = next_u64() & !p_rise[5];
            }
            3 => {
                // c_det-only (blk 7 detached with differing child input)
                c_rise[7] = next_u64();
                c_fall[7] = next_u64() & !c_rise[7];
            }
            4 => {
                // Mixed shared + p_det + c_det simultaneously
                for blk in [2_usize, 3, 5, 7, 12, 59] {
                    let m = next_u64();
                    let d = next_u64();
                    p_rise[blk] = m & !d;
                    p_fall[blk] = m & d;
                    if blk == 5 || blk == 7 {
                        let mc = next_u64();
                        let dc = next_u64();
                        c_rise[blk] = mc & !dc;
                        c_fall[blk] = mc & dc;
                    } else {
                        c_rise[blk] = p_rise[blk];
                        c_fall[blk] = p_fall[blk];
                    }
                }
            }
            _ => {
                // Rapid alternating on blks 3 and 7 to hit cnt >= 6 and cnt >= 11
                let (r, fl) = if (f / 2) & 1 == 0 {
                    (!0_u64, 0)
                } else {
                    (0, !0_u64)
                };
                p_rise[3] = r;
                p_fall[3] = fl;
                c_rise[3] = r;
                c_fall[3] = fl;
                c_rise[7] = fl;
                c_fall[7] = r;
            }
        }

        let p_any = p_rise.iter().zip(&p_fall).any(|(&r, &fl)| (r | fl) != 0);
        let c_any = c_rise.iter().zip(&c_fall).any(|(&r, &fl)| (r | fl) != 0);
        let want_out = (f & 1) == 0;
        out_ns_f.fill(0xDEAD);
        out_pn_f.fill(0xBEEF);
        out_ns_s.fill(0xDEAD);
        out_pn_s.fill(0xBEEF);
        let rf = record_twin_pair_mixed_bs(
            &mut p_fast,
            &mut c_fast,
            &mut det_fast,
            0,
            nb,
            7,
            11,
            &p_rise,
            &p_fall,
            p_any,
            None,
            &c_rise,
            &c_fall,
            c_any,
            None,
            false,
            f,
            old_wf,
            wf,
            f - 1,
            want_out.then_some((&mut out_ns_f, &mut out_pn_f)),
        );
        let rs = record_twin_pair_mixed_bs_slow(
            &mut p_slow,
            &mut c_slow,
            &mut det_slow,
            0,
            nb,
            7,
            11,
            &p_rise,
            &p_fall,
            p_any,
            &c_rise,
            &c_fall,
            c_any,
            f,
            old_wf,
            wf,
            f - 1,
            false,
            want_out.then_some((&mut out_ns_s, &mut out_pn_s)),
        );
        assert_eq!(rf, rs, "lazy mixed_bs mismatch at f={f}");
        assert_eq!(det_fast, det_slow, "det mismatch at f={f}");
        if want_out {
            // Wave 228d sparse-write contract: verify exact `(ns, pn)` on every active child block.
            for t in 0..nb {
                if (c_rise[t] | c_fall[t]) != 0 {
                    assert_eq!(out_ns_f[t], out_ns_s[t], "out_ns mismatch at f={f} t={t}");
                    assert_eq!(out_pn_f[t], out_pn_s[t], "out_pn mismatch at f={f} t={t}");
                }
            }
        }
        old_wf = wf;
    }
}
