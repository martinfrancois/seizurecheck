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

/// The run rings of every pixel for one ring size and one merge rule.
#[derive(Clone, Debug)]
pub(crate) struct Counter {
    width: u32,
    /// The pixels of a frame.
    pixels: usize,
    /// How many places a ring has.
    ring: usize,
    /// Interleaved `(place 0 head, packed history / last transition)` per pixel.
    /// Empty until the first transition (or eager allocation for batched recording).
    heads: Vec<HeadSlot>,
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

/// Bit zero is the newest run. Older set bits mark frame offsets
/// from it. Only the oldest retained run can follow a pause.
const PAUSE: u32 = 1 << 31;
const STARTS: u32 = (1 << 26) - 1;
const CONTINUED: u32 = 31 << 26;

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
    for i in 0..RING_BLOCK {
        let head = slots[i].head;
        let hist = slots[i].last.0;
        if head.frame() < window_from || hist & 1 == 0 {
            scratch[i] = Run::NONE;
            continue;
        }
        let mut starts = hist & STARTS;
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
    for i in 0..RING_BLOCK {
        let head = slots[i].head;
        let hist = slots[i].last.0;
        if head.frame() < window_from || hist & 1 == 0 {
            continue;
        }
        let mut starts = hist & STARTS;
        for _ in 0..PLACE {
            starts &= starts.wrapping_sub(1);
        }
        if starts != 0 {
            let frame = head.frame() - starts.trailing_zeros();
            if frame >= window_from {
                flags[i] = 1;
                block_min = block_min.min(frame);
            }
        }
    }
    (
        super::detection::pack_flags_64(&flags, RING_BLOCK),
        block_min,
    )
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
            heads: Vec::new(),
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

    pub(crate) fn compact(mut self, _limits: &[u32], _local: bool) -> Self {
        if (3..=16).contains(&self.ring) {
            self.direct = 1;
            self.decoded = vec![std::sync::OnceLock::new(); self.ring];
        }
        self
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
            CloseSource::Plane(&edges.close)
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
        if let Some(edges) = &mut self.edges {
            let frames = edges.frames;
            edges.close.resize(self.pixels, [Run::NONE; 2]);
            for (dst, slot) in edges.close.iter_mut().zip(&self.heads) {
                *dst = unpack_close(slot.head, slot.last, frames);
            }
        }
        for slot in &mut self.heads {
            slot.last = last_transition(slot.head, slot.last);
        }
        self.direct = 0;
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
        if self.heads.is_empty() || asked.newest < window_from || window_from > LAST_FRAME_NUMBER {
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
        !self.heads.is_empty()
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
        if self.heads.is_empty() {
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
        let merge_from = merge_from.filter(|&start| self.direct == 0 || start < now);
        self.prepare_history(hist_span, keep_floor, window_from, merge_from.is_some());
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
                .map(|edges| bands.of_mut(&mut edges.close))
        };
        let rings = bands
            .of_mut(&mut self.heads)
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .map(|((heads, uniform), block_newest)| {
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
                    places,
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

    /// Leading-edge frame span if configured on this counter.
    pub(crate) fn leading_edge_frames(&self) -> Option<u32> {
        self.edges.as_ref().map(|e| e.frames)
    }

    /// Allocates ring storage if still lazily empty, so batched band handles can borrow it.
    pub(crate) fn ensure_allocated(&mut self, bands: &Bands) {
        if !self.heads.is_empty() {
            return;
        }
        self.heads = vec![HeadSlot::NONE; self.pixels];
        self.places = (0..self.ring)
            .map(|place| {
                if place > 0 && self.is_direct(place) {
                    vec![Run::NONE; self.pixels]
                } else {
                    Vec::new()
                }
            })
            .collect();
        let band_pixels = bands.width() * crate::bands::BAND_ROWS;
        let num_bands = self.pixels.div_ceil(band_pixels);
        self.uniform = (0..num_bands)
            .map(|b| {
                let len = band_pixels.min(self.pixels - b * band_pixels);
                vec![true; len.div_ceil(RING_BLOCK)]
            })
            .collect();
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
        let direct = self.direct;
        let mut plane_bands: Vec<_> = self
            .places
            .iter_mut()
            .map(|plane| bands.of_mut(plane))
            .collect();
        bands
            .of_mut(&mut self.heads)
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .map(|((heads, uniform), block_newest)| {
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
                    places,
                    close: None,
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
        if plan.track_hist {
            self.advance_hist_window(plan.window_from);
            self.ensure_hist_cap(plan.hist_span, plan.now);
        }
        self.finish_fused_record(plan, recorded);
    }

    /// Folds per-band results returned by [`BandRing::record`] into this counter's summaries.
    pub(crate) fn finish_fused_record(
        &mut self,
        plan: BandRecordPlan,
        recorded: impl IntoIterator<Item = (usize, Recorded)>,
    ) {
        // Bands cover disjoint pixels. Add contiguous rows before indexing the
        // circular frame slots, so each slot is checked once per frame.
        let mut sums = Vec::<i64>::new();
        let hist_mask = self.hist_cap - 1;
        for (band_idx, of_band) in recorded {
            let band_newest = &mut self.band_newest[band_idx];
            self.merged |= of_band.merged;
            if of_band.after_a_pause {
                self.newest_after_a_pause = plan.now;
            }
            if plan.track_hist && !of_band.hist_delta.is_empty() {
                if sums.is_empty() {
                    sums.resize(of_band.hist_delta.len(), 0);
                }
                for (sum, &d) in sums.iter_mut().zip(&of_band.hist_delta) {
                    *sum += i64::from(d);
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
        if !sums.is_empty() {
            for place in 0..self.ring {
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
        assert_eq!(transitions.len(), self.pixels, "one transition per pixel");
        assert!(
            self.edges.is_none() || merge_from.is_none(),
            "leading edges are kept only where no run merges"
        );
        if self.heads.is_empty() {
            if transitions.iter().all(Option::is_none) {
                return;
            }
            // Allocate interleaved head/history slots and any direct older planes.
            self.heads = vec![HeadSlot::NONE; self.pixels];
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
            self.block_newest = self
                .uniform
                .iter()
                .map(|uniform| vec![0; uniform.len() * self.ring])
                .collect();
            self.band_newest = vec![vec![0; self.ring]; self.uniform.len()];
            if let Some(edges) = &mut self.edges
                && self.direct == 0
            {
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
        let merge_from = merge_from.filter(|&start| self.direct == 0 || start < now);
        self.prepare_history(hist_span, keep_floor, window_from, merge_from.is_some());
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
                .map(|edges| bands.of_mut(&mut edges.close))
        };
        let jobs: Vec<_> = bands
            .of_mut(&mut self.heads)
            .zip(bands.of(transitions))
            .zip(&mut self.uniform)
            .zip(&mut self.block_newest)
            .enumerate()
            .filter_map(
                |(band_idx, (((heads, transitions), uniform), block_newest))| {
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
        let mut scratch = [Run::NONE; RING_BLOCK];
        for (idx, &newest) in place_newest.iter().enumerate() {
            if newest < window_from {
                continue;
            }
            let base = (idx % row_blocks) * 4;
            let cells = &mut counts[base..][..4];
            let offset = idx * RING_BLOCK;
            if uniform_band[idx] {
                if band_runs.get(offset).0 >= min_packed {
                    for c in cells {
                        *c += 16;
                    }
                }
                continue;
            }
            let group = band_runs.block_64(offset, window_from, &mut scratch);
            for (c, part) in cells.iter_mut().zip(group.as_chunks::<16>().0) {
                *c += part
                    .iter()
                    .map(|run| u32::from(run.0 >= min_packed))
                    .sum::<u32>();
            }
        }
    }

    /// Tallies `16×16` coarse tile counts of pixels with at least `runs` runs
    /// inside the counting window under `readings`, skipping inactive bands and
    /// 64-pixel blocks.
    #[expect(
        clippy::too_many_lines,
        reason = "parallel per-band coarse tile accumulation for aligned and unaligned widths"
    )]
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
        let close_all = if lenient {
            self.close_source()
        } else {
            CloseSource::None
        };
        let runs_all = self.run_source(asked.place);
        let band_pixels = width * crate::bands::BAND_ROWS;
        let jobs: Vec<_> = bands
            .of(&self.heads)
            .enumerate()
            .map(|(band_idx, head_band)| (band_idx, head_band.len()))
            .collect();
        let band_counts: Vec<Vec<u32>> = bands.run(jobs, |(band_idx, band_len)| {
            let mut counts = vec![0_u32; tw];
            if self.band_newest[band_idx][asked.place] < window_from {
                return counts;
            }
            let band_start = band_idx * band_pixels;
            let band_runs = runs_all.band_at(band_start, band_len);
            let uniform_band = &self.uniform[band_idx];
            let num_blocks = uniform_band.len();
            let place_newest =
                &self.block_newest[band_idx][asked.place * num_blocks..][..num_blocks];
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
                return counts;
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
                            let block = band_runs.slice(in_band, len, window_from, &mut scratch);
                            for (dx, &run) in block.iter().enumerate() {
                                counts[(col + dx) / super::window::COARSE_TILE] +=
                                    u32::from(run.0 >= min_packed);
                            }
                        } else {
                            let block = band_runs.slice(in_band, len, window_from, &mut scratch);
                            for (dx, &run) in block.iter().enumerate() {
                                if run.0 >= min_packed
                                    && kept_under(run, close_band.get(in_band + dx), window_from)
                                        [reading_idx]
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
            band_runs: self.run_source(asked.place),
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
                runs.active_mask_64(first, window_from, min_packed).0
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
    band_runs: RunSource<'a>,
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
        let band_runs = self.band_runs;
        let step = bands.width() * crate::bands::BAND_ROWS;
        (0..self.len)
            .step_by(step)
            .enumerate()
            .map(move |(band_idx, start)| {
                let len = step.min(self.len - start);
                Self {
                    band_runs: band_runs.band_at(start, len),
                    offset: 0,
                    len,
                    uniform_band: uniform_all.get(band_idx).map(Vec::as_slice),
                    uniform_all: &[],
                    band_pixels,
                    window_from,
                }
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
const RING_BLOCK: usize = 64;
const RING_BLOCK_U64: u64 = 64;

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
    now: FrameNumber,
    window_from: FrameNumber,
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
}

/// Mutable handle to one band of a [`Counter`] for fused per-band updates.
pub(crate) struct BandRing<'a> {
    direct: u32,
    block_newest: &'a mut [FrameNumber],
    uniform: &'a mut [bool],
    heads: &'a mut [HeadSlot],
    places: RingPlaces<'a>,
    close: Option<&'a mut [[Run; 2]]>,
}

impl BandRing<'_> {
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
        self.places = band.places;
        self.close = band.close;
        recorded
    }

    /// Returns this band's interleaved head slots (`place 0`) and uniform-block flags.
    pub(crate) fn place0_and_uniform(&self) -> (&[HeadSlot], &[bool]) {
        (self.heads, self.uniform)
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
        let (mut area, _) = if width.is_multiple_of(RING_BLOCK) {
            area_of_aligned_band_min(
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
        };
        area.under = [area.pixels; RunReadings::COUNT];
        area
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
    /// The newest frame of any run that reached each asked place during this frame.
    newest: RingNewest,
    /// Per-place, per-frame delta `[place * span + (frame - window_from)]` for the
    /// active pixel histogram; empty if this band had no transitions or histogram tracking is off.
    hist_delta: Vec<i32>,
}

impl Recorded {
    /// Newest frame recorded at ring `place`, or 0 if none.
    pub(crate) fn newest_at(&self, place: usize) -> FrameNumber {
        self.newest.as_slice().get(place).copied().unwrap_or(0)
    }
}

impl RingBand<'_, '_> {
    fn fill_uniform_block(&mut self, first: usize, len: usize) {
        let rest = first + 1..first + len;
        let slot = self.heads[first];
        self.heads[rest.clone()].fill(slot);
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

    /// Classify a whole block without branching on each continuation.
    /// Only new runs with older live starts need scalar rank updates.
    #[inline]
    #[expect(
        clippy::needless_bitwise_bool,
        reason = "evaluate every lane without control flow"
    )]
    fn shift_block(
        slots: &mut [HeadSlot; 64],
        block: &[Option<Direction>; 64],
        now: FrameNumber,
        window_from: FrameNumber,
        live_mask: u32,
    ) -> (u64, i32, bool) {
        let mut prior = [0_u8; 64];
        let mut starts = 0_i32;
        let mut paused = 0_u32;
        for i in 0..64 {
            let old = slots[i].head;
            let raw = slots[i].last.0;
            let age = now.wrapping_sub(old.frame());
            let falling = u32::from(block[i] == Some(Direction::Falling));
            let same = (old.0 != 0) & ((old.0 & 1) == falling);
            let active = old.frame() >= window_from;
            let last = if raw & 1 == 0 {
                raw >> 1
            } else {
                old.frame() + ((raw & CONTINUED) >> 26)
            };
            let insert = block[i].is_some() & !(same & (last >= window_from));
            let pause = same & insert;
            starts += i32::from(insert);
            paused |= u32::from(pause);
            let previous = if active & insert {
                raw.wrapping_shl(age) & live_mask
            } else {
                0
            };
            let kept =
                (raw & PAUSE != 0) & ((raw & STARTS) & !live_mask.wrapping_shr(age) == 0) & active;
            let mark = if pause | kept { PAUSE } else { 0 };
            let continued = if age >= 26 {
                now << 1
            } else {
                (raw & !CONTINUED) | (age << 26)
            };
            slots[i] = HeadSlot {
                head: if insert {
                    Run((now << 2) | (u32::from(pause) << 1) | falling)
                } else {
                    old
                },
                last: Run(if insert {
                    previous | 1 | mark
                } else if block[i].is_some() {
                    continued
                } else {
                    raw
                }),
            };
            prior[i] = u8::from(previous != 0);
        }
        (
            super::detection::pack_flags_64(&prior, 64),
            starts,
            paused != 0,
        )
    }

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
            newest: RingNewest::zeroes(N),
            hist_delta: Vec::new(),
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
            let slots = &mut self.heads[range];

            let dense = mask == u64::MAX && block.len() == 64;
            if dense {
                let (m, starts, paused) = Self::shift_block(
                    (&mut *slots).try_into().expect("full block"),
                    block.try_into().expect("full block"),
                    now,
                    window_from,
                    live_mask,
                );
                mask = m;
                inserts += starts;
                recorded.after_a_pause |= paused;
                if starts > 0 {
                    newest[0] = now;
                }
            }
            while mask != 0 {
                let offset = mask.trailing_zeros() as usize;
                mask &= mask - 1;
                let direction = block[offset].expect("mask bit set for Some transition");
                let (mut prior, marked, run) = if dense {
                    let s = slots[offset];
                    let raw = s.last.0;
                    (raw & STARTS & !1, raw & PAUSE != 0, s.head)
                } else {
                    let slot = &mut slots[offset];
                    let old = slot.head;
                    let raw = slot.last.0;
                    let pause = old.has_direction(direction);
                    let age = now - old.frame();
                    let active = old.frame() >= window_from;
                    if pause && (active || last_transition(old, Run(raw)).frame() >= window_from) {
                        slot.last = if age >= 26 {
                            Run(now << 1)
                        } else {
                            Run((raw & !CONTINUED) | (age << 26))
                        };
                        continue;
                    }
                    recorded.after_a_pause |= pause;
                    let run = Run::packed(now, direction, pause);
                    let mut prior = 0_u32;
                    let mut marked = pause;
                    if active {
                        prior = (raw << age) & live_mask;
                        if raw & PAUSE != 0 {
                            marked = (raw & STARTS).ilog2() + age
                                < u32::try_from(span).expect("span fits");
                        }
                    }
                    *slot = HeadSlot {
                        head: run,
                        last: Run(1 | prior | if marked { PAUSE } else { 0 }),
                    };
                    inserts += weight;
                    newest[0] = now;
                    (prior, marked, run)
                };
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
            newest: RingNewest::zeroes(ring),
            hist_delta: Vec::new(),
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
            slot.last = if offset >= 26 {
                Run(now << 1)
            } else {
                Run((word.0 & !CONTINUED) | (offset << 26))
            };
            return;
        }
        recorded.after_a_pause |= pause;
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
    #[expect(
        clippy::too_many_arguments,
        reason = "one pass reads both tier ranks and the strength and pause planes for the same window"
    )]
    pub(crate) fn tier_frame(
        &self,
        entry: usize,
        fast: usize,
        from: u32,
        now: u32,
        strength: &[u32],
        paused: &[bool],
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
                let strong = &strength[base..][..64];
                let pause = &paused[base..][..64];
                let mut marks = [[0_u8; 64]; 6];
                let mut starts = 0u32;
                let mut pure = 0u32;
                for k in 0..64 {
                    let j = if uniform[i] { 0 } else { k };
                    let head_run = first[j].head;
                    let active = group[j].frame() >= from;
                    let without = active & !group[j].started_after_a_pause();
                    let begins = active & (head_run.frame() == now);
                    starts |= u32::from(begins);
                    pure |= u32::from(begins & without & !head_run.started_after_a_pause());
                    let rapid = last[j].frame() >= from;
                    let intense = active && strong[k] >= from;
                    marks[0][k] = u8::from(active);
                    marks[1][k] = u8::from(without);
                    marks[2][k] = u8::from(rapid);
                    marks[3][k] = u8::from(rapid && !last[j].started_after_a_pause());
                    marks[4][k] = u8::from(intense);
                    marks[5][k] = u8::from(intense && without && !pause[k]);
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
    packed: &Counter,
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
                let mut old = Counter::new(u32::try_from(width).unwrap(), pixels, limits, edge);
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
                            check_coarse_counts(&old, &packed, place, from, &bands);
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
