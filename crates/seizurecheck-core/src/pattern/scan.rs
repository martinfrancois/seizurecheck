//! The scan: edges and chains of stripes along every line of four directions.
//!
//! `docs/architecture/pattern-model.md`, section "Scan", is the design, and
//! `docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md` the decision. Each line
//! is scanned on its own and writes only the samples on it, and every pixel lies on one line of
//! each direction, so the lines of a direction can be scanned in any order.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::band::{Band, CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use crate::bands::{BAND_ROWS, Bands};
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::rule_set::{CriticalDifference, ScanBound};

/// The four scan directions, in the order in which a tie between them is broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Rows, left to right.
    Rows,
    /// Columns, top to bottom.
    Columns,
    /// Diagonals down and to the right.
    DownRight,
    /// Diagonals down and to the left.
    DownLeft,
}

/// Every direction, in the order of [`Direction`].
pub(crate) const DIRECTIONS: [Direction; 4] = [
    Direction::Rows,
    Direction::Columns,
    Direction::DownRight,
    Direction::DownLeft,
];

impl Direction {
    /// The length of one step along a line, in 1/256 pixel: 256 along a row or a column, and
    /// `256 * sqrt(2)` = 362.04 rounded down along a diagonal.
    pub(crate) const fn step(self) -> u64 {
        match self {
            Self::Rows | Self::Columns => PERIOD_UNITS,
            Self::DownRight | Self::DownLeft => 362,
        }
    }

    /// The position of this direction in [`DIRECTIONS`].
    pub(crate) const fn index(self) -> usize {
        self as usize
    }

    /// The direction at right angles to this one: columns across rows, and the one diagonal
    /// across the other.
    pub(crate) const fn across(self) -> Self {
        match self {
            Self::Rows => Self::Columns,
            Self::Columns => Self::Rows,
            Self::DownRight => Self::DownLeft,
            Self::DownLeft => Self::DownRight,
        }
    }

    /// How far apart two neighbouring samples of a line lie in a frame `width` pixels wide, as a
    /// difference of their indices in the frame: [`Self::along`] with its rows `width` long.
    fn stride(self, width: usize) -> usize {
        let (columns, rows) = self.along();
        (width * rows.unsigned_abs())
            .checked_add_signed(columns)
            .expect("a frame at least one pixel wide")
    }

    /// One step along a line, as `(columns, rows)`: from a sample to the next, which is the
    /// order in which a stripe's distances to its start and its end are counted.
    pub(crate) const fn along(self) -> (isize, isize) {
        match self {
            Self::Rows => (1, 0),
            Self::Columns => (0, 1),
            Self::DownRight => (1, 1),
            Self::DownLeft => (-1, 1),
        }
    }
}

/// The least stripe pairs a chain needs to be kept. Two pairs also make a direction count as
/// crossing in the checkerboard test.
pub(crate) const LEAST_PAIRS: usize = 2;

/// The shortest period, in steps, that a chain can hold: one light and one dark sample.
const SHORTEST_PERIOD_STEPS: usize = 2;

/// Two neighbouring periods are similar when they differ by at most one step or by at most this
/// share of the longer one: 3/8, the strictest value that keeps every negative test of the
/// pattern prototype passing (step 3 of the four-step procedure). See
/// `docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md`.
const REGULARITY_TOLERANCE: (usize, usize) = (3, 8);

/// The tolerance behind a chain's `even` flag: neighbouring periods within 1/8 of the longer
/// one. The flag is reported and changes no verdict.
const EVEN_TOLERANCE: (usize, usize) = (1, 8);

/// The distance to an end of a stripe that is this many samples away or farther: a distance
/// takes one byte, so a sample that far from an end does not know where the end is. The motion
/// stage counts a pixel with both ends out of reach as changing, an interpretation that
/// `docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md` records.
pub(crate) const OUT_OF_REACH: u8 = u8::MAX;

/// What a chain writes to one sample of its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChainSample {
    /// The stripe pairs of the chain, at most 255. 0 where no chain was kept.
    pub(crate) pairs: u8,
    /// Bit 0: the sample's stripe is light. Bit 1: the chain is even.
    flags: u8,
    /// The distance to the first sample of the sample's stripe, at most [`OUT_OF_REACH`].
    pub(crate) to_start: u8,
    /// The distance to the last sample of the sample's stripe, at most [`OUT_OF_REACH`].
    pub(crate) to_end: u8,
    /// The chain's mean period in 1/16 pixel, rounded down, at most 65,535.
    pub(crate) period: u16,
}

const LIGHT: u8 = 1;
const EVEN: u8 = 2;

impl ChainSample {
    /// Whether the sample's stripe is light.
    pub(crate) fn light(self) -> bool {
        self.flags & LIGHT != 0
    }

    /// Whether every pair of neighbouring periods of the chain is within 1/8 of each other.
    pub(crate) fn even(self) -> bool {
        self.flags & EVEN != 0
    }

    /// A sample of a chain of `pairs` pairs with a period of `period` sixteenths of a pixel, on
    /// a light or a dark stripe one sample wide.
    #[cfg(test)]
    pub(crate) fn striped(pairs: u8, period: u16, light: bool) -> Self {
        Self {
            pairs,
            flags: if light { LIGHT } else { 0 },
            to_start: 0,
            to_end: 0,
            period,
        }
    }
}

/// Whether two periods differ by at most one step or by at most `numerator / denominator` of
/// the longer one.
fn within(a: usize, b: usize, (numerator, denominator): (usize, usize)) -> bool {
    let difference = a.abs_diff(b);
    difference <= 1 || denominator * difference <= numerator * a.max(b)
}

/// An edge: sample `at` is the first of a new stripe, light after a rising edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Edge {
    at: usize,
    rising: bool,
    /// The extreme of the stripe that starts at this edge: its lightest sample when it is
    /// light, its darkest when it is dark. The edge one past the last sample starts no stripe
    /// and holds 0, which nothing reads.
    extreme: u32,
}

/// Moves every edge but the frame's two to the first sample of its new stripe's side of the
/// middle between the extremes of the stripes on either side of it.
///
/// `find_edges` finds an edge at the first sample that differs from the stripe before by the
/// critical difference, which on a soft edge is a sample on its far shoulder. When the edge only
/// gets sharper or softer, as compression makes it at every I-frame, that sample changes and the
/// motion stage reads an edge that moves. The middle stays where it is, see
/// `docs/adr/0207-an-edge-lies-at-the-middle-between-its-two-stripes.md`.
fn move_to_the_middle(samples: &[u32], edges: &mut [Edge]) {
    let count = edges.len();
    for index in 1..count - 1 {
        let (before, after) = (edges[index - 1].extreme, edges[index].extreme);
        let rising = edges[index].rising;
        let mut at = edges[index].at;
        // SDR/HDR luminances are <= 2^30 < u32::MAX / 2, so `before + after` and `2 * s` fit u32.
        if (before | after) < (1_u32 << 30) {
            let twice_the_middle = before + after;
            if rising {
                if 2 * samples[at] >= twice_the_middle {
                    while 2 * samples[at - 1] >= twice_the_middle {
                        at -= 1;
                    }
                } else {
                    while 2 * samples[at] < twice_the_middle {
                        at += 1;
                    }
                }
            } else if 2 * samples[at] <= twice_the_middle {
                while 2 * samples[at - 1] <= twice_the_middle {
                    at -= 1;
                }
            } else {
                while 2 * samples[at] > twice_the_middle {
                    at += 1;
                }
            }
            edges[index].at = at;
            continue;
        }
        let twice_the_middle = u64::from(before) + u64::from(after);
        let past = |at: usize| {
            let twice = 2 * u64::from(samples[at]);
            if rising {
                twice >= twice_the_middle
            } else {
                twice <= twice_the_middle
            }
        };
        if past(at) {
            while past(at - 1) {
                at -= 1;
            }
        } else {
            while !past(at) {
                at += 1;
            }
        }
        edges[index].at = at;
    }
}

/// Extracts `(change, max_dark)` when `critical` has no bright-state contrast
/// and positive absolute threshold, enabling branch-free chunked edge scanning.
fn absolute_only(critical: CriticalDifference) -> Option<(u32, u32)> {
    if critical.bright_state_contrast.is_some() {
        return None;
    }
    let units = u64::from(LUMINANCE_UNITS_PER_CD_M2);
    let change = u32::try_from(u64::from(critical.least_change_cd_m2) * units).ok()?;
    if change == 0 {
        return None;
    }
    let max_dark = match critical.darker_state_below_cd_m2 {
        None => u32::MAX,
        Some(0) => return None,
        Some(level) => u32::try_from(u64::from(level) * units - 1).unwrap_or(u32::MAX),
    };
    Some((change, max_dark))
}

/// The least and the greatest of 16 samples, in four independent lanes so that the comparisons
/// do not wait on each other. Flipping the top bit keeps the order of the samples as signed
/// integers, which baseline x86-64 compares four at a time.
#[inline(always)]
fn chunk_min_max(chunk: &[u32]) -> (u32, u32) {
    const FLIP: u32 = 1 << 31;
    let chunk: &[u32; 16] = chunk.try_into().expect("16 samples");
    let mut low = [i32::MAX; 4];
    let mut high = [i32::MIN; 4];
    for quad in chunk.as_chunks::<4>().0 {
        for lane in 0..4 {
            let value = (quad[lane] ^ FLIP).cast_signed();
            low[lane] = low[lane].min(value);
            high[lane] = high[lane].max(value);
        }
    }
    let low = low[0].min(low[1]).min(low[2].min(low[3]));
    let high = high[0].max(high[1]).max(high[2].max(high[3]));
    (low.cast_unsigned() ^ FLIP, high.cast_unsigned() ^ FLIP)
}

/// Fast-path edge finder for absolute-only critical differences, bit-for-bit
/// identical to [`find_edges_general`] without `ScanBound` enum overhead.
/// Returns `(line_max, has_plateau_candidate)` where `has_plateau_candidate` is
/// `true` whenever `edges` contains 4 consecutive stripes with alternating equal
/// extremes `[A, B, A, B]` (a necessary condition for any 5-transition plateau run).
#[expect(
    clippy::too_many_lines,
    reason = "per-line edge state machine: the first-edge search and the light- and dark-stripe loops hand the stripe's extremes and position from one to the next"
)]
fn find_edges_absolute(
    samples: &[u32],
    change: u32,
    max_dark: u32,
    min_edges: usize,
    edges: &mut Vec<Edge>,
) -> (u32, bool) {
    edges.clear();
    let Some((&first, _)) = samples.split_first() else {
        return (0, false);
    };
    edges.push(Edge {
        at: 0,
        rising: false,
        extreme: first,
    });
    // For all photometric values (<= 2^30) and SDR thresholds, `d + change` fits in `u32`
    // and `u32::MAX` is unreachable; guard only against synthetic `u32::MAX` samples.
    let max_dark_eff = max_dark.min(u32::MAX - change);
    let rise_incl = |d: u32| -> u32 {
        if d <= max_dark_eff {
            d + change
        } else {
            u32::MAX
        }
    };
    let fall_excl = |b: u32| -> u32 {
        if b >= change {
            (b - change).min(max_dark) + 1
        } else {
            0
        }
    };
    let len = samples.len();
    let mut at = 1_usize;
    let mut line_max = first;
    let mut lowest = first;
    let mut highest = first;
    let mut rise_from_low = rise_incl(first);
    let mut fall_from_high = fall_excl(first);
    let mut state: u8 = 0;
    let mut extreme = first;
    let mut bound = 0_u32;

    // State 0: find the first qualifying edge, skipping 16-pixel chunks whose min/max
    // envelope cannot cross either threshold.
    'state0: {
        while at + 16 <= len {
            let (cmin, cmax) = chunk_min_max(&samples[at..at + 16]);
            let nlow = lowest.min(cmin);
            let nhigh = highest.max(cmax);
            let nrise = rise_incl(nlow);
            let nfall = fall_excl(nhigh);
            if cmax < nrise && cmin >= nfall {
                lowest = nlow;
                highest = nhigh;
                rise_from_low = nrise;
                fall_from_high = nfall;
                at += 16;
                continue;
            }
            let stop = at + 16;
            while at < stop {
                let value = samples[at];
                if value < lowest {
                    lowest = value;
                    rise_from_low = rise_incl(value);
                } else if value > highest {
                    highest = value;
                    fall_from_high = fall_excl(value);
                }
                if value >= rise_from_low && (value != u32::MAX || lowest <= max_dark_eff) {
                    let last = edges.len() - 1;
                    edges[last].extreme = lowest;
                    edges.push(Edge {
                        at,
                        rising: true,
                        extreme: value,
                    });
                    line_max = highest.max(value);
                    state = 1;
                    extreme = value;
                    bound = fall_excl(value);
                    at += 1;
                    break 'state0;
                }
                if value < fall_from_high {
                    let last = edges.len() - 1;
                    edges[last].extreme = highest;
                    edges.push(Edge {
                        at,
                        rising: false,
                        extreme: value,
                    });
                    line_max = highest;
                    state = 2;
                    extreme = value;
                    bound = rise_incl(value);
                    at += 1;
                    break 'state0;
                }
                at += 1;
            }
        }
        while at < len {
            let value = samples[at];
            if value < lowest {
                lowest = value;
                rise_from_low = rise_incl(value);
            } else if value > highest {
                highest = value;
                fall_from_high = fall_excl(value);
            }
            if value >= rise_from_low && (value != u32::MAX || lowest <= max_dark_eff) {
                let last = edges.len() - 1;
                edges[last].extreme = lowest;
                edges.push(Edge {
                    at,
                    rising: true,
                    extreme: value,
                });
                line_max = highest.max(value);
                state = 1;
                extreme = value;
                bound = fall_excl(value);
                at += 1;
                break 'state0;
            }
            if value < fall_from_high {
                let last = edges.len() - 1;
                edges[last].extreme = highest;
                edges.push(Edge {
                    at,
                    rising: false,
                    extreme: value,
                });
                line_max = highest;
                state = 2;
                extreme = value;
                bound = rise_incl(value);
                at += 1;
                break 'state0;
            }
            at += 1;
        }
    }
    if state == 0 {
        line_max = highest;
    }

    // Hoisted alternating light-stripe (state 1) and dark-stripe (state 2) loops with
    // 16-pixel monotonic-envelope fast skips (auto-vectorizes to SIMD min/max).
    while at < len {
        if state == 1 {
            'state1: {
                while at + 16 <= len {
                    let (cmin, cmax) = chunk_min_max(&samples[at..at + 16]);
                    let new_ext = extreme.max(cmax);
                    let new_bound = fall_excl(new_ext);
                    if cmin >= new_bound {
                        extreme = new_ext;
                        bound = new_bound;
                        at += 16;
                        continue;
                    }
                    let stop = at + 16;
                    while at < stop {
                        let value = samples[at];
                        if value < bound {
                            let last = edges.len() - 1;
                            edges[last].extreme = extreme;
                            line_max = line_max.max(extreme);
                            edges.push(Edge {
                                at,
                                rising: false,
                                extreme: value,
                            });
                            state = 2;
                            extreme = value;
                            bound = rise_incl(value);
                            at += 1;
                            break 'state1;
                        }
                        if value > extreme {
                            extreme = value;
                            bound = fall_excl(extreme);
                        }
                        at += 1;
                    }
                }
                while at < len {
                    let value = samples[at];
                    if value < bound {
                        let last = edges.len() - 1;
                        edges[last].extreme = extreme;
                        line_max = line_max.max(extreme);
                        edges.push(Edge {
                            at,
                            rising: false,
                            extreme: value,
                        });
                        state = 2;
                        extreme = value;
                        bound = rise_incl(value);
                        at += 1;
                        break 'state1;
                    }
                    if value > extreme {
                        extreme = value;
                        bound = fall_excl(extreme);
                    }
                    at += 1;
                }
            }
        } else {
            'state2: {
                while at + 16 <= len {
                    let (cmin, cmax) = chunk_min_max(&samples[at..at + 16]);
                    let new_ext = extreme.min(cmin);
                    let new_bound = rise_incl(new_ext);
                    if cmax < new_bound {
                        line_max = line_max.max(cmax);
                        extreme = new_ext;
                        bound = new_bound;
                        at += 16;
                        continue;
                    }
                    let stop = at + 16;
                    while at < stop {
                        let value = samples[at];
                        if value >= bound && (value != u32::MAX || extreme <= max_dark_eff) {
                            let last = edges.len() - 1;
                            edges[last].extreme = extreme;
                            edges.push(Edge {
                                at,
                                rising: true,
                                extreme: value,
                            });
                            state = 1;
                            extreme = value;
                            bound = fall_excl(value);
                            at += 1;
                            break 'state2;
                        }
                        line_max = line_max.max(value);
                        if value < extreme {
                            extreme = value;
                            bound = rise_incl(extreme);
                        }
                        at += 1;
                    }
                }
                while at < len {
                    let value = samples[at];
                    if value >= bound && (value != u32::MAX || extreme <= max_dark_eff) {
                        let last = edges.len() - 1;
                        edges[last].extreme = extreme;
                        edges.push(Edge {
                            at,
                            rising: true,
                            extreme: value,
                        });
                        state = 1;
                        extreme = value;
                        bound = fall_excl(value);
                        at += 1;
                        break 'state2;
                    }
                    line_max = line_max.max(value);
                    if value < extreme {
                        extreme = value;
                        bound = rise_incl(extreme);
                    }
                    at += 1;
                }
            }
        }
    }
    if state != 0 {
        let last = edges.len() - 1;
        edges[last].extreme = extreme;
        if state == 1 {
            line_max = line_max.max(extreme);
        }
    }
    let has_plateau_candidate = edges.len() > 2 * LEAST_PAIRS + 1
        && edges
            .windows(4)
            .any(|w| w[0].extreme == w[2].extreme && w[1].extreme == w[3].extreme);
    if edges.len() == 1 || edges.len() + 1 < min_edges {
        edges.clear();
        return (line_max, has_plateau_candidate);
    }
    edges[0].rising = !edges[1].rising;
    let last = edges[edges.len() - 1].rising;
    edges.push(Edge {
        at: samples.len(),
        rising: !last,
        extreme: 0,
    });
    move_to_the_middle(samples, edges);
    (line_max, has_plateau_candidate)
}

/// Finds the edges of `samples` into `edges`, with the frame's edge as an edge at the first
/// sample and one past the last sample, each of the sense that alternates with its neighbour.
/// A line with fewer than `min_edges` total edges (including the two frame edges) gets none.
/// Returns `(line_max, has_five_interior_edges)`.
fn find_edges_with_min(
    samples: &[u32],
    critical: CriticalDifference,
    min_edges: usize,
    edges: &mut Vec<Edge>,
) -> (u32, bool) {
    if let Some((change, max_dark)) = absolute_only(critical) {
        return find_edges_absolute(samples, change, max_dark, min_edges, edges);
    }
    find_edges_general(samples, critical, min_edges, edges)
}

#[cfg(test)]
fn find_edges(samples: &[u32], critical: CriticalDifference, edges: &mut Vec<Edge>) {
    find_edges_with_min(samples, critical, 0, edges);
}

fn find_edges_general(
    samples: &[u32],
    critical: CriticalDifference,
    min_edges: usize,
    edges: &mut Vec<Edge>,
) -> (u32, bool) {
    edges.clear();
    let Some((&first, rest)) = samples.split_first() else {
        return (0, false);
    };
    // The slot at the front is for the frame's edge.
    edges.push(Edge {
        at: 0,
        rising: false,
        extreme: first,
    });
    let mut line_max = first;
    let (mut lowest, mut highest) = (first, first);
    let mut rise_from_low = critical.brighter_bound(first);
    let mut fall_from_high = critical.max_darker_reaching(first);
    // 0: None yet, 1: light stripe (tracking high), 2: dark stripe (tracking low).
    let mut state: u8 = 0;
    let mut extreme = first;
    let mut fall_at = ScanBound::Never;
    let mut rise_at = ScanBound::Never;
    let record = |edges: &mut Vec<Edge>, prev_extreme: u32, at: usize, rising: bool, value: u32| {
        let last = edges.len() - 1;
        edges[last].extreme = prev_extreme;
        edges.push(Edge {
            at,
            rising,
            extreme: value,
        });
    };
    for (offset, &value) in rest.iter().enumerate() {
        let at = offset + 1;
        line_max = line_max.max(value);
        match state {
            0 => {
                if value < lowest {
                    lowest = value;
                    rise_from_low = critical.brighter_bound(value);
                } else if value > highest {
                    highest = value;
                    fall_from_high = critical.max_darker_reaching(value);
                }
                if rise_from_low.rises(critical, lowest, value) {
                    record(edges, lowest, at, true, value);
                    state = 1;
                    extreme = value;
                    fall_at = critical.max_darker_reaching(value);
                } else if fall_from_high.falls(critical, value, highest) {
                    record(edges, highest, at, false, value);
                    state = 2;
                    extreme = value;
                    rise_at = critical.brighter_bound(value);
                }
            }
            1 => {
                if value > extreme {
                    extreme = value;
                    fall_at = critical.max_darker_reaching(value);
                } else if fall_at.falls(critical, value, extreme) {
                    record(edges, extreme, at, false, value);
                    state = 2;
                    extreme = value;
                    rise_at = critical.brighter_bound(value);
                }
            }
            _ => {
                if value < extreme {
                    extreme = value;
                    rise_at = critical.brighter_bound(value);
                } else if rise_at.rises(critical, extreme, value) {
                    record(edges, extreme, at, true, value);
                    state = 1;
                    extreme = value;
                    fall_at = critical.max_darker_reaching(value);
                }
            }
        }
    }
    if state != 0 {
        let last = edges.len() - 1;
        edges[last].extreme = extreme;
    }
    let has_plateau_candidate = edges.len() > 2 * LEAST_PAIRS + 1
        && edges
            .windows(4)
            .any(|w| w[0].extreme == w[2].extreme && w[1].extreme == w[3].extreme);
    if edges.len() == 1 || edges.len() + 1 < min_edges {
        edges.clear();
        return (line_max, has_plateau_candidate);
    }
    edges[0].rising = !edges[1].rising;
    let last = edges[edges.len() - 1].rising;
    edges.push(Edge {
        at: samples.len(),
        rising: !last,
        extreme: 0,
    });
    move_to_the_middle(samples, edges);
    (line_max, has_plateau_candidate)
}

/// The parameters of one direction's scan.
#[derive(Clone, Copy, Debug)]
struct ChainLimits {
    /// One step along the line in 1/256 pixel.
    step: u64,
    /// The longest period in steps.
    longest: usize,
    /// The longest mean period of a chain, in 1/256 pixel.
    coarsest: u64,
}

impl ChainLimits {
    fn new(direction: Direction, band: &Band) -> Self {
        let step = direction.step();
        Self {
            step,
            longest: usize::try_from(band.coarsest_along_a_line.div_ceil(step))
                .unwrap_or(usize::MAX),
            coarsest: band.coarsest_along_a_line,
        }
    }
}

/// The period at edge `index`: the steps between it and the edge two before, of the same sense.
fn period(edges: &[Edge], index: usize) -> usize {
    edges[index].at - edges[index - 2].at
}

/// Visits regular runs of edges in their order along the line.
fn regular_runs(
    edges: &[Edge],
    limits: ChainLimits,
    mut visit: impl FnMut(usize, usize, [bool; 2]),
) {
    let count = edges.len();
    if count == 0 {
        return;
    }
    // A stripe that the frame's edge cuts shows at most its whole width, so the period that
    // holds it may be the shorter of two neighbours and not the longer.
    let joins = |next: usize| {
        within(
            period(edges, next),
            period(edges, next - 1),
            REGULARITY_TOLERANCE,
        ) && !(next == 3 && period(edges, 2) > period(edges, 3))
            && !(next == count - 1 && period(edges, count - 1) > period(edges, count - 2))
    };
    // Without these a pattern's area shrinks when its side cuts a stripe narrow, see
    // docs/adr/0219-a-stripe-that-the-side-of-a-pattern-cuts-joins-its-chain-at-any-width.md.
    let cut_first =
        |start: usize| start > 0 && period(edges, start + 2) <= period(edges, start + 3);
    let cut_last = |next: usize| next + 1 < count && period(edges, next) <= period(edges, next - 1);
    let (mut start, mut end, mut first_cut) = (0, 0, false);
    while end + 1 < count {
        let next = end + 1;
        let mut restart = None;
        let mut last_cut = false;
        if next - start >= 2 {
            let next_period = period(edges, next);
            if !(SHORTEST_PERIOD_STEPS..=limits.longest).contains(&next_period) {
                restart = Some(next - 1);
            } else if next - start >= 3 && !joins(next) {
                if next - start == 3 && cut_first(start) {
                    first_cut = true;
                } else {
                    last_cut = next - start >= 4 && cut_last(next);
                    restart = Some(next - 2);
                }
            }
        }
        if let Some(restart) = restart {
            let last = if last_cut { next } else { end };
            visit(start, last, [first_cut, last_cut]);
            (start, first_cut) = (restart, false);
        }
        end = next;
    }
    visit(start, end, [first_cut, false]);
}

/// A regular run that fits the spatial band. Its end stripes can be cut by the picture.
struct Chain {
    first: usize,
    last: usize,
    pairs: u8,
    period: u16,
}

fn in_band(
    edges: &[Edge],
    start: usize,
    end: usize,
    cut: [bool; 2],
    limits: ChainLimits,
) -> Option<Chain> {
    let (first, last) = (start + usize::from(cut[0]), end - usize::from(cut[1]));
    let length = last - first + 1;
    let pairs = length / 2;
    if pairs < LEAST_PAIRS {
        return None;
    }
    let span = u64::try_from(edges[last].at - edges[first].at).expect("a line fits in 64 bits");
    let intervals = u64::try_from(length - 1).expect("a line fits in 64 bits");
    let twice_span = 2 * span * limits.step;
    // A stated screen of a micrometre seen from a kilometre makes the coarse limit so long that
    // it times the intervals of a long line passes 64 bits.
    if u128::from(twice_span) > u128::from(limits.coarsest) * u128::from(intervals) {
        return None;
    }
    let period =
        u16::try_from(twice_span / ((PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * intervals))
            .unwrap_or(u16::MAX);
    Some(Chain {
        first,
        last,
        pairs: u8::try_from(pairs).unwrap_or(u8::MAX),
        period,
    })
}

fn write_chains(edges: &[Edge], limits: ChainLimits, out: &mut [ChainSample]) -> u8 {
    write_strided(edges, limits, out, 0, 1)
}

fn write_chains_marking(
    edges: &[Edge],
    limits: ChainLimits,
    out: &mut [ChainSample],
    line_row: usize,
    strong_pairs: u8,
    band_any: &[AtomicBool],
    band_strong: &[AtomicBool],
) -> u8 {
    let mut max_pairs = 0_u8;
    let mut previous_end = 0;
    let mut previous_pairs = 0;
    regular_runs(edges, limits, |start, end, cut| {
        let Some(Chain {
            first,
            last,
            pairs,
            period,
        }) = in_band(edges, start, end, cut, limits)
        else {
            return;
        };
        max_pairs = max_pairs.max(pairs);
        let start = if previous_pairs >= pairs {
            previous_end.max(start)
        } else {
            start
        };
        previous_end = end;
        previous_pairs = pairs;
        let even = (first + 3..=last).all(|index| {
            within(
                self::period(edges, index),
                self::period(edges, index - 1),
                EVEN_TOLERANCE,
            )
        });
        if start < end {
            let r0 = line_row + edges[start].at;
            let r1 = line_row + edges[end].at;
            if r0 < r1 {
                let b0 = r0 / BAND_ROWS;
                let b1 = (r1 - 1) / BAND_ROWS;
                for slot in &band_any[b0..=b1] {
                    if !slot.load(Ordering::Relaxed) {
                        slot.store(true, Ordering::Relaxed);
                    }
                }
                if pairs >= strong_pairs {
                    for slot in &band_strong[b0..=b1] {
                        if !slot.load(Ordering::Relaxed) {
                            slot.store(true, Ordering::Relaxed);
                        }
                    }
                }
            }
        }
        for stripe in start..end {
            let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
            let flags = if edges[stripe].rising { LIGHT } else { 0 } | if even { EVEN } else { 0 };
            for offset in 0..to - from {
                out[from + offset] = ChainSample {
                    pairs,
                    flags,
                    to_start: u8::try_from(offset).unwrap_or(OUT_OF_REACH),
                    to_end: u8::try_from(to - 1 - from - offset).unwrap_or(OUT_OF_REACH),
                    period,
                };
            }
        }
    });
    max_pairs
}

fn mark_line_band_diffs(
    a: &[ChainSample],
    b: &[ChainSample],
    max_a: u8,
    max_b: u8,
    line_row: usize,
    height: usize,
    band_differs: &[AtomicBool],
) {
    if max_a == 0 && max_b == 0 {
        return;
    }
    let mark_row = |r: usize| {
        let b0 = r.saturating_sub(1) / BAND_ROWS;
        let b1 = (r + 1).min(height - 1) / BAND_ROWS;
        for slot in &band_differs[b0..=b1] {
            if !slot.load(Ordering::Relaxed) {
                slot.store(true, Ordering::Relaxed);
            }
        }
    };
    if max_a == 0 {
        for (at, sample) in b.iter().enumerate() {
            if sample.pairs != 0 {
                mark_row(line_row + at);
            }
        }
    } else if max_b == 0 {
        for (at, sample) in a.iter().enumerate() {
            if sample.pairs != 0 {
                mark_row(line_row + at);
            }
        }
    } else {
        for (at, (sa, sb)) in a.iter().zip(b).enumerate() {
            if sa != sb {
                mark_row(line_row + at);
            }
        }
    }
}

fn mark_non_row_samples(
    samples: &[ChainSample],
    line_row: usize,
    strong_pairs: u8,
    band_any: &[AtomicBool],
    band_strong: &[AtomicBool],
) {
    for (at, sample) in samples.iter().enumerate() {
        if sample.pairs != 0 {
            let b = (line_row + at) / BAND_ROWS;
            if !band_any[b].load(Ordering::Relaxed) {
                band_any[b].store(true, Ordering::Relaxed);
            }
            if sample.pairs >= strong_pairs && !band_strong[b].load(Ordering::Relaxed) {
                band_strong[b].store(true, Ordering::Relaxed);
            }
        }
    }
}
#[inline(always)]
fn write_strided(
    edges: &[Edge],
    limits: ChainLimits,
    out: &mut [ChainSample],
    base: usize,
    stride: usize,
) -> u8 {
    let mut max_pairs = 0_u8;
    let mut previous_end = 0;
    let mut previous_pairs = 0;
    regular_runs(edges, limits, |start, end, cut| {
        let Some(Chain {
            first,
            last,
            pairs,
            period,
        }) = in_band(edges, start, end, cut, limits)
        else {
            return;
        };
        max_pairs = max_pairs.max(pairs);
        let start = if previous_pairs >= pairs {
            previous_end.max(start)
        } else {
            start
        };
        previous_end = end;
        previous_pairs = pairs;
        let even = (first + 3..=last).all(|index| {
            within(
                self::period(edges, index),
                self::period(edges, index - 1),
                EVEN_TOLERANCE,
            )
        });
        for stripe in start..end {
            let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
            let flags = if edges[stripe].rising { LIGHT } else { 0 } | if even { EVEN } else { 0 };
            for offset in 0..to - from {
                out[base + (from + offset) * stride] = ChainSample {
                    pairs,
                    flags,
                    to_start: u8::try_from(offset).unwrap_or(OUT_OF_REACH),
                    to_end: u8::try_from(to - 1 - from - offset).unwrap_or(OUT_OF_REACH),
                    period,
                };
            }
        }
    });
    max_pairs
}

/// Marks bits `[from..to)` in `bits`.
fn mark_bit_range(bits: &mut [u64], from: usize, to: usize) {
    if from >= to {
        return;
    }
    let first_word = from / 64;
    let last_word = (to - 1) / 64;
    let first_mask = !0_u64 << (from % 64);
    let last_rem = to % 64;
    let last_mask = if last_rem == 0 {
        !0_u64
    } else {
        (1_u64 << last_rem) - 1
    };
    if first_word == last_word {
        bits[first_word] |= first_mask & last_mask;
    } else {
        bits[first_word] |= first_mask;
        for word in &mut bits[first_word + 1..last_word] {
            *word = !0_u64;
        }
        bits[last_word] |= last_mask;
    }
}

/// The union of the parts of a line covered by chains reaching the selected pair count
/// and coarser than `band_finest`, recording covered row/column indices into `active_rows`
/// and `active_cols`.
#[expect(
    clippy::too_many_arguments,
    reason = "edges, chain limits, least pair count, finest band, direction, line and the two active-index masks"
)]
fn covered_by_chains(
    edges: &[Edge],
    limits: ChainLimits,
    least: u8,
    band_finest: u64,
    dir: Direction,
    line: Line,
    active_rows: &mut [u64],
    active_cols: &mut [u64],
) -> usize {
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let (mut pixels, mut previous_end) = (0, 0);
    regular_runs(edges, limits, |start, end, cut| {
        if in_band(edges, start, end, cut, limits).is_some_and(|chain| {
            chain.pairs >= least && fine_unit * (u64::from(chain.period) + 1) > band_finest
        }) {
            let from = edges[start].at;
            let to = edges[end].at;
            pixels += to.saturating_sub(previous_end.max(from));
            previous_end = previous_end.max(to);
            match dir {
                Direction::Rows => {
                    active_rows[line.row / 64] |= 1_u64 << (line.row % 64);
                    mark_bit_range(active_cols, from, to);
                }
                Direction::Columns => {
                    active_cols[line.column / 64] |= 1_u64 << (line.column % 64);
                    mark_bit_range(active_rows, from, to);
                }
                Direction::DownRight => {
                    mark_bit_range(active_rows, line.row + from, line.row + to);
                    mark_bit_range(active_cols, line.column + from, line.column + to);
                }
                Direction::DownLeft => {
                    mark_bit_range(active_rows, line.row + from, line.row + to);
                    mark_bit_range(active_cols, line.column + 1 - to, line.column + 1 - from);
                }
            }
        }
    });
    pixels
}

/// Exact upper bound on the number of interior edges along a line traversing
/// contiguous blocks `(min_lum, max_lum, pixel_len)`.
fn envelope_edge_ub(
    critical: CriticalDifference,
    mut blocks: impl Iterator<Item = (u32, u32, usize)>,
) -> usize {
    let Some((mut lo, mut hi, len0)) = blocks.next() else {
        return 0;
    };
    let mut edges = if critical.has_possible_edge(lo, hi) {
        len0
    } else {
        0
    };
    for (bmin, bmax, blen) in blocks {
        if critical.has_possible_edge(bmin, bmax) {
            edges += blen;
            lo = bmin;
            hi = bmax;
        } else {
            lo = lo.min(bmin);
            hi = hi.max(bmax);
            if critical.has_possible_edge(lo, hi) {
                edges += 1;
                lo = bmin;
                hi = bmax;
            }
        }
    }
    edges
}

/// Exact upper bound on interior edges for any row in 16-row block-row `by`.
pub(super) fn block_row_edge_ub(
    block_ranges: &[(u32, u32)],
    width: usize,
    block_cols: usize,
    by: usize,
    critical: CriticalDifference,
) -> usize {
    let row = &block_ranges[by * block_cols..(by + 1) * block_cols];
    envelope_edge_ub(
        critical,
        row.iter()
            .enumerate()
            .map(|(bx, &(bmin, bmax))| (bmin, bmax, BAND_ROWS.min(width - bx * BAND_ROWS))),
    )
}

/// Exact upper bound on interior edges for any column in 16-column block-col `bx`.
pub(super) fn block_col_edge_ub(
    block_ranges: &[(u32, u32)],
    height: usize,
    block_cols: usize,
    block_rows: usize,
    bx: usize,
    critical: CriticalDifference,
) -> usize {
    envelope_edge_ub(
        critical,
        (0..block_rows).map(|by| {
            let (bmin, bmax) = block_ranges[by * block_cols + bx];
            (bmin, bmax, BAND_ROWS.min(height - by * BAND_ROWS))
        }),
    )
}

/// One block row that a group of diagonals crosses: the block row, its first and last block
/// column under the group, and the most samples one diagonal of the group has in it.
#[derive(Clone, Copy, Debug)]
struct DiagonalSpan {
    block_row: usize,
    first_block: usize,
    last_block: usize,
    samples: usize,
}

/// The block rows that the diagonals of `group` cross, in order, from the top.
fn diagonal_spans(
    dir: Direction,
    group: &[Line],
    width: usize,
    height: usize,
) -> Vec<DiagonalSpan> {
    let mut min_row = height;
    let mut max_row_end = 0;
    for line in group {
        min_row = min_row.min(line.row);
        max_row_end = max_row_end.max(line.row + line.length);
    }
    if min_row >= max_row_end {
        return Vec::new();
    }
    let by_start = min_row / BAND_ROWS;
    let by_end = max_row_end.div_ceil(BAND_ROWS);
    (by_start..by_end)
        .filter_map(|by| {
            let r_lo = by * BAND_ROWS;
            let r_hi = (r_lo + BAND_ROWS).min(height);
            let mut col_min = width;
            let mut col_max = 0_usize;
            let mut max_blen = 0_usize;
            for line in group {
                let at_lo = r_lo.saturating_sub(line.row);
                let at_hi = r_hi.saturating_sub(line.row).min(line.length);
                if at_lo < at_hi {
                    max_blen = max_blen.max(at_hi - at_lo);
                    let (c0, c1) = match dir {
                        Direction::DownRight => (line.column + at_lo, line.column + at_hi - 1),
                        Direction::DownLeft => (line.column + 1 - at_hi, line.column - at_lo),
                        _ => unreachable!("diagonal direction"),
                    };
                    col_min = col_min.min(c0);
                    col_max = col_max.max(c1);
                }
            }
            (max_blen > 0).then_some(DiagonalSpan {
                block_row: by,
                first_block: col_min / BAND_ROWS,
                last_block: col_max / BAND_ROWS,
                samples: max_blen,
            })
        })
        .collect()
}

/// Exact upper bound on interior edges for any diagonal of a group that crosses `spans`.
fn diag_group_edge_ub(
    spans: &[DiagonalSpan],
    block_ranges: &[(u32, u32)],
    block_cols: usize,
    critical: CriticalDifference,
) -> usize {
    envelope_edge_ub(
        critical,
        spans.iter().map(|span| {
            let row = &block_ranges[span.block_row * block_cols..][..block_cols];
            let (bmin, bmax) = row[span.first_block..=span.last_block]
                .iter()
                .fold((u32::MAX, 0_u32), |(bmin, bmax), &(lo, hi)| {
                    (bmin.min(lo), bmax.max(hi))
                });
            (bmin, bmax, span.samples)
        }),
    )
}

/// Cached per-direction scan lines for [`covered_pixels_bounded`].
#[derive(Debug)]
pub(crate) struct BoundLines {
    width: usize,
    height: usize,
    all: [Vec<Line>; 4],
    /// Per group of [`BAND_ROWS`] lines of each direction, the block rows its diagonals cross;
    /// empty for rows and columns.
    spans: [Vec<Vec<DiagonalSpan>>; 4],
}

impl BoundLines {
    fn new(width: usize, height: usize) -> Self {
        let all: [Vec<Line>; 4] =
            DIRECTIONS.map(|direction| lines(direction, width, height).collect());
        let spans = DIRECTIONS.map(|direction| match direction {
            Direction::Rows | Direction::Columns => Vec::new(),
            Direction::DownRight | Direction::DownLeft => all[direction.index()]
                .chunks(BAND_ROWS)
                .map(|group| diagonal_spans(direction, group, width, height))
                .collect(),
        });
        Self {
            width,
            height,
            all,
            spans,
        }
    }
}

/// Result of [`covered_pixels_bounded`]: covered pixel upper bound, active row/column
/// bitsets, and whether any row of the frame could hold a qualifying plateau run.
#[derive(Debug)]
pub(crate) struct CoveredBounds {
    pub(super) covered: usize,
    pub(super) active_rows: Vec<u64>,
    pub(super) active_cols: Vec<u64>,
    pub(super) any_row_plateau: bool,
}

/// The chains of one line of samples, written to `out`, one entry per sample, and whether the
/// line kept any chain. A line with no kept chain leaves `out` untouched or default and returns
/// `false`.
fn scan_line(
    samples: &[u32],
    critical: CriticalDifference,
    limits: ChainLimits,
    edges: &mut Vec<Edge>,
    out: &mut [ChainSample],
) -> u8 {
    find_edges_with_min(samples, critical, 2 * LEAST_PAIRS, edges);
    if edges.len() < 2 * LEAST_PAIRS {
        return 0;
    }
    out.fill(ChainSample::default());
    write_chains(edges, limits, out)
}

/// Bounds the mapped area by adding the covered lengths in all four scan directions.
/// A pixel at a crossing contributes once per direction, so the sum is an upper bound.
#[expect(
    clippy::too_many_arguments,
    reason = "plane, dimensions, contrast rule, band, block envelopes, cached lines and limit predicate"
)]
#[expect(
    clippy::too_many_lines,
    reason = "gathers the lines of each direction, scans them in parallel batches and folds the batch sums with an early exit; the steps share the band, the cached lines and the stop flag"
)]
pub(super) fn covered_pixels_bounded(
    plane: &[u32],
    width: usize,
    critical: CriticalDifference,
    band: &Band,
    least: u8,
    block_ranges: Option<&[(u32, u32)]>,
    bands: &Bands,
    cache: &mut Option<BoundLines>,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> CoveredBounds {
    let height = plane.len() / width;
    let row_words = height.div_ceil(64);
    let col_words = width.div_ceil(64);
    if least == 0 {
        let mut active_rows = vec![0_u64; row_words];
        let mut active_cols = vec![0_u64; col_words];
        mark_bit_range(&mut active_rows, 0, height);
        mark_bit_range(&mut active_cols, 0, width);
        return CoveredBounds {
            covered: plane.len(),
            active_rows,
            active_cols,
            any_row_plateau: true,
        };
    }
    let cached = match cache {
        Some(existing) if existing.width == width && existing.height == height => existing,
        slot => slot.insert(BoundLines::new(width, height)),
    };
    let min_edges = 2 * usize::from(least);
    let min_interior = min_edges.saturating_sub(2);
    let plateau_min_interior = 2 * LEAST_PAIRS + 1;
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let mut jobs: Vec<(Direction, &[Line], bool)> = Vec::new();
    for (dir_lines, dir) in cached.all.iter().zip(DIRECTIONS) {
        for (group_index, group) in dir_lines.chunks(BAND_ROWS).enumerate() {
            let mut row_plateau_only = false;
            if let Some(ranges) = block_ranges {
                let ub = match dir {
                    Direction::Rows => {
                        block_row_edge_ub(ranges, width, block_cols, group_index, critical)
                    }
                    Direction::Columns => block_col_edge_ub(
                        ranges,
                        height,
                        block_cols,
                        block_rows,
                        group_index,
                        critical,
                    ),
                    Direction::DownRight | Direction::DownLeft => diag_group_edge_ub(
                        &cached.spans[dir.index()][group_index],
                        ranges,
                        block_cols,
                        critical,
                    ),
                };
                if ub < min_interior {
                    if dir == Direction::Rows && ub >= plateau_min_interior {
                        row_plateau_only = true;
                    } else {
                        continue;
                    }
                }
            }
            jobs.push((dir, group, row_plateau_only));
        }
    }
    if jobs.is_empty() {
        return CoveredBounds {
            covered: 0,
            active_rows: vec![0_u64; row_words],
            active_cols: vec![0_u64; col_words],
            any_row_plateau: false,
        };
    }
    let total_covered = AtomicUsize::new(0);
    let exceeded = AtomicBool::new(false);
    let band_finest = band.finest;
    // Batch up to 4 groups (64 lines) per Rayon job to reduce scheduling/epoch contention
    // on high-core-count pools.
    let job_batches: Vec<Vec<(Direction, &[Line], bool)>> = jobs
        .chunks(4)
        .map(<[(Direction, &[Line], bool)]>::to_vec)
        .collect();
    let partials = bands.run_scratch(
        job_batches,
        || (Vec::<Edge>::new(), Vec::<u32>::new()),
        |(edges, gathered), batch| {
            let mut active_rows: Option<Vec<u64>> = None;
            let mut active_cols: Option<Vec<u64>> = None;
            let mut batch_sum = 0_usize;
            let mut batch_row_plateau = false;
            for (dir, group, row_plateau_only) in batch {
                if exceeded.load(Ordering::Relaxed) {
                    batch_row_plateau = true;
                    break;
                }
                if row_plateau_only {
                    if !batch_row_plateau {
                        for &line in group {
                            let input = &plane[line.row * width..(line.row + 1) * width];
                            if super::detector::plateau::has_possible_plateau_run(input, critical) {
                                batch_row_plateau = true;
                                break;
                            }
                        }
                    }
                    continue;
                }
                let limits = ChainLimits::new(dir, band);
                let mut offsets = [0; BAND_ROWS];
                let mut total = 0;
                for (i, line) in group.iter().enumerate() {
                    offsets[i] = total;
                    total += line.length;
                }
                if dir != Direction::Rows {
                    gathered.resize(total, 0);
                    gather_group(dir, plane, width, group, &offsets, gathered);
                }
                let mut previous: Option<(&[u32], usize)> = None;
                let mut sum = 0;
                for (i, &line) in group.iter().enumerate() {
                    let input = if dir == Direction::Rows {
                        &plane[line.row * width..(line.row + 1) * width]
                    } else {
                        &gathered[offsets[i]..offsets[i] + line.length]
                    };
                    let count = if let Some((before, count)) = previous
                        && before == input
                    {
                        if count > 0 {
                            let ar = active_rows.get_or_insert_with(|| vec![0_u64; row_words]);
                            let ac = active_cols.get_or_insert_with(|| vec![0_u64; col_words]);
                            covered_by_chains(edges, limits, least, band_finest, dir, line, ar, ac)
                        } else {
                            0
                        }
                    } else {
                        let (_, has_five) = find_edges_with_min(input, critical, min_edges, edges);
                        if dir == Direction::Rows
                            && has_five
                            && !batch_row_plateau
                            && super::detector::plateau::has_possible_plateau_run(input, critical)
                        {
                            batch_row_plateau = true;
                        }
                        if edges.len() < min_edges {
                            0
                        } else {
                            let ar = active_rows.get_or_insert_with(|| vec![0_u64; row_words]);
                            let ac = active_cols.get_or_insert_with(|| vec![0_u64; col_words]);
                            covered_by_chains(edges, limits, least, band_finest, dir, line, ar, ac)
                        }
                    };
                    sum += count;
                    previous = Some((input, count));
                }
                if sum > 0 {
                    batch_sum += sum;
                    let prev = total_covered.fetch_add(sum, Ordering::Relaxed);
                    if exceeds(prev.saturating_add(sum) as u64) {
                        exceeded.store(true, Ordering::Relaxed);
                    }
                }
            }
            let masks = active_rows.zip(active_cols);
            (batch_sum, masks, batch_row_plateau)
        },
    );
    let mut covered = 0_usize;
    let mut active_rows = vec![0_u64; row_words];
    let mut active_cols = vec![0_u64; col_words];
    let mut any_row_plateau = false;
    for (sum, masks, row_plateau) in partials {
        covered = covered.saturating_add(sum);
        any_row_plateau |= row_plateau;
        if let Some((ar, ac)) = masks {
            for (dst, src) in active_rows.iter_mut().zip(ar) {
                *dst |= src;
            }
            for (dst, src) in active_cols.iter_mut().zip(ac) {
                *dst |= src;
            }
        }
    }
    CoveredBounds {
        covered: covered.min(plane.len()),
        active_rows,
        active_cols,
        any_row_plateau,
    }
}

/// Fused [`covered_pixels_bounded`] for two detectors sharing one luminance plane
/// whose critical differences agree below `cutoff` (e.g. ITU-R BT.1702-3 and NHK/JBA
/// on BT.1886 SDR frames with bright highlights). Gathers non-row directions once and
/// skips the second edge scan on every line whose maximum luminance stays within the
/// agreement range.
#[expect(
    clippy::too_many_arguments,
    reason = "shared plane, two contrast rules, cutoff, band, block envelopes, cached lines and limit"
)]
#[expect(
    clippy::too_many_lines,
    reason = "both rules share one gather and one edge scan per line, which is what the pair variant exists for"
)]
pub(super) fn covered_pixels_bounded_pair(
    plane: &[u32],
    width: usize,
    critical_a: CriticalDifference,
    critical_b: CriticalDifference,
    cutoff: u32,
    band: &Band,
    least: u8,
    block_ranges: Option<&[(u32, u32)]>,
    bands: &Bands,
    cache: &mut Option<BoundLines>,
    exceeds: &(impl Fn(u64) -> bool + Sync),
) -> (CoveredBounds, CoveredBounds) {
    let height = plane.len() / width;
    let row_words = height.div_ceil(64);
    let col_words = width.div_ceil(64);
    if least == 0 {
        let make = || {
            let mut active_rows = vec![0_u64; row_words];
            let mut active_cols = vec![0_u64; col_words];
            mark_bit_range(&mut active_rows, 0, height);
            mark_bit_range(&mut active_cols, 0, width);
            CoveredBounds {
                covered: plane.len(),
                active_rows,
                active_cols,
                any_row_plateau: true,
            }
        };
        return (make(), make());
    }
    let cached = match cache {
        Some(existing) if existing.width == width && existing.height == height => existing,
        slot => slot.insert(BoundLines::new(width, height)),
    };
    let min_edges = 2 * usize::from(least);
    let min_interior = min_edges.saturating_sub(2);
    let plateau_min_interior = 2 * LEAST_PAIRS + 1;
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let mut jobs: Vec<(Direction, &[Line], bool)> = Vec::new();
    for (dir_lines, dir) in cached.all.iter().zip(DIRECTIONS) {
        for (group_index, group) in dir_lines.chunks(BAND_ROWS).enumerate() {
            let mut row_plateau_only = false;
            if let Some(ranges) = block_ranges {
                let ub_a = match dir {
                    Direction::Rows => {
                        block_row_edge_ub(ranges, width, block_cols, group_index, critical_a)
                    }
                    Direction::Columns => block_col_edge_ub(
                        ranges,
                        height,
                        block_cols,
                        block_rows,
                        group_index,
                        critical_a,
                    ),
                    Direction::DownRight | Direction::DownLeft => diag_group_edge_ub(
                        &cached.spans[dir.index()][group_index],
                        ranges,
                        block_cols,
                        critical_a,
                    ),
                };
                let ub_b = match dir {
                    Direction::Rows => {
                        block_row_edge_ub(ranges, width, block_cols, group_index, critical_b)
                    }
                    Direction::Columns => block_col_edge_ub(
                        ranges,
                        height,
                        block_cols,
                        block_rows,
                        group_index,
                        critical_b,
                    ),
                    Direction::DownRight | Direction::DownLeft => diag_group_edge_ub(
                        &cached.spans[dir.index()][group_index],
                        ranges,
                        block_cols,
                        critical_b,
                    ),
                };
                let ub = ub_a.max(ub_b);
                if ub < min_interior {
                    if dir == Direction::Rows && ub >= plateau_min_interior {
                        row_plateau_only = true;
                    } else {
                        continue;
                    }
                }
            }
            jobs.push((dir, group, row_plateau_only));
        }
    }
    if jobs.is_empty() {
        let empty = || CoveredBounds {
            covered: 0,
            active_rows: vec![0_u64; row_words],
            active_cols: vec![0_u64; col_words],
            any_row_plateau: false,
        };
        return (empty(), empty());
    }
    let total_a = AtomicUsize::new(0);
    let total_b = AtomicUsize::new(0);
    let exceeded_a = AtomicBool::new(false);
    let exceeded_b = AtomicBool::new(false);
    let band_finest = band.finest;
    let job_batches: Vec<Vec<(Direction, &[Line], bool)>> = jobs
        .chunks(4)
        .map(<[(Direction, &[Line], bool)]>::to_vec)
        .collect();
    let partials = bands.run_scratch(
        job_batches,
        || (Vec::<Edge>::new(), Vec::<Edge>::new(), Vec::<u32>::new()),
        |(edges_a, edges_b, gathered), batch| {
            let mut rows_a: Option<Vec<u64>> = None;
            let mut cols_a: Option<Vec<u64>> = None;
            let mut rows_b: Option<Vec<u64>> = None;
            let mut cols_b: Option<Vec<u64>> = None;
            let mut batch_sum_a = 0_usize;
            let mut batch_sum_b = 0_usize;
            let mut plateau_a = false;
            let mut plateau_b = false;
            for (dir, group, row_plateau_only) in batch {
                let done_a = exceeded_a.load(Ordering::Relaxed);
                let done_b = exceeded_b.load(Ordering::Relaxed);
                if done_a && done_b {
                    plateau_a = true;
                    plateau_b = true;
                    break;
                }
                if row_plateau_only {
                    for &line in group {
                        if plateau_a && plateau_b {
                            break;
                        }
                        let input = &plane[line.row * width..(line.row + 1) * width];
                        if !plateau_a
                            && super::detector::plateau::has_possible_plateau_run(input, critical_a)
                        {
                            plateau_a = true;
                        }
                        if !plateau_b
                            && super::detector::plateau::has_possible_plateau_run(input, critical_b)
                        {
                            plateau_b = true;
                        }
                    }
                    continue;
                }
                let limits = ChainLimits::new(dir, band);
                let mut offsets = [0; BAND_ROWS];
                let mut total = 0;
                for (i, line) in group.iter().enumerate() {
                    offsets[i] = total;
                    total += line.length;
                }
                if dir != Direction::Rows {
                    gathered.resize(total, 0);
                    gather_group(dir, plane, width, group, &offsets, gathered);
                }
                let mut prev_a: Option<(&[u32], usize, usize, bool)> = None;
                let mut sum_a = 0_usize;
                let mut sum_b = 0_usize;
                for (i, &line) in group.iter().enumerate() {
                    let input = if dir == Direction::Rows {
                        &plane[line.row * width..(line.row + 1) * width]
                    } else {
                        &gathered[offsets[i]..offsets[i] + line.length]
                    };
                    let (ca, cb, agreed) = if let Some((before, ca, cb, agreed)) = prev_a
                        && before == input
                    {
                        let na = if ca > 0 && !done_a {
                            let ar = rows_a.get_or_insert_with(|| vec![0_u64; row_words]);
                            let ac = cols_a.get_or_insert_with(|| vec![0_u64; col_words]);
                            covered_by_chains(
                                edges_a,
                                limits,
                                least,
                                band_finest,
                                dir,
                                line,
                                ar,
                                ac,
                            )
                        } else {
                            0
                        };
                        let nb = if cb > 0 && !done_b {
                            let ar = rows_b.get_or_insert_with(|| vec![0_u64; row_words]);
                            let ac = cols_b.get_or_insert_with(|| vec![0_u64; col_words]);
                            let src_edges = if agreed { &*edges_a } else { &*edges_b };
                            covered_by_chains(
                                src_edges,
                                limits,
                                least,
                                band_finest,
                                dir,
                                line,
                                ar,
                                ac,
                            )
                        } else {
                            0
                        };
                        (na, nb, agreed)
                    } else {
                        let (line_max, has_five_a) =
                            find_edges_with_min(input, critical_a, min_edges, edges_a);
                        let agreed =
                            !critical_a.can_disagree_within(critical_b, Some(cutoff), line_max);
                        if dir == Direction::Rows
                            && has_five_a
                            && !plateau_a
                            && super::detector::plateau::has_possible_plateau_run(input, critical_a)
                        {
                            plateau_a = true;
                        }
                        let na = if edges_a.len() < min_edges || done_a {
                            0
                        } else {
                            let ar = rows_a.get_or_insert_with(|| vec![0_u64; row_words]);
                            let ac = cols_a.get_or_insert_with(|| vec![0_u64; col_words]);
                            covered_by_chains(
                                edges_a,
                                limits,
                                least,
                                band_finest,
                                dir,
                                line,
                                ar,
                                ac,
                            )
                        };
                        let nb = if agreed {
                            if dir == Direction::Rows
                                && has_five_a
                                && !plateau_b
                                && (plateau_a
                                    || super::detector::plateau::has_possible_plateau_run(
                                        input, critical_a,
                                    ))
                            {
                                plateau_b = true;
                            }
                            if edges_a.len() < min_edges || done_b {
                                0
                            } else {
                                let ar = rows_b.get_or_insert_with(|| vec![0_u64; row_words]);
                                let ac = cols_b.get_or_insert_with(|| vec![0_u64; col_words]);
                                covered_by_chains(
                                    edges_a,
                                    limits,
                                    least,
                                    band_finest,
                                    dir,
                                    line,
                                    ar,
                                    ac,
                                )
                            }
                        } else {
                            let (_, has_five_b) =
                                find_edges_with_min(input, critical_b, min_edges, edges_b);
                            if dir == Direction::Rows
                                && has_five_b
                                && !plateau_b
                                && super::detector::plateau::has_possible_plateau_run(
                                    input, critical_b,
                                )
                            {
                                plateau_b = true;
                            }
                            if edges_b.len() < min_edges || done_b {
                                0
                            } else {
                                let ar = rows_b.get_or_insert_with(|| vec![0_u64; row_words]);
                                let ac = cols_b.get_or_insert_with(|| vec![0_u64; col_words]);
                                covered_by_chains(
                                    edges_b,
                                    limits,
                                    least,
                                    band_finest,
                                    dir,
                                    line,
                                    ar,
                                    ac,
                                )
                            }
                        };
                        (na, nb, agreed)
                    };
                    sum_a += ca;
                    sum_b += cb;
                    prev_a = Some((input, ca, cb, agreed));
                }
                if sum_a > 0 {
                    batch_sum_a += sum_a;
                    let prev = total_a.fetch_add(sum_a, Ordering::Relaxed);
                    if exceeds(prev.saturating_add(sum_a) as u64) {
                        exceeded_a.store(true, Ordering::Relaxed);
                    }
                }
                if sum_b > 0 {
                    batch_sum_b += sum_b;
                    let prev = total_b.fetch_add(sum_b, Ordering::Relaxed);
                    if exceeds(prev.saturating_add(sum_b) as u64) {
                        exceeded_b.store(true, Ordering::Relaxed);
                    }
                }
            }
            (
                (batch_sum_a, rows_a.zip(cols_a), plateau_a),
                (batch_sum_b, rows_b.zip(cols_b), plateau_b),
            )
        },
    );
    let mut cov_a = CoveredBounds {
        covered: 0,
        active_rows: vec![0_u64; row_words],
        active_cols: vec![0_u64; col_words],
        any_row_plateau: false,
    };
    let mut cov_b = CoveredBounds {
        covered: 0,
        active_rows: vec![0_u64; row_words],
        active_cols: vec![0_u64; col_words],
        any_row_plateau: false,
    };
    for ((sa, ma, pa), (sb, mb, pb)) in partials {
        cov_a.covered = cov_a.covered.saturating_add(sa);
        cov_a.any_row_plateau |= pa;
        if let Some((ar, ac)) = ma {
            for (dst, src) in cov_a.active_rows.iter_mut().zip(ar) {
                *dst |= src;
            }
            for (dst, src) in cov_a.active_cols.iter_mut().zip(ac) {
                *dst |= src;
            }
        }
        cov_b.covered = cov_b.covered.saturating_add(sb);
        cov_b.any_row_plateau |= pb;
        if let Some((ar, ac)) = mb {
            for (dst, src) in cov_b.active_rows.iter_mut().zip(ar) {
                *dst |= src;
            }
            for (dst, src) in cov_b.active_cols.iter_mut().zip(ac) {
                *dst |= src;
            }
        }
    }
    cov_a.covered = cov_a.covered.min(plane.len());
    cov_b.covered = cov_b.covered.min(plane.len());
    (cov_a, cov_b)
}

/// Marks bits `[from..to)` in `bits` and returns how many were clear before.
fn mark_new_bit_range(bits: &mut [u64], from: usize, to: usize) -> usize {
    if from >= to {
        return 0;
    }
    let first_word = from / 64;
    let last_word = (to - 1) / 64;
    let first_mask = !0_u64 << (from % 64);
    let last_mask = !0_u64 >> (63 - (to - 1) % 64);
    let set = |word: &mut u64, mask: u64| {
        let new = (mask & !*word).count_ones() as usize;
        *word |= mask;
        new
    };
    if first_word == last_word {
        return set(&mut bits[first_word], first_mask & last_mask);
    }
    let mut new = set(&mut bits[first_word], first_mask);
    for word in &mut bits[first_word + 1..last_word] {
        new += set(word, !0_u64);
    }
    new + set(&mut bits[last_word], last_mask)
}

/// Store at most four MiB of edge positions per rule. Incomplete groups fall back to scanning.
#[derive(Debug, Default)]
pub(super) struct EdgeCache {
    positions: Vec<u16>,
    spans: [Vec<Option<(usize, usize, bool)>>; 4],
}
impl EdgeCache {
    fn reset(&mut self, lines: &BoundLines) {
        self.positions.clear();
        for (spans, dir_lines) in self.spans.iter_mut().zip(&lines.all) {
            spans.clear();
            spans.resize(dir_lines.len(), None);
        }
    }
    fn store(&mut self, dir: Direction, line: usize, edges: &[Edge]) {
        let from = self.positions.len();
        let end = from + edges.len();
        if end > 2 * 1024 * 1024
            || edges
                .last()
                .is_some_and(|edge| edge.at > usize::from(u16::MAX))
        {
            return;
        }
        self.positions.extend(
            edges
                .iter()
                .map(|e| u16::try_from(e.at).expect("line fits in u16")),
        );
        self.spans[dir.index()][line] = Some((from, end, edges.first().is_some_and(|e| e.rising)));
    }
}

pub(super) fn short_periods(band: &Band) -> bool {
    band.coarsest_along_a_line / (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) < 1 << 14
}

pub(super) fn compact_planes(
    output: &mut [Vec<u16>; 4],
    width: usize,
    plane: &[u32],
    critical: CriticalDifference,
    band: &Band,
    cache: &EdgeCache,
    lines: &BoundLines,
    least: u8,
    peer: Option<(&EdgeCache, &mut [bool])>,
) {
    let mut updated = Vec::new();
    let (earlier, dirty) = match peer {
        Some((cache, tiles)) => (Some(cache), tiles),
        None => (None, &mut [][..]),
    };
    let side = band.tile as usize;
    let columns = width.div_ceil(side);
    let height = plane.len() / width;
    let fast = absolute_only(critical).filter(|&(change, _)| {
        change <= i32::MAX as u32 && plane.iter().fold(0u32, |mask, &v| mask | v) <= i32::MAX as u32
    });
    let mut lanes = std::array::from_fn::<Lane, BAND_ROWS, _>(|_| Lane::default());
    for (dir, out) in DIRECTIONS.into_iter().zip(output) {
        if earlier.is_none() {
            out.clear();
            out.resize(plane.len(), 0);
        }
        let stride = dir.stride(width);
        let limits = ChainLimits::new(dir, band);
        let mut edges = Vec::new();
        let mut gathered = Vec::new();
        for (group_index, group) in lines.all[dir.index()].chunks(BAND_ROWS).enumerate() {
            let spans = &cache.spans[dir.index()][group_index * BAND_ROWS..][..group.len()];
            let mut offsets = [0; BAND_ROWS];
            let missing = dir != Direction::Rows && spans.iter().any(Option::is_none);
            let vector = missing
                && group.len() == BAND_ROWS
                && fast.is_some_and(|(change, dark)| {
                    lane_group(
                        plane,
                        width,
                        dir,
                        group,
                        change.cast_signed(),
                        dark.min(i32::MAX as u32).cast_signed(),
                        i32::MAX,
                        &mut lanes,
                    )
                });
            if missing && !vector {
                let mut length = 0;
                for (offset, line) in offsets.iter_mut().zip(group) {
                    *offset = length;
                    length += line.length;
                }
                gathered.resize(length, 0);
                gather_group(dir, plane, width, group, &offsets, &mut gathered);
            }
            for (i, &line) in group.iter().enumerate() {
                if let Some(prev) = earlier
                    && let Some((a, b, rise)) = prev.spans[dir.index()][group_index * BAND_ROWS + i]
                    && let Some((c, d, now)) = spans[i]
                    && rise == now
                    && prev.positions[a..b] == cache.positions[c..d]
                {
                    continue;
                }
                let exact =
                    if let Some((from, end, rising)) = spans[i] {
                        edges.clear();
                        edges.extend(cache.positions[from..end].iter().enumerate().map(
                            |(i, &at)| Edge {
                                at: usize::from(at),
                                rising: rising ^ (i % 2 != 0),
                                extreme: 0,
                            },
                        ));
                        &edges
                    } else if vector {
                        &lanes[i].edges
                    } else {
                        let input = if dir == Direction::Rows {
                            &plane[line.row * width..][..width]
                        } else {
                            &gathered[offsets[i]..][..line.length]
                        };
                        find_edges_with_min(input, critical, 2 * LEAST_PAIRS, &mut edges);
                        &edges
                    };
                let first = line.pixel(dir, width, 0);
                let (target, base, step) = if earlier.is_some() {
                    updated.clear();
                    updated.resize(line.length, 0u16);
                    (updated.as_mut_slice(), 0, 1)
                } else {
                    if exact.len() < 2 * LEAST_PAIRS {
                        continue;
                    }
                    (out.as_mut_slice(), first, stride)
                };
                let edges = exact.as_slice();
                let mut previous_end = 0;
                let mut previous_pairs = 0;
                regular_runs(edges, limits, |start, end, cut| {
                    let Some(chain) = in_band(edges, start, end, cut, limits) else {
                        return;
                    };
                    let start = if previous_pairs >= chain.pairs {
                        previous_end.max(start)
                    } else {
                        start
                    };
                    previous_end = end;
                    previous_pairs = chain.pairs;
                    let mut p = base + edges[start].at * step;
                    if chain.pairs < least {
                        for _ in edges[start].at..edges[end].at {
                            target[p] = chain.period;
                            p += step;
                        }
                    } else {
                        for stripe in start..end {
                            let value =
                                chain.period | 32768 | (u16::from(edges[stripe].rising) << 14);
                            for _ in edges[stripe].at..edges[stripe + 1].at {
                                target[p] = value;
                                p += step;
                            }
                        }
                    }
                });
                if earlier.is_some() {
                    let mut p = first;
                    for &value in &updated {
                        if out[p] != value {
                            out[p] = value;
                            // The tile tests inspect at most one pixel beyond each side.
                            let x = p % width;
                            let y = p / width;
                            let a = x.saturating_sub(1) / side;
                            let b = (x + 1).min(width - 1) / side;
                            for r in y.saturating_sub(1) / side..=(y + 1).min(height - 1) / side {
                                dirty[r * columns + a..=r * columns + b].fill(true);
                            }
                        }
                        p += stride;
                    }
                }
            }
        }
    }
}

impl Chains {
    pub(super) fn scan_cached(
        &mut self,
        dir: Direction,
        plane: &[u32],
        critical: CriticalDifference,
        band: &Band,
        cache: &EdgeCache,
        lines: &BoundLines,
    ) {
        self.direction = dir;
        self.empty = true;
        self.samples.fill(ChainSample::default());
        let width = self.width;
        let stride = dir.stride(width);
        let limits = ChainLimits::new(dir, band);
        let mut edges = Vec::new();
        let mut gathered = Vec::new();
        for (group_index, group) in lines.all[dir.index()].chunks(BAND_ROWS).enumerate() {
            let spans = &cache.spans[dir.index()][group_index * BAND_ROWS..][..group.len()];
            let mut offsets = [0; BAND_ROWS];
            if dir != Direction::Rows && spans.iter().any(Option::is_none) {
                let mut length = 0;
                for (offset, line) in offsets.iter_mut().zip(group) {
                    *offset = length;
                    length += line.length;
                }
                gathered.resize(length, 0);
                gather_group(dir, plane, width, group, &offsets, &mut gathered);
            }
            for (i, &line) in group.iter().enumerate() {
                if let Some((from, end, rising)) = spans[i] {
                    if from == end {
                        continue;
                    }
                    edges.clear();
                    edges.extend(
                        cache.positions[from..end]
                            .iter()
                            .enumerate()
                            .map(|(i, &at)| Edge {
                                at: usize::from(at),
                                rising: rising ^ (i % 2 != 0),
                                extreme: 0,
                            }),
                    );
                } else {
                    let input = if dir == Direction::Rows {
                        &plane[line.row * width..][..width]
                    } else {
                        &gathered[offsets[i]..][..line.length]
                    };
                    find_edges_with_min(input, critical, 2 * LEAST_PAIRS, &mut edges);
                    if edges.is_empty() {
                        continue;
                    }
                }
                if write_strided(
                    &edges,
                    limits,
                    &mut self.samples,
                    line.pixel(dir, width, 0),
                    stride,
                ) != 0
                {
                    self.empty = false;
                }
            }
        }
    }
}

#[derive(Default)]
struct Lane {
    edges: Vec<Edge>,
    agrees: bool,
}

impl Lane {
    #[inline]
    fn take(
        &mut self,
        at: usize,
        value: i32,
        lo: &mut i32,
        hi: &mut i32,
        change: i32,
        dark: i32,
        peer: i32,
    ) {
        *lo = (*lo).min(value);
        *hi = (*hi).max(value);
        if (*hi - *lo >= change) & (*lo <= dark) {
            self.agrees &= *lo <= peer;
            let rising = value == *hi;
            if self.edges.len() == 1 || self.edges.last().expect("stripe").rising != rising {
                self.edges.last_mut().expect("stripe").extreme =
                    if rising { *lo } else { *hi }.cast_unsigned();
                self.edges.push(Edge {
                    at,
                    rising,
                    extreme: 0,
                });
            }
            *lo = value;
            *hi = value;
        }
    }
    fn finish(&mut self, plane: &[u32], base: usize, stride: usize, len: usize, lo: i32, hi: i32) {
        let edges = &mut self.edges;
        if edges.len() + 1 < 2 * LEAST_PAIRS {
            edges.clear();
            return;
        }
        edges[0].rising = !edges[1].rising;
        let end = edges.last_mut().expect("stripe");
        let rising = !end.rising;
        end.extreme = if rising { lo } else { hi }.cast_unsigned();
        let mut before = edges[0].extreme;
        for edge in &mut edges[1..] {
            let flip = u32::from(edge.rising).wrapping_sub(1);
            let high = edge.extreme ^ flip;
            let low = before ^ flip;
            let middle = high - ((high - low) / 2);
            let past = |i: usize| (plane[base + i * stride] ^ flip) >= middle;
            let mut at = edge.at;
            if past(at) {
                while past(at - 1) {
                    at -= 1;
                }
            } else {
                while !past(at) {
                    at += 1;
                }
            }
            edge.at = at;
            before = edge.extreme;
        }
        edges.push(Edge {
            at: len,
            rising,
            extreme: 0,
        });
    }
}

// Each partition spans less than the threshold. A partition starts on a new extreme.
// When the direction repeats, the new extreme extends the stripe already in progress.
// Opposite directions are exactly the transitions of the alternating scan.
fn lane_group(
    plane: &[u32],
    width: usize,
    dir: Direction,
    group: &[Line],
    change: i32,
    dark: i32,
    peer: i32,
    lanes: &mut [Lane; BAND_ROWS],
) -> bool {
    let stride = dir.stride(width);
    let row = group.iter().map(|l| l.row).max().unwrap();
    let end = group.iter().map(|l| l.row + l.length).min().unwrap();
    if end < row + 16 {
        return false;
    }
    let base = group
        .iter()
        .map(|&l| l.pixel(dir, width, row - l.row))
        .min()
        .unwrap();
    let mut offsets = [0; BAND_ROWS];
    let mut lookup = [0; BAND_ROWS];
    let mut lo = [0i32; BAND_ROWS];
    let mut hi = lo;
    for (k, &line) in group.iter().enumerate() {
        let col = line.pixel(dir, width, row - line.row) - base;
        if col >= BAND_ROWS {
            return false;
        }
        lookup[k] = col;
        offsets[col] = row - line.row;
        let lane = &mut lanes[col];
        lane.edges.clear();
        lane.agrees = true;
        lane.edges.push(Edge {
            at: 0,
            rising: false,
            extreme: 0,
        });
        let first = line.pixel(dir, width, 0);
        lo[col] = plane[first].cast_signed();
        hi[col] = lo[col];
        for at in 1..offsets[col] {
            lane.take(
                at,
                plane[first + stride * at].cast_signed(),
                &mut lo[col],
                &mut hi[col],
                change,
                dark,
                peer,
            );
        }
    }
    const STEP: usize = 4;
    let common = (end - row) / STEP * STEP;
    for pos in (0..common).step_by(STEP) {
        let block = base + pos * stride;
        let mut lows = lo;
        let mut highs = hi;
        for t in 0..STEP {
            let input: &[u32; BAND_ROWS] =
                plane[block + t * stride..][..BAND_ROWS].try_into().unwrap();
            for k in 0..BAND_ROWS {
                let v = input[k].cast_signed();
                lows[k] = lows[k].min(v);
                highs[k] = highs[k].max(v);
            }
        }
        let mut mask = 0u32;
        for k in 0..BAND_ROWS {
            let crossing = (highs[k] - lows[k] >= change) & (lows[k] <= dark);
            mask |= u32::from(crossing) << k;
        }
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let lane = &mut lanes[k];
            let (mut lower, mut upper) = (lo[k], hi[k]);
            for t in 0..STEP {
                lane.take(
                    offsets[k] + pos + t,
                    plane[block + t * stride + k].cast_signed(),
                    &mut lower,
                    &mut upper,
                    change,
                    dark,
                    peer,
                );
            }
            lows[k] = lower;
            highs[k] = upper;
        }
        lo = lows;
        hi = highs;
    }
    for (k, &line) in group.iter().enumerate() {
        let col = lookup[k];
        let lane = &mut lanes[col];
        let first = line.pixel(dir, width, 0);
        for at in offsets[col] + common..line.length {
            lane.take(
                at,
                plane[first + stride * at].cast_signed(),
                &mut lo[col],
                &mut hi[col],
                change,
                dark,
                peer,
            );
        }
        lane.finish(plane, first, stride, line.length, lo[col], hi[col]);
    }
    // Diagonals that enter from the side run in reverse column order.
    for (k, &col) in lookup.iter().enumerate() {
        if col > k {
            if lookup[col] != k {
                return false;
            }
            lanes.swap(col, k);
        }
    }
    true
}

/// The pixels that some selected chain of [`covered_pixels_bounded`] covers, each counted once
/// however many directions cover it. Every pixel of the frame map lies under a chain of the
/// selected pair count whose period lies in the band, so this bounds the mapped pixels and the
/// pixels the tile tests drop, more tightly than the sum over the directions.
#[expect(
    clippy::too_many_arguments,
    reason = "plane, dimensions, contrast rule, band, block envelopes, cached lines, scratch and limit predicate"
)]
#[expect(
    clippy::too_many_lines,
    reason = "counts the union for both criteria while they share scan lines and edge detection"
)]
pub(super) fn covered_union<const N: usize>(
    plane: &[u32],
    width: usize,
    rules: [CriticalDifference; N],
    cutoff: Option<u32>,
    band: &Band,
    least: u8,
    block_ranges: Option<&[(u32, u32)]>,
    cache: &mut Option<BoundLines>,
    bitmaps: &mut [Vec<u64>; 2],
    edge_cache: &mut [EdgeCache; 2],
    exceeds: &impl Fn(u64) -> bool,
) -> [(CoveredBounds, bool); N] {
    let height = plane.len() / width;

    let mut results: [CoveredBounds; N] = std::array::from_fn(|i| {
        bitmaps[i].clear();
        bitmaps[i].resize(plane.len().div_ceil(64), 0);
        CoveredBounds {
            covered: 0,
            active_rows: vec![0; height.div_ceil(64)],
            active_cols: vec![0; width.div_ceil(64)],
            any_row_plateau: false,
        }
    });
    // A pair that exceeds the bound needs both exact maps. Finish recording the
    // shared edges so the second map only replaces lines that differ.
    let pair =
        N == 2 && least >= 2 && block_ranges.is_some() && band.tile <= 32 && short_periods(band);
    let mut finished = [false; N];
    let mut sum = [0usize; N];
    let mut runs: [Vec<(usize, usize)>; N] = std::array::from_fn(|_| Vec::new());
    let cached = match cache {
        Some(existing) if existing.width == width && existing.height == height => existing,
        slot => slot.insert(BoundLines::new(width, height)),
    };
    for bucket in &mut edge_cache[..N] {
        bucket.reset(cached);
    }
    let min_edges = 2 * usize::from(least);
    let min_interior = min_edges.saturating_sub(2);
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);

    let mut edges = Vec::new();
    let mut gathered = Vec::new();

    let lane_params =
        if block_ranges.is_some_and(|r| r.iter().all(|&(_, max)| max <= i32::MAX as u32)) {
            absolute_only(rules[0])
                .zip(absolute_only(rules[N - 1]))
                .filter(|(a, b)| a.0 == b.0 && a.0 <= i32::MAX as u32)
        } else {
            None
        };
    let mut lanes: [Lane; BAND_ROWS] = std::array::from_fn(|_| Lane::default());
    let mut fallback = Vec::new();
    let mut possible_overlap = [block_ranges.is_none(); N];
    let mut spans: [Vec<(usize, usize)>; N] = std::array::from_fn(|_| Vec::new());
    let mut extent = [(usize::MAX, 0usize); N];
    'scans: for (dir_lines, dir) in cached.all.iter().zip(DIRECTIONS) {
        let limits = ChainLimits::new(dir, band);
        for j in 0..N {
            if !possible_overlap[j] {
                spans[j].clear();
                spans[j].resize(width + height + 4, (usize::MAX, 0));
            }
        }
        let stride = dir.stride(width);
        for (group_index, group) in dir_lines.chunks(BAND_ROWS).enumerate() {
            if let Some(block_ranges) = block_ranges {
                let ub = rules
                    .iter()
                    .map(|&critical| match dir {
                        Direction::Rows => block_row_edge_ub(
                            block_ranges,
                            width,
                            block_cols,
                            group_index,
                            critical,
                        ),
                        Direction::Columns => block_col_edge_ub(
                            block_ranges,
                            height,
                            block_cols,
                            block_rows,
                            group_index,
                            critical,
                        ),
                        Direction::DownRight | Direction::DownLeft => diag_group_edge_ub(
                            &cached.spans[dir.index()][group_index],
                            block_ranges,
                            block_cols,
                            critical,
                        ),
                    })
                    .max()
                    .unwrap();
                if ub < min_interior {
                    if dir == Direction::Rows && ub >= 2 * LEAST_PAIRS + 1 {
                        for j in 0..N {
                            if !results[j].any_row_plateau {
                                results[j].any_row_plateau = group.iter().any(|line| {
                                    super::detector::plateau::has_possible_plateau_run(
                                        &plane[line.row * width..(line.row + 1) * width],
                                        rules[j],
                                    )
                                });
                            }
                        }
                    }
                    continue;
                }
            }
            let mut offsets = [0; BAND_ROWS];
            let mut total = 0;
            for (i, line) in group.iter().enumerate() {
                offsets[i] = total;
                total += line.length;
            }

            let vector = dir != Direction::Rows
                && group.len() == BAND_ROWS
                && lane_params.is_some_and(|(a, b)| {
                    lane_group(
                        plane,
                        width,
                        dir,
                        group,
                        a.0.cast_signed(),
                        a.1.max(b.1).min(i32::MAX as u32).cast_signed(),
                        a.1.min(b.1).min(i32::MAX as u32).cast_signed(),
                        &mut lanes,
                    )
                });
            if dir != Direction::Rows && !vector {
                gathered.resize(total, 0);
                gather_group(dir, plane, width, group, &offsets, &mut gathered);
            }
            let mut previous: Option<&[u32]> = None;
            for (i, &line) in group.iter().enumerate() {
                if vector {
                    let (a, b) = lane_params.unwrap();
                    let wide = usize::from(b.1 > a.1);
                    for j in 0..N {
                        if finished[j] && !pair {
                            continue;
                        }
                        runs[j].clear();
                        extent[j] = (usize::MAX, 0);
                        let exact = if j == wide || lanes[i].agrees {
                            &lanes[i].edges
                        } else {
                            fallback.resize(line.length, 0);
                            let start = line.pixel(dir, width, 0);
                            for (at, v) in fallback.iter_mut().enumerate() {
                                *v = plane[start + at * stride];
                            }
                            find_edges_with_min(&fallback, rules[j], 2 * LEAST_PAIRS, &mut edges);
                            &edges
                        };
                        edge_cache[j].store(dir, group_index * BAND_ROWS + i, exact);
                        if !finished[j] && exact.len() >= min_edges {
                            regular_runs(exact, limits, |start, end, cut| {
                                if let Some(chain) = in_band(exact, start, end, cut, limits)
                                    && chain.pairs >= least
                                {
                                    let range = (exact[start].at, exact[end].at);
                                    extent[j].0 = extent[j].0.min(range.0);
                                    extent[j].1 = extent[j].1.max(range.1);
                                    if fine_unit * (u64::from(chain.period) + 1) > band.finest {
                                        runs[j].push(range);
                                    }
                                }
                            });
                        }
                    }
                } else {
                    let input = if dir == Direction::Rows {
                        &plane[line.row * width..(line.row + 1) * width]
                    } else {
                        &gathered[offsets[i]..offsets[i] + line.length]
                    };
                    if previous != Some(input) {
                        let mut shared = None;
                        for j in 0..N {
                            if finished[j] && !pair {
                                continue;
                            }
                            runs[j].clear();
                            extent[j] = (usize::MAX, 0);
                            let critical = rules[j];
                            let five = if let Some(five) = shared {
                                five
                            } else {
                                let (line_max, five) = find_edges_with_min(
                                    input,
                                    critical,
                                    2 * LEAST_PAIRS,
                                    &mut edges,
                                );
                                if j + 1 < N
                                    && !critical.can_disagree_within(rules[j + 1], cutoff, line_max)
                                {
                                    shared = Some(five);
                                }
                                five
                            };
                            if dir == Direction::Rows && five && !results[j].any_row_plateau {
                                results[j].any_row_plateau =
                                    super::detector::plateau::has_possible_plateau_run(
                                        input, critical,
                                    );
                            }

                            edge_cache[j].store(dir, group_index * BAND_ROWS + i, &edges);
                            if !finished[j] && edges.len() >= min_edges {
                                regular_runs(&edges, limits, |start, end, cut| {
                                    if let Some(chain) = in_band(&edges, start, end, cut, limits)
                                        && chain.pairs >= least
                                    {
                                        let range = (edges[start].at, edges[end].at);
                                        extent[j].0 = extent[j].0.min(range.0);
                                        extent[j].1 = extent[j].1.max(range.1);
                                        if fine_unit * (u64::from(chain.period) + 1) > band.finest {
                                            runs[j].push(range);
                                        }
                                    }
                                });
                            }
                        }
                        previous = Some(input);
                    } else {
                        let line_index = group_index * BAND_ROWS + i;
                        for bucket in &mut edge_cache[..N] {
                            let records = &mut bucket.spans[dir.index()];
                            records[line_index] = records[line_index - 1];
                        }
                    }
                }
                for j in 0..N {
                    if finished[j] {
                        continue;
                    }
                    if !possible_overlap[j] && extent[j].0 < extent[j].1 {
                        let (key, radius, offset) = match dir {
                            Direction::Rows => (line.row + 2, 1, 0),
                            Direction::Columns => (line.column + 2, 1, 0),
                            Direction::DownRight => {
                                (height + 1 + line.column - line.row, 2, line.row)
                            }
                            Direction::DownLeft => (line.row + line.column + 2, 2, line.row),
                        };
                        let start = extent[j].0 + offset;
                        let end = extent[j].1 + offset;
                        possible_overlap[j] = spans[j][key - radius..=key + radius]
                            .iter()
                            .any(|&(a, b)| a <= end && start <= b);
                        spans[j][key] = (start, end);
                    }
                    let marks = &mut bitmaps[j];
                    let CoveredBounds {
                        covered: union,
                        active_rows,
                        active_cols,
                        ..
                    } = &mut results[j];
                    let mut previous_end = 0;
                    for &(from, to) in &runs[j] {
                        sum[j] = sum[j].saturating_add(to.saturating_sub(previous_end.max(from)));
                        previous_end = previous_end.max(to);
                        if from >= to {
                            continue;
                        }
                        let first = line.pixel(dir, width, from);
                        match dir {
                            Direction::Rows => {
                                active_rows[line.row / 64] |= 1_u64 << (line.row % 64);
                                mark_bit_range(active_cols, from, to);
                                *union += mark_new_bit_range(marks, first, first + (to - from));
                            }
                            Direction::Columns => {
                                active_cols[line.column / 64] |= 1_u64 << (line.column % 64);
                                mark_bit_range(active_rows, from, to);
                            }
                            Direction::DownRight => {
                                mark_bit_range(active_rows, line.row + from, line.row + to);
                                mark_bit_range(active_cols, line.column + from, line.column + to);
                            }
                            Direction::DownLeft => {
                                mark_bit_range(active_rows, line.row + from, line.row + to);
                                mark_bit_range(
                                    active_cols,
                                    line.column + 1 - to,
                                    line.column + 1 - from,
                                );
                            }
                        }
                        if dir != Direction::Rows {
                            for pixel in (first..).step_by(stride).take(to - from) {
                                let (word, bit) = (pixel / 64, 1_u64 << (pixel % 64));
                                *union += usize::from(marks[word] & bit == 0);
                                marks[word] |= bit;
                            }
                        }
                    }
                }
            }
            for j in 0..N {
                if !finished[j] && exceeds(results[j].covered as u64) {
                    finished[j] = true;
                    if dir == Direction::Rows {
                        results[j].any_row_plateau = true;
                    }
                }
            }
            if !pair && finished.iter().all(|&v| v) {
                break 'scans;
            }
        }
    }
    // With no overlapping parallel strong lines, no strong pixel has an agreeing
    // neighbour. Every occupied tile fails coherence, and no tile can join an edge.
    // The area cap also bounds every drop tally, so the empty history is exact.
    for j in 0..N {
        if !finished[j] && !possible_overlap[j] {
            results[j].covered = 0;
        }
    }
    let mut sums = sum.into_iter();
    results.map(|bound| (bound, exceeds(sums.next().unwrap() as u64)))
}

/// Adjacent lines in one direction use the same thresholds. Identical luminance samples
/// therefore have identical chains, including their distances to the ends of the stripes.
fn scan_next_line(
    previous: Option<(&[u32], &[ChainSample], u8)>,
    samples: &[u32],
    critical: CriticalDifference,
    limits: ChainLimits,
    edges: &mut Vec<Edge>,
    out: &mut [ChainSample],
) -> u8 {
    if let Some((before, chains, max_pairs)) = previous
        && before == samples
    {
        if max_pairs != 0 {
            out.copy_from_slice(chains);
        }
        return max_pairs;
    }
    scan_line(samples, critical, limits, edges, out)
}

/// The first pixel, the step between pixels and the length of each line of a direction.
fn lines(direction: Direction, width: usize, height: usize) -> impl Iterator<Item = Line> {
    let (count, line): (usize, Box<dyn Fn(usize) -> Line>) = match direction {
        Direction::Rows => (
            height,
            Box::new(move |row| Line {
                column: 0,
                row,
                length: width,
            }),
        ),
        Direction::Columns => (
            width,
            Box::new(move |column| Line {
                column,
                row: 0,
                length: height,
            }),
        ),
        Direction::DownRight => (
            width + height - 1,
            Box::new(move |index| {
                let (column, row) = if index < width {
                    (index, 0)
                } else {
                    (0, index - width + 1)
                };
                Line {
                    column,
                    row,
                    length: (width - column).min(height - row),
                }
            }),
        ),
        Direction::DownLeft => (
            width + height - 1,
            Box::new(move |index| {
                let (column, row) = if index < width {
                    (index, 0)
                } else {
                    (width - 1, index - width + 1)
                };
                Line {
                    column,
                    row,
                    length: (column + 1).min(height - row),
                }
            }),
        ),
    };
    (0..count).map(line)
}

/// One line of a direction: its first pixel and its number of samples.
#[derive(Clone, Copy, Debug)]
struct Line {
    column: usize,
    row: usize,
    length: usize,
}

impl Line {
    /// The index in the frame of the sample `at` steps from the line's first pixel.
    fn pixel(self, direction: Direction, width: usize, at: usize) -> usize {
        self.row * width + self.column + at * direction.stride(width)
    }
}

/// The chain samples of one direction of a frame, in the order of the pixels, and what the frame
/// map keeps of the directions before it. The map is built one direction at a time, so a frame
/// holds the samples of one direction at once, see
/// `docs/adr/0326-the-frame-map-is-built-one-direction-at-a-time.md`.
#[derive(Debug)]
pub(crate) struct Chains {
    width: usize,
    /// The direction whose samples [`Self::samples`] holds.
    direction: Direction,
    /// Whether the most recently scanned direction produced zero chains.
    empty: bool,
    samples: Vec<ChainSample>,
    /// The lines of each direction but rows, whose lines are the rows of the bands.
    lines: [StagedLines; 3],
    extra: [Vec<ChainSample>; 2],
    /// Per pixel, what the frame map keeps between directions.
    pub(super) partial: Vec<super::frame_map::Partial>,
}

/// Scratch planes shared by detectors, which scan one after the other. Planes of its own would
/// cost each detector after the first 19 bytes per pixel, the chains and what each pixel keeps of
/// them, the returned flags and the new tracks, see
/// `docs/adr/0302-a-3840-by-2160-analysis-under-the-pattern-rule-sets-stays-above-1-gb.md`.
#[derive(Debug, Default)]
pub(crate) struct Staging {
    /// The chains of the frame the detector scans last. A scan writes every sample of a
    /// direction and the detector reads them only to build its frame map, before the next
    /// direction or detector scans, so one set of chains serves every detector. `None` until the
    /// first scan.
    pub(super) chains: Option<Chains>,
    /// One direction with its lines end to end, before the scan reads them into its chains.
    pub(super) samples: Vec<ChainSample>,
    /// Whether each pixel of the frame the detector scans last returned to the pattern after a
    /// gap. The detector writes every pixel and reads them in the same scan.
    pub(super) returned: Vec<bool>,
    /// Luminance of joined dot rows, allocated only for a matching lattice.
    pub(super) dot_rows: Vec<u32>,
    /// The plane the motion window of the detector that scans writes its new tracks into.
    pub(super) tracks: super::motion::SpareTracks,
    /// Cached per-direction scan lines for [`covered_pixels_bounded`].
    pub(super) bound_lines: Option<BoundLines>,
}

/// The lines of one direction, in the order of [`lines`], and where each one's samples lie when
/// they lie end to end.
#[derive(Debug)]
struct StagedLines {
    direction: Direction,
    lines: Vec<Line>,
    /// The position of each line's first sample.
    starts: Vec<usize>,
    /// Maximum chain pairs written on each line in the frame scanned last (`0` when no chain).
    /// A line with `0` wrote no samples, so its staged samples may be stale.
    edged: Vec<u8>,
    /// Per group of [`BAND_ROWS`] diagonals, the block rows the group crosses; empty for columns.
    spans: Vec<Vec<DiagonalSpan>>,
}

impl StagedLines {
    fn new(direction: Direction, width: usize, height: usize) -> Self {
        let lines: Vec<Line> = lines(direction, width, height).collect();
        let starts = lines
            .iter()
            .scan(0, |start, line| {
                let this = *start;
                *start += line.length;
                Some(this)
            })
            .collect();
        let spans = match direction {
            Direction::DownRight | Direction::DownLeft => lines
                .chunks(BAND_ROWS)
                .map(|group| diagonal_spans(direction, group, width, height))
                .collect(),
            Direction::Rows | Direction::Columns => Vec::new(),
        };
        Self {
            direction,
            edged: vec![0; lines.len()],
            lines,
            starts,
            spans,
        }
    }

    #[inline]
    fn sample_at(&self, staged: &[ChainSample], width: usize, x: usize, y: usize) -> ChainSample {
        let (index, offset) = match self.direction {
            Direction::Columns => (x, y),
            Direction::DownRight => {
                if x >= y {
                    (x - y, y)
                } else {
                    (width + (y - x) - 1, x)
                }
            }
            Direction::DownLeft => {
                let sum = x + y;
                if sum < width {
                    (sum, y)
                } else {
                    (sum, width - 1 - x)
                }
            }
            Direction::Rows => unreachable!("rows are indexed directly"),
        };
        if self.edged[index] == 0 {
            ChainSample::default()
        } else {
            staged[self.starts[index] + offset]
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "staged line plane, strong line indices, frame width, band bounds, pair cutoff and row-aligned bitmask"
    )]
    fn mark_strong_band(
        &self,
        staged: &[ChainSample],
        strong_lines: &[usize],
        width: usize,
        first_row: usize,
        rows: usize,
        strong_pairs: u8,
        words_per_row: usize,
        mask: &mut [u64],
    ) -> bool {
        if strong_lines.is_empty() {
            return false;
        }
        let end_row = first_row + rows;
        let dcol: isize = match self.direction {
            Direction::Columns => 0,
            Direction::DownRight => 1,
            Direction::DownLeft => -1,
            Direction::Rows => unreachable!("rows are scanned directly"),
        };
        let mut any = false;
        let mut mark_slice = |indices: &[usize]| {
            for &index in indices {
                let line = self.lines[index];
                let from = first_row.saturating_sub(line.row);
                let to = end_row.saturating_sub(line.row).min(line.length);
                if from >= to {
                    continue;
                }
                let start = self.starts[index];
                let mut r_off = line.row + from - first_row;
                let mut col = match self.direction {
                    Direction::Columns => line.column,
                    Direction::DownRight => line.column + from,
                    Direction::DownLeft => line.column - from,
                    Direction::Rows => unreachable!(),
                };
                for &sample in &staged[start + from..start + to] {
                    if sample.pairs >= strong_pairs {
                        mask[r_off * words_per_row + (col >> 6)] |= 1_u64 << (col & 63);
                        any = true;
                    }
                    r_off += 1;
                    col = col.wrapping_add_signed(dcol);
                }
            }
        };
        match self.direction {
            Direction::Columns => mark_slice(strong_lines),
            Direction::DownLeft => {
                let max_index = (width - 1 + end_row).min(self.lines.len());
                let lo = strong_lines.partition_point(|&i| i < first_row);
                let hi = lo + strong_lines[lo..].partition_point(|&i| i < max_index);
                mark_slice(&strong_lines[lo..hi]);
            }
            Direction::DownRight => {
                let top_hi = strong_lines.partition_point(|&i| i < width.saturating_sub(first_row));
                mark_slice(&strong_lines[..top_hi]);
                let left_min = width.max(first_row);
                let left_max = (width - 1 + end_row).min(self.lines.len());
                let lo = top_hi + strong_lines[top_hi..].partition_point(|&i| i < left_min);
                let hi = lo + strong_lines[lo..].partition_point(|&i| i < left_max);
                mark_slice(&strong_lines[lo..hi]);
            }
            Direction::Rows => unreachable!("rows are scanned directly"),
        }
        any
    }

    /// Writes to `of_band`, the pixels of the rows `first_row..` of a frame `width` pixels wide,
    /// the sample each pixel's line wrote in `staged`, or none where the line had no kept chain.
    /// `edged_lines` lists the indices of lines with kept chains.
    fn read_band(
        &self,
        staged: &[ChainSample],
        edged_lines: &[usize],
        width: usize,
        first_row: usize,
        of_band: &mut [ChainSample],
    ) {
        of_band.fill(ChainSample::default());
        let end_row = first_row + of_band.len() / width;
        let stride = self.direction.stride(width);
        let band_base = first_row * width;
        let write_slice = |indices: &[usize], of_band: &mut [ChainSample]| {
            for &index in indices {
                let line = self.lines[index];
                let from = first_row.saturating_sub(line.row);
                let to = end_row.saturating_sub(line.row).min(line.length);
                if from >= to {
                    continue;
                }
                let start = self.starts[index];
                let mut pixel = line.pixel(self.direction, width, from) - band_base;
                for &sample in &staged[start + from..start + to] {
                    of_band[pixel] = sample;
                    pixel += stride;
                }
            }
        };
        match self.direction {
            Direction::Columns => write_slice(edged_lines, of_band),
            Direction::DownLeft => {
                // Top-edge lines (`index < width`) reach `first_row` iff `index >= first_row`;
                // right-edge lines (`index >= width`) reach `[first_row, end_row)` iff
                // `first_row <= index < width - 1 + end_row`.
                let max_index = (width - 1 + end_row).min(self.lines.len());
                let lo = edged_lines.partition_point(|&i| i < first_row);
                let hi = lo + edged_lines[lo..].partition_point(|&i| i < max_index);
                write_slice(&edged_lines[lo..hi], of_band);
            }
            Direction::DownRight => {
                // Top-edge lines (`index < width`) reach `first_row` iff `index < width - first_row`.
                let top_hi = edged_lines.partition_point(|&i| i < width.saturating_sub(first_row));
                write_slice(&edged_lines[..top_hi], of_band);
                // Left-edge lines (`index >= width`) reach `[first_row, end_row)` iff
                // `width.max(first_row) <= index < width - 1 + end_row`.
                let left_min = width.max(first_row);
                let left_max = (width - 1 + end_row).min(self.lines.len());
                let lo = top_hi + edged_lines[top_hi..].partition_point(|&i| i < left_min);
                let hi = lo + edged_lines[lo..].partition_point(|&i| i < left_max);
                write_slice(&edged_lines[lo..hi], of_band);
            }
            Direction::Rows => unreachable!("rows are scanned directly into samples"),
        }
    }

    /// Scans every line into its stretch of `staged`, in groups of [`BAND_ROWS`] lines on the
    /// threads of `bands`, gathering each group in row order to share cache lines.
    ///
    /// When `peer_check` is `Some((peer_critical, cutoff))` (where `peer_critical` differs from
    /// `critical` only for pairs with darker luminance `>= cutoff`), also returns whether any line
    /// produced different [`ChainSample`]s under `peer_critical`.
    #[expect(
        clippy::too_many_arguments,
        reason = "luminance plane, frame max, optional block envelopes, critical rule, optional peer check, limits, bands and output"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "group pruning, 16-lane fast scan with optional per-line peer agreement check, and general fallback"
    )]
    fn scan(
        &mut self,
        luminance: &[u32],
        frame_max: Option<u32>,
        block_ranges: Option<&[(u32, u32)]>,
        width: usize,
        critical: CriticalDifference,
        peer_check: Option<(CriticalDifference, u32)>,
        strong_pairs: u8,
        band_any: &[AtomicBool],
        row_strong: &[AtomicBool],
        limits: ChainLimits,
        bands: &Bands,
        staged: &mut [ChainSample],
    ) -> bool {
        let direction = self.direction;
        let height = luminance.len() / width;
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let min_interior = 2 * LEAST_PAIRS - 2;
        let mut rest = staged;
        let mut jobs = Vec::new();
        let groups = self
            .lines
            .chunks(BAND_ROWS)
            .zip(self.edged.chunks_mut(BAND_ROWS));
        let peer_bright_floor = peer_check.map(|(peer_crit, cutoff)| {
            cutoff.saturating_add(
                peer_crit
                    .least_change_cd_m2
                    .saturating_mul(LUMINANCE_UNITS_PER_CD_M2),
            )
        });
        for (group_idx, (group, edged)) in groups.enumerate() {
            let length = group.iter().map(|line| line.length).sum();
            let (of_group, after) = rest.split_at_mut(length);
            let mut group_can_disagree = peer_check.is_some();
            if let Some(ranges) = block_ranges {
                let ub = match direction {
                    Direction::Columns => block_col_edge_ub(
                        ranges, height, block_cols, block_rows, group_idx, critical,
                    ),
                    Direction::DownRight | Direction::DownLeft => {
                        diag_group_edge_ub(&self.spans[group_idx], ranges, block_cols, critical)
                    }
                    Direction::Rows => usize::MAX,
                };
                if let Some((peer_crit, _)) = peer_check {
                    let group_max = match direction {
                        Direction::Columns => (0..block_rows)
                            .map(|by| ranges[by * block_cols + group_idx].1)
                            .max()
                            .unwrap_or(0),
                        Direction::DownRight | Direction::DownLeft => self.spans[group_idx]
                            .iter()
                            .flat_map(|span| {
                                let row = &ranges[span.block_row * block_cols..][..block_cols];
                                row[span.first_block..=span.last_block]
                                    .iter()
                                    .map(|&(_, hi)| hi)
                            })
                            .max()
                            .unwrap_or(0),
                        Direction::Rows => u32::MAX,
                    };
                    if group_max < peer_bright_floor.unwrap_or(u32::MAX) {
                        group_can_disagree = false;
                    } else if ub < min_interior {
                        let peer_ub = match direction {
                            Direction::Columns => block_col_edge_ub(
                                ranges, height, block_cols, block_rows, group_idx, peer_crit,
                            ),
                            Direction::DownRight | Direction::DownLeft => diag_group_edge_ub(
                                &self.spans[group_idx],
                                ranges,
                                block_cols,
                                peer_crit,
                            ),
                            Direction::Rows => usize::MAX,
                        };
                        if peer_ub < min_interior {
                            group_can_disagree = false;
                        }
                    }
                }
                if ub < min_interior && !group_can_disagree {
                    edged.fill(0);
                    rest = after;
                    continue;
                }
            }
            jobs.push((group, edged, of_group, group_can_disagree));
            rest = after;
        }
        if jobs.is_empty() {
            return false;
        }

        let fits_i32 = frame_max.map_or_else(
            || luminance.iter().fold(0u32, |mask, &sample| mask | sample) <= i32::MAX as u32,
            |hi| hi <= i32::MAX as u32,
        );
        let fast =
            absolute_only(critical).filter(|&(change, _)| change <= i32::MAX as u32 && fits_i32);
        let peer_fast = peer_check.and_then(|(peer_crit, cutoff)| {
            let (change_a, dark_a) = fast?;
            let (change_b, dark_b) = absolute_only(peer_crit)?;
            (change_a == change_b && dark_b >= dark_a && cutoff > 0 && cutoff <= i32::MAX as u32)
                .then_some((
                    change_b,
                    dark_b.min(i32::MAX as u32),
                    (cutoff - 1).cast_signed(),
                ))
        });
        let disagreed = AtomicBool::new(false);
        let disagreed_ref = &disagreed;
        bands.run_scratch(
            jobs,
            || {
                (
                    Vec::<u32>::new(),
                    Vec::<Edge>::new(),
                    std::array::from_fn::<Lane, BAND_ROWS, _>(|_| Lane::default()),
                    Vec::<ChainSample>::new(),
                )
            },
            |(gathered, edges, lanes, peer_line), (group, edged, of_group, group_can_disagree)| {
                if group.len() == BAND_ROWS
                    && let Some((change, dark)) = fast
                {
                    let (lane_dark, lane_peer, checking_peer) =
                        if group_can_disagree && let Some((_, dark_b, peer_limit)) = peer_fast {
                            (dark_b.cast_signed(), peer_limit, true)
                        } else {
                            (dark.min(i32::MAX as u32).cast_signed(), i32::MAX, false)
                        };
                    if lane_group(
                        luminance,
                        width,
                        direction,
                        group,
                        change.cast_signed(),
                        lane_dark,
                        lane_peer,
                        lanes,
                    ) {
                        let stride = direction.stride(width);
                        let mut rest = of_group;
                        for (i, (line, edged)) in group.iter().zip(edged).enumerate() {
                            let (of_line, after) = rest.split_at_mut(line.length);
                            let transitions = &lanes[i].edges;
                            if !checking_peer || lanes[i].agrees {
                                *edged = if transitions.len() < 2 * LEAST_PAIRS {
                                    0
                                } else {
                                    of_line.fill(ChainSample::default());
                                    write_chains_marking(
                                        transitions,
                                        limits,
                                        of_line,
                                        line.row,
                                        strong_pairs,
                                        band_any,
                                        row_strong,
                                    )
                                };
                            } else {
                                // This line had an edge with `lo >= cutoff`; compute exact `critical`
                                // chains for Stage 1 and check whether `peer_crit` chains differ.
                                gathered.clear();
                                let start_px = line.pixel(direction, width, 0);
                                gathered.extend(
                                    (0..line.length).map(|k| luminance[start_px + k * stride]),
                                );
                                find_edges_with_min(gathered, critical, 2 * LEAST_PAIRS, edges);
                                let max_a = if edges.len() < 2 * LEAST_PAIRS {
                                    0
                                } else {
                                    of_line.fill(ChainSample::default());
                                    write_chains_marking(
                                        edges,
                                        limits,
                                        of_line,
                                        line.row,
                                        strong_pairs,
                                        band_any,
                                        row_strong,
                                    )
                                };
                                *edged = max_a;
                                if !disagreed_ref.load(Ordering::Relaxed) {
                                    let max_b = if transitions.len() < 2 * LEAST_PAIRS {
                                        0
                                    } else {
                                        if peer_line.len() < line.length {
                                            peer_line.resize(line.length, ChainSample::default());
                                        }
                                        let pl = &mut peer_line[..line.length];
                                        pl.fill(ChainSample::default());
                                        write_chains(transitions, limits, pl)
                                    };
                                    if max_a != max_b
                                        || (max_a != 0 && of_line != &peer_line[..line.length])
                                    {
                                        disagreed_ref.store(true, Ordering::Relaxed);
                                    }
                                }
                            }
                            rest = after;
                        }
                        return;
                    }
                }
                let mut offsets = [0_usize; BAND_ROWS];
                let mut total_len = 0;
                for (k, line) in group.iter().enumerate() {
                    offsets[k] = total_len;
                    total_len += line.length;
                }
                if gathered.len() < total_len {
                    gathered.resize(total_len, 0);
                }
                let gathered = &mut gathered[..total_len];
                gather_group(direction, luminance, width, group, &offsets, gathered);
                let mut rest = of_group;
                let mut previous = None;
                for (k, (line, edged)) in group.iter().zip(edged).enumerate() {
                    let (of_line, after) = rest.split_at_mut(line.length);
                    let line_samples = &gathered[offsets[k]..offsets[k] + line.length];
                    let max_a =
                        scan_next_line(previous, line_samples, critical, limits, edges, of_line);
                    *edged = max_a;
                    if max_a != 0 {
                        mark_non_row_samples(of_line, line.row, strong_pairs, band_any, row_strong);
                    }
                    if group_can_disagree
                        && !disagreed_ref.load(Ordering::Relaxed)
                        && let Some((peer_crit, _)) = peer_check
                    {
                        if peer_line.len() < line.length {
                            peer_line.resize(line.length, ChainSample::default());
                        }
                        let pl = &mut peer_line[..line.length];
                        let max_b = scan_line(line_samples, peer_crit, limits, edges, pl);
                        if max_a != max_b || (max_a != 0 && of_line != pl) {
                            disagreed_ref.store(true, Ordering::Relaxed);
                        }
                    }
                    previous = Some((line_samples, of_line, max_a));
                    rest = after;
                }
            },
        );
        disagreed.into_inner()
    }

    /// Scans every line into both `staged_a` (under `crit_a`) and `staged_b` (under `crit_b`)
    /// in a single pass over `luminance`, copying agreeing lines from A to B and recording
    /// every band (with 1-row halo) where A and B produced different [`ChainSample`]s.
    #[expect(
        clippy::too_many_arguments,
        reason = "paired line states, luminance plane, frame max, block envelopes, two critical rules, cutoff, strong pairs, band trackers, limits, bands and paired outputs"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "group pruning, single-pass 16-lane scan shared between two critical differences, and general fallback"
    )]
    fn scan_pair(
        &mut self,
        other: &mut Self,
        luminance: &[u32],
        frame_max: Option<u32>,
        block_ranges: Option<&[(u32, u32)]>,
        width: usize,
        crit_a: CriticalDifference,
        crit_b: CriticalDifference,
        cutoff: u32,
        strong_pairs: u8,
        band_any_a: &[AtomicBool],
        band_strong_a: &[AtomicBool],
        band_any_b: &[AtomicBool],
        band_strong_b: &[AtomicBool],
        band_differs: &[AtomicBool],
        limits: ChainLimits,
        bands: &Bands,
        staged_a: &mut [ChainSample],
        staged_b: &mut [ChainSample],
    ) {
        let direction = self.direction;
        let height = luminance.len() / width;
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let min_interior = 2 * LEAST_PAIRS - 2;
        let peer_bright_floor = cutoff.saturating_add(
            crit_b
                .least_change_cd_m2
                .saturating_mul(LUMINANCE_UNITS_PER_CD_M2),
        );
        let mut rest_a = staged_a;
        let mut rest_b = staged_b;
        let mut jobs = Vec::new();
        let groups = self
            .lines
            .chunks(BAND_ROWS)
            .zip(self.edged.chunks_mut(BAND_ROWS))
            .zip(other.edged.chunks_mut(BAND_ROWS));
        for (group_idx, ((group, edged_a), edged_b)) in groups.enumerate() {
            let length = group.iter().map(|line| line.length).sum();
            let (of_group_a, after_a) = rest_a.split_at_mut(length);
            let (of_group_b, after_b) = rest_b.split_at_mut(length);
            let mut group_can_disagree = true;
            if let Some(ranges) = block_ranges {
                let ub_a = match direction {
                    Direction::Columns => {
                        block_col_edge_ub(ranges, height, block_cols, block_rows, group_idx, crit_a)
                    }
                    Direction::DownRight | Direction::DownLeft => {
                        diag_group_edge_ub(&self.spans[group_idx], ranges, block_cols, crit_a)
                    }
                    Direction::Rows => usize::MAX,
                };
                let group_max = match direction {
                    Direction::Columns => (0..block_rows)
                        .map(|by| ranges[by * block_cols + group_idx].1)
                        .max()
                        .unwrap_or(0),
                    Direction::DownRight | Direction::DownLeft => self.spans[group_idx]
                        .iter()
                        .flat_map(|span| {
                            let row = &ranges[span.block_row * block_cols..][..block_cols];
                            row[span.first_block..=span.last_block]
                                .iter()
                                .map(|&(_, hi)| hi)
                        })
                        .max()
                        .unwrap_or(0),
                    Direction::Rows => u32::MAX,
                };
                if group_max < peer_bright_floor {
                    group_can_disagree = false;
                } else if ub_a < min_interior {
                    let ub_b = match direction {
                        Direction::Columns => block_col_edge_ub(
                            ranges, height, block_cols, block_rows, group_idx, crit_b,
                        ),
                        Direction::DownRight | Direction::DownLeft => {
                            diag_group_edge_ub(&self.spans[group_idx], ranges, block_cols, crit_b)
                        }
                        Direction::Rows => usize::MAX,
                    };
                    if ub_b < min_interior {
                        group_can_disagree = false;
                    }
                }
                if ub_a < min_interior && !group_can_disagree {
                    edged_a.fill(0);
                    edged_b.fill(0);
                    rest_a = after_a;
                    rest_b = after_b;
                    continue;
                }
            }
            jobs.push((
                group,
                edged_a,
                edged_b,
                of_group_a,
                of_group_b,
                group_can_disagree,
            ));
            rest_a = after_a;
            rest_b = after_b;
        }
        if jobs.is_empty() {
            return;
        }
        let fits_i32 = frame_max.map_or_else(
            || luminance.iter().fold(0u32, |mask, &sample| mask | sample) <= i32::MAX as u32,
            |hi| hi <= i32::MAX as u32,
        );
        let fast_a =
            absolute_only(crit_a).filter(|&(change, _)| change <= i32::MAX as u32 && fits_i32);
        let pair_fast = fast_a.and_then(|(change_a, dark_a)| {
            let (change_b, dark_b) = absolute_only(crit_b)?;
            (change_a == change_b && dark_b >= dark_a && cutoff > 0 && cutoff <= i32::MAX as u32)
                .then_some((
                    change_b,
                    dark_b.min(i32::MAX as u32),
                    (cutoff - 1).cast_signed(),
                ))
        });
        bands.run_scratch(
            jobs,
            || {
                (
                    Vec::<u32>::new(),
                    Vec::<Edge>::new(),
                    std::array::from_fn::<Lane, BAND_ROWS, _>(|_| Lane::default()),
                )
            },
            |(gathered, edges, lanes),
             (group, edged_a, edged_b, of_group_a, of_group_b, group_can_disagree)| {
                if group.len() == BAND_ROWS
                    && let Some((change, dark_a)) = fast_a
                {
                    let (lane_dark, lane_peer, checking_peer) =
                        if group_can_disagree && let Some((_, dark_b, peer_limit)) = pair_fast {
                            (dark_b.cast_signed(), peer_limit, true)
                        } else if !group_can_disagree {
                            (dark_a.min(i32::MAX as u32).cast_signed(), i32::MAX, false)
                        } else {
                            // General fallback when `crit_b` is not a wider absolute-only rule.
                            (0, 0, false)
                        };
                    if (!group_can_disagree || pair_fast.is_some())
                        && lane_group(
                            luminance,
                            width,
                            direction,
                            group,
                            change.cast_signed(),
                            lane_dark,
                            lane_peer,
                            lanes,
                        )
                    {
                        let stride = direction.stride(width);
                        let mut rest_a = of_group_a;
                        let mut rest_b = of_group_b;
                        for (i, ((line, ea), eb)) in
                            group.iter().zip(edged_a).zip(edged_b).enumerate()
                        {
                            let (of_line_a, after_a) = rest_a.split_at_mut(line.length);
                            let (of_line_b, after_b) = rest_b.split_at_mut(line.length);
                            let transitions = &lanes[i].edges;
                            if !checking_peer || lanes[i].agrees {
                                let m = if transitions.len() < 2 * LEAST_PAIRS {
                                    0
                                } else {
                                    of_line_a.fill(ChainSample::default());
                                    write_chains_marking(
                                        transitions,
                                        limits,
                                        of_line_a,
                                        line.row,
                                        strong_pairs,
                                        band_any_a,
                                        band_strong_a,
                                    )
                                };
                                *ea = m;
                                *eb = m;
                                if m != 0 {
                                    of_line_b.copy_from_slice(of_line_a);
                                    mark_non_row_samples(
                                        of_line_b,
                                        line.row,
                                        strong_pairs,
                                        band_any_b,
                                        band_strong_b,
                                    );
                                }
                            } else {
                                // `lanes[i].edges` already holds the exact edges for `crit_b`.
                                let max_b = if transitions.len() < 2 * LEAST_PAIRS {
                                    0
                                } else {
                                    of_line_b.fill(ChainSample::default());
                                    write_chains_marking(
                                        transitions,
                                        limits,
                                        of_line_b,
                                        line.row,
                                        strong_pairs,
                                        band_any_b,
                                        band_strong_b,
                                    )
                                };
                                *eb = max_b;
                                gathered.clear();
                                let start_px = line.pixel(direction, width, 0);
                                gathered.extend(
                                    (0..line.length).map(|k| luminance[start_px + k * stride]),
                                );
                                find_edges_with_min(gathered, crit_a, 2 * LEAST_PAIRS, edges);
                                let max_a = if edges.len() < 2 * LEAST_PAIRS {
                                    0
                                } else {
                                    of_line_a.fill(ChainSample::default());
                                    write_chains_marking(
                                        edges,
                                        limits,
                                        of_line_a,
                                        line.row,
                                        strong_pairs,
                                        band_any_a,
                                        band_strong_a,
                                    )
                                };
                                *ea = max_a;
                                mark_line_band_diffs(
                                    of_line_a,
                                    of_line_b,
                                    max_a,
                                    max_b,
                                    line.row,
                                    height,
                                    band_differs,
                                );
                            }
                            rest_a = after_a;
                            rest_b = after_b;
                        }
                        return;
                    }
                }
                let mut offsets = [0_usize; BAND_ROWS];
                let mut total_len = 0;
                for (k, line) in group.iter().enumerate() {
                    offsets[k] = total_len;
                    total_len += line.length;
                }
                if gathered.len() < total_len {
                    gathered.resize(total_len, 0);
                }
                let gathered = &mut gathered[..total_len];
                gather_group(direction, luminance, width, group, &offsets, gathered);
                let mut rest_a = of_group_a;
                let mut rest_b = of_group_b;
                let mut prev_a = None;
                for (k, ((line, ea), eb)) in group.iter().zip(edged_a).zip(edged_b).enumerate() {
                    let (of_line_a, after_a) = rest_a.split_at_mut(line.length);
                    let (of_line_b, after_b) = rest_b.split_at_mut(line.length);
                    let line_samples = &gathered[offsets[k]..offsets[k] + line.length];
                    let max_a =
                        scan_next_line(prev_a, line_samples, crit_a, limits, edges, of_line_a);
                    *ea = max_a;
                    if max_a != 0 {
                        mark_non_row_samples(
                            of_line_a,
                            line.row,
                            strong_pairs,
                            band_any_a,
                            band_strong_a,
                        );
                    }
                    if !group_can_disagree {
                        *eb = max_a;
                        if max_a != 0 {
                            of_line_b.copy_from_slice(of_line_a);
                            mark_non_row_samples(
                                of_line_b,
                                line.row,
                                strong_pairs,
                                band_any_b,
                                band_strong_b,
                            );
                        }
                    } else {
                        let max_b = scan_line(line_samples, crit_b, limits, edges, of_line_b);
                        *eb = max_b;
                        if max_b != 0 {
                            mark_non_row_samples(
                                of_line_b,
                                line.row,
                                strong_pairs,
                                band_any_b,
                                band_strong_b,
                            );
                        }
                        mark_line_band_diffs(
                            of_line_a,
                            of_line_b,
                            max_a,
                            max_b,
                            line.row,
                            height,
                            band_differs,
                        );
                    }
                    prev_a = Some((line_samples, of_line_a, max_a));
                    rest_a = after_a;
                    rest_b = after_b;
                }
            },
        );
    }
}

/// Copies adjacent columns into consecutive lines using a 16×16 stack tile
/// transpose to keep both reads and writes cache-friendly.
pub(super) fn gather_columns(frame: &[u32], width: usize, first_column: usize, out: &mut [u32]) {
    let height = frame.len() / width;
    let cols = out.len() / height;
    if cols <= BAND_ROWS {
        let mut tile = [[0_u32; BAND_ROWS]; BAND_ROWS];
        for (block, stripe) in frame.chunks(BAND_ROWS * width).enumerate() {
            let start = block * BAND_ROWS;
            let rows = stripe.len() / width;
            for (r, row) in stripe.chunks_exact(width).enumerate() {
                tile[r][..cols].copy_from_slice(&row[first_column..first_column + cols]);
            }
            for (c, line) in out.chunks_exact_mut(height).enumerate() {
                for (slot, tile_row) in line[start..start + rows].iter_mut().zip(&tile[..rows]) {
                    *slot = tile_row[c];
                }
            }
        }
        return;
    }
    for (block, stripe) in frame.chunks(BAND_ROWS * width).enumerate() {
        let start = block * BAND_ROWS;
        let rows = stripe.len() / width;
        for (column, line) in (first_column..).zip(out.chunks_exact_mut(height)) {
            for (slot, row) in line[start..start + rows]
                .iter_mut()
                .zip(stripe.chunks_exact(width))
            {
                *slot = row[column];
            }
        }
    }
}

/// Gathers `group`'s scan lines from `luminance` into `gathered` in row order so adjacent lines
/// share cache lines.
fn gather_group(
    direction: Direction,
    luminance: &[u32],
    width: usize,
    group: &[Line],
    offsets: &[usize; BAND_ROWS],
    gathered: &mut [u32],
) {
    match direction {
        Direction::Columns => gather_columns(luminance, width, group[0].column, gathered),
        Direction::DownRight | Direction::DownLeft => {
            gather_diagonals(direction, luminance, width, group, offsets, gathered);
        }
        Direction::Rows => gather_lines(
            direction,
            luminance,
            width,
            group,
            offsets,
            0..usize::MAX,
            gathered,
        ),
    }
}

/// Copies the samples of `group`'s lines on the frame rows in `rows`, one line at a time.
fn gather_lines(
    direction: Direction,
    luminance: &[u32],
    width: usize,
    group: &[Line],
    offsets: &[usize; BAND_ROWS],
    rows: Range<usize>,
    gathered: &mut [u32],
) {
    let stride = direction.stride(width);
    for (k, line) in group.iter().enumerate() {
        let (first, end) = if direction == Direction::Rows {
            (0, line.length)
        } else {
            let first = rows.start.saturating_sub(line.row).min(line.length);
            (
                first,
                rows.end.saturating_sub(line.row).clamp(first, line.length),
            )
        };
        let start = line.pixel(direction, width, first);
        let dst = &mut gathered[offsets[k] + first..offsets[k] + end];
        for (at, slot) in dst.iter_mut().enumerate() {
            *slot = luminance[start + at * stride];
        }
    }
}

/// Gathers diagonals through a tile of [`BAND_ROWS`] frame rows when the group's lines are
/// adjacent on every row and all of them cross the tile; the other rows go line by line.
fn gather_diagonals(
    direction: Direction,
    luminance: &[u32],
    width: usize,
    group: &[Line],
    offsets: &[usize; BAND_ROWS],
    gathered: &mut [u32],
) {
    let rightward = direction == Direction::DownRight;
    let key = |line: &Line| {
        if rightward {
            line.column.cast_signed() - line.row.cast_signed()
        } else {
            (line.column + line.row).cast_signed()
        }
    };
    let first = group[0];
    let ascending = group
        .iter()
        .zip(0_isize..)
        .all(|(line, k)| key(line) == key(&first) + k);
    let descending = group
        .iter()
        .zip(0_isize..)
        .all(|(line, k)| key(line) == key(&first) - k);
    let top = group.iter().map(|line| line.row).max().unwrap_or(0);
    let bottom = group
        .iter()
        .map(|line| line.row + line.length)
        .min()
        .unwrap_or(0);
    if group.len() != BAND_ROWS || !(ascending || descending) || bottom < top + BAND_ROWS {
        gather_lines(
            direction,
            luminance,
            width,
            group,
            offsets,
            0..usize::MAX,
            gathered,
        );
        return;
    }
    let tiled_end = top + (bottom - top) / BAND_ROWS * BAND_ROWS;
    gather_lines(
        direction,
        luminance,
        width,
        group,
        offsets,
        0..top,
        gathered,
    );
    gather_lines(
        direction,
        luminance,
        width,
        group,
        offsets,
        tiled_end..usize::MAX,
        gathered,
    );
    let mut tile = [[0_u32; BAND_ROWS]; BAND_ROWS];
    for tile_top in (top..tiled_end).step_by(BAND_ROWS) {
        for (row, tile_row) in (tile_top..).zip(tile.iter_mut()) {
            let steps = row - first.row;
            let column = if rightward {
                first.column + steps
            } else {
                first.column - steps
            };
            let leftmost = if ascending {
                column
            } else {
                column + 1 - BAND_ROWS
            };
            tile_row.copy_from_slice(&luminance[row * width + leftmost..][..BAND_ROWS]);
        }
        for (k, line) in group.iter().enumerate() {
            let lane = if ascending { k } else { BAND_ROWS - 1 - k };
            let dst = &mut gathered[offsets[k] + tile_top - line.row..][..BAND_ROWS];
            for (slot, tile_row) in dst.iter_mut().zip(&tile) {
                *slot = tile_row[lane];
            }
        }
    }
}

impl Chains {
    /// No chains yet on frames of `width` x `height` pixels.
    pub(crate) fn new(width: usize, height: usize) -> Self {
        let [_, columns, down_right, down_left] = DIRECTIONS;
        Self {
            width,
            direction: Direction::Rows,
            empty: false,
            samples: vec![ChainSample::default(); width * height],
            extra: Default::default(),
            lines: [columns, down_right, down_left]
                .map(|direction| StagedLines::new(direction, width, height)),
            partial: vec![super::frame_map::Partial::default(); width * height],
        }
    }

    /// Whether the direction scanned last produced zero chains.
    pub(crate) fn is_empty(&self) -> bool {
        self.empty
    }

    /// Writes the empty direction when a caller needs its zero-pair samples.
    pub(super) fn clear_samples(&mut self) {
        self.samples.fill(ChainSample::default());
    }

    /// The direction of the samples the chains hold.
    pub(crate) fn direction(&self) -> Direction {
        self.direction
    }

    /// The width of the frames.
    pub(crate) fn width(&self) -> usize {
        self.width
    }

    /// The samples of the direction the chains hold, in the order of the pixels.
    pub(crate) fn samples(&self) -> &[ChainSample] {
        &self.samples
    }

    /// The sample at the pixel at `column` and `row` of the direction the chains hold.
    pub(crate) fn at(&self, column: usize, row: usize) -> ChainSample {
        self.samples[row * self.width + column]
    }

    /// Finds the chains of every line of `direction` over the luminance plane `luminance`, in
    /// place of the samples of the direction scanned before.
    pub(crate) fn scan(
        &mut self,
        direction: Direction,
        luminance: &[u32],
        critical: CriticalDifference,
        band: &Band,
        bands: &Bands,
        staged: &mut Vec<ChainSample>,
    ) {
        let width = self.width;
        assert_eq!(bands.width(), width, "bands of this frame");
        self.direction = direction;
        let limits = ChainLimits::new(direction, band);
        let Some(lines) = self
            .lines
            .iter_mut()
            .find(|lines| lines.direction == direction)
        else {
            let wrote = bands.map(&mut self.samples, |first, of_band| {
                let mut edges = Vec::new();
                let mut any = false;
                let luminance = luminance[first..first + of_band.len()].chunks(width);
                let mut previous = None;
                for (row, of_row) in luminance.zip(of_band.chunks_mut(width)) {
                    let max_p = scan_next_line(previous, row, critical, limits, &mut edges, of_row);
                    if max_p == 0 {
                        of_row.fill(ChainSample::default());
                    }
                    any |= max_p != 0;
                    previous = Some((row, of_row, max_p));
                }
                any
            });
            self.empty = !wrote.contains(&true);
            return;
        };
        staged.resize(luminance.len(), ChainSample::default());
        let num_bands = (luminance.len() / width).div_ceil(BAND_ROWS);
        let band_any: Vec<AtomicBool> = (0..num_bands).map(|_| AtomicBool::new(false)).collect();
        let band_strong: Vec<AtomicBool> = (0..num_bands).map(|_| AtomicBool::new(false)).collect();
        lines.scan(
            luminance,
            None,
            None,
            width,
            critical,
            None,
            u8::MAX,
            &band_any,
            &band_strong,
            limits,
            bands,
            staged,
        );
        let (lines, staged) = (&*lines, staged.as_slice());
        let edged_lines: Vec<usize> = lines
            .edged
            .iter()
            .enumerate()
            .filter_map(|(i, &max_p)| (max_p != 0).then_some(i))
            .collect();
        if edged_lines.is_empty() {
            self.empty = true;
            return;
        }
        self.empty = false;
        bands.map(&mut self.samples, |first, of_band| {
            lines.read_band(staged, &edged_lines, width, first / width, of_band);
        });
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "luminance plane, frame max, optional block envelopes, rule, optional peer check, strong pairs, band, threads and staging"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "scans rows and three non-row directions with optional exact peer disagreement tracking"
    )]
    pub(super) fn detailed_with_peer<'a>(
        &'a mut self,
        luminance: &[u32],
        frame_max: Option<u32>,
        block_ranges: Option<&[(u32, u32)]>,
        critical: CriticalDifference,
        peer_check: Option<(CriticalDifference, u32)>,
        strong_pairs: u8,
        band: &Band,
        bands: &Bands,
        staged: &'a mut Vec<ChainSample>,
    ) -> (Detailed<'a>, bool) {
        let width = self.width;
        let height = luminance.len() / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        assert_eq!(bands.width(), width, "bands of this frame");
        self.direction = Direction::Rows;
        let row_limits = ChainLimits::new(Direction::Rows, band);
        let block_cols = width.div_ceil(BAND_ROWS);
        let min_interior = 2 * LEAST_PAIRS - 2;
        let peer_bright_floor = peer_check.map(|(peer_crit, cutoff)| {
            cutoff.saturating_add(
                peer_crit
                    .least_change_cd_m2
                    .saturating_mul(LUMINANCE_UNITS_PER_CD_M2),
            )
        });
        let row_disagreed = AtomicBool::new(false);
        let row_disagreed_ref = &row_disagreed;
        let band_max = bands.map(&mut self.samples, |first, of_band| {
            let by = first / (BAND_ROWS * width);
            let mut band_can_disagree = peer_check.is_some();
            if let Some(ranges) = block_ranges {
                let ub = block_row_edge_ub(ranges, width, block_cols, by, critical);
                if let Some((peer_crit, _)) = peer_check {
                    let row_blocks = &ranges[by * block_cols..(by + 1) * block_cols];
                    let band_hi = row_blocks.iter().map(|&(_, hi)| hi).max().unwrap_or(0);
                    if band_hi < peer_bright_floor.unwrap_or(u32::MAX) {
                        band_can_disagree = false;
                    } else if ub < min_interior
                        && block_row_edge_ub(ranges, width, block_cols, by, peer_crit)
                            < min_interior
                    {
                        band_can_disagree = false;
                    }
                }
                if ub < min_interior && !band_can_disagree {
                    of_band.fill(ChainSample::default());
                    return 0_u8;
                }
            }
            let mut edges = Vec::new();
            let mut peer_row = Vec::new();
            let mut max_band = 0_u8;
            let lum_rows = luminance[first..first + of_band.len()].chunks(width);
            let mut previous = None;
            for (row, of_row) in lum_rows.zip(of_band.chunks_mut(width)) {
                let max_p = scan_next_line(previous, row, critical, row_limits, &mut edges, of_row);
                if max_p == 0 {
                    of_row.fill(ChainSample::default());
                }
                if band_can_disagree
                    && !row_disagreed_ref.load(Ordering::Relaxed)
                    && let Some((peer_crit, _)) = peer_check
                {
                    let row_hi = row.iter().copied().max().unwrap_or(0);
                    if row_hi >= peer_bright_floor.unwrap_or(u32::MAX) {
                        if peer_row.len() != width {
                            peer_row.resize(width, ChainSample::default());
                        }
                        let max_b =
                            scan_line(row, peer_crit, row_limits, &mut edges, &mut peer_row);
                        if max_p != max_b || (max_p != 0 && of_row != peer_row.as_slice()) {
                            row_disagreed_ref.store(true, Ordering::Relaxed);
                        }
                    }
                }
                max_band = max_band.max(max_p);
                previous = Some((row, of_row, max_p));
            }
            max_band
        });
        self.empty = band_max.iter().all(|&m| m == 0);
        let row_band_strong: Vec<bool> = band_max.iter().map(|&m| m >= strong_pairs).collect();
        let dir_band_any_atomics: [Vec<AtomicBool>; 3] =
            std::array::from_fn(|_| (0..num_bands).map(|_| AtomicBool::new(false)).collect());
        let dir_band_strong_atomics: [Vec<AtomicBool>; 3] =
            std::array::from_fn(|_| (0..num_bands).map(|_| AtomicBool::new(false)).collect());
        let [right, left] = &mut self.extra;
        let mut jobs = Vec::new();
        for (((lines, target), band_any), band_strong) in self
            .lines
            .iter_mut()
            .zip([&mut *staged, right, left])
            .zip(dir_band_any_atomics.iter())
            .zip(dir_band_strong_atomics.iter())
        {
            target.resize(luminance.len(), ChainSample::default());
            jobs.push((lines, target, band_any, band_strong));
        }
        let dir_disagreed = bands.run(jobs, |(lines, target, band_any, band_strong)| {
            let limits = ChainLimits::new(lines.direction, band);
            lines.scan(
                luminance,
                frame_max,
                block_ranges,
                width,
                critical,
                peer_check,
                strong_pairs,
                band_any,
                band_strong,
                limits,
                bands,
                target,
            )
        });
        let any_disagreed = row_disagreed.into_inner() || dir_disagreed.into_iter().any(|d| d);
        let dir_band_any: [Vec<bool>; 3] =
            dir_band_any_atomics.map(|v| v.into_iter().map(AtomicBool::into_inner).collect());
        let dir_band_strong: [Vec<bool>; 3] =
            dir_band_strong_atomics.map(|v| v.into_iter().map(AtomicBool::into_inner).collect());
        let band_strong: Vec<bool> = (0..num_bands)
            .map(|b| {
                row_band_strong[b]
                    || dir_band_strong[0][b]
                    || dir_band_strong[1][b]
                    || dir_band_strong[2][b]
            })
            .collect();
        (
            Detailed {
                rows: &self.samples,
                planes: [staged, &self.extra[0], &self.extra[1]],
                lines: &self.lines,
                edged: self.lines.each_ref().map(|lines| {
                    lines
                        .edged
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &m)| (m != 0).then_some(i))
                        .collect()
                }),
                strong_edged: self.lines.each_ref().map(|lines| {
                    lines
                        .edged
                        .iter()
                        .enumerate()
                        .filter_map(|(i, &m)| (m >= strong_pairs).then_some(i))
                        .collect()
                }),
                band_strong,
                row_band_strong,
                dir_band_strong,
                dir_band_any,
                rows_empty: self.empty,
            },
            any_disagreed,
        )
    }

    /// Scans `luminance` once for two same-photometry, same-band detectors whose
    /// critical differences agree below `cutoff`, populating both [`Chains`] and
    /// returning `(detailed_a, detailed_b, band_differs)` where `band_differs[b]`
    /// is true whenever any line crossing band `b` (or its 1-row halo) differed.
    #[expect(
        clippy::too_many_arguments,
        reason = "two chains buffers, luminance plane, hints, two critical rules, cutoff, strong pairs, band, threads and two staging buffers"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "fused row scan plus paired 3-direction scan returning both Detailed views and per-band diff mask"
    )]
    pub(super) fn detailed_pair<'a>(
        first: &'a mut Self,
        second: &'a mut Self,
        luminance: &[u32],
        frame_max: Option<u32>,
        block_ranges: Option<&[(u32, u32)]>,
        crit_a: CriticalDifference,
        crit_b: CriticalDifference,
        cutoff: u32,
        strong_pairs: u8,
        band: &Band,
        bands: &Bands,
        staged_a: &'a mut Vec<ChainSample>,
        staged_b: &'a mut Vec<ChainSample>,
    ) -> (Detailed<'a>, Detailed<'a>, Vec<bool>) {
        let width = first.width;
        let height = luminance.len() / width;
        let num_bands = height.div_ceil(BAND_ROWS);
        assert_eq!(bands.width(), width, "bands of this frame");
        assert_eq!(second.width, width, "paired chains have identical width");
        first.direction = Direction::Rows;
        second.direction = Direction::Rows;
        let row_limits = ChainLimits::new(Direction::Rows, band);
        let block_cols = width.div_ceil(BAND_ROWS);
        let min_interior = 2 * LEAST_PAIRS - 2;
        let peer_bright_floor = cutoff.saturating_add(
            crit_b
                .least_change_cd_m2
                .saturating_mul(LUMINANCE_UNITS_PER_CD_M2),
        );
        let band_differs_atomics: Vec<AtomicBool> =
            (0..num_bands).map(|_| AtomicBool::new(false)).collect();
        let band_differs_ref = &band_differs_atomics;
        let row_jobs: Vec<_> = bands
            .of_mut(&mut first.samples)
            .zip(bands.of_mut(&mut second.samples))
            .enumerate()
            .collect();
        let band_max_pair = bands.run(row_jobs, |(by, (of_band_a, of_band_b))| {
            let first_px = by * BAND_ROWS * width;
            let mut band_can_disagree = true;
            if let Some(ranges) = block_ranges {
                let ub_a = block_row_edge_ub(ranges, width, block_cols, by, crit_a);
                let row_blocks = &ranges[by * block_cols..(by + 1) * block_cols];
                let band_hi = row_blocks.iter().map(|&(_, hi)| hi).max().unwrap_or(0);
                if band_hi < peer_bright_floor {
                    band_can_disagree = false;
                } else if ub_a < min_interior
                    && block_row_edge_ub(ranges, width, block_cols, by, crit_b) < min_interior
                {
                    band_can_disagree = false;
                }
                if ub_a < min_interior && !band_can_disagree {
                    of_band_a.fill(ChainSample::default());
                    of_band_b.fill(ChainSample::default());
                    return (0_u8, 0_u8);
                }
            }
            let mut edges = Vec::new();
            let mut max_a_band = 0_u8;
            let mut max_b_band = 0_u8;
            let mut any_row_diff = false;
            let lum_rows = luminance[first_px..first_px + of_band_a.len()].chunks(width);
            let mut prev_a = None;
            for (row, (of_row_a, of_row_b)) in
                lum_rows.zip(of_band_a.chunks_mut(width).zip(of_band_b.chunks_mut(width)))
            {
                let max_a = scan_next_line(prev_a, row, crit_a, row_limits, &mut edges, of_row_a);
                if max_a == 0 {
                    of_row_a.fill(ChainSample::default());
                }
                max_a_band = max_a_band.max(max_a);
                let max_b = if band_can_disagree && row.iter().any(|&v| v >= peer_bright_floor) {
                    let mb = scan_line(row, crit_b, row_limits, &mut edges, of_row_b);
                    if mb == 0 {
                        of_row_b.fill(ChainSample::default());
                    }
                    if max_a != mb || (max_a != 0 && of_row_a != of_row_b) {
                        any_row_diff = true;
                    }
                    mb
                } else {
                    if max_a == 0 {
                        of_row_b.fill(ChainSample::default());
                    } else {
                        of_row_b.copy_from_slice(of_row_a);
                    }
                    max_a
                };
                max_b_band = max_b_band.max(max_b);
                prev_a = Some((row, of_row_a, max_a));
            }
            if any_row_diff {
                let b0 = by.saturating_sub(1);
                let b1 = (by + 1).min(num_bands - 1);
                for slot in &band_differs_ref[b0..=b1] {
                    slot.store(true, Ordering::Relaxed);
                }
            }
            (max_a_band, max_b_band)
        });
        first.empty = band_max_pair.iter().all(|&(ma, _)| ma == 0);
        second.empty = band_max_pair.iter().all(|&(_, mb)| mb == 0);
        let row_band_strong_a: Vec<bool> = band_max_pair
            .iter()
            .map(|&(ma, _)| ma >= strong_pairs)
            .collect();
        let row_band_strong_b: Vec<bool> = band_max_pair
            .iter()
            .map(|&(_, mb)| mb >= strong_pairs)
            .collect();
        let dir_band_any_a_atomics: [Vec<AtomicBool>; 3] =
            std::array::from_fn(|_| (0..num_bands).map(|_| AtomicBool::new(false)).collect());
        let dir_band_strong_a_atomics: [Vec<AtomicBool>; 3] =
            std::array::from_fn(|_| (0..num_bands).map(|_| AtomicBool::new(false)).collect());
        let dir_band_any_b_atomics: [Vec<AtomicBool>; 3] =
            std::array::from_fn(|_| (0..num_bands).map(|_| AtomicBool::new(false)).collect());
        let dir_band_strong_b_atomics: [Vec<AtomicBool>; 3] =
            std::array::from_fn(|_| (0..num_bands).map(|_| AtomicBool::new(false)).collect());
        let [right_a, left_a] = &mut first.extra;
        let [right_b, left_b] = &mut second.extra;
        let mut jobs = Vec::new();
        for (((((lines_a, lines_b), (target_a, target_b)), (ba_a, bs_a)), (ba_b, bs_b)), _) in first
            .lines
            .iter_mut()
            .zip(second.lines.iter_mut())
            .zip([&mut *staged_a, right_a, left_a].into_iter().zip([
                &mut *staged_b,
                right_b,
                left_b,
            ]))
            .zip(
                dir_band_any_a_atomics
                    .iter()
                    .zip(dir_band_strong_a_atomics.iter()),
            )
            .zip(
                dir_band_any_b_atomics
                    .iter()
                    .zip(dir_band_strong_b_atomics.iter()),
            )
            .zip(0..3)
        {
            target_a.resize(luminance.len(), ChainSample::default());
            target_b.resize(luminance.len(), ChainSample::default());
            jobs.push((lines_a, lines_b, target_a, target_b, ba_a, bs_a, ba_b, bs_b));
        }
        bands.run(
            jobs,
            |(lines_a, lines_b, target_a, target_b, ba_a, bs_a, ba_b, bs_b)| {
                let limits = ChainLimits::new(lines_a.direction, band);
                lines_a.scan_pair(
                    lines_b,
                    luminance,
                    frame_max,
                    block_ranges,
                    width,
                    crit_a,
                    crit_b,
                    cutoff,
                    strong_pairs,
                    ba_a,
                    bs_a,
                    ba_b,
                    bs_b,
                    band_differs_ref,
                    limits,
                    bands,
                    target_a,
                    target_b,
                );
            },
        );
        let dir_band_any_a: [Vec<bool>; 3] =
            dir_band_any_a_atomics.map(|v| v.into_iter().map(AtomicBool::into_inner).collect());
        let dir_band_strong_a: [Vec<bool>; 3] =
            dir_band_strong_a_atomics.map(|v| v.into_iter().map(AtomicBool::into_inner).collect());
        let dir_band_any_b: [Vec<bool>; 3] =
            dir_band_any_b_atomics.map(|v| v.into_iter().map(AtomicBool::into_inner).collect());
        let dir_band_strong_b: [Vec<bool>; 3] =
            dir_band_strong_b_atomics.map(|v| v.into_iter().map(AtomicBool::into_inner).collect());
        let band_strong_a: Vec<bool> = (0..num_bands)
            .map(|b| {
                row_band_strong_a[b]
                    || dir_band_strong_a[0][b]
                    || dir_band_strong_a[1][b]
                    || dir_band_strong_a[2][b]
            })
            .collect();
        let band_strong_b: Vec<bool> = (0..num_bands)
            .map(|b| {
                row_band_strong_b[b]
                    || dir_band_strong_b[0][b]
                    || dir_band_strong_b[1][b]
                    || dir_band_strong_b[2][b]
            })
            .collect();
        let band_differs: Vec<bool> = band_differs_atomics
            .into_iter()
            .map(AtomicBool::into_inner)
            .collect();
        let detailed_a = Detailed {
            rows: &first.samples,
            planes: [staged_a, &first.extra[0], &first.extra[1]],
            lines: &first.lines,
            edged: first.lines.each_ref().map(|lines| {
                lines
                    .edged
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &m)| (m != 0).then_some(i))
                    .collect()
            }),
            strong_edged: first.lines.each_ref().map(|lines| {
                lines
                    .edged
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &m)| (m >= strong_pairs).then_some(i))
                    .collect()
            }),
            band_strong: band_strong_a,
            row_band_strong: row_band_strong_a,
            dir_band_strong: dir_band_strong_a,
            dir_band_any: dir_band_any_a,
            rows_empty: first.empty,
        };
        let detailed_b = Detailed {
            rows: &second.samples,
            planes: [staged_b, &second.extra[0], &second.extra[1]],
            lines: &second.lines,
            edged: second.lines.each_ref().map(|lines| {
                lines
                    .edged
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &m)| (m != 0).then_some(i))
                    .collect()
            }),
            strong_edged: second.lines.each_ref().map(|lines| {
                lines
                    .edged
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &m)| (m >= strong_pairs).then_some(i))
                    .collect()
            }),
            band_strong: band_strong_b,
            row_band_strong: row_band_strong_b,
            dir_band_strong: dir_band_strong_b,
            dir_band_any: dir_band_any_b,
            rows_empty: second.empty,
        };
        (detailed_a, detailed_b, band_differs)
    }

    /// Holds `samples` as the samples of `direction`, on frames as wide as these chains.
    #[cfg(test)]
    pub(crate) fn hold(&mut self, direction: Direction, samples: &[ChainSample]) {
        self.empty = false;
        self.direction = direction;
        self.samples.copy_from_slice(samples);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{
        BAND_ROWS, ChainLimits, ChainSample, DIRECTIONS, Direction, EVEN, Edge, Line, StagedLines,
        absolute_only, find_edges, find_edges_absolute, find_edges_general, gather_group, lines,
        scan_line, within,
    };
    use crate::bands::Bands;
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    use crate::rule_set::CriticalDifference;

    /// The critical difference of ITU-R, Ofcom and ISO on SDR content.
    pub(crate) const CRITICAL: CriticalDifference = CriticalDifference {
        least_change_cd_m2: 20,
        darker_state_below_cd_m2: Some(160),
        bright_state_contrast: None,
    };

    /// The limits of rows at 1920 x 1080: up to 159 steps.
    const ROWS: ChainLimits = ChainLimits {
        step: 256,
        longest: 160,
        coarsest: 40_752,
    };

    fn cd(value: u32) -> u32 {
        value * LUMINANCE_UNITS_PER_CD_M2
    }

    #[test]
    fn the_absolute_edge_finder_matches_the_general_one() {
        let mut state = 0x2545_f491_u32;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state
        };
        let unbounded = CriticalDifference {
            darker_state_below_cd_m2: None,
            ..CRITICAL
        };
        for _ in 0..3_000 {
            let length = (next() % 300) as usize;
            let mut line = Vec::with_capacity(length);
            while line.len() < length {
                let level = cd(next() % 260) + next() % LUMINANCE_UNITS_PER_CD_M2;
                let run = 1 + (next() % 24) as usize;
                let noise = next() % (8 * LUMINANCE_UNITS_PER_CD_M2);
                for _ in 0..run.min(length - line.len()) {
                    line.push(level + next() % (noise + 1));
                }
            }
            for critical in [CRITICAL, unbounded] {
                let (change, max_dark) = absolute_only(critical).expect("absolute only");
                for min_edges in [0, 13] {
                    let (mut fast, mut general) = (Vec::new(), Vec::new());
                    let fast_result =
                        find_edges_absolute(&line, change, max_dark, min_edges, &mut fast);
                    let general_result =
                        find_edges_general(&line, critical, min_edges, &mut general);
                    assert_eq!(fast_result.0, general_result.0);
                    assert_eq!(fast, general);
                }
            }
        }
    }

    #[test]
    fn gathered_groups_hold_the_pixels_of_their_lines() {
        for (width, height) in [(37, 53), (53, 37), (16, 16), (48, 33), (5, 70)] {
            let frame: Vec<u32> = (0..width * height)
                .map(|pixel| u32::try_from(pixel).expect("a test frame index fits in u32") * 7 + 1)
                .collect();
            for direction in DIRECTIONS
                .into_iter()
                .filter(|&direction| direction != Direction::Rows)
            {
                let all: Vec<Line> = lines(direction, width, height).collect();
                for group in all.chunks(BAND_ROWS) {
                    let mut offsets = [0; BAND_ROWS];
                    let mut total = 0;
                    for (offset, line) in offsets.iter_mut().zip(group) {
                        *offset = total;
                        total += line.length;
                    }
                    let mut gathered = vec![0; total];
                    gather_group(direction, &frame, width, group, &offsets, &mut gathered);
                    let expected: Vec<u32> = group
                        .iter()
                        .flat_map(|line| {
                            (0..line.length).map(|at| frame[line.pixel(direction, width, at)])
                        })
                        .collect();
                    assert_eq!(gathered, expected, "{direction:?} at {width} x {height}");
                }
            }
        }
    }

    /// Light stripes of `light` samples on a dark ground of `dark` samples, `stripes` times,
    /// with `margin` dark samples before and after.
    fn stripes(margin: usize, light: usize, dark: usize, stripes: usize) -> Vec<u32> {
        let mut line = vec![0; margin];
        for index in 0..stripes {
            line.extend(std::iter::repeat_n(cd(200), light));
            if index + 1 < stripes {
                line.extend(std::iter::repeat_n(0, dark));
            }
        }
        line.extend(std::iter::repeat_n(0, margin));
        line
    }

    fn chains(samples: &[u32]) -> Vec<ChainSample> {
        let mut edges = Vec::new();
        let mut out = vec![ChainSample::default(); samples.len()];
        scan_line(samples, CRITICAL, ROWS, &mut edges, &mut out);
        out
    }

    #[test]
    fn a_coarse_limit_near_the_largest_number_keeps_a_chain() {
        let limits = ChainLimits {
            step: 256,
            longest: 160,
            // Times the line's 21 intervals this passes 2^64 by 5: a 64-bit product would wrap
            // to 5 and drop the chain.
            coarsest: u64::MAX / 21 + 1,
        };
        let samples = stripes(2, 2, 2, 10);
        let mut edges = Vec::new();
        let mut out = vec![ChainSample::default(); samples.len()];
        scan_line(&samples, CRITICAL, limits, &mut edges, &mut out);
        // The 11 pairs of the chain at its first sample, and the same chain, sample by sample, as
        // under the limits of rows at 1920 x 1080.
        assert_eq!(out[2].pairs, 11);
        assert_eq!(out, chains(&samples));
    }

    #[test]
    fn a_step_along_a_line_is_the_step_from_one_sample_to_the_next() {
        let width = 10;
        for direction in DIRECTIONS {
            let line = lines(direction, width, 10)
                .find(|line| line.length > 1)
                .expect("a line of two samples or more");
            let (first, second) = (
                line.pixel(direction, width, 0),
                line.pixel(direction, width, 1),
            );
            let to = |pixel: usize| (pixel % width, pixel / width);
            let ((x0, y0), (x1, y1)) = (to(first), to(second));
            let step = (
                x1.cast_signed() - x0.cast_signed(),
                y1.cast_signed() - y0.cast_signed(),
            );
            assert_eq!(step, direction.along(), "{direction:?}");
        }
    }

    #[test]
    fn an_edge_needs_the_critical_difference_from_the_stripes_extreme() {
        let mut edges = Vec::new();
        // 19.99 cd/m2 apart: no edge.
        find_edges(&[cd(30), cd(50) - 1, cd(30)], CRITICAL, &mut edges);
        assert_eq!(edges, [] as [Edge; 0]);
        // 20 cd/m2 apart: an edge at each change, and the frame's edge at both ends.
        find_edges(&[cd(30), cd(50), cd(30)], CRITICAL, &mut edges);
        let senses: Vec<(usize, bool)> = edges.iter().map(|edge| (edge.at, edge.rising)).collect();
        assert_eq!(senses, [(0, false), (1, true), (2, false), (3, true)]);
        // A soft rise from 5 to 30 cd/m2 has an edge, at 19 cd/m2, the first sample past the
        // middle.
        find_edges(
            &[cd(5), cd(10), cd(19), cd(30), cd(30)],
            CRITICAL,
            &mut edges,
        );
        assert_eq!((edges[1].at, edges[1].rising), (2, true));
        // A darker stripe at 160 cd/m2 makes no edge on SDR content under ITU-R.
        find_edges(&[cd(160), cd(255), cd(160)], CRITICAL, &mut edges);
        assert_eq!(edges, [] as [Edge; 0]);
    }

    /// Where the edges of `samples` lie and whether each rises, the frame's two included.
    fn edges_of(samples: &[u32]) -> Vec<(usize, bool)> {
        let mut edges = Vec::new();
        find_edges(samples, CRITICAL, &mut edges);
        edges.iter().map(|edge| (edge.at, edge.rising)).collect()
    }

    #[test]
    fn an_edge_lies_at_the_first_sample_past_the_middle_between_its_stripes() {
        // The rise from 0 to 200 cd/m2 differs critically at 30 cd/m2, and the middle is 100.
        assert_eq!(
            edges_of(&[0, cd(30), cd(60), cd(90), cd(100), cd(200)]),
            [(0, false), (4, true), (6, false)]
        );
        // The rise from 5 to 30 cd/m2 differs critically at 25, which is past the middle of
        // 17.5, and 15 is not, so the edge stays at 25.
        assert_eq!(
            edges_of(&[cd(5), cd(5), cd(15), cd(25), cd(30), cd(30)]),
            [(0, false), (3, true), (6, false)]
        );
        // 17.5 is the middle itself, which belongs to the new stripe.
        let middle = cd(35) / 2;
        assert_eq!(
            edges_of(&[cd(5), cd(5), middle, cd(25), cd(30), cd(30)]),
            [(0, false), (2, true), (6, false)]
        );
        // A sample before the run past the middle that crosses it, at 13 cd/m2 against a middle of
        // 12.5, does not pull the edge back: the edge lies at 25, where the scan found it.
        assert_eq!(
            edges_of(&[0, cd(13), cd(3), cd(25), cd(25)]),
            [(0, false), (3, true), (5, false)]
        );
        // A fall is the mirror of a rise.
        assert_eq!(
            edges_of(&[cd(200), cd(170), cd(140), cd(110), cd(100), 0]),
            [(0, true), (4, false), (6, true)]
        );
        assert_eq!(
            edges_of(&[cd(30), cd(30), middle, cd(10), cd(5), cd(5)]),
            [(0, true), (2, false), (6, true)]
        );
    }

    #[test]
    fn an_edge_that_gets_sharper_keeps_its_place() {
        // The same rise from 0 to 200 cd/m2, soft and sharp. The first sample 20 cd/m2 above
        // the dark stripe is sample 3 of the soft one and sample 2 of the sharp one; the first
        // past the middle of 100 is sample 4 of both.
        let soft = [0, 0, cd(15), cd(60), cd(140), cd(185), cd(200), cd(200)];
        let sharp = [0, 0, cd(25), cd(40), cd(160), cd(175), cd(200), cd(200)];
        assert_eq!(edges_of(&soft), [(0, false), (4, true), (8, false)]);
        assert_eq!(edges_of(&sharp), edges_of(&soft));
    }

    #[test]
    fn the_middle_is_taken_between_the_extremes_of_the_two_stripes() {
        // Light stripes of 100 and 60 cd/m2 on a dark ground of 0: the middles are 50 and 30,
        // so the samples of 40 cd/m2 belong to the second light stripe and not to the first.
        assert_eq!(
            edges_of(&[0, cd(40), cd(100), cd(40), 0, cd(40), cd(60), cd(40), 0]),
            [
                (0, false),
                (2, true),
                (3, false),
                (5, true),
                (8, false),
                (9, true)
            ]
        );
    }

    #[test]
    fn the_area_bound_covers_every_pixel_of_the_selected_chains() {
        let mut samples = stripes(3, 3, 3, 11);
        samples.extend(stripes(2, 4, 5, 13));
        samples.extend(stripes(1, 7, 7, 7));
        let mut edges = Vec::new();
        find_edges(&samples, CRITICAL, &mut edges);
        let mut detailed = vec![ChainSample::default(); samples.len()];
        scan_line(&samples, CRITICAL, ROWS, &mut Vec::new(), &mut detailed);
        for least in [3, 5, 6, 7, 9, 12, 20] {
            let pixels = detailed
                .iter()
                .filter(|sample| sample.pairs >= least)
                .count();
            let mut active_rows = [0_u64; 1];
            let mut active_cols = vec![0_u64; samples.len().div_ceil(64)];
            let line = Line {
                column: 0,
                row: 0,
                length: samples.len(),
            };
            assert_eq!(
                super::covered_by_chains(
                    &edges,
                    ROWS,
                    least,
                    0,
                    Direction::Rows,
                    line,
                    &mut active_rows,
                    &mut active_cols,
                ),
                pixels
            );
        }
    }

    #[test]
    fn six_light_stripes_on_a_dark_ground_are_six_pairs_and_five_are_five() {
        let six = chains(&stripes(40, 10, 10, 6));
        assert_eq!(six[40].pairs, 6);
        assert_eq!(six[40].period, 20 * 16);
        assert!(six[40].light() && six[40].even());
        assert_eq!((six[40].to_start, six[40].to_end), (0, 9));
        // The dark ground after the last stripe is its partner and holds no sample of the
        // chain; the ground before is no stripe.
        assert_eq!(six[39].pairs, 0);
        assert_eq!(six[149].pairs, 6);
        assert_eq!(six[150].pairs, 0);
        let five = chains(&stripes(40, 10, 10, 5));
        assert_eq!(five[40].pairs, 5);
    }

    #[test]
    fn a_strip_of_ground_at_the_frames_edge_counts_only_when_no_wider_than_the_next_stripe() {
        // Ground 10 wide before stripes of 10 and gaps of 10: a stripe of its own.
        let narrow = chains(&stripes(10, 10, 10, 5));
        assert_eq!(narrow[0].pairs, 6, "the strip counts as one more stripe");
        // Ground 11 wide is wider than the next dark stripe, which is 10.
        let wide = chains(&stripes(11, 10, 10, 5));
        assert_eq!(wide[0].pairs, 0);
        assert_eq!(wide[11].pairs, 5);
    }

    #[test]
    fn a_stripe_that_the_side_of_a_pattern_cuts_joins_at_any_width() {
        // A grey surround of 100 at both ends, between a light stripe cut to `first` samples and
        // seven stripes of 60 dark and light, the last light one cut to `last`.
        let line = |first: usize, last: usize| {
            let mut line = vec![cd(100); 100];
            line.extend(std::iter::repeat_n(cd(200), first));
            for index in 0..7 {
                line.extend(std::iter::repeat_n(0, 60));
                let light = if index == 6 { last } else { 60 };
                line.extend(std::iter::repeat_n(cd(200), light));
            }
            line.extend(std::iter::repeat_n(cd(100), 100));
            line
        };
        // 15 samples make periods of 75 and 120, within three eighths, so the stripe counts
        // toward the pairs; 1 sample does not, and the stripe joins without adding to them.
        // Nor does it count toward the period: the chain keeps that of whole stripes.
        let whole = chains(&line(60, 60))[400].period;
        for (first, last, pairs) in [(15, 15, 8), (14, 14, 7), (1, 1, 7), (1, 60, 7), (15, 1, 7)] {
            let chains = chains(&line(first, last));
            let end = 100 + first + 6 * 120 + 60 + last;
            assert_eq!(chains[100].pairs, pairs, "first {first}, last {last}");
            assert_eq!(chains[100].to_start, 0, "first {first}, last {last}");
            assert_eq!(chains[end - 1].pairs, pairs, "first {first}, last {last}");
            assert_eq!(chains[end - 1].to_end, 0, "first {first}, last {last}");
            if first == 1 {
                assert_eq!(chains[100].period, whole, "last {last}");
                assert_ne!(chains[100].flags & EVEN, 0, "last {last}");
            }
            assert_eq!(chains[99].pairs, 0);
            assert_eq!(chains[end].pairs, 0);
        }
        // A stripe wider than the next of its sense is no cut stripe, at either end.
        let wide = chains(&line(160, 60));
        assert_eq!(wide[100].pairs, 0);
        assert_eq!(wide[260].pairs, 7);
        let wide = chains(&line(60, 160));
        let end = 100 + 60 + 6 * 120 + 60;
        assert_eq!(wide[end - 1].pairs, 7);
        assert_eq!(wide[end].pairs, 0);
    }

    #[test]
    fn neighbouring_periods_may_differ_by_three_eighths_of_the_longer() {
        assert!(within(20, 32, (3, 8)));
        assert!(!within(20, 33, (3, 8)));
        assert!(within(2, 3, (3, 8)), "one step is always similar");
        // Bars of 10, 10, 10 and 22 samples give like edges 20 and 32 apart in turn, as the
        // test `regular-20-32` of the pattern set; with 23 in place of 22 they are 20 and 33.
        let alternating = |long: usize| {
            let mut line = Vec::new();
            for _ in 0..6 {
                line.extend(std::iter::repeat_n(cd(200), 10));
                line.extend(std::iter::repeat_n(0, 10));
                line.extend(std::iter::repeat_n(cd(200), 10));
                line.extend(std::iter::repeat_n(0, long - 10));
            }
            line
        };
        assert!(chains(&alternating(32))[60].pairs >= 6);
        assert!(chains(&alternating(33))[60].pairs < 6);
    }

    #[test]
    fn a_period_above_the_coarse_limit_breaks_the_chain() {
        // Periods of 160 steps are above the 159.2 of rows at 1920 x 1080.
        let coarse = chains(&stripes(80, 80, 80, 7));
        assert_eq!(coarse[80].pairs, 0);
        // Periods of 159 steps fit.
        let mut line = vec![0; 80];
        for _ in 0..7 {
            line.extend(std::iter::repeat_n(cd(200), 80));
            line.extend(std::iter::repeat_n(0, 79));
        }
        assert_eq!(chains(&line)[80].pairs, 7);
    }

    #[test]
    fn diagonal_steps_are_the_longer_ones() {
        assert_eq!(Direction::Rows.step(), 256);
        assert_eq!(Direction::DownLeft.step(), 362);
    }

    /// What every pixel of a frame `width` pixels wide reads back from `staged`, band by band as
    /// the scan reads it. A pixel nothing wrote keeps a sample no line writes.
    fn read_back(lines: &StagedLines, staged: &[ChainSample], width: usize) -> Vec<ChainSample> {
        let mut frame = vec![ChainSample::striped(u8::MAX, 1, false); staged.len()];
        let edged_lines: Vec<usize> = lines
            .edged
            .iter()
            .enumerate()
            .filter_map(|(i, &max_p)| (max_p != 0).then_some(i))
            .collect();
        Bands::new(width).map(&mut frame, |first, of_band| {
            lines.read_band(staged, &edged_lines, width, first / width, of_band);
        });
        frame
    }

    #[test]
    fn every_pixel_reads_the_sample_its_line_wrote() {
        // Frames lower than a band, and with a last band of fewer rows.
        for (width, height) in [(5, 3), (3, 5), (4, 4), (1, 3), (3, 1), (3, 40), (5, 35)] {
            for direction in [
                Direction::Columns,
                Direction::DownRight,
                Direction::DownLeft,
            ] {
                let mut lines = StagedLines::new(direction, width, height);
                lines.edged.fill(1);
                // The pixels of each line, walked a step at a time from its first pixel, apart
                // from the code that reads them back.
                let (across, down) = direction.along();
                let pixels_of = |line: Line| {
                    (0..line.length).map(move |at| {
                        let at = isize::try_from(at).expect("a small frame");
                        let column = line.column.checked_add_signed(across * at);
                        let row = line.row.checked_add_signed(down * at);
                        row.zip(column).map(|(row, column)| row * width + column)
                    })
                };
                let mut staged = vec![ChainSample::default(); width * height];
                for (&line, &start) in lines.lines.iter().zip(&lines.starts) {
                    for (at, pixel) in pixels_of(line).enumerate() {
                        let pixel = pixel.expect("the line stays in the frame");
                        let pairs = u8::try_from(pixel).expect("a small frame");
                        staged[start + at] = ChainSample::striped(pairs, 320, true);
                    }
                }
                let written = |pixel: usize| {
                    ChainSample::striped(u8::try_from(pixel).expect("a small frame"), 320, true)
                };
                let expected: Vec<ChainSample> = (0..width * height).map(written).collect();
                assert_eq!(
                    read_back(&lines, &staged, width),
                    expected,
                    "{direction:?} on {width} x {height}"
                );
                for cleared in 0..lines.lines.len() {
                    lines.edged[cleared] = 0;
                    let mut expected = expected.clone();
                    for pixel in pixels_of(lines.lines[cleared]) {
                        expected[pixel.expect("the line stays in the frame")] =
                            ChainSample::default();
                    }
                    assert_eq!(
                        read_back(&lines, &staged, width),
                        expected,
                        "line {cleared} without an edge, {direction:?} on {width} x {height}"
                    );
                    lines.edged[cleared] = 1;
                }
            }
        }
    }
}

pub(super) struct Detailed<'a> {
    rows: &'a [ChainSample],
    planes: [&'a [ChainSample]; 3],
    lines: &'a [StagedLines; 3],
    edged: [Vec<usize>; 3],
    strong_edged: [Vec<usize>; 3],
    band_strong: Vec<bool>,
    row_band_strong: Vec<bool>,
    dir_band_strong: [Vec<bool>; 3],
    dir_band_any: [Vec<bool>; 3],
    rows_empty: bool,
}
impl Detailed<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.rows_empty && self.edged.iter().all(Vec::is_empty)
    }
    pub(super) fn has_any_strong(&self) -> bool {
        self.band_strong.iter().any(|&s| s)
    }
    pub(super) fn band_has_strong(&self, band: usize) -> bool {
        self.band_strong[band]
    }
    #[inline]
    pub(super) fn sample_at(
        &self,
        dir_idx: usize,
        width: usize,
        x: usize,
        y: usize,
    ) -> ChainSample {
        match dir_idx {
            0 => self.rows[y * width + x],
            1 => self.lines[0].sample_at(self.planes[0], width, x, y),
            2 => self.lines[1].sample_at(self.planes[1], width, x, y),
            _ => self.lines[2].sample_at(self.planes[2], width, x, y),
        }
    }
    #[expect(
        clippy::too_many_arguments,
        reason = "band index, row bounds, width, pair cutoff, words per row and row-aligned bitmask"
    )]
    pub(super) fn mark_strong_in_band(
        &self,
        band: usize,
        first_row: usize,
        rows: usize,
        width: usize,
        strong_pairs: u8,
        words_per_row: usize,
        mask: &mut [u64],
    ) -> bool {
        if !self.band_strong[band] {
            return false;
        }
        mask.fill(0);
        let mut any = false;
        if self.row_band_strong[band] {
            for r in 0..rows {
                let row_slice = &self.rows[(first_row + r) * width..(first_row + r + 1) * width];
                let mask_row = &mut mask[r * words_per_row..(r + 1) * words_per_row];
                for (x, sample) in row_slice.iter().enumerate() {
                    if sample.pairs >= strong_pairs {
                        mask_row[x >> 6] |= 1_u64 << (x & 63);
                        any = true;
                    }
                }
            }
        }
        for i in 0..3 {
            if self.dir_band_strong[i][band] {
                any |= self.lines[i].mark_strong_band(
                    self.planes[i],
                    &self.strong_edged[i],
                    width,
                    first_row,
                    rows,
                    strong_pairs,
                    words_per_row,
                    mask,
                );
            }
        }
        any
    }
    fn dir_has_any_in_rows(&self, dir_idx: usize, first: usize, end: usize) -> bool {
        if first >= end {
            return false;
        }
        let b0 = first / BAND_ROWS;
        let b1 = (end - 1) / BAND_ROWS;
        self.dir_band_any[dir_idx][b0..=b1].iter().any(|&a| a)
    }
    pub(super) fn read<'a>(
        &'a self,
        width: usize,
        first: usize,
        end: usize,
        temp: &'a mut [Vec<ChainSample>; 3],
        zeros: &'a mut Vec<ChainSample>,
    ) -> [&'a [ChainSample]; 4] {
        let need = (end - first) * width;
        if zeros.len() < need {
            zeros.resize(need, ChainSample::default());
        }
        let mut active = [false; 3];
        for (i, of_band) in temp.iter_mut().enumerate() {
            if self.dir_has_any_in_rows(i, first, end) {
                active[i] = true;
                of_band.resize(need, ChainSample::default());
                self.lines[i].read_band(self.planes[i], &self.edged[i], width, first, of_band);
            }
        }
        let zero_slice = &zeros[..need];
        [
            &self.rows[first * width..end * width],
            if active[0] {
                &temp[0][..need]
            } else {
                zero_slice
            },
            if active[1] {
                &temp[1][..need]
            } else {
                zero_slice
            },
            if active[2] {
                &temp[2][..need]
            } else {
                zero_slice
            },
        ]
    }
}
