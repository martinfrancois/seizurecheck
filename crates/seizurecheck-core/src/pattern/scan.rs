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
    row_blocks: Option<&[(u32, u32)]>,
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
            if at.is_multiple_of(BAND_ROWS)
                && let Some(blocks) = row_blocks
            {
                let (bmin, bmax) = blocks[at / BAND_ROWS];
                if bmin >= lowest
                    && bmax <= highest
                    && bmax < rise_from_low
                    && bmin >= fall_from_high
                {
                    at += 16;
                    continue;
                }
            }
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
                    if at.is_multiple_of(BAND_ROWS)
                        && let Some(blocks) = row_blocks
                    {
                        let (bmin, bmax) = blocks[at / BAND_ROWS];
                        if bmin >= bound && bmax <= extreme {
                            at += 16;
                            continue;
                        }
                    }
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
                    if at.is_multiple_of(BAND_ROWS)
                        && let Some(blocks) = row_blocks
                    {
                        let (bmin, bmax) = blocks[at / BAND_ROWS];
                        if bmax < bound && bmin >= extreme {
                            line_max = line_max.max(bmax);
                            at += 16;
                            continue;
                        }
                    }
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
    find_edges_with_min_blocks(samples, critical, min_edges, None, edges)
}

fn find_edges_with_min_blocks(
    samples: &[u32],
    critical: CriticalDifference,
    min_edges: usize,
    row_blocks: Option<&[(u32, u32)]>,
    edges: &mut Vec<Edge>,
) -> (u32, bool) {
    if let Some((change, max_dark)) = absolute_only(critical) {
        return find_edges_absolute(samples, change, max_dark, min_edges, row_blocks, edges);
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
fn regular_runs(edges: &[Edge], limits: ChainLimits, visit: impl FnMut(usize, usize, [bool; 2])) {
    regular_runs_slice(edges, limits, (true, true), visit);
}

/// Visits regular runs within a contiguous slice of refined edges. `frame_edges`
/// indicates whether the first and last edges of `edges` are the frame's own edges.
fn regular_runs_slice(
    edges: &[Edge],
    limits: ChainLimits,
    frame_edges: (bool, bool),
    mut visit: impl FnMut(usize, usize, [bool; 2]),
) {
    let count = edges.len();
    if count == 0 {
        return;
    }
    let (starts_at_frame, ends_at_frame) = frame_edges;
    // A stripe that the frame's edge cuts shows at most its whole width, so the period that
    // holds it may be the shorter of two neighbours and not the longer.
    let joins = |next: usize| {
        within(
            period(edges, next),
            period(edges, next - 1),
            REGULARITY_TOLERANCE,
        ) && !(starts_at_frame && next == 3 && period(edges, 2) > period(edges, 3))
            && !(ends_at_frame
                && next == count - 1
                && period(edges, count - 1) > period(edges, count - 2))
    };
    // Without these a pattern's area shrinks when its side cuts a stripe narrow, see
    // docs/adr/0219-a-stripe-that-the-side-of-a-pattern-cuts-joins-its-chain-at-any-width.md.
    let cut_first = |start: usize| {
        (!starts_at_frame || start > 0) && period(edges, start + 2) <= period(edges, start + 3)
    };
    let cut_last = |next: usize| {
        (!ends_at_frame || next + 1 < count) && period(edges, next) <= period(edges, next - 1)
    };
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

fn write_chains(edges: &[Edge], limits: ChainLimits, out: &mut [ChainSample]) -> bool {
    write_strided(edges, limits, out, 0, 1)
}

/// Writes kept chains into `out` without clearing samples outside the returned `[lo, hi)` span,
/// and returns the 128-bit mask of 16-row bands touched by the written stripes.
/// Returns `((0, 0), [0; 2])` when no chain qualifies.
fn write_chains_span(
    edges: &[Edge],
    limits: ChainLimits,
    line_row: usize,
    out: &mut [ChainSample],
) -> ((u32, u32), [u64; 2]) {
    let mut span_lo = usize::MAX;
    let mut span_hi = 0_usize;
    let mut band_mask = [0_u64; 2];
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
        let run_lo = edges[start].at;
        let run_hi = edges[end].at;
        if span_lo == usize::MAX {
            span_lo = run_lo;
            span_hi = run_lo;
        } else if run_lo > span_hi {
            out[span_hi..run_lo].fill(ChainSample::default());
        } else if run_lo < span_lo {
            out[run_lo..span_lo].fill(ChainSample::default());
            span_lo = run_lo;
        }
        let b0 = (line_row + run_lo) / BAND_ROWS;
        let b1 = (line_row + run_hi.saturating_sub(1)) / BAND_ROWS;
        for b in b0..=b1.min(127) {
            band_mask[b >> 6] |= 1_u64 << (b & 63);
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
        span_hi = span_hi.max(run_hi);
    });
    if span_lo == usize::MAX {
        ((0, 0), [0; 2])
    } else {
        (
            (
                u32::try_from(span_lo).expect("span fits u32"),
                u32::try_from(span_hi).expect("span fits u32"),
            ),
            band_mask,
        )
    }
}
#[inline]
fn write_strided(
    edges: &[Edge],
    limits: ChainLimits,
    out: &mut [ChainSample],
    base: usize,
    stride: usize,
) -> bool {
    let mut wrote = false;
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
        wrote = true;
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
    wrote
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
    /// Reusable row-major scan buffers for sequential column and diagonal edge detection.
    rm_lo: Vec<i32>,
    rm_hi: Vec<i32>,
    rm_lo2: Vec<i32>,
    rm_hi2: Vec<i32>,
    rm_lanes: Vec<Lane>,
    rm_lanes2: Vec<Lane>,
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
            rm_lo: Vec::new(),
            rm_hi: Vec::new(),
            rm_lo2: Vec::new(),
            rm_hi2: Vec::new(),
            rm_lanes: Vec::new(),
            rm_lanes2: Vec::new(),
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
) -> bool {
    find_edges_with_min(samples, critical, 2 * LEAST_PAIRS, edges);
    if edges.len() < 2 * LEAST_PAIRS {
        return false;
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
    strong: Vec<(Direction, usize)>,
    positions: Vec<u16>,
    spans: [Vec<Option<(usize, usize, bool)>>; 4],
}
impl EdgeCache {
    fn reset(&mut self, lines: &BoundLines) {
        self.positions.clear();
        self.strong.clear();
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

fn write_compact_chains(
    edges: &[Edge],
    limits: ChainLimits,
    least: u8,
    target: &mut [u16],
    base: usize,
    step: usize,
) {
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
                let value = chain.period | 32768 | (u16::from(edges[stripe].rising) << 14);
                for _ in edges[stripe].at..edges[stripe + 1].at {
                    target[p] = value;
                    p += step;
                }
            }
        }
    });
}

fn mark_changed_tiles(dirty: &mut [bool], width: usize, height: usize, side: usize, p: usize) {
    let columns = width.div_ceil(side);
    // The tile tests inspect at most one pixel beyond each side.
    let x = p % width;
    let y = p / width;
    let left = x.saturating_sub(1) / side;
    let right = (x + 1).min(width - 1) / side;
    for r in y.saturating_sub(1) / side..=(y + 1).min(height - 1) / side {
        dirty[r * columns + left..=r * columns + right].fill(true);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "the caller supplies the scan geometry, cached edges, rule and optional peer to update the same output planes"
)]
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
    let height = plane.len() / width;
    let fast = absolute_only(critical).filter(|&(change, _)| {
        i32::try_from(change).is_ok()
            && i32::try_from(plane.iter().fold(0u32, |mask, &v| mask | v)).is_ok()
    });
    let mut scanners = std::array::from_fn::<Lane, BAND_ROWS, _>(|_| Lane::default());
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
                        LaneLimits::new(change, dark, u32::MAX),
                        2 * LEAST_PAIRS,
                        None,
                        &mut scanners,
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
                let exact = if cache
                    .restore(dir, group_index * BAND_ROWS + i, &mut edges)
                    .is_some()
                {
                    &edges
                } else if vector {
                    &scanners[i].edges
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
                write_compact_chains(exact, limits, least, target, base, step);
                if earlier.is_some() {
                    let mut p = first;
                    for &value in &updated {
                        if out[p] != value {
                            out[p] = value;
                            mark_changed_tiles(dirty, width, height, side, p);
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
                ) {
                    self.empty = false;
                }
            }
        }
    }
}

#[derive(Debug, Default)]
struct Lane {
    edges: Vec<Edge>,
    agrees: bool,
    below_weak: bool,
}

#[derive(Clone, Copy)]
struct LaneLimits {
    change: i32,
    dark: i32,
    peer: i32,
}

impl LaneLimits {
    fn new(change: u32, dark: u32, peer: u32) -> Self {
        Self {
            change: change.cast_signed(),
            dark: dark.min(i32::MAX as u32).cast_signed(),
            peer: peer.min(i32::MAX as u32).cast_signed(),
        }
    }
}

impl Lane {
    #[inline]
    fn reset(&mut self) {
        self.edges.clear();
        self.agrees = true;
        self.below_weak = false;
        self.edges.push(Edge {
            at: 0,
            rising: false,
            extreme: 0,
        });
    }

    #[inline]
    fn record_crossing(&mut self, at: usize, value: i32, lo: i32, hi: i32, limits: LaneLimits) {
        let rising = value == hi;
        if self.edges.len() == 1 || self.edges.last().expect("stripe").rising != rising {
            self.agrees &= lo <= limits.peer;
            self.edges.last_mut().expect("stripe").extreme =
                if rising { lo } else { hi }.cast_unsigned();
            self.edges.push(Edge {
                at,
                rising,
                extreme: 0,
            });
        }
    }

    #[inline]
    fn take(&mut self, at: usize, value: i32, lo: &mut i32, hi: &mut i32, limits: LaneLimits) {
        *lo = (*lo).min(value);
        *hi = (*hi).max(value);
        if *hi - *lo >= limits.change && *lo <= limits.dark {
            let rising = value == *hi;
            if self.edges.len() == 1 || self.edges.last().expect("stripe").rising != rising {
                self.agrees &= *lo <= limits.peer;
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
    fn refine_edges_range(
        edges: &mut [Edge],
        plane: &[u32],
        base: usize,
        stride: usize,
        from: usize,
        to_excl: usize,
    ) {
        if from >= to_excl {
            return;
        }
        let mut before = edges[from - 1].extreme;
        for edge in &mut edges[from..to_excl] {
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
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "refines all lane edges using plane, line geometry, final extremes and threshold"
    )]
    fn finish(
        &mut self,
        plane: &[u32],
        base: usize,
        stride: usize,
        len: usize,
        lo: i32,
        hi: i32,
        min_edges: usize,
    ) {
        let edges = &mut self.edges;
        if edges.len() + 1 < 2 * LEAST_PAIRS {
            edges.clear();
            self.below_weak = true;
            return;
        }
        self.below_weak = false;
        if edges.len() + 1 < min_edges {
            edges.clear();
            return;
        }
        edges[0].rising = !edges[1].rising;
        let end = edges.last_mut().expect("stripe");
        let rising = !end.rising;
        end.extreme = if rising { lo } else { hi }.cast_unsigned();
        let m = edges.len();
        Self::refine_edges_range(edges, plane, base, stride, 1, m);
        edges.push(Edge {
            at: len,
            rising,
            extreme: 0,
        });
    }

    /// Prepares `self.edges` and refines only the interior edges within the sorted disjoint
    /// `segments` (inclusive index pairs clamped to `1..m`). Returns `(m, is_partial)` where
    /// `is_partial` is `true` when some interior edge outside `segments` was left unrefined.
    #[expect(
        clippy::too_many_arguments,
        reason = "refines lane edges only inside candidate chain segments"
    )]
    fn finish_segments(
        &mut self,
        plane: &[u32],
        base: usize,
        stride: usize,
        len: usize,
        lo: i32,
        hi: i32,
        min_edges: usize,
        segments: &[(usize, usize)],
    ) -> Option<(usize, bool)> {
        let edges = &mut self.edges;
        if edges.len() + 1 < 2 * LEAST_PAIRS {
            edges.clear();
            self.below_weak = true;
            return None;
        }
        self.below_weak = false;
        if edges.len() + 1 < min_edges {
            edges.clear();
            return None;
        }
        edges[0].rising = !edges[1].rising;
        let end = edges.last_mut().expect("stripe");
        let rising = !end.rising;
        end.extreme = if rising { lo } else { hi }.cast_unsigned();
        let m = edges.len();
        let mut refined_count = 0_usize;
        let mut prev_hi_excl = 1_usize;
        for &(seg_lo, seg_hi) in segments {
            let r_lo = seg_lo.clamp(prev_hi_excl, m);
            let r_hi_excl = seg_hi.saturating_add(1).clamp(r_lo, m);
            Self::refine_edges_range(edges, plane, base, stride, r_lo, r_hi_excl);
            refined_count += r_hi_excl - r_lo;
            prev_hi_excl = r_hi_excl;
        }
        edges.push(Edge {
            at: len,
            rising,
            extreme: 0,
        });
        let is_partial = refined_count < m.saturating_sub(1);
        Some((m, is_partial))
    }
}

// Each partition spans less than the threshold. A partition starts on a new extreme.
// When the direction repeats, the new extreme extends the stripe already in progress.
// Opposite directions are exactly the transitions of the alternating scan.
#[inline]
#[expect(
    clippy::needless_bitwise_bool,
    reason = "branch-free crossing test enables 8-lane auto-vectorization"
)]
fn scan_row_slice(
    src: &[u32],
    lo: &mut [i32],
    hi: &mut [i32],
    lanes: &mut [Lane],
    limits: LaneLimits,
    mut at_for: impl FnMut(usize) -> usize,
) {
    let chunks = src.len() / 8;
    for chunk in 0..chunks {
        let off = chunk * 8;
        let samples: &[u32; 8] = src[off..off + 8].try_into().unwrap();
        let lows: &mut [i32; 8] = (&mut lo[off..off + 8]).try_into().unwrap();
        let highs: &mut [i32; 8] = (&mut hi[off..off + 8]).try_into().unwrap();
        let mut mask = 0_u32;
        for k in 0..8 {
            let val = samples[k].cast_signed();
            let nl = lows[k].min(val);
            let nh = highs[k].max(val);
            lows[k] = nl;
            highs[k] = nh;
            let crossing = (nh - nl >= limits.change) & (nl <= limits.dark);
            mask |= u32::from(crossing) << k;
        }
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let idx = off + k;
            let val = samples[k].cast_signed();
            lanes[idx].record_crossing(at_for(idx), val, lows[k], highs[k], limits);
            lows[k] = val;
            highs[k] = val;
        }
    }
    for idx in chunks * 8..src.len() {
        let v = src[idx].cast_signed();
        let nl = lo[idx].min(v);
        let nh = hi[idx].max(v);
        if nh - nl >= limits.change && nl <= limits.dark {
            lanes[idx].record_crossing(at_for(idx), v, nl, nh, limits);
            lo[idx] = v;
            hi[idx] = v;
        } else {
            lo[idx] = nl;
            hi[idx] = nh;
        }
    }
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::needless_bitwise_bool,
    reason = "4-row batched strided lane scan with branch-free crossing mask"
)]
fn scan_row_slice_step4(
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    lo: &mut [i32],
    hi: &mut [i32],
    lanes: &mut [Lane],
    limits: LaneLimits,
    mut at_for: impl FnMut(usize, usize) -> usize,
) {
    let chunks = len / 8;
    for chunk in 0..chunks {
        let off = chunk * 8;
        let l0: [i32; 8] = lo[off..off + 8].try_into().unwrap();
        let h0: [i32; 8] = hi[off..off + 8].try_into().unwrap();
        let mut lows = l0;
        let mut highs = h0;
        for t in 0..4 {
            let s: &[u32; 8] = plane[base + t * stride + off..][..8].try_into().unwrap();
            for k in 0..8 {
                let v = s[k].cast_signed();
                lows[k] = lows[k].min(v);
                highs[k] = highs[k].max(v);
            }
        }
        let mut mask = 0_u32;
        for k in 0..8 {
            let crossing = (highs[k] - lows[k] >= limits.change) & (lows[k] <= limits.dark);
            mask |= u32::from(crossing) << k;
        }
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let idx = off + k;
            let lane = &mut lanes[idx];
            let (mut lower, mut upper) = (l0[k], h0[k]);
            for t in 0..4 {
                lane.take(
                    at_for(idx, t),
                    plane[base + t * stride + idx].cast_signed(),
                    &mut lower,
                    &mut upper,
                    limits,
                );
            }
            lows[k] = lower;
            highs[k] = upper;
        }
        lo[off..off + 8].copy_from_slice(&lows);
        hi[off..off + 8].copy_from_slice(&highs);
    }
    for idx in chunks * 8..len {
        let lane = &mut lanes[idx];
        for t in 0..4 {
            lane.take(
                at_for(idx, t),
                plane[base + t * stride + idx].cast_signed(),
                &mut lo[idx],
                &mut hi[idx],
                limits,
            );
        }
    }
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::needless_bitwise_bool,
    reason = "8-row batched strided lane scan with branch-free crossing mask"
)]
fn scan_row_slice_step8(
    plane: &[u32],
    base: usize,
    stride: usize,
    len: usize,
    lo: &mut [i32],
    hi: &mut [i32],
    lanes: &mut [Lane],
    limits: LaneLimits,
    mut at_for: impl FnMut(usize, usize) -> usize,
) {
    let chunks = len / 8;
    for chunk in 0..chunks {
        let off = chunk * 8;
        let l0: [i32; 8] = lo[off..off + 8].try_into().unwrap();
        let h0: [i32; 8] = hi[off..off + 8].try_into().unwrap();
        let mut lows = l0;
        let mut highs = h0;
        for t in 0..8 {
            let s: &[u32; 8] = plane[base + t * stride + off..][..8].try_into().unwrap();
            for k in 0..8 {
                let v = s[k].cast_signed();
                lows[k] = lows[k].min(v);
                highs[k] = highs[k].max(v);
            }
        }
        let mut mask = 0_u32;
        for k in 0..8 {
            let crossing = (highs[k] - lows[k] >= limits.change) & (lows[k] <= limits.dark);
            mask |= u32::from(crossing) << k;
        }
        while mask != 0 {
            let k = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let idx = off + k;
            let lane = &mut lanes[idx];
            let (mut lower, mut upper) = (l0[k], h0[k]);
            for t in 0..8 {
                lane.take(
                    at_for(idx, t),
                    plane[base + t * stride + idx].cast_signed(),
                    &mut lower,
                    &mut upper,
                    limits,
                );
            }
            lows[k] = lower;
            highs[k] = upper;
        }
        lo[off..off + 8].copy_from_slice(&lows);
        hi[off..off + 8].copy_from_slice(&highs);
    }
    for idx in chunks * 8..len {
        let lane = &mut lanes[idx];
        for t in 0..8 {
            lane.take(
                at_for(idx, t),
                plane[base + t * stride + idx].cast_signed(),
                &mut lo[idx],
                &mut hi[idx],
                limits,
            );
        }
    }
}

/// Sound necessary check on unrefined crossing positions `edges` (before `Lane::finish`) for a
/// line to contain any regular chain of at least `least` pairs within `limits.longest`.
/// Populates `out` with sorted disjoint inclusive index segments `(seg_lo, seg_hi)` in the
/// post-`finish` edge array `0..=edges.len()` containing every edge (and frame/side cut neighbor)
/// of every possible qualifying chain. Returns `false` when no qualifying chain can exist.
fn rough_chain_segments(
    edges: &[Edge],
    len: usize,
    limits: ChainLimits,
    least: u8,
    out: &mut Vec<(usize, usize)>,
) -> bool {
    out.clear();
    let m = edges.len();
    let min_edges = 2 * usize::from(least);
    if m + 1 < min_edges {
        return false;
    }
    if least < 3 {
        out.push((0, m));
        return true;
    }
    let longest = limits.longest;
    let pair_cap = longest.saturating_mul(2);
    let inner_pairs = usize::from(least).saturating_sub(1);
    let chain_cap = longest.saturating_mul(inner_pairs);
    let at_of = |idx: usize| if idx < m { edges[idx].at } else { len };
    let need_ok = 2 * usize::from(least) - 4;
    let max_j = m.saturating_sub(3);

    // Track maximal contiguous runs of `j` where `hi_at - lo_at < pair_cap`. Any `j` where
    // `hi_at - lo_at >= pair_cap` cannot be spanned by any regular run, so edges outside
    // qualifying segments can never belong to a qualifying chain or its side-cut edges.
    let mut push_seg = |lo: usize, hi: usize| {
        if let Some(prev) = out.last_mut()
            && lo <= prev.1 + 1
        {
            prev.1 = prev.1.max(hi);
        } else {
            out.push((lo, hi));
        }
    };
    let mut seg_start = 0_usize;
    let mut seg_has_chain = false;
    let mut run_ok = 0_usize;

    for j in 0..=max_j {
        let lo_at = if j == 0 { 0 } else { at_of(j + 1) };
        let hi_at = at_of(j + 3);
        if hi_at.saturating_sub(lo_at) < pair_cap {
            if run_ok == 0 {
                seg_start = j;
                seg_has_chain = false;
            }
            run_ok += 1;
            if !seg_has_chain && run_ok >= need_ok {
                let s = j + 1 - need_ok;
                let s_lo = if s == 0 { 0 } else { at_of(s + 1) };
                let s_hi = at_of(s + 2 * usize::from(least) - 3);
                if s_hi.saturating_sub(s_lo) < chain_cap {
                    seg_has_chain = true;
                }
            }
        } else {
            if seg_has_chain {
                // Pad by 2 edges before `seg_start` and up to `j + 3` after to preserve any
                // `cut_first` / `cut_last` stripe attached to the segment.
                push_seg(seg_start.saturating_sub(2), (j + 3).min(m));
            }
            run_ok = 0;
            seg_has_chain = false;
        }
    }
    if seg_has_chain {
        push_seg(seg_start.saturating_sub(2), m);
    }
    !out.is_empty()
}

/// Scans all active columns of `plane` in 16-row horizontal bands (sequential memory access,
/// L2-resident bands) while skipping inactive column groups and uniform/dominated 16×16 blocks.
#[expect(
    clippy::too_many_arguments,
    reason = "sequential row-major column scanner sharing reusable scratch slices"
)]
fn scan_columns_row_major(
    plane: &[u32],
    width: usize,
    height: usize,
    limits: LaneLimits,
    block_ranges: Option<&[(u32, u32)]>,
    block_cols: usize,
    block_rows: usize,
    active_groups: &[bool],
    rm_lo: &mut Vec<i32>,
    rm_hi: &mut Vec<i32>,
    rm_lanes: &mut Vec<Lane>,
) {
    rm_lo.resize(width, 0);
    rm_hi.resize(width, 0);
    if rm_lanes.len() < width {
        rm_lanes.resize_with(width, Lane::default);
    }
    for (bx, &active) in active_groups.iter().enumerate() {
        if !active {
            continue;
        }
        let x0 = bx * BAND_ROWS;
        let x1 = (x0 + BAND_ROWS).min(width);
        for x in x0..x1 {
            let v = plane[x].cast_signed();
            rm_lo[x] = v;
            rm_hi[x] = v;
            rm_lanes[x].reset();
        }
    }
    for by in 0..block_rows {
        let y0 = by * BAND_ROWS;
        let y1 = (y0 + BAND_ROWS).min(height);
        for (bx, &active) in active_groups.iter().enumerate() {
            if !active {
                continue;
            }
            let x0 = bx * BAND_ROWS;
            let x1 = (x0 + BAND_ROWS).min(width);
            if by > 0
                && let Some(ranges) = block_ranges
            {
                let (b_min, b_max) = ranges[by * block_cols + bx];
                let b_min_i = b_min.cast_signed();
                let b_max_i = b_max.cast_signed();
                if b_min_i == b_max_i {
                    for x in x0..x1 {
                        let nl = rm_lo[x].min(b_min_i);
                        let nh = rm_hi[x].max(b_min_i);
                        if nh - nl >= limits.change && nl <= limits.dark {
                            rm_lanes[x].record_crossing(y0, b_min_i, nl, nh, limits);
                            rm_lo[x] = b_min_i;
                            rm_hi[x] = b_min_i;
                        } else {
                            rm_lo[x] = nl;
                            rm_hi[x] = nh;
                        }
                    }
                    continue;
                }
                let lo_max = rm_lo[x0..x1].iter().copied().max().unwrap_or(i32::MIN);
                let hi_min = rm_hi[x0..x1].iter().copied().min().unwrap_or(i32::MAX);
                if b_min_i >= lo_max && b_max_i <= hi_min {
                    continue;
                }
            }
            let mut y = y0.max(1);
            while y + 8 <= y1 {
                scan_row_slice_step8(
                    plane,
                    y * width + x0,
                    width,
                    x1 - x0,
                    &mut rm_lo[x0..x1],
                    &mut rm_hi[x0..x1],
                    &mut rm_lanes[x0..x1],
                    limits,
                    |_, t| y + t,
                );
                y += 8;
            }
            while y + 4 <= y1 {
                scan_row_slice_step4(
                    plane,
                    y * width + x0,
                    width,
                    x1 - x0,
                    &mut rm_lo[x0..x1],
                    &mut rm_hi[x0..x1],
                    &mut rm_lanes[x0..x1],
                    limits,
                    |_, t| y + t,
                );
                y += 4;
            }
            while y < y1 {
                let row_off = y * width;
                scan_row_slice(
                    &plane[row_off + x0..row_off + x1],
                    &mut rm_lo[x0..x1],
                    &mut rm_hi[x0..x1],
                    &mut rm_lanes[x0..x1],
                    limits,
                    |_| y,
                );
                y += 1;
            }
        }
    }
}

/// Scans `DownRight` and/or `DownLeft` diagonals in one L1-tiled 8-row-batched pass over `plane`,
/// skipping 128-pixel tiles whose diagonals are all inactive.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "single-pass row-major diagonal scanner for both diagonal directions"
)]
fn scan_diagonals_row_major(
    plane: &[u32],
    width: usize,
    height: usize,
    limits: LaneLimits,
    do_dr: bool,
    do_dl: bool,
    dr_groups: &[bool],
    dl_groups: &[bool],
    dr_lo: &mut Vec<i32>,
    dr_hi: &mut Vec<i32>,
    dr_lanes: &mut Vec<Lane>,
    dl_lo: &mut Vec<i32>,
    dl_hi: &mut Vec<i32>,
    dl_lanes: &mut Vec<Lane>,
) {
    const TILE: usize = 128;
    let n_diag = width + height - 1;
    let mut dr_prefix = Vec::new();
    let mut dl_prefix = Vec::new();
    if do_dr {
        dr_lo.resize(n_diag, 0);
        dr_hi.resize(n_diag, 0);
        if dr_lanes.len() < n_diag {
            dr_lanes.resize_with(n_diag, Lane::default);
        }
        dr_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dr_lanes[..n_diag] {
            lane.reset();
        }
        for line_index in 0..n_diag {
            if dr_groups[line_index / BAND_ROWS] {
                let d = if line_index < width {
                    height - 1 + line_index
                } else {
                    height - 2 - (line_index - width)
                };
                dr_prefix[d + 1] = 1;
            }
        }
        for d in 0..n_diag {
            dr_prefix[d + 1] += dr_prefix[d];
        }
        let d0 = height - 1;
        for (x, &sample) in plane[..width].iter().enumerate() {
            let v = sample.cast_signed();
            dr_lo[d0 + x] = v;
            dr_hi[d0 + x] = v;
        }
    }
    if do_dl {
        dl_lo.resize(n_diag, 0);
        dl_hi.resize(n_diag, 0);
        if dl_lanes.len() < n_diag {
            dl_lanes.resize_with(n_diag, Lane::default);
        }
        dl_prefix.resize(n_diag + 1, 0_u32);
        for lane in &mut dl_lanes[..n_diag] {
            lane.reset();
        }
        for line_index in 0..n_diag {
            if dl_groups[line_index / BAND_ROWS] {
                dl_prefix[line_index + 1] = 1;
            }
        }
        for d in 0..n_diag {
            dl_prefix[d + 1] += dl_prefix[d];
        }
        for (x, &sample) in plane[..width].iter().enumerate() {
            let v = sample.cast_signed();
            dl_lo[x] = v;
            dl_hi[x] = v;
        }
    }
    let mut y = 1;
    while y + 8 <= height && width >= 16 {
        let mid_len = width - 8;
        let d_dr_base = height - 1 - y + 1;
        let d_dl_base = y + 7;
        let mut tile_off = 0_usize;
        while tile_off < mid_len {
            let tlen = TILE.min(mid_len - tile_off);
            if do_dr {
                let d0 = d_dr_base + tile_off;
                if dr_prefix[d0 + tlen] != dr_prefix[d0] {
                    scan_row_slice_step8(
                        plane,
                        y * width + 1 + tile_off,
                        width + 1,
                        tlen,
                        &mut dr_lo[d0..d0 + tlen],
                        &mut dr_hi[d0..d0 + tlen],
                        &mut dr_lanes[d0..d0 + tlen],
                        limits,
                        |idx, t| (tile_off + idx + 1).min(y) + t,
                    );
                }
            }
            if do_dl {
                let d0 = d_dl_base + tile_off;
                if dl_prefix[d0 + tlen] != dl_prefix[d0] {
                    scan_row_slice_step8(
                        plane,
                        y * width + 7 + tile_off,
                        width - 1,
                        tlen,
                        &mut dl_lo[d0..d0 + tlen],
                        &mut dl_hi[d0..d0 + tlen],
                        &mut dl_lanes[d0..d0 + tlen],
                        limits,
                        |idx, t| y.min(width - 1 - (tile_off + idx + 7)) + t,
                    );
                }
            }
            tile_off += TILE;
        }
        if do_dr {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let d0 = height - 1 - row;
                let v0 = row_slice[0].cast_signed();
                dr_lo[d0] = v0;
                dr_hi[d0] = v0;
                for (x, &sample) in row_slice.iter().enumerate().take(t + 1).skip(1) {
                    let d = d0 + x;
                    dr_lanes[d].take(
                        x.min(row),
                        sample.cast_signed(),
                        &mut dr_lo[d],
                        &mut dr_hi[d],
                        limits,
                    );
                }
                for (x, &sample) in row_slice.iter().enumerate().skip(width - 7 + t) {
                    let d = d0 + x;
                    dr_lanes[d].take(
                        x.min(row),
                        sample.cast_signed(),
                        &mut dr_lo[d],
                        &mut dr_hi[d],
                        limits,
                    );
                }
            }
        }
        if do_dl {
            for t in 0..8 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let d0 = row;
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[d0 + width - 1] = vlast;
                dl_hi[d0 + width - 1] = vlast;
                for (x, &sample) in row_slice.iter().enumerate().take(7 - t) {
                    let d = d0 + x;
                    dl_lanes[d].take(
                        row.min(width - 1 - x),
                        sample.cast_signed(),
                        &mut dl_lo[d],
                        &mut dl_hi[d],
                        limits,
                    );
                }
                for (x, &sample) in row_slice
                    .iter()
                    .enumerate()
                    .take(width - 1)
                    .skip(width - 1 - t)
                {
                    let d = d0 + x;
                    dl_lanes[d].take(
                        row.min(width - 1 - x),
                        sample.cast_signed(),
                        &mut dl_lo[d],
                        &mut dl_hi[d],
                        limits,
                    );
                }
            }
        }
        y += 8;
    }
    while y + 4 <= height {
        if do_dr {
            // Middle strip: x in 1..width-3 advances 4 diagonal steps along stride `width + 1`
            // without leaving `0..width`.
            let d_mid = height - 1 - y + 1;
            let mid_len = width - 4;
            scan_row_slice_step4(
                plane,
                y * width + 1,
                width + 1,
                mid_len,
                &mut dr_lo[d_mid..d_mid + mid_len],
                &mut dr_hi[d_mid..d_mid + mid_len],
                &mut dr_lanes[d_mid..d_mid + mid_len],
                limits,
                |idx, t| (idx + 1).min(y) + t,
            );
            // Left and right triangular margins (at most 3 pixels per row on each side).
            for t in 0..4 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let d0 = height - 1 - row;
                let v0 = row_slice[0].cast_signed();
                dr_lo[d0] = v0;
                dr_hi[d0] = v0;
                for (x, &sample) in row_slice.iter().enumerate().take(t + 1).skip(1) {
                    let d = d0 + x;
                    dr_lanes[d].take(
                        x.min(row),
                        sample.cast_signed(),
                        &mut dr_lo[d],
                        &mut dr_hi[d],
                        limits,
                    );
                }
                for (x, &sample) in row_slice.iter().enumerate().skip(width - 3 + t) {
                    let d = d0 + x;
                    dr_lanes[d].take(
                        x.min(row),
                        sample.cast_signed(),
                        &mut dr_lo[d],
                        &mut dr_hi[d],
                        limits,
                    );
                }
            }
        }
        if do_dl {
            // Middle strip: x in 3..width-1 advances 4 diagonal steps along stride `width - 1`
            // without leaving `0..width`.
            let d_mid = y + 3;
            let mid_len = width - 4;
            scan_row_slice_step4(
                plane,
                y * width + 3,
                width - 1,
                mid_len,
                &mut dl_lo[d_mid..d_mid + mid_len],
                &mut dl_hi[d_mid..d_mid + mid_len],
                &mut dl_lanes[d_mid..d_mid + mid_len],
                limits,
                |idx, t| y.min(width - 1 - (idx + 3)) + t,
            );
            for t in 0..4 {
                let row = y + t;
                let row_slice = &plane[row * width..(row + 1) * width];
                let d0 = row;
                let vlast = row_slice[width - 1].cast_signed();
                dl_lo[d0 + width - 1] = vlast;
                dl_hi[d0 + width - 1] = vlast;
                for (x, &sample) in row_slice.iter().enumerate().take(3 - t) {
                    let d = d0 + x;
                    dl_lanes[d].take(
                        row.min(width - 1 - x),
                        sample.cast_signed(),
                        &mut dl_lo[d],
                        &mut dl_hi[d],
                        limits,
                    );
                }
                for (x, &sample) in row_slice
                    .iter()
                    .enumerate()
                    .take(width - 1)
                    .skip(width - 1 - t)
                {
                    let d = d0 + x;
                    dl_lanes[d].take(
                        row.min(width - 1 - x),
                        sample.cast_signed(),
                        &mut dl_lo[d],
                        &mut dl_hi[d],
                        limits,
                    );
                }
            }
        }
        y += 4;
    }
    while y < height {
        let row_slice = &plane[y * width..(y + 1) * width];
        if do_dr {
            let d0 = height - 1 - y;
            let v0 = row_slice[0].cast_signed();
            dr_lo[d0] = v0;
            dr_hi[d0] = v0;
            scan_row_slice(
                &row_slice[1..width],
                &mut dr_lo[d0 + 1..d0 + width],
                &mut dr_hi[d0 + 1..d0 + width],
                &mut dr_lanes[d0 + 1..d0 + width],
                limits,
                |idx| (idx + 1).min(y),
            );
        }
        if do_dl {
            let d0 = y;
            let vlast = row_slice[width - 1].cast_signed();
            dl_lo[d0 + width - 1] = vlast;
            dl_hi[d0 + width - 1] = vlast;
            scan_row_slice(
                &row_slice[..width - 1],
                &mut dl_lo[d0..d0 + width - 1],
                &mut dl_hi[d0..d0 + width - 1],
                &mut dl_lanes[d0..d0 + width - 1],
                limits,
                |x| y.min(width - 1 - x),
            );
        }
        y += 1;
    }
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "vectorized 16-lane scan across plane, group geometry, limits, optional column block envelopes and lane state"
)]
fn lane_group(
    plane: &[u32],
    width: usize,
    dir: Direction,
    group: &[Line],
    limits: LaneLimits,
    min_edges: usize,
    col_blocks: Option<(&[(u32, u32)], usize)>,
    lanes: &mut [Lane; BAND_ROWS],
) -> bool {
    const STEP: usize = 4;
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
                limits,
            );
        }
    }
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
            let crossing = highs[k] - lows[k] >= limits.change && lows[k] <= limits.dark;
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
                    limits,
                );
            }
            lows[k] = lower;
            highs[k] = upper;
        }
        lo = lows;
        hi = highs;
    }
    let _ = col_blocks;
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
                limits,
            );
        }
        lane.finish(
            plane,
            first,
            stride,
            line.length,
            lo[col],
            hi[col],
            min_edges,
        );
    }
    restore_lane_order(&lookup, lanes)
}

fn restore_lane_order(lookup: &[usize; BAND_ROWS], lanes: &mut [Lane; BAND_ROWS]) -> bool {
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

    let mut results: [CoveredBounds; N] = std::array::from_fn(|_| CoveredBounds {
        covered: 0,
        active_rows: vec![0; height.div_ceil(64)],
        active_cols: vec![0; width.div_ceil(64)],
        any_row_plateau: false,
    });
    let mut bitmap_active = [false; N];
    let mut deferred_runs: [Vec<(Direction, usize, usize, usize)>; N] =
        std::array::from_fn(|_| Vec::new());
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
    let finish_min_edges = if pair { 2 * LEAST_PAIRS } else { min_edges };
    let min_interior = min_edges.saturating_sub(2);
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let fine_unit = PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);

    let mut edges = Vec::new();
    let mut gathered = Vec::new();

    let lane_params =
        if block_ranges.is_some_and(|r| r.iter().all(|&(_, max)| i32::try_from(max).is_ok())) {
            absolute_only(rules[0])
                .zip(absolute_only(rules[N - 1]))
                .filter(|(a, b)| a.0 == b.0 && i32::try_from(a.0).is_ok())
        } else {
            None
        };
    let use_row_major = width >= BAND_ROWS && height >= BAND_ROWS && lane_params.is_some();
    let BoundLines {
        all: cached_all,
        spans: cached_spans,
        rm_lo,
        rm_hi,
        rm_lo2,
        rm_hi2,
        rm_lanes,
        rm_lanes2,
        ..
    } = cached;
    let mut diags_scanned = false;
    let mut dl_active_groups: Vec<bool> = Vec::new();
    let mut lanes: [Lane; BAND_ROWS] = std::array::from_fn(|_| Lane::default());
    let mut fallback = Vec::new();
    let mut possible_overlap = [block_ranges.is_none(); N];
    let mut spans: [Vec<(usize, usize)>; N] = std::array::from_fn(|_| Vec::new());
    let mut extent = [(usize::MAX, 0usize); N];
    let mut rough_segs: Vec<(usize, usize)> = Vec::new();
    'scans: for (dir_lines, dir) in cached_all.iter().zip(DIRECTIONS) {
        let limits = ChainLimits::new(dir, band);
        for j in 0..N {
            if !possible_overlap[j] {
                spans[j].clear();
                spans[j].resize(width + height + 4, (usize::MAX, 0));
            }
        }
        let stride = dir.stride(width);
        let active_dir_groups: Option<Vec<bool>> = if use_row_major && dir != Direction::Rows {
            let active = if dir == Direction::DownLeft && diags_scanned {
                core::mem::take(&mut dl_active_groups)
            } else {
                let compute_active = |d: Direction| -> Vec<bool> {
                    cached_all[d.index()]
                        .chunks(BAND_ROWS)
                        .enumerate()
                        .map(|(gi, _)| {
                            let Some(ranges) = block_ranges else {
                                return true;
                            };
                            let ub = rules
                                .iter()
                                .map(|&critical| match d {
                                    Direction::Columns => block_col_edge_ub(
                                        ranges, height, block_cols, block_rows, gi, critical,
                                    ),
                                    Direction::DownRight | Direction::DownLeft => {
                                        diag_group_edge_ub(
                                            &cached_spans[d.index()][gi],
                                            ranges,
                                            block_cols,
                                            critical,
                                        )
                                    }
                                    Direction::Rows => unreachable!(),
                                })
                                .max()
                                .unwrap();
                            ub >= min_interior
                        })
                        .collect()
                };
                let (a, b) = lane_params.unwrap();
                let lane_limits = LaneLimits::new(a.0, a.1.max(b.1), a.1.min(b.1));
                if dir == Direction::Columns {
                    let cols = compute_active(Direction::Columns);
                    if cols.iter().any(|&v| v) {
                        scan_columns_row_major(
                            plane,
                            width,
                            height,
                            lane_limits,
                            block_ranges,
                            block_cols,
                            block_rows,
                            &cols,
                            rm_lo,
                            rm_hi,
                            rm_lanes,
                        );
                    }
                    cols
                } else {
                    let dr = compute_active(Direction::DownRight);
                    let dl = compute_active(Direction::DownLeft);
                    let scan_right = dr.iter().any(|&v| v);
                    let scan_left = dl.iter().any(|&v| v);
                    if scan_right || scan_left {
                        scan_diagonals_row_major(
                            plane,
                            width,
                            height,
                            lane_limits,
                            scan_right,
                            scan_left,
                            &dr,
                            &dl,
                            rm_lo,
                            rm_hi,
                            rm_lanes,
                            rm_lo2,
                            rm_hi2,
                            rm_lanes2,
                        );
                    }
                    diags_scanned = true;
                    dl_active_groups = dl;
                    dr
                }
            };
            Some(active)
        } else {
            None
        };

        for (group_index, group) in dir_lines.chunks(BAND_ROWS).enumerate() {
            if let Some(active) = active_dir_groups.as_deref() {
                if !active[group_index] {
                    continue;
                }
            } else if let Some(block_ranges) = block_ranges {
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
                            &cached_spans[dir.index()][group_index],
                            block_ranges,
                            block_cols,
                            critical,
                        ),
                    })
                    .max()
                    .unwrap();
                if ub < min_interior {
                    if dir == Direction::Rows && ub > 2 * LEAST_PAIRS {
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
            let row_major_group = active_dir_groups.is_some();
            let mut offsets = [0; BAND_ROWS];
            let mut total = 0;
            if !row_major_group {
                for (i, line) in group.iter().enumerate() {
                    offsets[i] = total;
                    total += line.length;
                }
            }
            let vector = !row_major_group
                && dir != Direction::Rows
                && group.len() == BAND_ROWS
                && lane_params.is_some_and(|(a, b)| {
                    lane_group(
                        plane,
                        width,
                        dir,
                        group,
                        LaneLimits::new(a.0, a.1.max(b.1), a.1.min(b.1)),
                        finish_min_edges,
                        None,
                        &mut lanes,
                    )
                });
            if !row_major_group && dir != Direction::Rows && !vector {
                gathered.resize(total, 0);
                gather_group(dir, plane, width, group, &offsets, &mut gathered);
            }
            let mut previous: Option<&[u32]> = None;
            for (i, &line) in group.iter().enumerate() {
                if row_major_group {
                    let line_index = group_index * BAND_ROWS + i;
                    let (lane, lane_lo, lane_hi) = match dir {
                        Direction::Columns => (
                            &mut rm_lanes[line_index],
                            rm_lo[line_index],
                            rm_hi[line_index],
                        ),
                        Direction::DownRight => {
                            let d = if line_index < width {
                                height - 1 + line_index
                            } else {
                                height - 2 - (line_index - width)
                            };
                            (&mut rm_lanes[d], rm_lo[d], rm_hi[d])
                        }
                        Direction::DownLeft => (
                            &mut rm_lanes2[line_index],
                            rm_lo2[line_index],
                            rm_hi2[line_index],
                        ),
                        Direction::Rows => unreachable!(),
                    };
                    let use_segments = !pair;
                    if use_segments
                        && !rough_chain_segments(
                            &lane.edges,
                            line.length,
                            limits,
                            least,
                            &mut rough_segs,
                        )
                    {
                        if lane.edges.len() + 1 < 2 * LEAST_PAIRS {
                            for bucket in &mut edge_cache[..N] {
                                bucket.store(dir, line_index, &[]);
                            }
                        }
                        continue;
                    }
                    let base = line.pixel(dir, width, 0);
                    let partial = if use_segments {
                        lane.finish_segments(
                            plane,
                            base,
                            stride,
                            line.length,
                            lane_lo,
                            lane_hi,
                            finish_min_edges,
                            &rough_segs,
                        )
                    } else {
                        lane.finish(
                            plane,
                            base,
                            stride,
                            line.length,
                            lane_lo,
                            lane_hi,
                            finish_min_edges,
                        );
                        None
                    };
                    let (a, b) = lane_params.unwrap();
                    let wide = usize::from(b.1 > a.1);
                    for j in 0..N {
                        if finished[j] && !pair {
                            continue;
                        }
                        runs[j].clear();
                        extent[j] = (usize::MAX, 0);
                        let (exact, store_in_cache, seg_m) = if j == wide || lane.agrees {
                            let is_partial = partial.is_some_and(|(_, p)| p);
                            (
                                &lane.edges,
                                !is_partial && (pair || !lane.edges.is_empty() || lane.below_weak),
                                partial.map(|(m, _)| m),
                            )
                        } else {
                            fallback.resize(line.length, 0);
                            for (at, v) in fallback.iter_mut().enumerate() {
                                *v = plane[base + at * stride];
                            }
                            find_edges_with_min(&fallback, rules[j], finish_min_edges, &mut edges);
                            (&edges, pair || !edges.is_empty(), None)
                        };
                        if store_in_cache {
                            edge_cache[j].store(dir, line_index, exact);
                        }
                        if !finished[j] && exact.len() >= min_edges {
                            if let Some(m) = seg_m {
                                for &(sub_lo, sub_hi) in &rough_segs {
                                    let sub = &exact[sub_lo..=sub_hi];
                                    regular_runs_slice(
                                        sub,
                                        limits,
                                        (sub_lo == 0, sub_hi == m),
                                        |start, end, cut| {
                                            if let Some(chain) =
                                                in_band(sub, start, end, cut, limits)
                                                && chain.pairs >= least
                                            {
                                                let range = (sub[start].at, sub[end].at);
                                                extent[j].0 = extent[j].0.min(range.0);
                                                extent[j].1 = extent[j].1.max(range.1);
                                                if fine_unit * (u64::from(chain.period) + 1)
                                                    > band.finest
                                                {
                                                    runs[j].push(range);
                                                }
                                            }
                                        },
                                    );
                                }
                            } else {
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
                    }
                } else if vector {
                    let (a, b) = lane_params.unwrap();
                    let wide = usize::from(b.1 > a.1);
                    for j in 0..N {
                        if finished[j] && !pair {
                            continue;
                        }
                        runs[j].clear();
                        extent[j] = (usize::MAX, 0);
                        let (exact, store_in_cache) = if j == wide || lanes[i].agrees {
                            (
                                &lanes[i].edges,
                                pair || !lanes[i].edges.is_empty() || lanes[i].below_weak,
                            )
                        } else {
                            fallback.resize(line.length, 0);
                            let start = line.pixel(dir, width, 0);
                            for (at, v) in fallback.iter_mut().enumerate() {
                                *v = plane[start + at * stride];
                            }
                            find_edges_with_min(&fallback, rules[j], finish_min_edges, &mut edges);
                            (&edges, pair || !edges.is_empty())
                        };
                        if store_in_cache {
                            edge_cache[j].store(dir, group_index * BAND_ROWS + i, exact);
                        }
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
                    if previous == Some(input) {
                        let line_index = group_index * BAND_ROWS + i;
                        for bucket in &mut edge_cache[..N] {
                            let records = &mut bucket.spans[dir.index()];
                            records[line_index] = records[line_index - 1];
                        }
                    } else {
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
                                let row_blocks = (dir == Direction::Rows)
                                    .then(|| {
                                        block_ranges.map(|r| {
                                            let by = line.row / BAND_ROWS;
                                            &r[by * block_cols..(by + 1) * block_cols]
                                        })
                                    })
                                    .flatten();
                                let (line_max, five) = find_edges_with_min_blocks(
                                    input,
                                    critical,
                                    finish_min_edges,
                                    row_blocks,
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

                            if pair || !edges.is_empty() {
                                edge_cache[j].store(dir, group_index * BAND_ROWS + i, &edges);
                            }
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
                    }
                }
                for j in 0..N {
                    if finished[j] {
                        continue;
                    }
                    if extent[j].0 < extent[j].1 && edge_cache[j].strong.len() <= 384 {
                        edge_cache[j]
                            .strong
                            .push((dir, group_index * BAND_ROWS + i));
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
                    let line_index = group_index * BAND_ROWS + i;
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
                                mark_bit_range(
                                    active_cols,
                                    line.column + 1 - to,
                                    line.column + 1 - from,
                                );
                            }
                        }
                        if bitmap_active[j] {
                            let marks = &mut bitmaps[j];
                            let first = line.pixel(dir, width, from);
                            if dir == Direction::Rows {
                                *union += mark_new_bit_range(marks, first, first + (to - from));
                            } else {
                                for pixel in (first..).step_by(stride).take(to - from) {
                                    let (word, bit) = (pixel / 64, 1_u64 << (pixel % 64));
                                    *union += usize::from(marks[word] & bit == 0);
                                    marks[word] |= bit;
                                }
                            }
                        } else {
                            deferred_runs[j].push((dir, line_index, from, to));
                            if exceeds(sum[j] as u64) {
                                bitmap_active[j] = true;
                                let marks = &mut bitmaps[j];
                                marks.clear();
                                marks.resize(plane.len().div_ceil(64), 0);
                                for (r_dir, r_line_idx, r_from, r_to) in deferred_runs[j].drain(..)
                                {
                                    let r_line = cached_all[r_dir.index()][r_line_idx];
                                    let r_first = r_line.pixel(r_dir, width, r_from);
                                    if r_dir == Direction::Rows {
                                        *union += mark_new_bit_range(
                                            marks,
                                            r_first,
                                            r_first + (r_to - r_from),
                                        );
                                    } else {
                                        let r_stride = r_dir.stride(width);
                                        for pixel in
                                            (r_first..).step_by(r_stride).take(r_to - r_from)
                                        {
                                            let (word, bit) = (pixel / 64, 1_u64 << (pixel % 64));
                                            *union += usize::from(marks[word] & bit == 0);
                                            marks[word] |= bit;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            for j in 0..N {
                if !finished[j] && bitmap_active[j] && exceeds(results[j].covered as u64) {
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
    // When the sum never exceeded the area cap, the bitmap was never needed; report `sum`
    // (0 iff exact union is 0, and <= limit so `!exceeds(covered)` matches exact union).
    for j in 0..N {
        if !bitmap_active[j] {
            results[j].covered = sum[j];
        }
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
    previous: Option<(&[u32], &[ChainSample], bool)>,
    samples: &[u32],
    critical: CriticalDifference,
    limits: ChainLimits,
    edges: &mut Vec<Edge>,
    out: &mut [ChainSample],
) -> bool {
    if let Some((before, chains, wrote)) = previous
        && before == samples
    {
        if wrote {
            out.copy_from_slice(chains);
        }
        return wrote;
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
    changed: Option<[Vec<bool>; 4]>,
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
    /// `[lo, hi)` range of valid samples written on each line in the frame scanned last,
    /// or `(0, 0)` when no chain qualified. Samples outside `[lo, hi)` are left over from
    /// an earlier scan and are never read.
    spans: Vec<(u32, u32)>,
    /// 128-bit mask of 16-row bands (`0..128`) written on each line.
    band_masks: Vec<[u64; 2]>,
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
        Self {
            direction,
            spans: vec![(0, 0); lines.len()],
            band_masks: vec![[0; 2]; lines.len()],
            lines,
            starts,
        }
    }

    /// Writes samples from `indices` (pre-filtered to lines touching this band) into `of_band`.
    fn read_band_direct(
        &self,
        staged: &[ChainSample],
        indices: &[usize],
        width: usize,
        first_row: usize,
        of_band: &mut [ChainSample],
    ) -> bool {
        if indices.is_empty() {
            return false;
        }
        let end_row = first_row + of_band.len() / width;
        let stride = self.direction.stride(width);
        let band_base = first_row * width;
        let mut cleared = false;
        for &index in indices {
            let (span_lo, span_hi) = self.spans[index];
            let line = self.lines[index];
            let from = first_row.saturating_sub(line.row).max(span_lo as usize);
            let to = end_row
                .saturating_sub(line.row)
                .min(line.length)
                .min(span_hi as usize);
            if from >= to {
                continue;
            }
            if !cleared {
                of_band.fill(ChainSample::default());
                cleared = true;
            }
            let start = self.starts[index];
            let mut pixel = line.pixel(self.direction, width, from) - band_base;
            for &sample in &staged[start + from..start + to] {
                of_band[pixel] = sample;
                pixel += stride;
            }
        }
        cleared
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
    ) -> bool {
        let end_row = first_row + of_band.len() / width;
        let stride = self.direction.stride(width);
        let band_base = first_row * width;
        let mut cleared = false;
        let mut write_slice = |indices: &[usize], of_band: &mut [ChainSample]| {
            for &index in indices {
                let (span_lo, span_hi) = self.spans[index];
                let line = self.lines[index];
                let from = first_row.saturating_sub(line.row).max(span_lo as usize);
                let to = end_row
                    .saturating_sub(line.row)
                    .min(line.length)
                    .min(span_hi as usize);
                if from >= to {
                    continue;
                }
                if !cleared {
                    of_band.fill(ChainSample::default());
                    cleared = true;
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
        cleared
    }

    /// Scans every line into its stretch of `staged`, in groups of [`BAND_ROWS`] lines on the
    /// threads of `bands`, gathering each group in row order to share cache lines.
    #[expect(
        clippy::too_many_arguments,
        reason = "the scan shares the frame, rule and workers while each group writes its own samples using optional change and range hints"
    )]
    fn scan(
        &mut self,
        luminance: &[u32],
        width: usize,
        critical: CriticalDifference,
        limits: ChainLimits,
        bands: &Bands,
        staged: &mut [ChainSample],
        changed: Option<&[bool]>,
        small: Option<bool>,
    ) {
        let direction = self.direction;
        let mut rest = staged;
        let mut jobs = Vec::new();
        let groups = self
            .lines
            .chunks(BAND_ROWS)
            .zip(self.spans.chunks_mut(BAND_ROWS))
            .zip(self.band_masks.chunks_mut(BAND_ROWS));
        for (index, ((group, spans), masks)) in groups.enumerate() {
            let length = group.iter().map(|line| line.length).sum();
            let (of_group, after) = rest.split_at_mut(length);
            if changed.is_none_or(|marks| marks[index]) {
                jobs.push((group, spans, masks, of_group));
            }
            rest = after;
        }

        let fast = absolute_only(critical).filter(|&(change, _)| {
            i32::try_from(change).is_ok()
                && small.unwrap_or_else(|| {
                    i32::try_from(luminance.iter().fold(0u32, |mask, &sample| mask | sample))
                        .is_ok()
                })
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
            |(gathered, edges, lanes), (group, spans, masks, of_group)| {
                if group.len() == BAND_ROWS
                    && let Some((change, dark)) = fast
                    && lane_group(
                        luminance,
                        width,
                        direction,
                        group,
                        LaneLimits::new(change, dark, u32::MAX),
                        2 * LEAST_PAIRS,
                        None,
                        lanes,
                    )
                {
                    let mut rest = of_group;
                    for (i, ((line, span), bmask)) in group.iter().zip(spans).zip(masks).enumerate()
                    {
                        let (of_line, after) = rest.split_at_mut(line.length);
                        let transitions = &lanes[i].edges;
                        if transitions.len() < 2 * LEAST_PAIRS {
                            *span = (0, 0);
                            *bmask = [0; 2];
                        } else {
                            let (s, m) = write_chains_span(transitions, limits, line.row, of_line);
                            *span = s;
                            *bmask = m;
                        }
                        rest = after;
                    }
                    return;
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
                for (k, ((line, span), bmask)) in group.iter().zip(spans).zip(masks).enumerate() {
                    let (of_line, after) = rest.split_at_mut(line.length);
                    let line_samples = &gathered[offsets[k]..offsets[k] + line.length];
                    let wrote =
                        scan_next_line(previous, line_samples, critical, limits, edges, of_line);
                    if wrote {
                        *span = (0, u32::try_from(line.length).expect("line length fits u32"));
                        let mut m = [0_u64; 2];
                        let b0 = line.row / BAND_ROWS;
                        let b1 = (line.row + line.length.saturating_sub(1)) / BAND_ROWS;
                        for b in b0..=b1.min(127) {
                            m[b >> 6] |= 1_u64 << (b & 63);
                        }
                        *bmask = m;
                    } else {
                        *span = (0, 0);
                        *bmask = [0; 2];
                    }
                    previous = Some((line_samples, of_line, wrote));
                    rest = after;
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
            changed: None,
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
            let changed = self.changed.as_ref();
            let wrote = bands.map(&mut self.samples, |first, of_band| {
                if changed.is_some_and(|mask| !mask[0][first / width / BAND_ROWS]) {
                    return true;
                }
                let mut edges = Vec::new();
                let mut any = false;
                let luminance = luminance[first..first + of_band.len()].chunks(width);
                let mut previous = None;
                for (row, of_row) in luminance.zip(of_band.chunks_mut(width)) {
                    let wrote = scan_next_line(previous, row, critical, limits, &mut edges, of_row);
                    if !wrote {
                        of_row.fill(ChainSample::default());
                    }
                    any |= wrote;
                    previous = Some((row, of_row, wrote));
                }
                any
            });
            self.empty = !wrote.contains(&true);
            return;
        };
        staged.resize(luminance.len(), ChainSample::default());
        lines.scan(
            luminance, width, critical, limits, bands, staged, None, None,
        );
        let (lines, staged) = (&*lines, staged.as_slice());
        let edged_lines: Vec<usize> = lines
            .spans
            .iter()
            .enumerate()
            .filter_map(|(i, &(lo, hi))| (lo < hi).then_some(i))
            .collect();
        if edged_lines.is_empty() {
            self.empty = true;
            return;
        }
        self.empty = false;
        bands.map(&mut self.samples, |first, of_band| {
            if !lines.read_band(staged, &edged_lines, width, first / width, of_band) {
                of_band.fill(ChainSample::default());
            }
        });
    }

    #[expect(
        clippy::too_many_lines,
        reason = "scans rows and three staged directions in parallel and builds band halo buckets"
    )]
    pub(super) fn detailed<'a>(
        &'a mut self,
        luminance: &[u32],
        critical: CriticalDifference,
        band: &Band,
        bands: &Bands,
        staged: &'a mut Vec<ChainSample>,
        reuse_min: Option<u32>,
    ) -> Detailed<'a> {
        // The two absolute rules can disagree only when the darker sample
        // reaches the cutoff and the brighter exceeds it by the least change.
        // Keep every group that has no such bright sample in its lines.
        let width = self.width;
        let height = luminance.len() / width;
        let mut small = None;
        self.changed = reuse_min.map(|limit| {
            let cols = width.div_ceil(BAND_ROWS);
            let mut maxima = vec![0u32; cols * height.div_ceil(BAND_ROWS)];
            let jobs = bands.of(luminance).zip(maxima.chunks_mut(cols)).collect();
            bands.run(jobs, |(rows, high)| {
                for row in rows.chunks_exact(width) {
                    let (blocks, tail) = row.as_chunks::<BAND_ROWS>();
                    for (samples, peak) in blocks.iter().zip(&mut *high) {
                        *peak = (*peak).max(samples.iter().copied().max().unwrap());
                    }
                    if let Some(tail_peak) = tail.iter().copied().max() {
                        high[blocks.len()] = high[blocks.len()].max(tail_peak);
                    }
                }
            });
            small = Some(maxima.iter().all(|&v| i32::try_from(v).is_ok()));
            let mut marks = [height, width, width + height - 1, width + height - 1]
                .map(|size| vec![false; size.div_ceil(BAND_ROWS)]);
            for (block_y, row) in maxima.chunks_exact(cols).enumerate() {
                let y = block_y * BAND_ROWS;
                let bottom = (y + BAND_ROWS).min(height) - 1;
                for (block_x, &peak) in row.iter().enumerate() {
                    if peak < limit {
                        continue;
                    }
                    marks[0][block_y] = true;
                    marks[1][block_x] = true;
                    let x = block_x * BAND_ROWS;
                    let right = (x + BAND_ROWS).min(width) - 1;
                    marks[3][(x + y) / BAND_ROWS..=(right + bottom) / BAND_ROWS].fill(true);
                    if right >= y {
                        marks[2][x.saturating_sub(bottom) / BAND_ROWS..=(right - y) / BAND_ROWS]
                            .fill(true);
                    }
                    if x < bottom {
                        let first = width + y.saturating_sub(right + 1);
                        let last = width + bottom - 1 - x;
                        marks[2][first / BAND_ROWS..=last / BAND_ROWS].fill(true);
                    }
                }
            }
            marks
        });
        self.scan(Direction::Rows, luminance, critical, band, bands, staged);
        let [right, left] = &mut self.extra;
        let mut jobs = Vec::new();
        for (lines, target) in self.lines.iter_mut().zip([&mut *staged, right, left]) {
            target.resize(luminance.len(), ChainSample::default());
            jobs.push((lines, target));
        }
        let width = self.width;
        let small = small.or_else(|| {
            Some(
                bands
                    .run(bands.of(luminance).collect(), |band| {
                        i32::try_from(band.iter().fold(0_u32, |mask, &sample| mask | sample))
                            .is_ok()
                    })
                    .into_iter()
                    .all(|ok| ok),
            )
        });
        bands.run(jobs, |(lines, target)| {
            let limits = ChainLimits::new(lines.direction, band);
            let mask = self
                .changed
                .as_ref()
                .map(|m| m[lines.direction.index()].as_slice());
            lines.scan(
                luminance, width, critical, limits, bands, target, mask, small,
            );
        });
        self.changed = None;
        let num_bands = height.div_ceil(BAND_ROWS);
        let edged: [Vec<usize>; 3] = self.lines.each_ref().map(|lines| {
            lines
                .spans
                .iter()
                .enumerate()
                .filter_map(|(i, &(lo, hi))| (lo < hi).then_some(i))
                .collect()
        });
        let halo1_bands = (num_bands <= 128).then(|| {
            core::array::from_fn::<_, 3, _>(|d| {
                let mut buckets = vec![Vec::new(); num_bands];
                let masks = &self.lines[d].band_masks;
                for &idx in &edged[d] {
                    let [m0, m1] = masks[idx];
                    // Expand each set band bit `b` to `{b-1, b, b+1}` to cover halo <= 1.
                    let e0 = m0 | (m0 << 1) | (m0 >> 1) | (m1 << 63);
                    let e1 = m1 | (m1 << 1) | (m1 >> 1) | (m0 >> 63);
                    let mut w0 = e0;
                    while w0 != 0 {
                        let b = w0.trailing_zeros() as usize;
                        w0 &= w0 - 1;
                        if b < num_bands {
                            buckets[b].push(idx);
                        }
                    }
                    let mut w1 = e1;
                    while w1 != 0 {
                        let b = 64 + w1.trailing_zeros() as usize;
                        w1 &= w1 - 1;
                        if b < num_bands {
                            buckets[b].push(idx);
                        }
                    }
                }
                buckets
            })
        });
        Detailed {
            rows: &self.samples,
            planes: [staged, &self.extra[0], &self.extra[1]],
            lines: &self.lines,
            edged,
            halo1_bands,
            rows_empty: self.empty,
        }
    }

    /// Holds `samples` as the samples of `direction`, on frames as wide as these chains.
    #[cfg(test)]
    pub(crate) fn hold(&mut self, direction: Direction, samples: &[ChainSample]) {
        self.empty = false;
        self.direction = direction;
        self.samples.copy_from_slice(samples);
    }
}

pub(super) struct Detailed<'a> {
    rows: &'a [ChainSample],
    planes: [&'a [ChainSample]; 3],
    lines: &'a [StagedLines; 3],
    edged: [Vec<usize>; 3],
    /// Pre-bucketed lines touching band `b` or its immediate neighbors (`b-1..=b+1`),
    /// for frames with at most 128 bands (up to 2048 rows).
    halo1_bands: Option<[Vec<Vec<usize>>; 3]>,
    rows_empty: bool,
}
impl Detailed<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.rows_empty && self.edged.iter().all(Vec::is_empty)
    }
    pub(super) fn read<'a>(
        &'a self,
        width: usize,
        band: usize,
        halo: usize,
        first: usize,
        end: usize,
        temp: &'a mut [Vec<ChainSample>; 3],
    ) -> ([&'a [ChainSample]; 4], bool) {
        let len = (end - first) * width;
        let mut wrote = [false; 3];
        if halo <= BAND_ROWS
            && let Some(buckets) = self.halo1_bands.as_ref()
        {
            for (i, of_band) in temp.iter_mut().enumerate() {
                of_band.resize(len, ChainSample::default());
                wrote[i] = self.lines[i].read_band_direct(
                    self.planes[i],
                    &buckets[i][band],
                    width,
                    first,
                    of_band,
                );
            }
        } else {
            for (i, of_band) in temp.iter_mut().enumerate() {
                of_band.resize(len, ChainSample::default());
                wrote[i] =
                    self.lines[i].read_band(self.planes[i], &self.edged[i], width, first, of_band);
            }
        }
        let rows = &self.rows[first * width..end * width];
        let any_other = wrote[0] || wrote[1] || wrote[2];
        let any = any_other || (!self.rows_empty && rows.iter().any(|s| s.pairs != 0));
        if any {
            for (i, of_band) in temp.iter_mut().enumerate() {
                if !wrote[i] {
                    of_band.fill(ChainSample::default());
                }
            }
        }
        ([rows, &temp[0], &temp[1], &temp[2]], any)
    }
}

/// Recover strong stripes only on lines that had a qualifying chain.
/// A map with a surviving edge has a coherent neighbour with a fine pixel.
impl EdgeCache {
    fn restore(&self, dir: Direction, index: usize, edges: &mut Vec<Edge>) -> Option<()> {
        let (a, b, rise) = self.spans[dir.index()][index]?;
        edges.clear();
        edges.extend(
            self.positions[a..b]
                .iter()
                .enumerate()
                .map(|(i, &at)| Edge {
                    at: usize::from(at),
                    rising: rise ^ (i % 2 != 0),
                    extreme: 0,
                }),
        );
        Some(())
    }
    pub(super) fn sparse_presence(
        &self,
        lines: &BoundLines,
        band: &Band,
        rule: super::frame_map::MapRule,
        raster: &mut Vec<[u16; 4]>,
        touched: &mut Vec<usize>,
    ) -> Option<bool> {
        if self.strong.len() > 384
            || !short_periods(band)
            || band.tile != 16
            || lines.width > 1920
            || lines.height > 1080
        {
            return None;
        }
        let width = lines.width;
        let height = lines.height;
        for p in touched.drain(..) {
            raster[p] = [0; 4];
        }
        raster.resize(width * height, [0; 4]);
        let mut edges = Vec::new();
        let mut samples = Vec::new();
        let mut ranges = Vec::new();
        for &(dir, i) in &self.strong {
            self.restore(dir, i, &mut edges)?;
            let line = lines.all[dir.index()][i];
            let limits = ChainLimits::new(dir, band);
            let mut end_before = 0;
            let mut pairs_before = 0;
            ranges.clear();
            regular_runs(&edges, limits, |start, end, cut| {
                let Some(c) = in_band(&edges, start, end, cut, limits) else {
                    return;
                };
                let start = if pairs_before >= c.pairs {
                    start.max(end_before)
                } else {
                    start
                };
                pairs_before = c.pairs;
                end_before = end;
                if c.pairs >= rule.strong_pairs {
                    for i in start..end {
                        ranges.push((
                            edges[i].at,
                            edges[i + 1].at,
                            c.period | (u16::from(edges[i].rising) << 14) | 32768,
                        ));
                    }
                }
            });
            for &(from, to, v) in &ranges {
                if touched.len() + to - from > 16384 {
                    return None;
                }
                for k in from..to {
                    let p = line.pixel(dir, width, k);
                    if raster[p] == [0; 4] {
                        touched.push(p);
                    }
                    raster[p][dir.index()] = v;
                }
            }
        }
        let mut uncertain = false;
        let tiles = super::frame_map::Tiles::new(band.tile, width, height);
        let candidates =
            super::frame_map::coherent_fine(tiles, width, height, raster, touched, rule);
        if !rule.checkerboards_exempt {
            return Some(!candidates.is_empty());
        }
        for (tried, index) in candidates.into_iter().enumerate() {
            if tried >= 3 {
                return None;
            }
            let x = index % tiles.columns * 16;
            let y = index / tiles.columns * 16;
            match self.sparse_tile(lines, band, (x, y), rule, &mut edges, &mut samples) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => uncertain = true,
            }
        }
        if uncertain { None } else { Some(false) }
    }

    fn sparse_tile(
        &self,
        lines: &BoundLines,
        band: &Band,
        (x, y): (usize, usize),
        rule: super::frame_map::MapRule,
        edges: &mut Vec<Edge>,
        samples: &mut Vec<ChainSample>,
    ) -> Option<bool> {
        let width = lines.width;
        let height = lines.height;
        let mut planes = std::array::from_fn(|_| vec![ChainSample::default(); 48 * 48]);
        for dir in DIRECTIONS {
            let (dx, dy) = dir.along();
            let x0 = x.saturating_sub(1);
            let y0 = y.saturating_sub(1);
            let x1 = (x + 17).min(width);
            let y1 = (y + 17).min(height);
            for iy in y0..y1 {
                for ix in x0..x1 {
                    if (dy == 0 || iy > y0)
                        && (dx == 0 || (dx > 0 && ix > x0) || (dx < 0 && ix + 1 < x1))
                    {
                        continue;
                    }
                    let i = match dir {
                        Direction::Rows => iy,
                        Direction::Columns => ix,
                        Direction::DownRight => {
                            if ix >= iy {
                                ix - iy
                            } else {
                                width + iy - ix - 1
                            }
                        }
                        Direction::DownLeft => ix + iy,
                    };
                    self.restore(dir, i, edges)?;
                    let line = lines.all[dir.index()][i];
                    let from = if dir == Direction::Rows {
                        ix
                    } else {
                        iy - line.row
                    };
                    let mut cx = ix;
                    let mut cy = iy;
                    let mut count = 0;
                    while cx >= x0 && cx < x1 && cy < y1 {
                        count += 1;
                        cx = cx.wrapping_add_signed(dx);
                        cy += dy.cast_unsigned();
                    }
                    samples.clear();
                    samples.resize(count, ChainSample::default());
                    let mut prev_pairs = 0;
                    let mut prev_end = 0;
                    let limits = ChainLimits::new(dir, band);
                    regular_runs(edges, limits, |start, end, cut| {
                        let Some(c) = in_band(edges, start, end, cut, limits) else {
                            return;
                        };
                        let start = if prev_pairs >= c.pairs {
                            start.max(prev_end)
                        } else {
                            start
                        };
                        prev_pairs = c.pairs;
                        prev_end = end;
                        for at in start..end {
                            for k in from.max(edges[at].at)..(from + count).min(edges[at + 1].at) {
                                samples[k - from] = ChainSample {
                                    pairs: c.pairs,
                                    period: c.period,
                                    flags: u8::from(edges[at].rising),
                                    ..ChainSample::default()
                                };
                            }
                        }
                    });
                    let p = (iy + 16 - y) * 48 + ix + 16 - x;
                    for (k, &sample) in samples.iter().enumerate() {
                        planes[dir.index()][p + k * dir.stride(48)] = sample;
                    }
                }
            }
        }

        Some(super::frame_map::keeps_middle_tile(&planes, 16, rule))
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
    fn reusing_dark_lines_matches_an_independent_scan() {
        use super::{Band, Chains};
        use crate::viewing_condition::ViewingCondition;

        let unbounded = CriticalDifference {
            darker_state_below_cd_m2: None,
            ..CRITICAL
        };
        let (width, height) = (257, 173);
        let bands = Bands::new(width);
        let band = Band::new(ViewingCondition::Default, 257, 173);
        let mut first = Chains::new(width, height);
        let mut fresh = Chains::new(width, height);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let mut one = Default::default();
        let mut two = Default::default();
        for (left, top) in [(0, 0), (10, 45), (127, 110), (208, 118)] {
            for direction in 0..4 {
                let plane: Vec<_> = (0..height * width)
                    .map(|p| {
                        let (x, y) = (p % width, p / width);
                        let step = [x, y, x + y, x + height - y][direction];
                        let high = (step / 3) % 2 != 0;
                        let patch = (left..left + 57).contains(&x) && (top..top + 59).contains(&y);
                        let base = if patch { 160 } else { 12 };
                        cd(base + 20 * u32::from(high))
                    })
                    .collect();
                for (earlier, later) in [(CRITICAL, unbounded), (unbounded, CRITICAL)] {
                    first.detailed(&plane, earlier, &band, &bands, &mut a, None);
                    let shared =
                        first.detailed(&plane, later, &band, &bands, &mut a, Some(cd(180)));
                    let independent = fresh.detailed(&plane, later, &band, &bands, &mut b, None);
                    assert_eq!(
                        shared.read(width, 0, height, 0, height, &mut one),
                        independent.read(width, 0, height, 0, height, &mut two),
                        "patch at {left},{top} in direction {direction}"
                    );
                }
            }
        }
    }

    #[test]
    fn cached_pattern_presence_agrees_with_complete_maps() {
        use super::{Band, Chains, covered_union};
        use crate::pattern::frame_map::{self, MapPixel, MapRule, Tiles};
        use crate::viewing_condition::ViewingCondition;

        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        assert_eq!(band.tile, 16);
        let mut cache: [super::EdgeCache; 2] = Default::default();
        let mut marks: [Vec<u64>; 2] = Default::default();
        let mut outcomes = [[false; 2]; 2];
        let mut raster = Vec::new();
        let mut touched = Vec::new();
        for (w, h) in [(80usize, 64usize), (95, 71), (113, 86)] {
            let bands = Bands::new(w);
            let mut chains = Chains::new(w, h);
            let mut out = vec![MapPixel::default(); w * h];
            let mut staged = Vec::new();
            let mut lines = None;
            let tiles = Tiles::new(band.tile, w, h);
            let bounds = vec![(0, cd(200)); tiles.count()];
            let mut seed = 1_111u32;
            for least in [2, 4, 6] {
                for iteration in 0..48 {
                    let step = 1 + (iteration % 6);
                    let pixels: Vec<_> = (0..w * h)
                        .map(|p| {
                            let x = p % w;
                            let y = p / w;
                            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                            let rank = match iteration / 6 {
                                0 => x / step,
                                1 => y / step,
                                2 => (x + y) / step,
                                3 => (w + y - x) / step,
                                4 => x / step + y / step,
                                5 => {
                                    usize::from(x < w / 2) * (x / step)
                                        + usize::from(y < h / 2) * (y / step)
                                }
                                6 => x / step + usize::from(seed.is_multiple_of(11)),
                                _ => (seed >> 24) as usize,
                            };
                            if rank.is_multiple_of(2) { 0 } else { cd(200) }
                        })
                        .collect();

                    let [result] = covered_union(
                        &pixels,
                        w,
                        [CRITICAL],
                        None,
                        &band,
                        least,
                        Some(&bounds),
                        &mut lines,
                        &mut marks,
                        &mut cache,
                        &|_| false,
                    );
                    // Empty coverage bypasses the cache. An inconclusive result falls back
                    // to the full scan, so compare only explicit presence decisions.
                    if result.0.covered == 0 {
                        continue;
                    }
                    for checkerboards_exempt in [true, false] {
                        let rule = MapRule {
                            strong_pairs: least,
                            finest: band.finest,
                            checkerboards_exempt,
                            dot_pitch: None,
                        };
                        let Some(measured) = cache[0].sparse_presence(
                            lines.as_ref().unwrap(),
                            &band,
                            rule,
                            &mut raster,
                            &mut touched,
                        ) else {
                            continue;
                        };
                        frame_map::build(
                            &mut chains,
                            |c, dir| c.scan(dir, &pixels, CRITICAL, &band, &bands, &mut staged),
                            tiles,
                            rule,
                            &bands,
                            &mut out,
                            &mut Vec::new(),
                        );
                        let expected = out.iter().any(|p| p.pairs != 0);
                        assert_eq!(
                            measured, expected,
                            "{w} by {h}, {least} pairs, case {iteration}, checkerboard exemption {checkerboards_exempt}"
                        );
                        outcomes[usize::from(checkerboards_exempt)][usize::from(measured)] = true;
                    }
                }
            }
        }
        assert_eq!(outcomes, [[true; 2]; 2]);
    }

    #[test]
    fn compact_peer_matches_full_maps_when_stripes_change_across_tile_boundaries() {
        use crate::pattern::Band;
        use crate::pattern::frame_map::{self, MapPixel, MapRule, Tiles};
        use crate::viewing_condition::ViewingCondition;

        let broad = CriticalDifference {
            darker_state_below_cd_m2: None,
            ..CRITICAL
        };
        let (width, height) = (96, 193);
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let tiles = Tiles::new(band.tile, width, height);
        let bands = Bands::new(width);
        let rule = MapRule {
            strong_pairs: 6,
            finest: band.finest,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        for threshold in [[CRITICAL, broad], [broad, CRITICAL]] {
            // Rows 30 to 33 meet only the uncapped threshold. The rows above
            // and below them agree under both rules.
            let plane: Vec<u32> = (0..width * height)
                .map(|pixel| {
                    let row = pixel / width;
                    let col = pixel % width;
                    let bright = (col / 3).is_multiple_of(2);
                    cd(if row >= 65 {
                        0
                    } else if bright {
                        200
                    } else if (30..34).contains(&row) {
                        170
                    } else {
                        40
                    })
                })
                .collect();
            let mut cache: [super::EdgeCache; 2] = Default::default();
            let mut lines = None;
            let blocks = vec![(0, cd(200)); tiles.count()];
            super::covered_union(
                &plane,
                width,
                threshold,
                Some(cd(160)),
                &band,
                6,
                Some(&blocks),
                &mut lines,
                &mut Default::default(),
                &mut cache,
                &|n| n > 0,
            );
            let lines = lines.unwrap();
            let (mut prior, mut compact) = (None, Default::default());
            // Force a cache miss too. Every missing edge list needs its own scan.
            cache[1].spans[Direction::Rows.index()][31] = None;
            let mut dirty = vec![false; tiles.count()];
            for (i, &critical) in threshold.iter().enumerate() {
                let reuse = (i == 1).then_some((&cache[0], dirty.as_mut_slice()));
                super::compact_planes(
                    &mut compact,
                    width,
                    &plane,
                    critical,
                    &band,
                    &cache[i],
                    &lines,
                    6,
                    reuse,
                );
                let (dropped, mapped, packed) = frame_map::compact_presence(
                    &compact,
                    tiles,
                    width,
                    rule,
                    &mut prior,
                    if i == 0 { &[] } else { &dirty },
                    i == 0,
                );
                let mut samples = Vec::new();
                let mut map = vec![MapPixel::default(); plane.len()];
                let expected = frame_map::build(
                    &mut super::Chains::new(width, height),
                    |chains, dir| chains.scan(dir, &plane, critical, &band, &bands, &mut samples),
                    tiles,
                    rule,
                    &bands,
                    &mut map,
                    &mut Vec::new(),
                );
                assert_eq!(dropped, expected);
                assert_eq!(mapped, map.iter().filter(|v| v.pairs > 0).count() as u64);
                for (index, pixel) in map.iter().enumerate() {
                    assert_eq!(
                        pixel.pairs > 0,
                        packed[index / 32] & (1 << (index % 32)) != 0
                    );
                }
            }
            assert!(dirty.contains(&true));
            assert!(dirty.contains(&false));
        }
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
                        find_edges_absolute(&line, change, max_dark, min_edges, None, &mut fast);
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
            .spans
            .iter()
            .enumerate()
            .filter_map(|(i, &(lo, hi))| (lo < hi).then_some(i))
            .collect();
        Bands::new(width).map(&mut frame, |first, of_band| {
            if !lines.read_band(staged, &edged_lines, width, first / width, of_band) {
                of_band.fill(ChainSample::default());
            }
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
                for (span, &line) in lines.spans.iter_mut().zip(&lines.lines) {
                    *span = (0, u32::try_from(line.length).expect("a small frame"));
                }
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
                    let saved = lines.spans[cleared];
                    lines.spans[cleared] = (0, 0);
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
                    lines.spans[cleared] = saved;
                }
            }
        }
    }

    #[test]
    fn rough_chain_segments_match_full_lane_finish() {
        use super::{Lane, LaneLimits, rough_chain_segments, write_chains, write_chains_span};
        use crate::pattern::Band;
        use crate::viewing_condition::ViewingCondition;

        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let limits = ChainLimits::new(Direction::Rows, &band);
        let lane_limits = LaneLimits::new(cd(20), cd(160), cd(160));

        // Build diverse lines: sparse stripes, multi-segment separated by flat gaps,
        // borderline 5-pair chains, and wide out-of-band bars mixed with valid stripes.
        let mut mixed = vec![0_u32; 40];
        for _ in 0..6 {
            mixed.extend(std::iter::repeat_n(cd(200), 6));
            mixed.extend(std::iter::repeat_n(0, 6));
        }
        mixed.extend(std::iter::repeat_n(cd(200), 220));
        mixed.extend(std::iter::repeat_n(0, 220));
        for _ in 0..5 {
            mixed.extend(std::iter::repeat_n(cd(180), 8));
            mixed.extend(std::iter::repeat_n(cd(10), 8));
        }
        mixed.extend(std::iter::repeat_n(0, 30));

        let cases = [
            stripes(10, 10, 10, 5),
            stripes(4, 5, 5, 8),
            stripes(80, 80, 80, 7),
            mixed,
        ];

        for line in &cases {
            let mut full_lane = Lane::default();
            let mut seg_lane = Lane::default();
            full_lane.reset();
            seg_lane.reset();
            let first = line[0].cast_signed();
            let (mut f_lo, mut f_hi) = (first, first);
            let (mut s_lo, mut s_hi) = (first, first);
            for (i, &v) in line.iter().enumerate().skip(1) {
                let s = v.cast_signed();
                full_lane.take(i, s, &mut f_lo, &mut f_hi, lane_limits);
                seg_lane.take(i, s, &mut s_lo, &mut s_hi, lane_limits);
            }
            let min_edges = 2 * usize::from(5_u8);
            let mut segments = Vec::new();
            let has_seg =
                rough_chain_segments(&seg_lane.edges, line.len(), limits, 5, &mut segments);

            full_lane.finish(line, 0, 1, line.len(), f_lo, f_hi, min_edges);
            let seg_res = if has_seg {
                seg_lane.finish_segments(line, 0, 1, line.len(), s_lo, s_hi, min_edges, &segments)
            } else {
                None
            };

            let mut full_out = vec![ChainSample::default(); line.len()];
            let mut seg_out = vec![ChainSample::default(); line.len()];
            if full_lane.edges.len() + 1 >= min_edges {
                write_chains(&full_lane.edges, limits, &mut full_out);
            }
            if seg_res.is_some() {
                write_chains_span(&seg_lane.edges, limits, 0, &mut seg_out);
            }
            assert_eq!(seg_out, full_out);
        }
    }
}
