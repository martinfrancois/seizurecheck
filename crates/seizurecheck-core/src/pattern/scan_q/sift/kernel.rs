//! The scan of the sift with AVX2: 16 lines in lock-step, a sample of each at a time. It finds the
//! edges, settles the exact place of each when its stripe has ended, looks for regular runs on these
//! places and hands out the strong runs alone. It keeps no list of edges.
//!
//! A lane reads a dark stripe with all bits flipped, which turns the order around and keeps every
//! difference. So every stripe is a light one, and one comparison finds both kinds of edge.
//!
//! A strip is read by one of three loops. While no lane of the group has had an edge, a step only
//! follows the lowest and the highest sample of each lane. Then comes the full step. Once every
//! lane has had an edge, the step no longer looks for a first one. A step with an edge leaves the
//! loop for a part that is rare.
//!
//! The exact place of an edge is where the luminance passes the middle between the extremes of the
//! two stripes: the first sample past the middle in the unbroken row of such samples that holds
//! the one where the edge was seen, or else the first one after it. The middle is final when the
//! stripe after the edge ends. Until then a lane keeps:
//!
//! - `hi`, the place of a sample that surely lies past the middle. When the stripe gets a new
//!   extreme that takes this away, the sample there is the extreme and takes its place.
//! - `under`, the highest of the samples from the one before the edge to the one before `hi`.
//!
//! When the stripe ends and `under` surely isn't past the middle, the edge lies at `hi`. Else the
//! samples of the plane tell, in a short walk from the place where the edge was seen, and where
//! they lie within the rounding of the middle, the exact luminance.
//!
//! The plane holds rounded luminance. Two exact values that round to the same one differ by less
//! than one unit, so twice a sample less the two extremes is off by less than 2. Every test of the
//! lanes leaves that much room.

use core::arch::x86_64::{
    __m256i, _mm256_abs_epi16, _mm256_add_epi16, _mm256_adds_epi16, _mm256_and_si256,
    _mm256_andnot_si256, _mm256_blend_epi16, _mm256_blendv_epi8, _mm256_cmpeq_epi16,
    _mm256_cmpgt_epi16, _mm256_max_epi16, _mm256_min_epi16, _mm256_movemask_epi8, _mm256_or_si256,
    _mm256_permute2x128_si256, _mm256_set1_epi16, _mm256_setzero_si256, _mm256_shuffle_epi8,
    _mm256_slli_epi16, _mm256_sub_epi16, _mm256_subs_epi16, _mm256_testz_si256,
    _mm256_unpackhi_epi16, _mm256_unpackhi_epi32, _mm256_unpackhi_epi64, _mm256_unpacklo_epi16,
    _mm256_unpacklo_epi32, _mm256_unpacklo_epi64, _mm256_xor_si256,
};

use fearless_simd::Avx2;

use super::super::{EdgeQ, PlaneView, refine_single_edge_q_tie, resolve_d_eq_change_q};
use crate::pattern::scan::{LEAST_PAIRS, SHORTEST_PERIOD_STEPS};

/// A value for each of 16 lanes.
pub(super) type Lanes16 = [i16; 16];

/// How often the exact luminance was asked whether there is an edge, how often it said no, and how
/// often it was asked for the place of an edge.
#[cfg(test)]
pub(super) static ASKED: [core::sync::atomic::AtomicUsize; 3] =
    [const { core::sync::atomic::AtomicUsize::new(0) }; 3];

#[cfg(test)]
fn count(what: usize) {
    ASKED[what].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

/// A small count as the lanes hold it.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "asserted to fit"
)]
const fn small(count: usize) -> i16 {
    assert!(count < 1 << 15, "a count that fits a lane");
    count as i16
}

/// [`LEAST_PAIRS`] and [`SHORTEST_PERIOD_STEPS`] as the lanes hold them.
const FEWEST_PAIRS: i16 = small(LEAST_PAIRS);
const SHORTEST: i16 = small(SHORTEST_PERIOD_STEPS);

/// The most steps of a strip. Every group reads a strip before any reads the next one, so the rows
/// of a strip should stay in the second cache meanwhile: 32 rows of 1920 samples are 123 kB.
pub(super) const STRIP: usize = 32;

/// What is added to every place, so that no place is 0 or less.
pub(super) const SHIFT: i16 = 10_000;

/// The state of 16 lines.
#[derive(Clone, Copy)]
#[repr(C, align(32))]
pub(super) struct Group {
    /// What flips the samples of a lane: all ones in a dark stripe.
    flip: Lanes16,
    /// The extreme of the newest stripe and that of the one before, both flipped the same way.
    peak: Lanes16,
    before: Lanes16,
    /// The last place where the newest edge can lie, and the flipped sample there.
    hi: Lanes16,
    reach: Lanes16,
    /// The highest of the samples from the one before the newest edge to the one before `hi`,
    /// flipped.
    under: Lanes16,
    /// The lanes where the dark limit has held up an edge.
    held: Lanes16,
    /// The lanes with an edge so far, and the lowest sample of the others.
    begun: Lanes16,
    low: Lanes16,
    /// The place where the newest edge was seen. Before the first one, the start of the line.
    seen: Lanes16,
    /// The exact places of the last two edges that are settled. The start of a line is one.
    last: Lanes16,
    second_last: Lanes16,
    /// The period that the last of them ended: the steps from the edge two before it.
    period: Lanes16,
    /// How many edges are settled, less one.
    index: Lanes16,
    /// The edges of the newest regular run, the places of its first and second one, and the lanes
    /// where the side of a pattern cuts its first stripe.
    run: Lanes16,
    from: Lanes16,
    second: Lanes16,
    cut: Lanes16,
    /// Of rows: the extremes of the last three stripes that have ended, the newest first, the lanes
    /// where four stripes after one another had the extremes `a, b, a, b`, and the edges.
    ended: [Lanes16; 3],
    sign: Lanes16,
    edges: Lanes16,
    /// Which lanes have had an edge: [`NO_LANE`], [`SOME_LANES`] or [`EVERY_LANE`].
    some: u8,
}

const NO_LANE: u8 = 0;
const SOME_LANES: u8 = 1;
const EVERY_LANE: u8 = 2;

const NONE: Lanes16 = [0; 16];

pub(super) const NO_GROUP: Group = Group {
    flip: NONE,
    peak: [i16::MIN; 16],
    before: NONE,
    hi: NONE,
    reach: NONE,
    under: NONE,
    held: NONE,
    begun: NONE,
    low: [i16::MAX; 16],
    seen: NONE,
    last: NONE,
    second_last: NONE,
    period: NONE,
    index: NONE,
    run: [1; 16],
    from: NONE,
    second: NONE,
    cut: NONE,
    // No sample of the plane has this value.
    ended: [[i16::MIN; 16]; 3],
    sign: NONE,
    edges: NONE,
    some: NO_LANE,
};

/// What the scan looks for, in the units of the plane, and what makes a run strong.
#[derive(Clone, Copy)]
pub(super) struct Rule {
    pub(super) change: i16,
    /// The change in exact luminance.
    pub(super) exact_change: u32,
    /// The highest value of the darker side of an edge.
    pub(super) dark: i16,
    /// The longest period of a regular run, in steps: eight times as much has to fit a lane.
    pub(super) longest: i16,
    /// The fewest pairs of a strong run.
    pub(super) least: u8,
    /// One step along the line in 1/256 pixel, the longest mean period of a run in that unit, and
    /// the finest period of the band.
    pub(super) step: u64,
    pub(super) coarsest: u64,
    pub(super) finest: u64,
}

impl Rule {
    /// The most edges of a run that has too few pairs.
    fn too_few(self) -> i16 {
        2 * i16::from(self.least).max(FEWEST_PAIRS) - 1
    }
}

/// Where the samples of the lanes lie in the plane.
#[derive(Clone, Copy)]
pub(super) struct Course<'a> {
    pub(super) plane: &'a [i16],
    pub(super) view: PlaneView<'a>,
    /// The sample of a lane at a place, [`SHIFT`] added, is at `base + place * stride`, in
    /// arithmetic that wraps.
    pub(super) base: &'a [usize; 16],
    /// The first sample of each line, its place and the one past its last, both places with
    /// [`SHIFT`] added.
    pub(super) first: &'a [usize; 16],
    pub(super) start: &'a Lanes16,
    pub(super) end: &'a Lanes16,
    pub(super) stride: usize,
}

impl Course<'_> {
    #[inline]
    fn pixel(&self, lane: usize, place: i16) -> usize {
        self.base[lane].wrapping_add(usize::from(place.cast_unsigned()) * self.stride)
    }

    /// The place on the line of a lane, whose first sample is at 0.
    #[inline]
    fn along(&self, lane: usize, place: i16) -> usize {
        usize::from((place - self.start[lane]).cast_unsigned())
    }
}

/// A strong run of a lane: the places of its first and last edge with [`SHIFT`] added, and whether
/// its period is fine enough for a pattern.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Strong {
    pub(super) lane: u8,
    pub(super) fine: bool,
    pub(super) from: i16,
    pub(super) to: i16,
}

/// Where the lanes lie in `samples`. The window of a step starts `step` samples behind that of the
/// step before, and the first one, at `from`, belongs to the place `place`.
#[derive(Clone, Copy)]
pub(super) struct Steps {
    pub(super) from: usize,
    pub(super) step: usize,
    pub(super) count: usize,
    pub(super) place: usize,
}

/// Which samples of a window are the lanes: two loads of 16 samples, and the lanes that come from
/// the first one.
#[derive(Clone, Copy)]
struct Window {
    second: usize,
    own: Lanes16,
}

/// The even ones of 31 columns.
pub(super) const COLUMNS: usize = 0;
/// Two of three diagonals: the first 16 of 48 and the other 16.
pub(super) const DIAGONALS: usize = 1;
pub(super) const MORE_DIAGONALS: usize = 2;
/// 16 neighbours.
pub(super) const NEIGHBOURS: usize = 3;
/// The last of each three of 48 diagonals.
pub(super) const THIRDS: usize = 4;

const KINDS: usize = 5;

/// Where the first of the two loads starts.
const FIRST: [usize; KINDS] = [0, 0, 16, 0, 0];

/// The samples from the start of a window to the end of its last load.
pub(super) const WINDOW: [usize; KINDS] = [31, 47, 49, 16, 48];

/// The lines of the lanes of [`THIRDS`], counted from the start of the window. A lane of the
/// lower half of a vector takes its sample from the lower half of one of three loads of 16, so
/// that a shuffle of each half puts it in place.
const THIRD_LINES: [usize; 16] = [2, 5, 17, 20, 23, 32, 35, 38, 8, 11, 14, 26, 29, 41, 44, 47];

/// The bytes of one half of a load, as a shuffle names them.
const BYTES: [i8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];

/// For each of the three loads, the bytes that go to each byte of the lanes, and -128 for none.
const THIRD_BYTES: [[i8; 32]; 3] = {
    let mut bytes = [[-128; 32]; 3];
    let mut lane = 0;
    while lane < 16 {
        let (load, sample) = (THIRD_LINES[lane] / 16, THIRD_LINES[lane] % 16);
        assert!(sample / 8 == lane / 8, "a shuffle stays in its half");
        bytes[load][2 * lane] = BYTES[2 * (sample % 8)];
        bytes[load][2 * lane + 1] = BYTES[2 * (sample % 8) + 1];
        lane += 1;
    }
    bytes
};

const WINDOWS: [Window; KINDS] = {
    let mut windows = [Window {
        second: 0,
        own: [-1; 16],
    }; KINDS];
    let mut kind = 0;
    while kind < KINDS {
        windows[kind].second = WINDOW[kind] - 16;
        let mut lane = 0;
        while lane < 16 {
            let line = FIRST[kind] + lane;
            let left_out = match kind {
                COLUMNS => line % 2 == 1,
                NEIGHBOURS | THIRDS => false,
                _ => line % 3 == 2,
            };
            if left_out {
                windows[kind].own[lane] = 0;
            }
            lane += 1;
        }
        kind += 1;
    }
    windows
};

/// The line of a lane, counted from the start of its window.
pub(super) const fn line_of(kind: usize, lane: usize) -> usize {
    if kind == THIRDS {
        return THIRD_LINES[lane];
    }
    let window = &WINDOWS[kind];
    lane + if window.own[lane] != 0 {
        FIRST[kind]
    } else {
        window.second
    }
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn load(lanes: &Lanes16) -> __m256i {
    bytemuck::cast(*lanes)
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn store(to: &mut Lanes16, lanes: __m256i) {
    *to = bytemuck::cast(lanes);
}

/// The 16 samples from `from` on.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn load_from<const N: usize>(window: &[i16; N], from: usize) -> __m256i {
    let samples: Lanes16 = window[from..from + 16]
        .try_into()
        .expect("16 samples of the window");
    bytemuck::cast(samples)
}

/// Two bits for each lane.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn bits(mask: __m256i) -> u32 {
    _mm256_movemask_epi8(mask).cast_unsigned()
}

#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn any(mask: __m256i) -> bool {
    _mm256_testz_si256(mask, mask) == 0
}

/// The lanes where the sample `under` surely isn't past the middle between `before` and `peak`.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn surely_not_past(peak: __m256i, under: __m256i, before: __m256i) -> __m256i {
    // The samples use nearly the whole range, so a difference may exceed it: it stays at the highest
    // value then. Two differences of one sample to the two extremes never both do.
    let up = _mm256_subs_epi16(peak, under);
    let back = _mm256_subs_epi16(under, before);
    _mm256_cmpgt_epi16(up, _mm256_adds_epi16(back, _mm256_set1_epi16(1)))
}

/// Marks the branch that calls it as rare.
#[cold]
#[inline]
const fn rare() {}

/// The lanes of a mask, which has two bits for each.
#[inline]
fn lanes_of(mut mask: u32) -> impl Iterator<Item = usize> {
    mask &= 0x5555_5555;
    core::iter::from_fn(move || {
        (mask != 0).then(|| {
            let lane = mask.trailing_zeros() as usize / 2;
            mask &= mask - 1;
            lane
        })
    })
}

/// The samples of the 16 lanes in a row that starts with their window, or none if the row is too
/// short.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn pick<const KIND: usize>(row: &[i16], own: __m256i) -> Option<__m256i> {
    let second = WINDOWS[KIND].second;
    Some(match KIND {
        NEIGHBOURS => bytemuck::cast(*row.first_chunk::<16>()?),
        COLUMNS => {
            let window = row.first_chunk::<{ WINDOW[COLUMNS] }>()?;
            _mm256_blend_epi16::<0b1010_1010>(load_from(window, 0), load_from(window, second))
        }
        DIAGONALS => {
            let window = row.first_chunk::<{ WINDOW[DIAGONALS] }>()?;
            let (first, second) = (load_from(window, 0), load_from(window, second));
            _mm256_or_si256(
                _mm256_and_si256(own, first),
                _mm256_andnot_si256(own, second),
            )
        }
        MORE_DIAGONALS => {
            let window = row.first_chunk::<{ WINDOW[MORE_DIAGONALS] }>()?;
            let first = load_from(window, FIRST[MORE_DIAGONALS]);
            let second = load_from(window, second);
            _mm256_or_si256(
                _mm256_and_si256(own, first),
                _mm256_andnot_si256(own, second),
            )
        }
        _ => {
            let window = row.first_chunk::<{ WINDOW[THIRDS] }>()?;
            let [first, second, third] = [0, 1, 2].map(|load| {
                let bytes: __m256i = bytemuck::cast(THIRD_BYTES[load]);
                _mm256_shuffle_epi8(load_from(window, 16 * load), bytes)
            });
            _mm256_or_si256(_mm256_or_si256(first, second), third)
        }
    })
}

/// Starts 16 lines whose first places are `start`, with [`SHIFT`] added. Their first strip reads
/// the first samples. The start of a line is the first edge of its first run.
pub(super) const fn begin(group: &mut Group, start: &Lanes16) {
    *group = NO_GROUP;
    group.seen = *start;
    group.last = *start;
    group.second_last = *start;
    group.from = *start;
}

/// The exact place of the edge that a lane saw at `seen`, which is no later than `hi`: the first
/// sample past the middle in the unbroken row of such samples that holds the one at `seen`, or
/// else the first one after it. `sum` is the sum of the two extremes, flipped as the stripe after
/// the edge was. `None` where a sample lies within the rounding of the middle.
#[inline]
fn walk(
    course: Course<'_>,
    lane: usize,
    (seen, hi): (i16, i16),
    sum: i32,
    flip: i16,
) -> Option<i16> {
    let (samples, stride) = (course.plane, course.stride);
    // Twice a sample less the two extremes: 2 and more is surely past the middle, -2 and less is
    // surely not.
    let side = |pixel: usize| 2 * i32::from(samples[pixel] ^ flip) - sum;
    let mut pixel = course.pixel(lane, seen);
    let mut place = seen;
    let at_edge = side(pixel);
    if at_edge >= 2 {
        // The stripe before the edge holds its extreme, which isn't past the middle.
        loop {
            let before = side(pixel.wrapping_sub(stride));
            if before <= -2 {
                return Some(place);
            }
            if before < 2 {
                return None;
            }
            (pixel, place) = (pixel.wrapping_sub(stride), place - 1);
        }
    }
    if at_edge > -2 {
        return None;
    }
    loop {
        (pixel, place) = (pixel.wrapping_add(stride), place + 1);
        // The sample at `hi` is surely past the middle.
        if place >= hi {
            return Some(hi);
        }
        let here = side(pixel);
        if here >= 2 {
            return Some(place);
        }
        if here > -2 {
            return None;
        }
    }
}

/// The exact place of an edge that the rounded samples don't settle. It was seen at `seen`, the
/// edge before it lies at `last` and the stripe after it ends before `next`.
#[cold]
#[inline(never)]
fn tied_place(course: Course<'_>, lane: usize, [last, seen, next]: [i16; 3], rising: bool) -> i16 {
    #[cfg(test)]
    count(2);
    let at = |place: i16| EdgeQ::new(course.along(lane, place), false, 0, 0);
    let mut edges = [
        at(last),
        EdgeQ::new(course.along(lane, seen), rising, 0, 0),
        at(next),
    ];
    refine_single_edge_q_tie(
        &mut edges,
        course.view,
        course.first[lane],
        course.stride,
        1,
    );
    let along = i16::try_from(edges[1].at()).expect("a place on a short line");
    course.start[lane] + along
}

/// The places of the newest edges of the lanes `walks` as the samples of the plane say, and `hi`
/// for the others. `next` is the place where their stripes end.
#[inline(never)]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn walk_lanes(
    group: &Group,
    walks: __m256i,
    (flip, peak, before): (__m256i, __m256i, __m256i),
    (hi, next): (__m256i, __m256i),
    course: Course<'_>,
) -> __m256i {
    let (mut places, mut nexts) = (NONE, NONE);
    let (mut flips, mut peaks, mut befores) = (NONE, NONE, NONE);
    store(&mut places, hi);
    store(&mut nexts, next);
    store(&mut flips, flip);
    store(&mut peaks, peak);
    store(&mut befores, before);
    for lane in lanes_of(bits(walks)) {
        let sum = i32::from(peaks[lane]) + i32::from(befores[lane]);
        let seen = group.seen[lane];
        places[lane] =
            walk(course, lane, (seen, places[lane]), sum, flips[lane]).unwrap_or_else(|| {
                // The stripe after a rising edge is a light one, which isn't flipped.
                tied_place(
                    course,
                    lane,
                    [group.last[lane], seen, nexts[lane]],
                    flips[lane] == 0,
                )
            });
    }
    load(&places)
}

/// The exact places of the newest edges of the lanes `lanes`, whose stripes have ended with the
/// extremes `peak`: `hi`, or where that isn't sure, what the samples say.
#[inline]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn settle(
    group: &Group,
    lanes: __m256i,
    stripes: (__m256i, __m256i, __m256i),
    (hi, under, next): (__m256i, __m256i, __m256i),
    course: Course<'_>,
) -> __m256i {
    let walks = _mm256_andnot_si256(surely_not_past(stripes.1, under, stripes.2), lanes);
    if !any(walks) {
        return hi;
    }
    rare();
    walk_lanes(group, walks, stripes, (hi, next), course)
}

/// Hands out the run of a lane that ends at the place `to`, if it is strong: its pairs reach the
/// fewest, and its mean period isn't above the band. A stripe that is cut at an end belongs to the
/// run, but neither to its pairs nor to its period.
#[cold]
#[inline(never)]
fn hand_out(group: &Group, lane: usize, to: i16, rule: Rule, runs: &mut Vec<Strong>) {
    let is_cut = group.cut[lane] != 0;
    let length = u64::from(group.run[lane].cast_unsigned()) - u64::from(is_cut);
    let pairs = length / 2;
    if pairs < u64::from(FEWEST_PAIRS.cast_unsigned()) || pairs < u64::from(rule.least) {
        return;
    }
    let first = if is_cut {
        group.second[lane]
    } else {
        group.from[lane]
    };
    let span = u64::from((group.last[lane] - first).cast_unsigned());
    let intervals = length - 1;
    let twice_span = 2 * span * rule.step;
    if u128::from(twice_span) > u128::from(rule.coarsest) * u128::from(intervals) {
        return;
    }
    // As `in_band_fine_q` has it: the mean period in sixteenths against the finest one.
    let finest = rule.finest >> 4;
    let fine = u16::try_from(finest).is_ok()
        && u128::from(twice_span >> 4) >= u128::from(finest) * u128::from(intervals);
    runs.push(Strong {
        lane: u8::try_from(lane).expect("one of 16 lanes"),
        fine,
        from: group.from[lane],
        to,
    });
}

/// Takes an edge at the exact places `place` into the runs of the lanes `lanes`, and hands out the
/// strong runs that end there. `$end`: it is the end of the line. A macro, so that the lanes stay in
/// registers: a function with the instructions of a processor family can't be forced inline.
///
/// A run grows while each period, from an edge to the next but one, lies in the band and is like
/// the period before it: five times the longer one is at most eight times the shorter one. The
/// period with the first stripe of a line or with its last one may only be the shorter one, because
/// the picture cuts that stripe. Where a run of three edges can't grow because its first period is
/// the shorter one, the side of a pattern cuts its first stripe, and it goes on. The same holds for
/// the last stripe of a run of four edges or more: its last edge then belongs to the run.
macro_rules! take {
    ($end:expr, $group:ident, $lanes:expr, $place:expr, $rule:ident, $runs:ident) => {{
        let (lanes, place, is_end): (__m256i, __m256i, bool) = ($lanes, $place, $end);
        let zero = _mm256_setzero_si256();
        let count = |edges: i16| _mm256_set1_epi16(edges);
        let (last, second_last) = (load(&$group.last), load(&$group.second_last));
        let (before, index) = (load(&$group.period), load(&$group.index));
        let (run, from, second, cut) = (
            load(&$group.run),
            load(&$group.from),
            load(&$group.second),
            load(&$group.cut),
        );
        let period = _mm256_sub_epi16(place, second_last);
        let shortest = count(SHORTEST - 1);
        let in_band = _mm256_andnot_si256(
            _mm256_cmpgt_epi16(period, count($rule.longest)),
            _mm256_cmpgt_epi16(period, shortest),
        );
        // Eight times the difference against three times the longer one. Both fit where the two
        // periods lie in the band, and elsewhere nobody asks.
        let apart = _mm256_abs_epi16(_mm256_sub_epi16(period, before));
        let longer = _mm256_max_epi16(period, before);
        let thrice = _mm256_add_epi16(longer, _mm256_add_epi16(longer, longer));
        let mut unlike = _mm256_cmpgt_epi16(_mm256_slli_epi16::<3>(apart), thrice);
        let shrinks = _mm256_cmpgt_epi16(before, period);
        let grows = _mm256_cmpgt_epi16(period, before);
        // The fourth edge of a line: the period before holds the first stripe.
        let fourth = _mm256_cmpeq_epi16(index, count(2));
        unlike = _mm256_or_si256(unlike, _mm256_and_si256(fourth, shrinks));
        if is_end {
            unlike = _mm256_or_si256(unlike, grows);
        }
        // With two edges a run has a period to ask, with three a period before it.
        let some = _mm256_and_si256(lanes, _mm256_cmpgt_epi16(run, count(1)));
        let out = _mm256_andnot_si256(in_band, some);
        let fails = _mm256_and_si256(
            _mm256_and_si256(some, in_band),
            _mm256_and_si256(_mm256_cmpgt_epi16(run, count(2)), unlike),
        );
        let cut_first = _mm256_and_si256(
            _mm256_and_si256(fails, _mm256_cmpeq_epi16(run, count(3))),
            _mm256_andnot_si256(_mm256_or_si256(fourth, shrinks), _mm256_set1_epi16(-1)),
        );
        let anew = _mm256_andnot_si256(cut_first, fails);
        let mut cut_last = zero;
        if !is_end {
            cut_last = _mm256_andnot_si256(
                grows,
                _mm256_and_si256(anew, _mm256_cmpgt_epi16(run, count(3))),
            );
        }
        let ends = _mm256_or_si256(out, anew);
        // A lane of `cut` is -1, and its first edge doesn't count.
        let counted = _mm256_add_epi16(run, cut);
        let strong = _mm256_and_si256(ends, _mm256_cmpgt_epi16(counted, count($rule.too_few())));
        if any(strong) {
            rare();
            let mut to = NONE;
            store(&mut to, _mm256_blendv_epi8(last, place, cut_last));
            for lane in lanes_of(bits(strong)) {
                hand_out($group, lane, to[lane], $rule, $runs);
            }
        }
        // A new run holds this edge and the one before, and after a period in the band the one before
        // that too.
        let new_run = _mm256_blendv_epi8(
            _mm256_add_epi16(run, count(1)),
            _mm256_blendv_epi8(count(3), count(2), out),
            ends,
        );
        let new_from = _mm256_blendv_epi8(from, _mm256_blendv_epi8(second_last, last, out), ends);
        let is_second = _mm256_cmpeq_epi16(run, count(1));
        let new_second = _mm256_blendv_epi8(
            _mm256_blendv_epi8(second, place, is_second),
            _mm256_blendv_epi8(last, place, out),
            ends,
        );
        let new_cut = _mm256_andnot_si256(ends, _mm256_or_si256(cut, cut_first));
        store(&mut $group.run, _mm256_blendv_epi8(run, new_run, lanes));
        store(&mut $group.from, _mm256_blendv_epi8(from, new_from, lanes));
        store(
            &mut $group.second,
            _mm256_blendv_epi8(second, new_second, lanes),
        );
        store(&mut $group.cut, _mm256_blendv_epi8(cut, new_cut, lanes));
        store(&mut $group.period, _mm256_blendv_epi8(before, period, lanes));
        store(&mut $group.index, _mm256_sub_epi16(index, lanes));
        store(
            &mut $group.second_last,
            _mm256_blendv_epi8(second_last, last, lanes),
        );
        store(&mut $group.last, _mm256_blendv_epi8(last, place, lanes));
    }};
}

fearless_simd::kernel!(
    /// Ends 16 lines. `end` is one past the last place of each, with [`SHIFT`] added: it is the
    /// last edge of a line that has one. Returns the lanes with the sign of a plateau, two bits
    /// for each: more than four edges, and four stripes after one another with the extremes
    /// `a, b, a, b`.
    pub(super) fn finish(
        avx2: Avx2,
        group: &mut Group,
        end: &Lanes16,
        rule: Rule,
        course: Course<'_>,
        runs: &mut Vec<Strong>,
    ) -> u32 {
        // After its end a lane reads its last sample again and again, so nothing has moved there.
        let begun = load(&group.begun);
        let (flip, peak, before) = (load(&group.flip), load(&group.peak), load(&group.before));
        let (hi, under, end) = (load(&group.hi), load(&group.under), load(end));
        let place = settle(group, begun, (flip, peak, before), (hi, under, end), course);
        take!(false, group, begun, place, rule, runs);
        take!(true, group, begun, end, rule, runs);
        let counted = _mm256_add_epi16(load(&group.run), load(&group.cut));
        let strong = _mm256_cmpgt_epi16(counted, _mm256_set1_epi16(rule.too_few()));
        for lane in lanes_of(bits(_mm256_and_si256(begun, strong))) {
            hand_out(group, lane, group.last[lane], rule, runs);
        }
        let last = _mm256_xor_si256(peak, flip);
        let [one, two, three] = [
            load(&group.ended[0]),
            load(&group.ended[1]),
            load(&group.ended[2]),
        ];
        let again = _mm256_and_si256(
            _mm256_cmpeq_epi16(last, two),
            _mm256_cmpeq_epi16(one, three),
        );
        let sign = _mm256_or_si256(load(&group.sign), _mm256_and_si256(begun, again));
        let many = _mm256_cmpgt_epi16(load(&group.edges), _mm256_set1_epi16(4));
        bits(_mm256_and_si256(sign, many))
    }
);

/// Reads one strip of 16 lines of a kind that isn't known before. `sign`: the lanes are rows, whose
/// stripes may show the sign of a plateau. Returns whether the dark limit has held up an edge, now
/// or before.
#[expect(
    clippy::too_many_arguments,
    reason = "the state, the samples and the rule"
)]
pub(super) fn read_kind(
    kind: usize,
    avx2: Avx2,
    group: &mut Group,
    samples: &[i16],
    steps: Steps,
    rule: Rule,
    sign: bool,
    course: Course<'_>,
    runs: &mut Vec<Strong>,
) -> bool {
    match kind {
        COLUMNS => strip::<COLUMNS>(avx2, group, samples, steps, rule, sign, course, runs),
        DIAGONALS => strip::<DIAGONALS>(avx2, group, samples, steps, rule, sign, course, runs),
        MORE_DIAGONALS => {
            strip::<MORE_DIAGONALS>(avx2, group, samples, steps, rule, sign, course, runs)
        }
        THIRDS => strip::<THIRDS>(avx2, group, samples, steps, rule, sign, course, runs),
        _ => strip::<NEIGHBOURS>(avx2, group, samples, steps, rule, sign, course, runs),
    }
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "the state, the samples and the rule"
)]
fn strip<const KIND: usize>(
    avx2: Avx2,
    group: &mut Group,
    samples: &[i16],
    steps: Steps,
    rule: Rule,
    sign: bool,
    course: Course<'_>,
    runs: &mut Vec<Strong>,
) -> bool {
    match (rule.dark == i16::MAX, sign) {
        (true, false) => {
            read::<KIND, false, false>(avx2, group, samples, steps, rule, course, runs)
        }
        (false, false) => {
            read::<KIND, true, false>(avx2, group, samples, steps, rule, course, runs)
        }
        (true, true) => read::<KIND, false, true>(avx2, group, samples, steps, rule, course, runs),
        (false, true) => read::<KIND, true, true>(avx2, group, samples, steps, rule, course, runs),
    }
}

/// The lanes of a scan while a strip is read.
#[derive(Clone, Copy)]
struct Live {
    flip: __m256i,
    peak: __m256i,
    before: __m256i,
    hi: __m256i,
    reach: __m256i,
    under: __m256i,
    held: __m256i,
    begun: __m256i,
    low: __m256i,
    /// The place of the step.
    at: __m256i,
}

/// The values that every step needs.
#[derive(Clone, Copy)]
struct Hot {
    less: __m256i,
    dark: __m256i,
    one: __m256i,
    two: __m256i,
}

/// The part of a step that every step runs. Gives the lanes whose stripe ends, the lanes whose
/// first edge rises, and how far each sample lies from the extreme of its stripe.
///
/// `$dark`: the rule has a dark limit. `$every`: every lane has had an edge.
macro_rules! quiet_step {
    ($dark:expr, $every:expr, $live:ident, $sample:ident, $hot:ident) => {{
        let value = _mm256_xor_si256($sample, $live.flip);
        let peak = _mm256_max_epi16($live.peak, value);
        // The samples use nearly the whole range, so a difference may exceed it: it stays at the
        // highest value then, which is no less than any change.
        let down = _mm256_subs_epi16(peak, value);
        let mut ends = _mm256_cmpgt_epi16(down, $hot.less);
        let mut rises = _mm256_setzero_si256();
        if !$every {
            let low = _mm256_min_epi16($live.low, $sample);
            let up = _mm256_cmpgt_epi16(_mm256_subs_epi16($sample, low), $hot.less);
            rises = _mm256_andnot_si256($live.begun, up);
            if $dark {
                // The darker side of a first edge that rises is the lowest sample.
                let too_light = _mm256_cmpgt_epi16(low, $hot.dark);
                $live.held = _mm256_or_si256($live.held, _mm256_and_si256(rises, too_light));
                rises = _mm256_andnot_si256(too_light, rises);
            }
            $live.low = low;
        }
        if $dark {
            let darker = _mm256_min_epi16($sample, _mm256_xor_si256(peak, $live.flip));
            let too_light = _mm256_cmpgt_epi16(darker, $hot.dark);
            $live.held = _mm256_or_si256($live.held, _mm256_and_si256(ends, too_light));
            ends = _mm256_andnot_si256(too_light, ends);
        }
        // The sample at `hi` may no longer lie past the middle between `before` and `peak`. That
        // only happens in a step that raises `peak`, so the sample of this step is the extreme, and
        // the highest sample before it is the extreme so far.
        let up = _mm256_subs_epi16(peak, $live.reach);
        let back = _mm256_subs_epi16($live.reach, $live.before);
        let gone = _mm256_cmpgt_epi16(_mm256_adds_epi16(up, $hot.two), back);
        $live.hi = _mm256_blendv_epi8($live.hi, $live.at, gone);
        $live.under = _mm256_blendv_epi8($live.under, $live.peak, gone);
        $live.reach = _mm256_blendv_epi8($live.reach, value, gone);
        $live.peak = peak;
        (ends, rises, down)
    }};
}

/// The lanes of `tie` whose step is exactly the change high, but has no edge by the exact
/// luminance: no sample since the edge before, or since the start of the line, differs from this
/// one by the change. A lane whose line is over has none either.
#[cold]
#[inline(never)]
#[target_feature(enable = "avx2,bmi1,bmi2,lzcnt,popcnt")]
fn no_edge(
    group: &Group,
    (at, flip): (__m256i, __m256i),
    (tie, rises): (__m256i, __m256i),
    rule: Rule,
    course: Course<'_>,
) -> __m256i {
    let (mut places, mut flips, mut none) = (NONE, NONE, NONE);
    store(&mut places, at);
    store(&mut flips, flip);
    let rises = bits(rises);
    for lane in lanes_of(bits(tie)) {
        // After its end a lane reads the last sample of its line again, which had no edge. The
        // plane has no sample for such a step.
        if places[lane] >= course.end[lane] {
            none[lane] = -1;
            continue;
        }
        // A dark stripe ends with an edge that rises.
        let rising = rises >> (2 * lane) & 1 != 0 || flips[lane] != 0;
        let back = usize::from((places[lane] - group.seen[lane]).cast_unsigned());
        let pixel = course.pixel(lane, places[lane]);
        #[cfg(test)]
        count(0);
        if !resolve_d_eq_change_q(
            course.view,
            pixel,
            course.stride,
            back,
            rising,
            rule.exact_change,
        ) {
            #[cfg(test)]
            count(1);
            none[lane] = -1;
        }
    }
    load(&none)
}

/// The rest of a step in which some lanes have an edge: the edges before them are final and go
/// into the runs, and the new ones are noted. `$samples` holds the samples of the step and of the
/// step before, `$found` what `quiet_step!` gave. A macro for the reason `take!` is one.
///
/// `$every`: every lane has had an edge. `$sign`: the lanes are rows.
macro_rules! edge_step {
    (
        $every:expr, $sign:expr, $live:ident, $group:ident, $samples:expr, $found:expr,
        $rule:ident, $course:ident, $runs:ident
    ) => {{
        let (every, sign): (bool, bool) = ($every, $sign);
        let (sample, prev): (__m256i, __m256i) = $samples;
        let (mut ends, mut rises, down): (__m256i, __m256i, __m256i) = $found;
        let change = _mm256_set1_epi16($rule.change);
        let mut tie = _mm256_and_si256(ends, _mm256_cmpeq_epi16(down, change));
        // The extreme of the stripe that ends, as the plane has it.
        let mut ended = _mm256_xor_si256($live.peak, $live.flip);
        if !every {
            let up = _mm256_subs_epi16(sample, $live.low);
            tie = _mm256_or_si256(tie, _mm256_and_si256(rises, _mm256_cmpeq_epi16(up, change)));
            ended = _mm256_blendv_epi8(ended, $live.low, rises);
        }
        if any(tie) {
            rare();
            let none = no_edge($group, ($live.at, $live.flip), (tie, rises), $rule, $course);
            ends = _mm256_andnot_si256(none, ends);
            rises = _mm256_andnot_si256(none, rises);
        }
        let edge = _mm256_or_si256(ends, rises);
        // The lanes whose edge isn't their first one.
        let again = _mm256_and_si256($live.begun, edge);
        if any(again) {
            let stripes = ($live.flip, $live.peak, $live.before);
            let stripes_end = ($live.hi, $live.under, $live.at);
            let place = settle($group, again, stripes, stripes_end, $course);
            take!(false, $group, again, place, $rule, $runs);
        }
        if sign {
            let [one, two, three] = [
                load(&$group.ended[0]),
                load(&$group.ended[1]),
                load(&$group.ended[2]),
            ];
            let same = _mm256_and_si256(
                _mm256_cmpeq_epi16(ended, two),
                _mm256_cmpeq_epi16(one, three),
            );
            let sign = _mm256_or_si256(load(&$group.sign), _mm256_and_si256(edge, same));
            store(&mut $group.sign, sign);
            store(&mut $group.ended[2], _mm256_blendv_epi8(three, two, edge));
            store(&mut $group.ended[1], _mm256_blendv_epi8(two, one, edge));
            store(&mut $group.ended[0], _mm256_blendv_epi8(one, ended, edge));
            // A lane of the mask is -1.
            let edges = _mm256_sub_epi16(load(&$group.edges), edge);
            store(&mut $group.edges, edges);
        }
        // A first edge that rises leaves a light stripe, as a lane without an edge is read.
        let flip = _mm256_xor_si256($live.flip, _mm256_andnot_si256(rises, ends));
        let value = _mm256_xor_si256(sample, flip);
        let seen = _mm256_blendv_epi8(load(&$group.seen), $live.at, edge);
        store(&mut $group.seen, seen);
        $live.reach = _mm256_blendv_epi8($live.reach, value, edge);
        $live.under = _mm256_blendv_epi8($live.under, _mm256_xor_si256(prev, flip), edge);
        $live.hi = _mm256_blendv_epi8($live.hi, $live.at, edge);
        $live.before = _mm256_blendv_epi8($live.before, _mm256_xor_si256(ended, flip), edge);
        $live.peak = _mm256_blendv_epi8($live.peak, value, edge);
        $live.begun = _mm256_or_si256($live.begun, edge);
        $live.flip = flip;
    }};
}

fearless_simd::kernel!(
    fn read<const KIND: usize, const DARK: bool, const SIGN: bool>(
        avx2: Avx2,
        group: &mut Group,
        samples: &[i16],
        steps: Steps,
        rule: Rule,
        course: Course<'_>,
        runs: &mut Vec<Strong>,
    ) -> bool {
        let Steps {
            from, step, count, ..
        } = steps;
        assert!(
            (1..=STRIP).contains(&count)
                && step >= WINDOW[KIND]
                && from + (count - 1) * step + WINDOW[KIND] <= samples.len(),
            "a strip with the windows of all its steps"
        );
        // The window of each row starts `step` samples after that of the row before.
        let samples = &samples[..from + (count - 1) * step + WINDOW[KIND]];
        let first_place = i16::try_from(steps.place).expect("a place on a short line");
        let own = load(&WINDOWS[KIND].own);
        let hot = Hot {
            less: _mm256_set1_epi16(rule.change - 1),
            dark: _mm256_set1_epi16(rule.dark),
            one: _mm256_set1_epi16(1),
            two: _mm256_set1_epi16(2),
        };
        let mut live = Live {
            flip: load(&group.flip),
            peak: load(&group.peak),
            before: load(&group.before),
            hi: load(&group.hi),
            reach: load(&group.reach),
            under: load(&group.under),
            held: load(&group.held),
            begun: load(&group.begun),
            low: load(&group.low),
            at: _mm256_set1_epi16(first_place + SHIFT),
        };
        // Where the window of the row to read next starts.
        let mut offset = from;
        let sample_at = |offset: usize| {
            samples
                .get(offset..)
                .and_then(|window| pick::<KIND>(window, own))
        };
        // The samples of the step before the one whose row was read last. The first sample of a
        // line has no edge.
        let before = |offset: usize, sample: __m256i| {
            offset
                .checked_sub(2 * step)
                .and_then(sample_at)
                .unwrap_or(sample)
        };
        if group.some == NO_LANE {
            // Without an edge a lane is a light stripe that isn't flipped: `peak` is its highest
            // sample. A step only asks whether the lowest and the highest one are a change apart.
            let (mut low, mut high) = (live.low, live.peak);
            let mut read = 0;
            while let Some(sample) = sample_at(offset) {
                let (lower, higher) = (
                    _mm256_min_epi16(low, sample),
                    _mm256_max_epi16(high, sample),
                );
                let mut apart = _mm256_cmpgt_epi16(_mm256_subs_epi16(higher, lower), hot.less);
                if DARK {
                    // The darker side of a first edge is the lowest sample.
                    apart = _mm256_andnot_si256(_mm256_cmpgt_epi16(lower, hot.dark), apart);
                }
                if any(apart) {
                    // The full step reads this row again.
                    group.some = SOME_LANES;
                    break;
                }
                (low, high) = (lower, higher);
                (read, offset) = (read + 1, offset + step);
            }
            if DARK {
                // The lanes that are a change apart are the ones that the dark limit holds up.
                let apart = _mm256_cmpgt_epi16(_mm256_subs_epi16(high, low), hot.less);
                live.held = _mm256_or_si256(live.held, apart);
            }
            (live.low, live.peak) = (low, high);
            live.at = _mm256_add_epi16(live.at, _mm256_set1_epi16(read));
        }
        if group.some == SOME_LANES {
            while let Some(sample) = sample_at(offset) {
                let found = quiet_step!(DARK, false, live, sample, hot);
                offset += step;
                if any(_mm256_or_si256(found.0, found.1)) {
                    rare();
                    let samples = (sample, before(offset, sample));
                    edge_step!(false, SIGN, live, group, samples, found, rule, course, runs);
                    if _mm256_movemask_epi8(live.begun) == -1 {
                        group.some = EVERY_LANE;
                        live.at = _mm256_add_epi16(live.at, hot.one);
                        break;
                    }
                }
                live.at = _mm256_add_epi16(live.at, hot.one);
            }
        }
        if group.some == EVERY_LANE {
            while let Some(sample) = sample_at(offset) {
                let found = quiet_step!(DARK, true, live, sample, hot);
                offset += step;
                if any(found.0) {
                    rare();
                    let samples = (sample, before(offset, sample));
                    edge_step!(true, SIGN, live, group, samples, found, rule, course, runs);
                }
                live.at = _mm256_add_epi16(live.at, hot.one);
            }
        }
        store(&mut group.flip, live.flip);
        store(&mut group.peak, live.peak);
        store(&mut group.before, live.before);
        store(&mut group.hi, live.hi);
        store(&mut group.reach, live.reach);
        store(&mut group.under, live.under);
        store(&mut group.held, live.held);
        store(&mut group.begun, live.begun);
        store(&mut group.low, live.low);
        DARK && any(live.held)
    }
);

fearless_simd::kernel!(
    /// Turns 16 samples of each of 16 rows into 16 steps: step `x` holds sample `x` of every row, in
    /// the order of the rows.
    pub(super) fn turn(avx2: Avx2, rows: [&[i16; 16]; 16], steps: &mut [Lanes16; 16]) {
        let zero = _mm256_setzero_si256();
        let mut twos = [zero; 16];
        for pair in 0..8 {
            let (even, odd) = (load(rows[2 * pair]), load(rows[2 * pair + 1]));
            twos[2 * pair] = _mm256_unpacklo_epi16(even, odd);
            twos[2 * pair + 1] = _mm256_unpackhi_epi16(even, odd);
        }
        let mut fours = [zero; 16];
        for four in 0..4 {
            let of = &twos[4 * four..4 * four + 4];
            fours[4 * four] = _mm256_unpacklo_epi32(of[0], of[2]);
            fours[4 * four + 1] = _mm256_unpackhi_epi32(of[0], of[2]);
            fours[4 * four + 2] = _mm256_unpacklo_epi32(of[1], of[3]);
            fours[4 * four + 3] = _mm256_unpackhi_epi32(of[1], of[3]);
        }
        // Each half of a vector now holds two samples of four rows, one step after the other.
        let mut eights = [zero; 16];
        for half in 0..2 {
            for part in 0..4 {
                let (low, high) = (fours[8 * half + part], fours[8 * half + 4 + part]);
                eights[8 * half + 2 * part] = _mm256_unpacklo_epi64(low, high);
                eights[8 * half + 2 * part + 1] = _mm256_unpackhi_epi64(low, high);
            }
        }
        for step in 0..8 {
            let (low, high) = (eights[step], eights[8 + step]);
            store(
                &mut steps[step],
                _mm256_permute2x128_si256::<0x20>(low, high),
            );
            store(
                &mut steps[8 + step],
                _mm256_permute2x128_si256::<0x31>(low, high),
            );
        }
    }
);
