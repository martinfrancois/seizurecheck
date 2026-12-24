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
    pub(super) fn stride(self, width: usize) -> usize {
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
pub(super) const SHORTEST_PERIOD_STEPS: usize = 2;

/// Two neighbouring periods are similar when they differ by at most one step or by at most this
/// share of the longer one: 3/8, the strictest value that keeps every negative test of the
/// pattern prototype passing (step 3 of the four-step procedure). See
/// `docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md`.
const REGULARITY_TOLERANCE: (usize, usize) = (3, 8);

/// The tolerance behind a chain's `even` flag: neighbouring periods within 1/8 of the longer
/// one. The flag is reported and changes no verdict.
const EVEN_TOLERANCE: (usize, usize) = (1, 8);

/// The distance to an end of a stripe that is this many samples away or farther: a distance
/// takes two bytes, so a sample that far from an end does not know where the end is. On a line
/// shorter than 65,536 samples every end of a stripe is in reach. With one byte a still stripe
/// more than 510 pixels wide read as changing, see
/// `docs/adr/0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md`. The motion stage
/// counts a pixel with both ends out of reach as changing, an interpretation that
/// `docs/adr/0167-a-tile-is-changing-when-the-edges-of-its-neighbourhood-turn.md` records.
pub(crate) const OUT_OF_REACH: u16 = u16::MAX;

/// `distance` samples along a line as a signed count of steps.
pub(crate) fn steps(distance: u16) -> isize {
    isize::try_from(distance).expect("a distance along a line fits isize")
}

/// The longest mean period a chain holds, in 1/16 pixel: 20 bits, just under 65,536 pixels, the
/// reach of [`OUT_OF_REACH`]. A sample keeps the low 16 bits in a field of their own and the
/// high 4 in the top of its flags, so that it stays 8 bytes, see
/// `docs/adr/0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md`.
pub(crate) const LONGEST_CHAIN_PERIOD: u32 = (1 << 20) - 1;

/// The bits of a sample's flags that hold bits 16 to 19 of its chain's period.
pub(crate) const PERIOD_HIGH_BITS: u8 = 0b1111_0000;

/// `period`, at most [`LONGEST_CHAIN_PERIOD`], as its low 16 bits and its high 4 bits in the
/// place of [`PERIOD_HIGH_BITS`].
pub(crate) fn split_period(period: u32) -> (u16, u8) {
    let period = period.min(LONGEST_CHAIN_PERIOD);
    let low = u16::try_from(period & 0xffff).expect("16 bits");
    let high = u8::try_from((period >> 16) << 4).expect("4 bits in the top of a byte");
    (low, high)
}

/// The period that [`split_period`] split into `low` and the [`PERIOD_HIGH_BITS`] of `flags`.
pub(crate) fn joined_period(low: u16, flags: u8) -> u32 {
    (u32::from(flags & PERIOD_HIGH_BITS) << 12) | u32::from(low)
}

/// What a chain writes to one sample of its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChainSample {
    /// The stripe pairs of the chain, at most 255. 0 where no chain was kept.
    pub(crate) pairs: u8,
    /// Bit 0: the sample's stripe is light. Bit 1: the chain is even. Bits 4 to 7: bits 16 to
    /// 19 of the chain's period.
    flags: u8,
    /// The distance to the first sample of the sample's stripe, at most [`OUT_OF_REACH`].
    pub(crate) to_start: u16,
    /// The distance to the last sample of the sample's stripe, at most [`OUT_OF_REACH`].
    pub(crate) to_end: u16,
    /// The low 16 bits of the chain's mean period, see [`Self::period`].
    period_low: u16,
}

const LIGHT: u8 = 1;
const EVEN: u8 = 2;

impl ChainSample {
    /// A sample of a chain of `pairs` pairs with a mean period of `period`, `to_start` and
    /// `to_end` from the ends of its stripe, with the light and even bits of `flags`.
    pub(crate) fn new(pairs: u8, flags: u8, to_start: u16, to_end: u16, period: u32) -> Self {
        let (period_low, high) = split_period(period);
        Self {
            pairs,
            flags: (flags & !PERIOD_HIGH_BITS) | high,
            to_start,
            to_end,
            period_low,
        }
    }

    /// The chain's mean period in 1/16 pixel, rounded down, at most [`LONGEST_CHAIN_PERIOD`].
    pub(crate) fn period(self) -> u32 {
        joined_period(self.period_low, self.flags)
    }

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
        Self::new(
            pairs,
            if light { LIGHT } else { 0 },
            0,
            0,
            u32::from(period),
        )
    }
}

/// Whether two periods differ by at most one step or by at most `numerator / denominator` of
/// the longer one.
pub(super) fn within(a: usize, b: usize, (numerator, denominator): (usize, usize)) -> bool {
    let difference = a.abs_diff(b);
    difference <= 1 || denominator * difference <= numerator * a.max(b)
}

/// An edge: sample `at` is the first of a new stripe, light after a rising edge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Edge {
    pub(super) at: usize,
    pub(super) rising: bool,
    /// The extreme of the stripe that starts at this edge: its lightest sample when it is
    /// light, its darkest when it is dark. The edge one past the last sample starts no stripe
    /// and holds 0, which nothing reads.
    pub(super) extreme: u32,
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
    if count >= 3 {
        move_to_the_middle_range(samples, edges, 1, count - 1);
    }
}

fn move_to_the_middle_range(samples: &[u32], edges: &mut [Edge], from: usize, to_excl: usize) {
    for index in from..to_excl {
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
pub(super) fn absolute_only(critical: CriticalDifference) -> Option<(u32, u32)> {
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
fn find_edges_absolute(
    samples: &[u32],
    change: u32,
    max_dark: u32,
    min_edges: usize,
    row_blocks: Option<&[(u32, u32)]>,
    edges: &mut Vec<Edge>,
) -> (u32, bool) {
    let (line_max, has_plateau, _) =
        find_edges_absolute_raw(samples, change, max_dark, u32::MAX, row_blocks, edges);
    if edges.len() <= 1 || edges.len() + 1 < min_edges {
        edges.clear();
        return (line_max, has_plateau);
    }
    edges[0].rising = !edges[1].rising;
    let last = edges[edges.len() - 1].rising;
    edges.push(Edge {
        at: samples.len(),
        rising: !last,
        extreme: 0,
    });
    move_to_the_middle(samples, edges);
    (line_max, has_plateau)
}

/// Unrefined absolute-only edge finder (before [`move_to_the_middle`] and final frame edge).
/// Also tracks `agrees`: `true` iff every crossing had its dark extreme `<= peer_max_dark`,
/// proving the exact same edges occur under `(change, peer_max_dark)`.
#[expect(
    clippy::too_many_lines,
    reason = "per-line edge state machine: the first-edge search and the light- and dark-stripe loops hand the stripe's extremes and position from one to the next"
)]
pub(super) fn find_edges_absolute_raw(
    samples: &[u32],
    change: u32,
    max_dark: u32,
    peer_max_dark: u32,
    row_blocks: Option<&[(u32, u32)]>,
    edges: &mut Vec<Edge>,
) -> (u32, bool, bool) {
    edges.clear();
    let Some((&first, _)) = samples.split_first() else {
        return (0, false, true);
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
    let mut agrees = true;

    // State 0: find the first qualifying edge, skipping 16-pixel blocks/chunks whose min/max
    // envelope cannot cross either threshold.
    'state0: {
        while at < len {
            let stop = if let Some(blocks) = row_blocks {
                let b = at / BAND_ROWS;
                let b_end = ((b + 1) * BAND_ROWS).min(len);
                let (bmin, bmax) = blocks[b];
                if bmin >= lowest
                    && bmax <= highest
                    && bmax < rise_from_low
                    && bmin >= fall_from_high
                {
                    at = b_end;
                    continue;
                }
                if at.is_multiple_of(BAND_ROWS) && at + 16 <= len {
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
                    at + 16
                } else {
                    b_end
                }
            } else if at + 16 <= len {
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
                at + 16
            } else {
                len
            };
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
                    agrees &= lowest <= peer_max_dark;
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
                    agrees &= value <= peer_max_dark;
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
    }
    if state == 0 {
        line_max = highest;
    }

    // Hoisted alternating light-stripe (state 1) and dark-stripe (state 2) loops with
    // block-aligned envelope skips and 16-pixel SIMD min/max fast skips.
    while at < len {
        if state == 1 {
            'state1: {
                while at < len {
                    let stop = if let Some(blocks) = row_blocks {
                        let b = at / BAND_ROWS;
                        let b_end = ((b + 1) * BAND_ROWS).min(len);
                        let (bmin, bmax) = blocks[b];
                        if bmin >= bound && bmax <= extreme {
                            at = b_end;
                            continue;
                        }
                        if at.is_multiple_of(BAND_ROWS) && at + 16 <= len {
                            let (cmin, cmax) = chunk_min_max(&samples[at..at + 16]);
                            let new_ext = extreme.max(cmax);
                            let new_bound = fall_excl(new_ext);
                            if cmin >= new_bound {
                                extreme = new_ext;
                                bound = new_bound;
                                at += 16;
                                continue;
                            }
                            at + 16
                        } else {
                            b_end
                        }
                    } else if at + 16 <= len {
                        let (cmin, cmax) = chunk_min_max(&samples[at..at + 16]);
                        let new_ext = extreme.max(cmax);
                        let new_bound = fall_excl(new_ext);
                        if cmin >= new_bound {
                            extreme = new_ext;
                            bound = new_bound;
                            at += 16;
                            continue;
                        }
                        at + 16
                    } else {
                        len
                    };
                    while at < stop {
                        let value = samples[at];
                        if value < bound {
                            agrees &= value <= peer_max_dark;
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
            }
        } else {
            'state2: {
                while at < len {
                    let stop = if let Some(blocks) = row_blocks {
                        let b = at / BAND_ROWS;
                        let b_end = ((b + 1) * BAND_ROWS).min(len);
                        let (bmin, bmax) = blocks[b];
                        if bmax < bound && bmin >= extreme {
                            line_max = line_max.max(bmax);
                            at = b_end;
                            continue;
                        }
                        if at.is_multiple_of(BAND_ROWS) && at + 16 <= len {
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
                            at + 16
                        } else {
                            b_end
                        }
                    } else if at + 16 <= len {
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
                        at + 16
                    } else {
                        len
                    };
                    while at < stop {
                        let value = samples[at];
                        if value >= bound && (value != u32::MAX || extreme <= max_dark_eff) {
                            agrees &= extreme <= peer_max_dark;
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
    (line_max, has_plateau_candidate, agrees)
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
    if edges.len() <= 1 || edges.len() + 1 < min_edges {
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
pub(super) struct ChainLimits {
    /// One step along the line in 1/256 pixel.
    pub(super) step: u64,
    /// The longest period in steps.
    pub(super) longest: usize,
    /// The longest mean period of a chain, in 1/256 pixel.
    pub(super) coarsest: u64,
}

impl ChainLimits {
    pub(super) fn new(direction: Direction, band: &Band) -> Self {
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
pub(super) fn regular_runs(
    edges: &[Edge],
    limits: ChainLimits,
    visit: impl FnMut(usize, usize, [bool; 2]),
) {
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
pub(super) struct Chain {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) pairs: u8,
    pub(super) period: u32,
}

pub(super) fn in_band(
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
        u32::try_from(twice_span / ((PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * intervals))
            .map_or(LONGEST_CHAIN_PERIOD, |period| {
                period.min(LONGEST_CHAIN_PERIOD)
            });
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
                out[from + offset] = ChainSample::new(
                    pairs,
                    flags,
                    u16::try_from(offset).unwrap_or(OUT_OF_REACH),
                    u16::try_from(to - 1 - from - offset).unwrap_or(OUT_OF_REACH),
                    period,
                );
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
                out[base + (from + offset) * stride] = ChainSample::new(
                    pairs,
                    flags,
                    u16::try_from(offset).unwrap_or(OUT_OF_REACH),
                    u16::try_from(to - 1 - from - offset).unwrap_or(OUT_OF_REACH),
                    period,
                );
            }
        }
    });
    wrote
}

/// Marks bits `[from..to)` in `bits`.
pub(crate) fn mark_bit_range(bits: &mut [u64], from: usize, to: usize) {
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
pub(super) struct DiagonalSpan {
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
pub(super) fn diag_group_edge_ub(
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent stage validity and pruning flags on reusable scan cache"
)]
pub(crate) struct BoundLines {
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) all: [Vec<Line>; 4],
    /// Per group of [`BAND_ROWS`] lines of each direction, the block rows its diagonals cross;
    /// empty for rows and columns.
    pub(super) spans: [Vec<Vec<DiagonalSpan>>; 4],
    /// Reusable row-major scan buffers for sequential column and diagonal edge detection.
    rm_fast: super::scan_fast::FastRowMajorScratch,
    /// Reusable L1D-strip `i16` quantized row-major scan buffers for SDR frames.
    rm_q: super::scan_q::FastRowMajorQ,
    /// Tiles for which Stage 0 `compact_planes` wrote DR/DL weak runs (`fine > 0 && 2*rc >= strong`).
    diag_fine_mask: Vec<u64>,
    /// Tiles for which Stage 0 `compact_planes` wrote Rows/Cols weak runs when coherent-only
    /// weak-chain pruning was active (`coherent(t)` or 8-neighbor of a coherent fine tile).
    rc_weak_mask: Vec<u64>,
    /// Whether Stage 0 `compact_planes` pruned incoherent non-edge tiles from weak passes.
    stage0_rc_pruned: bool,
    /// Upper bound on Stage 0's total fine pixel count when `stage0_rc_pruned` is true.
    stage0_total_fine: u64,
    /// Whether Stage 0 `compact_planes` wrote full `All` (strong + weak) on all 4 directions.
    stage0_all4: bool,
    /// Per-line `[lo, hi)` written pixel span from Stage 0 `compact_planes` (empty when `lo >= hi`),
    /// used by Stage 1 to clip `updated` vs `out` diffs strictly to touched regions.
    s0_span: [Vec<(u32, u32)>; 4],
    /// Whether `s0_span` holds exact written spans for the current `output` compact planes.
    s0_span_valid: bool,
    /// Flat per-direction pools of strong runs (`pairs >= strong_runs_least`) recorded during
    /// `compact_planes` so `emit_surviving_map_into` and `rm_q_collect_diff_tiles` read
    /// already-refined `EdgeQ`s directly without `finish_unrefined_q` or `regular_runs`.
    pub(super) strong_runs: [Vec<super::scan_q::RecordedStrongRun>; 4],
    /// Per-line `(offset, count)` into `strong_runs[di]`.
    /// `offset == u32::MAX` means `line_index` has not been pushed to `active_strong_lines[di]`;
    /// `count == 0` means zero strong runs; `count == u16::MAX` means legacy fallback for this line.
    pub(super) line_strong_range: [Vec<(u32, u16)>; 4],
    /// Compact list of `line_index`es that received at least one strong run (or fallback marker).
    pub(super) active_strong_lines: [Vec<u32>; 4],
    /// Caller opt-in: record strong runs during `compact_planes` (used by Replay
    /// `emit_surviving_map_into` / `rm_q_collect_diff_tiles`; disabled in Pass-1 `bounds.rs`).
    pub(super) record_strong_runs: bool,
    /// Whether `strong_runs` / `line_strong_range` match the current `compact_planes` output.
    pub(super) strong_runs_valid: bool,
    pub(super) strong_runs_least: u8,
    pub(super) strong_runs_band: Option<Band>,
    pub(super) strong_runs_mode: (i32, i32, bool),
    /// Stage-0 snapshot of `line_strong_range` preserved across Stage 1 for `rm_q_collect_diff_tiles`.
    pub(super) s0_line_strong_range: [Vec<(u32, u16)>; 4],
    pub(super) s0_strong_runs_valid: bool,
    pub(super) s0_strong_runs_mode: (i32, i32, bool),
    /// Whether `rm_q` was populated for the current frame and remains valid for pair-identity checks
    /// (cleared on `invalidate_rm_q` and at the start of `covered_union`, NOT cleared when
    /// `compact_planes` clears `valid_plane_ptr` at Stage 1 end).
    pair_identical_valid: bool,
    /// Reusable tile upper-bound scratch buffers for `#3B` pre-probe and `tile_mode_active`
    /// coherence checks (zeroed only on touched tiles when `tile_side == 16`).
    tile_ub: [Vec<u16>; 2],
    /// Reusable 256-bit per-tile pixel-union masks (`[u64; 4]` = 4 rows/word for `tile_side == 16`)
    /// eliminating multi-direction overlap and `d % 3 == 0/1` diagonal double-counting.
    tile_masks: [Vec<[u64; 4]>; 2],
    /// Touched tile indices for O(touched) popcnt + O(touched) cleanup of `tile_masks` / `tile_ub`.
    tile_touched: [Vec<u32>; 2],
}

impl BoundLines {
    pub(super) fn invalidate_rm_q(&mut self) {
        self.rm_q.valid_plane_ptr = 0;
        self.rm_q.half_read_groups.iter_mut().for_each(Vec::clear);
        self.pair_identical_valid = false;
        self.diag_fine_mask.clear();
        self.rc_weak_mask.clear();
        self.stage0_rc_pruned = false;
        self.stage0_total_fine = 0;
        self.stage0_all4 = false;
        self.s0_span_valid = false;
        self.record_strong_runs = false;
        self.strong_runs_valid = false;
        self.s0_strong_runs_valid = false;
    }

    /// Returns `true` iff `rm_q` was populated with a valid peer pair (`valid_has_peer`),
    /// zero lines diverged between wide and peer (`peer_used == 0`), and no scanned lane
    /// in any valid group had `ambig == true`.
    pub(super) fn rm_q_pair_identical(&self) -> bool {
        if (!self.pair_identical_valid && self.rm_q.valid_plane_ptr == 0)
            || !self.rm_q.valid_has_peer
            || self.rm_q.peer_used != 0
        {
            return false;
        }
        let width = self.width;
        let height = self.height;
        for dir in DIRECTIONS {
            let di = dir.index();
            let gcount = self.all[di].len().div_ceil(BAND_ROWS);
            if self.rm_q.valid_groups[di].len() < gcount {
                return false;
            }
            for gi in 0..gcount {
                if !self.rm_q.valid_groups[di][gi] {
                    continue;
                }
                let gs = gi * BAND_ROWS;
                let ge = (gs + BAND_ROWS).min(self.all[di].len());
                for line_index in gs..ge {
                    let slot = match dir {
                        Direction::Rows | Direction::Columns | Direction::DownLeft => line_index,
                        Direction::DownRight => {
                            if line_index < width {
                                height - 1 + line_index
                            } else {
                                height - 2 - (line_index - width)
                            }
                        }
                    };
                    let ambig = match dir {
                        Direction::Rows => self.rm_q.row_lanes[slot].ambig,
                        Direction::Columns => self.rm_q.col_lanes[slot].ambig,
                        Direction::DownRight => self.rm_q.dr_lanes[slot].ambig,
                        Direction::DownLeft => self.rm_q.dl_lanes[slot].ambig,
                    };
                    if ambig {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Returns `true` iff `rm_q` was populated with a valid peer pair (`valid_has_peer`),
    /// no scanned lane in any valid group had `ambig == true`, and every lane whose peer
    /// diverged (`peer_idx != u32::MAX`) either has `< min_edges` total edges on both wide
    /// and peer (so neither can emit any chain) or has bit-identical `EdgeQ`s and final bounds.
    #[inline(never)]
    pub(super) fn rm_q_pair_effective_identical(&self, min_edges: usize) -> bool {
        if (!self.pair_identical_valid && self.rm_q.valid_plane_ptr == 0)
            || !self.rm_q.valid_has_peer
        {
            return false;
        }
        let check_peers = self.rm_q.peer_used != 0;
        let width = self.width;
        let height = self.height;
        for dir in DIRECTIONS {
            let di = dir.index();
            let gcount = self.all[di].len().div_ceil(BAND_ROWS);
            if self.rm_q.valid_groups[di].len() < gcount {
                return false;
            }
            for gi in 0..gcount {
                if !self.rm_q.valid_groups[di][gi] {
                    continue;
                }
                let gs = gi * BAND_ROWS;
                let ge = (gs + BAND_ROWS).min(self.all[di].len());
                for line_index in gs..ge {
                    let slot = match dir {
                        Direction::Rows | Direction::Columns | Direction::DownLeft => line_index,
                        Direction::DownRight => {
                            if line_index < width {
                                height - 1 + line_index
                            } else {
                                height - 2 - (line_index - width)
                            }
                        }
                    };
                    let (lane_q, l_lo, l_hi) = match dir {
                        Direction::Rows => (
                            &self.rm_q.row_lanes[slot],
                            self.rm_q.row_lo[slot],
                            self.rm_q.row_hi[slot],
                        ),
                        Direction::Columns => (
                            &self.rm_q.col_lanes[slot],
                            self.rm_q.col_lo[slot],
                            self.rm_q.col_hi[slot],
                        ),
                        Direction::DownRight => (
                            &self.rm_q.dr_lanes[slot],
                            self.rm_q.dr_lo[slot],
                            self.rm_q.dr_hi[slot],
                        ),
                        Direction::DownLeft => (
                            &self.rm_q.dl_lanes[slot],
                            self.rm_q.dl_lo[slot],
                            self.rm_q.dl_hi[slot],
                        ),
                    };
                    if lane_q.ambig {
                        return false;
                    }
                    if check_peers && lane_q.peer_idx != u32::MAX {
                        let line_len = self.all[di][line_index].length;
                        let w_edges = &lane_q.edges;
                        let p_edges = &self.rm_q.peer_pool[lane_q.peer_idx as usize].edges;
                        let w_raw = if w_edges.last().is_some_and(|e| e.at() == line_len) {
                            w_edges.len() - 1
                        } else {
                            w_edges.len()
                        };
                        let p_raw = if p_edges.last().is_some_and(|e| e.at() == line_len) {
                            p_edges.len() - 1
                        } else {
                            p_edges.len()
                        };
                        if w_raw + 1 < min_edges && p_raw + 1 < min_edges {
                            continue;
                        }
                        let (wl, wh, pl, ph) =
                            lane_q.final_bounds(l_lo, l_hi, &self.rm_q.peer_pool);
                        if w_edges.as_slice() != p_edges.as_slice() || wl != pl || wh != ph {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// Returns `true` iff Stage 1 `compact_planes` is provably bit-identical to Stage 0 on every
    /// pixel that `compact_presence` can read:
    /// - `rm_q` was populated with a valid peer pair (`valid_has_peer`),
    /// - no scanned lane in any valid group had `ambig == true`,
    /// - when `require_valid_on_weak_mask` is true (`!crit_b_subset_of_a`), no unscanned group
    ///   (`!valid_groups[di][gi]`) intersects Stage 0's weak tile mask,
    /// - of a group whose sampled lines were known to hold no whole pattern (`half_read_groups`),
    ///   the lines between them pass the test below too. They can hold a pattern that only one of
    ///   the two rule sets sees,
    /// - every diverged lane (`peer_idx != u32::MAX`) either has bit-identical `EdgeQ`s and final
    ///   bounds, or emits zero strong runs on BOTH wide and peer (`raw + 1 < 2 * least` or
    ///   `valid_least == least && probed == 1`) AND cannot affect any weak tile read by
    ///   `compact_presence` (`!checkerboards_exempt`, `!any_fine`, `< 2 * LEAST_PAIRS` edges on
    ///   both rules, or disjoint from Stage 0's weak mask for `dir`).
    ///
    /// It passes over a group of rows that nobody read. A caller that takes over a result must ask
    /// [`Self::any_unread_row_group`] as well.
    #[inline(never)]
    #[expect(
        clippy::too_many_lines,
        reason = "compact_planes Stage-0/Stage-1 pair equivalence check over rm_q lanes and tile masks"
    )]
    pub(super) fn rm_q_pair_compact_identical(
        &self,
        least: u8,
        checkerboards_exempt: bool,
        any_fine: bool,
        tile_side: usize,
        fine_tile_mask: &[u64],
        require_valid_on_weak_mask: bool,
    ) -> bool {
        if (!self.pair_identical_valid && self.rm_q.valid_plane_ptr == 0)
            || !self.rm_q.valid_has_peer
            || tile_side == 0
        {
            return false;
        }
        let check_peers = self.rm_q.peer_used != 0;
        let width = self.width;
        let height = self.height;
        let tile_cols = width.div_ceil(tile_side);
        let tile_rows = height.div_ceil(tile_side);
        let tile_words = (tile_cols * tile_rows).div_ceil(64);
        let min_strong_edges = 2 * usize::from(least);
        let min_weak_edges = (2 * LEAST_PAIRS).min(min_strong_edges);
        let trust_probed = self.rm_q.valid_least == least;
        let need_weak = checkerboards_exempt && any_fine && usize::from(least) > LEAST_PAIRS;
        let (rc_mask, diag_mask): (&[u64], &[u64]) = if !need_weak {
            (&[], &[])
        } else if self.stage0_all4 {
            if fine_tile_mask.len() < tile_words {
                return false;
            }
            (fine_tile_mask, fine_tile_mask)
        } else {
            let rc: &[u64] = if self.stage0_rc_pruned {
                &self.rc_weak_mask
            } else {
                if fine_tile_mask.len() < tile_words {
                    return false;
                }
                fine_tile_mask
            };
            if (!rc.is_empty() && rc.len() < tile_words)
                || (!self.diag_fine_mask.is_empty() && self.diag_fine_mask.len() < tile_words)
            {
                return false;
            }
            (rc, &self.diag_fine_mask)
        };
        let line_hits_tile_mask = |dir: Direction, line: Line, mask: &[u64]| -> bool {
            if mask.is_empty() {
                return false;
            }
            match dir {
                Direction::Rows => {
                    let base = (line.row / tile_side) * tile_cols;
                    (0..tile_cols).any(|tx| tile_mask_bit(mask, base + tx))
                }
                Direction::Columns => {
                    let tx = line.column / tile_side;
                    (0..tile_rows).any(|ty| tile_mask_bit(mask, ty * tile_cols + tx))
                }
                Direction::DownRight => {
                    let max_c = width - 1;
                    let max_r = height - 1;
                    let mut p0 = 0_usize;
                    while p0 < line.length {
                        let p1 = (p0 + tile_side).min(line.length) - 1;
                        let ty0 = (line.row + p0) / tile_side;
                        let ty1 = (line.row + p1).min(max_r) / tile_side;
                        // Expand ±1 px horizontally because `frame_map::near` inspects `col ± 1`.
                        let tx0 = (line.column + p0).saturating_sub(1) / tile_side;
                        let tx1 = (line.column + p1 + 1).min(max_c) / tile_side;
                        for ty in ty0..=ty1 {
                            let rb = ty * tile_cols;
                            for tx in tx0..=tx1 {
                                if tile_mask_bit(mask, rb + tx) {
                                    return true;
                                }
                            }
                        }
                        p0 += tile_side;
                    }
                    false
                }
                Direction::DownLeft => {
                    let max_c = width - 1;
                    let max_r = height - 1;
                    let mut p0 = 0_usize;
                    while p0 < line.length {
                        let p1 = (p0 + tile_side).min(line.length) - 1;
                        let ty0 = (line.row + p0) / tile_side;
                        let ty1 = (line.row + p1).min(max_r) / tile_side;
                        let tx0 = (line.column - p1).saturating_sub(1) / tile_side;
                        let tx1 = (line.column - p0 + 1).min(max_c) / tile_side;
                        for ty in ty0..=ty1 {
                            let rb = ty * tile_cols;
                            for tx in tx0..=tx1 {
                                if tile_mask_bit(mask, rb + tx) {
                                    return true;
                                }
                            }
                        }
                        p0 += tile_side;
                    }
                    false
                }
            }
        };
        for dir in DIRECTIONS {
            let di = dir.index();
            let gcount = self.all[di].len().div_ceil(BAND_ROWS);
            if self.rm_q.valid_groups[di].len() < gcount {
                return false;
            }
            let dir_mask = if di < 2 { rc_mask } else { diag_mask };
            let dir_mask_has_any = need_weak && dir_mask.iter().any(|&w| w != 0);
            for gi in 0..gcount {
                let gs = gi * BAND_ROWS;
                let ge = (gs + BAND_ROWS).min(self.all[di].len());
                let valid = self.rm_q.valid_groups[di][gi];
                if !valid {
                    if require_valid_on_weak_mask
                        && dir_mask_has_any
                        && self.all[di][gs..ge]
                            .iter()
                            .any(|&line| line_hits_tile_mask(dir, line, dir_mask))
                    {
                        return false;
                    }
                    if !self.rm_q.half_read_groups[di]
                        .get(gi)
                        .is_some_and(|&read| read)
                    {
                        continue;
                    }
                }
                for line_index in gs..ge {
                    // The sampled lines of a half read group hold no whole pattern for either rule
                    // set, and their lanes are of an earlier frame. The lines between them were read.
                    if !valid && is_sampled_line(dir, line_index, width, height) {
                        continue;
                    }
                    let slot = match dir {
                        Direction::Rows | Direction::Columns | Direction::DownLeft => line_index,
                        Direction::DownRight => {
                            if line_index < width {
                                height - 1 + line_index
                            } else {
                                height - 2 - (line_index - width)
                            }
                        }
                    };
                    let (lane_q, l_lo, l_hi) = match dir {
                        Direction::Rows => (
                            &self.rm_q.row_lanes[slot],
                            self.rm_q.row_lo[slot],
                            self.rm_q.row_hi[slot],
                        ),
                        Direction::Columns => (
                            &self.rm_q.col_lanes[slot],
                            self.rm_q.col_lo[slot],
                            self.rm_q.col_hi[slot],
                        ),
                        Direction::DownRight => (
                            &self.rm_q.dr_lanes[slot],
                            self.rm_q.dr_lo[slot],
                            self.rm_q.dr_hi[slot],
                        ),
                        Direction::DownLeft => (
                            &self.rm_q.dl_lanes[slot],
                            self.rm_q.dl_lo[slot],
                            self.rm_q.dl_hi[slot],
                        ),
                    };
                    if lane_q.ambig {
                        return false;
                    }
                    if check_peers && lane_q.peer_idx != u32::MAX {
                        let line = self.all[di][line_index];
                        let line_len = line.length;
                        let w_edges = &lane_q.edges;
                        let p_edges = &self.rm_q.peer_pool[lane_q.peer_idx as usize].edges;
                        let w_raw = if w_edges.last().is_some_and(|e| e.at() == line_len) {
                            w_edges.len() - 1
                        } else {
                            w_edges.len()
                        };
                        let p_raw = if p_edges.last().is_some_and(|e| e.at() == line_len) {
                            p_edges.len() - 1
                        } else {
                            p_edges.len()
                        };
                        if w_raw + 1 < min_weak_edges && p_raw + 1 < min_weak_edges {
                            continue;
                        }
                        let w_no_strong = w_raw + 1 < min_strong_edges
                            || (trust_probed && lane_q.wide_probed() == 1);
                        let p_no_strong = p_raw + 1 < min_strong_edges
                            || (trust_probed && lane_q.peer_probed() == 1);
                        if w_no_strong
                            && p_no_strong
                            && (!dir_mask_has_any || !line_hits_tile_mask(dir, line, dir_mask))
                        {
                            continue;
                        }
                        let (wl, wh, pl, ph) =
                            lane_q.final_bounds(l_lo, l_hi, &self.rm_q.peer_pool);
                        if w_edges.as_slice() != p_edges.as_slice() || wl != pl || wh != ph {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// Whether a group of 16 rows that `rm_q` does not hold satisfies `may_hold_a_pattern`.
    pub(super) fn any_unread_row_group(&self, may_hold_a_pattern: impl Fn(usize) -> bool) -> bool {
        let groups = &self.rm_q.valid_groups[0];
        (0..groups.len()).any(|group| !groups[group] && may_hold_a_pattern(group))
    }

    pub(super) fn new(width: usize, height: usize) -> Self {
        let all: [Vec<Line>; 4] =
            DIRECTIONS.map(|direction| lines(direction, width, height).collect());
        let spans = DIRECTIONS.map(|direction| match direction {
            Direction::Rows | Direction::Columns => Vec::new(),
            Direction::DownRight | Direction::DownLeft => all[direction.index()]
                .chunks(BAND_ROWS)
                .map(|group| diagonal_spans(direction, group, width, height))
                .collect(),
        });
        let s0_span = std::array::from_fn(|di| vec![(u32::MAX, 0_u32); all[di].len()]);
        let line_strong_range = std::array::from_fn(|di| vec![(u32::MAX, 0_u16); all[di].len()]);
        let s0_line_strong_range = std::array::from_fn(|di| vec![(u32::MAX, 0_u16); all[di].len()]);
        Self {
            width,
            height,
            all,
            spans,
            rm_fast: super::scan_fast::FastRowMajorScratch::default(),
            rm_q: super::scan_q::FastRowMajorQ::default(),
            diag_fine_mask: Vec::new(),
            rc_weak_mask: Vec::new(),
            stage0_rc_pruned: false,
            stage0_total_fine: 0,
            stage0_all4: false,
            s0_span,
            s0_span_valid: false,
            strong_runs: Default::default(),
            line_strong_range,
            active_strong_lines: Default::default(),
            record_strong_runs: false,
            strong_runs_valid: false,
            strong_runs_least: 0,
            strong_runs_band: None,
            strong_runs_mode: (0, 0, false),
            s0_line_strong_range,
            s0_strong_runs_valid: false,
            s0_strong_runs_mode: (0, 0, false),
            pair_identical_valid: false,
            tile_ub: [Vec::new(), Vec::new()],
            tile_masks: [Vec::new(), Vec::new()],
            tile_touched: [Vec::new(), Vec::new()],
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
    pub(super) skipped_candidates: bool,
    /// True when `covered` is an exact unsampled upper bound over 100% of all 4 scan
    /// directions (zero line subsampling and zero sampled-group skips), certifying
    /// `!exceeds(dropped.either)` even on a `was_sampled == true` job.
    pub(super) unsampled_exact: bool,
}

/// Per-direction group skip masks derived from temporal pixel invariance
/// (`last_group_changed <= last_clean`).
#[derive(Clone, Debug)]
pub(crate) struct GroupSkipMasks {
    /// Groups proven clean across ALL lines of the group (zero strong runs, and for Rows zero
    /// plateau risk); safe to skip in both full and sampled passes.
    pub(crate) full: [Vec<bool>; 4],
    /// Groups proven clean across SAMPLED lines (superset of `full`); safe to skip in the
    /// sampled pre-pass only.
    pub(crate) sampled: [Vec<bool>; 4],
    /// Per-stage cached sampled strong-pixel totals (`Some(0)` == sampled-clean, `Some(spx > 0)`
    /// == exact sampled strong px when unchanged); length 1 for Single, 2 for Pair.
    pub(crate) sampled_spx: Vec<[Vec<Option<u32>>; 4]>,
    /// Row groups proven free of any row plateau run for all stages in the plan.
    pub(crate) no_row_plateau: Vec<bool>,
}

/// Compact bitset for clean group flags: inline `[u64; 4]` for `<= 256` groups (zero heap
/// allocations up to >1080p), with a heap `Vec<u64>` fallback for larger resolutions (e.g. 4K diagonals).
#[derive(Clone, Debug)]
pub(crate) enum CleanBitset {
    Inline([u64; 4]),
    Heap(Vec<u64>),
}

impl Default for CleanBitset {
    #[inline]
    fn default() -> Self {
        Self::Inline([0; 4])
    }
}

impl CleanBitset {
    #[inline]
    pub(crate) fn new(len: usize) -> Self {
        if len <= 256 {
            Self::Inline([0; 4])
        } else {
            Self::Heap(vec![0_u64; len.div_ceil(64)])
        }
    }

    #[inline]
    pub(crate) fn all_ones(len: usize) -> Self {
        let mut bs = Self::new(len);
        let words = bs.as_words_mut();
        let full_words = len / 64;
        for w in &mut words[..full_words] {
            *w = u64::MAX;
        }
        let rem = len % 64;
        if rem > 0 {
            words[full_words] = (1_u64 << rem) - 1;
        }
        bs
    }

    #[inline]
    pub(crate) fn set(&mut self, idx: usize) {
        let w = idx >> 6;
        let b = idx & 63;
        match self {
            Self::Inline(arr) => arr[w] |= 1_u64 << b,
            Self::Heap(vec) => vec[w] |= 1_u64 << b,
        }
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn is_inline(&self) -> bool {
        matches!(self, Self::Inline(_))
    }

    #[inline]
    pub(crate) fn or_assign(&mut self, other: &Self) {
        match (self, other) {
            (Self::Inline(dst), Self::Inline(src)) => {
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d |= s;
                }
            }
            (Self::Heap(dst), Self::Heap(src)) => {
                for (d, &s) in dst.iter_mut().zip(src) {
                    *d |= s;
                }
            }
            _ => unreachable!("matching CleanBitset variants for same frame size"),
        }
    }

    #[inline]
    pub(crate) fn as_words(&self) -> &[u64] {
        match self {
            Self::Inline(arr) => arr,
            Self::Heap(vec) => vec,
        }
    }

    #[inline]
    fn as_words_mut(&mut self) -> &mut [u64] {
        match self {
            Self::Inline(arr) => arr,
            Self::Heap(vec) => vec,
        }
    }

    #[inline]
    pub(crate) fn for_each_set(&self, mut f: impl FnMut(usize)) {
        for (wi, &word) in self.as_words().iter().enumerate() {
            let mut w = word;
            let base = wi << 6;
            while w != 0 {
                let tz = w.trailing_zeros() as usize;
                w &= w - 1;
                f(base + tz);
            }
        }
    }
}

/// Per-direction clean groups discovered during a `projection.is_none()` spatial pre-scan.
#[derive(Clone, Debug, Default)]
pub(crate) struct StageCleanGroups {
    pub(crate) full: [CleanBitset; 4],
    pub(crate) sampled: [CleanBitset; 4],
    /// Sparse `(dir, group_idx, sampled_spx)` entries recorded when sampled lines had `spx > 0`.
    pub(crate) sampled_spx: Vec<(u8, u16, u32)>,
    pub(crate) no_row_plateau: CleanBitset,
}

impl StageCleanGroups {
    pub(crate) fn group_counts(width: usize, height: usize) -> [usize; 4] {
        let diag = width
            .saturating_add(height)
            .saturating_sub(1)
            .div_ceil(BAND_ROWS);
        [
            height.div_ceil(BAND_ROWS),
            width.div_ceil(BAND_ROWS),
            diag,
            diag,
        ]
    }

    pub(crate) fn new(width: usize, height: usize) -> Self {
        let c = Self::group_counts(width, height);
        Self {
            full: [
                CleanBitset::new(c[0]),
                CleanBitset::new(c[1]),
                CleanBitset::new(c[2]),
                CleanBitset::new(c[3]),
            ],
            sampled: [
                CleanBitset::new(c[0]),
                CleanBitset::new(c[1]),
                CleanBitset::new(c[2]),
                CleanBitset::new(c[3]),
            ],
            sampled_spx: Vec::new(),
            no_row_plateau: CleanBitset::new(c[0]),
        }
    }

    pub(crate) fn all_full(width: usize, height: usize) -> Self {
        let c = Self::group_counts(width, height);
        Self {
            full: [
                CleanBitset::all_ones(c[0]),
                CleanBitset::all_ones(c[1]),
                CleanBitset::all_ones(c[2]),
                CleanBitset::all_ones(c[3]),
            ],
            sampled: [
                CleanBitset::new(c[0]),
                CleanBitset::new(c[1]),
                CleanBitset::new(c[2]),
                CleanBitset::new(c[3]),
            ],
            sampled_spx: Vec::new(),
            no_row_plateau: CleanBitset::all_ones(c[0]),
        }
    }

    #[inline]
    pub(crate) fn push_sampled_spx(&mut self, dir: usize, group: usize, spx: u32) {
        if let (Ok(d), Ok(g)) = (u8::try_from(dir), u16::try_from(group)) {
            self.sampled_spx.push((d, g, spx));
        }
    }
}

#[inline]
const fn is_sampled_line(dir: Direction, li: usize, width: usize, height: usize) -> bool {
    match dir {
        Direction::Columns => (li & 1) == 0,
        Direction::DownRight => {
            let d = if li < width {
                height - 1 + li
            } else {
                height - 2 - (li - width)
            };
            d % 3 != 2
        }
        Direction::DownLeft => li % 3 != 2,
        Direction::Rows => false,
    }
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
            skipped_candidates: false,
            unsampled_exact: true,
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
            skipped_candidates: false,
            unsampled_exact: true,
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
        skipped_candidates: false,
        unsampled_exact: true,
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
                skipped_candidates: false,
                unsampled_exact: true,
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
            skipped_candidates: false,
            unsampled_exact: true,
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
        skipped_candidates: false,
        unsampled_exact: true,
    };
    let mut cov_b = CoveredBounds {
        covered: 0,
        active_rows: vec![0_u64; row_words],
        active_cols: vec![0_u64; col_words],
        any_row_plateau: false,
        skipped_candidates: false,
        unsampled_exact: true,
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
pub(super) fn mark_new_bit_range(bits: &mut [u64], from: usize, to: usize) -> usize {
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
    pub(super) strong: Vec<(Direction, usize)>,
    positions: Vec<u16>,
    pub(super) spans: [Vec<Option<(usize, usize, bool)>>; 4],
}
impl EdgeCache {
    pub(super) fn reset(&mut self, lines: &BoundLines) {
        self.positions.clear();
        self.strong.clear();
        for (spans, dir_lines) in self.spans.iter_mut().zip(&lines.all) {
            spans.clear();
            spans.resize(dir_lines.len(), None);
        }
    }
    pub(super) fn store(&mut self, dir: Direction, line: usize, edges: &[Edge]) {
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
    pub(super) fn store_fast(
        &mut self,
        dir: Direction,
        line: usize,
        edges: &[super::scan_fast::FastEdge],
    ) {
        let from = self.positions.len();
        let end = from + edges.len();
        if end > 2 * 1024 * 1024
            || edges
                .last()
                .is_some_and(|edge| edge.at() > usize::from(u16::MAX))
        {
            return;
        }
        self.positions.extend(
            edges
                .iter()
                .map(|e| u16::try_from(e.at()).expect("line fits in u16")),
        );
        self.spans[dir.index()][line] =
            Some((from, end, edges.first().is_some_and(|e| e.rising())));
    }

    pub(super) fn store_q(&mut self, dir: Direction, line: usize, edges: &[super::scan_q::EdgeQ]) {
        let from = self.positions.len();
        let end = from + edges.len();
        if end > 2 * 1024 * 1024
            || edges
                .last()
                .is_some_and(|edge| edge.at() > usize::from(u16::MAX))
        {
            return;
        }
        self.positions.extend(
            edges
                .iter()
                .map(|e| u16::try_from(e.at()).expect("line fits in u16")),
        );
        self.spans[dir.index()][line] =
            Some((from, end, edges.first().is_some_and(|e| e.rising())));
    }
}

pub(super) fn short_periods(band: &Band) -> bool {
    band.coarsest_along_a_line / (PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) < 1 << 14
}

/// `period` in the 14 bits that a compact plane keeps for it. The compact planes serve only a
/// band whose [`short_periods`] holds, where every period of a chain fits.
pub(super) fn compact_period(period: u32) -> u16 {
    u16::try_from(period.min((1 << 14) - 1)).expect("14 bits")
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
        let period = compact_period(chain.period);
        if chain.pairs < least {
            for _ in edges[start].at..edges[end].at {
                target[p] = period;
                p += step;
            }
        } else {
            for stripe in start..end {
                let value = period | 32768 | (u16::from(edges[stripe].rising) << 14);
                for _ in edges[stripe].at..edges[stripe + 1].at {
                    target[p] = value;
                    p += step;
                }
            }
        }
    });
}

#[inline]
fn record_s0_span(span: &mut (u32, u32), lo: usize, hi: usize) {
    if lo < hi {
        let lo32 = u32::try_from(lo).unwrap_or(u32::MAX);
        let hi32 = u32::try_from(hi).unwrap_or(u32::MAX);
        span.0 = span.0.min(lo32);
        span.1 = span.1.max(hi32);
    }
}

#[inline]
fn commit_line_strong_runs(
    line_ranges: &mut [(u32, u16)],
    active_lines: &mut Vec<u32>,
    line_index: usize,
    base_len: usize,
    new_len: usize,
    overflow: bool,
) {
    let entry = &mut line_ranges[line_index];
    let not_active = entry.0 == u32::MAX;
    if overflow {
        if not_active {
            active_lines.push(u32::try_from(line_index).expect("line_index fits u32"));
        }
        *entry = (0, u16::MAX);
        return;
    }
    let added = new_len - base_len;
    if added == 0 {
        if !not_active {
            entry.1 = 0;
        }
        return;
    }
    if let (Ok(off), Ok(cnt)) = (u32::try_from(base_len), u16::try_from(added))
        && off != u32::MAX
        && cnt != u16::MAX
    {
        if not_active {
            active_lines.push(u32::try_from(line_index).expect("line_index fits u32"));
        }
        *entry = (off, cnt);
    } else {
        if not_active {
            active_lines.push(u32::try_from(line_index).expect("line_index fits u32"));
        }
        *entry = (0, u16::MAX);
    }
}

#[inline]
fn clear_line_strong_runs(line_ranges: &mut [(u32, u16)], line_index: usize) {
    let entry = &mut line_ranges[line_index];
    if entry.0 != u32::MAX {
        entry.1 = 0;
    }
}

#[inline]
fn mark_changed_tiles_rc(
    dirty: &mut [bool],
    width: usize,
    height: usize,
    side: usize,
    columns: usize,
    x: usize,
    y: usize,
) {
    // The tile tests inspect at most one pixel beyond each side.
    if side == 16 {
        let left = x.saturating_sub(1) >> 4;
        let right = (x + 1).min(width - 1) >> 4;
        let top = y.saturating_sub(1) >> 4;
        let bottom = (y + 1).min(height - 1) >> 4;
        for r in top..=bottom {
            dirty[r * columns + left..=r * columns + right].fill(true);
        }
    } else {
        let left = x.saturating_sub(1) / side;
        let right = (x + 1).min(width - 1) / side;
        for r in y.saturating_sub(1) / side..=(y + 1).min(height - 1) / side {
            dirty[r * columns + left..=r * columns + right].fill(true);
        }
    }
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

#[inline]
fn tile_mask_bit(mask: &[u64], tile: usize) -> bool {
    (mask[tile >> 6] >> (tile & 63)) & 1 != 0
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "specialize side==16 shift hot path vs cold general division path"
)]
fn line_seg_mask_impl<const SIDE16: bool>(
    dir: Direction,
    line: Line,
    width: usize,
    height: usize,
    side: usize,
    tile_cols: usize,
    fine_tile_mask: &[u64],
) -> ([u64; 2], bool) {
    let div_side = |v: usize| if SIDE16 { v >> 4 } else { v / side };
    let mut seg = [0_u64; 2];
    let chunks = line.length.div_ceil(16);
    match dir {
        Direction::Rows => {
            let ty = div_side(line.row);
            let row_base = ty * tile_cols;
            if SIDE16 {
                for b in 0..chunks {
                    if tile_mask_bit(fine_tile_mask, row_base + b) {
                        seg[b >> 6] |= 1_u64 << (b & 63);
                    }
                }
            } else {
                for b in 0..chunks {
                    let p0 = b * 16;
                    let p1 = ((b + 1) * 16).min(line.length) - 1;
                    let tx0 = p0 / side;
                    let tx1 = p1 / side;
                    for tx in tx0..=tx1 {
                        if tile_mask_bit(fine_tile_mask, row_base + tx) {
                            seg[b >> 6] |= 1_u64 << (b & 63);
                            break;
                        }
                    }
                }
            }
        }
        Direction::Columns => {
            let tx = div_side(line.column);
            if SIDE16 {
                for b in 0..chunks {
                    if tile_mask_bit(fine_tile_mask, b * tile_cols + tx) {
                        seg[b >> 6] |= 1_u64 << (b & 63);
                    }
                }
            } else {
                for b in 0..chunks {
                    let p0 = b * 16;
                    let p1 = ((b + 1) * 16).min(line.length) - 1;
                    let ty0 = p0 / side;
                    let ty1 = p1 / side;
                    for ty in ty0..=ty1 {
                        if tile_mask_bit(fine_tile_mask, ty * tile_cols + tx) {
                            seg[b >> 6] |= 1_u64 << (b & 63);
                            break;
                        }
                    }
                }
            }
        }
        Direction::DownRight => {
            let max_c = width - 1;
            let max_r = height - 1;
            for b in 0..chunks {
                let p0 = b * 16;
                let p1 = ((b + 1) * 16).min(line.length) - 1;
                let ty0 = div_side(line.row + p0);
                let ty1 = div_side((line.row + p1).min(max_r));
                // Expand ±1 px horizontally because `frame_map::near` inspects `col ± 1`.
                let tx0 = div_side((line.column + p0).saturating_sub(1));
                let tx1 = div_side((line.column + p1 + 1).min(max_c));
                'hit_dr: for ty in ty0..=ty1 {
                    let rb = ty * tile_cols;
                    for tx in tx0..=tx1 {
                        if tile_mask_bit(fine_tile_mask, rb + tx) {
                            seg[b >> 6] |= 1_u64 << (b & 63);
                            break 'hit_dr;
                        }
                    }
                }
            }
        }
        Direction::DownLeft => {
            let max_c = width - 1;
            let max_r = height - 1;
            for b in 0..chunks {
                let p0 = b * 16;
                let p1 = ((b + 1) * 16).min(line.length) - 1;
                let ty0 = div_side(line.row + p0);
                let ty1 = div_side((line.row + p1).min(max_r));
                let tx0 = div_side((line.column - p1).saturating_sub(1));
                let tx1 = div_side((line.column - p0 + 1).min(max_c));
                'hit_dl: for ty in ty0..=ty1 {
                    let rb = ty * tile_cols;
                    for tx in tx0..=tx1 {
                        if tile_mask_bit(fine_tile_mask, rb + tx) {
                            seg[b >> 6] |= 1_u64 << (b & 63);
                            break 'hit_dl;
                        }
                    }
                }
            }
        }
    }
    (seg, false)
}

#[cold]
#[inline(never)]
fn line_seg_mask_general(
    dir: Direction,
    line: Line,
    width: usize,
    height: usize,
    side: usize,
    tile_cols: usize,
    fine_tile_mask: &[u64],
) -> ([u64; 2], bool) {
    line_seg_mask_impl::<false>(dir, line, width, height, side, tile_cols, fine_tile_mask)
}

#[inline]
fn line_seg_mask(
    dir: Direction,
    line: Line,
    width: usize,
    height: usize,
    side: usize,
    tile_cols: usize,
    fine_tile_mask: &[u64],
) -> ([u64; 2], bool) {
    if line.length > 2048 {
        return ([u64::MAX, u64::MAX], true);
    }
    if side == 16 {
        line_seg_mask_impl::<true>(dir, line, width, height, 16, tile_cols, fine_tile_mask)
    } else {
        line_seg_mask_general(dir, line, width, height, side, tile_cols, fine_tile_mask)
    }
}

#[inline]
fn seg_mask_pixel_range(seg: [u64; 2], seg_all: bool, line_len: usize) -> (usize, usize) {
    if seg_all {
        return (0, line_len);
    }
    let lo_chunk = if seg[0] != 0 {
        seg[0].trailing_zeros() as usize
    } else {
        64 + seg[1].trailing_zeros() as usize
    };
    let hi_chunk = if seg[1] != 0 {
        128 - seg[1].leading_zeros() as usize
    } else {
        64 - seg[0].leading_zeros() as usize
    };
    (lo_chunk * 16, (hi_chunk * 16).min(line_len))
}

#[inline]
fn group_hits_fine_mask(
    dir: Direction,
    group: &[Line],
    width: usize,
    height: usize,
    side: usize,
    tile_cols: usize,
    fine_tile_mask: &[u64],
) -> bool {
    group.iter().any(|&line| {
        let (seg, all) = line_seg_mask(dir, line, width, height, side, tile_cols, fine_tile_mask);
        all || (seg[0] | seg[1]) != 0
    })
}

#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "direction, group index, diagonal spans, block ranges, geometry and rule"
)]
fn compact_group_ub(
    dir: Direction,
    gi: usize,
    spans_all: &[Vec<DiagonalSpan>],
    block_ranges: Option<&[(u32, u32)]>,
    width: usize,
    height: usize,
    block_cols: usize,
    block_rows: usize,
    critical: CriticalDifference,
) -> usize {
    let Some(ranges) = block_ranges else {
        return usize::MAX;
    };
    match dir {
        Direction::Rows => block_row_edge_ub(ranges, width, block_cols, gi, critical),
        Direction::Columns => {
            block_col_edge_ub(ranges, height, block_cols, block_rows, gi, critical)
        }
        Direction::DownRight | Direction::DownLeft => {
            diag_group_edge_ub(&spans_all[gi], ranges, block_cols, critical)
        }
    }
}

/// Pre-scans all 4 directions for a peer pair `(crit_a, crit_b)` directly into `lines.rm_q`
/// in ONE pass (skipping `covered_union` on dense dropped spans). Returns `true` if the fast
/// SDR `rm_q` path ran cleanly, or `false` if the caller should fall back to `covered_union`.
#[expect(
    clippy::too_many_arguments,
    reason = "shared plane, geometry, peer pair limits, block ranges and reusable BoundLines"
)]
pub(super) fn pre_scan_rm_q_pair(
    view: super::scan_q::PlaneView<'_>,
    width: usize,
    crit_a: CriticalDifference,
    crit_b: CriticalDifference,
    least: u8,
    checkerboards_exempt_any: bool,
    block_ranges: &[(u32, u32)],
    lines: &mut BoundLines,
) -> bool {
    let plane_len = view.len();
    let height = plane_len / width;
    if width < BAND_ROWS || height < BAND_ROWS || usize::from(least) < LEAST_PAIRS {
        return false;
    }
    let Some((change_a, dark_a)) = absolute_only(crit_a) else {
        return false;
    };
    let Some((change_b, dark_b)) = absolute_only(crit_b) else {
        return false;
    };
    if change_a != change_b {
        return false;
    }
    let mx = block_ranges.iter().fold(0_u32, |m, &(_, hi)| m.max(hi));
    let sdr_lum = mx < (255_u32 << 16);
    if i32::try_from(change_a).is_err() || i32::try_from(mx).is_err() {
        return false;
    }
    let wide_dark = dark_a.max(dark_b);
    let peer_dark = dark_a.min(dark_b);
    let wide_crit = if dark_b >= dark_a { crit_b } else { crit_a };
    let Some(ql) = super::scan_q::FastLaneLimitsQ::try_new(
        super::scan_fast::FastLaneLimits::new(change_a, wide_dark, peer_dark),
        width,
        height,
        sdr_lum,
    ) else {
        return false;
    };
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let min_edges = if checkerboards_exempt_any {
        2 * LEAST_PAIRS
    } else {
        2 * usize::from(least)
    };
    let min_interior = min_edges.saturating_sub(2);

    let mut groups: [Vec<bool>; 4] = Default::default();
    let mut any_dir = [false; 4];
    for dir in DIRECTIONS {
        let di = dir.index();
        let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
        let mut m = Vec::with_capacity(gcount);
        for gi in 0..gcount {
            let need = compact_group_ub(
                dir,
                gi,
                &lines.spans[di],
                Some(block_ranges),
                width,
                height,
                block_cols,
                block_rows,
                wide_crit,
            ) >= min_interior;
            if need {
                any_dir[di] = true;
            }
            m.push(need);
        }
        groups[di] = m;
    }
    let (plane_ptr, plane_is_q) = view.cache_key();
    lines.rm_q.valid_plane_ptr = plane_ptr;
    lines.pair_identical_valid = true;
    lines.rm_q.valid_plane_is_q = plane_is_q;
    lines.rm_q.valid_plane_len = plane_len;
    lines.rm_q.valid_width = width;
    lines.rm_q.valid_change = change_a;
    lines.rm_q.valid_wide_dark = wide_dark;
    lines.rm_q.valid_peer_dark = peer_dark;
    lines.rm_q.valid_has_peer = true;
    lines.rm_q.valid_least = 0;
    for (dst, src) in lines.rm_q.valid_groups.iter_mut().zip(&groups) {
        dst.clone_from(src);
    }
    if any_dir.iter().any(|&v| v) {
        super::scan_q::scan_all4_full_q::<true>(
            view,
            width,
            height,
            ql,
            Some(block_ranges),
            block_cols,
            any_dir[0],
            any_dir[1],
            any_dir[2],
            any_dir[3],
            &groups[0],
            &groups[1],
            &groups[2],
            &groups[3],
            false,
            &mut lines.rm_q,
        );
    } else {
        lines.rm_q.peer_used = 0;
    }
    true
}

#[inline]
fn close_checkerboard_period(a: u16, b: u16) -> bool {
    let (a, b) = (u32::from(a), u32::from(b));
    a.abs_diff(b) <= CHAIN_PERIOD_UNITS.max(a.max(b) >> 2)
}

/// Returns `true` iff `tile_idx` has `fine > 0` (when `require_fine`) and
/// `2 * rows_and_columns >= strong`, making diagonal weak runs (`DR`/`DL`) necessary to test
/// `two_directional(tile)` in `frame_map`.
#[expect(
    clippy::too_many_arguments,
    reason = "tile geometry, compact planes and fine period threshold"
)]
fn tile_needs_diag_weak(
    output: &[Vec<u16>; 4],
    width: usize,
    height: usize,
    side: usize,
    tile_cols: usize,
    tile_idx: usize,
    min_fine_period: u16,
    require_fine: bool,
) -> bool {
    let tr = tile_idx / tile_cols;
    let tc = tile_idx % tile_cols;
    let r0 = tr * side;
    let r1 = (r0 + side).min(height);
    let c0 = tc * side;
    let c1 = (c0 + side).min(width);
    let rows = &output[0];
    let cols = &output[1];
    let dr = &output[2];
    let dl = &output[3];
    let mut strong = 0_u32;
    let mut rc = 0_u32;
    let mut any_fine = !require_fine;
    for r in r0..r1 {
        let base = r * width;
        for c in c0..c1 {
            let p = base + c;
            let rv = rows[p];
            let cv = cols[p];
            let drv = dr[p];
            let dlv = dl[p];
            if (rv | cv | drv | dlv) >= 32768 {
                strong += 1;
                if !any_fine {
                    let mut best = u16::MAX;
                    for v in [rv, cv, drv, dlv] {
                        if v >= 32768 {
                            best = best.min(v & 0x3fff);
                        }
                    }
                    if best >= min_fine_period {
                        any_fine = true;
                    }
                }
                if rv != 0 && cv != 0 && close_checkerboard_period(rv & 0x3fff, cv & 0x3fff) {
                    rc += 1;
                }
            }
        }
    }
    any_fine && strong > 0 && 2 * rc >= strong
}

/// Counts exact strong fine pixels (`v >= 32768` with minimum strong period `>= min_fine_period`)
/// in `tile_idx` using only strong runs written by Phase 1 (`StrongOnly`).
#[inline]
fn count_tile_fine_pixels(
    output: &[Vec<u16>; 4],
    width: usize,
    height: usize,
    side: usize,
    tile_cols: usize,
    tile_idx: usize,
    min_fine_period: u16,
) -> u64 {
    let tr = tile_idx / tile_cols;
    let tc = tile_idx % tile_cols;
    let r0 = tr * side;
    let r1 = (r0 + side).min(height);
    let c0 = tc * side;
    let c1 = (c0 + side).min(width);
    let rows = &output[0];
    let cols = &output[1];
    let dr = &output[2];
    let dl = &output[3];
    let mut fine = 0_u64;
    for r in r0..r1 {
        let base = r * width;
        let mut any = 0_u16;
        for c in c0..c1 {
            let p = base + c;
            any |= rows[p] | cols[p] | dr[p] | dl[p];
        }
        if any < 32768 {
            continue;
        }
        for c in c0..c1 {
            let p = base + c;
            let rv = rows[p];
            let cv = cols[p];
            let drv = dr[p];
            let dlv = dl[p];
            if (rv | cv | drv | dlv) >= 32768 {
                let mut best = u16::MAX;
                for v in [rv, cv, drv, dlv] {
                    if v >= 32768 {
                        best = best.min(v & 0x3fff);
                    }
                }
                if best >= min_fine_period {
                    fine += 1;
                }
            }
        }
    }
    fine
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FineTileMode {
    /// Keep all fine tiles (required when caller reads `dropped.either` / `dropped.incoherent`).
    All,
    /// Keep coherent fine tiles AND their fine 8-neighbors (`TileRole::Pattern` + `TileRole::Edge`
    /// candidates). Preserves exact `mapped` and `presence` bit-for-bit while pruning isolated
    /// incoherent tiles before weak passes and `compact_presence`.
    PresenceOnly,
    /// Keep ONLY coherent fine tiles (`has_any_pattern` witness: `∃ surviving pixel ⟺ ∃ coherent
    /// non-two-directional tile`).
    WitnessOnly,
}

/// Four direction planes (`Rows`, `Columns`, `DownRight`, `DownLeft`) of compact `u16` chain
/// markers paired with per-direction 16-row dirty-band bitsets so consecutive frames clear ONLY
/// previously-touched bands instead of `memset(0)`ing `33.2 MiB` unconditionally.
#[derive(Debug, Default)]
pub(crate) struct CompactPlanes {
    planes: [Vec<u16>; 4],
    dirty_bands: [Vec<u64>; 4],
    valid_dims: (usize, usize),
}

impl PartialEq for CompactPlanes {
    fn eq(&self, other: &Self) -> bool {
        self.planes == other.planes
    }
}

impl Eq for CompactPlanes {}

impl core::ops::Deref for CompactPlanes {
    type Target = [Vec<u16>; 4];

    fn deref(&self) -> &Self::Target {
        &self.planes
    }
}

#[inline]
fn mark_line_dirty_bands(dirty: &mut [u64], dir: Direction, line_row: usize, lo: usize, hi: usize) {
    if lo >= hi || dirty.is_empty() {
        return;
    }
    match dir {
        Direction::Rows => {
            let b = line_row / BAND_ROWS;
            if let Some(word) = dirty.get_mut(b >> 6) {
                *word |= 1_u64 << (b & 63);
            }
        }
        Direction::Columns | Direction::DownRight | Direction::DownLeft => {
            let b0 = (line_row + lo) / BAND_ROWS;
            let b1 = (line_row + hi - 1) / BAND_ROWS;
            let w0 = b0 >> 6;
            let w1 = b1 >> 6;
            if w0 == w1 {
                if let Some(word) = dirty.get_mut(w0) {
                    let count = (b1 - b0) + 1;
                    let mask = if count >= 64 {
                        u64::MAX
                    } else {
                        ((1_u64 << count) - 1) << (b0 & 63)
                    };
                    *word |= mask;
                }
            } else {
                if let Some(word) = dirty.get_mut(w0) {
                    *word |= u64::MAX << (b0 & 63);
                }
                for word in dirty.iter_mut().take(w1).skip(w0 + 1) {
                    *word = u64::MAX;
                }
                if let Some(word) = dirty.get_mut(w1) {
                    let hi_bit = b1 & 63;
                    let mask = if hi_bit == 63 {
                        u64::MAX
                    } else {
                        (1_u64 << (hi_bit + 1)) - 1
                    };
                    *word |= mask;
                }
            }
        }
    }
}

fn clear_dirty_compact_planes(
    output: &mut [Vec<u16>; 4],
    dirty_bands: &mut [Vec<u64>; 4],
    valid_dims: &mut (usize, usize),
    width: usize,
    height: usize,
    plane_len: usize,
) {
    let num_bands = height.div_ceil(BAND_ROWS);
    let band_words = num_bands.div_ceil(64);
    if *valid_dims == (width, plane_len)
        && output.iter().all(|o| o.len() == plane_len)
        && dirty_bands.iter().all(|d| d.len() == band_words)
    {
        for (out, dirty) in output.iter_mut().zip(dirty_bands.iter_mut()) {
            for (wi, word) in dirty.iter_mut().enumerate() {
                let mut w = *word;
                if w == 0 {
                    continue;
                }
                *word = 0;
                while w != 0 {
                    let bit = w.trailing_zeros() as usize;
                    w &= w - 1;
                    let b = (wi << 6) + bit;
                    if b < num_bands {
                        let start = (b * BAND_ROWS) * width;
                        let end = (start + BAND_ROWS * width).min(plane_len);
                        out[start..end].fill(0);
                    }
                }
            }
        }
    } else {
        for (out, dirty) in output.iter_mut().zip(dirty_bands.iter_mut()) {
            if out.len() == plane_len {
                out.fill(0);
            } else {
                out.clear();
                out.resize(plane_len, 0);
            }
            dirty.clear();
            dirty.resize(band_words, 0);
        }
        *valid_dims = (width, plane_len);
    }
}

fn mark_all_compact_bands_dirty(
    dirty_bands: &mut [Vec<u64>; 4],
    valid_dims: &mut (usize, usize),
    width: usize,
    height: usize,
    plane_len: usize,
) {
    let band_words = height.div_ceil(BAND_ROWS).div_ceil(64);
    for dirty in dirty_bands.iter_mut() {
        dirty.resize(band_words, u64::MAX);
        dirty.fill(u64::MAX);
    }
    *valid_dims = (width, plane_len);
}

#[expect(
    clippy::too_many_arguments,
    reason = "the caller supplies the scan geometry, cached edges, rule and optional peer to update the same output planes"
)]
pub(super) fn compact_planes(
    output: &mut CompactPlanes,
    width: usize,
    view: super::scan_q::PlaneView<'_>,
    critical: CriticalDifference,
    band: &Band,
    cache: &EdgeCache,
    lines: &mut BoundLines,
    least: u8,
    checkerboards_exempt: bool,
    peer: Option<(&EdgeCache, &mut [bool])>,
    block_ranges: Option<&[(u32, u32)]>,
    peer_reuse_min: Option<u32>,
    fine_mask_buf: Option<&mut Vec<u64>>,
    direct_all: bool,
    prune_weak_if_not_exceeds: Option<&dyn Fn(u64) -> bool>,
) -> bool {
    compact_planes_impl(
        output,
        width,
        view,
        critical,
        band,
        cache,
        lines,
        least,
        checkerboards_exempt,
        peer,
        block_ranges,
        peer_reuse_min,
        fine_mask_buf,
        direct_all,
        FineTileMode::All,
        prune_weak_if_not_exceeds,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "presence-only compact_planes entry pruning isolated incoherent tiles while preserving exact Pattern and Edge tiles"
)]
pub(super) fn compact_planes_presence_view(
    output: &mut CompactPlanes,
    width: usize,
    view: super::scan_q::PlaneView<'_>,
    critical: CriticalDifference,
    band: &Band,
    cache: &EdgeCache,
    lines: &mut BoundLines,
    least: u8,
    checkerboards_exempt: bool,
    block_ranges: Option<&[(u32, u32)]>,
    fine_mask_buf: Option<&mut Vec<u64>>,
) -> bool {
    compact_planes_impl(
        output,
        width,
        view,
        critical,
        band,
        cache,
        lines,
        least,
        checkerboards_exempt,
        None,
        block_ranges,
        None,
        fine_mask_buf,
        false,
        FineTileMode::PresenceOnly,
        None,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "witness-only compact_planes entry enabling coherent-tile pruning before weak passes"
)]
pub(super) fn compact_planes_witness(
    output: &mut CompactPlanes,
    width: usize,
    plane: &[u32],
    critical: CriticalDifference,
    band: &Band,
    cache: &EdgeCache,
    lines: &mut BoundLines,
    least: u8,
    checkerboards_exempt: bool,
    block_ranges: Option<&[(u32, u32)]>,
    fine_mask_buf: Option<&mut Vec<u64>>,
) -> bool {
    compact_planes_witness_view(
        output,
        width,
        super::scan_q::PlaneView::exact(plane),
        critical,
        band,
        cache,
        lines,
        least,
        checkerboards_exempt,
        block_ranges,
        fine_mask_buf,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "witness-only compact_planes entry reusing pre-scanned rm_q over a PlaneView"
)]
pub(super) fn compact_planes_witness_view(
    output: &mut CompactPlanes,
    width: usize,
    view: super::scan_q::PlaneView<'_>,
    critical: CriticalDifference,
    band: &Band,
    cache: &EdgeCache,
    lines: &mut BoundLines,
    least: u8,
    checkerboards_exempt: bool,
    block_ranges: Option<&[(u32, u32)]>,
    fine_mask_buf: Option<&mut Vec<u64>>,
) -> bool {
    compact_planes_impl(
        output,
        width,
        view,
        critical,
        band,
        cache,
        lines,
        least,
        checkerboards_exempt,
        None,
        block_ranges,
        None,
        fine_mask_buf,
        false,
        FineTileMode::WitnessOnly,
        None,
    )
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the caller supplies the scan geometry, cached edges, rule and optional peer to update the same output planes"
)]
fn compact_planes_impl(
    compact_out: &mut CompactPlanes,
    width: usize,
    view: super::scan_q::PlaneView<'_>,
    critical: CriticalDifference,
    band: &Band,
    cache: &EdgeCache,
    lines: &mut BoundLines,
    least: u8,
    checkerboards_exempt: bool,
    peer: Option<(&EdgeCache, &mut [bool])>,
    block_ranges: Option<&[(u32, u32)]>,
    peer_reuse_min: Option<u32>,
    mut fine_mask_buf: Option<&mut Vec<u64>>,
    direct_all: bool,
    fine_mode: FineTileMode,
    prune_weak_if_not_exceeds: Option<&dyn Fn(u64) -> bool>,
) -> bool {
    let CompactPlanes {
        planes: output,
        dirty_bands,
        valid_dims,
    } = compact_out;
    let mut updated = Vec::new();
    let (earlier, dirty) = match peer {
        Some((cache, tiles)) => (Some(cache), tiles),
        None => (None, &mut [][..]),
    };
    let side = band.tile as usize;
    let plane_len = view.len();
    let height = plane_len / width;
    let tile_cols = width.div_ceil(side);
    let tile_rows = height.div_ceil(side);
    let tile_words = (tile_cols * tile_rows).div_ceil(64);
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let fine_unit = crate::pattern::band::PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS);
    let min_fine_period = (band.finest / fine_unit).min(16384) as u16;
    let mut sdr_lum = false;
    let mut materialized_buf: Vec<u32> = Vec::new();
    let fast = absolute_only(critical).filter(|&(change, _)| {
        let max_or_ok = if view.plane_q.is_some() {
            sdr_lum = true;
            true
        } else if let Some(ranges) = block_ranges {
            let mx = ranges.iter().fold(0_u32, |m, &(_, hi)| m.max(hi));
            sdr_lum = mx < (255_u32 << 16);
            i32::try_from(mx).is_ok()
        } else {
            let p = view.oracle.materialize_into(&mut materialized_buf);
            let mx = p.iter().fold(0_u32, |m, &v| m.max(v));
            sdr_lum = mx < (255_u32 << 16);
            i32::try_from(mx).is_ok()
        };
        i32::try_from(change).is_ok() && max_or_ok
    });
    let min_edges = 2 * LEAST_PAIRS;
    let min_strong_edges = 2 * usize::from(least);
    let min_strong_interior = min_strong_edges.saturating_sub(2);
    let min_weak_interior = min_edges.saturating_sub(2);
    let weak_least = u8::try_from(LEAST_PAIRS).expect("LEAST_PAIRS fits u8");
    let group_skipped =
        |dir: Direction, group_index: usize, spans_all: &[Vec<DiagonalSpan>]| -> bool {
            earlier.is_some()
                && block_ranges.is_some()
                && peer_reuse_min.is_some_and(|reuse_min| {
                    let ranges = block_ranges.unwrap();
                    match dir {
                        Direction::Rows => ranges
                            [group_index * block_cols..(group_index + 1) * block_cols]
                            .iter()
                            .all(|&(_, hi)| hi < reuse_min),
                        Direction::Columns => (0..block_rows)
                            .all(|by| ranges[by * block_cols + group_index].1 < reuse_min),
                        Direction::DownRight | Direction::DownLeft => {
                            spans_all[group_index].iter().all(|s| {
                                let base = s.block_row * block_cols;
                                ranges[base + s.first_block..=base + s.last_block]
                                    .iter()
                                    .all(|&(_, hi)| hi < reuse_min)
                            })
                        }
                    }
                })
        };
    let use_row_major = width >= BAND_ROWS && height >= BAND_ROWS && fast.is_some();
    let q_limits_opt = if use_row_major {
        let (change, dark) = fast.unwrap();
        super::scan_q::FastLaneLimitsQ::try_new(
            super::scan_fast::FastLaneLimits::new(change, dark, u32::MAX),
            width,
            height,
            sdr_lum,
        )
    } else {
        None
    };

    // Fast SDR `rm_q` path: reuses `lines.rm_q` from `covered_union` (ZERO 2x/3x rescanning!),
    // runs 2-phase Strong-Only -> `fine_tile_mask` -> Weak-Only Masked on Stage 0, and
    // Full-Line Peer Reuse (`!ambig && peer_idx == u32::MAX` skipped) on Stage 1.
    if let Some(ql) = q_limits_opt
        && usize::from(least) >= LEAST_PAIRS
    {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum RmReuse {
            None,
            Wide,
            Peer,
        }
        let (change, dark) = fast.unwrap();
        let change_i = change.cast_signed();
        let dark_i = dark.min(i32::MAX as u32).cast_signed();
        let (plane_ptr, plane_is_q) = view.cache_key();
        let rm_matches = lines.rm_q.valid_plane_ptr == plane_ptr
            && lines.rm_q.valid_plane_is_q == plane_is_q
            && lines.rm_q.valid_plane_len == plane_len
            && lines.rm_q.valid_width == width
            && lines.rm_q.valid_change == change;
        let mut reuse_mode = if rm_matches && dark == lines.rm_q.valid_wide_dark {
            RmReuse::Wide
        } else if rm_matches && lines.rm_q.valid_has_peer && dark == lines.rm_q.valid_peer_dark {
            RmReuse::Peer
        } else {
            RmReuse::None
        };
        if reuse_mode == RmReuse::None {
            for di in 0..4 {
                let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
                lines.rm_q.valid_groups[di].clear();
                lines.rm_q.valid_groups[di].resize(gcount, false);
                lines.rm_q.half_read_groups[di].clear();
            }
            lines.rm_q.valid_plane_ptr = plane_ptr;
            lines.pair_identical_valid = false;
            lines.rm_q.valid_plane_is_q = plane_is_q;
            lines.rm_q.valid_plane_len = plane_len;
            lines.rm_q.valid_width = width;
            lines.rm_q.valid_change = change;
            lines.rm_q.valid_wide_dark = dark;
            lines.rm_q.valid_peer_dark = dark;
            lines.rm_q.valid_has_peer = false;
            lines.rm_q.valid_least = 0;
        }
        let scan_with_peer = reuse_mode != RmReuse::None && lines.rm_q.valid_has_peer;
        let scan_ql = if scan_with_peer {
            super::scan_q::FastLaneLimitsQ::try_new(
                super::scan_fast::FastLaneLimits::new(
                    change,
                    lines.rm_q.valid_wide_dark,
                    lines.rm_q.valid_peer_dark,
                ),
                width,
                height,
                sdr_lum,
            )
            .unwrap_or(ql)
        } else {
            ql
        };
        let mut exact_fast_scratch: Vec<super::scan_fast::FastEdge> = Vec::new();
        let mut edges = Vec::new();

        if earlier.is_none() {
            clear_dirty_compact_planes(output, dirty_bands, valid_dims, width, height, plane_len);
            let record_s0_runs = lines.record_strong_runs;
            for di in 0..4 {
                lines.s0_span[di].fill((u32::MAX, 0));
                if record_s0_runs {
                    lines.strong_runs[di].clear();
                    lines.line_strong_range[di].fill((u32::MAX, 0));
                    lines.active_strong_lines[di].clear();
                }
            }
            lines.s0_span_valid = true;
            lines.s0_strong_runs_valid = false;
            lines.strong_runs_valid = false;
            let mut local_fine = Vec::new();
            let fine_tile_mask: &mut Vec<u64> = if let Some(buf) = fine_mask_buf.as_deref_mut() {
                buf.clear();
                buf.resize(tile_words, 0);
                buf
            } else {
                local_fine.resize(tile_words, 0);
                &mut local_fine
            };
            let mut any_fine = false;
            let single_pass_all = (direct_all && checkerboards_exempt) || least <= weak_least;
            // Phase 1: when `single_pass_all`, run 1-pass `AllWithFineMask` on all 4 directions
            // (zero double-pass on dense frames). Otherwise run `StrongOnly` (`w_len = 9`, keeping
            // `wide_probed == 1` skip!) on all 4 directions and lazily cascade weak runs.
            let p1_min_int = if single_pass_all {
                min_weak_interior
            } else {
                min_strong_interior
            };
            let p1_min_edges = if single_pass_all {
                min_edges
            } else {
                min_strong_edges
            };

            let group_ub: [Vec<usize>; 4] = std::array::from_fn(|di| {
                let dir = DIRECTIONS[di];
                let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
                (0..gcount)
                    .map(|gi| {
                        compact_group_ub(
                            dir,
                            gi,
                            &lines.spans[di],
                            block_ranges,
                            width,
                            height,
                            block_cols,
                            block_rows,
                            critical,
                        )
                    })
                    .collect()
            });
            let mut miss_strong: [Vec<bool>; 4] = Default::default();
            let mut any_miss = [false; 4];
            for dir in DIRECTIONS {
                let di = dir.index();
                let mut m = Vec::with_capacity(group_ub[di].len());
                for (gi, &ub) in group_ub[di].iter().enumerate() {
                    let gs = gi * BAND_ROWS;
                    let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                    let need = !lines.rm_q.valid_groups[di][gi]
                        && ub >= p1_min_int
                        && cache.spans[di][gs..ge].iter().any(Option::is_none);
                    if need {
                        any_miss[di] = true;
                    }
                    m.push(need);
                }
                miss_strong[di] = m;
            }
            if any_miss.iter().any(|&v| v) {
                let preserve = reuse_mode != RmReuse::None;
                if scan_with_peer {
                    super::scan_q::scan_all4_full_q::<true>(
                        view,
                        width,
                        height,
                        scan_ql,
                        block_ranges,
                        block_cols,
                        any_miss[0],
                        any_miss[1],
                        any_miss[2],
                        any_miss[3],
                        &miss_strong[0],
                        &miss_strong[1],
                        &miss_strong[2],
                        &miss_strong[3],
                        preserve,
                        &mut lines.rm_q,
                    );
                } else {
                    super::scan_q::scan_all4_full_q::<false>(
                        view,
                        width,
                        height,
                        ql,
                        block_ranges,
                        block_cols,
                        any_miss[0],
                        any_miss[1],
                        any_miss[2],
                        any_miss[3],
                        &miss_strong[0],
                        &miss_strong[1],
                        &miss_strong[2],
                        &miss_strong[3],
                        preserve,
                        &mut lines.rm_q,
                    );
                }
                for di in 0..4 {
                    if !any_miss[di] {
                        continue;
                    }
                    for (gi, &scanned) in miss_strong[di].iter().enumerate() {
                        if scanned {
                            lines.rm_q.valid_groups[di][gi] = true;
                        }
                    }
                }
                if reuse_mode == RmReuse::None {
                    reuse_mode = RmReuse::Wide;
                }
            }
            let trust_probed = lines.rm_q.valid_least == least;
            for (dir, out) in DIRECTIONS.into_iter().zip(output.iter_mut()) {
                let di = dir.index();
                let dir_all = single_pass_all;
                let dir_u8 = u8::try_from(di).expect("direction index fits u8");
                let stride = dir.stride(width);
                let limits = ChainLimits::new(dir, band);
                for (gi, &ub) in group_ub[di].iter().enumerate() {
                    if ub < p1_min_int {
                        continue;
                    }
                    let gs = gi * BAND_ROWS;
                    let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                    for line_index in gs..ge {
                        let line = lines.all[di][line_index];
                        let first = line.pixel(dir, width, 0);
                        if cache.restore(dir, line_index, &mut edges).is_some() {
                            if edges.len() >= min_edges {
                                write_compact_chains(&edges, limits, least, out, first, stride);
                                record_s0_span(&mut lines.s0_span[di][line_index], 0, line.length);
                                if record_s0_runs {
                                    commit_line_strong_runs(
                                        &mut lines.line_strong_range[di],
                                        &mut lines.active_strong_lines[di],
                                        line_index,
                                        0,
                                        0,
                                        true,
                                    );
                                }
                                mark_line_dirty_bands(
                                    &mut dirty_bands[di],
                                    dir,
                                    line.row,
                                    0,
                                    line.length,
                                );
                                let mut px = first;
                                for pos in 0..line.length {
                                    let val = out[px];
                                    if val >= 32768 && (val & 0x3fff) >= min_fine_period {
                                        any_fine = true;
                                        let (row, col) = match dir {
                                            Direction::Rows => (line.row, pos),
                                            Direction::Columns => (pos, line.column),
                                            Direction::DownRight => {
                                                (line.row + pos, line.column + pos)
                                            }
                                            Direction::DownLeft => {
                                                (line.row + pos, line.column - pos)
                                            }
                                        };
                                        let tile = (row / side) * tile_cols + (col / side);
                                        fine_tile_mask[tile >> 6] |= 1_u64 << (tile & 63);
                                    }
                                    px += stride;
                                }
                            }
                            continue;
                        }
                        let slot = match dir {
                            Direction::Rows | Direction::Columns | Direction::DownLeft => {
                                line_index
                            }
                            Direction::DownRight => {
                                if line_index < width {
                                    height - 1 + line_index
                                } else {
                                    height - 2 - (line_index - width)
                                }
                            }
                        };
                        let (ambig, peer_idx, wide_probed, peer_probed, w_lo, w_hi, p_lo, p_hi) = {
                            let (lane_q, l_lo, l_hi) = match dir {
                                Direction::Rows => (
                                    &lines.rm_q.row_lanes[slot],
                                    lines.rm_q.row_lo[slot],
                                    lines.rm_q.row_hi[slot],
                                ),
                                Direction::Columns => (
                                    &lines.rm_q.col_lanes[slot],
                                    lines.rm_q.col_lo[slot],
                                    lines.rm_q.col_hi[slot],
                                ),
                                Direction::DownRight => (
                                    &lines.rm_q.dr_lanes[slot],
                                    lines.rm_q.dr_lo[slot],
                                    lines.rm_q.dr_hi[slot],
                                ),
                                Direction::DownLeft => (
                                    &lines.rm_q.dl_lanes[slot],
                                    lines.rm_q.dl_lo[slot],
                                    lines.rm_q.dl_hi[slot],
                                ),
                            };
                            let (wl, wh, pl, ph) =
                                lane_q.final_bounds(l_lo, l_hi, &lines.rm_q.peer_pool);
                            (
                                lane_q.ambig,
                                lane_q.peer_idx,
                                lane_q.wide_probed(),
                                lane_q.peer_probed(),
                                wl,
                                wh,
                                pl,
                                ph,
                            )
                        };
                        let use_peer_edges = reuse_mode == RmReuse::Peer && peer_idx != u32::MAX;
                        if trust_probed && !dir_all && !ambig {
                            let pflag = if use_peer_edges {
                                peer_probed
                            } else {
                                wide_probed
                            };
                            if pflag == 1 {
                                continue;
                            }
                        }
                        let (edges_q, b_q) = if use_peer_edges {
                            (
                                &mut lines.rm_q.peer_pool[peer_idx as usize].edges,
                                (p_lo, p_hi),
                            )
                        } else {
                            let e = match dir {
                                Direction::Rows => &mut lines.rm_q.row_lanes[slot].edges,
                                Direction::Columns => &mut lines.rm_q.col_lanes[slot].edges,
                                Direction::DownRight => &mut lines.rm_q.dr_lanes[slot].edges,
                                Direction::DownLeft => &mut lines.rm_q.dl_lanes[slot].edges,
                            };
                            (e, (w_lo, w_hi))
                        };
                        if !ambig {
                            let raw_len = if edges_q.last().is_some_and(|e| e.at() == line.length) {
                                edges_q.len() - 1
                            } else {
                                edges_q.len()
                            };
                            if raw_len + 1 < p1_min_edges {
                                continue;
                            }
                        }
                        let write_mode = if dir_all {
                            super::scan_q::CompactWriteMode::AllWithFineMask {
                                min_fine_period,
                                tile_side: side,
                                tile_cols,
                                dir: dir_u8,
                                line_row: line.row,
                                line_col: line.column,
                                fine_tile_mask: fine_tile_mask.as_mut_slice(),
                                any_fine: &mut any_fine,
                            }
                        } else {
                            super::scan_q::CompactWriteMode::StrongOnly {
                                min_fine_period,
                                tile_side: side,
                                tile_cols,
                                dir: dir_u8,
                                line_row: line.row,
                                line_col: line.column,
                                fine_tile_mask: fine_tile_mask.as_mut_slice(),
                                any_fine: &mut any_fine,
                            }
                        };
                        let base_runs = lines.strong_runs[di].len();
                        let mut rec = super::scan_q::StrongRunRecorder {
                            runs: &mut lines.strong_runs[di],
                            base_len: base_runs,
                            overflow: false,
                        };
                        let wrote = super::scan_q::probe_q_and_write_compact_chains(
                            edges_q,
                            ambig,
                            b_q,
                            view,
                            first,
                            stride,
                            line.length,
                            change_i,
                            dark_i,
                            limits,
                            weak_least,
                            least,
                            write_mode,
                            &mut exact_fast_scratch,
                            out.as_mut_slice(),
                            first,
                            stride,
                            record_s0_runs.then_some(&mut rec),
                        );
                        if record_s0_runs {
                            let rec_overflow = rec.overflow;
                            let new_runs = lines.strong_runs[di].len();
                            commit_line_strong_runs(
                                &mut lines.line_strong_range[di],
                                &mut lines.active_strong_lines[di],
                                line_index,
                                base_runs,
                                new_runs,
                                rec_overflow,
                            );
                        }
                        if let Some((w_lo, w_hi)) = wrote {
                            record_s0_span(&mut lines.s0_span[di][line_index], w_lo, w_hi);
                            mark_line_dirty_bands(&mut dirty_bands[di], dir, line.row, w_lo, w_hi);
                        }
                    }
                }
            }
            if record_s0_runs {
                lines.strong_runs_valid = true;
                lines.strong_runs_least = least;
                lines.strong_runs_band = Some(*band);
                lines.strong_runs_mode = (change_i, dark_i, reuse_mode == RmReuse::Peer);
            }
            lines.stage0_all4 = single_pass_all;
            lines.stage0_rc_pruned = false;
            lines.stage0_total_fine = 0;
            if !any_fine {
                lines.rc_weak_mask.clear();
                lines.diag_fine_mask.clear();
                return false;
            }
            match fine_mode {
                FineTileMode::All => {}
                FineTileMode::WitnessOnly => {
                    let tiles = super::frame_map::Tiles::new(band.tile, width, height);
                    let rule = super::frame_map::MapRule {
                        strong_pairs: least,
                        finest: band.finest,
                        checkerboards_exempt: false,
                        dot_pitch: None,
                    };
                    let mut any_coh = false;
                    for (wi, word_ref) in fine_tile_mask.iter_mut().enumerate() {
                        let mut w = *word_ref;
                        if w == 0 {
                            continue;
                        }
                        let mut kept_w = 0_u64;
                        let base_t = wi << 6;
                        while w != 0 {
                            let bit = w.trailing_zeros() as usize;
                            w &= w - 1;
                            let t = base_t + bit;
                            if t < tiles.count()
                                && super::frame_map::compact_tile_is_coherent(
                                    output, tiles, width, rule, t,
                                )
                            {
                                kept_w |= 1_u64 << bit;
                                any_coh = true;
                            }
                        }
                        *word_ref = kept_w;
                    }
                    if !any_coh {
                        lines.rc_weak_mask.clear();
                        lines.diag_fine_mask.clear();
                        return false;
                    }
                }
                FineTileMode::PresenceOnly => {
                    let tiles = super::frame_map::Tiles::new(band.tile, width, height);
                    let tile_count = tiles.count();
                    let rule = super::frame_map::MapRule {
                        strong_pairs: least,
                        finest: band.finest,
                        checkerboards_exempt: false,
                        dot_pitch: None,
                    };
                    let mut kept = vec![0_u64; tile_words];
                    let mut any_coh = false;
                    for (wi, &word) in fine_tile_mask.iter().enumerate() {
                        let mut w = word;
                        let base_t = wi << 6;
                        while w != 0 {
                            let bit = w.trailing_zeros() as usize;
                            w &= w - 1;
                            let t = base_t + bit;
                            if t < tile_count
                                && super::frame_map::compact_tile_is_coherent(
                                    output, tiles, width, rule, t,
                                )
                            {
                                kept[wi] |= 1_u64 << bit;
                                any_coh = true;
                                for (_, n) in tiles.neighbours(t) {
                                    if tile_mask_bit(fine_tile_mask, n) {
                                        kept[n >> 6] |= 1_u64 << (n & 63);
                                    }
                                }
                            }
                        }
                    }
                    fine_tile_mask.copy_from_slice(&kept);
                    if !any_coh {
                        lines.rc_weak_mask.clear();
                        lines.diag_fine_mask.clear();
                        return false;
                    }
                }
            }
            if !checkerboards_exempt || single_pass_all {
                lines.rc_weak_mask.clear();
                lines.diag_fine_mask.clear();
                return true;
            }

            // Coherent-Only Weak-Chain Pruning Theorem:
            // `dropped.two_directional` is only read when `exceeds(dropped.either)` holds.
            // Since `dropped.either <= total_fine`, whenever `!exceeds(total_fine)`, a tile's
            // `two_directional` flag can only affect `TileRole` / `presence` if the tile itself
            // is coherent (`Pattern` candidate) OR an 8-neighbor fine tile is coherent (`Edge`
            // candidate). Every other fine tile is guaranteed `TileRole::Dropped` regardless of
            // weak chains, so we prune them from weak passes while preserving `fine_tile_mask`
            // intact for exact `dropped.either` / `dropped.incoherent`.
            if fine_mode == FineTileMode::All
                && let Some(exceeds_fn) = prune_weak_if_not_exceeds
            {
                let tiles = super::frame_map::Tiles::new(band.tile, width, height);
                let tile_count = tiles.count();
                let tile_area = (side * side) as u64;
                let fine_tiles: u64 = fine_tile_mask
                    .iter()
                    .map(|&w| u64::from(w.count_ones()))
                    .sum();
                let upper_fine = fine_tiles.saturating_mul(tile_area);
                let total_fine_opt = if exceeds_fn(upper_fine) {
                    let mut exact_fine = 0_u64;
                    let mut exceeded = false;
                    'count_fine: for (wi, &word) in fine_tile_mask.iter().enumerate() {
                        let mut w = word;
                        let base_t = wi << 6;
                        while w != 0 {
                            let bit = w.trailing_zeros() as usize;
                            w &= w - 1;
                            let t = base_t + bit;
                            if t < tile_count {
                                exact_fine += count_tile_fine_pixels(
                                    output,
                                    width,
                                    height,
                                    side,
                                    tile_cols,
                                    t,
                                    min_fine_period,
                                );
                                if exceeds_fn(exact_fine) {
                                    exceeded = true;
                                    break 'count_fine;
                                }
                            }
                        }
                    }
                    (!exceeded).then_some(exact_fine)
                } else {
                    Some(upper_fine)
                };
                if let Some(total_fine) = total_fine_opt {
                    let strong_only_rule = super::frame_map::MapRule {
                        strong_pairs: least,
                        finest: band.finest,
                        checkerboards_exempt: false,
                        dot_pitch: None,
                    };
                    lines.rc_weak_mask.clear();
                    lines.rc_weak_mask.resize(tile_words, 0);
                    let mut any_weak_tile = false;
                    for (wi, &word) in fine_tile_mask.iter().enumerate() {
                        let mut w = word;
                        let base_t = wi << 6;
                        while w != 0 {
                            let bit = w.trailing_zeros() as usize;
                            w &= w - 1;
                            let t = base_t + bit;
                            if t < tile_count
                                && super::frame_map::compact_tile_is_coherent(
                                    output,
                                    tiles,
                                    width,
                                    strong_only_rule,
                                    t,
                                )
                            {
                                lines.rc_weak_mask[t >> 6] |= 1_u64 << (t & 63);
                                any_weak_tile = true;
                                for (_, n) in tiles.neighbours(t) {
                                    if tile_mask_bit(fine_tile_mask, n) {
                                        lines.rc_weak_mask[n >> 6] |= 1_u64 << (n & 63);
                                    }
                                }
                            }
                        }
                    }
                    lines.stage0_rc_pruned = true;
                    lines.stage0_total_fine = total_fine;
                    if !any_weak_tile {
                        lines.diag_fine_mask.clear();
                        return true;
                    }
                }
            }

            // Phase 2a (Rows & Cols weak): `!single_pass_all` only.
            {
                let mut miss_rc: [Vec<bool>; 2] = Default::default();
                let mut any_miss_rc = [false; 2];
                {
                    let rc_mask: &[u64] = if lines.stage0_rc_pruned {
                        &lines.rc_weak_mask
                    } else {
                        fine_tile_mask
                    };
                    for di in 0..2 {
                        let dir = DIRECTIONS[di];
                        let mut m = Vec::with_capacity(group_ub[di].len());
                        for (gi, &ub) in group_ub[di].iter().enumerate() {
                            let gs = gi * BAND_ROWS;
                            let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                            let need = !lines.rm_q.valid_groups[di][gi]
                                && ub >= min_weak_interior
                                && cache.spans[di][gs..ge].iter().any(Option::is_none)
                                && group_hits_fine_mask(
                                    dir,
                                    &lines.all[di][gs..ge],
                                    width,
                                    height,
                                    side,
                                    tile_cols,
                                    rc_mask,
                                );
                            if need {
                                any_miss_rc[di] = true;
                            }
                            m.push(need);
                        }
                        miss_rc[di] = m;
                    }
                }
                if any_miss_rc[0] || any_miss_rc[1] {
                    if scan_with_peer {
                        super::scan_q::scan_all4_full_q::<true>(
                            view,
                            width,
                            height,
                            scan_ql,
                            block_ranges,
                            block_cols,
                            any_miss_rc[0],
                            any_miss_rc[1],
                            false,
                            false,
                            &miss_rc[0],
                            &miss_rc[1],
                            &[],
                            &[],
                            true,
                            &mut lines.rm_q,
                        );
                    } else {
                        super::scan_q::scan_all4_full_q::<false>(
                            view,
                            width,
                            height,
                            ql,
                            block_ranges,
                            block_cols,
                            any_miss_rc[0],
                            any_miss_rc[1],
                            false,
                            false,
                            &miss_rc[0],
                            &miss_rc[1],
                            &[],
                            &[],
                            true,
                            &mut lines.rm_q,
                        );
                    }
                    for di in 0..2 {
                        if any_miss_rc[di] {
                            for (gi, &scanned) in miss_rc[di].iter().enumerate() {
                                if scanned {
                                    lines.rm_q.valid_groups[di][gi] = true;
                                }
                            }
                        }
                    }
                }
                for di in 0..2 {
                    let dir = DIRECTIONS[di];
                    let out = &mut output[di];
                    let stride = dir.stride(width);
                    let limits = ChainLimits::new(dir, band);
                    for (gi, &ub) in group_ub[di].iter().enumerate() {
                        if ub < min_weak_interior {
                            continue;
                        }
                        let gs = gi * BAND_ROWS;
                        let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                        for line_index in gs..ge {
                            if cache.spans[di][line_index].is_some() {
                                continue;
                            }
                            let line = lines.all[di][line_index];
                            let (seg_mask, seg_all) = {
                                let rc_mask: &[u64] = if lines.stage0_rc_pruned {
                                    &lines.rc_weak_mask
                                } else {
                                    fine_tile_mask
                                };
                                line_seg_mask(dir, line, width, height, side, tile_cols, rc_mask)
                            };
                            if !seg_all && (seg_mask[0] | seg_mask[1]) == 0 {
                                continue;
                            }
                            let (active_lo, active_hi) =
                                seg_mask_pixel_range(seg_mask, seg_all, line.length);
                            let first = line.pixel(dir, width, 0);
                            let slot = line_index;
                            let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi) = {
                                let (lane_q, l_lo, l_hi) = match dir {
                                    Direction::Rows => (
                                        &lines.rm_q.row_lanes[slot],
                                        lines.rm_q.row_lo[slot],
                                        lines.rm_q.row_hi[slot],
                                    ),
                                    _ => (
                                        &lines.rm_q.col_lanes[slot],
                                        lines.rm_q.col_lo[slot],
                                        lines.rm_q.col_hi[slot],
                                    ),
                                };
                                let (wl, wh, pl, ph) =
                                    lane_q.final_bounds(l_lo, l_hi, &lines.rm_q.peer_pool);
                                (lane_q.ambig, lane_q.peer_idx, wl, wh, pl, ph)
                            };
                            let use_peer_edges =
                                reuse_mode == RmReuse::Peer && peer_idx != u32::MAX;
                            let (edges_q, b_q) = if use_peer_edges {
                                (
                                    &mut lines.rm_q.peer_pool[peer_idx as usize].edges,
                                    (p_lo, p_hi),
                                )
                            } else {
                                let e = match dir {
                                    Direction::Rows => &mut lines.rm_q.row_lanes[slot].edges,
                                    _ => &mut lines.rm_q.col_lanes[slot].edges,
                                };
                                (e, (w_lo, w_hi))
                            };
                            if !ambig {
                                let raw_len =
                                    if edges_q.last().is_some_and(|e| e.at() == line.length) {
                                        edges_q.len() - 1
                                    } else {
                                        edges_q.len()
                                    };
                                if raw_len + 1 < min_edges {
                                    continue;
                                }
                            }
                            if let Some((w_lo, w_hi)) =
                                super::scan_q::probe_q_and_write_compact_chains(
                                    edges_q,
                                    ambig,
                                    b_q,
                                    view,
                                    first,
                                    stride,
                                    line.length,
                                    change_i,
                                    dark_i,
                                    limits,
                                    weak_least,
                                    least,
                                    super::scan_q::CompactWriteMode::WeakMasked {
                                        active_lo,
                                        active_hi,
                                        seg_mask: (!seg_all).then_some(seg_mask),
                                    },
                                    &mut exact_fast_scratch,
                                    out.as_mut_slice(),
                                    first,
                                    stride,
                                    None,
                                )
                            {
                                record_s0_span(&mut lines.s0_span[di][line_index], w_lo, w_hi);
                                mark_line_dirty_bands(
                                    &mut dirty_bands[di],
                                    dir,
                                    line.row,
                                    w_lo,
                                    w_hi,
                                );
                            }
                        }
                    }
                }
            }

            // Phase 2b (Exact Cols->DR/DL Checkerboard Pruning): `Rows` & `Cols` now hold exact
            // strong + weak runs and `DR`/`DL` hold exact strong runs. Prune `rc_mask` to
            // ONLY tiles satisfying `2 * rows_and_columns >= strong` (~90% eliminated on real video!).
            lines.diag_fine_mask.clear();
            lines.diag_fine_mask.resize(tile_words, 0);
            let mut any_diag_fine = false;
            {
                let rc_mask: &[u64] = if lines.stage0_rc_pruned {
                    &lines.rc_weak_mask
                } else {
                    fine_tile_mask
                };
                for (wi, &word) in rc_mask.iter().enumerate() {
                    let mut w = word;
                    let base_t = wi << 6;
                    while w != 0 {
                        let bit = w.trailing_zeros() as usize;
                        w &= w - 1;
                        let t = base_t + bit;
                        if tile_needs_diag_weak(
                            output,
                            width,
                            height,
                            side,
                            tile_cols,
                            t,
                            min_fine_period,
                            false,
                        ) {
                            lines.diag_fine_mask[wi] |= 1_u64 << bit;
                            any_diag_fine = true;
                        }
                    }
                }
            }
            if !any_diag_fine {
                return true;
            }

            // Phase 2c (DR & DL exact `All` ONLY on lines hitting `diag_fine_mask`, expanded ±1px).
            let mut miss_diag: [Vec<bool>; 2] = Default::default();
            let mut any_miss_d = [false; 2];
            for idx in 0..2 {
                let di = idx + 2;
                let dir = DIRECTIONS[di];
                let mut m = Vec::with_capacity(group_ub[di].len());
                for (gi, &ub) in group_ub[di].iter().enumerate() {
                    let gs = gi * BAND_ROWS;
                    let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                    let need = !lines.rm_q.valid_groups[di][gi]
                        && ub >= min_weak_interior
                        && cache.spans[di][gs..ge].iter().any(Option::is_none)
                        && group_hits_fine_mask(
                            dir,
                            &lines.all[di][gs..ge],
                            width,
                            height,
                            side,
                            tile_cols,
                            &lines.diag_fine_mask,
                        );
                    if need {
                        any_miss_d[idx] = true;
                    }
                    m.push(need);
                }
                miss_diag[idx] = m;
            }
            if any_miss_d[0] || any_miss_d[1] {
                if scan_with_peer {
                    super::scan_q::scan_all4_full_q::<true>(
                        view,
                        width,
                        height,
                        scan_ql,
                        block_ranges,
                        block_cols,
                        false,
                        false,
                        any_miss_d[0],
                        any_miss_d[1],
                        &[],
                        &[],
                        &miss_diag[0],
                        &miss_diag[1],
                        true,
                        &mut lines.rm_q,
                    );
                } else {
                    super::scan_q::scan_all4_full_q::<false>(
                        view,
                        width,
                        height,
                        ql,
                        block_ranges,
                        block_cols,
                        false,
                        false,
                        any_miss_d[0],
                        any_miss_d[1],
                        &[],
                        &[],
                        &miss_diag[0],
                        &miss_diag[1],
                        true,
                        &mut lines.rm_q,
                    );
                }
                for idx in 0..2 {
                    if any_miss_d[idx] {
                        for (gi, &scanned) in miss_diag[idx].iter().enumerate() {
                            if scanned {
                                lines.rm_q.valid_groups[idx + 2][gi] = true;
                            }
                        }
                    }
                }
            }
            for idx in 0..2 {
                let di = idx + 2;
                let dir = DIRECTIONS[di];
                let out = &mut output[di];
                let stride = dir.stride(width);
                let limits = ChainLimits::new(dir, band);
                for (gi, &ub) in group_ub[di].iter().enumerate() {
                    if ub < min_weak_interior {
                        continue;
                    }
                    let gs = gi * BAND_ROWS;
                    let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                    for line_index in gs..ge {
                        if cache.spans[di][line_index].is_some() {
                            continue;
                        }
                        let line = lines.all[di][line_index];
                        let (seg_mask, seg_all) = line_seg_mask(
                            dir,
                            line,
                            width,
                            height,
                            side,
                            tile_cols,
                            &lines.diag_fine_mask,
                        );
                        if !seg_all && (seg_mask[0] | seg_mask[1]) == 0 {
                            continue;
                        }
                        let (active_lo, active_hi) =
                            seg_mask_pixel_range(seg_mask, seg_all, line.length);
                        let first = line.pixel(dir, width, 0);
                        let slot = match dir {
                            Direction::DownLeft => line_index,
                            _ => {
                                if line_index < width {
                                    height - 1 + line_index
                                } else {
                                    height - 2 - (line_index - width)
                                }
                            }
                        };
                        let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi) = {
                            let (lane_q, l_lo, l_hi) = match dir {
                                Direction::DownRight => (
                                    &lines.rm_q.dr_lanes[slot],
                                    lines.rm_q.dr_lo[slot],
                                    lines.rm_q.dr_hi[slot],
                                ),
                                _ => (
                                    &lines.rm_q.dl_lanes[slot],
                                    lines.rm_q.dl_lo[slot],
                                    lines.rm_q.dl_hi[slot],
                                ),
                            };
                            let (wl, wh, pl, ph) =
                                lane_q.final_bounds(l_lo, l_hi, &lines.rm_q.peer_pool);
                            (lane_q.ambig, lane_q.peer_idx, wl, wh, pl, ph)
                        };
                        let use_peer_edges = reuse_mode == RmReuse::Peer && peer_idx != u32::MAX;
                        let (edges_q, b_q) = if use_peer_edges {
                            (
                                &mut lines.rm_q.peer_pool[peer_idx as usize].edges,
                                (p_lo, p_hi),
                            )
                        } else {
                            let e = match dir {
                                Direction::DownRight => &mut lines.rm_q.dr_lanes[slot].edges,
                                _ => &mut lines.rm_q.dl_lanes[slot].edges,
                            };
                            (e, (w_lo, w_hi))
                        };
                        if !ambig {
                            let raw_len = if edges_q.last().is_some_and(|e| e.at() == line.length) {
                                edges_q.len() - 1
                            } else {
                                edges_q.len()
                            };
                            if raw_len + 1 < min_edges {
                                continue;
                            }
                        }
                        if let Some((w_lo, w_hi)) = super::scan_q::probe_q_and_write_compact_chains(
                            edges_q,
                            ambig,
                            b_q,
                            view,
                            first,
                            stride,
                            line.length,
                            change_i,
                            dark_i,
                            limits,
                            weak_least,
                            least,
                            super::scan_q::CompactWriteMode::WeakMasked {
                                active_lo,
                                active_hi,
                                seg_mask: (!seg_all).then_some(seg_mask),
                            },
                            &mut exact_fast_scratch,
                            out.as_mut_slice(),
                            first,
                            stride,
                            None,
                        ) {
                            record_s0_span(&mut lines.s0_span[di][line_index], w_lo, w_hi);
                            mark_line_dirty_bands(&mut dirty_bands[di], dir, line.row, w_lo, w_hi);
                        }
                    }
                }
            }
            return true;
        }

        // Stage 1 (`earlier.is_some()`): Full-Line Peer Reuse + diff against Stage 0.
        let prev_cache = earlier.unwrap();
        let prior_fine: &[u64] = fine_mask_buf.as_deref().map_or(&[], Vec::as_slice);
        let rc_mask_s1: Option<&[u64]> = if lines.stage0_rc_pruned {
            Some(&lines.rc_weak_mask)
        } else if fine_mask_buf.is_some() {
            Some(prior_fine)
        } else {
            None
        };
        let min_needed_ub_dir = |di: usize, dir: Direction, gs: usize, ge: usize| -> usize {
            if !checkerboards_exempt {
                min_strong_interior
            } else if lines.stage0_all4 {
                min_weak_interior
            } else if di < 2 {
                match rc_mask_s1 {
                    None => min_weak_interior,
                    Some(rc_mask) => {
                        if !rc_mask.is_empty()
                            && group_hits_fine_mask(
                                dir,
                                &lines.all[di][gs..ge],
                                width,
                                height,
                                side,
                                tile_cols,
                                rc_mask,
                            )
                        {
                            min_weak_interior
                        } else {
                            min_strong_interior
                        }
                    }
                }
            } else if !lines.diag_fine_mask.is_empty()
                && group_hits_fine_mask(
                    dir,
                    &lines.all[di][gs..ge],
                    width,
                    height,
                    side,
                    tile_cols,
                    &lines.diag_fine_mask,
                )
            {
                min_weak_interior
            } else {
                min_strong_interior
            }
        };
        let mut miss_s1: [Vec<bool>; 4] = Default::default();
        let mut any_miss_s1 = [false; 4];
        for dir in DIRECTIONS {
            let di = dir.index();
            let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
            let mut m = Vec::with_capacity(gcount);
            for gi in 0..gcount {
                let gs = gi * BAND_ROWS;
                let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                let min_ub = min_needed_ub_dir(di, dir, gs, ge);
                let need = !group_skipped(dir, gi, &lines.spans[di])
                    && !lines.rm_q.valid_groups[di][gi]
                    && compact_group_ub(
                        dir,
                        gi,
                        &lines.spans[di],
                        block_ranges,
                        width,
                        height,
                        block_cols,
                        block_rows,
                        critical,
                    ) >= min_ub
                    && cache.spans[di][gs..ge].iter().any(Option::is_none);
                if need {
                    any_miss_s1[di] = true;
                }
                m.push(need);
            }
            miss_s1[di] = m;
        }
        let scanned_any_s1 = any_miss_s1.iter().any(|&v| v);
        if scanned_any_s1 {
            if scan_with_peer {
                super::scan_q::scan_all4_full_q::<true>(
                    view,
                    width,
                    height,
                    scan_ql,
                    block_ranges,
                    block_cols,
                    any_miss_s1[0],
                    any_miss_s1[1],
                    any_miss_s1[2],
                    any_miss_s1[3],
                    &miss_s1[0],
                    &miss_s1[1],
                    &miss_s1[2],
                    &miss_s1[3],
                    true,
                    &mut lines.rm_q,
                );
                for di in 0..4 {
                    if !any_miss_s1[di] {
                        continue;
                    }
                    for (gi, &scanned) in miss_s1[di].iter().enumerate() {
                        if scanned {
                            lines.rm_q.valid_groups[di][gi] = true;
                        }
                    }
                }
            } else {
                super::scan_q::scan_all4_full_q::<false>(
                    view,
                    width,
                    height,
                    ql,
                    block_ranges,
                    block_cols,
                    any_miss_s1[0],
                    any_miss_s1[1],
                    any_miss_s1[2],
                    any_miss_s1[3],
                    &miss_s1[0],
                    &miss_s1[1],
                    &miss_s1[2],
                    &miss_s1[3],
                    reuse_mode != RmReuse::None,
                    &mut lines.rm_q,
                );
                for di in 0..4 {
                    if !any_miss_s1[di] {
                        continue;
                    }
                    for (gi, &scanned) in miss_s1[di].iter().enumerate() {
                        if scanned {
                            lines.rm_q.valid_groups[di][gi] = true;
                        }
                    }
                }
            }
        }
        let mut stage1_new_fine = vec![0_u64; tile_words];
        let mut any_new_fine = false;
        let max_line_len = width.max(height);
        updated.clear();
        updated.resize(max_line_len, 0_u16);
        let s0_spans_ok = lines.s0_span_valid;
        let trust_probed = lines.rm_q.valid_least == least;
        let record_s1_runs = reuse_mode != RmReuse::None
            && lines.strong_runs_valid
            && lines.strong_runs_least == least
            && lines.strong_runs_band == Some(*band);
        if record_s1_runs {
            lines.s0_strong_runs_valid = true;
            lines.s0_strong_runs_mode = lines.strong_runs_mode;
            for di in 0..4 {
                lines.s0_line_strong_range[di].copy_from_slice(&lines.line_strong_range[di]);
            }
            lines.strong_runs_mode = (change_i, dark_i, reuse_mode == RmReuse::Peer);
        } else {
            lines.strong_runs_valid = false;
            lines.s0_strong_runs_valid = false;
        }
        for (dir, out) in DIRECTIONS.into_iter().zip(output.iter_mut()) {
            let di = dir.index();
            let stride = dir.stride(width);
            let limits = ChainLimits::new(dir, band);
            let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
            for gi in 0..gcount {
                if group_skipped(dir, gi, &lines.spans[di]) {
                    continue;
                }
                let gs = gi * BAND_ROWS;
                let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                if compact_group_ub(
                    dir,
                    gi,
                    &lines.spans[di],
                    block_ranges,
                    width,
                    height,
                    block_cols,
                    block_rows,
                    critical,
                ) < min_needed_ub_dir(di, dir, gs, ge)
                {
                    for line_index in gs..ge {
                        if record_s1_runs {
                            clear_line_strong_runs(&mut lines.line_strong_range[di], line_index);
                        }
                        let line = lines.all[di][line_index];
                        let (z_lo, z_hi) = if s0_spans_ok {
                            let (lo, hi) = lines.s0_span[di][line_index];
                            if lo >= hi {
                                continue;
                            }
                            lines.s0_span[di][line_index] = (u32::MAX, 0);
                            (lo as usize, (hi as usize).min(line.length))
                        } else {
                            (0, line.length)
                        };
                        let mut p = line.pixel(dir, width, z_lo);
                        for pos in z_lo..z_hi {
                            if out[p] != 0 {
                                out[p] = 0;
                                let (r, c) = match dir {
                                    Direction::Rows => (line.row, pos),
                                    Direction::Columns => (pos, line.column),
                                    Direction::DownRight => (line.row + pos, line.column + pos),
                                    Direction::DownLeft => (line.row + pos, line.column - pos),
                                };
                                mark_changed_tiles_rc(dirty, width, height, side, tile_cols, c, r);
                            }
                            p += stride;
                        }
                    }
                    continue;
                }
                let in_pair_rm = reuse_mode != RmReuse::None
                    && lines.rm_q.valid_has_peer
                    && lines.rm_q.valid_groups[di][gi];
                for line_index in gs..ge {
                    let line = lines.all[di][line_index];
                    if let Some((a, b, rise)) = prev_cache.spans[di][line_index]
                        && let Some((c, d, now)) = cache.spans[di][line_index]
                        && rise == now
                        && prev_cache.positions[a..b] == cache.positions[c..d]
                    {
                        continue;
                    }
                    let first = line.pixel(dir, width, 0);
                    let (s0_lo, s0_hi) = if s0_spans_ok {
                        let (lo, hi) = lines.s0_span[di][line_index];
                        (lo as usize, (hi as usize).min(line.length))
                    } else {
                        (0, line.length)
                    };
                    let mut diff_lo = 0_usize;
                    let mut diff_hi = line.length;
                    let clear_span: Option<(usize, usize)>;
                    if cache.restore(dir, line_index, &mut edges).is_some() {
                        write_compact_chains(
                            &edges,
                            limits,
                            least,
                            &mut updated[..line.length],
                            0,
                            1,
                        );
                        clear_span = Some((0, line.length));
                        if s0_spans_ok {
                            lines.s0_span[di][line_index] =
                                (0, u32::try_from(line.length).unwrap_or(u32::MAX));
                        }
                        if record_s1_runs {
                            commit_line_strong_runs(
                                &mut lines.line_strong_range[di],
                                &mut lines.active_strong_lines[di],
                                line_index,
                                0,
                                0,
                                true,
                            );
                        }
                    } else {
                        enum S1WeakMode {
                            None,
                            All,
                            Masked {
                                active_lo: usize,
                                active_hi: usize,
                                seg_mask: [u64; 2],
                            },
                        }
                        let slot = match dir {
                            Direction::Rows | Direction::Columns | Direction::DownLeft => {
                                line_index
                            }
                            Direction::DownRight => {
                                if line_index < width {
                                    height - 1 + line_index
                                } else {
                                    height - 2 - (line_index - width)
                                }
                            }
                        };
                        let (ambig, peer_idx, wide_probed, peer_probed, w_lo, w_hi, p_lo, p_hi) = {
                            let (lane_q, l_lo, l_hi) = match dir {
                                Direction::Rows => (
                                    &lines.rm_q.row_lanes[slot],
                                    lines.rm_q.row_lo[slot],
                                    lines.rm_q.row_hi[slot],
                                ),
                                Direction::Columns => (
                                    &lines.rm_q.col_lanes[slot],
                                    lines.rm_q.col_lo[slot],
                                    lines.rm_q.col_hi[slot],
                                ),
                                Direction::DownRight => (
                                    &lines.rm_q.dr_lanes[slot],
                                    lines.rm_q.dr_lo[slot],
                                    lines.rm_q.dr_hi[slot],
                                ),
                                Direction::DownLeft => (
                                    &lines.rm_q.dl_lanes[slot],
                                    lines.rm_q.dl_lo[slot],
                                    lines.rm_q.dl_hi[slot],
                                ),
                            };
                            let (wl, wh, pl, ph) =
                                lane_q.final_bounds(l_lo, l_hi, &lines.rm_q.peer_pool);
                            (
                                lane_q.ambig,
                                lane_q.peer_idx,
                                lane_q.wide_probed(),
                                lane_q.peer_probed(),
                                wl,
                                wh,
                                pl,
                                ph,
                            )
                        };
                        if in_pair_rm && !ambig && peer_idx == u32::MAX {
                            continue;
                        }
                        let s1_weak = if !checkerboards_exempt {
                            S1WeakMode::None
                        } else if lines.stage0_all4 {
                            S1WeakMode::All
                        } else if di < 2 {
                            match rc_mask_s1 {
                                None => S1WeakMode::All,
                                Some([]) => S1WeakMode::None,
                                Some(rc_mask) => {
                                    let (sm, sa) = line_seg_mask(
                                        dir, line, width, height, side, tile_cols, rc_mask,
                                    );
                                    if sa {
                                        S1WeakMode::All
                                    } else if (sm[0] | sm[1]) == 0 {
                                        S1WeakMode::None
                                    } else {
                                        let (active_lo, active_hi) =
                                            seg_mask_pixel_range(sm, false, line.length);
                                        S1WeakMode::Masked {
                                            active_lo,
                                            active_hi,
                                            seg_mask: sm,
                                        }
                                    }
                                }
                            }
                        } else if lines.diag_fine_mask.is_empty() {
                            S1WeakMode::None
                        } else {
                            let (sm, sa) = line_seg_mask(
                                dir,
                                line,
                                width,
                                height,
                                side,
                                tile_cols,
                                &lines.diag_fine_mask,
                            );
                            if sa {
                                S1WeakMode::All
                            } else if (sm[0] | sm[1]) == 0 {
                                S1WeakMode::None
                            } else {
                                let (active_lo, active_hi) =
                                    seg_mask_pixel_range(sm, false, line.length);
                                S1WeakMode::Masked {
                                    active_lo,
                                    active_hi,
                                    seg_mask: sm,
                                }
                            }
                        };
                        let min_req = if matches!(s1_weak, S1WeakMode::None) {
                            min_strong_edges
                        } else {
                            min_edges
                        };
                        let use_peer_edges = in_pair_rm && reuse_mode == RmReuse::Peer && !ambig;
                        let s1_probed = if use_peer_edges {
                            peer_probed
                        } else {
                            wide_probed
                        };
                        let s1_probed_clean = trust_probed
                            && !ambig
                            && matches!(s1_weak, S1WeakMode::None)
                            && s1_probed == 1;
                        let mut s0_guaranteed_zero = false;
                        let mut s1_guaranteed_zero = s1_probed_clean;
                        if s1_probed_clean && s0_spans_ok {
                            s0_guaranteed_zero = s0_lo >= s0_hi;
                        } else if in_pair_rm && !ambig {
                            let w_edges = match dir {
                                Direction::Rows => &lines.rm_q.row_lanes[slot].edges,
                                Direction::Columns => &lines.rm_q.col_lanes[slot].edges,
                                Direction::DownRight => &lines.rm_q.dr_lanes[slot].edges,
                                Direction::DownLeft => &lines.rm_q.dl_lanes[slot].edges,
                            };
                            let p_edges = &lines.rm_q.peer_pool[peer_idx as usize].edges;
                            let raw_of = |e: &[super::scan_q::EdgeQ]| {
                                if e.last().is_some_and(|x| x.at() == line.length) {
                                    e.len() - 1
                                } else {
                                    e.len()
                                }
                            };
                            let (s0_raw, s1_raw) = if reuse_mode == RmReuse::Peer {
                                (raw_of(w_edges), raw_of(p_edges))
                            } else {
                                (raw_of(p_edges), raw_of(w_edges))
                            };
                            s0_guaranteed_zero = (s0_spans_ok && s0_lo >= s0_hi)
                                || (prev_cache.spans[di][line_index].is_none()
                                    && s0_raw + 1 < min_req);
                            if s1_raw + 1 < min_req {
                                s1_guaranteed_zero = true;
                            }
                        } else if s0_spans_ok && s0_lo >= s0_hi {
                            s0_guaranteed_zero = true;
                        }
                        if s1_guaranteed_zero {
                            if record_s1_runs {
                                clear_line_strong_runs(
                                    &mut lines.line_strong_range[di],
                                    line_index,
                                );
                            }
                            if s0_guaranteed_zero {
                                continue;
                            }
                            if s0_spans_ok {
                                lines.s0_span[di][line_index] = (u32::MAX, 0);
                            }
                            let mut p = first + s0_lo * stride;
                            for pos in s0_lo..s0_hi {
                                if out[p] != 0 {
                                    out[p] = 0;
                                    let (r, c) = match dir {
                                        Direction::Rows => (line.row, pos),
                                        Direction::Columns => (pos, line.column),
                                        Direction::DownRight => (line.row + pos, line.column + pos),
                                        Direction::DownLeft => (line.row + pos, line.column - pos),
                                    };
                                    mark_changed_tiles_rc(
                                        dirty, width, height, side, tile_cols, c, r,
                                    );
                                }
                                p += stride;
                            }
                            continue;
                        }
                        let (edges_q, b_q) = if use_peer_edges {
                            (
                                &mut lines.rm_q.peer_pool[peer_idx as usize].edges,
                                (p_lo, p_hi),
                            )
                        } else {
                            let e = match dir {
                                Direction::Rows => &mut lines.rm_q.row_lanes[slot].edges,
                                Direction::Columns => &mut lines.rm_q.col_lanes[slot].edges,
                                Direction::DownRight => &mut lines.rm_q.dr_lanes[slot].edges,
                                Direction::DownLeft => &mut lines.rm_q.dl_lanes[slot].edges,
                            };
                            (e, (w_lo, w_hi))
                        };
                        let base_runs = lines.strong_runs[di].len();
                        let mut rec = super::scan_q::StrongRunRecorder {
                            runs: &mut lines.strong_runs[di],
                            base_len: base_runs,
                            overflow: false,
                        };
                        let wrote = match s1_weak {
                            S1WeakMode::All => super::scan_q::probe_q_and_write_compact_chains(
                                edges_q,
                                ambig,
                                b_q,
                                view,
                                first,
                                stride,
                                line.length,
                                change_i,
                                dark_i,
                                limits,
                                weak_least,
                                least,
                                super::scan_q::CompactWriteMode::All,
                                &mut exact_fast_scratch,
                                &mut updated[..line.length],
                                0,
                                1,
                                record_s1_runs.then_some(&mut rec),
                            ),
                            S1WeakMode::None => super::scan_q::probe_q_and_write_compact_chains(
                                edges_q,
                                ambig,
                                b_q,
                                view,
                                first,
                                stride,
                                line.length,
                                change_i,
                                dark_i,
                                limits,
                                weak_least,
                                least,
                                super::scan_q::CompactWriteMode::StrongOnlyNoMask,
                                &mut exact_fast_scratch,
                                &mut updated[..line.length],
                                0,
                                1,
                                record_s1_runs.then_some(&mut rec),
                            ),
                            S1WeakMode::Masked { .. } if ambig => {
                                super::scan_q::probe_q_and_write_compact_chains(
                                    edges_q,
                                    true,
                                    b_q,
                                    view,
                                    first,
                                    stride,
                                    line.length,
                                    change_i,
                                    dark_i,
                                    limits,
                                    weak_least,
                                    least,
                                    super::scan_q::CompactWriteMode::All,
                                    &mut exact_fast_scratch,
                                    &mut updated[..line.length],
                                    0,
                                    1,
                                    record_s1_runs.then_some(&mut rec),
                                )
                            }
                            S1WeakMode::Masked {
                                active_lo,
                                active_hi,
                                seg_mask,
                            } => {
                                let raw_len =
                                    if edges_q.last().is_some_and(|e| e.at() == line.length) {
                                        edges_q.len() - 1
                                    } else {
                                        edges_q.len()
                                    };
                                let has_strong = raw_len + 1 >= min_strong_edges
                                    && !(trust_probed && s1_probed == 1);
                                let seg_chunks =
                                    (seg_mask[0].count_ones() + seg_mask[1].count_ones()) as usize;
                                let total_chunks = line.length.div_ceil(16);
                                if !has_strong {
                                    super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        false,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::WeakMasked {
                                            active_lo,
                                            active_hi,
                                            seg_mask: Some(seg_mask),
                                        },
                                        &mut exact_fast_scratch,
                                        &mut updated[..line.length],
                                        0,
                                        1,
                                        None,
                                    )
                                } else if seg_chunks * 3 >= total_chunks {
                                    super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        false,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::StrongPlusWeakMasked {
                                            active_lo,
                                            active_hi,
                                            seg_mask: Some(seg_mask),
                                        },
                                        &mut exact_fast_scratch,
                                        &mut updated[..line.length],
                                        0,
                                        1,
                                        record_s1_runs.then_some(&mut rec),
                                    )
                                } else {
                                    let wrote_s = super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        false,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::StrongOnlyNoMask,
                                        &mut exact_fast_scratch,
                                        &mut updated[..line.length],
                                        0,
                                        1,
                                        record_s1_runs.then_some(&mut rec),
                                    );
                                    let wrote_w = super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        false,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::WeakMasked {
                                            active_lo,
                                            active_hi,
                                            seg_mask: Some(seg_mask),
                                        },
                                        &mut exact_fast_scratch,
                                        &mut updated[..line.length],
                                        0,
                                        1,
                                        None,
                                    );
                                    match (wrote_s, wrote_w) {
                                        (Some((a, b)), Some((c, d))) => Some((a.min(c), b.max(d))),
                                        (Some(s), None) | (None, Some(s)) => Some(s),
                                        (None, None) => None,
                                    }
                                }
                            }
                        };
                        let rec_overflow = rec.overflow;
                        let new_runs = lines.strong_runs[di].len();
                        if record_s1_runs {
                            commit_line_strong_runs(
                                &mut lines.line_strong_range[di],
                                &mut lines.active_strong_lines[di],
                                line_index,
                                base_runs,
                                new_runs,
                                rec_overflow,
                            );
                        }
                        clear_span = wrote;
                        if s0_spans_ok {
                            lines.s0_span[di][line_index] =
                                wrote.map_or((u32::MAX, 0), |(a, b)| {
                                    (
                                        u32::try_from(a).unwrap_or(u32::MAX),
                                        u32::try_from(b).unwrap_or(u32::MAX),
                                    )
                                });
                        }
                        if s0_guaranteed_zero && wrote.is_none() {
                            continue;
                        }
                        if let Some((w_lo, w_hi)) = wrote {
                            mark_line_dirty_bands(&mut dirty_bands[di], dir, line.row, w_lo, w_hi);
                            if s0_guaranteed_zero {
                                diff_lo = w_lo;
                                diff_hi = w_hi;
                            } else if s0_spans_ok {
                                diff_lo = s0_lo.min(w_lo);
                                diff_hi = s0_hi.max(w_hi).min(line.length);
                            }
                        } else if s0_spans_ok {
                            diff_lo = s0_lo;
                            diff_hi = s0_hi;
                        }
                    }
                    let mut p = first + diff_lo * stride;
                    let mut wrote_nonzero = false;
                    for (pos, &value) in (diff_lo..diff_hi).zip(&updated[diff_lo..diff_hi]) {
                        if out[p] != value {
                            out[p] = value;
                            wrote_nonzero |= value != 0;
                            let (r, c) = match dir {
                                Direction::Rows => (line.row, pos),
                                Direction::Columns => (pos, line.column),
                                Direction::DownRight => (line.row + pos, line.column + pos),
                                Direction::DownLeft => (line.row + pos, line.column - pos),
                            };
                            mark_changed_tiles_rc(dirty, width, height, side, tile_cols, c, r);
                            if checkerboards_exempt
                                && value >= 32768
                                && (value & 0x3fff) >= min_fine_period
                            {
                                let t = if side == 16 {
                                    (r >> 4) * tile_cols + (c >> 4)
                                } else {
                                    (r / side) * tile_cols + (c / side)
                                };
                                let had_rc_weak = if lines.stage0_rc_pruned {
                                    !lines.rc_weak_mask.is_empty()
                                        && tile_mask_bit(&lines.rc_weak_mask, t)
                                } else {
                                    !prior_fine.is_empty() && tile_mask_bit(prior_fine, t)
                                };
                                if !had_rc_weak {
                                    stage1_new_fine[t >> 6] |= 1_u64 << (t & 63);
                                    any_new_fine = true;
                                }
                            }
                        }
                        p += stride;
                    }
                    if let Some((cl_lo, cl_hi)) = clear_span {
                        updated[cl_lo..cl_hi].fill(0);
                    }
                    if wrote_nonzero {
                        mark_line_dirty_bands(
                            &mut dirty_bands[di],
                            dir,
                            line.row,
                            diff_lo,
                            diff_hi,
                        );
                    }
                }
            }
        }
        let mut any_stage1_backfill = false;
        if checkerboards_exempt && !lines.stage0_all4 {
            if lines.stage0_rc_pruned {
                let tiles = super::frame_map::Tiles::new(band.tile, width, height);
                let tile_count = tiles.count();
                let dirty_tiles: u64 = dirty.iter().filter(|&&d| d).count() as u64;
                let need_all_pruned = match prune_weak_if_not_exceeds {
                    None => true,
                    Some(exceeds_fn) => {
                        let ub_total = lines
                            .stage0_total_fine
                            .saturating_add(dirty_tiles.saturating_mul((side * side) as u64));
                        if exceeds_fn(ub_total) {
                            let mut exact_total = 0_u64;
                            let mut exceeded = false;
                            for (t, &is_dirty) in dirty.iter().enumerate().take(tile_count) {
                                if is_dirty
                                    || (!prior_fine.is_empty() && tile_mask_bit(prior_fine, t))
                                {
                                    exact_total += count_tile_fine_pixels(
                                        output,
                                        width,
                                        height,
                                        side,
                                        tile_cols,
                                        t,
                                        min_fine_period,
                                    );
                                    if exceeds_fn(exact_total) {
                                        exceeded = true;
                                        break;
                                    }
                                }
                            }
                            exceeded
                        } else {
                            false
                        }
                    }
                };
                if need_all_pruned {
                    for (wi, &word) in prior_fine.iter().enumerate() {
                        let had = lines.rc_weak_mask.get(wi).copied().unwrap_or(0);
                        let mut missing = word & !had;
                        let base_t = wi << 6;
                        while missing != 0 {
                            let bit = missing.trailing_zeros() as usize;
                            missing &= missing - 1;
                            let t = base_t + bit;
                            if t < tile_count {
                                stage1_new_fine[wi] |= 1_u64 << bit;
                                dirty[t] = true;
                                any_new_fine = true;
                            }
                        }
                    }
                } else if dirty_tiles > 0 {
                    let strong_only_rule = super::frame_map::MapRule {
                        strong_pairs: least,
                        finest: band.finest,
                        checkerboards_exempt: false,
                        dot_pitch: None,
                    };
                    let mut newly_coh_needed = Vec::new();
                    for (t, &is_dirty) in dirty.iter().enumerate() {
                        if is_dirty
                            && super::frame_map::compact_tile_is_coherent(
                                output,
                                tiles,
                                width,
                                strong_only_rule,
                                t,
                            )
                        {
                            newly_coh_needed.push(t);
                            for (_, n) in tiles.neighbours(t) {
                                if dirty[n]
                                    || (!prior_fine.is_empty() && tile_mask_bit(prior_fine, n))
                                {
                                    newly_coh_needed.push(n);
                                }
                            }
                        }
                    }
                    for t in newly_coh_needed {
                        let had =
                            !lines.rc_weak_mask.is_empty() && tile_mask_bit(&lines.rc_weak_mask, t);
                        if !had {
                            stage1_new_fine[t >> 6] |= 1_u64 << (t & 63);
                            dirty[t] = true;
                            any_new_fine = true;
                        }
                    }
                }
            }
            // 1. Backfill Rows & Cols weak runs if Stage 0 didn't already write all 4 directions.
            if any_new_fine {
                let mut miss_nf: [Vec<bool>; 2] = Default::default();
                let mut any_miss_nf = [false; 2];
                for di in 0..2 {
                    let dir = DIRECTIONS[di];
                    let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
                    let mut m = Vec::with_capacity(gcount);
                    for (gi, &s1_missed) in miss_s1[di].iter().enumerate().take(gcount) {
                        let gs = gi * BAND_ROWS;
                        let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                        let need = !lines.rm_q.valid_groups[di][gi]
                            && !s1_missed
                            && compact_group_ub(
                                dir,
                                gi,
                                &lines.spans[di],
                                block_ranges,
                                width,
                                height,
                                block_cols,
                                block_rows,
                                critical,
                            ) >= min_weak_interior
                            && group_hits_fine_mask(
                                dir,
                                &lines.all[di][gs..ge],
                                width,
                                height,
                                side,
                                tile_cols,
                                &stage1_new_fine,
                            );
                        if need {
                            any_miss_nf[di] = true;
                        }
                        m.push(need);
                    }
                    miss_nf[di] = m;
                }
                if any_miss_nf[0] || any_miss_nf[1] {
                    any_stage1_backfill = true;
                    super::scan_q::scan_all4_full_q::<false>(
                        view,
                        width,
                        height,
                        ql,
                        block_ranges,
                        block_cols,
                        any_miss_nf[0],
                        any_miss_nf[1],
                        false,
                        false,
                        &miss_nf[0],
                        &miss_nf[1],
                        &[],
                        &[],
                        true,
                        &mut lines.rm_q,
                    );
                }
                if lines.stage0_rc_pruned {
                    if lines.rc_weak_mask.len() < tile_words {
                        lines.rc_weak_mask.resize(tile_words, 0);
                    }
                    for (dst, &src) in lines.rc_weak_mask.iter_mut().zip(&stage1_new_fine) {
                        *dst |= src;
                    }
                }
                for di in 0..2 {
                    let dir = DIRECTIONS[di];
                    let out = &mut output[di];
                    let stride = dir.stride(width);
                    let limits = ChainLimits::new(dir, band);
                    let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
                    for gi in 0..gcount {
                        if compact_group_ub(
                            dir,
                            gi,
                            &lines.spans[di],
                            block_ranges,
                            width,
                            height,
                            block_cols,
                            block_rows,
                            critical,
                        ) < min_weak_interior
                        {
                            continue;
                        }
                        let gs = gi * BAND_ROWS;
                        let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                        let in_pair_rm = reuse_mode != RmReuse::None
                            && lines.rm_q.valid_has_peer
                            && lines.rm_q.valid_groups[di][gi];
                        for line_index in gs..ge {
                            if cache.spans[di][line_index].is_some() {
                                continue;
                            }
                            let line = lines.all[di][line_index];
                            let (seg_mask, seg_all) = line_seg_mask(
                                dir,
                                line,
                                width,
                                height,
                                side,
                                tile_cols,
                                &stage1_new_fine,
                            );
                            if !seg_all && (seg_mask[0] | seg_mask[1]) == 0 {
                                continue;
                            }
                            let (active_lo, active_hi) =
                                seg_mask_pixel_range(seg_mask, seg_all, line.length);
                            let first = line.pixel(dir, width, 0);
                            let slot = line_index;
                            let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi) = {
                                let (lane_q, l_lo, l_hi) = match dir {
                                    Direction::Rows => (
                                        &lines.rm_q.row_lanes[slot],
                                        lines.rm_q.row_lo[slot],
                                        lines.rm_q.row_hi[slot],
                                    ),
                                    _ => (
                                        &lines.rm_q.col_lanes[slot],
                                        lines.rm_q.col_lo[slot],
                                        lines.rm_q.col_hi[slot],
                                    ),
                                };
                                let (wl, wh, pl, ph) =
                                    lane_q.final_bounds(l_lo, l_hi, &lines.rm_q.peer_pool);
                                (lane_q.ambig, lane_q.peer_idx, wl, wh, pl, ph)
                            };
                            let (edges_q, b_q) = if in_pair_rm
                                && reuse_mode == RmReuse::Peer
                                && !ambig
                                && peer_idx != u32::MAX
                            {
                                (
                                    &mut lines.rm_q.peer_pool[peer_idx as usize].edges,
                                    (p_lo, p_hi),
                                )
                            } else {
                                let e = match dir {
                                    Direction::Rows => &mut lines.rm_q.row_lanes[slot].edges,
                                    _ => &mut lines.rm_q.col_lanes[slot].edges,
                                };
                                (e, (w_lo, w_hi))
                            };
                            if ambig {
                                if let Some((w_lo, w_hi)) =
                                    super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        true,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::All,
                                        &mut exact_fast_scratch,
                                        &mut updated[..line.length],
                                        0,
                                        1,
                                        None,
                                    )
                                {
                                    let c_lo = active_lo.max(w_lo);
                                    let c_hi = active_hi.min(w_hi);
                                    let mut p = first + c_lo * stride;
                                    let mut wrote_any = false;
                                    for (pos, &value) in (c_lo..c_hi).zip(&updated[c_lo..c_hi]) {
                                        let c = pos >> 4;
                                        if (seg_all
                                            || c >= 128
                                            || ((seg_mask[c >> 6] >> (c & 63)) & 1) != 0)
                                            && out[p] < 32768
                                            && out[p] != value
                                        {
                                            out[p] = value;
                                            wrote_any = true;
                                        }
                                        p += stride;
                                    }
                                    if wrote_any {
                                        if s0_spans_ok {
                                            record_s0_span(
                                                &mut lines.s0_span[di][line_index],
                                                c_lo,
                                                c_hi,
                                            );
                                        }
                                        mark_line_dirty_bands(
                                            &mut dirty_bands[di],
                                            dir,
                                            line.row,
                                            c_lo,
                                            c_hi,
                                        );
                                    }
                                    updated[w_lo..w_hi].fill(0);
                                }
                            } else {
                                let raw_len =
                                    if edges_q.last().is_some_and(|e| e.at() == line.length) {
                                        edges_q.len() - 1
                                    } else {
                                        edges_q.len()
                                    };
                                if raw_len + 1 < min_edges {
                                    continue;
                                }
                                if let Some((w_lo, w_hi)) =
                                    super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        false,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::WeakMasked {
                                            active_lo,
                                            active_hi,
                                            seg_mask: (!seg_all).then_some(seg_mask),
                                        },
                                        &mut exact_fast_scratch,
                                        out.as_mut_slice(),
                                        first,
                                        stride,
                                        None,
                                    )
                                {
                                    if s0_spans_ok {
                                        record_s0_span(
                                            &mut lines.s0_span[di][line_index],
                                            w_lo,
                                            w_hi,
                                        );
                                    }
                                    mark_line_dirty_bands(
                                        &mut dirty_bands[di],
                                        dir,
                                        line.row,
                                        w_lo,
                                        w_hi,
                                    );
                                }
                            }
                        }
                    }
                }
            }

            // 2. Backfill DR & DL exact `All` on any dirty tile not yet in `lines.diag_fine_mask`
            // that now has `fine > 0 && 2 * rows_and_columns >= strong`.
            let mut stage1_diag_backfill = vec![0_u64; tile_words];
            let mut any_diag_backfill = false;
            for (t, &is_dirty) in dirty.iter().enumerate() {
                if !is_dirty {
                    continue;
                }
                if !lines.diag_fine_mask.is_empty() && tile_mask_bit(&lines.diag_fine_mask, t) {
                    continue;
                }
                if tile_needs_diag_weak(
                    output,
                    width,
                    height,
                    side,
                    tile_cols,
                    t,
                    min_fine_period,
                    true,
                ) {
                    stage1_diag_backfill[t >> 6] |= 1_u64 << (t & 63);
                    any_diag_backfill = true;
                }
            }
            if any_diag_backfill {
                if lines.diag_fine_mask.len() < tile_words {
                    lines.diag_fine_mask.resize(tile_words, 0);
                }
                for (dst, &src) in lines.diag_fine_mask.iter_mut().zip(&stage1_diag_backfill) {
                    *dst |= src;
                }
                let mut miss_df: [Vec<bool>; 2] = Default::default();
                let mut any_miss_df = [false; 2];
                for idx in 0..2 {
                    let di = idx + 2;
                    let dir = DIRECTIONS[di];
                    let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
                    let mut m = Vec::with_capacity(gcount);
                    for (gi, &s1_missed) in miss_s1[di].iter().enumerate().take(gcount) {
                        let gs = gi * BAND_ROWS;
                        let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                        let need = !lines.rm_q.valid_groups[di][gi]
                            && !s1_missed
                            && compact_group_ub(
                                dir,
                                gi,
                                &lines.spans[di],
                                block_ranges,
                                width,
                                height,
                                block_cols,
                                block_rows,
                                critical,
                            ) >= min_weak_interior
                            && group_hits_fine_mask(
                                dir,
                                &lines.all[di][gs..ge],
                                width,
                                height,
                                side,
                                tile_cols,
                                &stage1_diag_backfill,
                            );
                        if need {
                            any_miss_df[idx] = true;
                        }
                        m.push(need);
                    }
                    miss_df[idx] = m;
                }
                if any_miss_df[0] || any_miss_df[1] {
                    any_stage1_backfill = true;
                    super::scan_q::scan_all4_full_q::<false>(
                        view,
                        width,
                        height,
                        ql,
                        block_ranges,
                        block_cols,
                        false,
                        false,
                        any_miss_df[0],
                        any_miss_df[1],
                        &[],
                        &[],
                        &miss_df[0],
                        &miss_df[1],
                        true,
                        &mut lines.rm_q,
                    );
                }
                for idx in 0..2 {
                    let di = idx + 2;
                    let dir = DIRECTIONS[di];
                    let out = &mut output[di];
                    let stride = dir.stride(width);
                    let limits = ChainLimits::new(dir, band);
                    let gcount = lines.all[di].len().div_ceil(BAND_ROWS);
                    for gi in 0..gcount {
                        if compact_group_ub(
                            dir,
                            gi,
                            &lines.spans[di],
                            block_ranges,
                            width,
                            height,
                            block_cols,
                            block_rows,
                            critical,
                        ) < min_weak_interior
                        {
                            continue;
                        }
                        let gs = gi * BAND_ROWS;
                        let ge = (gs + BAND_ROWS).min(lines.all[di].len());
                        let in_pair_rm = reuse_mode != RmReuse::None
                            && lines.rm_q.valid_has_peer
                            && lines.rm_q.valid_groups[di][gi];
                        for line_index in gs..ge {
                            if cache.spans[di][line_index].is_some() {
                                continue;
                            }
                            let line = lines.all[di][line_index];
                            let (seg_mask, seg_all) = line_seg_mask(
                                dir,
                                line,
                                width,
                                height,
                                side,
                                tile_cols,
                                &stage1_diag_backfill,
                            );
                            if !seg_all && (seg_mask[0] | seg_mask[1]) == 0 {
                                continue;
                            }
                            let (active_lo, active_hi) =
                                seg_mask_pixel_range(seg_mask, seg_all, line.length);
                            let first = line.pixel(dir, width, 0);
                            let slot = match dir {
                                Direction::DownLeft => line_index,
                                _ => {
                                    if line_index < width {
                                        height - 1 + line_index
                                    } else {
                                        height - 2 - (line_index - width)
                                    }
                                }
                            };
                            let (ambig, peer_idx, w_lo, w_hi, p_lo, p_hi) = {
                                let (lane_q, l_lo, l_hi) = match dir {
                                    Direction::DownRight => (
                                        &lines.rm_q.dr_lanes[slot],
                                        lines.rm_q.dr_lo[slot],
                                        lines.rm_q.dr_hi[slot],
                                    ),
                                    _ => (
                                        &lines.rm_q.dl_lanes[slot],
                                        lines.rm_q.dl_lo[slot],
                                        lines.rm_q.dl_hi[slot],
                                    ),
                                };
                                let (wl, wh, pl, ph) =
                                    lane_q.final_bounds(l_lo, l_hi, &lines.rm_q.peer_pool);
                                (lane_q.ambig, lane_q.peer_idx, wl, wh, pl, ph)
                            };
                            let (edges_q, b_q) = if in_pair_rm
                                && reuse_mode == RmReuse::Peer
                                && !ambig
                                && peer_idx != u32::MAX
                            {
                                (
                                    &mut lines.rm_q.peer_pool[peer_idx as usize].edges,
                                    (p_lo, p_hi),
                                )
                            } else {
                                let e = match dir {
                                    Direction::DownRight => &mut lines.rm_q.dr_lanes[slot].edges,
                                    _ => &mut lines.rm_q.dl_lanes[slot].edges,
                                };
                                (e, (w_lo, w_hi))
                            };
                            if ambig {
                                if let Some((w_lo, w_hi)) =
                                    super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        true,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::All,
                                        &mut exact_fast_scratch,
                                        &mut updated[..line.length],
                                        0,
                                        1,
                                        None,
                                    )
                                {
                                    let c_lo = active_lo.max(w_lo);
                                    let c_hi = active_hi.min(w_hi);
                                    let mut p = first + c_lo * stride;
                                    let mut wrote_any = false;
                                    for (pos, &value) in (c_lo..c_hi).zip(&updated[c_lo..c_hi]) {
                                        let c = pos >> 4;
                                        if (seg_all
                                            || c >= 128
                                            || ((seg_mask[c >> 6] >> (c & 63)) & 1) != 0)
                                            && out[p] < 32768
                                            && out[p] != value
                                        {
                                            out[p] = value;
                                            wrote_any = true;
                                        }
                                        p += stride;
                                    }
                                    if wrote_any {
                                        if s0_spans_ok {
                                            record_s0_span(
                                                &mut lines.s0_span[di][line_index],
                                                c_lo,
                                                c_hi,
                                            );
                                        }
                                        mark_line_dirty_bands(
                                            &mut dirty_bands[di],
                                            dir,
                                            line.row,
                                            c_lo,
                                            c_hi,
                                        );
                                    }
                                    updated[w_lo..w_hi].fill(0);
                                }
                            } else {
                                let raw_len =
                                    if edges_q.last().is_some_and(|e| e.at() == line.length) {
                                        edges_q.len() - 1
                                    } else {
                                        edges_q.len()
                                    };
                                if raw_len + 1 < min_edges {
                                    continue;
                                }
                                if let Some((w_lo, w_hi)) =
                                    super::scan_q::probe_q_and_write_compact_chains(
                                        edges_q,
                                        false,
                                        b_q,
                                        view,
                                        first,
                                        stride,
                                        line.length,
                                        change_i,
                                        dark_i,
                                        limits,
                                        weak_least,
                                        least,
                                        super::scan_q::CompactWriteMode::WeakMasked {
                                            active_lo,
                                            active_hi,
                                            seg_mask: (!seg_all).then_some(seg_mask),
                                        },
                                        &mut exact_fast_scratch,
                                        out.as_mut_slice(),
                                        first,
                                        stride,
                                        None,
                                    )
                                {
                                    if s0_spans_ok {
                                        record_s0_span(
                                            &mut lines.s0_span[di][line_index],
                                            w_lo,
                                            w_hi,
                                        );
                                    }
                                    mark_line_dirty_bands(
                                        &mut dirty_bands[di],
                                        dir,
                                        line.row,
                                        w_lo,
                                        w_hi,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        if scanned_any_s1 || any_stage1_backfill {
            lines.rm_q.valid_plane_ptr = 0;
        }
        return true;
    }

    // Legacy fallback for HDR (`q_limits_opt.is_none()`), narrow frames, or `least < LEAST_PAIRS`.
    lines.s0_span_valid = false;
    lines.strong_runs_valid = false;
    lines.s0_strong_runs_valid = false;
    let plane: &[u32] = if materialized_buf.is_empty() {
        view.oracle.materialize_into(&mut materialized_buf)
    } else {
        materialized_buf.as_slice()
    };
    let mut rm_active: [Vec<bool>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    if use_row_major {
        let (change, dark) = fast.unwrap();
        let mut any_dir = [false; 4];
        for dir in [
            Direction::Columns,
            Direction::DownRight,
            Direction::DownLeft,
        ] {
            let dir_idx = dir.index();
            let dir_spans = &lines.spans[dir_idx];
            let active: Vec<bool> = lines.all[dir_idx]
                .chunks(BAND_ROWS)
                .enumerate()
                .map(|(gi, group)| {
                    if group_skipped(dir, gi, dir_spans) {
                        return false;
                    }
                    let spans = &cache.spans[dir_idx][gi * BAND_ROWS..][..group.len()];
                    spans.iter().any(Option::is_none)
                })
                .collect();
            any_dir[dir_idx] = active.iter().any(|&v| v);
            rm_active[dir_idx] = active;
        }
        if any_dir[Direction::Columns.index()]
            || any_dir[Direction::DownRight.index()]
            || any_dir[Direction::DownLeft.index()]
        {
            super::scan_fast::scan_cols_and_diags_row_major_fast::<false>(
                plane,
                width,
                height,
                super::scan_fast::FastLaneLimits::new(change, dark, u32::MAX),
                block_ranges,
                block_cols,
                any_dir[Direction::Columns.index()],
                any_dir[Direction::DownRight.index()],
                any_dir[Direction::DownLeft.index()],
                &rm_active[Direction::Columns.index()],
                &rm_active[Direction::DownRight.index()],
                &rm_active[Direction::DownLeft.index()],
                &mut lines.rm_fast,
            );
        }
    }
    mark_all_compact_bands_dirty(dirty_bands, valid_dims, width, height, plane_len);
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
        let rm_dir = use_row_major && dir != Direction::Rows;
        let dir_idx = dir.index();
        let group_count = lines.all[dir_idx].len().div_ceil(BAND_ROWS);
        for group_index in 0..group_count {
            let group_start = group_index * BAND_ROWS;
            let group_end = (group_start + BAND_ROWS).min(lines.all[dir_idx].len());
            let group_len = group_end - group_start;
            if group_skipped(dir, group_index, &lines.spans[dir_idx]) {
                continue;
            }
            let spans = &cache.spans[dir_idx][group_start..group_end];
            let mut offsets = [0; BAND_ROWS];
            let missing = !rm_dir && dir != Direction::Rows && spans.iter().any(Option::is_none);
            let vector = missing
                && group_len == BAND_ROWS
                && fast.is_some_and(|(change, dark)| {
                    lane_group(
                        plane,
                        width,
                        dir,
                        &lines.all[dir_idx][group_start..group_end],
                        LaneLimits::new(change, dark, u32::MAX),
                        2 * LEAST_PAIRS,
                        None,
                        &mut scanners,
                    )
                });
            if missing && !vector {
                let mut length = 0;
                for (offset, line) in offsets
                    .iter_mut()
                    .zip(&lines.all[dir_idx][group_start..group_end])
                {
                    *offset = length;
                    length += line.length;
                }
                gathered.resize(length, 0);
                gather_group(
                    dir,
                    plane,
                    width,
                    &lines.all[dir_idx][group_start..group_end],
                    &offsets,
                    &mut gathered,
                );
            }
            for i in 0..group_len {
                let line_index = group_start + i;
                let line = lines.all[dir_idx][line_index];
                if let Some(prev) = earlier
                    && let Some((a, b, rise)) = prev.spans[dir_idx][line_index]
                    && let Some((c, d, now)) = spans[i]
                    && rise == now
                    && prev.positions[a..b] == cache.positions[c..d]
                {
                    continue;
                }
                let first = line.pixel(dir, width, 0);
                let restored = cache.restore(dir, line_index, &mut edges).is_some();
                if !restored && rm_dir {
                    let (target, out_base, out_step) = if earlier.is_some() {
                        updated.clear();
                        updated.resize(line.length, 0u16);
                        (updated.as_mut_slice(), 0, 1)
                    } else {
                        (out.as_mut_slice(), first, stride)
                    };
                    let (rm_lane, lane_lo, lane_hi) = match dir {
                        Direction::Columns => (
                            &mut lines.rm_fast.col_lanes[line_index],
                            lines.rm_fast.col_lo[line_index],
                            lines.rm_fast.col_hi[line_index],
                        ),
                        Direction::DownRight => {
                            let d = if line_index < width {
                                height - 1 + line_index
                            } else {
                                height - 2 - (line_index - width)
                            };
                            (
                                &mut lines.rm_fast.dr_lanes[d],
                                lines.rm_fast.dr_lo[d],
                                lines.rm_fast.dr_hi[d],
                            )
                        }
                        Direction::DownLeft => (
                            &mut lines.rm_fast.dl_lanes[line_index],
                            lines.rm_fast.dl_lo[line_index],
                            lines.rm_fast.dl_hi[line_index],
                        ),
                        Direction::Rows => unreachable!(),
                    };
                    if rm_lane.edges.len() + 1 >= min_edges {
                        let (w_lo, w_hi, _, _) =
                            rm_lane.final_bounds(lane_lo, lane_hi, &lines.rm_fast.peer_pool);
                        let _ = super::scan_fast::probe_and_write_compact_chains_fast(
                            &mut rm_lane.edges,
                            plane,
                            first,
                            stride,
                            line.length,
                            (w_lo, w_hi),
                            limits,
                            weak_least,
                            least,
                            target,
                            out_base,
                            out_step,
                        );
                    }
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
                    continue;
                }
                let exact: &[Edge] = if restored {
                    &edges
                } else if vector {
                    &scanners[i].edges
                } else if dir == Direction::Rows
                    && let Some((change, dark)) = fast
                {
                    let input = &plane[line.row * width..][..width];
                    let row_blocks = block_ranges.map(|r| {
                        let by = line.row / BAND_ROWS;
                        &r[by * block_cols..(by + 1) * block_cols]
                    });
                    let _ = find_edges_absolute_raw(
                        input,
                        change,
                        dark,
                        u32::MAX,
                        row_blocks,
                        &mut edges,
                    );
                    if edges.len() + 1 >= min_edges
                        && Lane::probe_and_finish_edges(
                            &mut edges,
                            input,
                            0,
                            1,
                            input.len(),
                            None,
                            change,
                            dark,
                            limits,
                            weak_least,
                        )
                    {
                        &edges
                    } else {
                        &[]
                    }
                } else {
                    let input = if dir == Direction::Rows {
                        &plane[line.row * width..][..width]
                    } else {
                        &gathered[offsets[i]..][..line.length]
                    };
                    find_edges_with_min(input, critical, 2 * LEAST_PAIRS, &mut edges);
                    &edges
                };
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
    if earlier.is_none()
        && let Some(buf) = fine_mask_buf
    {
        buf.clear();
        buf.resize(tile_words, u64::MAX);
    }
    true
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
#[expect(
    clippy::struct_excessive_bools,
    reason = "hot lane state flags for peer agreement, sync, dormancy and weak-run skip"
)]
struct Lane {
    edges: Vec<Edge>,
    peer_edges: Vec<Edge>,
    wide_lo: i32,
    wide_hi: i32,
    peer_lo: i32,
    peer_hi: i32,
    agrees: bool,
    synced: bool,
    dormant_peer: bool,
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

    #[inline]
    fn unsynced_sentinel(self) -> (i32, i32) {
        (-(self.change + 1), -1)
    }
}

impl Lane {
    #[inline]
    fn reset(&mut self) {
        self.edges.clear();
        self.peer_edges.clear();
        self.agrees = true;
        self.synced = true;
        self.dormant_peer = false;
        self.below_weak = false;
        self.edges.push(Edge {
            at: 0,
            rising: false,
            extreme: 0,
        });
    }

    #[inline]
    #[expect(
        clippy::too_many_arguments,
        reason = "packs diverged wide/peer bounds into synced, dormant-peer, or sentinel state"
    )]
    fn store_diverged(
        &mut self,
        wlo: i32,
        whi: i32,
        plo: i32,
        phi: i32,
        lo: &mut i32,
        hi: &mut i32,
        limits: LaneLimits,
    ) {
        if wlo == plo && whi == phi {
            self.synced = true;
            self.dormant_peer = false;
            *lo = wlo;
            *hi = whi;
        } else if plo > limits.peer
            && wlo > limits.peer
            && whi >= limits.peer.saturating_add(limits.change)
        {
            self.synced = false;
            self.dormant_peer = true;
            self.peer_lo = plo;
            self.peer_hi = phi;
            *lo = wlo;
            *hi = whi;
        } else {
            self.synced = false;
            self.dormant_peer = false;
            self.wide_lo = wlo;
            self.wide_hi = whi;
            self.peer_lo = plo;
            self.peer_hi = phi;
            (*lo, *hi) = limits.unsynced_sentinel();
        }
    }

    #[inline]
    fn push_crossing(edges: &mut Vec<Edge>, at: usize, value: i32, lo: i32, hi: i32) {
        let rising = value == hi;
        if edges.len() == 1 || edges.last().expect("stripe").rising != rising {
            edges.last_mut().expect("stripe").extreme =
                if rising { lo } else { hi }.cast_unsigned();
            edges.push(Edge {
                at,
                rising,
                extreme: 0,
            });
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "hot agreeing path must inline into the 8-row SIMD scan loops; diverged pair tracking is outlined cold"
    )]
    fn take(&mut self, at: usize, value: i32, lo: &mut i32, hi: &mut i32, limits: LaneLimits) {
        if self.agrees {
            let nl = (*lo).min(value);
            let nh = (*hi).max(value);
            if nh - nl >= limits.change && nl <= limits.dark {
                if nl <= limits.peer {
                    Self::push_crossing(&mut self.edges, at, value, nl, nh);
                    *lo = value;
                    *hi = value;
                } else {
                    self.diverge_at(at, value, nl, nh, lo, hi, limits);
                }
            } else {
                *lo = nl;
                *hi = nh;
            }
            return;
        }
        self.take_diverged(at, value, lo, hi, limits);
    }

    #[cold]
    #[inline(never)]
    #[expect(
        clippy::too_many_arguments,
        reason = "cold divergence handler receiving lane bounds and limits"
    )]
    fn diverge_at(
        &mut self,
        at: usize,
        value: i32,
        nl: i32,
        nh: i32,
        lo: &mut i32,
        hi: &mut i32,
        limits: LaneLimits,
    ) {
        self.peer_edges.clear();
        self.peer_edges.extend_from_slice(&self.edges);
        Self::push_crossing(&mut self.edges, at, value, nl, nh);
        self.agrees = false;
        self.store_diverged(value, value, nl, nh, lo, hi, limits);
    }

    #[cold]
    #[inline(never)]
    fn take_diverged(
        &mut self,
        at: usize,
        value: i32,
        lo: &mut i32,
        hi: &mut i32,
        limits: LaneLimits,
    ) {
        let (mut wlo, mut whi, mut plo, mut phi) = if self.synced {
            (*lo, *hi, *lo, *hi)
        } else if self.dormant_peer {
            let l = *lo;
            let h = *hi;
            (l, h, self.peer_lo.min(l), self.peer_hi.max(h))
        } else {
            (self.wide_lo, self.wide_hi, self.peer_lo, self.peer_hi)
        };
        wlo = wlo.min(value);
        whi = whi.max(value);
        if whi - wlo >= limits.change && wlo <= limits.dark {
            Self::push_crossing(&mut self.edges, at, value, wlo, whi);
            wlo = value;
            whi = value;
        }
        plo = plo.min(value);
        phi = phi.max(value);
        if phi - plo >= limits.change && plo <= limits.peer {
            Self::push_crossing(&mut self.peer_edges, at, value, plo, phi);
            plo = value;
            phi = value;
        }
        self.store_diverged(wlo, whi, plo, phi, lo, hi, limits);
    }

    #[inline]
    fn final_bounds(&self, lane_lo: i32, lane_hi: i32) -> (i32, i32, i32, i32) {
        if self.synced {
            (lane_lo, lane_hi, lane_lo, lane_hi)
        } else if self.dormant_peer {
            (
                lane_lo,
                lane_hi,
                self.peer_lo.min(lane_lo),
                self.peer_hi.max(lane_hi),
            )
        } else {
            (self.wide_lo, self.wide_hi, self.peer_lo, self.peer_hi)
        }
    }

    #[inline(always)]
    #[expect(
        clippy::inline_always,
        reason = "eliminates call overhead and redundant cold DRAM loads on sharp edges"
    )]
    fn refine_single_edge(
        edges: &mut [Edge],
        plane: &[u32],
        base: usize,
        stride: usize,
        k: usize,
        change: u32,
        dark: u32,
    ) {
        let before = edges[k - 1].extreme;
        let edge = &mut edges[k];
        let flip = u32::from(edge.rising).wrapping_sub(1);
        let high = edge.extreme ^ flip;
        let low = before ^ flip;
        let diff = high - low;
        let middle = high - (diff / 2);
        let mut at = edge.at;
        let mut idx = base + at * stride;
        if diff <= change.saturating_mul(2) {
            // `sample[at]` already reached `low + change >= middle`: skip loading `plane[idx]`.
            while (plane[idx - stride] ^ flip) >= middle {
                at -= 1;
                idx -= stride;
            }
        } else if (plane[idx] ^ flip) >= middle {
            // For rising edges or `before <= dark + change`, `sample[at - 1]` is strictly before `middle`:
            // skip loading `plane[idx - stride]` completely on sharp edges!
            if !edge.rising && before > dark.saturating_add(change) {
                while (plane[idx - stride] ^ flip) >= middle {
                    at -= 1;
                    idx -= stride;
                }
            }
        } else {
            at += 1;
            idx += stride;
            while (plane[idx] ^ flip) < middle {
                at += 1;
                idx += stride;
            }
        }
        edge.at = at;
    }

    /// Boyer-Moore lazy probe refinement: refines only enough edges (typically 2-4 per 9)
    /// to either prove no regular chain of `>= least` pairs can exist (`false`) or confirm
    /// a genuine regular run of length `>= 2*least - 3` and finish refining all interior
    /// edges (`true`) so `regular_runs` and `edge_cache` stay 100% bit-exact.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "edge vector, plane geometry, optional final lane bounds, change/dark thresholds, band limits and pair threshold"
    )]
    pub(super) fn probe_and_finish_edges(
        edges: &mut Vec<Edge>,
        plane: &[u32],
        base: usize,
        stride: usize,
        len: usize,
        lane_bounds: Option<(i32, i32)>,
        change: u32,
        dark: u32,
        limits: ChainLimits,
        least: u8,
    ) -> bool {
        let m = edges.len();
        let min_edges = 2 * usize::from(least);
        if m + 1 < min_edges {
            return false;
        }
        edges[0].rising = !edges[1].rising;
        let end = edges.last_mut().expect("stripe");
        let rising = !end.rising;
        if let Some((lo, hi)) = lane_bounds {
            end.extreme = if rising { lo } else { hi }.cast_unsigned();
        }
        edges.push(Edge {
            at: len,
            rising,
            extreme: 0,
        });
        if least < 3 || m >= 2048 {
            Self::refine_edges_range(edges, plane, base, stride, 1, m);
            return true;
        }
        let w_len = 2 * usize::from(least) - 3;
        let longest = limits.longest;
        if m < 64 {
            let mut refined: u64 = 1 | (1_u64 << m);
            let mut ok_known: u64 = 0;
            let mut w = 3_usize;
            let mut found = false;
            while w + w_len - 1 <= m {
                let end_w = w + w_len - 1;
                let mut failed_at = None;
                for k in (w..=end_w).rev() {
                    if (ok_known >> k) & 1 != 0 {
                        continue;
                    }
                    for idx in [k, k - 2] {
                        if (refined >> idx) & 1 == 0 {
                            Self::refine_single_edge(edges, plane, base, stride, idx, change, dark);
                            refined |= 1_u64 << idx;
                        }
                    }
                    let pk = edges[k].at - edges[k - 2].at;
                    if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pk) {
                        failed_at = Some(k);
                        break;
                    }
                    for idx in [k - 1, k - 3] {
                        if (refined >> idx) & 1 == 0 {
                            Self::refine_single_edge(edges, plane, base, stride, idx, change, dark);
                            refined |= 1_u64 << idx;
                        }
                    }
                    let pp = edges[k - 1].at - edges[k - 3].at;
                    let ok = (SHORTEST_PERIOD_STEPS..=longest).contains(&pp)
                        && within(pk, pp, REGULARITY_TOLERANCE)
                        && !(k == 3 && pp > pk)
                        && !(k == m && pk > pp);
                    if ok {
                        ok_known |= 1_u64 << k;
                    } else {
                        failed_at = Some(k);
                        break;
                    }
                }
                if let Some(k) = failed_at {
                    w = k + 1;
                } else {
                    found = true;
                    break;
                }
            }
            if !found {
                return false;
            }
            for k in 1..m {
                if (refined >> k) & 1 == 0 {
                    Self::refine_single_edge(edges, plane, base, stride, k, change, dark);
                }
            }
            return true;
        }
        let mut refined = [0_u64; 32];
        refined[0] = 1;
        refined[m >> 6] |= 1_u64 << (m & 63);
        let mut ok_known = [0_u64; 32];
        let mut w = 3_usize;
        let mut found = false;
        while w + w_len - 1 <= m {
            let end_w = w + w_len - 1;
            let mut failed_at = None;
            for k in (w..=end_w).rev() {
                if (ok_known[k >> 6] >> (k & 63)) & 1 != 0 {
                    continue;
                }
                for idx in [k, k - 2] {
                    if (refined[idx >> 6] >> (idx & 63)) & 1 == 0 {
                        Self::refine_single_edge(edges, plane, base, stride, idx, change, dark);
                        refined[idx >> 6] |= 1_u64 << (idx & 63);
                    }
                }
                let pk = edges[k].at - edges[k - 2].at;
                if !(SHORTEST_PERIOD_STEPS..=longest).contains(&pk) {
                    failed_at = Some(k);
                    break;
                }
                for idx in [k - 1, k - 3] {
                    if (refined[idx >> 6] >> (idx & 63)) & 1 == 0 {
                        Self::refine_single_edge(edges, plane, base, stride, idx, change, dark);
                        refined[idx >> 6] |= 1_u64 << (idx & 63);
                    }
                }
                let pp = edges[k - 1].at - edges[k - 3].at;
                let ok = (SHORTEST_PERIOD_STEPS..=longest).contains(&pp)
                    && within(pk, pp, REGULARITY_TOLERANCE)
                    && !(k == 3 && pp > pk)
                    && !(k == m && pk > pp);
                if ok {
                    ok_known[k >> 6] |= 1_u64 << (k & 63);
                } else {
                    failed_at = Some(k);
                    break;
                }
            }
            if let Some(k) = failed_at {
                w = k + 1;
            } else {
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
        for k in 1..m {
            if (refined[k >> 6] >> (k & 63)) & 1 == 0 {
                Self::refine_single_edge(edges, plane, base, stride, k, change, dark);
            }
        }
        true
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
    #[cfg(test)]
    #[expect(
        clippy::too_many_arguments,
        reason = "refines lane edges only inside candidate chain segments"
    )]
    fn finish_edges_segments(
        edges: &mut Vec<Edge>,
        plane: &[u32],
        base: usize,
        stride: usize,
        len: usize,
        lo: i32,
        hi: i32,
        min_edges: usize,
        segments: &[(usize, usize)],
    ) -> Option<(usize, bool)> {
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

    #[cfg(test)]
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
        if self.edges.len() + 1 < 2 * LEAST_PAIRS {
            self.edges.clear();
            self.below_weak = true;
            return None;
        }
        self.below_weak = false;
        Self::finish_edges_segments(
            &mut self.edges,
            plane,
            base,
            stride,
            len,
            lo,
            hi,
            min_edges,
            segments,
        )
    }
}

/// Sound necessary check on unrefined crossing positions `edges` (before `Lane::finish`) for a
/// line to contain any regular chain of at least `least` pairs within `limits.longest`.
/// Populates `out` with sorted disjoint inclusive index segments `(seg_lo, seg_hi)` in the
/// post-`finish` edge array `0..=edges.len()` containing every edge (and frame/side cut neighbor)
/// of every possible qualifying chain. Returns `false` when no qualifying chain can exist.
#[cfg(test)]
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

#[expect(
    clippy::too_many_arguments,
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
        lane.reset();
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
        let (w_lo, w_hi, _, _) = lane.final_bounds(lo[col], hi[col]);
        lane.finish(plane, first, stride, line.length, w_lo, w_hi, min_edges);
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

#[inline(always)]
#[expect(
    clippy::inline_always,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "specialize side==16 shift/mask hot path vs cold general division path"
)]
fn deposit_sampled_run_into_tiles_impl<const SIDE16: bool>(
    ub: &mut [u16],
    di: usize,
    ln: Line,
    slot: usize,
    from: usize,
    to: usize,
    side: usize,
    tile_cols: usize,
    height: usize,
) {
    let div_side = |v: usize| if SIDE16 { v >> 4 } else { v / side };
    let rem_side = |v: usize| if SIDE16 { v & 15 } else { v % side };
    let mul_side = |v: usize| if SIDE16 { v << 4 } else { v * side };
    let tile_side = if SIDE16 { 16 } else { side };
    match di {
        0 => {
            // Rows: even `y` witnesses `(x, y)` and `(x, y - 1)` (`across = (0, 1)`).
            let y = ln.row;
            let ty = div_side(y);
            let split_up = y > 0 && rem_side(y) == 0;
            let row_base = ty * tile_cols;
            let mut x = from;
            while x < to {
                let tx = div_side(x);
                let x_end = mul_side(tx + 1).min(to);
                #[expect(clippy::cast_possible_truncation, reason = "capped by u16::MAX")]
                let cnt = (x_end - x).min(usize::from(u16::MAX)) as u16;
                let t = row_base + tx;
                if y == 0 {
                    ub[t] = ub[t].saturating_add(cnt);
                } else if !split_up {
                    ub[t] = ub[t].saturating_add(cnt.saturating_mul(2));
                } else {
                    ub[t] = ub[t].saturating_add(cnt);
                    ub[t - tile_cols] = ub[t - tile_cols].saturating_add(cnt);
                }
                x = x_end;
            }
        }
        1 => {
            // Columns: even `x` witnesses `(x, y)` and `(x - 1, y)` (`across = (1, 0)`).
            let x = ln.column;
            let tx = div_side(x);
            let split_left = x > 0 && rem_side(x) == 0;
            let mut y = from;
            while y < to {
                let ty = div_side(y);
                let y_end = mul_side(ty + 1).min(to);
                #[expect(clippy::cast_possible_truncation, reason = "capped by u16::MAX")]
                let cnt = (y_end - y).min(usize::from(u16::MAX)) as u16;
                let t = ty * tile_cols + tx;
                if x == 0 {
                    ub[t] = ub[t].saturating_add(cnt);
                } else if !split_left {
                    ub[t] = ub[t].saturating_add(cnt.saturating_mul(2));
                } else {
                    ub[t] = ub[t].saturating_add(cnt);
                    ub[t - 1] = ub[t - 1].saturating_add(cnt);
                }
                y = y_end;
            }
        }
        2 => {
            // DownRight: `d % 3 == 1` witnesses `(x - 1, y + 1)` (`across = (1, -1)`);
            // `d % 3 == 0` witnesses `(x - 1, y)` (mode 1) or `(x, y + 1)` (mode 2).
            let d_mod3 = slot % 3;
            let mut x = ln.column + from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = div_side(x);
                let ty = div_side(y);
                let t = ty * tile_cols + tx;
                let rx = rem_side(x);
                let ry = rem_side(y);
                if rx >= 1 && ry + 1 < tile_side && y + 1 < height {
                    let k = rem
                        .min(tile_side - rx)
                        .min(tile_side - 1 - ry)
                        .min(height - 1 - y);
                    #[expect(clippy::cast_possible_truncation, reason = "capped by u16::MAX")]
                    let add = k.saturating_mul(2).min(usize::from(u16::MAX)) as u16;
                    ub[t] = ub[t].saturating_add(add);
                    x += k;
                    y += k;
                    rem -= k;
                    continue;
                }
                ub[t] = ub[t].saturating_add(1);
                if d_mod3 == 1 {
                    if x > 0 && y + 1 < height {
                        let wt = div_side(y + 1) * tile_cols + div_side(x - 1);
                        ub[wt] = ub[wt].saturating_add(1);
                    }
                } else if rx != 0 && ry + 1 != tile_side {
                    ub[t] = ub[t].saturating_add(1);
                } else {
                    if x > 0 {
                        let wt1 = ty * tile_cols + div_side(x - 1);
                        ub[wt1] = ub[wt1].saturating_add(1);
                    }
                    if y + 1 < height {
                        let wt2 = div_side(y + 1) * tile_cols + tx;
                        ub[wt2] = ub[wt2].saturating_add(1);
                    }
                }
                x += 1;
                y += 1;
                rem -= 1;
            }
        }
        _ => {
            // DownLeft: `d % 3 == 1` witnesses `(x - 1, y - 1)` (`across = (1, 1)`);
            // `d % 3 == 0` witnesses `(x - 1, y)` (mode 1) or `(x, y - 1)` (mode 2).
            let d_mod3 = slot % 3;
            let mut x = ln.column - from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = div_side(x);
                let ty = div_side(y);
                let t = ty * tile_cols + tx;
                let rx = rem_side(x);
                let ry = rem_side(y);
                if rx >= 1 && ry >= 1 {
                    let k = rem.min(rx).min(tile_side - ry);
                    #[expect(clippy::cast_possible_truncation, reason = "capped by u16::MAX")]
                    let add = k.saturating_mul(2).min(usize::from(u16::MAX)) as u16;
                    ub[t] = ub[t].saturating_add(add);
                    x = x.wrapping_sub(k);
                    y += k;
                    rem -= k;
                    continue;
                }
                ub[t] = ub[t].saturating_add(1);
                if d_mod3 == 1 {
                    if x > 0 && y > 0 {
                        let wt = div_side(y - 1) * tile_cols + div_side(x - 1);
                        ub[wt] = ub[wt].saturating_add(1);
                    }
                } else if rx != 0 && ry != 0 {
                    ub[t] = ub[t].saturating_add(1);
                } else {
                    if x > 0 {
                        let wt1 = ty * tile_cols + div_side(x - 1);
                        ub[wt1] = ub[wt1].saturating_add(1);
                    }
                    if y > 0 {
                        let wt2 = div_side(y - 1) * tile_cols + tx;
                        ub[wt2] = ub[wt2].saturating_add(1);
                    }
                }
                x = x.wrapping_sub(1);
                y += 1;
                rem -= 1;
            }
        }
    }
}

#[cold]
#[inline(never)]
#[expect(clippy::too_many_arguments, reason = "cold non-16 tile side fallback")]
fn deposit_sampled_run_into_tiles_general(
    ub: &mut [u16],
    di: usize,
    ln: Line,
    slot: usize,
    from: usize,
    to: usize,
    side: usize,
    tile_cols: usize,
    height: usize,
) {
    deposit_sampled_run_into_tiles_impl::<false>(
        ub, di, ln, slot, from, to, side, tile_cols, height,
    );
}

/// Deposits a Pass-1 sampled strong run `[from..to)` on line `ln` (direction `di`, diagonal slot
/// `slot`) into per-tile upper bounds `ub[tile]` on the maximum agreeing-pixel count `A_max(T)`.
#[expect(
    clippy::too_many_arguments,
    reason = "tile-capped sampled-line coherence deposit across all four scan directions"
)]
fn deposit_sampled_run_into_tiles(
    ub: &mut [u16],
    di: usize,
    ln: Line,
    slot: usize,
    from: usize,
    to: usize,
    side: usize,
    tile_cols: usize,
    height: usize,
) {
    if side == 16 {
        deposit_sampled_run_into_tiles_impl::<true>(
            ub, di, ln, slot, from, to, 16, tile_cols, height,
        );
    } else {
        deposit_sampled_run_into_tiles_general(ub, di, ln, slot, from, to, side, tile_cols, height);
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot 1-tile touch check for 256-bit tile union masks"
)]
fn touch_tile_16(ub: &mut [u16], touched: &mut Vec<u32>, t: usize) {
    if ub[t] == 0 {
        ub[t] = 1;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "tile index fits u32 for all supported frame dimensions"
        )]
        touched.push(t as u32);
    }
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot single-pixel 256-bit tile mask OR"
)]
fn set_tile_bit_16(
    masks: &mut [[u64; 4]],
    ub: &mut [u16],
    touched: &mut Vec<u32>,
    tile_cols: usize,
    x: usize,
    y: usize,
) {
    let t = (y >> 4) * tile_cols + (x >> 4);
    touch_tile_16(ub, touched, t);
    let ry = y & 15;
    let rx = x & 15;
    masks[t][ry >> 2] |= 1_u64 << (((ry & 3) << 4) | rx);
}

/// Deposits a Pass-1 sampled strong run `[from..to)` on line `ln` (direction `di`, slot `slot`)
/// into exact 256-bit per-tile pixel-union masks (`[u64; 4]`, 4 rows/word) for `tile_side == 16`,
/// tracking touched tiles in `touched` via `ub[t] == 0` so only touched tiles are popcnt'd and
/// zeroed.
///
/// Every agreeing pixel `(x, y)` in any of the three coherence modes (`ordinary`, `across`,
/// `along`) witnessed by this sampled pixel has its exact `(rx, ry)` bit set, deduplicating all
/// 4-direction overlaps and `d % 3 == 0/1` diagonal collisions in O(1) bit-ORs.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "exact 256-bit per-tile pixel-union deposit across all four scan directions for 16x16 tiles"
)]
fn deposit_sampled_run_into_tile_masks_16(
    masks: &mut [[u64; 4]],
    ub: &mut [u16],
    touched: &mut Vec<u32>,
    di: usize,
    ln: Line,
    slot: usize,
    from: usize,
    to: usize,
    tile_cols: usize,
    height: usize,
) {
    match di {
        0 => {
            // Rows: even `y` witnesses `(x, y)` and `(x, y - 1)` (`across = (0, 1)`).
            let y = ln.row;
            let ty = y >> 4;
            let ry = y & 15;
            let split_up = y > 0 && ry == 0;
            let row_base = ty * tile_cols;
            let w_cur = ry >> 2;
            let sh_cur = (ry & 3) << 4;
            let w_up = if ry > 0 { (ry - 1) >> 2 } else { 3 };
            let sh_up = if ry > 0 { ((ry - 1) & 3) << 4 } else { 48 };
            let mut x = from;
            while x < to {
                let tx = x >> 4;
                let x_end = ((tx + 1) << 4).min(to);
                let rx = x & 15;
                let cnt = x_end - x;
                let m64 = u64::from(((1_u32 << cnt) - 1) << rx);
                let t = row_base + tx;
                touch_tile_16(ub, touched, t);
                masks[t][w_cur] |= m64 << sh_cur;
                if y > 0 {
                    if split_up {
                        let tu = t - tile_cols;
                        touch_tile_16(ub, touched, tu);
                        masks[tu][3] |= m64 << 48;
                    } else {
                        masks[t][w_up] |= m64 << sh_up;
                    }
                }
                x = x_end;
            }
        }
        1 => {
            // Columns: even `x` witnesses `(x, y)` and `(x - 1, y)` (`across = (1, 0)`).
            let x = ln.column;
            let tx = x >> 4;
            let rx = x & 15;
            let split_left = x > 0 && rx == 0;
            let col_mask: u64 = if x == 0 || split_left {
                1_u64 << rx
            } else {
                3_u64 << (rx - 1)
            };
            let left_mask: u64 = 1_u64 << 15;
            let mut y = from;
            while y < to {
                let ty = y >> 4;
                let y_end = ((ty + 1) << 4).min(to);
                let ry0 = y & 15;
                let ry1 = ry0 + (y_end - y);
                let t = ty * tile_cols + tx;
                touch_tile_16(ub, touched, t);
                if ry0 == 0 && ry1 == 16 {
                    let rep = col_mask * 0x0001_0001_0001_0001_u64;
                    let m = &mut masks[t];
                    m[0] |= rep;
                    m[1] |= rep;
                    m[2] |= rep;
                    m[3] |= rep;
                    if split_left {
                        let tl = t - 1;
                        touch_tile_16(ub, touched, tl);
                        let rep_l = left_mask * 0x0001_0001_0001_0001_u64;
                        let ml = &mut masks[tl];
                        ml[0] |= rep_l;
                        ml[1] |= rep_l;
                        ml[2] |= rep_l;
                        ml[3] |= rep_l;
                    }
                } else {
                    let m = &mut masks[t];
                    for ry in ry0..ry1 {
                        m[ry >> 2] |= col_mask << ((ry & 3) << 4);
                    }
                    if split_left {
                        let tl = t - 1;
                        touch_tile_16(ub, touched, tl);
                        let ml = &mut masks[tl];
                        for ry in ry0..ry1 {
                            ml[ry >> 2] |= left_mask << ((ry & 3) << 4);
                        }
                    }
                }
                y = y_end;
            }
        }
        2 => {
            // DownRight: `d % 3 == 1` witnesses `(x - 1, y + 1)` (`ordinary`);
            // `d % 3 == 0` witnesses `(x - 1, y)` (`across`) and `(x, y + 1)` (`along`).
            let d_mod3 = slot % 3;
            let mut x = ln.column + from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = x >> 4;
                let ty = y >> 4;
                let t = ty * tile_cols + tx;
                let rx = x & 15;
                let ry = y & 15;
                if rx >= 1 && ry < 15 && y + 1 < height {
                    let k = rem.min(16 - rx).min(15 - ry).min(height - 1 - y);
                    touch_tile_16(ub, touched, t);
                    let m = &mut masks[t];
                    if d_mod3 == 1 {
                        for i in 0..k {
                            let cx = rx + i;
                            let cy = ry + i;
                            m[cy >> 2] |= 1_u64 << (((cy & 3) << 4) | cx);
                            let cy1 = cy + 1;
                            m[cy1 >> 2] |= 1_u64 << (((cy1 & 3) << 4) | (cx - 1));
                        }
                    } else {
                        for i in 0..k {
                            let cx = rx + i;
                            let cy = ry + i;
                            m[cy >> 2] |= 3_u64 << (((cy & 3) << 4) | (cx - 1));
                            let cy1 = cy + 1;
                            m[cy1 >> 2] |= 1_u64 << (((cy1 & 3) << 4) | cx);
                        }
                    }
                    x += k;
                    y += k;
                    rem -= k;
                    continue;
                }
                set_tile_bit_16(masks, ub, touched, tile_cols, x, y);
                if d_mod3 == 1 {
                    if x > 0 && y + 1 < height {
                        set_tile_bit_16(masks, ub, touched, tile_cols, x - 1, y + 1);
                    }
                } else {
                    if x > 0 {
                        set_tile_bit_16(masks, ub, touched, tile_cols, x - 1, y);
                    }
                    if y + 1 < height {
                        set_tile_bit_16(masks, ub, touched, tile_cols, x, y + 1);
                    }
                }
                x += 1;
                y += 1;
                rem -= 1;
            }
        }
        _ => {
            // DownLeft: `d % 3 == 1` witnesses `(x - 1, y - 1)` (`ordinary`);
            // `d % 3 == 0` witnesses `(x - 1, y)` (`across`) and `(x, y - 1)` (`along`).
            let d_mod3 = slot % 3;
            let mut x = ln.column - from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = x >> 4;
                let ty = y >> 4;
                let t = ty * tile_cols + tx;
                let rx = x & 15;
                let ry = y & 15;
                if rx >= 1 && ry >= 1 {
                    let k = rem.min(rx).min(16 - ry);
                    touch_tile_16(ub, touched, t);
                    let m = &mut masks[t];
                    if d_mod3 == 1 {
                        for i in 0..k {
                            let cx = rx - i;
                            let cy = ry + i;
                            m[cy >> 2] |= 1_u64 << (((cy & 3) << 4) | cx);
                            let cy1 = cy - 1;
                            m[cy1 >> 2] |= 1_u64 << (((cy1 & 3) << 4) | (cx - 1));
                        }
                    } else {
                        for i in 0..k {
                            let cx = rx - i;
                            let cy = ry + i;
                            m[cy >> 2] |= 3_u64 << (((cy & 3) << 4) | (cx - 1));
                            let cy1 = cy - 1;
                            m[cy1 >> 2] |= 1_u64 << (((cy1 & 3) << 4) | cx);
                        }
                    }
                    x = x.wrapping_sub(k);
                    y += k;
                    rem -= k;
                    continue;
                }
                set_tile_bit_16(masks, ub, touched, tile_cols, x, y);
                if d_mod3 == 1 {
                    if x > 0 && y > 0 {
                        set_tile_bit_16(masks, ub, touched, tile_cols, x - 1, y - 1);
                    }
                } else {
                    if x > 0 {
                        set_tile_bit_16(masks, ub, touched, tile_cols, x - 1, y);
                    }
                    if y > 0 {
                        set_tile_bit_16(masks, ub, touched, tile_cols, x, y - 1);
                    }
                }
                x = x.wrapping_sub(1);
                y += 1;
                rem -= 1;
            }
        }
    }
}

#[inline]
fn update_ub_from_tile_masks_16(masks: &[[u64; 4]], ub: &mut [u16], touched: &[u32]) {
    for &t in touched {
        let ti = t as usize;
        let m = &masks[ti];
        #[expect(clippy::cast_possible_truncation, reason = "4*64 = 256 fits u16")]
        let pop =
            (m[0].count_ones() + m[1].count_ones() + m[2].count_ones() + m[3].count_ones()) as u16;
        ub[ti] = pop;
    }
}

#[inline]
fn clear_tile_masks_16(masks: &mut [[u64; 4]], ub: &mut [u16], touched: &mut Vec<u32>) {
    for &t in touched.iter() {
        let ti = t as usize;
        masks[ti] = [0_u64; 4];
        ub[ti] = 0;
    }
    touched.clear();
}

/// Evaluates the exact tile-capped coherence upper bound:
/// `sum_T min(area(T), floor((10 * A_cap[T] + 3 * max_{Q in N_8(T)} A_cap[Q]) / 7))`.
fn eval_tile_coherence_bound(
    ub: &mut [u16],
    tile_cols: usize,
    tile_rows: usize,
    side: usize,
    width: usize,
    height: usize,
) -> u64 {
    if side > 255 {
        return u64::MAX;
    }
    for tr in 0..tile_rows {
        let th = side.min(height - tr * side);
        let row_base = tr * tile_cols;
        for tc in 0..tile_cols {
            let tw = side.min(width - tc * side);
            #[expect(
                clippy::cast_possible_truncation,
                reason = "side <= 255 => area <= 65025"
            )]
            let area = (tw * th) as u16;
            let slot = &mut ub[row_base + tc];
            if *slot > area {
                *slot = area;
            }
        }
    }
    let mut total = 0_u64;
    for tr in 0..tile_rows {
        let th = side.min(height - tr * side);
        let r0 = tr.saturating_sub(1);
        let r1 = (tr + 1).min(tile_rows - 1);
        let row_base = tr * tile_cols;
        for tc in 0..tile_cols {
            let own = ub[row_base + tc];
            let c0 = tc.saturating_sub(1);
            let c1 = (tc + 1).min(tile_cols - 1);
            let mut nbr_max = 0_u16;
            for nr in r0..=r1 {
                let nbase = nr * tile_cols;
                for nc in c0..=c1 {
                    if nr == tr && nc == tc {
                        continue;
                    }
                    nbr_max = nbr_max.max(ub[nbase + nc]);
                }
            }
            if own == 0 && nbr_max == 0 {
                continue;
            }
            let tw = side.min(width - tc * side);
            let area = (tw * th) as u64;
            let bound = (10 * u64::from(own) + 3 * u64::from(nbr_max)) / 7;
            total = total.saturating_add(bound.min(area));
        }
    }
    total
}

/// Computes an exact `[lo_at, hi_at)` pixel span covering every pixel of any valid chain
/// (`pairs >= 2`) on a non-ambiguous line with `m >= 3` stripes (`edges[0..m]`, where
/// `edges[0].at() == 0` and `edges[1..m]` are interior edges in `1..line_len`).
///
/// Proof: whether `edges` is raw, partially refined, or fully refined, every refined interior
/// edge `r_k` (`1 <= k < m`) satisfies `edges[k - 1].at() < r_k < edges[k + 1].at()`, and
/// every valid chain `[r_start, r_end)` with `pairs >= 2` satisfies `end - start >= 3` and
/// `r_i - r_{i - 2} <= longest` for all `i in (start + 2)..=end`.
/// - Left bound: `r_2 >= edges[1].at() + 1`. If `edges[1].at() + 1 > longest`, then
///   `r_2 - r_0 > longest`, so `start >= 1` and `r_start >= r_3 - longest >= (edges[2].at() + 1) - longest`.
/// - Right bound: `r_{m - 2} <= edges[m - 1].at() - 1`. If `(edges[m - 1].at() - 1) + longest < line_len`,
///   then `r_m - r_{m - 2} > longest`, so `end <= m - 1` and `r_end <= r_{m - 3} + longest <= (edges[m - 2].at() - 1) + longest`.
#[cfg(test)]
#[inline]
fn strong_chain_span_bounds(
    e1: usize,
    e2: usize,
    em2: usize,
    em1: usize,
    longest: usize,
    line_len: usize,
) -> (usize, usize) {
    let lo_at = if e1 + 1 > longest {
        (e2 + 1).saturating_sub(longest)
    } else {
        0
    };
    let hi_at = if em1.saturating_sub(1).saturating_add(longest) < line_len {
        em2.saturating_sub(1).saturating_add(longest).min(line_len)
    } else {
        line_len
    };
    (lo_at, hi_at)
}

/// Exact combinatorial + edge-span upper bound on strong pixels covered on a single
/// non-ambiguous line having `m` stripes (`m + 1` edges including the end sentinel) and
/// maximum period `longest`. `ends` holds `[edges[1], edges[2], edges[m - 2], edges[m - 1]]`.
#[cfg(test)]
#[inline]
fn strong_line_ub_span(
    m: usize,
    least: u8,
    longest: usize,
    line_len: usize,
    ends: [usize; 4],
) -> usize {
    let min_span = 2 * usize::from(least) - 1;
    if m < min_span {
        return 0;
    }
    let step = (2 * usize::from(least) - 3).max(1);
    let max_runs = 1 + (m - min_span) / step;
    let comb_ub = usize::midpoint(m, max_runs).saturating_mul(longest);
    let span_ub = if least >= 2 && m >= 3 {
        let (lo_at, hi_at) =
            strong_chain_span_bounds(ends[0], ends[1], ends[2], ends[3], longest, line_len);
        hi_at.saturating_sub(lo_at)
    } else {
        line_len
    };
    line_len.min(comb_ub).min(span_ub)
}

#[inline]
fn strong_line_ub(m: usize, least: u8, longest: usize, line_len: usize) -> usize {
    let min_span = 2 * usize::from(least) - 1;
    if m < min_span {
        return 0;
    }
    let step = (2 * usize::from(least) - 3).max(1);
    let max_runs = 1 + (m - min_span) / step;
    line_len.min(usize::midpoint(m, max_runs).saturating_mul(longest))
}

#[inline]
fn strong_line_ub_edges_q(
    edges: &[super::scan_q::EdgeQ],
    least: u8,
    longest: usize,
    line_len: usize,
) -> usize {
    strong_line_ub(edges.len(), least, longest, line_len)
}

#[inline]
fn strong_line_ub_edges_fast(
    edges: &[super::scan_fast::FastEdge],
    least: u8,
    longest: usize,
    line_len: usize,
) -> usize {
    strong_line_ub(edges.len(), least, longest, line_len)
}

/// Returns `true` iff every pair reaching `sub` also reaches `sup` (no bright-state contrast,
/// higher-or-equal minimum change, lower-or-equal dark-state cap).
#[inline]
fn critical_is_subset(sub: CriticalDifference, sup: CriticalDifference) -> bool {
    sub.bright_state_contrast.is_none()
        && sup.bright_state_contrast.is_none()
        && sub.least_change_cd_m2 >= sup.least_change_cd_m2
        && sub.darker_state_below_cd_m2.unwrap_or(u32::MAX)
            <= sup.darker_state_below_cd_m2.unwrap_or(u32::MAX)
}

/// Computes the regularity-clamped dilation pad from the interior edge span `s_inner = hi2 - lo2`
/// (`lo2 <= e_2`, `e_{m - 2} <= hi2`) for any valid strong chain of `least >= 4` pairs.
///
/// Proof:
/// - For `least >= 4`, every valid chain has `m >= 2 * least - 1 >= 7` stripes, so `e_4` and
///   `e_{m - 4}` both lie in `[lo2, hi2]`, giving `P_4 <= s_inner` and `P_{m - 2} <= s_inner`.
/// - For `least >= 5`, `m >= 9`, so `e_2..=e_7` (when `start <= 1`) and `e_{m - 6}..=e_{m - 2}`
///   (when `end >= m - 1`) all lie in `[lo2, hi2]`. Adjacent interior periods satisfy
///   `within(a, b, (3, 8))` with `a, b >= SHORTEST_PERIOD_STEPS = 2`, which implies `b >= 5/8 * a`
///   and therefore `P_4 + P_6 >= (89 / 64) * P_4`, so `P_4 <= floor(64 * s_inner / 89)` (and
///   identically for `P_{m - 2}`).
/// - One `within(3/8)` step gives `p_adj <= max(p + 1, floor(8 * p / 5))`, clamped to `longest`.
///   Both `starts_at_frame` (`P_2 <= P_3`) and `ends_at_frame` (`P_m <= P_{m - 1}`), as well as
///   `cut_first` and `cut_last`, keep all boundary periods `<= pad`.
#[inline]
fn regularity_dilation_pad(s_inner: usize, least: u8, longest: usize) -> usize {
    let p_inner_max = if least >= 5 {
        usize::try_from((64_u64.saturating_mul(s_inner as u64)) / 89).unwrap_or(usize::MAX)
    } else {
        s_inner
    };
    let dilated = p_inner_max
        .saturating_add(1)
        .max(usize::try_from((8_u64.saturating_mul(p_inner_max as u64)) / 5).unwrap_or(usize::MAX));
    longest.min(dilated)
}

/// Stack-allocated (up to 1920x1080: 120x68 = 8160 blocks <= 128 * 64) bitmask of `16x16` blocks
/// that can contain a strong-chain pixel across all four scan directions.
struct BlockUnionMask {
    inline: [u64; 128],
    len: usize,
    heap: Vec<u64>,
}

impl BlockUnionMask {
    fn new(num_blocks: usize) -> Self {
        let len = num_blocks.div_ceil(64);
        if len <= 128 {
            Self {
                inline: [0_u64; 128],
                len,
                heap: Vec::new(),
            }
        } else {
            Self {
                inline: [0_u64; 128],
                len: 0,
                heap: vec![0_u64; len],
            }
        }
    }

    #[inline]
    fn as_slice(&self) -> &[u64] {
        if self.heap.is_empty() {
            &self.inline[..self.len]
        } else {
            self.heap.as_slice()
        }
    }

    #[inline]
    fn as_mut_slice(&mut self) -> &mut [u64] {
        if self.heap.is_empty() {
            &mut self.inline[..self.len]
        } else {
            self.heap.as_mut_slice()
        }
    }

    #[inline]
    fn mark_px(&mut self, idx: usize, block_px: u64) -> u64 {
        let words = self.as_mut_slice();
        let word = &mut words[idx >> 6];
        let bit = 1_u64 << (idx & 63);
        if (*word & bit) == 0 {
            *word |= bit;
            block_px
        } else {
            0
        }
    }

    #[inline]
    fn mark_row_range_px(
        &mut self,
        by: usize,
        block_cols: usize,
        bx0: usize,
        bx1_incl: usize,
        bh: u64,
        last_bw: u64,
    ) -> u64 {
        let base = by * block_cols;
        let words = self.as_mut_slice();
        if last_bw == BAND_ROWS as u64 || bx1_incl + 1 < block_cols {
            let new_blocks = mark_new_bit_range(words, base + bx0, base + bx1_incl + 1) as u64;
            new_blocks * (BAND_ROWS as u64 * bh)
        } else {
            let new_full = if bx0 < bx1_incl {
                mark_new_bit_range(words, base + bx0, base + bx1_incl) as u64
            } else {
                0
            };
            let last_idx = base + bx1_incl;
            let word = &mut words[last_idx >> 6];
            let bit = 1_u64 << (last_idx & 63);
            let new_last = u64::from((*word & bit) == 0);
            *word |= bit;
            new_full * (BAND_ROWS as u64 * bh) + new_last * (last_bw * bh)
        }
    }

    #[inline]
    fn row_has_any(&self, by: usize, block_cols: usize) -> bool {
        let from = by * block_cols;
        let to = from + block_cols;
        if from >= to {
            return false;
        }
        let words = self.as_slice();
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
            (words[first_word] & first_mask & last_mask) != 0
        } else {
            if (words[first_word] & first_mask) != 0 || (words[last_word] & last_mask) != 0 {
                return true;
            }
            words[first_word + 1..last_word].iter().any(|&w| w != 0)
        }
    }

    /// Exact clipped pixel area of the union of marked `16x16` blocks (verified against incremental
    /// `marked_px` in unit tests).
    #[cfg(test)]
    fn area_px(&self, width: usize, height: usize, block_cols: usize) -> u64 {
        let mut total = 0_u64;
        for (wi, &word) in self.as_slice().iter().enumerate() {
            let mut w = word;
            let base = wi << 6;
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                w &= w - 1;
                let idx = base + bit;
                let by = idx / block_cols;
                let bx = idx % block_cols;
                let bh = BAND_ROWS.min(height - by * BAND_ROWS) as u64;
                let bw = BAND_ROWS.min(width - bx * BAND_ROWS) as u64;
                total = total.saturating_add(bw * bh);
            }
        }
        total
    }

    /// Marks every row and column belonging to a marked block into `active_rows` / `active_cols`.
    fn mark_active_rows_cols(
        &self,
        width: usize,
        height: usize,
        block_cols: usize,
        active_rows: &mut [u64],
        active_cols: &mut [u64],
    ) {
        for (wi, &word) in self.as_slice().iter().enumerate() {
            let mut w = word;
            let base = wi << 6;
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                w &= w - 1;
                let idx = base + bit;
                let by = idx / block_cols;
                let bx = idx % block_cols;
                let y0 = by * BAND_ROWS;
                let y1 = (y0 + BAND_ROWS).min(height);
                let x0 = bx * BAND_ROWS;
                let x1 = (x0 + BAND_ROWS).min(width);
                mark_bit_range(active_rows, y0, y1);
                mark_bit_range(active_cols, x0, x1);
            }
        }
    }
}

/// Stack-allocated (up to 2048px tall: `128` block-rows) per-row-band capped edge upper bounds.
struct RowUb {
    inline: [u16; 128],
    heap: Vec<u16>,
    len: usize,
}

impl RowUb {
    fn new(block_rows: usize) -> Self {
        Self {
            inline: [0_u16; 128],
            heap: if block_rows > 128 {
                Vec::with_capacity(block_rows)
            } else {
                Vec::new()
            },
            len: 0,
        }
    }

    #[inline]
    fn push(&mut self, val: u16) {
        if self.heap.capacity() == 0 && self.len < self.inline.len() {
            self.inline[self.len] = val;
            self.len += 1;
        } else {
            if self.heap.is_empty() && self.len > 0 {
                self.heap.extend_from_slice(&self.inline[..self.len]);
            }
            self.heap.push(val);
            self.len += 1;
        }
    }

    #[inline]
    fn get(&self, idx: usize) -> u16 {
        if self.heap.is_empty() {
            self.inline[idx]
        } else {
            self.heap[idx]
        }
    }
}

/// Computes the 4-direction Regularity-Span Block-Envelope union mask, its exact pixel area
/// upper bound, per-row-band capped edge upper bounds, and whether any marked block column can
/// hold a plateau run, from `block_ranges` alone (zero pixel reads).
///
/// Every pixel of any valid strong chain (`pairs >= least >= 4`) in any of the 4 directions is
/// guaranteed to lie inside a marked `16x16` block of the returned mask. Aborts immediately with
/// `u64::MAX` as soon as `abort_on_px(marked_px)` becomes `true`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "cold pre-scan block-envelope skip across all four scan directions with early abort"
)]
fn regularity_span_block_union(
    block_ranges: &[(u32, u32)],
    width: usize,
    height: usize,
    critical: CriticalDifference,
    band: &Band,
    least: u8,
    cached_all: &[Vec<Line>; 4],
    cached_spans: &[Vec<Vec<DiagonalSpan>>; 4],
    skip_full: Option<&[Vec<bool>; 4]>,
    mut clean_full: Option<&mut [CleanBitset; 4]>,
    abort_on_px: &impl Fn(u64) -> bool,
) -> (u64, BlockUnionMask, RowUb, bool) {
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let min_edges = 2 * usize::from(least);
    let min_interior = min_edges.saturating_sub(2);
    let min_inner = 2 * usize::from(least) - 5;
    let ub_plat_cap = min_interior.max(2 * LEAST_PAIRS + 1);
    let mut mask = BlockUnionMask::new(block_rows * block_cols);
    let mut ub_rows_val = RowUb::new(block_rows);
    if block_rows == 0 || block_cols == 0 {
        return (0, mask, ub_rows_val, false);
    }
    let last_bw = (width - (block_cols - 1) * BAND_ROWS) as u64;
    let fast_edge = absolute_only(critical);
    let has_edge = |lo: u32, hi: u32| -> bool {
        if let Some((change, max_dark)) = fast_edge {
            lo <= max_dark && hi.saturating_sub(lo) >= change
        } else {
            critical.has_possible_edge(lo, hi)
        }
    };
    let mut marked_px = 0_u64;

    // Direction 0: Rows (fused single-pass ub + clean-prefix `l` with early-break at `ub_plat_cap`)
    let row_limits = ChainLimits::new(Direction::Rows, band);
    for by in 0..block_rows {
        if skip_full.is_some_and(|s| s[0][by]) {
            ub_rows_val.push(0);
            continue;
        }
        let row_blocks = &block_ranges[by * block_cols..(by + 1) * block_cols];
        let mut edges = 0_usize;
        let mut l = block_cols;
        let (mut lo, mut hi) = (u32::MAX, 0_u32);
        for (bx, &(bmin, bmax)) in row_blocks.iter().enumerate() {
            let blen = BAND_ROWS.min(width - bx * BAND_ROWS);
            if bx == 0 {
                lo = bmin;
                hi = bmax;
                if has_edge(lo, hi) {
                    edges = blen;
                    l = 0;
                }
            } else if has_edge(bmin, bmax) {
                if l == block_cols {
                    l = bx;
                }
                edges += blen;
                lo = bmin;
                hi = bmax;
            } else {
                lo = lo.min(bmin);
                hi = hi.max(bmax);
                if has_edge(lo, hi) {
                    if l == block_cols {
                        l = bx;
                    }
                    edges += 1;
                    lo = bmin;
                    hi = bmax;
                }
            }
            if edges >= ub_plat_cap {
                break;
            }
        }
        ub_rows_val.push(u16::try_from(edges).unwrap_or(u16::MAX));
        if edges < min_interior {
            if edges <= 2 * LEAST_PAIRS
                && let Some(cf) = clean_full.as_deref_mut()
            {
                cf[0].set(by);
            }
            continue;
        }
        let (mut rlo, mut rhi) = (u32::MAX, 0_u32);
        let mut r = block_cols;
        while r > l {
            let (bmin, bmax) = row_blocks[r - 1];
            let nlo = rlo.min(bmin);
            let nhi = rhi.max(bmax);
            if has_edge(nlo, nhi) {
                break;
            }
            rlo = nlo;
            rhi = nhi;
            r -= 1;
        }
        let lo2 = if l > 0 { l * BAND_ROWS + 1 } else { 2 };
        let hi2 = if r < block_cols {
            (r * BAND_ROWS).saturating_sub(1)
        } else {
            width.saturating_sub(2)
        };
        if hi2 < lo2.saturating_add(min_inner) {
            if edges <= 2 * LEAST_PAIRS
                && let Some(cf) = clean_full.as_deref_mut()
            {
                cf[0].set(by);
            }
            continue;
        }
        let pad = regularity_dilation_pad(hi2 - lo2, least, row_limits.longest);
        let x0 = lo2.saturating_sub(pad);
        let x1 = hi2.saturating_add(pad).min(width);
        if x0 < x1 {
            let bh = BAND_ROWS.min(height - by * BAND_ROWS) as u64;
            marked_px = marked_px.saturating_add(mask.mark_row_range_px(
                by,
                block_cols,
                x0 / BAND_ROWS,
                (x1 - 1) / BAND_ROWS,
                bh,
                last_bw,
            ));
            if abort_on_px(marked_px) {
                return (u64::MAX, mask, ub_rows_val, false);
            }
        }
    }

    // Direction 1: Columns (fused single-pass ub + clean-prefix `l` + plateau-capable col bits)
    let col_limits = ChainLimits::new(Direction::Columns, band);
    let mut col_plat_known_no = [0_u64; 4];
    let mut col_plat_known_yes = [0_u64; 4];
    for bx in 0..block_cols {
        if skip_full.is_some_and(|s| s[1][bx]) {
            continue;
        }
        let mut edges = 0_usize;
        let mut l = block_rows;
        let (mut lo, mut hi) = (u32::MAX, 0_u32);
        for by in 0..block_rows {
            let (bmin, bmax) = block_ranges[by * block_cols + bx];
            let blen = BAND_ROWS.min(height - by * BAND_ROWS);
            if by == 0 {
                lo = bmin;
                hi = bmax;
                if has_edge(lo, hi) {
                    edges = blen;
                    l = 0;
                }
            } else if has_edge(bmin, bmax) {
                if l == block_rows {
                    l = by;
                }
                edges += blen;
                lo = bmin;
                hi = bmax;
            } else {
                lo = lo.min(bmin);
                hi = hi.max(bmax);
                if has_edge(lo, hi) {
                    if l == block_rows {
                        l = by;
                    }
                    edges += 1;
                    lo = bmin;
                    hi = bmax;
                }
            }
            if edges >= ub_plat_cap {
                break;
            }
        }
        if bx < 256 {
            let bit = 1_u64 << (bx & 63);
            if edges > 2 * LEAST_PAIRS {
                col_plat_known_yes[bx >> 6] |= bit;
            } else {
                col_plat_known_no[bx >> 6] |= bit;
            }
        }
        if edges < min_interior {
            if let Some(cf) = clean_full.as_deref_mut() {
                cf[1].set(bx);
            }
            continue;
        }
        let (mut rlo, mut rhi) = (u32::MAX, 0_u32);
        let mut r = block_rows;
        while r > l {
            let (bmin, bmax) = block_ranges[(r - 1) * block_cols + bx];
            let nlo = rlo.min(bmin);
            let nhi = rhi.max(bmax);
            if has_edge(nlo, nhi) {
                break;
            }
            rlo = nlo;
            rhi = nhi;
            r -= 1;
        }
        let lo2 = if l > 0 { l * BAND_ROWS + 1 } else { 2 };
        let hi2 = if r < block_rows {
            (r * BAND_ROWS).saturating_sub(1)
        } else {
            height.saturating_sub(2)
        };
        if hi2 < lo2.saturating_add(min_inner) {
            if let Some(cf) = clean_full.as_deref_mut() {
                cf[1].set(bx);
            }
            continue;
        }
        let pad = regularity_dilation_pad(hi2 - lo2, least, col_limits.longest);
        let y0 = lo2.saturating_sub(pad);
        let y1 = hi2.saturating_add(pad).min(height);
        if y0 < y1 {
            let bw = BAND_ROWS.min(width - bx * BAND_ROWS) as u64;
            for by in (y0 / BAND_ROWS)..=((y1 - 1) / BAND_ROWS) {
                let bh = BAND_ROWS.min(height - by * BAND_ROWS) as u64;
                marked_px = marked_px.saturating_add(mask.mark_px(by * block_cols + bx, bw * bh));
            }
            if abort_on_px(marked_px) {
                return (u64::MAX, mask, ub_rows_val, false);
            }
        }
    }

    // Directions 2 & 3: DownRight and DownLeft (single-pass span_env + stack L1 cache + early break)
    let span_env = |s: &DiagonalSpan| -> (u32, u32) {
        let row = &block_ranges[s.block_row * block_cols..][..block_cols];
        row[s.first_block..=s.last_block]
            .iter()
            .fold((u32::MAX, 0_u32), |(lo, hi), &(bmin, bmax)| {
                (lo.min(bmin), hi.max(bmax))
            })
    };
    let mut env_cache = [(0_u32, 0_u32); 128];
    for dir in [Direction::DownRight, Direction::DownLeft] {
        let di = dir.index();
        let diag_limits = ChainLimits::new(dir, band);
        let gcount = cached_all[di].len().div_ceil(BAND_ROWS);
        for gi in 0..gcount {
            if skip_full.is_some_and(|s| s[di][gi]) {
                continue;
            }
            let spans = &cached_spans[di][gi];
            let n = spans.len();
            if n == 0 {
                if let Some(cf) = clean_full.as_deref_mut() {
                    cf[di].set(gi);
                }
                continue;
            }
            let mut edges = 0_usize;
            let mut l = n;
            let (mut lo, mut hi) = (u32::MAX, 0_u32);
            let mut cached_len = 0_usize;
            for (k, span) in spans.iter().enumerate() {
                let (bmin, bmax) = span_env(span);
                if k < env_cache.len() {
                    env_cache[k] = (bmin, bmax);
                    cached_len = k + 1;
                }
                if k == 0 {
                    lo = bmin;
                    hi = bmax;
                    if has_edge(lo, hi) {
                        edges = span.samples;
                        l = 0;
                    }
                } else if has_edge(bmin, bmax) {
                    if l == n {
                        l = k;
                    }
                    edges += span.samples;
                    lo = bmin;
                    hi = bmax;
                } else {
                    lo = lo.min(bmin);
                    hi = hi.max(bmax);
                    if has_edge(lo, hi) {
                        if l == n {
                            l = k;
                        }
                        edges += 1;
                        lo = bmin;
                        hi = bmax;
                    }
                }
                if edges >= min_interior {
                    break;
                }
            }
            if edges < min_interior {
                if let Some(cf) = clean_full.as_deref_mut() {
                    cf[di].set(gi);
                }
                continue;
            }
            let (mut rlo, mut rhi) = (u32::MAX, 0_u32);
            let mut r = n;
            while r > l {
                let idx = r - 1;
                let (bmin, bmax) = if idx < cached_len {
                    env_cache[idx]
                } else {
                    span_env(&spans[idx])
                };
                let nlo = rlo.min(bmin);
                let nhi = rhi.max(bmax);
                if has_edge(nlo, nhi) {
                    break;
                }
                rlo = nlo;
                rhi = nhi;
                r -= 1;
            }
            let gs = gi * BAND_ROWS;
            let ge = (gs + BAND_ROWS).min(cached_all[di].len());
            let mut min_row = height;
            let mut max_row_end = 0_usize;
            for ln in &cached_all[di][gs..ge] {
                min_row = min_row.min(ln.row);
                max_row_end = max_row_end.max(ln.row + ln.length);
            }
            let lo2 = if l > 0 {
                (spans[l - 1].block_row + 1) * BAND_ROWS + 1
            } else {
                min_row.saturating_add(2)
            };
            let hi2 = if r < n {
                (spans[r].block_row * BAND_ROWS).saturating_sub(1)
            } else {
                max_row_end.saturating_sub(2)
            };
            if hi2 < lo2.saturating_add(min_inner) {
                if let Some(cf) = clean_full.as_deref_mut() {
                    cf[di].set(gi);
                }
                continue;
            }
            let pad = regularity_dilation_pad(hi2 - lo2, least, diag_limits.longest);
            let y0 = lo2.saturating_sub(pad).max(min_row);
            let y1 = hi2.saturating_add(pad).min(max_row_end);
            if y0 < y1 {
                let by_lo = y0 / BAND_ROWS;
                let by_hi = (y1 - 1) / BAND_ROWS;
                for span in spans {
                    if span.block_row >= by_lo && span.block_row <= by_hi {
                        let bh = BAND_ROWS.min(height - span.block_row * BAND_ROWS) as u64;
                        marked_px = marked_px.saturating_add(mask.mark_row_range_px(
                            span.block_row,
                            block_cols,
                            span.first_block,
                            span.last_block,
                            bh,
                            last_bw,
                        ));
                        if abort_on_px(marked_px) {
                            return (u64::MAX, mask, ub_rows_val, false);
                        }
                    }
                }
            }
        }
    }

    let any_active_col_plat = if marked_px == 0 {
        false
    } else if block_cols > 256 {
        true
    } else {
        let mut active_bx = [0_u64; 4];
        for (wi, &word) in mask.as_slice().iter().enumerate() {
            let mut w = word;
            let base = wi << 6;
            while w != 0 {
                let bit = w.trailing_zeros() as usize;
                w &= w - 1;
                let bx = (base + bit) % block_cols;
                active_bx[bx >> 6] |= 1_u64 << (bx & 63);
            }
        }
        let mut found = (0..4).any(|w| (active_bx[w] & col_plat_known_yes[w]) != 0);
        if !found {
            'check_unknown: for (wi, &word) in active_bx.iter().enumerate() {
                let mut unknown = word & !col_plat_known_no[wi];
                let base_bx = wi << 6;
                while unknown != 0 {
                    let bit = unknown.trailing_zeros() as usize;
                    unknown &= unknown - 1;
                    let bx = base_bx + bit;
                    if bx < block_cols
                        && block_col_edge_ub(
                            block_ranges,
                            height,
                            block_cols,
                            block_rows,
                            bx,
                            critical,
                        ) > 2 * LEAST_PAIRS
                    {
                        found = true;
                        break 'check_unknown;
                    }
                }
            }
        }
        found
    };
    (marked_px, mask, ub_rows_val, any_active_col_plat)
}

/// Computes a 100% sound pre-probe `[lo_at, hi_at)` pixel span covering every pixel of any valid
/// strong chain (`pairs >= least`) on a non-ambiguous sampled line with raw edges `edges`.
#[inline]
fn strong_chain_span_bounds_tight(
    edges: &[super::scan_q::EdgeQ],
    least: u8,
    longest: usize,
    line_len: usize,
) -> (usize, usize) {
    let m = if edges.last().is_some_and(|e| e.at() == line_len) {
        edges.len() - 1
    } else {
        edges.len()
    };
    if m < 3 || least < 2 {
        return (0, line_len);
    }
    let e1 = edges[1].at();
    let e2 = edges[2].at();
    let em2 = edges[m - 2].at();
    let em1 = edges[m - 1].at();
    let pad = if least >= 4 && m >= 2 * usize::from(least) - 1 {
        let lo2 = e1 + 1;
        let hi2 = em1.saturating_sub(1);
        let min_inner = 2 * usize::from(least) - 5;
        if hi2 < lo2.saturating_add(min_inner) {
            return (0, 0);
        }
        regularity_dilation_pad(hi2 - lo2, least, longest)
    } else {
        longest
    };
    let lo_at = if e1 + 1 > pad {
        (e2 + 1).saturating_sub(pad)
    } else {
        0
    };
    let hi_at = if em1.saturating_sub(1).saturating_add(pad) < line_len {
        em2.saturating_sub(1).saturating_add(pad).min(line_len)
    } else {
        line_len
    };
    (lo_at, hi_at)
}

type SampledBucketEntry = (u8, u16, u16, u16, u16, u16, u16);

/// Pre-probe tile-capped coherence bound (`#3B`): deposits each candidate sampled line's exact
/// `[lo_at, hi_at)` span into `tile_a_ub` and evaluates [`eval_tile_coherence_bound`], avoiding
/// the up-to-38.9x 4-direction overlap blowup of the scalar `34/7 * cand_w` check before probing.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "cold pre-probe tile-capped coherence bound across sampled candidate buckets"
)]
fn eval_pre_probe_tile_bound(
    j: usize,
    wide: usize,
    buckets: &[Vec<SampledBucketEntry>; 7],
    rm_q: &super::scan_q::FastRowMajorQ,
    cached_all: &[Vec<Line>; 4],
    dir_limits: &[ChainLimits; 4],
    least: u8,
    min_edges: usize,
    tile_side: usize,
    tile_cols: usize,
    tile_rows: usize,
    width: usize,
    height: usize,
    init_strong_w: u64,
    pre_tile_ub: &mut Vec<u16>,
    pre_tile_masks: &mut Vec<[u64; 4]>,
    pre_tile_touched: &mut Vec<u32>,
) -> u64 {
    let tile_count = tile_cols * tile_rows;
    let use_masks = tile_side == 16;
    if use_masks {
        if pre_tile_masks.len() != tile_count || pre_tile_ub.len() != tile_count {
            pre_tile_masks.clear();
            pre_tile_masks.resize(tile_count, [0_u64; 4]);
            pre_tile_ub.clear();
            pre_tile_ub.resize(tile_count, 0);
            pre_tile_touched.clear();
        }
    } else {
        pre_tile_masks.clear();
        pre_tile_ub.clear();
        pre_tile_ub.resize(tile_count, 0);
    }
    for bucket in buckets {
        for &(di_u8, _gi_u16, li_u16, slot_u16, len_u16, _ub_w, _ub_p) in bucket {
            let di = usize::from(di_u8);
            let li = usize::from(li_u16);
            let slot_idx = usize::from(slot_u16);
            let ln_len = usize::from(len_u16);
            let odir = DIRECTIONS[di];
            let lane = match odir {
                Direction::Rows => &rm_q.row_lanes[slot_idx],
                Direction::Columns => &rm_q.col_lanes[slot_idx],
                Direction::DownRight => &rm_q.dr_lanes[slot_idx],
                Direction::DownLeft => &rm_q.dl_lanes[slot_idx],
            };
            let (lo_at, hi_at) = if j == wide || lane.ambig || lane.peer_idx == u32::MAX {
                if lane.ambig {
                    (0, ln_len)
                } else {
                    strong_chain_span_bounds_tight(
                        &lane.edges,
                        least,
                        dir_limits[di].longest,
                        ln_len,
                    )
                }
            } else {
                let peer_edges = &rm_q.peer_pool[lane.peer_idx as usize].edges;
                if peer_edges.len() + 1 < min_edges {
                    continue;
                }
                strong_chain_span_bounds_tight(peer_edges, least, dir_limits[di].longest, ln_len)
            };
            if lo_at < hi_at {
                if use_masks {
                    deposit_sampled_run_into_tile_masks_16(
                        pre_tile_masks,
                        pre_tile_ub,
                        pre_tile_touched,
                        di,
                        cached_all[di][li],
                        slot_idx,
                        lo_at,
                        hi_at,
                        tile_cols,
                        height,
                    );
                } else {
                    deposit_sampled_run_into_tiles(
                        pre_tile_ub,
                        di,
                        cached_all[di][li],
                        slot_idx,
                        lo_at,
                        hi_at,
                        tile_side,
                        tile_cols,
                        height,
                    );
                }
            }
        }
    }
    if use_masks {
        update_ub_from_tile_masks_16(pre_tile_masks, pre_tile_ub, pre_tile_touched);
    }
    let bound =
        eval_tile_coherence_bound(pre_tile_ub, tile_cols, tile_rows, tile_side, width, height)
            .saturating_add(34_u64.saturating_mul(init_strong_w).div_ceil(7));
    if use_masks {
        clear_tile_masks_16(pre_tile_masks, pre_tile_ub, pre_tile_touched);
    }
    bound
}

type All4Cand = (u8, u16, u16, u16, u16, u16, u16);

/// Marks every `16x16` tile touched by `[from..to)` on line `ln` (direction `di`) into `mask`,
/// incrementing `marked_px` by exact clipped tile area on `0 -> 1` bit transitions and returning
/// `false` immediately as soon as `exceeds(*marked_px)` becomes `true`.
#[inline]
#[expect(
    clippy::too_many_arguments,
    reason = "hot immediate-abort 16x16 tile-union deposit across all four scan directions"
)]
fn mark_all4_segment_tier_a(
    mask: &mut BlockUnionMask,
    di: usize,
    ln: Line,
    from: usize,
    to: usize,
    width: usize,
    height: usize,
    block_cols: usize,
    last_bw: u64,
    marked_px: &mut u64,
    exceeds: &impl Fn(u64) -> bool,
) -> bool {
    if from >= to {
        return true;
    }
    match di {
        0 => {
            let ty = ln.row >> 4;
            let bh = BAND_ROWS.min(height - (ty << 4)) as u64;
            *marked_px = marked_px.saturating_add(mask.mark_row_range_px(
                ty,
                block_cols,
                from >> 4,
                (to - 1) >> 4,
                bh,
                last_bw,
            ));
            !exceeds(*marked_px)
        }
        1 => {
            let tx = ln.column >> 4;
            let bw = BAND_ROWS.min(width - (tx << 4)) as u64;
            for ty in (from >> 4)..=((to - 1) >> 4) {
                let bh = BAND_ROWS.min(height - (ty << 4)) as u64;
                *marked_px = marked_px.saturating_add(mask.mark_px(ty * block_cols + tx, bw * bh));
                if exceeds(*marked_px) {
                    return false;
                }
            }
            true
        }
        2 => {
            let mut x = ln.column + from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = x >> 4;
                let ty = y >> 4;
                let bw = BAND_ROWS.min(width - (tx << 4)) as u64;
                let bh = BAND_ROWS.min(height - (ty << 4)) as u64;
                *marked_px = marked_px.saturating_add(mask.mark_px(ty * block_cols + tx, bw * bh));
                if exceeds(*marked_px) {
                    return false;
                }
                let k = rem.min(16 - (x & 15)).min(16 - (y & 15));
                x += k;
                y += k;
                rem -= k;
            }
            true
        }
        _ => {
            let mut x = ln.column - from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = x >> 4;
                let ty = y >> 4;
                let bw = BAND_ROWS.min(width - (tx << 4)) as u64;
                let bh = BAND_ROWS.min(height - (ty << 4)) as u64;
                *marked_px = marked_px.saturating_add(mask.mark_px(ty * block_cols + tx, bw * bh));
                if exceeds(*marked_px) {
                    return false;
                }
                let k = rem.min((x & 15) + 1).min(16 - (y & 15));
                x = x.wrapping_sub(k);
                y += k;
                rem -= k;
            }
            true
        }
    }
}

/// Tier A `all4_q_ready` immediate-abort `1 KiB` stack-bitmask `16x16` tile-union upper bound.
///
/// Marks every `16x16` tile touched by already-found strong runs and by every remaining unprobed
/// candidate line's exact [`strong_chain_span_bounds_tight`] span (or `[0, ln_len)` when
/// `ambig`). Aborts immediately and returns `None` the instant `exceeds(marked_px)` triggers.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "all4_q_ready Tier A 1 KiB immediate-abort tile-union early exit"
)]
fn eval_all4_tile_union_tier_a(
    j: usize,
    wide: usize,
    found_runs: &[(Direction, usize, usize, usize)],
    remaining_buckets: &[Vec<All4Cand>],
    rm_q: &super::scan_q::FastRowMajorQ,
    cached_all: &[Vec<Line>; 4],
    dir_limits: &[ChainLimits; 4],
    least: u8,
    width: usize,
    height: usize,
    exceeds: &impl Fn(u64) -> bool,
) -> Option<(u64, BlockUnionMask)> {
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let mut mask = BlockUnionMask::new(block_rows * block_cols);
    if block_cols == 0 || block_rows == 0 {
        return Some((0, mask));
    }
    let last_bw = (width - (block_cols - 1) * BAND_ROWS) as u64;
    let mut marked_px = 0_u64;
    for &(r_dir, r_li, r_from, r_to) in found_runs {
        let di = r_dir.index();
        if !mark_all4_segment_tier_a(
            &mut mask,
            di,
            cached_all[di][r_li],
            r_from,
            r_to,
            width,
            height,
            block_cols,
            last_bw,
            &mut marked_px,
            exceeds,
        ) {
            return None;
        }
    }
    for bucket in remaining_buckets {
        for &(di_u8, _gi_u16, li_u16, slot_u16, len_u16, ub_w_u16, ub_p_u16) in bucket {
            let ub_j = if j == wide { ub_w_u16 } else { ub_p_u16 };
            if ub_j == 0 {
                continue;
            }
            let di = usize::from(di_u8);
            let li = usize::from(li_u16);
            let slot_idx = usize::from(slot_u16);
            let ln_len = usize::from(len_u16);
            let lane = match DIRECTIONS[di] {
                Direction::Rows => &rm_q.row_lanes[slot_idx],
                Direction::Columns => &rm_q.col_lanes[slot_idx],
                Direction::DownRight => &rm_q.dr_lanes[slot_idx],
                Direction::DownLeft => &rm_q.dl_lanes[slot_idx],
            };
            let (lo_at, hi_at) = if lane.ambig {
                (0, ln_len)
            } else if j == wide || lane.peer_idx == u32::MAX {
                strong_chain_span_bounds_tight(&lane.edges, least, dir_limits[di].longest, ln_len)
            } else {
                strong_chain_span_bounds_tight(
                    &rm_q.peer_pool[lane.peer_idx as usize].edges,
                    least,
                    dir_limits[di].longest,
                    ln_len,
                )
            };
            if lo_at < hi_at
                && !mark_all4_segment_tier_a(
                    &mut mask,
                    di,
                    cached_all[di][li],
                    lo_at,
                    hi_at,
                    width,
                    height,
                    block_cols,
                    last_bw,
                    &mut marked_px,
                    exceeds,
                )
            {
                return None;
            }
        }
    }
    Some((marked_px, mask))
}

#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot per-tile pixel-cap accumulation for Tier B"
)]
fn add_tile_ub_16(
    ub: &mut [u16],
    touched: &mut Vec<u32>,
    t: usize,
    seg_px: u16,
    cap: u16,
    running_total: &mut u64,
) {
    let cur = ub[t];
    if cur < cap {
        if cur == 0 {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "tile index fits u32 for all supported frame dimensions"
            )]
            touched.push(t as u32);
        }
        let next = cur.saturating_add(seg_px).min(cap);
        ub[t] = next;
        *running_total += u64::from(next - cur);
    }
}

/// Accumulates exact per-tile segment pixel counts along `[from..to)` on line `ln` (direction
/// `di`), capping each `16x16` tile at its clipped area `bw * bh` and returning `false`
/// immediately once `exceeds(*running_total)` becomes `true`.
#[inline]
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "hot immediate-abort per-tile pixel-cap deposit across all four scan directions"
)]
fn add_all4_segment_tier_b(
    tile_ub: &mut [u16],
    tile_touched: &mut Vec<u32>,
    di: usize,
    ln: Line,
    from: usize,
    to: usize,
    width: usize,
    height: usize,
    block_cols: usize,
    running_total: &mut u64,
    exceeds: &impl Fn(u64) -> bool,
) -> bool {
    if from >= to {
        return true;
    }
    match di {
        0 => {
            let ty = ln.row >> 4;
            let bh = BAND_ROWS.min(height - (ty << 4));
            let row_base = ty * block_cols;
            let mut x = from;
            while x < to {
                let tx = x >> 4;
                let x_end = ((tx + 1) << 4).min(to);
                let bw = BAND_ROWS.min(width - (tx << 4));
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "bw*bh <= 256 and x_end-x <= 16"
                )]
                let (cap, seg_px) = ((bw * bh) as u16, (x_end - x) as u16);
                add_tile_ub_16(
                    tile_ub,
                    tile_touched,
                    row_base + tx,
                    seg_px,
                    cap,
                    running_total,
                );
                if exceeds(*running_total) {
                    return false;
                }
                x = x_end;
            }
            true
        }
        1 => {
            let tx = ln.column >> 4;
            let bw = BAND_ROWS.min(width - (tx << 4));
            let mut y = from;
            while y < to {
                let ty = y >> 4;
                let y_end = ((ty + 1) << 4).min(to);
                let bh = BAND_ROWS.min(height - (ty << 4));
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "bw*bh <= 256 and y_end-y <= 16"
                )]
                let (cap, seg_px) = ((bw * bh) as u16, (y_end - y) as u16);
                add_tile_ub_16(
                    tile_ub,
                    tile_touched,
                    ty * block_cols + tx,
                    seg_px,
                    cap,
                    running_total,
                );
                if exceeds(*running_total) {
                    return false;
                }
                y = y_end;
            }
            true
        }
        2 => {
            let mut x = ln.column + from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = x >> 4;
                let ty = y >> 4;
                let k = rem.min(16 - (x & 15)).min(16 - (y & 15));
                let bw = BAND_ROWS.min(width - (tx << 4));
                let bh = BAND_ROWS.min(height - (ty << 4));
                #[expect(clippy::cast_possible_truncation, reason = "bw*bh <= 256 and k <= 16")]
                let (cap, seg_px) = ((bw * bh) as u16, k as u16);
                add_tile_ub_16(
                    tile_ub,
                    tile_touched,
                    ty * block_cols + tx,
                    seg_px,
                    cap,
                    running_total,
                );
                if exceeds(*running_total) {
                    return false;
                }
                x += k;
                y += k;
                rem -= k;
            }
            true
        }
        _ => {
            let mut x = ln.column - from;
            let mut y = ln.row + from;
            let mut rem = to - from;
            while rem > 0 {
                let tx = x >> 4;
                let ty = y >> 4;
                let k = rem.min((x & 15) + 1).min(16 - (y & 15));
                let bw = BAND_ROWS.min(width - (tx << 4));
                let bh = BAND_ROWS.min(height - (ty << 4));
                #[expect(clippy::cast_possible_truncation, reason = "bw*bh <= 256 and k <= 16")]
                let (cap, seg_px) = ((bw * bh) as u16, k as u16);
                add_tile_ub_16(
                    tile_ub,
                    tile_touched,
                    ty * block_cols + tx,
                    seg_px,
                    cap,
                    running_total,
                );
                if exceeds(*running_total) {
                    return false;
                }
                x = x.wrapping_sub(k);
                y += k;
                rem -= k;
            }
            true
        }
    }
}

/// Tier B `all4_q_ready` immediate-abort `16 KiB` L1D-resident `u16` per-tile pixel-cap upper
/// bound (reusing `cached_tile_ub[0]` / `cached_tile_touched[0]`).
///
/// Always zeroes every touched entry in `tile_ub` before returning. On `Some(total)`, leaves
/// `tile_touched` populated so the caller can mark touched tile rows/cols if `any_row_plateau`
/// is set (and then clear `tile_touched`). On `None` (immediate abort), clears `tile_touched`.
#[inline(never)]
#[expect(
    clippy::too_many_arguments,
    reason = "all4_q_ready Tier B 16 KiB per-tile pixel-cap early exit"
)]
fn eval_all4_tile_ub_tier_b(
    j: usize,
    wide: usize,
    found_runs: &[(Direction, usize, usize, usize)],
    remaining_buckets: &[Vec<All4Cand>],
    rm_q: &super::scan_q::FastRowMajorQ,
    cached_all: &[Vec<Line>; 4],
    dir_limits: &[ChainLimits; 4],
    least: u8,
    width: usize,
    height: usize,
    tile_ub: &mut Vec<u16>,
    tile_touched: &mut Vec<u32>,
    exceeds: &impl Fn(u64) -> bool,
) -> Option<u64> {
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let block_count = block_cols * block_rows;
    if block_count == 0 {
        tile_touched.clear();
        return Some(0);
    }
    if tile_ub.len() == block_count {
        tile_ub.fill(0);
    } else {
        tile_ub.clear();
        tile_ub.resize(block_count, 0);
    }
    tile_touched.clear();
    let mut running_total = 0_u64;
    let mut aborted = false;
    for &(r_dir, r_li, r_from, r_to) in found_runs {
        let di = r_dir.index();
        if !add_all4_segment_tier_b(
            tile_ub,
            tile_touched,
            di,
            cached_all[di][r_li],
            r_from,
            r_to,
            width,
            height,
            block_cols,
            &mut running_total,
            exceeds,
        ) {
            aborted = true;
            break;
        }
    }
    if !aborted {
        'outer: for bucket in remaining_buckets {
            for &(di_u8, _gi_u16, li_u16, slot_u16, len_u16, ub_w_u16, ub_p_u16) in bucket {
                let ub_j = if j == wide { ub_w_u16 } else { ub_p_u16 };
                if ub_j == 0 {
                    continue;
                }
                let di = usize::from(di_u8);
                let li = usize::from(li_u16);
                let slot_idx = usize::from(slot_u16);
                let ln_len = usize::from(len_u16);
                let lane = match DIRECTIONS[di] {
                    Direction::Rows => &rm_q.row_lanes[slot_idx],
                    Direction::Columns => &rm_q.col_lanes[slot_idx],
                    Direction::DownRight => &rm_q.dr_lanes[slot_idx],
                    Direction::DownLeft => &rm_q.dl_lanes[slot_idx],
                };
                let (lo_at, hi_at) = if lane.ambig {
                    (0, ln_len)
                } else if j == wide || lane.peer_idx == u32::MAX {
                    strong_chain_span_bounds_tight(
                        &lane.edges,
                        least,
                        dir_limits[di].longest,
                        ln_len,
                    )
                } else {
                    strong_chain_span_bounds_tight(
                        &rm_q.peer_pool[lane.peer_idx as usize].edges,
                        least,
                        dir_limits[di].longest,
                        ln_len,
                    )
                };
                if lo_at < hi_at
                    && !add_all4_segment_tier_b(
                        tile_ub,
                        tile_touched,
                        di,
                        cached_all[di][li],
                        lo_at,
                        hi_at,
                        width,
                        height,
                        block_cols,
                        &mut running_total,
                        exceeds,
                    )
                {
                    aborted = true;
                    break 'outer;
                }
            }
        }
    }
    for &t in tile_touched.iter() {
        tile_ub[t as usize] = 0;
    }
    if aborted {
        tile_touched.clear();
        None
    } else {
        Some(running_total)
    }
}

fn mark_touched_tiles_active_rows_cols(
    touched: &[u32],
    width: usize,
    height: usize,
    block_cols: usize,
    active_rows: &mut [u64],
    active_cols: &mut [u64],
) {
    for &t in touched {
        let idx = t as usize;
        let by = idx / block_cols;
        let bx = idx % block_cols;
        let y0 = by * BAND_ROWS;
        let y1 = (y0 + BAND_ROWS).min(height);
        let x0 = bx * BAND_ROWS;
        let x1 = (x0 + BAND_ROWS).min(width);
        mark_bit_range(active_rows, y0, y1);
        mark_bit_range(active_cols, x0, x1);
    }
}

type SampledHitRun = (u8, u16, u16, u16, u16);
type SampledBucketCand = (u8, u16, u16, u16, u16, u16, u16);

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
#[expect(
    clippy::similar_names,
    reason = "dr/dl and wide/peer scratch bindings mirror the four scan directions"
)]
pub(super) fn covered_union<const N: usize>(
    view: super::scan_q::PlaneView<'_>,
    width: usize,
    rules: [CriticalDifference; N],
    cutoff: Option<u32>,
    band: &Band,
    least: u8,
    block_ranges: Option<&[(u32, u32)]>,
    needs_empty_proof: bool,
    allow_sampled: bool,
    skip: Option<&GroupSkipMasks>,
    cache: &mut Option<BoundLines>,
    bitmaps: &mut [Vec<u64>; 2],
    edge_cache: &mut [EdgeCache; 2],
    exceeds: &impl Fn(u64) -> bool,
) -> ([(CoveredBounds, bool); N], [Option<StageCleanGroups>; N]) {
    let plane_len = view.len();
    let height = plane_len / width;
    let record_clean = block_ranges.is_some();
    let mut clean_out: [Option<StageCleanGroups>; N] =
        std::array::from_fn(|_| record_clean.then(|| StageCleanGroups::new(width, height)));

    let mut results: [CoveredBounds; N] = std::array::from_fn(|_| CoveredBounds {
        covered: 0,
        active_rows: vec![0; height.div_ceil(64)],
        active_cols: vec![0; width.div_ceil(64)],
        any_row_plateau: false,
        skipped_candidates: false,
        unsampled_exact: false,
    });
    let mut bitmap_active = [false; N];
    let mut deferred_runs: [Vec<(Direction, usize, usize, usize)>; N] =
        std::array::from_fn(|_| Vec::new());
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

    // The fast lanes keep a chain's period in 16 bits of 1/16 pixel, so they serve only a band
    // whose fine end lies below 4,096 pixels. Past it the lines are read in full.
    let fine_end_fits = u16::try_from(band.finest / fine_unit).is_ok();
    let lane_params = if fine_end_fits
        && (view.plane_q.is_some()
            || block_ranges.is_some_and(|r| r.iter().all(|&(_, max)| i32::try_from(max).is_ok())))
    {
        absolute_only(rules[0])
            .zip(absolute_only(rules[N - 1]))
            .filter(|(a, b)| a.0 == b.0 && i32::try_from(a.0).is_ok())
    } else {
        None
    };
    let use_row_major = width >= BAND_ROWS && height >= BAND_ROWS && lane_params.is_some();
    let q_limits_opt = lane_params.and_then(|(a, b)| {
        let ll = super::scan_fast::FastLaneLimits::new(a.0, a.1.max(b.1), a.1.min(b.1));
        let sdr_lum = view.plane_q.is_some()
            || block_ranges.map_or_else(
                || match view.oracle {
                    super::scan_q::ExactLuminance::Plane(p) => {
                        p.iter().fold(0_u32, |m, &v| m.max(v)) < (255_u32 << 16)
                    }
                    super::scan_q::ExactLuminance::Frame { .. } => false,
                },
                |br| br.iter().fold(0_u32, |m, &(_, hi)| m.max(hi)) < (255_u32 << 16),
            );
        super::scan_q::FastLaneLimitsQ::try_new(ll, width, height, sdr_lum)
    });
    let mut legacy_plane_buf: Vec<u32> = Vec::new();
    let legacy_plane: &[u32] = if !use_row_major || q_limits_opt.is_none() {
        view.oracle.materialize_into(&mut legacy_plane_buf)
    } else {
        match view.oracle {
            super::scan_q::ExactLuminance::Plane(p) => p,
            super::scan_q::ExactLuminance::Frame { .. } => &[],
        }
    };
    let mut oracle_line_buf: Vec<u32> = Vec::new();
    let mut oracle_rgb_buf: Vec<[u8; 3]> = Vec::new();
    let check_row_plateau = |y: usize,
                             rule: CriticalDifference,
                             line_buf: &mut Vec<u32>,
                             rgb_buf: &mut Vec<[u8; 3]>|
     -> bool {
        if let Some(pq) = view.plane_q
            && !super::detector::plateau::has_possible_plateau_run_q(
                &pq[y * width..(y + 1) * width],
                rule,
            )
        {
            return false;
        }
        let row_slice = view.oracle.row_slice(y, width, line_buf, rgb_buf);
        super::detector::plateau::has_possible_plateau_run(row_slice, rule)
    };
    let BoundLines {
        all: cached_all,
        spans: cached_spans,
        rm_fast,
        rm_q,
        pair_identical_valid,
        tile_ub: cached_tile_ub,
        tile_masks: cached_tile_masks,
        tile_touched: cached_tile_touched,
        ..
    } = cached;
    rm_q.valid_plane_ptr = 0;
    *pair_identical_valid = false;
    let sdr_all4_eligible = usize::from(least) >= LEAST_PAIRS
        && width >= 16
        && height >= 16
        && use_row_major
        && q_limits_opt.is_some();
    let mut do_full_all4 = !allow_sampled;
    let want_edge_cache = needs_empty_proof && !allow_sampled;
    let mut three_dirs_scanned = false;
    let mut sampled_layout = false;
    let mut rows_sampled_scanned = false;
    let mut rows_full_scanned = false;
    let mut full_all4_scanned = false;
    let mut rm_used_q = false;
    let mut exact_w_scratch: Vec<super::scan_fast::FastEdge> = Vec::new();
    let mut exact_p_scratch: Vec<super::scan_fast::FastEdge> = Vec::new();
    let mut rows_sampled_groups: Vec<bool> = Vec::new();
    let mut rows_full_groups: Vec<bool> = Vec::new();
    let mut ub_rows_val_all4: Vec<usize> = Vec::new();
    let mut any_active_col_plat_all4 = true;
    let mut any_row_group_missing_from_rm_q = false;
    let mut col_active_groups: Vec<bool> = Vec::new();
    let mut col_sampled_groups: Vec<bool> = Vec::new();
    let mut dr_active_groups: Vec<bool> = Vec::new();
    let mut dl_active_groups: Vec<bool> = Vec::new();
    let mut dr_sampled_groups: Vec<bool> = Vec::new();
    let mut dl_sampled_groups: Vec<bool> = Vec::new();
    let mut remaining_cand = [0_usize; N];
    let mut row_strong_px = [0_usize; N];
    let mut row_line_strong = [0_usize; N];
    let unrefined = [false; N];
    let mut lanes: [Lane; BAND_ROWS] = std::array::from_fn(|_| Lane::default());
    let mut fallback = Vec::new();
    let mut possible_overlap = [block_ranges.is_none(); N];
    let mut spans: [Vec<(usize, usize)>; N] = std::array::from_fn(|_| Vec::new());
    let mut extent = [(usize::MAX, 0usize); N];
    let mut sampled_hit_runs: [Vec<SampledHitRun>; N] = core::array::from_fn(|_| Vec::new());
    let mut sampled_hit_index: [Vec<(u32, u32, u16)>; N] = core::array::from_fn(|_| Vec::new());

    // Cold pre-scan Regularity-Span Block-Envelope Skip (`#3A`):
    // Using ONLY `block_ranges` and `cached_spans` (zero pixel reads), bound the 4-direction
    // union of `16x16` blocks that can hold any valid strong chain (`least >= 4`). When the
    // exact block-union area does not exceed the area limit (and `!needs_empty_proof`, or
    // `union_px == 0` which proves empty unconditionally), skip `scan_all4_sampled_q`,
    // `cov.probe`, and `scan_all4_full_q` completely.
    if let Some(ranges) = block_ranges
        && usize::from(least) >= 4
    {
        let skip_full = skip.map(|s| &s.full);
        let order: [usize; N] = if N == 2
            && critical_is_subset(rules[0], rules[1])
            && !critical_is_subset(rules[1], rules[0])
        {
            core::array::from_fn(|k| 1 - k)
        } else {
            core::array::from_fn(|k| k)
        };
        let mut first_done_and_no_plat = false;
        let mut first_covered = 0_usize;
        let mut first_empty = false;
        let first_idx = order[0];
        for (ord_pos, &j) in order.iter().enumerate() {
            if finished[j] {
                continue;
            }
            if ord_pos > 0
                && critical_is_subset(rules[j], rules[first_idx])
                && (first_empty || first_done_and_no_plat)
            {
                if first_empty {
                    results[j].covered = 0;
                    results[j].any_row_plateau = false;
                    results[j].skipped_candidates = false;
                    results[j].unsampled_exact = true;
                    if let Some(src) = clean_out[first_idx].as_ref().map(|c| c.full.clone())
                        && let Some(dst) = clean_out[j].as_mut()
                    {
                        for (dst_dir, src_dir) in dst.full.iter_mut().zip(&src) {
                            dst_dir.or_assign(src_dir);
                        }
                    }
                } else {
                    results[j].covered = first_covered;
                    results[j].any_row_plateau = false;
                    results[j].skipped_candidates = true;
                    results[j].unsampled_exact = true;
                }
                finished[j] = true;
                continue;
            }
            if ord_pos > 0 && rules[j] == rules[first_idx] {
                continue;
            }
            let abort_on_px = |px: u64| {
                if needs_empty_proof {
                    px > 0
                } else {
                    exceeds(px)
                }
            };
            let (union_px, union_mask, ub_rows_val, any_active_col_plat) =
                regularity_span_block_union(
                    ranges,
                    width,
                    height,
                    rules[j],
                    band,
                    least,
                    cached_all,
                    cached_spans,
                    skip_full,
                    clean_out[j].as_mut().map(|co| &mut co.full),
                    &abort_on_px,
                );
            if union_px == 0 {
                results[j].covered = 0;
                results[j].any_row_plateau = false;
                results[j].skipped_candidates = false;
                results[j].unsampled_exact = true;
                finished[j] = true;
                if ord_pos == 0 {
                    first_empty = true;
                }
            } else if !needs_empty_proof && union_px != u64::MAX && !exceeds(union_px) {
                if any_active_col_plat {
                    let mut found_plat = false;
                    for (gi, grp) in cached_all[0].chunks(BAND_ROWS).enumerate() {
                        if !union_mask.row_has_any(gi, block_cols)
                            || usize::from(ub_rows_val.get(gi)) <= 2 * LEAST_PAIRS
                            || skip.is_some_and(|s| s.no_row_plateau[gi])
                        {
                            continue;
                        }
                        let mut band_hit = false;
                        for &ln in grp {
                            if check_row_plateau(
                                ln.row,
                                rules[j],
                                &mut oracle_line_buf,
                                &mut oracle_rgb_buf,
                            ) {
                                results[j].any_row_plateau = true;
                                band_hit = true;
                                found_plat = true;
                                break;
                            }
                        }
                        if found_plat {
                            break;
                        }
                        if !band_hit {
                            if let Some(co) = clean_out[j].as_mut() {
                                co.no_row_plateau.set(gi);
                            }
                            if N == 2
                                && critical_is_subset(rules[1 - j], rules[j])
                                && let Some(co) = clean_out[1 - j].as_mut()
                            {
                                co.no_row_plateau.set(gi);
                            }
                        }
                    }
                }
                if results[j].any_row_plateau {
                    union_mask.mark_active_rows_cols(
                        width,
                        height,
                        block_cols,
                        &mut results[j].active_rows,
                        &mut results[j].active_cols,
                    );
                }
                results[j].covered = usize::try_from(union_px).unwrap_or(usize::MAX);
                results[j].skipped_candidates = true;
                results[j].unsampled_exact = true;
                finished[j] = true;
                if ord_pos == 0 && !results[j].any_row_plateau {
                    first_done_and_no_plat = true;
                    first_covered = results[j].covered;
                }
            }
        }
        if finished.iter().all(|&v| v) {
            let bounds = results.map(|bound| (bound, false));
            return (bounds, clean_out);
        }
    }

    // Single-pass fused Sampled-Line Coherence pre-pass for SDR (`q_limits_opt.is_some()`):
    // Scans 50% Rows (`y % 2 == 0`, mult=2) + 50% Cols (`x % 2 == 0`, mult=2) + 66.7% DR/DL
    // (`d % 3 != 2`, mult=2) in ONE 1.66 KiB L1D-tiled pass with lazy tile quantization, then
    // applies zero-probe `cand_w` budget and 5-bucket cheap-first / long-first probing.
    if allow_sampled
        && sdr_all4_eligible
        && let Some(ql) = q_limits_opt
    {
        let (a, b) = lane_params.unwrap();
        let wide = usize::from(b.1 > a.1);
        let ub_rows_val: Vec<usize> = cached_all[Direction::Rows.index()]
            .chunks(BAND_ROWS)
            .enumerate()
            .map(|(gi, _)| {
                let Some(ranges) = block_ranges else {
                    return usize::MAX;
                };
                block_row_edge_ub(ranges, width, block_cols, gi, rules[wide])
            })
            .collect();
        let ub_rows: Vec<bool> = ub_rows_val.iter().map(|&u| u >= min_interior).collect();
        for (gi, &u) in ub_rows_val.iter().enumerate() {
            if u < min_interior && u <= 2 * LEAST_PAIRS {
                for j in 0..N {
                    if !finished[j]
                        && let Some(co) = clean_out[j].as_mut()
                    {
                        co.full[0].set(gi);
                    }
                }
            }
        }
        let ub_cols_val: Vec<usize> = cached_all[Direction::Columns.index()]
            .chunks(BAND_ROWS)
            .enumerate()
            .map(|(gi, _)| {
                let Some(ranges) = block_ranges else {
                    return usize::MAX;
                };
                block_col_edge_ub(ranges, height, block_cols, block_rows, gi, rules[wide])
            })
            .collect();
        let ub_cols: Vec<bool> = ub_cols_val.iter().map(|&u| u >= min_interior).collect();
        let any_active_col_plat = ub_cols_val.iter().any(|&u| u > 2 * LEAST_PAIRS);
        let compute_diag_ub_active = |d: Direction| -> Vec<bool> {
            cached_all[d.index()]
                .chunks(BAND_ROWS)
                .enumerate()
                .map(|(gi, _)| {
                    let Some(ranges) = block_ranges else {
                        return true;
                    };
                    let ub = diag_group_edge_ub(
                        &cached_spans[d.index()][gi],
                        ranges,
                        block_cols,
                        rules[wide],
                    );
                    ub >= min_interior
                })
                .collect()
        };
        let ub_dr = compute_diag_ub_active(Direction::DownRight);
        let ub_dl = compute_diag_ub_active(Direction::DownLeft);
        for (odir, ub_g) in [
            (Direction::Columns, &ub_cols),
            (Direction::DownRight, &ub_dr),
            (Direction::DownLeft, &ub_dl),
        ] {
            let di = odir.index();
            for (gi, &u) in ub_g.iter().enumerate() {
                if !u {
                    for j in 0..N {
                        if !finished[j]
                            && let Some(co) = clean_out[j].as_mut()
                        {
                            co.full[di].set(gi);
                        }
                    }
                }
            }
        }
        let mut init_strong_w = [0_u64; N];
        let mut any_nonzero_cd_skipped = false;
        let mut apply_sampled_cached = |d: Direction, ub: &[bool]| -> (Vec<bool>, Vec<bool>) {
            let di = d.index();
            let mult = 2_u64;
            let mut pass1 = Vec::with_capacity(ub.len());
            let mut clean_s = Vec::with_capacity(ub.len());
            for (gi, &u) in ub.iter().enumerate() {
                if !u {
                    pass1.push(false);
                    clean_s.push(false);
                    continue;
                }
                let is_clean_s = skip.is_some_and(|s| s.sampled[di][gi]);
                if is_clean_s {
                    pass1.push(false);
                    clean_s.push(false);
                    continue;
                }
                let all_cached = skip.is_some_and(|s| {
                    s.sampled_spx.len() >= N
                        && (0..N).all(|j| finished[j] || s.sampled_spx[j][di][gi].is_some())
                });
                if all_cached {
                    let s = skip.unwrap();
                    let mut any_nz = false;
                    for j in 0..N {
                        if !finished[j]
                            && let Some(spx) = s.sampled_spx[j][di][gi]
                            && spx > 0
                        {
                            any_nz = true;
                            init_strong_w[j] = init_strong_w[j]
                                .saturating_add(mult.saturating_mul(u64::from(spx)));
                        }
                    }
                    if di != 0 && any_nz {
                        any_nonzero_cd_skipped = true;
                    }
                    pass1.push(false);
                    clean_s.push(true);
                } else {
                    pass1.push(true);
                    clean_s.push(true);
                }
            }
            (pass1, clean_s)
        };
        let (rows_s, _) = apply_sampled_cached(Direction::Rows, &ub_rows);
        let (cols_s, cols_s_clean) = apply_sampled_cached(Direction::Columns, &ub_cols);
        let (dr_s, dr_s_clean) = apply_sampled_cached(Direction::DownRight, &ub_dr);
        let (dl_s, dl_s_clean) = apply_sampled_cached(Direction::DownLeft, &ub_dl);
        let apply_full_skip = |d: Direction, ub: &[bool]| -> Vec<bool> {
            let di = d.index();
            ub.iter()
                .enumerate()
                .map(|(gi, &u)| u && !skip.is_some_and(|s| s.full[di][gi]))
                .collect()
        };
        let cols = apply_full_skip(Direction::Columns, &ub_cols);
        let dr = apply_full_skip(Direction::DownRight, &ub_dr);
        let dl = apply_full_skip(Direction::DownLeft, &ub_dl);
        let init_all_busted = (0..N)
            .all(|j| finished[j] || exceeds(34_u64.saturating_mul(init_strong_w[j]).div_ceil(7)));
        if init_all_busted {
            do_full_all4 = true;
        } else {
            let scan_rows_s = rows_s.iter().any(|&v| v);
            let scan_cols_s = cols_s.iter().any(|&v| v);
            let scan_right_s = dr_s.iter().any(|&v| v);
            let scan_left_s = dl_s.iter().any(|&v| v);
            let scan_cols = cols.iter().any(|&v| v);
            let scan_right = dr.iter().any(|&v| v);
            let scan_left = dl.iter().any(|&v| v);
            let need_peer = ql.raw.peer < ql.raw.dark && !finished[1 - wide];
            if scan_rows_s || scan_cols_s || scan_right_s || scan_left_s {
                if need_peer {
                    super::scan_q::scan_all4_sampled_q::<true>(
                        view,
                        width,
                        height,
                        ql,
                        block_ranges,
                        block_cols,
                        scan_rows_s,
                        scan_cols_s,
                        scan_right_s,
                        scan_left_s,
                        &rows_s,
                        &cols_s,
                        &dr_s,
                        &dl_s,
                        rm_q,
                    );
                } else {
                    super::scan_q::scan_all4_sampled_q::<false>(
                        view,
                        width,
                        height,
                        ql,
                        block_ranges,
                        block_cols,
                        scan_rows_s,
                        scan_cols_s,
                        scan_right_s,
                        scan_left_s,
                        &rows_s,
                        &cols_s,
                        &dr_s,
                        &dl_s,
                        rm_q,
                    );
                }
            }
            let mut cand_w = [0_u64; N];
            let mut buckets: [Vec<SampledBucketCand>; 7] = Default::default();
            let dir_limits: [ChainLimits; 4] =
                core::array::from_fn(|di| ChainLimits::new(DIRECTIONS[di], band));
            let active_lists = [&rows_s, &cols_s, &dr_s, &dl_s];
            let mut grp_unprobed: [Vec<u16>; 4] =
                core::array::from_fn(|di| vec![0_u16; cached_all[di].len().div_ceil(BAND_ROWS)]);
            let mut grp_spx: [[Vec<u32>; 4]; N] = core::array::from_fn(|_| {
                core::array::from_fn(|di| vec![0_u32; cached_all[di].len().div_ceil(BAND_ROWS)])
            });
            let mut band_even_had_plat = vec![false; ub_rows_val.len()];
            for (&odir, &active_g) in DIRECTIONS.iter().zip(&active_lists) {
                let di = odir.index();
                let mult = 2_u64;
                for (gi, grp) in cached_all[di].chunks(BAND_ROWS).enumerate() {
                    if !active_g[gi] {
                        continue;
                    }
                    let mut grp_has_cand = [false; N];
                    for (i, &ln) in grp.iter().enumerate() {
                        let li = gi * BAND_ROWS + i;
                        let slot_idx = match odir {
                            Direction::Rows => {
                                if (li & 1) != 0 {
                                    continue;
                                }
                                if any_active_col_plat {
                                    let lane = &mut rm_q.row_lanes[li];
                                    let has_plat = lane.ambig
                                        || super::scan_q::finalize_row_plateau_cand_q(
                                            lane,
                                            rm_q.row_lo[li],
                                            rm_q.row_hi[li],
                                        );
                                    if has_plat {
                                        let mut this_row_wide_hit = false;
                                        if check_row_plateau(
                                            li,
                                            rules[wide],
                                            &mut oracle_line_buf,
                                            &mut oracle_rgb_buf,
                                        ) {
                                            results[wide].any_row_plateau = true;
                                            band_even_had_plat[gi] = true;
                                            this_row_wide_hit = true;
                                        }
                                        if N == 2
                                            && !finished[1 - wide]
                                            && results[wide].any_row_plateau
                                            && !results[1 - wide].any_row_plateau
                                        {
                                            results[1 - wide].any_row_plateau = if this_row_wide_hit
                                                && !lane.ambig
                                                && lane.peer_idx == u32::MAX
                                            {
                                                true
                                            } else {
                                                check_row_plateau(
                                                    li,
                                                    rules[1 - wide],
                                                    &mut oracle_line_buf,
                                                    &mut oracle_rgb_buf,
                                                )
                                            };
                                        }
                                    }
                                }
                                li
                            }
                            Direction::Columns => {
                                if (li & 1) != 0 {
                                    continue;
                                }
                                li
                            }
                            Direction::DownRight => {
                                let d = if li < width {
                                    height - 1 + li
                                } else {
                                    height - 2 - (li - width)
                                };
                                if d % 3 == 2 {
                                    continue;
                                }
                                d
                            }
                            Direction::DownLeft => {
                                if li % 3 == 2 {
                                    continue;
                                }
                                li
                            }
                        };
                        let lane = match odir {
                            Direction::Rows => &rm_q.row_lanes[slot_idx],
                            Direction::Columns => &rm_q.col_lanes[slot_idx],
                            Direction::DownRight => &rm_q.dr_lanes[slot_idx],
                            Direction::DownLeft => &rm_q.dl_lanes[slot_idx],
                        };
                        if lane.ambig || lane.edges.len() + 1 >= min_edges {
                            let o_longest = dir_limits[di].longest;
                            let ub_w = if lane.ambig {
                                ln.length
                            } else {
                                strong_line_ub_edges_q(&lane.edges, least, o_longest, ln.length)
                            };
                            let wlen_w = mult.saturating_mul(ub_w as u64);
                            cand_w[wide] = cand_w[wide].saturating_add(wlen_w);
                            grp_has_cand[wide] = true;
                            let mut ub_p = 0_usize;
                            if N == 2 {
                                let p_cand = lane.ambig
                                    || lane.peer_idx == u32::MAX
                                    || rm_q.peer_pool[lane.peer_idx as usize].edges.len() + 1
                                        >= min_edges;
                                if p_cand {
                                    ub_p = if lane.ambig {
                                        ln.length
                                    } else if lane.peer_idx == u32::MAX {
                                        ub_w
                                    } else {
                                        strong_line_ub_edges_q(
                                            &rm_q.peer_pool[lane.peer_idx as usize].edges,
                                            least,
                                            o_longest,
                                            ln.length,
                                        )
                                    };
                                    cand_w[1 - wide] = cand_w[1 - wide]
                                        .saturating_add(mult.saturating_mul(ub_p as u64));
                                    grp_has_cand[1 - wide] = true;
                                }
                            }
                            grp_unprobed[di][gi] += 1;
                            let b_idx = if di == 0 {
                                usize::from(lane.ambig || lane.edges.len() > 20)
                            } else if ln.length < 512 {
                                6
                            } else if !lane.ambig && lane.edges.len() <= 14 {
                                2
                            } else if !lane.ambig && lane.edges.len() <= 24 {
                                3
                            } else if !lane.ambig && lane.edges.len() <= 48 {
                                4
                            } else {
                                5
                            };
                            #[expect(
                                clippy::cast_possible_truncation,
                                reason = "MAX_Q_DIM=16383 guarantees di<=3, gi/li/slot_idx/len/ub fit in u16"
                            )]
                            buckets[b_idx].push((
                                di as u8,
                                gi as u16,
                                li as u16,
                                slot_idx as u16,
                                ln.length as u16,
                                ub_w as u16,
                                ub_p as u16,
                            ));
                        }
                    }
                    if di == 0 {
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "2 * LEAST_PAIRS + 1 = 11 fits in u8"
                        )]
                        const MIN_PLAT_JUMPS: u8 = (2 * LEAST_PAIRS + 1) as u8;
                        let all_odd_clean = any_active_col_plat
                            && view.plane_q.is_none()
                            && !band_even_had_plat[gi]
                            && grp.iter().enumerate().all(|(i, &ln)| {
                                (i & 1) == 0
                                    || rm_q.odd_row_plat[ln.row].max_streak < MIN_PLAT_JUMPS
                            });
                        if ub_rows_val[gi] <= 2 * LEAST_PAIRS || all_odd_clean {
                            for co in clean_out.iter_mut().flatten() {
                                co.no_row_plateau.set(gi);
                            }
                        }
                    }
                    for j in 0..N {
                        if !finished[j]
                            && !grp_has_cand[j]
                            && let Some(co) = clean_out[j].as_mut()
                        {
                            co.sampled[di].set(gi);
                        }
                    }
                }
            }
            let mut wide_plat_clean = false;
            let mut check_lazy_row_plateau =
                |j: usize,
                 wide_finished: bool,
                 rm_q: &mut super::scan_q::FastRowMajorQ,
                 results: &mut [CoveredBounds; N],
                 clean_out: &mut [Option<StageCleanGroups>; N],
                 line_buf: &mut Vec<u32>,
                 rgb_buf: &mut Vec<[u8; 3]>| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "2 * LEAST_PAIRS + 1 = 11 fits in u8"
                    )]
                    const MIN_PLAT_JUMPS: u8 = (2 * LEAST_PAIRS + 1) as u8;
                    if !any_active_col_plat || results[j].any_row_plateau || wide_plat_clean {
                        return;
                    }
                    // On 2-lane plans (e.g. ITU-R + NHK), `peer` (`j = 0`) often finishes before
                    // `wide` (`j = 1`). Scan with `wide`'s looser `dark_q` first in a single pass:
                    // if `wide` is clean, BOTH lanes are proved clean in one 540-row pass instead of
                    // two; only if `wide` hits do we check `rules[peer]` on that row and subsequent
                    // rows.
                    let try_wide_first =
                        N == 2 && j != wide && !wide_finished && !results[wide].any_row_plateau;
                    let mut wide_found = false;
                    let mut cur_dark_q = if try_wide_first || j == wide {
                        ql.dark_q
                    } else {
                        ql.peer_q
                    };
                    let mut found = false;
                    for (gi, grp) in cached_all[0].chunks(BAND_ROWS).enumerate() {
                        if ub_rows_val[gi] <= 2 * LEAST_PAIRS
                            || skip.is_some_and(|s| s.no_row_plateau[gi])
                        {
                            continue;
                        }
                        let even_done = rows_s[gi];
                        let mut wide_band_hit = even_done && band_even_had_plat[gi];
                        let mut peer_band_hit = false;
                        let mut band_rb_ready = false;
                        for (i, &ln) in grp.iter().enumerate() {
                            if even_done {
                                if (i & 1) == 0 {
                                    continue;
                                }
                                if view.plane_q.is_none()
                                    && rm_q.odd_row_plat[ln.row].max_streak < MIN_PLAT_JUMPS
                                {
                                    continue;
                                }
                            }
                            if let Some(pq) = view.plane_q {
                                if !band_rb_ready {
                                    band_rb_ready = true;
                                    if let Some(ranges) = block_ranges {
                                        rm_q.prequant_band_plateau(
                                            &ranges[gi * block_cols..(gi + 1) * block_cols],
                                            ql.change_q,
                                            cur_dark_q,
                                        );
                                    }
                                }
                                let rb_q = block_ranges.map(|_| &rm_q.rb_q[..block_cols]);
                                if !super::scan_q::scan_odd_plat_row_q(
                                    &pq[ln.row * width..(ln.row + 1) * width],
                                    rb_q,
                                    &rm_q.rb_hot,
                                    ql.change_m1_i16,
                                    cur_dark_q,
                                ) {
                                    continue;
                                }
                            }
                            if try_wide_first && !wide_found {
                                if check_row_plateau(ln.row, rules[wide], line_buf, rgb_buf) {
                                    results[wide].any_row_plateau = true;
                                    wide_found = true;
                                    wide_band_hit = true;
                                    if check_row_plateau(ln.row, rules[j], line_buf, rgb_buf) {
                                        results[j].any_row_plateau = true;
                                        peer_band_hit = true;
                                        found = true;
                                        break;
                                    }
                                    cur_dark_q = ql.peer_q;
                                    band_rb_ready = false;
                                }
                            } else if check_row_plateau(ln.row, rules[j], line_buf, rgb_buf) {
                                results[j].any_row_plateau = true;
                                if j == wide {
                                    wide_band_hit = true;
                                } else {
                                    peer_band_hit = true;
                                }
                                found = true;
                                break;
                            }
                        }
                        if found {
                            break;
                        }
                        if j == wide || (try_wide_first && !wide_found) {
                            if !wide_band_hit {
                                for co in clean_out.iter_mut().flatten() {
                                    co.no_row_plateau.set(gi);
                                }
                            }
                        } else if !peer_band_hit && let Some(co) = clean_out[j].as_mut() {
                            co.no_row_plateau.set(gi);
                        }
                    }
                    if (j == wide && !found) || (try_wide_first && !wide_found) {
                        wide_plat_clean = true;
                    }
                };
            let mut sampled_busted = [false; N];
            for j in 0..N {
                if finished[j] {
                    continue;
                }
                let cb = 34_u64
                    .saturating_mul(init_strong_w[j].saturating_add(cand_w[j]))
                    .div_ceil(7);
                if !exceeds(cb) {
                    if cb == 0 {
                        results[j].covered = 0;
                        results[j].any_row_plateau = false;
                        results[j].skipped_candidates = false;
                        finished[j] = true;
                    } else if !needs_empty_proof
                        || init_strong_w[j] > 0
                        || results[j].any_row_plateau
                    {
                        check_lazy_row_plateau(
                            j,
                            finished[wide],
                            rm_q,
                            &mut results,
                            &mut clean_out,
                            &mut oracle_line_buf,
                            &mut oracle_rgb_buf,
                        );
                        if results[j].any_row_plateau {
                            mark_bit_range(&mut results[j].active_rows, 0, height);
                            mark_bit_range(&mut results[j].active_cols, 0, width);
                        }
                        results[j].covered = usize::try_from(cb).unwrap_or(usize::MAX);
                        results[j].skipped_candidates = true;
                        finished[j] = true;
                    }
                } else if exceeds(34_u64.saturating_mul(init_strong_w[j]).div_ceil(7)) {
                    sampled_busted[j] = true;
                }
            }
            // Pre-probe Tile-Capped Coherence Bound (`#3B`): when the scalar `34/7 * cand_w` bound
            // exceeded due to 4-direction overlap on localized regions, deposit each candidate
            // sampled line's exact `[lo_at, hi_at)` span into `tile_a_ub` before probing.
            // Skip when `total_cand_lines > 600` (dense frames almost always exceed anyway).
            if !finished.iter().all(|&v| v) {
                let total_cand_lines: usize = buckets.iter().map(Vec::len).sum();
                let tile_side = usize::try_from(band.tile).unwrap_or(usize::MAX);
                if total_cand_lines > 0 && total_cand_lines <= 600 && (1..=255).contains(&tile_side)
                {
                    let tile_cols = width.div_ceil(tile_side);
                    let tile_rows = height.div_ceil(tile_side);
                    for j in 0..N {
                        if finished[j]
                            || sampled_busted[j]
                            || (needs_empty_proof
                                && init_strong_w[j] == 0
                                && !results[j].any_row_plateau)
                        {
                            continue;
                        }
                        let pre_bound = eval_pre_probe_tile_bound(
                            j,
                            wide,
                            &buckets,
                            rm_q,
                            cached_all,
                            &dir_limits,
                            least,
                            min_edges,
                            tile_side,
                            tile_cols,
                            tile_rows,
                            width,
                            height,
                            init_strong_w[j],
                            &mut cached_tile_ub[0],
                            &mut cached_tile_masks[0],
                            &mut cached_tile_touched[0],
                        );
                        if !exceeds(pre_bound) {
                            check_lazy_row_plateau(
                                j,
                                finished[wide],
                                rm_q,
                                &mut results,
                                &mut clean_out,
                                &mut oracle_line_buf,
                                &mut oracle_rgb_buf,
                            );
                            if results[j].any_row_plateau {
                                mark_bit_range(&mut results[j].active_rows, 0, height);
                                mark_bit_range(&mut results[j].active_cols, 0, width);
                            }
                            results[j].covered = usize::try_from(pre_bound).unwrap_or(usize::MAX);
                            results[j].skipped_candidates = true;
                            finished[j] = true;
                        }
                    }
                }
            }
            let mut sampled_lb_dir = [0_u64; N];
            let mut sampled_lb_sum = [0_u64; N];
            if !finished.iter().all(|&v| v) {
                let mut strong_w = init_strong_w;
                let mut untracked_strong_w = init_strong_w;
                let mut remaining_cand_w = cand_w;
                let mut deposited_runs = [0_usize; N];
                let mut tile_init = [false; N];
                let mut tile_bound_cached = [0_u64; N];
                let mut tile_mode_active = [false; N];
                let mut next_tile_check_w = [0_u64; N];
                let mut line_runs_scratch: Vec<(u16, u16)> = Vec::new();
                let tile_side = usize::try_from(band.tile).unwrap_or(1).max(1);
                let tile_cols = width.div_ceil(tile_side);
                let tile_rows = height.div_ceil(tile_side);
                let tile_count = tile_cols * tile_rows;
                let use_tile_masks = tile_side == 16;
                let refresh_tile_bound =
                    |j: usize,
                     hit_runs: &[Vec<SampledHitRun>; N],
                     deposited: &mut [usize; N],
                     tile_init: &mut [bool; N],
                     tile_ub_all: &mut [Vec<u16>; 2],
                     tile_masks_all: &mut [Vec<[u64; 4]>; 2],
                     tile_touched_all: &mut [Vec<u32>; 2],
                     tile_bound_cached: &mut [u64; N]| {
                        let ub = &mut tile_ub_all[j];
                        if use_tile_masks {
                            let masks = &mut tile_masks_all[j];
                            let touched = &mut tile_touched_all[j];
                            if !tile_init[j] {
                                if masks.len() != tile_count || ub.len() != tile_count {
                                    masks.clear();
                                    masks.resize(tile_count, [0_u64; 4]);
                                    ub.clear();
                                    ub.resize(tile_count, 0);
                                    touched.clear();
                                }
                                tile_init[j] = true;
                            }
                            for &(di_u8, li_u16, slot_u16, from_u16, to_u16) in
                                &hit_runs[j][deposited[j]..]
                            {
                                let di = usize::from(di_u8);
                                let li = usize::from(li_u16);
                                let slot = usize::from(slot_u16);
                                let from = usize::from(from_u16);
                                let to = usize::from(to_u16 & 0x7FFF);
                                let ln = cached_all[di][li];
                                deposit_sampled_run_into_tile_masks_16(
                                    masks, ub, touched, di, ln, slot, from, to, tile_cols, height,
                                );
                            }
                            deposited[j] = hit_runs[j].len();
                            update_ub_from_tile_masks_16(masks, ub, touched);
                            tile_bound_cached[j] = eval_tile_coherence_bound(
                                ub, tile_cols, tile_rows, tile_side, width, height,
                            );
                        } else {
                            if !tile_init[j] {
                                tile_masks_all[j].clear();
                                ub.clear();
                                ub.resize(tile_count, 0);
                                tile_init[j] = true;
                            }
                            for &(di_u8, li_u16, slot_u16, from_u16, to_u16) in
                                &hit_runs[j][deposited[j]..]
                            {
                                let di = usize::from(di_u8);
                                let li = usize::from(li_u16);
                                let slot = usize::from(slot_u16);
                                let from = usize::from(from_u16);
                                let to = usize::from(to_u16 & 0x7FFF);
                                let ln = cached_all[di][li];
                                deposit_sampled_run_into_tiles(
                                    ub, di, ln, slot, from, to, tile_side, tile_cols, height,
                                );
                            }
                            deposited[j] = hit_runs[j].len();
                            tile_bound_cached[j] = eval_tile_coherence_bound(
                                ub, tile_cols, tile_rows, tile_side, width, height,
                            );
                        }
                    };
                let dir_strides: [usize; 4] =
                    core::array::from_fn(|di| DIRECTIONS[di].stride(width));
                'bucket_probe_q: for bucket in &buckets {
                    for &(di_u8, gi_u16, li_u16, slot_u16, len_u16, ub_w_u16, ub_p_u16) in bucket {
                        if (0..N).all(|j| finished[j] || sampled_busted[j]) {
                            break 'bucket_probe_q;
                        }
                        let di = usize::from(di_u8);
                        let gi = usize::from(gi_u16);
                        let li = usize::from(li_u16);
                        let slot_idx = usize::from(slot_u16);
                        let ln_len = usize::from(len_u16);
                        let odir = DIRECTIONS[di];
                        let olimits = dir_limits[di];
                        let ostride = dir_strides[di];
                        let (ambig, peer_idx, lane_lo, lane_hi) = match odir {
                            Direction::Rows => {
                                let l = &rm_q.row_lanes[slot_idx];
                                (
                                    l.ambig,
                                    l.peer_idx,
                                    rm_q.row_lo[slot_idx],
                                    rm_q.row_hi[slot_idx],
                                )
                            }
                            Direction::Columns => {
                                let l = &rm_q.col_lanes[slot_idx];
                                (
                                    l.ambig,
                                    l.peer_idx,
                                    rm_q.col_lo[slot_idx],
                                    rm_q.col_hi[slot_idx],
                                )
                            }
                            Direction::DownRight => {
                                let l = &rm_q.dr_lanes[slot_idx];
                                (
                                    l.ambig,
                                    l.peer_idx,
                                    rm_q.dr_lo[slot_idx],
                                    rm_q.dr_hi[slot_idx],
                                )
                            }
                            Direction::DownLeft => {
                                let l = &rm_q.dl_lanes[slot_idx];
                                (
                                    l.ambig,
                                    l.peer_idx,
                                    rm_q.dl_lo[slot_idx],
                                    rm_q.dl_hi[slot_idx],
                                )
                            }
                        };
                        let agrees = !ambig && peer_idx == u32::MAX;
                        let peer_cand = N == 2
                            && (ambig
                                || agrees
                                || rm_q.peer_pool[peer_idx as usize].edges.len() + 1 >= min_edges);
                        let want_wide = !finished[wide] && !sampled_busted[wide];
                        let want_peer = N == 2 && !finished[1 - wide] && !sampled_busted[1 - wide];
                        let need_wide = want_wide || (want_peer && agrees);
                        let need_peer = want_peer && !agrees && peer_cand;
                        if !need_wide && !need_peer {
                            continue;
                        }
                        let base = cached_all[di][li].pixel(odir, width, 0);
                        let (w_lo, w_hi, p_lo, p_hi) = match odir {
                            Direction::Rows => rm_q.row_lanes[slot_idx].final_bounds(
                                lane_lo,
                                lane_hi,
                                &rm_q.peer_pool,
                            ),
                            Direction::Columns => rm_q.col_lanes[slot_idx].final_bounds(
                                lane_lo,
                                lane_hi,
                                &rm_q.peer_pool,
                            ),
                            Direction::DownRight => rm_q.dr_lanes[slot_idx].final_bounds(
                                lane_lo,
                                lane_hi,
                                &rm_q.peer_pool,
                            ),
                            Direction::DownLeft => rm_q.dl_lanes[slot_idx].final_bounds(
                                lane_lo,
                                lane_hi,
                                &rm_q.peer_pool,
                            ),
                        };
                        if need_wide {
                            line_runs_scratch.clear();
                            let (has_run, spx, exact_idx) = if ambig {
                                let eidx = rm_q.alloc_exact();
                                let exact_buf = &mut rm_q.exact_pool[eidx as usize];
                                let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                                    base,
                                    ostride,
                                    ln_len,
                                    &mut oracle_line_buf,
                                    &mut oracle_rgb_buf,
                                );
                                let eb = super::scan_q::rescan_line_exact_u32(
                                    l_plane,
                                    l_base,
                                    l_stride,
                                    ln_len,
                                    ql.raw.change,
                                    ql.raw.dark,
                                    exact_buf,
                                );
                                let (hr, px) =
                                    super::scan_fast::probe_and_collect_strong_pixels_fast(
                                        exact_buf, l_plane, l_base, l_stride, ln_len, eb, olimits,
                                        least,
                                    );
                                (hr, px, if hr { eidx } else { u32::MAX })
                            } else {
                                let edges_q = match odir {
                                    Direction::Rows => &mut rm_q.row_lanes[slot_idx].edges,
                                    Direction::Columns => &mut rm_q.col_lanes[slot_idx].edges,
                                    Direction::DownRight => &mut rm_q.dr_lanes[slot_idx].edges,
                                    Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx].edges,
                                };
                                let (hr, px) = super::scan_q::probe_and_collect_strong_pixels_q(
                                    edges_q,
                                    view,
                                    base,
                                    ostride,
                                    ln_len,
                                    (w_lo, w_hi),
                                    olimits,
                                    least,
                                    band.finest,
                                    &mut line_runs_scratch,
                                );
                                (hr, px, u32::MAX)
                            };
                            {
                                let lane_mut = match odir {
                                    Direction::Rows => &mut rm_q.row_lanes[slot_idx],
                                    Direction::Columns => &mut rm_q.col_lanes[slot_idx],
                                    Direction::DownRight => &mut rm_q.dr_lanes[slot_idx],
                                    Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx],
                                };
                                lane_mut.set_wide_probed(if has_run { 2 } else { 1 });
                            }
                            if exact_idx != u32::MAX {
                                rm_q.set_exact_idx(di_u8, u32::from(slot_u16), true, exact_idx);
                            }
                            if spx > 0 {
                                let spx_u32 = u32::try_from(spx).unwrap_or(u32::MAX);
                                let mult = 2_u64;
                                let add = mult.saturating_mul(spx as u64);
                                if want_wide {
                                    grp_spx[wide][di][gi] =
                                        grp_spx[wide][di][gi].saturating_add(spx_u32);
                                    strong_w[wide] = strong_w[wide].saturating_add(add);
                                    if ambig {
                                        untracked_strong_w[wide] =
                                            untracked_strong_w[wide].saturating_add(add);
                                    } else if !line_runs_scratch.is_empty() {
                                        let run_start = sampled_hit_runs[wide].len();
                                        for &(from_u16, to_u16) in &line_runs_scratch {
                                            sampled_hit_runs[wide]
                                                .push((di_u8, li_u16, slot_u16, from_u16, to_u16));
                                        }
                                        if let (Ok(st), Ok(cnt)) = (
                                            u32::try_from(run_start),
                                            u16::try_from(line_runs_scratch.len()),
                                        ) {
                                            sampled_hit_index[wide].push((
                                                (u32::from(di_u8) << 16) | u32::from(li_u16),
                                                st,
                                                cnt,
                                            ));
                                        }
                                    }
                                    if exceeds(34_u64.saturating_mul(strong_w[wide]).div_ceil(7))
                                        && (!tile_mode_active[wide]
                                            || strong_w[wide] >= next_tile_check_w[wide])
                                    {
                                        tile_mode_active[wide] = true;
                                        refresh_tile_bound(
                                            wide,
                                            &sampled_hit_runs,
                                            &mut deposited_runs,
                                            &mut tile_init,
                                            cached_tile_ub,
                                            cached_tile_masks,
                                            cached_tile_touched,
                                            &mut tile_bound_cached,
                                        );
                                        next_tile_check_w[wide] =
                                            strong_w[wide].saturating_add(16_384);
                                        let tb = tile_bound_cached[wide].saturating_add(
                                            34_u64
                                                .saturating_mul(untracked_strong_w[wide])
                                                .div_ceil(7),
                                        );
                                        if exceeds(tb) {
                                            sampled_busted[wide] = true;
                                        }
                                    }
                                }
                                if want_peer && agrees {
                                    grp_spx[1 - wide][di][gi] =
                                        grp_spx[1 - wide][di][gi].saturating_add(spx_u32);
                                    strong_w[1 - wide] = strong_w[1 - wide].saturating_add(add);
                                    if ambig {
                                        untracked_strong_w[1 - wide] =
                                            untracked_strong_w[1 - wide].saturating_add(add);
                                    } else if !line_runs_scratch.is_empty() {
                                        let run_start = sampled_hit_runs[1 - wide].len();
                                        for &(from_u16, to_u16) in &line_runs_scratch {
                                            sampled_hit_runs[1 - wide]
                                                .push((di_u8, li_u16, slot_u16, from_u16, to_u16));
                                        }
                                        if let (Ok(st), Ok(cnt)) = (
                                            u32::try_from(run_start),
                                            u16::try_from(line_runs_scratch.len()),
                                        ) {
                                            sampled_hit_index[1 - wide].push((
                                                (u32::from(di_u8) << 16) | u32::from(li_u16),
                                                st,
                                                cnt,
                                            ));
                                        }
                                    }
                                    if exceeds(
                                        34_u64.saturating_mul(strong_w[1 - wide]).div_ceil(7),
                                    ) && (!tile_mode_active[1 - wide]
                                        || strong_w[1 - wide] >= next_tile_check_w[1 - wide])
                                    {
                                        tile_mode_active[1 - wide] = true;
                                        refresh_tile_bound(
                                            1 - wide,
                                            &sampled_hit_runs,
                                            &mut deposited_runs,
                                            &mut tile_init,
                                            cached_tile_ub,
                                            cached_tile_masks,
                                            cached_tile_touched,
                                            &mut tile_bound_cached,
                                        );
                                        next_tile_check_w[1 - wide] =
                                            strong_w[1 - wide].saturating_add(16_384);
                                        let tb = tile_bound_cached[1 - wide].saturating_add(
                                            34_u64
                                                .saturating_mul(untracked_strong_w[1 - wide])
                                                .div_ceil(7),
                                        );
                                        if exceeds(tb) {
                                            sampled_busted[1 - wide] = true;
                                        }
                                    }
                                }
                            }
                        }
                        if need_peer {
                            line_runs_scratch.clear();
                            let (has_run, spx, exact_idx) = if ambig {
                                let eidx = rm_q.alloc_exact();
                                let exact_buf = &mut rm_q.exact_pool[eidx as usize];
                                let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                                    base,
                                    ostride,
                                    ln_len,
                                    &mut oracle_line_buf,
                                    &mut oracle_rgb_buf,
                                );
                                let eb = super::scan_q::rescan_line_exact_u32(
                                    l_plane,
                                    l_base,
                                    l_stride,
                                    ln_len,
                                    ql.raw.change,
                                    ql.raw.peer,
                                    exact_buf,
                                );
                                let (hr, px) =
                                    super::scan_fast::probe_and_collect_strong_pixels_fast(
                                        exact_buf, l_plane, l_base, l_stride, ln_len, eb, olimits,
                                        least,
                                    );
                                (hr, px, if hr { eidx } else { u32::MAX })
                            } else {
                                let (hr, px) = super::scan_q::probe_and_collect_strong_pixels_q(
                                    &mut rm_q.peer_pool[peer_idx as usize].edges,
                                    view,
                                    base,
                                    ostride,
                                    ln_len,
                                    (p_lo, p_hi),
                                    olimits,
                                    least,
                                    band.finest,
                                    &mut line_runs_scratch,
                                );
                                (hr, px, u32::MAX)
                            };
                            {
                                let lane_mut = match odir {
                                    Direction::Rows => &mut rm_q.row_lanes[slot_idx],
                                    Direction::Columns => &mut rm_q.col_lanes[slot_idx],
                                    Direction::DownRight => &mut rm_q.dr_lanes[slot_idx],
                                    Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx],
                                };
                                lane_mut.set_peer_probed(if has_run { 2 } else { 1 });
                            }
                            if exact_idx != u32::MAX {
                                rm_q.set_exact_idx(di_u8, u32::from(slot_u16), false, exact_idx);
                            }
                            if spx > 0 {
                                let spx_u32 = u32::try_from(spx).unwrap_or(u32::MAX);
                                grp_spx[1 - wide][di][gi] =
                                    grp_spx[1 - wide][di][gi].saturating_add(spx_u32);
                                let mult = 2_u64;
                                let add = mult.saturating_mul(spx as u64);
                                strong_w[1 - wide] = strong_w[1 - wide].saturating_add(add);
                                if ambig {
                                    untracked_strong_w[1 - wide] =
                                        untracked_strong_w[1 - wide].saturating_add(add);
                                } else if !line_runs_scratch.is_empty() {
                                    let run_start = sampled_hit_runs[1 - wide].len();
                                    for &(from_u16, to_u16) in &line_runs_scratch {
                                        sampled_hit_runs[1 - wide]
                                            .push((di_u8, li_u16, slot_u16, from_u16, to_u16));
                                    }
                                    if let (Ok(st), Ok(cnt)) = (
                                        u32::try_from(run_start),
                                        u16::try_from(line_runs_scratch.len()),
                                    ) {
                                        sampled_hit_index[1 - wide].push((
                                            (u32::from(di_u8) << 16) | u32::from(li_u16),
                                            st,
                                            cnt,
                                        ));
                                    }
                                }
                                if exceeds(34_u64.saturating_mul(strong_w[1 - wide]).div_ceil(7))
                                    && (!tile_mode_active[1 - wide]
                                        || strong_w[1 - wide] >= next_tile_check_w[1 - wide])
                                {
                                    tile_mode_active[1 - wide] = true;
                                    refresh_tile_bound(
                                        1 - wide,
                                        &sampled_hit_runs,
                                        &mut deposited_runs,
                                        &mut tile_init,
                                        cached_tile_ub,
                                        cached_tile_masks,
                                        cached_tile_touched,
                                        &mut tile_bound_cached,
                                    );
                                    next_tile_check_w[1 - wide] =
                                        strong_w[1 - wide].saturating_add(16_384);
                                    let tb = tile_bound_cached[1 - wide].saturating_add(
                                        34_u64
                                            .saturating_mul(untracked_strong_w[1 - wide])
                                            .div_ceil(7),
                                    );
                                    if exceeds(tb) {
                                        sampled_busted[1 - wide] = true;
                                    }
                                }
                            }
                        }
                        grp_unprobed[di][gi] -= 1;
                        if grp_unprobed[di][gi] == 0 {
                            for j in 0..N {
                                if !finished[j]
                                    && !sampled_busted[j]
                                    && let Some(co) = clean_out[j].as_mut()
                                {
                                    let gs = grp_spx[j][di][gi];
                                    if gs == 0 {
                                        co.sampled[di].set(gi);
                                    } else {
                                        co.push_sampled_spx(di, gi, gs);
                                    }
                                }
                            }
                        }
                        let mult = 2_u64;
                        if need_wide {
                            remaining_cand_w[wide] = remaining_cand_w[wide]
                                .saturating_sub(mult.saturating_mul(u64::from(ub_w_u16)));
                            if N == 2 && agrees {
                                remaining_cand_w[1 - wide] = remaining_cand_w[1 - wide]
                                    .saturating_sub(mult.saturating_mul(u64::from(ub_p_u16)));
                            }
                        }
                        if need_peer {
                            remaining_cand_w[1 - wide] = remaining_cand_w[1 - wide]
                                .saturating_sub(mult.saturating_mul(u64::from(ub_p_u16)));
                        }
                        for j in 0..N {
                            if !finished[j] && !sampled_busted[j] {
                                let bound = if tile_mode_active[j] {
                                    // Only check tile_bound + remaining once all runs are accounted for.
                                    let rem_w = untracked_strong_w[j]
                                        .saturating_add(remaining_cand_w[j])
                                        .saturating_add(strong_w[j].saturating_sub(
                                            next_tile_check_w[j].saturating_sub(16_384),
                                        ));
                                    tile_bound_cached[j]
                                        .saturating_add(34_u64.saturating_mul(rem_w).div_ceil(7))
                                } else {
                                    34_u64
                                        .saturating_mul(
                                            strong_w[j].saturating_add(remaining_cand_w[j]),
                                        )
                                        .div_ceil(7)
                                };
                                if !exceeds(bound) {
                                    if bound == 0 {
                                        results[j].covered = 0;
                                        results[j].any_row_plateau = false;
                                        results[j].skipped_candidates = false;
                                        finished[j] = true;
                                    } else if !needs_empty_proof
                                        || strong_w[j] > 0
                                        || results[j].any_row_plateau
                                    {
                                        check_lazy_row_plateau(
                                            j,
                                            finished[wide],
                                            rm_q,
                                            &mut results,
                                            &mut clean_out,
                                            &mut oracle_line_buf,
                                            &mut oracle_rgb_buf,
                                        );
                                        if results[j].any_row_plateau {
                                            mark_bit_range(&mut results[j].active_rows, 0, height);
                                            mark_bit_range(&mut results[j].active_cols, 0, width);
                                        }
                                        results[j].covered =
                                            usize::try_from(bound).unwrap_or(usize::MAX);
                                        results[j].skipped_candidates = true;
                                        finished[j] = true;
                                    }
                                }
                            }
                        }
                    }
                }
                for j in 0..N {
                    if finished[j] || sampled_busted[j] {
                        continue;
                    }
                    let bound = if tile_mode_active[j] {
                        refresh_tile_bound(
                            j,
                            &sampled_hit_runs,
                            &mut deposited_runs,
                            &mut tile_init,
                            cached_tile_ub,
                            cached_tile_masks,
                            cached_tile_touched,
                            &mut tile_bound_cached,
                        );
                        tile_bound_cached[j].saturating_add(
                            34_u64.saturating_mul(untracked_strong_w[j]).div_ceil(7),
                        )
                    } else {
                        34_u64.saturating_mul(strong_w[j]).div_ceil(7)
                    };
                    if !exceeds(bound) {
                        if bound == 0 {
                            results[j].covered = 0;
                            results[j].any_row_plateau = false;
                            results[j].skipped_candidates = false;
                        } else {
                            check_lazy_row_plateau(
                                j,
                                finished[wide],
                                rm_q,
                                &mut results,
                                &mut clean_out,
                                &mut oracle_line_buf,
                                &mut oracle_rgb_buf,
                            );
                            if results[j].any_row_plateau {
                                mark_bit_range(&mut results[j].active_rows, 0, height);
                                mark_bit_range(&mut results[j].active_cols, 0, width);
                            }
                            results[j].covered = usize::try_from(bound).unwrap_or(usize::MAX);
                            results[j].skipped_candidates = true;
                        }
                        finished[j] = true;
                    }
                }
                if use_tile_masks {
                    for (j, &init) in tile_init.iter().enumerate() {
                        if init {
                            clear_tile_masks_16(
                                &mut cached_tile_masks[j],
                                &mut cached_tile_ub[j],
                                &mut cached_tile_touched[j],
                            );
                        }
                    }
                }
                for j in 0..N {
                    if finished[j] {
                        continue;
                    }
                    let mut by_dir = [0_u64; 4];
                    let mut prev_line = [u16::MAX; 4];
                    let mut prev_to = [0_u16; 4];
                    for &(di_u8, li_u16, _slot_u16, from_u16, to_tagged) in &sampled_hit_runs[j] {
                        if (to_tagged & 0x8000) == 0 {
                            continue;
                        }
                        let to_u16 = to_tagged & 0x7FFF;
                        let d = usize::from(di_u8);
                        let eff_from = if li_u16 == prev_line[d] {
                            from_u16.max(prev_to[d])
                        } else {
                            prev_line[d] = li_u16;
                            from_u16
                        };
                        if to_u16 > eff_from {
                            by_dir[d] += u64::from(to_u16 - eff_from);
                            prev_to[d] = to_u16;
                        }
                    }
                    sampled_lb_dir[j] = by_dir[0].max(by_dir[1]).max(by_dir[2]).max(by_dir[3]);
                    sampled_lb_sum[j] = by_dir[0]
                        .saturating_add(by_dir[1])
                        .saturating_add(by_dir[2])
                        .saturating_add(by_dir[3]);
                }
            }
            if !finished.iter().all(|&v| v) {
                if !any_nonzero_cd_skipped {
                    let comp_peer = ql.raw.peer < ql.raw.dark && !finished[1 - wide];
                    let rows_comp: Vec<bool> = rows_s
                        .iter()
                        .enumerate()
                        .map(|(gi, &s)| s && !skip.is_some_and(|sk| sk.full[0][gi]))
                        .collect();
                    let scan_rows_comp = rows_comp.iter().any(|&v| v);
                    if scan_rows_comp || scan_cols || scan_right || scan_left {
                        if comp_peer {
                            super::scan_q::scan_cols_and_diags_complement_q::<true>(
                                view,
                                width,
                                height,
                                ql,
                                block_ranges,
                                block_cols,
                                scan_rows_comp,
                                scan_cols,
                                scan_right,
                                scan_left,
                                &rows_comp,
                                &cols,
                                &dr,
                                &dl,
                                rm_q,
                            );
                        } else {
                            super::scan_q::scan_cols_and_diags_complement_q::<false>(
                                view,
                                width,
                                height,
                                ql,
                                block_ranges,
                                block_cols,
                                scan_rows_comp,
                                scan_cols,
                                scan_right,
                                scan_left,
                                &rows_comp,
                                &cols,
                                &dr,
                                &dl,
                                rm_q,
                            );
                        }
                    }
                    let (plane_ptr, plane_is_q) = view.cache_key();
                    rm_q.valid_plane_ptr = plane_ptr;
                    *pair_identical_valid = true;
                    rm_q.valid_plane_is_q = plane_is_q;
                    rm_q.valid_plane_len = plane_len;
                    rm_q.valid_width = width;
                    rm_q.valid_change = a.0;
                    rm_q.valid_wide_dark = a.1.max(b.1);
                    rm_q.valid_peer_dark = a.1.min(b.1);
                    rm_q.valid_has_peer = need_peer && comp_peer;
                    rm_q.valid_least = least;
                    rm_q.valid_groups[0].clone_from(&rows_comp);
                    rm_q.valid_groups[1] =
                        cols.iter().zip(&cols_s).map(|(&x, &s)| x && s).collect();
                    rm_q.valid_groups[2] = dr.iter().zip(&dr_s).map(|(&x, &s)| x && s).collect();
                    rm_q.valid_groups[3] = dl.iter().zip(&dl_s).map(|(&x, &s)| x && s).collect();
                    rm_q.half_read_groups[1] =
                        cols.iter().zip(&cols_s).map(|(&x, &s)| x && !s).collect();
                    rm_q.half_read_groups[2] =
                        dr.iter().zip(&dr_s).map(|(&x, &s)| x && !s).collect();
                    rm_q.half_read_groups[3] =
                        dl.iter().zip(&dl_s).map(|(&x, &s)| x && !s).collect();
                    any_row_group_missing_from_rm_q = ub_rows.iter().enumerate().any(|(gi, &u)| {
                        u && !skip.is_some_and(|s| s.full[0][gi]) && !rows_comp[gi]
                    });
                    ub_rows_val_all4 = ub_rows_val;
                    any_active_col_plat_all4 = any_active_col_plat;
                    rows_full_scanned = true;
                    rows_full_groups = rows_comp;
                    sampled_layout = true;
                    col_active_groups = cols;
                    col_sampled_groups = cols_s_clean;
                    dr_active_groups = dr;
                    dr_sampled_groups = dr_s_clean;
                    dl_active_groups = dl;
                    dl_sampled_groups = dl_s_clean;
                    // Busted-sampled fast handoff: if exact fine sampled runs along a single direction
                    // OR their 4-direction exact pixel union ALREADY exceed the area limit, skip `'scans`
                    // completely while keeping the fully-populated `rm_q` warm for `compact_planes`.
                    let dir_strides_handoff: [usize; 4] =
                        core::array::from_fn(|di| DIRECTIONS[di].stride(width));
                    for j in 0..N {
                        if finished[j] {
                            continue;
                        }
                        if exceeds(sampled_lb_dir[j]) {
                            let cov = usize::try_from(sampled_lb_dir[j]).unwrap_or(usize::MAX);
                            results[j].covered = cov;
                            sum[j] = cov;
                            results[j].any_row_plateau = true;
                            results[j].skipped_candidates = true;
                            finished[j] = true;
                        } else if exceeds(sampled_lb_sum[j]) {
                            let marks = &mut bitmaps[j];
                            marks.clear();
                            marks.resize(plane_len.div_ceil(64), 0);
                            let mut union_px = 0_usize;
                            for &(di_u8, li_u16, _slot_u16, from_u16, to_tagged) in
                                &sampled_hit_runs[j]
                            {
                                if (to_tagged & 0x8000) == 0 {
                                    continue;
                                }
                                let from = usize::from(from_u16);
                                let to = usize::from(to_tagged & 0x7FFF);
                                if from >= to {
                                    continue;
                                }
                                let di = usize::from(di_u8);
                                let r_dir = DIRECTIONS[di];
                                let r_line = cached_all[di][usize::from(li_u16)];
                                let r_first = r_line.pixel(r_dir, width, from);
                                if r_dir == Direction::Rows {
                                    union_px +=
                                        mark_new_bit_range(marks, r_first, r_first + (to - from));
                                } else {
                                    let r_stride = dir_strides_handoff[di];
                                    for pixel in (r_first..).step_by(r_stride).take(to - from) {
                                        let (word, bit) = (pixel / 64, 1_u64 << (pixel % 64));
                                        union_px += usize::from(marks[word] & bit == 0);
                                        marks[word] |= bit;
                                    }
                                }
                                if exceeds(union_px as u64) {
                                    results[j].covered = union_px;
                                    sum[j] = union_px;
                                    results[j].any_row_plateau = true;
                                    results[j].skipped_candidates = true;
                                    finished[j] = true;
                                    break;
                                }
                            }
                        }
                    }
                }
                rows_sampled_scanned = true;
                rm_used_q = true;
                rows_sampled_groups = rows_s;
            }
        }
    }
    let pre_full_finished = finished;
    if do_full_all4
        && sdr_all4_eligible
        && let Some(ql) = q_limits_opt
    {
        // Single-pass fused full all-4 SDR scan (`ROW_MODE = 1`): reads & quantizes `plane` ONCE
        // for Rows + Cols + DR + DL, populating `rm_q` for BOTH `covered_union` and `compact_planes`.
        let (a, b) = lane_params.unwrap();
        let wide = usize::from(b.1 > a.1);
        let ub_rows_val: Vec<usize> = cached_all[Direction::Rows.index()]
            .chunks(BAND_ROWS)
            .enumerate()
            .map(|(gi, _)| {
                let Some(ranges) = block_ranges else {
                    return usize::MAX;
                };
                block_row_edge_ub(ranges, width, block_cols, gi, rules[wide])
            })
            .collect();
        let ub_rows: Vec<bool> = ub_rows_val.iter().map(|&u| u >= min_interior).collect();
        for (gi, &u) in ub_rows_val.iter().enumerate() {
            if u < min_interior && u <= 2 * LEAST_PAIRS {
                for j in 0..N {
                    if !finished[j]
                        && let Some(co) = clean_out[j].as_mut()
                    {
                        co.full[0].set(gi);
                    }
                }
            }
        }
        let ub_cols_val: Vec<usize> = cached_all[Direction::Columns.index()]
            .chunks(BAND_ROWS)
            .enumerate()
            .map(|(gi, _)| {
                let Some(ranges) = block_ranges else {
                    return usize::MAX;
                };
                block_col_edge_ub(ranges, height, block_cols, block_rows, gi, rules[wide])
            })
            .collect();
        let ub_cols: Vec<bool> = ub_cols_val.iter().map(|&u| u >= min_interior).collect();
        any_active_col_plat_all4 = ub_cols_val.iter().any(|&u| u > 2 * LEAST_PAIRS);
        let compute_diag_ub_active = |d: Direction| -> Vec<bool> {
            cached_all[d.index()]
                .chunks(BAND_ROWS)
                .enumerate()
                .map(|(gi, _)| {
                    let Some(ranges) = block_ranges else {
                        return true;
                    };
                    let ub = diag_group_edge_ub(
                        &cached_spans[d.index()][gi],
                        ranges,
                        block_cols,
                        rules[wide],
                    );
                    ub >= min_interior
                })
                .collect()
        };
        let ub_dr = compute_diag_ub_active(Direction::DownRight);
        let ub_dl = compute_diag_ub_active(Direction::DownLeft);
        for (odir, ub_g) in [
            (Direction::Columns, &ub_cols),
            (Direction::DownRight, &ub_dr),
            (Direction::DownLeft, &ub_dl),
        ] {
            let di = odir.index();
            for (gi, &u) in ub_g.iter().enumerate() {
                if !u {
                    for j in 0..N {
                        if !finished[j]
                            && let Some(co) = clean_out[j].as_mut()
                        {
                            co.full[di].set(gi);
                        }
                    }
                }
            }
        }
        let apply_full_skip = |d: Direction, ub: &[bool]| -> Vec<bool> {
            let di = d.index();
            ub.iter()
                .enumerate()
                .map(|(gi, &u)| u && !skip.is_some_and(|s| s.full[di][gi]))
                .collect()
        };
        let rows = apply_full_skip(Direction::Rows, &ub_rows);
        let cols = apply_full_skip(Direction::Columns, &ub_cols);
        let dr = apply_full_skip(Direction::DownRight, &ub_dr);
        let dl = apply_full_skip(Direction::DownLeft, &ub_dl);
        let scan_rows = rows.iter().any(|&v| v);
        let scan_cols = cols.iter().any(|&v| v);
        let scan_right = dr.iter().any(|&v| v);
        let scan_left = dl.iter().any(|&v| v);
        let need_peer = ql.raw.peer < ql.raw.dark && !finished[1 - wide];
        if scan_rows || scan_cols || scan_right || scan_left {
            if need_peer {
                super::scan_q::scan_all4_full_q::<true>(
                    view,
                    width,
                    height,
                    ql,
                    block_ranges,
                    block_cols,
                    scan_rows,
                    scan_cols,
                    scan_right,
                    scan_left,
                    &rows,
                    &cols,
                    &dr,
                    &dl,
                    false,
                    rm_q,
                );
            } else {
                super::scan_q::scan_all4_full_q::<false>(
                    view,
                    width,
                    height,
                    ql,
                    block_ranges,
                    block_cols,
                    scan_rows,
                    scan_cols,
                    scan_right,
                    scan_left,
                    &rows,
                    &cols,
                    &dr,
                    &dl,
                    false,
                    rm_q,
                );
            }
        }
        let (plane_ptr, plane_is_q) = view.cache_key();
        rm_q.valid_plane_ptr = plane_ptr;
        *pair_identical_valid = true;
        rm_q.valid_plane_is_q = plane_is_q;
        rm_q.valid_plane_len = plane_len;
        rm_q.valid_width = width;
        rm_q.valid_change = a.0;
        rm_q.valid_wide_dark = a.1.max(b.1);
        rm_q.valid_peer_dark = a.1.min(b.1);
        rm_q.valid_has_peer = need_peer;
        rm_q.valid_least = least;
        rm_q.valid_groups[0].clone_from(&rows);
        rm_q.valid_groups[1].clone_from(&cols);
        rm_q.valid_groups[2].clone_from(&dr);
        rm_q.valid_groups[3].clone_from(&dl);
        rm_q.half_read_groups.iter_mut().for_each(Vec::clear);
        rows_full_scanned = true;
        full_all4_scanned = true;
        rm_used_q = true;
        ub_rows_val_all4 = ub_rows_val;
        rows_full_groups = rows;
        col_active_groups = cols;
        dr_active_groups = dr;
        dl_active_groups = dl;
    }

    let all4_q_ready = !finished.iter().all(|&v| v)
        && rm_used_q
        && rows_full_scanned
        && (full_all4_scanned || (sampled_layout && !any_row_group_missing_from_rm_q))
        && lane_params.is_some();
    if all4_q_ready {
        let (a, b) = lane_params.unwrap();
        let wide = usize::from(b.1 > a.1);
        let change_i = a.0.cast_signed();
        let wide_dark_i = a.1.max(b.1).min(i32::MAX as u32).cast_signed();
        let peer_dark_i = a.1.min(b.1).min(i32::MAX as u32).cast_signed();
        let active_groups: [&[bool]; 4] = [
            &rows_full_groups,
            &col_active_groups,
            &dr_active_groups,
            &dl_active_groups,
        ];
        let dir_limits: [ChainLimits; 4] =
            core::array::from_fn(|di| ChainLimits::new(DIRECTIONS[di], band));
        let dir_strides: [usize; 4] = core::array::from_fn(|di| DIRECTIONS[di].stride(width));
        let mut buckets: [Vec<All4Cand>; 7] = Default::default();
        let mut grp_unprobed: [Vec<u16>; 4] =
            core::array::from_fn(|di| vec![0_u16; cached_all[di].len().div_ceil(BAND_ROWS)]);
        let mut grp_dirty: [[Vec<bool>; 4]; N] = core::array::from_fn(|_| {
            core::array::from_fn(|di| vec![false; cached_all[di].len().div_ceil(BAND_ROWS)])
        });
        for di in 0..4 {
            let odir = DIRECTIONS[di];
            let o_longest = dir_limits[di].longest;
            for (gi, grp) in cached_all[di].chunks(BAND_ROWS).enumerate() {
                if !active_groups[di][gi] {
                    if want_edge_cache
                        && usize::from(least) == LEAST_PAIRS
                        && !skip.is_some_and(|s| s.full[di][gi])
                    {
                        for i in 0..grp.len() {
                            let li = gi * BAND_ROWS + i;
                            for bucket in &mut edge_cache[..N] {
                                bucket.store(odir, li, &[]);
                            }
                        }
                    }
                    continue;
                }
                let skip_sampled_here = sampled_layout && di != 0 && !rm_q.valid_groups[di][gi];
                let mut grp_has_cand = [false; N];
                for (i, &ln) in grp.iter().enumerate() {
                    let li = gi * BAND_ROWS + i;
                    if skip_sampled_here && is_sampled_line(odir, li, width, height) {
                        continue;
                    }
                    let slot_idx = match odir {
                        Direction::Rows | Direction::Columns | Direction::DownLeft => li,
                        Direction::DownRight => {
                            if li < width {
                                height - 1 + li
                            } else {
                                height - 2 - (li - width)
                            }
                        }
                    };
                    let lane = match odir {
                        Direction::Rows => &rm_q.row_lanes[slot_idx],
                        Direction::Columns => &rm_q.col_lanes[slot_idx],
                        Direction::DownRight => &rm_q.dr_lanes[slot_idx],
                        Direction::DownLeft => &rm_q.dl_lanes[slot_idx],
                    };
                    let ambig = lane.ambig;
                    let wp = lane.wide_probed();
                    let pp = lane.peer_probed();
                    let peer_idx = lane.peer_idx;
                    let raw_w = if wp != 0 {
                        lane.edges.len().saturating_sub(1)
                    } else {
                        lane.edges.len()
                    };
                    if !ambig && raw_w + 1 < min_edges {
                        if want_edge_cache && raw_w + 1 < 2 * LEAST_PAIRS {
                            for bucket in &mut edge_cache[..N] {
                                bucket.store(odir, li, &[]);
                            }
                        }
                        continue;
                    }
                    let agrees = !ambig && peer_idx == u32::MAX;
                    let w_cand = wp != 1;
                    let p_cand = if N == 2 {
                        if agrees {
                            wp != 1
                        } else if pp == 1 {
                            false
                        } else if ambig {
                            true
                        } else {
                            let pe = &rm_q.peer_pool[peer_idx as usize].edges;
                            let rp = if pp != 0 {
                                pe.len().saturating_sub(1)
                            } else {
                                pe.len()
                            };
                            rp + 1 >= min_edges
                        }
                    } else {
                        false
                    };
                    if !w_cand && !p_cand {
                        if want_edge_cache && usize::from(least) == LEAST_PAIRS {
                            for bucket in &mut edge_cache[..N] {
                                bucket.store(odir, li, &[]);
                            }
                        }
                        continue;
                    }
                    let ub_w = if !w_cand {
                        0
                    } else if ambig {
                        ln.length
                    } else {
                        strong_line_ub_edges_q(&lane.edges, least, o_longest, ln.length)
                    };
                    if w_cand {
                        remaining_cand[wide] = remaining_cand[wide].saturating_add(ub_w);
                        grp_has_cand[wide] = true;
                    }
                    let ub_p = if !p_cand {
                        0
                    } else if ambig {
                        ln.length
                    } else if agrees {
                        ub_w
                    } else {
                        strong_line_ub_edges_q(
                            &rm_q.peer_pool[peer_idx as usize].edges,
                            least,
                            o_longest,
                            ln.length,
                        )
                    };
                    if p_cand {
                        remaining_cand[1 - wide] = remaining_cand[1 - wide].saturating_add(ub_p);
                        grp_has_cand[1 - wide] = true;
                    }
                    grp_unprobed[di][gi] += 1;
                    // On mandatory full-all4 checkpoints (`full_all4_scanned == true`, ~92% clean),
                    // probe cheap contiguous Rows, short corner diagonals, and small `raw_w < 18`
                    // strided lines BEFORE expensive strided `raw_w >= 36` lines so a Tier A/B
                    // tile-union check can exit before touching strided heavy lines.
                    // On busted sampled frames (`full_all4_scanned == false`), keep dense-first
                    // ordering (`0 -> 1 -> 2`) so genuine busts hit `exceeds(dir_sum)` fast.
                    let b_idx = if wp == 2 || pp == 2 {
                        0
                    } else if full_all4_scanned {
                        if di == 0 {
                            if ambig || raw_w >= 24 { 2 } else { 1 }
                        } else if ln.length < 512 {
                            3
                        } else if !ambig && raw_w < 18 {
                            4
                        } else if !ambig && raw_w < 36 {
                            5
                        } else {
                            6
                        }
                    } else if di == 0 {
                        if ambig || raw_w >= 24 { 1 } else { 3 }
                    } else if ln.length < 512 {
                        6
                    } else if ambig || raw_w >= 36 {
                        2
                    } else if raw_w >= 18 {
                        4
                    } else {
                        5
                    };
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "MAX_Q_DIM=16383 guarantees di<=3, gi/li/slot_idx/len/ub fit in u16"
                    )]
                    buckets[b_idx].push((
                        di as u8,
                        gi as u16,
                        li as u16,
                        slot_idx as u16,
                        ln.length as u16,
                        ub_w as u16,
                        ub_p as u16,
                    ));
                }
                for j in 0..N {
                    if !finished[j]
                        && !grp_has_cand[j]
                        && (di != 0 || ub_rows_val_all4[gi] <= 2 * LEAST_PAIRS)
                        && let Some(co) = clean_out[j].as_mut()
                    {
                        co.full[di].set(gi);
                    }
                }
            }
        }

        let mut row_plat_checked = [false; N];
        let mut row_group_had_five = vec![false; ub_rows_val_all4.len()];
        let check_all_row_plateaus_for =
            |j: usize,
             wide_finished: bool,
             rm_q: &mut super::scan_q::FastRowMajorQ,
             results: &mut [CoveredBounds; N],
             clean_out: &mut [Option<StageCleanGroups>; N],
             row_plat_checked: &mut [bool; N],
             row_group_had_five: &mut [bool],
             line_buf: &mut Vec<u32>,
             rgb_buf: &mut Vec<[u8; 3]>| {
                if !any_active_col_plat_all4 || row_plat_checked[j] || results[j].any_row_plateau {
                    return;
                }
                if j != wide && row_plat_checked[wide] && !results[wide].any_row_plateau {
                    row_plat_checked[j] = true;
                    return;
                }
                let try_wide_first = N == 2
                    && j != wide
                    && !wide_finished
                    && !row_plat_checked[wide]
                    && !results[wide].any_row_plateau;
                row_plat_checked[j] = true;
                if try_wide_first {
                    row_plat_checked[wide] = true;
                }
                let mut wide_found = false;
                for (gi, grp) in cached_all[0].chunks(BAND_ROWS).enumerate() {
                    if skip.is_some_and(|s| s.full[0][gi] || s.no_row_plateau[gi]) {
                        continue;
                    }
                    if ub_rows_val_all4[gi] <= 2 * LEAST_PAIRS {
                        if j == wide || try_wide_first {
                            for co in clean_out.iter_mut().flatten() {
                                co.no_row_plateau.set(gi);
                            }
                        } else if let Some(co) = clean_out[j].as_mut() {
                            co.no_row_plateau.set(gi);
                        }
                        continue;
                    }
                    if !rows_full_groups[gi] {
                        let mut hit = false;
                        for ln in grp {
                            if try_wide_first && !wide_found {
                                if check_row_plateau(ln.row, rules[wide], line_buf, rgb_buf) {
                                    results[wide].any_row_plateau = true;
                                    row_group_had_five[gi] = true;
                                    wide_found = true;
                                    if check_row_plateau(ln.row, rules[j], line_buf, rgb_buf) {
                                        results[j].any_row_plateau = true;
                                        hit = true;
                                        break;
                                    }
                                }
                            } else if check_row_plateau(ln.row, rules[j], line_buf, rgb_buf) {
                                results[j].any_row_plateau = true;
                                row_group_had_five[gi] = true;
                                hit = true;
                                break;
                            }
                        }
                        if hit {
                            break;
                        }
                        if j == wide || (try_wide_first && !wide_found) {
                            for co in clean_out.iter_mut().flatten() {
                                co.no_row_plateau.set(gi);
                            }
                        } else if let Some(co) = clean_out[j].as_mut() {
                            co.no_row_plateau.set(gi);
                        }
                        continue;
                    }
                    let mut grp_five = false;
                    let mut hit = false;
                    for ln in grp {
                        let y = ln.row;
                        let has_plat = {
                            let lane = &mut rm_q.row_lanes[y];
                            if lane.ambig {
                                true
                            } else if lane.wide_probed() == 0 {
                                super::scan_q::finalize_row_plateau_cand_q(
                                    lane,
                                    rm_q.row_lo[y],
                                    rm_q.row_hi[y],
                                )
                            } else {
                                let raw_len = lane.edges.len().saturating_sub(1);
                                raw_len > 2 * LEAST_PAIRS + 1
                                    && lane.edges[..raw_len].windows(4).any(|w| {
                                        w[0].extreme_q() == w[2].extreme_q()
                                            && w[1].extreme_q() == w[3].extreme_q()
                                    })
                            }
                        };
                        if has_plat {
                            grp_five = true;
                            if try_wide_first && !wide_found {
                                if check_row_plateau(y, rules[wide], line_buf, rgb_buf) {
                                    results[wide].any_row_plateau = true;
                                    wide_found = true;
                                    if check_row_plateau(y, rules[j], line_buf, rgb_buf) {
                                        results[j].any_row_plateau = true;
                                        hit = true;
                                        break;
                                    }
                                }
                            } else if check_row_plateau(y, rules[j], line_buf, rgb_buf) {
                                results[j].any_row_plateau = true;
                                hit = true;
                                break;
                            }
                        }
                    }
                    if grp_five {
                        row_group_had_five[gi] = true;
                    }
                    if hit {
                        break;
                    }
                    if j == wide || (try_wide_first && !wide_found) {
                        for co in clean_out.iter_mut().flatten() {
                            co.no_row_plateau.set(gi);
                        }
                    } else if let Some(co) = clean_out[j].as_mut() {
                        co.no_row_plateau.set(gi);
                    }
                }
            };

        for j in 0..N {
            if finished[j] {
                continue;
            }
            if remaining_cand[j] == 0 {
                results[j].covered = 0;
                results[j].skipped_candidates = false;
                finished[j] = true;
            } else if !exceeds(remaining_cand[j] as u64) && !needs_empty_proof {
                check_all_row_plateaus_for(
                    j,
                    finished[wide],
                    rm_q,
                    &mut results,
                    &mut clean_out,
                    &mut row_plat_checked,
                    &mut row_group_had_five,
                    &mut oracle_line_buf,
                    &mut oracle_rgb_buf,
                );
                if results[j].any_row_plateau {
                    mark_bit_range(&mut results[j].active_rows, 0, height);
                    mark_bit_range(&mut results[j].active_cols, 0, width);
                }
                results[j].covered = remaining_cand[j];
                results[j].skipped_candidates = true;
                finished[j] = true;
            }
        }

        let mut spans4: [[Vec<(usize, usize)>; 4]; N] = std::array::from_fn(|j| {
            if possible_overlap[j] {
                [Vec::new(), Vec::new(), Vec::new(), Vec::new()]
            } else {
                [
                    vec![(usize::MAX, 0); height + 4],
                    vec![(usize::MAX, 0); width + 4],
                    vec![(usize::MAX, 0); width + height + 4],
                    vec![(usize::MAX, 0); width + height + 4],
                ]
            }
        });
        let mut dir_sum = [[0_usize; 4]; N];
        let mut deferred_store_q: [Vec<(u8, u16, u16, bool)>; N] =
            std::array::from_fn(|_| Vec::new());
        for idx_v in &mut sampled_hit_index {
            if idx_v.len() > 1 {
                idx_v.sort_unstable_by_key(|&(k, _, _)| k);
            }
        }

        let mut probed_since_check = 0_usize;
        'bucket_all4: for (b_idx, bucket) in buckets.iter().enumerate() {
            if finished.iter().all(|&v| v) {
                break 'bucket_all4;
            }
            let do_tile_check = if b_idx == 1 {
                true
            } else if full_all4_scanned {
                (b_idx == 5 || b_idx == 6) && probed_since_check > 0
            } else {
                b_idx == 2 && probed_since_check > 0
            };
            if do_tile_check {
                probed_since_check = 0;
                for j in 0..N {
                    if finished[j] || remaining_cand[j] == 0 {
                        continue;
                    }
                    let cur_cov = if bitmap_active[j] {
                        results[j].covered
                    } else {
                        sum[j]
                    };
                    if needs_empty_proof && cur_cov <= 16384 && edge_cache[j].strong.len() <= 384 {
                        continue;
                    }
                    if b_idx > 1 && exceeds((cur_cov as u64).saturating_mul(2)) {
                        continue;
                    }
                    if let Some((marked_px, mask)) = eval_all4_tile_union_tier_a(
                        j,
                        wide,
                        &deferred_runs[j],
                        &buckets[b_idx..],
                        rm_q,
                        cached_all,
                        &dir_limits,
                        least,
                        width,
                        height,
                        exceeds,
                    ) {
                        if marked_px == 0 {
                            results[j].covered = 0;
                            results[j].any_row_plateau = false;
                            results[j].skipped_candidates = false;
                        } else {
                            check_all_row_plateaus_for(
                                j,
                                finished[wide],
                                rm_q,
                                &mut results,
                                &mut clean_out,
                                &mut row_plat_checked,
                                &mut row_group_had_five,
                                &mut oracle_line_buf,
                                &mut oracle_rgb_buf,
                            );
                            if results[j].any_row_plateau {
                                mask.mark_active_rows_cols(
                                    width,
                                    height,
                                    block_cols,
                                    &mut results[j].active_rows,
                                    &mut results[j].active_cols,
                                );
                            }
                            results[j].covered = usize::try_from(marked_px).unwrap_or(usize::MAX);
                            results[j].skipped_candidates = true;
                        }
                        finished[j] = true;
                    } else if !exceeds((cur_cov.saturating_add(remaining_cand[j]) as u64) / 4)
                        && let Some(ub_px) = eval_all4_tile_ub_tier_b(
                            j,
                            wide,
                            &deferred_runs[j],
                            &buckets[b_idx..],
                            rm_q,
                            cached_all,
                            &dir_limits,
                            least,
                            width,
                            height,
                            &mut cached_tile_ub[0],
                            &mut cached_tile_touched[0],
                            exceeds,
                        )
                    {
                        if ub_px == 0 {
                            cached_tile_touched[0].clear();
                            results[j].covered = 0;
                            results[j].any_row_plateau = false;
                            results[j].skipped_candidates = false;
                        } else {
                            check_all_row_plateaus_for(
                                j,
                                finished[wide],
                                rm_q,
                                &mut results,
                                &mut clean_out,
                                &mut row_plat_checked,
                                &mut row_group_had_five,
                                &mut oracle_line_buf,
                                &mut oracle_rgb_buf,
                            );
                            if results[j].any_row_plateau {
                                mark_touched_tiles_active_rows_cols(
                                    &cached_tile_touched[0],
                                    width,
                                    height,
                                    block_cols,
                                    &mut results[j].active_rows,
                                    &mut results[j].active_cols,
                                );
                            }
                            cached_tile_touched[0].clear();
                            results[j].covered = usize::try_from(ub_px).unwrap_or(usize::MAX);
                            results[j].skipped_candidates = true;
                        }
                        finished[j] = true;
                    }
                }
                if finished.iter().all(|&v| v) {
                    break 'bucket_all4;
                }
            }
            let track_found_runs = if full_all4_scanned {
                b_idx < 6
            } else {
                b_idx < 2
            };
            for &(di_u8, gi_u16, li_u16, slot_u16, len_u16, ub_w_u16, ub_p_u16) in bucket {
                if finished.iter().all(|&v| v) {
                    break 'bucket_all4;
                }
                let di = usize::from(di_u8);
                let gi = usize::from(gi_u16);
                let line_index = usize::from(li_u16);
                let slot_idx = usize::from(slot_u16);
                let ln_len = usize::from(len_u16);
                let dir = DIRECTIONS[di];
                let limits = dir_limits[di];
                let stride = dir_strides[di];
                let line = cached_all[di][line_index];
                let base = line.pixel(dir, width, 0);
                let slot_u32 = u32::from(slot_u16);
                let (ambig, peer_idx, wide_probed, peer_probed, w_lo, w_hi, p_lo, p_hi) = match dir
                {
                    Direction::Rows => {
                        let l = &rm_q.row_lanes[slot_idx];
                        let (wl, wh, pl, ph) = l.final_bounds(
                            rm_q.row_lo[slot_idx],
                            rm_q.row_hi[slot_idx],
                            &rm_q.peer_pool,
                        );
                        (
                            l.ambig,
                            l.peer_idx,
                            l.wide_probed(),
                            l.peer_probed(),
                            wl,
                            wh,
                            pl,
                            ph,
                        )
                    }
                    Direction::Columns => {
                        let l = &rm_q.col_lanes[slot_idx];
                        let (wl, wh, pl, ph) = l.final_bounds(
                            rm_q.col_lo[slot_idx],
                            rm_q.col_hi[slot_idx],
                            &rm_q.peer_pool,
                        );
                        (
                            l.ambig,
                            l.peer_idx,
                            l.wide_probed(),
                            l.peer_probed(),
                            wl,
                            wh,
                            pl,
                            ph,
                        )
                    }
                    Direction::DownRight => {
                        let l = &rm_q.dr_lanes[slot_idx];
                        let (wl, wh, pl, ph) = l.final_bounds(
                            rm_q.dr_lo[slot_idx],
                            rm_q.dr_hi[slot_idx],
                            &rm_q.peer_pool,
                        );
                        (
                            l.ambig,
                            l.peer_idx,
                            l.wide_probed(),
                            l.peer_probed(),
                            wl,
                            wh,
                            pl,
                            ph,
                        )
                    }
                    Direction::DownLeft => {
                        let l = &rm_q.dl_lanes[slot_idx];
                        let (wl, wh, pl, ph) = l.final_bounds(
                            rm_q.dl_lo[slot_idx],
                            rm_q.dl_hi[slot_idx],
                            &rm_q.peer_pool,
                        );
                        (
                            l.ambig,
                            l.peer_idx,
                            l.wide_probed(),
                            l.peer_probed(),
                            wl,
                            wh,
                            pl,
                            ph,
                        )
                    }
                };
                if ub_w_u16 > 0 {
                    remaining_cand[wide] =
                        remaining_cand[wide].saturating_sub(usize::from(ub_w_u16));
                }
                if N == 2 && ub_p_u16 > 0 {
                    remaining_cand[1 - wide] =
                        remaining_cand[1 - wide].saturating_sub(usize::from(ub_p_u16));
                }
                let agrees = !ambig && peer_idx == u32::MAX;
                let wide_exact_idx = if ambig && wide_probed == 2 {
                    rm_q.get_exact_idx(di_u8, slot_u32, true)
                } else {
                    u32::MAX
                };
                let peer_exact_idx = if ambig && peer_probed == 2 {
                    rm_q.get_exact_idx(di_u8, slot_u32, false)
                } else {
                    u32::MAX
                };
                let need_wide =
                    ub_w_u16 > 0 && (!finished[wide] || (N == 2 && !finished[1 - wide] && agrees));
                let need_peer_fallback = N == 2 && !finished[1 - wide] && !agrees && ub_p_u16 > 0;
                if need_wide || need_peer_fallback {
                    probed_since_check += 1;
                }
                for j in 0..N {
                    if !finished[j] {
                        runs[j].clear();
                        extent[j] = (usize::MAX, 0);
                    }
                }
                let wide_src: u8 = if need_wide {
                    if wide_probed == 1 {
                        0
                    } else if wide_probed == 2 && wide_exact_idx != u32::MAX {
                        let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                            base,
                            stride,
                            ln_len,
                            &mut oracle_line_buf,
                            &mut oracle_rgb_buf,
                        );
                        super::scan_fast::finish_unrefined_fast(
                            &mut rm_q.exact_pool[wide_exact_idx as usize],
                            l_plane,
                            l_base,
                            l_stride,
                        );
                        1
                    } else if wide_probed == 0 && ambig {
                        let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                            base,
                            stride,
                            ln_len,
                            &mut oracle_line_buf,
                            &mut oracle_rgb_buf,
                        );
                        let eb = super::scan_q::rescan_line_exact_u32(
                            l_plane,
                            l_base,
                            l_stride,
                            ln_len,
                            change_i,
                            wide_dark_i,
                            &mut exact_w_scratch,
                        );
                        if super::scan_fast::probe_and_finish_fast(
                            &mut exact_w_scratch,
                            l_plane,
                            l_base,
                            l_stride,
                            ln_len,
                            eb,
                            limits,
                            least,
                        ) {
                            2
                        } else {
                            0
                        }
                    } else {
                        let primary = if finished[wide] { 1 - wide } else { wide };
                        let cached_hit = if wide_probed == 2 && !ambig {
                            let key = (u32::from(di_u8) << 16) | u32::from(li_u16);
                            sampled_hit_index[wide]
                                .binary_search_by_key(&key, |&(k, _, _)| k)
                                .ok()
                                .map(|pos| (wide, sampled_hit_index[wide][pos]))
                                .or_else(|| {
                                    if N == 2 && agrees {
                                        sampled_hit_index[1 - wide]
                                            .binary_search_by_key(&key, |&(k, _, _)| k)
                                            .ok()
                                            .map(|pos| (1 - wide, sampled_hit_index[1 - wide][pos]))
                                    } else {
                                        None
                                    }
                                })
                        } else {
                            None
                        };
                        let has_run = if let Some((src_j, (_, st, cnt))) = cached_hit {
                            let s = st as usize;
                            for &(_, _, _, from_u16, to_tagged) in
                                &sampled_hit_runs[src_j][s..s + usize::from(cnt)]
                            {
                                let from = usize::from(from_u16);
                                let to = usize::from(to_tagged & 0x7FFF);
                                extent[primary].0 = extent[primary].0.min(from);
                                extent[primary].1 = extent[primary].1.max(to);
                                if (to_tagged & 0x8000) != 0 {
                                    runs[primary].push((from, to));
                                }
                            }
                            true
                        } else {
                            let edges_q = match dir {
                                Direction::Rows => &mut rm_q.row_lanes[slot_idx].edges,
                                Direction::Columns => &mut rm_q.col_lanes[slot_idx].edges,
                                Direction::DownRight => &mut rm_q.dr_lanes[slot_idx].edges,
                                Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx].edges,
                            };
                            let (hr, _) = super::scan_q::probe_and_collect_runs_q(
                                edges_q,
                                view,
                                base,
                                stride,
                                ln_len,
                                (w_lo, w_hi),
                                limits,
                                least,
                                band,
                                wide_probed == 2,
                                &mut extent[primary],
                                &mut runs[primary],
                            );
                            let pflag = if hr { 2 } else { 1 };
                            match dir {
                                Direction::Rows => rm_q.row_lanes[slot_idx].set_wide_probed(pflag),
                                Direction::Columns => {
                                    rm_q.col_lanes[slot_idx].set_wide_probed(pflag);
                                }
                                Direction::DownRight => {
                                    rm_q.dr_lanes[slot_idx].set_wide_probed(pflag);
                                }
                                Direction::DownLeft => {
                                    rm_q.dl_lanes[slot_idx].set_wide_probed(pflag);
                                }
                            }
                            hr
                        };
                        if has_run {
                            if N == 2 && agrees && !finished[wide] && !finished[1 - wide] {
                                extent[1 - wide] = extent[wide];
                                let (left, right) = runs.split_at_mut(1);
                                if wide == 0 {
                                    right[0].extend_from_slice(&left[0]);
                                } else {
                                    left[0].extend_from_slice(&right[0]);
                                }
                            }
                            if want_edge_cache {
                                if !finished[wide] && edge_cache[wide].strong.len() <= 384 {
                                    deferred_store_q[wide].push((di_u8, li_u16, slot_u16, false));
                                }
                                if N == 2
                                    && agrees
                                    && !finished[1 - wide]
                                    && edge_cache[1 - wide].strong.len() <= 384
                                {
                                    deferred_store_q[1 - wide]
                                        .push((di_u8, li_u16, slot_u16, false));
                                }
                            }
                            4
                        } else {
                            0
                        }
                    }
                } else {
                    0
                };
                let peer_src: u8 = if need_peer_fallback {
                    if peer_probed == 1 {
                        0
                    } else if peer_probed == 2 && peer_exact_idx != u32::MAX {
                        let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                            base,
                            stride,
                            ln_len,
                            &mut oracle_line_buf,
                            &mut oracle_rgb_buf,
                        );
                        super::scan_fast::finish_unrefined_fast(
                            &mut rm_q.exact_pool[peer_exact_idx as usize],
                            l_plane,
                            l_base,
                            l_stride,
                        );
                        1
                    } else if peer_probed == 0 && ambig {
                        let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                            base,
                            stride,
                            ln_len,
                            &mut oracle_line_buf,
                            &mut oracle_rgb_buf,
                        );
                        let eb = super::scan_q::rescan_line_exact_u32(
                            l_plane,
                            l_base,
                            l_stride,
                            ln_len,
                            change_i,
                            peer_dark_i,
                            &mut exact_p_scratch,
                        );
                        if super::scan_fast::probe_and_finish_fast(
                            &mut exact_p_scratch,
                            l_plane,
                            l_base,
                            l_stride,
                            ln_len,
                            eb,
                            limits,
                            least,
                        ) {
                            2
                        } else {
                            0
                        }
                    } else {
                        let peer_j = 1 - wide;
                        let cached_hit = if peer_probed == 2 && !ambig {
                            let key = (u32::from(di_u8) << 16) | u32::from(li_u16);
                            sampled_hit_index[peer_j]
                                .binary_search_by_key(&key, |&(k, _, _)| k)
                                .ok()
                                .map(|pos| sampled_hit_index[peer_j][pos])
                        } else {
                            None
                        };
                        let has_run = if let Some((_, st, cnt)) = cached_hit {
                            let s = st as usize;
                            for &(_, _, _, from_u16, to_tagged) in
                                &sampled_hit_runs[peer_j][s..s + usize::from(cnt)]
                            {
                                let from = usize::from(from_u16);
                                let to = usize::from(to_tagged & 0x7FFF);
                                extent[peer_j].0 = extent[peer_j].0.min(from);
                                extent[peer_j].1 = extent[peer_j].1.max(to);
                                if (to_tagged & 0x8000) != 0 {
                                    runs[peer_j].push((from, to));
                                }
                            }
                            true
                        } else {
                            let edges_q = &mut rm_q.peer_pool[peer_idx as usize].edges;
                            let (hr, _) = super::scan_q::probe_and_collect_runs_q(
                                edges_q,
                                view,
                                base,
                                stride,
                                ln_len,
                                (p_lo, p_hi),
                                limits,
                                least,
                                band,
                                peer_probed == 2,
                                &mut extent[peer_j],
                                &mut runs[peer_j],
                            );
                            let pflag = if hr { 2 } else { 1 };
                            match dir {
                                Direction::Rows => rm_q.row_lanes[slot_idx].set_peer_probed(pflag),
                                Direction::Columns => {
                                    rm_q.col_lanes[slot_idx].set_peer_probed(pflag);
                                }
                                Direction::DownRight => {
                                    rm_q.dr_lanes[slot_idx].set_peer_probed(pflag);
                                }
                                Direction::DownLeft => {
                                    rm_q.dl_lanes[slot_idx].set_peer_probed(pflag);
                                }
                            }
                            hr
                        };
                        if has_run {
                            if want_edge_cache && edge_cache[peer_j].strong.len() <= 384 {
                                deferred_store_q[peer_j].push((di_u8, li_u16, slot_u16, true));
                            }
                            4
                        } else {
                            0
                        }
                    }
                } else {
                    0
                };
                if wide_src == 0 && peer_src == 0 {
                    if want_edge_cache && usize::from(least) == LEAST_PAIRS {
                        if need_wide {
                            if !finished[wide] {
                                edge_cache[wide].store(dir, line_index, &[]);
                            }
                            if N == 2 && agrees && !finished[1 - wide] {
                                edge_cache[1 - wide].store(dir, line_index, &[]);
                            }
                        }
                        if N == 2 && !agrees && !finished[1 - wide] {
                            edge_cache[1 - wide].store(dir, line_index, &[]);
                        }
                    }
                } else if wide_src == 1 || wide_src == 2 || peer_src == 1 || peer_src == 2 {
                    for j in 0..N {
                        if finished[j] {
                            continue;
                        }
                        let (src, is_wide_lane) = if j == wide || agrees {
                            (wide_src, true)
                        } else {
                            (peer_src, false)
                        };
                        match src {
                            1 => {
                                let exact = &rm_q.exact_pool[if is_wide_lane {
                                    wide_exact_idx
                                } else {
                                    peer_exact_idx
                                }
                                    as usize];
                                if want_edge_cache {
                                    edge_cache[j].store_fast(dir, line_index, exact);
                                }
                                super::scan_fast::collect_runs_fast(
                                    exact,
                                    limits,
                                    least,
                                    band,
                                    &mut extent[j],
                                    &mut runs[j],
                                );
                            }
                            2 => {
                                let exact = if is_wide_lane {
                                    &exact_w_scratch
                                } else {
                                    &exact_p_scratch
                                };
                                if want_edge_cache {
                                    edge_cache[j].store_fast(dir, line_index, exact);
                                }
                                super::scan_fast::collect_runs_fast(
                                    exact,
                                    limits,
                                    least,
                                    band,
                                    &mut extent[j],
                                    &mut runs[j],
                                );
                            }
                            _ => {}
                        }
                    }
                }
                for j in 0..N {
                    if finished[j] {
                        continue;
                    }
                    if extent[j].0 < extent[j].1 {
                        grp_dirty[j][di][gi] = true;
                        if edge_cache[j].strong.len() <= 384 {
                            edge_cache[j].strong.push((dir, line_index));
                        }
                        if !possible_overlap[j] {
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
                            possible_overlap[j] = spans4[j][di][key - radius..=key + radius]
                                .iter()
                                .any(|&(a, b)| a <= end && start <= b);
                            spans4[j][di][key] = (start, end);
                        }
                    }
                    if !runs[j].is_empty() {
                        let mut line_px = 0_usize;
                        let mut previous_end = 0_usize;
                        for &(from, to) in &runs[j] {
                            line_px += to.saturating_sub(previous_end.max(from));
                            previous_end = previous_end.max(to);
                        }
                        sum[j] = sum[j].saturating_add(line_px);
                        dir_sum[j][di] = dir_sum[j][di].saturating_add(line_px);
                        if exceeds(dir_sum[j][di] as u64) {
                            results[j].covered = dir_sum[j][di];
                            finished[j] = true;
                            continue;
                        }
                        let CoveredBounds {
                            covered: union,
                            active_rows,
                            active_cols,
                            ..
                        } = &mut results[j];
                        for &(from, to) in &runs[j] {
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
                                    mark_bit_range(
                                        active_cols,
                                        line.column + from,
                                        line.column + to,
                                    );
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
                                if track_found_runs {
                                    deferred_runs[j].push((dir, line_index, from, to));
                                }
                            } else {
                                deferred_runs[j].push((dir, line_index, from, to));
                            }
                        }
                        if !bitmap_active[j] && exceeds(sum[j] as u64) {
                            bitmap_active[j] = true;
                            let marks = &mut bitmaps[j];
                            marks.clear();
                            marks.resize(plane_len.div_ceil(64), 0);
                            for &(r_dir, r_line_idx, r_from, r_to) in &deferred_runs[j] {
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
                                    for pixel in (r_first..).step_by(r_stride).take(r_to - r_from) {
                                        let (word, bit) = (pixel / 64, 1_u64 << (pixel % 64));
                                        *union += usize::from(marks[word] & bit == 0);
                                        marks[word] |= bit;
                                    }
                                }
                            }
                            if !track_found_runs {
                                deferred_runs[j].clear();
                            }
                        }
                        if bitmap_active[j] && exceeds(*union as u64) {
                            finished[j] = true;
                        }
                    }
                }
                grp_unprobed[di][gi] -= 1;
                if grp_unprobed[di][gi] == 0 {
                    for j in 0..N {
                        if !finished[j]
                            && !grp_dirty[j][di][gi]
                            && (di != 0 || ub_rows_val_all4[gi] <= 2 * LEAST_PAIRS)
                            && let Some(co) = clean_out[j].as_mut()
                        {
                            co.full[di].set(gi);
                        }
                    }
                }
                for j in 0..N {
                    let cur_cov = if bitmap_active[j] {
                        results[j].covered
                    } else {
                        sum[j]
                    };
                    if !finished[j]
                        && remaining_cand[j] > 0
                        && !exceeds(cur_cov.saturating_add(remaining_cand[j]) as u64)
                        && (!needs_empty_proof
                            || cur_cov > 16384
                            || edge_cache[j].strong.len() > 384)
                    {
                        check_all_row_plateaus_for(
                            j,
                            finished[wide],
                            rm_q,
                            &mut results,
                            &mut clean_out,
                            &mut row_plat_checked,
                            &mut row_group_had_five,
                            &mut oracle_line_buf,
                            &mut oracle_rgb_buf,
                        );
                        if results[j].any_row_plateau {
                            mark_bit_range(&mut results[j].active_rows, 0, height);
                            mark_bit_range(&mut results[j].active_cols, 0, width);
                        }
                        results[j].covered = cur_cov;
                        results[j].skipped_candidates = true;
                        finished[j] = true;
                    }
                }
            }
        }

        for j in 0..N {
            let is_empty_done = (!finished[j] && (sum[j] == 0 || !possible_overlap[j]))
                || (finished[j] && results[j].covered == 0 && !results[j].skipped_candidates);
            if !is_empty_done {
                check_all_row_plateaus_for(
                    j,
                    finished[wide],
                    rm_q,
                    &mut results,
                    &mut clean_out,
                    &mut row_plat_checked,
                    &mut row_group_had_five,
                    &mut oracle_line_buf,
                    &mut oracle_rgb_buf,
                );
            }
            if !finished[j]
                && any_active_col_plat_all4
                && row_plat_checked[j]
                && !results[j].any_row_plateau
                && let Some(co) = clean_out[j].as_mut()
            {
                for gi in 0..grp_unprobed[0].len() {
                    if active_groups[0][gi]
                        && grp_unprobed[0][gi] == 0
                        && !grp_dirty[j][0][gi]
                        && !row_group_had_five[gi]
                    {
                        co.full[0].set(gi);
                    }
                }
            }
            if want_edge_cache
                && !exceeds(sum[j] as u64)
                && !results[j].skipped_candidates
                && edge_cache[j].strong.len() <= 384
                && (finished[j] || possible_overlap[j])
            {
                for &(di_u8, li_u16, slot_u16, use_peer) in &deferred_store_q[j] {
                    let di = usize::from(di_u8);
                    let dir = DIRECTIONS[di];
                    let line_index = usize::from(li_u16);
                    let slot_idx = usize::from(slot_u16);
                    let line = cached_all[di][line_index];
                    let base = line.pixel(dir, width, 0);
                    let stride = dir_strides[di];
                    let edges_q = if use_peer {
                        let peer_idx = match dir {
                            Direction::Rows => rm_q.row_lanes[slot_idx].peer_idx,
                            Direction::Columns => rm_q.col_lanes[slot_idx].peer_idx,
                            Direction::DownRight => rm_q.dr_lanes[slot_idx].peer_idx,
                            Direction::DownLeft => rm_q.dl_lanes[slot_idx].peer_idx,
                        };
                        &mut rm_q.peer_pool[peer_idx as usize].edges
                    } else {
                        match dir {
                            Direction::Rows => &mut rm_q.row_lanes[slot_idx].edges,
                            Direction::Columns => &mut rm_q.col_lanes[slot_idx].edges,
                            Direction::DownRight => &mut rm_q.dr_lanes[slot_idx].edges,
                            Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx].edges,
                        }
                    };
                    super::scan_q::finish_unrefined_q(edges_q, view, base, stride);
                    edge_cache[j].store_q(dir, line_index, edges_q);
                }
            }
            if full_all4_scanned && !sampled_layout && !pre_full_finished[j] {
                results[j].unsampled_exact = true;
            }
        }
    } else {
        'scans: for (dir_lines, dir) in cached_all.iter().zip(DIRECTIONS) {
            if finished.iter().all(|&v| v) {
                break 'scans;
            }
            let limits = ChainLimits::new(dir, band);
            for j in 0..N {
                if !possible_overlap[j] {
                    spans[j].clear();
                    spans[j].resize(width + height + 4, (usize::MAX, 0));
                }
            }
            let stride = dir.stride(width);
            let (active_dir_groups, sampled_dir_groups): (Option<Vec<bool>>, Option<Vec<bool>>) =
                if use_row_major && dir != Direction::Rows {
                    if three_dirs_scanned {
                        match dir {
                            Direction::DownRight => (
                                Some(core::mem::take(&mut dr_active_groups)),
                                Some(core::mem::take(&mut dr_sampled_groups)),
                            ),
                            Direction::DownLeft => (
                                Some(core::mem::take(&mut dl_active_groups)),
                                Some(core::mem::take(&mut dl_sampled_groups)),
                            ),
                            _ => unreachable!(),
                        }
                    } else {
                        let (pa, pb) = lane_params.unwrap();
                        let wide = usize::from(pb.1 > pa.1);
                        let compute_ub_active = |dir_kind: Direction| -> Vec<bool> {
                            cached_all[dir_kind.index()]
                                .chunks(BAND_ROWS)
                                .enumerate()
                                .map(|(gi, _)| {
                                    let Some(ranges) = block_ranges else {
                                        return true;
                                    };
                                    // Wide rule's upper bound dominates peer's (larger dark cap).
                                    let critical = rules[wide];
                                    let ub = match dir_kind {
                                        Direction::Columns => block_col_edge_ub(
                                            ranges, height, block_cols, block_rows, gi, critical,
                                        ),
                                        Direction::DownRight | Direction::DownLeft => {
                                            diag_group_edge_ub(
                                                &cached_spans[dir_kind.index()][gi],
                                                ranges,
                                                block_cols,
                                                critical,
                                            )
                                        }
                                        Direction::Rows => unreachable!(),
                                    };
                                    ub >= min_interior
                                })
                                .collect()
                        };
                        let lane_limits = super::scan_fast::FastLaneLimits::new(
                            pa.0,
                            pa.1.max(pb.1),
                            pa.1.min(pb.1),
                        );
                        let q_limits = q_limits_opt;
                        rm_used_q = q_limits.is_some();
                        let (cols, dr, dl, cols_s, dr_s, dl_s) =
                            if sampled_layout || full_all4_scanned {
                                (
                                    core::mem::take(&mut col_active_groups),
                                    core::mem::take(&mut dr_active_groups),
                                    core::mem::take(&mut dl_active_groups),
                                    core::mem::take(&mut col_sampled_groups),
                                    core::mem::take(&mut dr_sampled_groups),
                                    core::mem::take(&mut dl_sampled_groups),
                                )
                            } else {
                                let ub_cols = compute_ub_active(Direction::Columns);
                                let ub_dr = compute_ub_active(Direction::DownRight);
                                let ub_dl = compute_ub_active(Direction::DownLeft);
                                for (odir, ub_g) in [
                                    (Direction::Columns, &ub_cols),
                                    (Direction::DownRight, &ub_dr),
                                    (Direction::DownLeft, &ub_dl),
                                ] {
                                    let di = odir.index();
                                    for (gi, &u) in ub_g.iter().enumerate() {
                                        if !u {
                                            for j in 0..N {
                                                if !finished[j]
                                                    && let Some(co) = clean_out[j].as_mut()
                                                {
                                                    co.full[di].set(gi);
                                                }
                                            }
                                        }
                                    }
                                }
                                let apply_skip =
                                    |d: Direction, ub: &[bool], sampled: bool| -> Vec<bool> {
                                        let di = d.index();
                                        ub.iter()
                                            .enumerate()
                                            .map(|(gi, &u)| {
                                                u && !skip.is_some_and(|s| {
                                                    if sampled {
                                                        s.sampled[di][gi]
                                                    } else {
                                                        s.full[di][gi]
                                                    }
                                                })
                                            })
                                            .collect()
                                    };
                                (
                                    apply_skip(Direction::Columns, &ub_cols, false),
                                    apply_skip(Direction::DownRight, &ub_dr, false),
                                    apply_skip(Direction::DownLeft, &ub_dl, false),
                                    apply_skip(Direction::Columns, &ub_cols, true),
                                    apply_skip(Direction::DownRight, &ub_dr, true),
                                    apply_skip(Direction::DownLeft, &ub_dl, true),
                                )
                            };
                        let scan_cols = cols.iter().any(|&v| v);
                        let scan_right = dr.iter().any(|&v| v);
                        let scan_left = dl.iter().any(|&v| v);
                        let scan_cols_s = cols_s.iter().any(|&v| v);
                        let scan_right_s = dr_s.iter().any(|&v| v);
                        let scan_left_s = dl_s.iter().any(|&v| v);
                        // Sampled-Line Coherence fallback for non-SDR (`q_limits.is_none()`); SDR
                        // (`q_limits.is_some()`) already ran single-pass fused `scan_all4_sampled_q`.
                        if !sampled_layout
                            && allow_sampled
                            && q_limits.is_none()
                            && usize::from(least) >= LEAST_PAIRS
                            && width >= 16
                            && height >= 16
                            && (scan_cols || scan_right || scan_left)
                            && (0..N).any(|j| {
                                !finished[j]
                                    && !exceeds(
                                        (34_u64.saturating_mul(row_strong_px[j] as u64))
                                            .div_ceil(7),
                                    )
                            })
                        {
                            if scan_cols_s || scan_right_s || scan_left_s {
                                if lane_limits.peer < lane_limits.dark {
                                    super::scan_fast::scan_cols_and_diags_sampled_fast::<true>(
                                        legacy_plane,
                                        width,
                                        height,
                                        lane_limits,
                                        block_ranges,
                                        block_cols,
                                        scan_cols_s,
                                        scan_right_s,
                                        scan_left_s,
                                        &cols_s,
                                        &dr_s,
                                        &dl_s,
                                        rm_fast,
                                    );
                                } else {
                                    super::scan_fast::scan_cols_and_diags_sampled_fast::<false>(
                                        legacy_plane,
                                        width,
                                        height,
                                        lane_limits,
                                        block_ranges,
                                        block_cols,
                                        scan_cols_s,
                                        scan_right_s,
                                        scan_left_s,
                                        &cols_s,
                                        &dr_s,
                                        &dl_s,
                                        rm_fast,
                                    );
                                }
                            }
                            // 1. Check zero-probe candidate bound first.
                            let mut cand_w = [0_u64; N];
                            let active_lists = [&cols_s, &dr_s, &dl_s];
                            let other_dirs = [
                                Direction::Columns,
                                Direction::DownRight,
                                Direction::DownLeft,
                            ];
                            for (&odir, &active_g) in other_dirs.iter().zip(&active_lists) {
                                let di = odir.index();
                                for (gi, grp) in cached_all[di].chunks(BAND_ROWS).enumerate() {
                                    if !active_g[gi] {
                                        continue;
                                    }
                                    let mut grp_has_cand = [false; N];
                                    for (i, &ln) in grp.iter().enumerate() {
                                        let li = gi * BAND_ROWS + i;
                                        let (lane, mult) = match odir {
                                            Direction::Columns => {
                                                if (li & 1) != 0 {
                                                    continue;
                                                }
                                                (&rm_fast.col_lanes[li >> 1], 2_u64)
                                            }
                                            Direction::DownRight => {
                                                let d = if li < width {
                                                    height - 1 + li
                                                } else {
                                                    height - 2 - (li - width)
                                                };
                                                let r = d % 3;
                                                if r == 2 {
                                                    continue;
                                                }
                                                (
                                                    &rm_fast.dr_lanes
                                                        [super::scan_fast::diag_slot_count(d)],
                                                    if r == 0 { 3_u64 } else { 2_u64 },
                                                )
                                            }
                                            Direction::DownLeft => {
                                                let r = li % 3;
                                                if r == 2 {
                                                    continue;
                                                }
                                                (
                                                    &rm_fast.dl_lanes
                                                        [super::scan_fast::diag_slot_count(li)],
                                                    if r == 0 { 3_u64 } else { 2_u64 },
                                                )
                                            }
                                            Direction::Rows => unreachable!(),
                                        };
                                        if lane.edges.len() + 1 >= min_edges {
                                            let o_longest = ChainLimits::new(odir, band).longest;
                                            let ub_w = strong_line_ub_edges_fast(
                                                &lane.edges,
                                                least,
                                                o_longest,
                                                ln.length,
                                            );
                                            cand_w[wide] = cand_w[wide]
                                                .saturating_add(mult.saturating_mul(ub_w as u64));
                                            grp_has_cand[wide] = true;
                                            if N == 2 {
                                                let p_cand = lane.peer_idx == u32::MAX
                                                    || rm_fast.peer_pool[lane.peer_idx as usize]
                                                        .edges
                                                        .len()
                                                        + 1
                                                        >= min_edges;
                                                if p_cand {
                                                    let ub_p = if lane.peer_idx == u32::MAX {
                                                        ub_w
                                                    } else {
                                                        strong_line_ub_edges_fast(
                                                            &rm_fast.peer_pool
                                                                [lane.peer_idx as usize]
                                                                .edges,
                                                            least,
                                                            o_longest,
                                                            ln.length,
                                                        )
                                                    };
                                                    cand_w[1 - wide] = cand_w[1 - wide]
                                                        .saturating_add(
                                                            mult.saturating_mul(ub_p as u64),
                                                        );
                                                    grp_has_cand[1 - wide] = true;
                                                }
                                            }
                                        }
                                    }
                                    for j in 0..N {
                                        if !finished[j]
                                            && !grp_has_cand[j]
                                            && let Some(co) = clean_out[j].as_mut()
                                        {
                                            co.sampled[di].set(gi);
                                        }
                                    }
                                }
                            }
                            let mut sampled_busted = [false; N];
                            for j in 0..N {
                                if finished[j] {
                                    continue;
                                }
                                let cb = 34_u64
                                    .saturating_mul(
                                        (row_strong_px[j] as u64).saturating_add(cand_w[j]),
                                    )
                                    .div_ceil(7);
                                if !exceeds(cb) {
                                    if results[j].any_row_plateau {
                                        mark_bit_range(&mut results[j].active_rows, 0, height);
                                        mark_bit_range(&mut results[j].active_cols, 0, width);
                                    }
                                    results[j].covered = usize::try_from(cb).unwrap_or(usize::MAX);
                                    results[j].skipped_candidates = true;
                                    finished[j] = true;
                                } else if exceeds(
                                    34_u64.saturating_mul(row_strong_px[j] as u64).div_ceil(7),
                                ) {
                                    sampled_busted[j] = true;
                                }
                            }
                            if finished.iter().all(|&v| v) {
                                break 'scans;
                            }
                            // 2. Probe ONLY sampled candidate lanes and sum exact weighted strong pixels.
                            let mut strong_w = [0_u64; N];
                            for j in 0..N {
                                strong_w[j] = row_strong_px[j] as u64;
                            }
                            'sampled_probe: for (&odir, &active_g) in
                                other_dirs.iter().zip(&active_lists)
                            {
                                if (0..N).all(|j| finished[j] || sampled_busted[j]) {
                                    break 'sampled_probe;
                                }
                                let olimits = ChainLimits::new(odir, band);
                                let ostride = odir.stride(width);
                                for (gi, grp) in
                                    cached_all[odir.index()].chunks(BAND_ROWS).enumerate()
                                {
                                    if !active_g[gi] {
                                        continue;
                                    }
                                    let mut grp_dirty = [false; N];
                                    for (i, &ln) in grp.iter().enumerate() {
                                        let li = gi * BAND_ROWS + i;
                                        let (lane, lane_lo, lane_hi, mult) = match odir {
                                            Direction::Columns => {
                                                if (li & 1) != 0 {
                                                    continue;
                                                }
                                                let s = li >> 1;
                                                (
                                                    &mut rm_fast.col_lanes[s],
                                                    rm_fast.col_lo[s],
                                                    rm_fast.col_hi[s],
                                                    2_u64,
                                                )
                                            }
                                            Direction::DownRight => {
                                                let d = if li < width {
                                                    height - 1 + li
                                                } else {
                                                    height - 2 - (li - width)
                                                };
                                                let r = d % 3;
                                                if r == 2 {
                                                    continue;
                                                }
                                                let s = super::scan_fast::diag_slot_count(d);
                                                (
                                                    &mut rm_fast.dr_lanes[s],
                                                    rm_fast.dr_lo[s],
                                                    rm_fast.dr_hi[s],
                                                    if r == 0 { 3_u64 } else { 2_u64 },
                                                )
                                            }
                                            Direction::DownLeft => {
                                                let r = li % 3;
                                                if r == 2 {
                                                    continue;
                                                }
                                                let s = super::scan_fast::diag_slot_count(li);
                                                (
                                                    &mut rm_fast.dl_lanes[s],
                                                    rm_fast.dl_lo[s],
                                                    rm_fast.dl_hi[s],
                                                    if r == 0 { 3_u64 } else { 2_u64 },
                                                )
                                            }
                                            Direction::Rows => unreachable!(),
                                        };
                                        if lane.edges.len() + 1 < min_edges {
                                            continue;
                                        }
                                        let agrees = lane.peer_idx == u32::MAX;
                                        let peer_cand = N == 2
                                            && (agrees
                                                || rm_fast.peer_pool[lane.peer_idx as usize]
                                                    .edges
                                                    .len()
                                                    + 1
                                                    >= min_edges);
                                        let want_wide = !finished[wide] && !sampled_busted[wide];
                                        let want_peer = N == 2
                                            && !finished[1 - wide]
                                            && !sampled_busted[1 - wide];
                                        let need_wide = want_wide || (want_peer && agrees);
                                        let need_peer = want_peer && !agrees && peer_cand;
                                        if !need_wide && !need_peer {
                                            continue;
                                        }
                                        let base = ln.pixel(odir, width, 0);
                                        let (w_lo, w_hi, p_lo, p_hi) =
                                            lane.final_bounds(lane_lo, lane_hi, &rm_fast.peer_pool);
                                        if need_wide {
                                            let (has_run, spx) =
                                        super::scan_fast::probe_and_collect_strong_pixels_fast(
                                            &mut lane.edges,
                                            legacy_plane,
                                            base,
                                            ostride,
                                            ln.length,
                                            (w_lo, w_hi),
                                            olimits,
                                            least,
                                        );
                                            lane.wide_probed = if has_run { 2 } else { 1 };
                                            if spx > 0 {
                                                let add = mult.saturating_mul(spx as u64);
                                                if want_wide {
                                                    grp_dirty[wide] = true;
                                                    strong_w[wide] =
                                                        strong_w[wide].saturating_add(add);
                                                    if exceeds(
                                                        34_u64
                                                            .saturating_mul(strong_w[wide])
                                                            .div_ceil(7),
                                                    ) {
                                                        sampled_busted[wide] = true;
                                                    }
                                                }
                                                if want_peer && agrees {
                                                    grp_dirty[1 - wide] = true;
                                                    strong_w[1 - wide] =
                                                        strong_w[1 - wide].saturating_add(add);
                                                    if exceeds(
                                                        34_u64
                                                            .saturating_mul(strong_w[1 - wide])
                                                            .div_ceil(7),
                                                    ) {
                                                        sampled_busted[1 - wide] = true;
                                                    }
                                                }
                                            }
                                        }
                                        if need_peer {
                                            let (has_run, spx) =
                                        super::scan_fast::probe_and_collect_strong_pixels_fast(
                                            &mut rm_fast.peer_pool[lane.peer_idx as usize].edges,
                                            legacy_plane,
                                            base,
                                            ostride,
                                            ln.length,
                                            (p_lo, p_hi),
                                            olimits,
                                            least,
                                        );
                                            lane.peer_probed = if has_run { 2 } else { 1 };
                                            if spx > 0 {
                                                grp_dirty[1 - wide] = true;
                                                let add = mult.saturating_mul(spx as u64);
                                                strong_w[1 - wide] =
                                                    strong_w[1 - wide].saturating_add(add);
                                                if exceeds(
                                                    34_u64
                                                        .saturating_mul(strong_w[1 - wide])
                                                        .div_ceil(7),
                                                ) {
                                                    sampled_busted[1 - wide] = true;
                                                }
                                            }
                                        }
                                    }
                                    let di = odir.index();
                                    for j in 0..N {
                                        if !finished[j]
                                            && !sampled_busted[j]
                                            && !grp_dirty[j]
                                            && let Some(co) = clean_out[j].as_mut()
                                        {
                                            co.sampled[di].set(gi);
                                        }
                                    }
                                }
                            }
                            for j in 0..N {
                                if finished[j] || sampled_busted[j] {
                                    continue;
                                }
                                let bound = 34_u64.saturating_mul(strong_w[j]).div_ceil(7);
                                if !exceeds(bound) {
                                    if results[j].any_row_plateau {
                                        mark_bit_range(&mut results[j].active_rows, 0, height);
                                        mark_bit_range(&mut results[j].active_cols, 0, width);
                                    }
                                    results[j].covered =
                                        usize::try_from(bound).unwrap_or(usize::MAX);
                                    results[j].skipped_candidates = true;
                                    finished[j] = true;
                                }
                            }
                            if finished.iter().all(|&v| v) {
                                break 'scans;
                            }
                            // Complement-only fallback: scan ONLY odd columns (`x % 2 == 1`) and
                            // complement diagonals (`d % 3 == 2`), preserving all Pass-1 sampled lanes
                            // and `wide_probed`/`peer_probed` refinements (ZERO double-scanning!).
                            if lane_limits.peer < lane_limits.dark {
                                super::scan_fast::scan_cols_and_diags_complement_fast::<true>(
                                    legacy_plane,
                                    width,
                                    height,
                                    lane_limits,
                                    block_ranges,
                                    block_cols,
                                    scan_cols,
                                    scan_right,
                                    scan_left,
                                    &cols,
                                    &dr,
                                    &dl,
                                    rm_fast,
                                );
                            } else {
                                super::scan_fast::scan_cols_and_diags_complement_fast::<false>(
                                    legacy_plane,
                                    width,
                                    height,
                                    lane_limits,
                                    block_ranges,
                                    block_cols,
                                    scan_cols,
                                    scan_right,
                                    scan_left,
                                    &cols,
                                    &dr,
                                    &dl,
                                    rm_fast,
                                );
                            }
                            sampled_layout = true;
                        }
                        if scan_cols || scan_right || scan_left {
                            if let Some(ql) = q_limits {
                                if !sampled_layout && !full_all4_scanned {
                                    let need_peer_cd =
                                        lane_limits.peer < lane_limits.dark && !finished[1 - wide];
                                    if need_peer_cd {
                                        super::scan_q::scan_cols_and_diags_row_major_q::<true>(
                                            view,
                                            width,
                                            height,
                                            ql,
                                            block_ranges,
                                            block_cols,
                                            scan_cols,
                                            scan_right,
                                            scan_left,
                                            &cols,
                                            &dr,
                                            &dl,
                                            false,
                                            rm_q,
                                        );
                                    } else {
                                        super::scan_q::scan_cols_and_diags_row_major_q::<false>(
                                            view,
                                            width,
                                            height,
                                            ql,
                                            block_ranges,
                                            block_cols,
                                            scan_cols,
                                            scan_right,
                                            scan_left,
                                            &cols,
                                            &dr,
                                            &dl,
                                            false,
                                            rm_q,
                                        );
                                    }
                                    let (plane_ptr, plane_is_q) = view.cache_key();
                                    rm_q.valid_plane_ptr = plane_ptr;
                                    *pair_identical_valid = true;
                                    rm_q.valid_plane_is_q = plane_is_q;
                                    rm_q.valid_plane_len = plane_len;
                                    rm_q.valid_width = width;
                                    rm_q.valid_change = pa.0;
                                    rm_q.valid_wide_dark = pa.1.max(pb.1);
                                    rm_q.valid_peer_dark = pa.1.min(pb.1);
                                    rm_q.valid_has_peer = need_peer_cd;
                                    rm_q.valid_least = least;
                                    rm_q.valid_groups[0] =
                                        vec![false; cached_all[0].len().div_ceil(BAND_ROWS)];
                                    rm_q.valid_groups[1].clone_from(&cols);
                                    rm_q.valid_groups[2].clone_from(&dr);
                                    rm_q.valid_groups[3].clone_from(&dl);
                                    rm_q.half_read_groups.iter_mut().for_each(Vec::clear);
                                }
                                let active_lists = [&cols, &dr, &dl];
                                let sampled_lists = [&cols_s, &dr_s, &dl_s];
                                let other_dirs = [
                                    Direction::Columns,
                                    Direction::DownRight,
                                    Direction::DownLeft,
                                ];
                                for ((&odir, &active_g), &sampled_g) in
                                    other_dirs.iter().zip(&active_lists).zip(&sampled_lists)
                                {
                                    let di = odir.index();
                                    for (gi, grp) in cached_all[di].chunks(BAND_ROWS).enumerate() {
                                        if !active_g[gi] {
                                            continue;
                                        }
                                        let skip_sampled_here = sampled_layout && !sampled_g[gi];
                                        let mut grp_has_cand = [false; N];
                                        for (i, &ln) in grp.iter().enumerate() {
                                            let li = gi * BAND_ROWS + i;
                                            if skip_sampled_here
                                                && is_sampled_line(odir, li, width, height)
                                            {
                                                continue;
                                            }
                                            let lane = match odir {
                                                Direction::Columns => &rm_q.col_lanes[li],
                                                Direction::DownRight => {
                                                    let d = if li < width {
                                                        height - 1 + li
                                                    } else {
                                                        height - 2 - (li - width)
                                                    };
                                                    &rm_q.dr_lanes[d]
                                                }
                                                Direction::DownLeft => &rm_q.dl_lanes[li],
                                                Direction::Rows => unreachable!(),
                                            };
                                            if (lane.ambig || lane.edges.len() + 1 >= min_edges)
                                                && lane.wide_probed() != 1
                                            {
                                                let o_longest =
                                                    ChainLimits::new(odir, band).longest;
                                                let ub_w = if lane.ambig {
                                                    ln.length
                                                } else {
                                                    strong_line_ub_edges_q(
                                                        &lane.edges,
                                                        least,
                                                        o_longest,
                                                        ln.length,
                                                    )
                                                };
                                                remaining_cand[wide] =
                                                    remaining_cand[wide].saturating_add(ub_w);
                                                grp_has_cand[wide] = true;
                                                if N == 2 {
                                                    let p_cand = if !lane.ambig
                                                        && lane.peer_idx == u32::MAX
                                                    {
                                                        lane.wide_probed() != 1
                                                    } else {
                                                        lane.peer_probed() != 1
                                                            && (lane.ambig
                                                                || rm_q.peer_pool
                                                                    [lane.peer_idx as usize]
                                                                    .edges
                                                                    .len()
                                                                    + 1
                                                                    >= min_edges)
                                                    };
                                                    if p_cand {
                                                        let ub_p = if lane.ambig {
                                                            ln.length
                                                        } else if lane.peer_idx == u32::MAX {
                                                            ub_w
                                                        } else {
                                                            strong_line_ub_edges_q(
                                                                &rm_q.peer_pool
                                                                    [lane.peer_idx as usize]
                                                                    .edges,
                                                                least,
                                                                o_longest,
                                                                ln.length,
                                                            )
                                                        };
                                                        remaining_cand[1 - wide] = remaining_cand
                                                            [1 - wide]
                                                            .saturating_add(ub_p);
                                                        grp_has_cand[1 - wide] = true;
                                                    }
                                                }
                                            }
                                        }
                                        for j in 0..N {
                                            if !finished[j]
                                                && !grp_has_cand[j]
                                                && let Some(co) = clean_out[j].as_mut()
                                            {
                                                co.full[di].set(gi);
                                            }
                                        }
                                    }
                                }
                            } else {
                                if !sampled_layout {
                                    if lane_limits.peer < lane_limits.dark {
                                        super::scan_fast::scan_cols_and_diags_row_major_fast::<true>(
                                            legacy_plane,
                                            width,
                                            height,
                                            lane_limits,
                                            block_ranges,
                                            block_cols,
                                            scan_cols,
                                            scan_right,
                                            scan_left,
                                            &cols,
                                            &dr,
                                            &dl,
                                            rm_fast,
                                        );
                                    } else {
                                        super::scan_fast::scan_cols_and_diags_row_major_fast::<false>(
                                            legacy_plane,
                                            width,
                                            height,
                                            lane_limits,
                                            block_ranges,
                                            block_cols,
                                            scan_cols,
                                            scan_right,
                                            scan_left,
                                            &cols,
                                            &dr,
                                            &dl,
                                            rm_fast,
                                        );
                                    }
                                }
                                // Sum remaining candidate pixels across Cols + DR + DL for sound early exit.
                                let n_col_even = width.div_ceil(2);
                                let n_diag_sampled =
                                    super::scan_fast::diag_slot_count(width + height - 1);
                                let active_lists = [&cols, &dr, &dl];
                                let sampled_lists = [&cols_s, &dr_s, &dl_s];
                                let other_dirs = [
                                    Direction::Columns,
                                    Direction::DownRight,
                                    Direction::DownLeft,
                                ];
                                for ((&odir, &active_g), &sampled_g) in
                                    other_dirs.iter().zip(&active_lists).zip(&sampled_lists)
                                {
                                    let di = odir.index();
                                    for (gi, grp) in cached_all[di].chunks(BAND_ROWS).enumerate() {
                                        if !active_g[gi] {
                                            continue;
                                        }
                                        let skip_sampled_here = sampled_layout && !sampled_g[gi];
                                        let mut grp_has_cand = [false; N];
                                        for (i, &ln) in grp.iter().enumerate() {
                                            let li = gi * BAND_ROWS + i;
                                            if skip_sampled_here
                                                && is_sampled_line(odir, li, width, height)
                                            {
                                                continue;
                                            }
                                            let lane = match odir {
                                                Direction::Columns => {
                                                    let s = if sampled_layout {
                                                        if (li & 1) == 0 {
                                                            li >> 1
                                                        } else {
                                                            n_col_even + (li >> 1)
                                                        }
                                                    } else {
                                                        li
                                                    };
                                                    &rm_fast.col_lanes[s]
                                                }
                                                Direction::DownRight => {
                                                    let d = if li < width {
                                                        height - 1 + li
                                                    } else {
                                                        height - 2 - (li - width)
                                                    };
                                                    let s = if sampled_layout {
                                                        if d % 3 == 2 {
                                                            n_diag_sampled + d / 3
                                                        } else {
                                                            super::scan_fast::diag_slot_count(d)
                                                        }
                                                    } else {
                                                        d
                                                    };
                                                    &rm_fast.dr_lanes[s]
                                                }
                                                Direction::DownLeft => {
                                                    let s = if sampled_layout {
                                                        if li % 3 == 2 {
                                                            n_diag_sampled + li / 3
                                                        } else {
                                                            super::scan_fast::diag_slot_count(li)
                                                        }
                                                    } else {
                                                        li
                                                    };
                                                    &rm_fast.dl_lanes[s]
                                                }
                                                Direction::Rows => unreachable!(),
                                            };
                                            if lane.edges.len() + 1 >= min_edges
                                                && lane.wide_probed != 1
                                            {
                                                let o_longest =
                                                    ChainLimits::new(odir, band).longest;
                                                let ub_w = strong_line_ub_edges_fast(
                                                    &lane.edges,
                                                    least,
                                                    o_longest,
                                                    ln.length,
                                                );
                                                remaining_cand[wide] =
                                                    remaining_cand[wide].saturating_add(ub_w);
                                                grp_has_cand[wide] = true;
                                                if N == 2 {
                                                    let p_cand = if lane.peer_idx == u32::MAX {
                                                        lane.wide_probed != 1
                                                    } else {
                                                        lane.peer_probed != 1
                                                            && rm_fast.peer_pool
                                                                [lane.peer_idx as usize]
                                                                .edges
                                                                .len()
                                                                + 1
                                                                >= min_edges
                                                    };
                                                    if p_cand {
                                                        let ub_p = if lane.peer_idx == u32::MAX {
                                                            ub_w
                                                        } else {
                                                            strong_line_ub_edges_fast(
                                                                &rm_fast.peer_pool
                                                                    [lane.peer_idx as usize]
                                                                    .edges,
                                                                least,
                                                                o_longest,
                                                                ln.length,
                                                            )
                                                        };
                                                        remaining_cand[1 - wide] = remaining_cand
                                                            [1 - wide]
                                                            .saturating_add(ub_p);
                                                        grp_has_cand[1 - wide] = true;
                                                    }
                                                }
                                            }
                                        }
                                        for j in 0..N {
                                            if !finished[j]
                                                && !grp_has_cand[j]
                                                && let Some(co) = clean_out[j].as_mut()
                                            {
                                                co.full[di].set(gi);
                                            }
                                        }
                                    }
                                }
                            }
                            for j in 0..N {
                                if !finished[j]
                                    && !results[j].any_row_plateau
                                    && remaining_cand[j] > 0
                                    && !exceeds(sum[j].saturating_add(remaining_cand[j]) as u64)
                                    && (!needs_empty_proof
                                        || sum[j] > 16384
                                        || edge_cache[j].strong.len() > 384)
                                {
                                    results[j].covered = sum[j];
                                    finished[j] = true;
                                    results[j].skipped_candidates = true;
                                }
                            }
                            if finished.iter().all(|&v| v) {
                                break 'scans;
                            }
                        }
                        three_dirs_scanned = true;
                        dr_active_groups = dr;
                        dl_active_groups = dl;
                        dr_sampled_groups = dr_s;
                        dl_sampled_groups = dl_s;
                        (Some(cols), Some(cols_s))
                    }
                } else {
                    (None, None)
                };

            for (group_index, group) in dir_lines.chunks(BAND_ROWS).enumerate() {
                if let Some(active) = active_dir_groups.as_deref() {
                    if !active[group_index] {
                        if usize::from(least) == LEAST_PAIRS
                            && !skip.is_some_and(|s| s.full[dir.index()][group_index])
                        {
                            for i in 0..group.len() {
                                let line_index = group_index * BAND_ROWS + i;
                                for bucket in &mut edge_cache[..N] {
                                    bucket.store(dir, line_index, &[]);
                                }
                            }
                        }
                        continue;
                    }
                } else {
                    if skip.is_some_and(|s| s.full[dir.index()][group_index]) {
                        continue;
                    }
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
                                    &cached_spans[dir.index()][group_index],
                                    block_ranges,
                                    block_cols,
                                    critical,
                                ),
                            })
                            .max()
                            .unwrap();
                        if ub < min_interior {
                            let was_plateau =
                                std::array::from_fn::<bool, N, _>(|j| results[j].any_row_plateau);
                            if dir == Direction::Rows && ub > 2 * LEAST_PAIRS {
                                for j in 0..N {
                                    if !results[j].any_row_plateau {
                                        results[j].any_row_plateau = group.iter().any(|line| {
                                            check_row_plateau(
                                                line.row,
                                                rules[j],
                                                &mut oracle_line_buf,
                                                &mut oracle_rgb_buf,
                                            )
                                        });
                                    }
                                }
                            }
                            for j in 0..N {
                                if !finished[j]
                                    && (dir != Direction::Rows
                                        || ub <= 2 * LEAST_PAIRS
                                        || (!was_plateau[j] && !results[j].any_row_plateau))
                                    && let Some(co) = clean_out[j].as_mut()
                                {
                                    co.full[dir.index()].set(group_index);
                                }
                            }
                            if ub + 1 < 2 * LEAST_PAIRS {
                                for i in 0..group.len() {
                                    let line_index = group_index * BAND_ROWS + i;
                                    for bucket in &mut edge_cache[..N] {
                                        bucket.store(dir, line_index, &[]);
                                    }
                                }
                            }
                            continue;
                        }
                    }
                }
                let row_major_group = active_dir_groups.is_some();
                let skip_sampled_group = row_major_group
                    && sampled_layout
                    && sampled_dir_groups
                        .as_deref()
                        .is_some_and(|sg| !sg[group_index]);
                let mut group_had_strong = [false; N];
                let mut row_group_had_five = false;
                let mut prev_had_five = false;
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
                            legacy_plane,
                            width,
                            dir,
                            group,
                            LaneLimits::new(a.0, a.1.max(b.1), a.1.min(b.1)),
                            min_edges,
                            None,
                            &mut lanes,
                        )
                    });
                if !row_major_group && dir != Direction::Rows && !vector {
                    gathered.resize(total, 0);
                    gather_group(dir, legacy_plane, width, group, &offsets, &mut gathered);
                }
                let mut previous: Option<&[u32]> = None;
                for (i, &line) in group.iter().enumerate() {
                    if skip_sampled_group
                        && is_sampled_line(dir, group_index * BAND_ROWS + i, width, height)
                    {
                        continue;
                    }
                    if row_major_group && rm_used_q {
                        let line_index = group_index * BAND_ROWS + i;
                        let slot_idx = match dir {
                            Direction::Columns | Direction::DownLeft => line_index,
                            Direction::DownRight => {
                                if line_index < width {
                                    height - 1 + line_index
                                } else {
                                    height - 2 - (line_index - width)
                                }
                            }
                            Direction::Rows => unreachable!(),
                        };
                        let (a, b) = lane_params.unwrap();
                        let wide = usize::from(b.1 > a.1);
                        let change_i = a.0.cast_signed();
                        let wide_dark_i = a.1.max(b.1).min(i32::MAX as u32).cast_signed();
                        let peer_dark_i = a.1.min(b.1).min(i32::MAX as u32).cast_signed();
                        let base = line.pixel(dir, width, 0);
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "dir index <= 3 and slot_idx <= MAX_Q_DIM * 2 fit in u8/u32"
                        )]
                        let (dir_u8, slot_u32) = (dir.index() as u8, slot_idx as u32);
                        let (
                            ambig,
                            edges_len,
                            peer_idx,
                            wide_probed,
                            peer_probed,
                            w_lo,
                            w_hi,
                            p_lo,
                            p_hi,
                        ) = match dir {
                            Direction::Columns => {
                                let l = &rm_q.col_lanes[slot_idx];
                                let (wl, wh, pl, ph) = l.final_bounds(
                                    rm_q.col_lo[slot_idx],
                                    rm_q.col_hi[slot_idx],
                                    &rm_q.peer_pool,
                                );
                                (
                                    l.ambig,
                                    l.edges.len(),
                                    l.peer_idx,
                                    l.wide_probed(),
                                    l.peer_probed(),
                                    wl,
                                    wh,
                                    pl,
                                    ph,
                                )
                            }
                            Direction::DownRight => {
                                let l = &rm_q.dr_lanes[slot_idx];
                                let (wl, wh, pl, ph) = l.final_bounds(
                                    rm_q.dr_lo[slot_idx],
                                    rm_q.dr_hi[slot_idx],
                                    &rm_q.peer_pool,
                                );
                                (
                                    l.ambig,
                                    l.edges.len(),
                                    l.peer_idx,
                                    l.wide_probed(),
                                    l.peer_probed(),
                                    wl,
                                    wh,
                                    pl,
                                    ph,
                                )
                            }
                            Direction::DownLeft => {
                                let l = &rm_q.dl_lanes[slot_idx];
                                let (wl, wh, pl, ph) = l.final_bounds(
                                    rm_q.dl_lo[slot_idx],
                                    rm_q.dl_hi[slot_idx],
                                    &rm_q.peer_pool,
                                );
                                (
                                    l.ambig,
                                    l.edges.len(),
                                    l.peer_idx,
                                    l.wide_probed(),
                                    l.peer_probed(),
                                    wl,
                                    wh,
                                    pl,
                                    ph,
                                )
                            }
                            Direction::Rows => unreachable!(),
                        };
                        let wide_exact_idx = if ambig && wide_probed == 2 {
                            rm_q.get_exact_idx(dir_u8, slot_u32, true)
                        } else {
                            u32::MAX
                        };
                        let peer_exact_idx = if ambig && peer_probed == 2 {
                            rm_q.get_exact_idx(dir_u8, slot_u32, false)
                        } else {
                            u32::MAX
                        };
                        if !ambig && edges_len + 1 < min_edges {
                            if edges_len + 1 < 2 * LEAST_PAIRS {
                                for bucket in &mut edge_cache[..N] {
                                    bucket.store(dir, line_index, &[]);
                                }
                            }
                            continue;
                        }
                        let ub_w = if ambig {
                            line.length
                        } else {
                            let w_edges: &[super::scan_q::EdgeQ] = match dir {
                                Direction::Columns => &rm_q.col_lanes[slot_idx].edges,
                                Direction::DownRight => &rm_q.dr_lanes[slot_idx].edges,
                                Direction::DownLeft => &rm_q.dl_lanes[slot_idx].edges,
                                Direction::Rows => unreachable!(),
                            };
                            strong_line_ub_edges_q(w_edges, least, limits.longest, line.length)
                        };
                        if wide_probed != 1 {
                            remaining_cand[wide] = remaining_cand[wide].saturating_sub(ub_w);
                        }
                        let agrees = !ambig && peer_idx == u32::MAX;
                        let peer_cand = N == 2
                            && (if agrees {
                                wide_probed != 1
                            } else {
                                peer_probed != 1
                                    && (ambig
                                        || rm_q.peer_pool[peer_idx as usize].edges.len() + 1
                                            >= min_edges)
                            });
                        if N == 2 && peer_cand {
                            let ub_p = if ambig {
                                line.length
                            } else if agrees {
                                ub_w
                            } else {
                                strong_line_ub_edges_q(
                                    &rm_q.peer_pool[peer_idx as usize].edges,
                                    least,
                                    limits.longest,
                                    line.length,
                                )
                            };
                            remaining_cand[1 - wide] =
                                remaining_cand[1 - wide].saturating_sub(ub_p);
                        }
                        let need_wide =
                            !finished[wide] || (N == 2 && !finished[1 - wide] && agrees);
                        let need_peer_fallback =
                            N == 2 && !finished[1 - wide] && !agrees && peer_cand;
                        for j in 0..N {
                            if !finished[j] {
                                runs[j].clear();
                                extent[j] = (usize::MAX, 0);
                            }
                        }
                        // `0` = no run, `1` = `exact_pool[idx]`, `2` = `exact_*_scratch`, `4` = already collected directly via `probe_and_collect_runs_q`!
                        let wide_src: u8 = if need_wide {
                            if wide_probed == 1 {
                                0
                            } else if wide_probed == 2 && wide_exact_idx != u32::MAX {
                                let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                                    base,
                                    stride,
                                    line.length,
                                    &mut oracle_line_buf,
                                    &mut oracle_rgb_buf,
                                );
                                super::scan_fast::finish_unrefined_fast(
                                    &mut rm_q.exact_pool[wide_exact_idx as usize],
                                    l_plane,
                                    l_base,
                                    l_stride,
                                );
                                1
                            } else if wide_probed == 0 && ambig {
                                let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                                    base,
                                    stride,
                                    line.length,
                                    &mut oracle_line_buf,
                                    &mut oracle_rgb_buf,
                                );
                                let eb = super::scan_q::rescan_line_exact_u32(
                                    l_plane,
                                    l_base,
                                    l_stride,
                                    line.length,
                                    change_i,
                                    wide_dark_i,
                                    &mut exact_w_scratch,
                                );
                                if super::scan_fast::probe_and_finish_fast(
                                    &mut exact_w_scratch,
                                    l_plane,
                                    l_base,
                                    l_stride,
                                    line.length,
                                    eb,
                                    limits,
                                    least,
                                ) {
                                    2
                                } else {
                                    0
                                }
                            } else {
                                let edges_q = match dir {
                                    Direction::Columns => &mut rm_q.col_lanes[slot_idx].edges,
                                    Direction::DownRight => &mut rm_q.dr_lanes[slot_idx].edges,
                                    Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx].edges,
                                    Direction::Rows => unreachable!(),
                                };
                                let primary = if finished[wide] { 1 - wide } else { wide };
                                let (has_run, _) = super::scan_q::probe_and_collect_runs_q(
                                    edges_q,
                                    view,
                                    base,
                                    stride,
                                    line.length,
                                    (w_lo, w_hi),
                                    limits,
                                    least,
                                    band,
                                    wide_probed == 2,
                                    &mut extent[primary],
                                    &mut runs[primary],
                                );
                                let pflag = if has_run { 2 } else { 1 };
                                match dir {
                                    Direction::Columns => {
                                        rm_q.col_lanes[slot_idx].set_wide_probed(pflag);
                                    }
                                    Direction::DownRight => {
                                        rm_q.dr_lanes[slot_idx].set_wide_probed(pflag);
                                    }
                                    Direction::DownLeft => {
                                        rm_q.dl_lanes[slot_idx].set_wide_probed(pflag);
                                    }
                                    Direction::Rows => unreachable!(),
                                }
                                if has_run {
                                    let edges_q = match dir {
                                        Direction::Columns => &mut rm_q.col_lanes[slot_idx].edges,
                                        Direction::DownRight => &mut rm_q.dr_lanes[slot_idx].edges,
                                        Direction::DownLeft => &mut rm_q.dl_lanes[slot_idx].edges,
                                        Direction::Rows => unreachable!(),
                                    };
                                    if N == 2 && agrees && !finished[wide] && !finished[1 - wide] {
                                        extent[1 - wide] = extent[wide];
                                        let (left, right) = runs.split_at_mut(1);
                                        if wide == 0 {
                                            right[0].extend_from_slice(&left[0]);
                                        } else {
                                            left[0].extend_from_slice(&right[0]);
                                        }
                                    }
                                    let need_cache = want_edge_cache
                                        && ((!finished[wide]
                                            && edge_cache[wide].strong.len() <= 384)
                                            || (N == 2
                                                && agrees
                                                && !finished[1 - wide]
                                                && edge_cache[1 - wide].strong.len() <= 384));
                                    if need_cache {
                                        super::scan_q::finish_unrefined_q(
                                            edges_q, view, base, stride,
                                        );
                                        if !finished[wide] {
                                            edge_cache[wide].store_q(dir, line_index, edges_q);
                                        }
                                        if N == 2 && agrees && !finished[1 - wide] {
                                            edge_cache[1 - wide].store_q(dir, line_index, edges_q);
                                        }
                                    }
                                    4
                                } else {
                                    0
                                }
                            }
                        } else {
                            0
                        };
                        let peer_src: u8 = if need_peer_fallback {
                            if peer_probed == 1 {
                                0
                            } else if peer_probed == 2 && peer_exact_idx != u32::MAX {
                                let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                                    base,
                                    stride,
                                    line.length,
                                    &mut oracle_line_buf,
                                    &mut oracle_rgb_buf,
                                );
                                super::scan_fast::finish_unrefined_fast(
                                    &mut rm_q.exact_pool[peer_exact_idx as usize],
                                    l_plane,
                                    l_base,
                                    l_stride,
                                );
                                1
                            } else if peer_probed == 0 && ambig {
                                let (l_plane, l_base, l_stride) = view.oracle.line_slice(
                                    base,
                                    stride,
                                    line.length,
                                    &mut oracle_line_buf,
                                    &mut oracle_rgb_buf,
                                );
                                let eb = super::scan_q::rescan_line_exact_u32(
                                    l_plane,
                                    l_base,
                                    l_stride,
                                    line.length,
                                    change_i,
                                    peer_dark_i,
                                    &mut exact_p_scratch,
                                );
                                if super::scan_fast::probe_and_finish_fast(
                                    &mut exact_p_scratch,
                                    l_plane,
                                    l_base,
                                    l_stride,
                                    line.length,
                                    eb,
                                    limits,
                                    least,
                                ) {
                                    2
                                } else {
                                    0
                                }
                            } else {
                                let edges_q = &mut rm_q.peer_pool[peer_idx as usize].edges;
                                let peer_j = 1 - wide;
                                let (has_run, _) = super::scan_q::probe_and_collect_runs_q(
                                    edges_q,
                                    view,
                                    base,
                                    stride,
                                    line.length,
                                    (p_lo, p_hi),
                                    limits,
                                    least,
                                    band,
                                    peer_probed == 2,
                                    &mut extent[peer_j],
                                    &mut runs[peer_j],
                                );
                                let pflag = if has_run { 2 } else { 1 };
                                match dir {
                                    Direction::Columns => {
                                        rm_q.col_lanes[slot_idx].set_peer_probed(pflag);
                                    }
                                    Direction::DownRight => {
                                        rm_q.dr_lanes[slot_idx].set_peer_probed(pflag);
                                    }
                                    Direction::DownLeft => {
                                        rm_q.dl_lanes[slot_idx].set_peer_probed(pflag);
                                    }
                                    Direction::Rows => unreachable!(),
                                }
                                if has_run {
                                    let edges_q = &mut rm_q.peer_pool[peer_idx as usize].edges;
                                    if want_edge_cache && edge_cache[peer_j].strong.len() <= 384 {
                                        super::scan_q::finish_unrefined_q(
                                            edges_q, view, base, stride,
                                        );
                                        edge_cache[peer_j].store_q(dir, line_index, edges_q);
                                    }
                                    4
                                } else {
                                    0
                                }
                            }
                        } else {
                            0
                        };
                        if wide_src == 0 && peer_src == 0 {
                            if usize::from(least) == LEAST_PAIRS {
                                if need_wide {
                                    if !finished[wide] {
                                        edge_cache[wide].store(dir, line_index, &[]);
                                    }
                                    if N == 2 && agrees && !finished[1 - wide] {
                                        edge_cache[1 - wide].store(dir, line_index, &[]);
                                    }
                                }
                                if N == 2 && !agrees && !finished[1 - wide] {
                                    edge_cache[1 - wide].store(dir, line_index, &[]);
                                }
                            }
                            continue;
                        }
                        if wide_src == 1 || wide_src == 2 || peer_src == 1 || peer_src == 2 {
                            for j in 0..N {
                                if finished[j] {
                                    continue;
                                }
                                let (src, is_wide_lane) = if j == wide || agrees {
                                    (wide_src, true)
                                } else {
                                    (peer_src, false)
                                };
                                match src {
                                    1 => {
                                        let exact = &rm_q.exact_pool[if is_wide_lane {
                                            wide_exact_idx
                                        } else {
                                            peer_exact_idx
                                        }
                                            as usize];
                                        edge_cache[j].store_fast(dir, line_index, exact);
                                        super::scan_fast::collect_runs_fast(
                                            exact,
                                            limits,
                                            least,
                                            band,
                                            &mut extent[j],
                                            &mut runs[j],
                                        );
                                    }
                                    2 => {
                                        let exact = if is_wide_lane {
                                            &exact_w_scratch
                                        } else {
                                            &exact_p_scratch
                                        };
                                        edge_cache[j].store_fast(dir, line_index, exact);
                                        super::scan_fast::collect_runs_fast(
                                            exact,
                                            limits,
                                            least,
                                            band,
                                            &mut extent[j],
                                            &mut runs[j],
                                        );
                                    }
                                    _ => {}
                                }
                            }
                        }
                    } else if row_major_group {
                        let line_index = group_index * BAND_ROWS + i;
                        let (lane, lane_lo, lane_hi) = match dir {
                            Direction::Columns => {
                                let s = if sampled_layout {
                                    if (line_index & 1) == 0 {
                                        line_index >> 1
                                    } else {
                                        width.div_ceil(2) + (line_index >> 1)
                                    }
                                } else {
                                    line_index
                                };
                                (
                                    &mut rm_fast.col_lanes[s],
                                    rm_fast.col_lo[s],
                                    rm_fast.col_hi[s],
                                )
                            }
                            Direction::DownRight => {
                                let d = if line_index < width {
                                    height - 1 + line_index
                                } else {
                                    height - 2 - (line_index - width)
                                };
                                let s = if sampled_layout {
                                    if d % 3 == 2 {
                                        super::scan_fast::diag_slot_count(width + height - 1)
                                            + d / 3
                                    } else {
                                        super::scan_fast::diag_slot_count(d)
                                    }
                                } else {
                                    d
                                };
                                (&mut rm_fast.dr_lanes[s], rm_fast.dr_lo[s], rm_fast.dr_hi[s])
                            }
                            Direction::DownLeft => {
                                let s = if sampled_layout {
                                    if line_index % 3 == 2 {
                                        super::scan_fast::diag_slot_count(width + height - 1)
                                            + line_index / 3
                                    } else {
                                        super::scan_fast::diag_slot_count(line_index)
                                    }
                                } else {
                                    line_index
                                };
                                (&mut rm_fast.dl_lanes[s], rm_fast.dl_lo[s], rm_fast.dl_hi[s])
                            }
                            Direction::Rows => unreachable!(),
                        };
                        let (a, b) = lane_params.unwrap();
                        let wide = usize::from(b.1 > a.1);
                        let base = line.pixel(dir, width, 0);
                        // Edge-count dominance theorem: the wide rule (larger dark cap) always has
                        // at least as many edges as the peer rule. If wide has < min_edges, neither
                        // rule can form a qualifying chain, so skip finish and fallback completely.
                        if lane.edges.len() + 1 < min_edges {
                            if lane.edges.len() + 1 < 2 * LEAST_PAIRS {
                                for bucket in &mut edge_cache[..N] {
                                    bucket.store(dir, line_index, &[]);
                                }
                            }
                            continue;
                        }
                        let ub_w = strong_line_ub_edges_fast(
                            &lane.edges,
                            least,
                            limits.longest,
                            line.length,
                        );
                        if lane.wide_probed != 1 {
                            remaining_cand[wide] = remaining_cand[wide].saturating_sub(ub_w);
                        }
                        let agrees = lane.peer_idx == u32::MAX;
                        let peer_cand = N == 2
                            && (if agrees {
                                lane.wide_probed != 1
                            } else {
                                lane.peer_probed != 1
                                    && rm_fast.peer_pool[lane.peer_idx as usize].edges.len() + 1
                                        >= min_edges
                            });
                        if N == 2 && peer_cand {
                            let ub_p = if agrees {
                                ub_w
                            } else {
                                strong_line_ub_edges_fast(
                                    &rm_fast.peer_pool[lane.peer_idx as usize].edges,
                                    least,
                                    limits.longest,
                                    line.length,
                                )
                            };
                            remaining_cand[1 - wide] =
                                remaining_cand[1 - wide].saturating_sub(ub_p);
                        }
                        let need_wide =
                            !finished[wide] || (N == 2 && !finished[1 - wide] && agrees);
                        let need_peer_fallback =
                            N == 2 && !finished[1 - wide] && !agrees && peer_cand;
                        let (w_lo, w_hi, p_lo, p_hi) =
                            lane.final_bounds(lane_lo, lane_hi, &rm_fast.peer_pool);
                        let wide_has_run = if need_wide {
                            if lane.wide_probed != 0 {
                                if lane.wide_probed == 2 {
                                    super::scan_fast::finish_unrefined_fast(
                                        &mut lane.edges,
                                        legacy_plane,
                                        base,
                                        stride,
                                    );
                                    true
                                } else {
                                    false
                                }
                            } else {
                                super::scan_fast::probe_and_finish_fast(
                                    &mut lane.edges,
                                    legacy_plane,
                                    base,
                                    stride,
                                    line.length,
                                    (w_lo, w_hi),
                                    limits,
                                    least,
                                )
                            }
                        } else {
                            false
                        };
                        let peer_has_run = if need_peer_fallback {
                            if lane.peer_probed != 0 {
                                if lane.peer_probed == 2 {
                                    super::scan_fast::finish_unrefined_fast(
                                        &mut rm_fast.peer_pool[lane.peer_idx as usize].edges,
                                        legacy_plane,
                                        base,
                                        stride,
                                    );
                                    true
                                } else {
                                    false
                                }
                            } else {
                                super::scan_fast::probe_and_finish_fast(
                                    &mut rm_fast.peer_pool[lane.peer_idx as usize].edges,
                                    legacy_plane,
                                    base,
                                    stride,
                                    line.length,
                                    (p_lo, p_hi),
                                    limits,
                                    least,
                                )
                            }
                        } else {
                            false
                        };
                        if !wide_has_run && !peer_has_run {
                            if usize::from(least) == LEAST_PAIRS {
                                if need_wide {
                                    if !finished[wide] {
                                        edge_cache[wide].store(dir, line_index, &[]);
                                    }
                                    if N == 2 && agrees && !finished[1 - wide] {
                                        edge_cache[1 - wide].store(dir, line_index, &[]);
                                    }
                                }
                                if N == 2 && !agrees && !finished[1 - wide] {
                                    edge_cache[1 - wide].store(dir, line_index, &[]);
                                }
                            }
                            continue;
                        }
                        for j in 0..N {
                            if finished[j] {
                                continue;
                            }
                            runs[j].clear();
                            extent[j] = (usize::MAX, 0);
                            let exact = if j == wide || agrees {
                                if !wide_has_run {
                                    continue;
                                }
                                &lane.edges
                            } else {
                                if !peer_has_run {
                                    continue;
                                }
                                &rm_fast.peer_pool[lane.peer_idx as usize].edges
                            };
                            edge_cache[j].store_fast(dir, line_index, exact);
                            super::scan_fast::collect_runs_fast(
                                exact,
                                limits,
                                least,
                                band,
                                &mut extent[j],
                                &mut runs[j],
                            );
                        }
                    } else if vector {
                        let (a, b) = lane_params.unwrap();
                        let wide = usize::from(b.1 > a.1);
                        for j in 0..N {
                            if finished[j] {
                                continue;
                            }
                            runs[j].clear();
                            extent[j] = (usize::MAX, 0);
                            let (exact, store_in_cache) = if j == wide || lanes[i].agrees {
                                (
                                    &lanes[i].edges,
                                    !lanes[i].edges.is_empty() || lanes[i].below_weak,
                                )
                            } else {
                                fallback.resize(line.length, 0);
                                let start = line.pixel(dir, width, 0);
                                for (at, v) in fallback.iter_mut().enumerate() {
                                    *v = legacy_plane[start + at * stride];
                                }
                                find_edges_with_min(&fallback, rules[j], min_edges, &mut edges);
                                (&edges, !edges.is_empty())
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
                        let row_direct_q = dir == Direction::Rows
                            && q_limits_opt.is_some()
                            && view.plane_q.is_some();
                        let input_opt: Option<&[u32]> = if row_direct_q {
                            None
                        } else if dir == Direction::Rows {
                            Some(&legacy_plane[line.row * width..(line.row + 1) * width])
                        } else {
                            Some(&gathered[offsets[i]..offsets[i] + line.length])
                        };
                        if input_opt.is_some() && previous == input_opt {
                            row_group_had_five |= prev_had_five;
                            let line_index = group_index * BAND_ROWS + i;
                            for bucket in &mut edge_cache[..N] {
                                let records = &mut bucket.spans[dir.index()];
                                records[line_index] = records[line_index - 1];
                            }
                        } else if let Some((a, b)) = lane_params {
                            let line_index = group_index * BAND_ROWS + i;
                            let wide = usize::from(b.1 > a.1);
                            let wide_dark = a.1.max(b.1);
                            let peer_dark = a.1.min(b.1);
                            let row_blocks = (dir == Direction::Rows)
                                .then(|| {
                                    block_ranges.map(|r| {
                                        let by = line.row / BAND_ROWS;
                                        &r[by * block_cols..(by + 1) * block_cols]
                                    })
                                })
                                .flatten();
                            for j in 0..N {
                                runs[j].clear();
                                extent[j] = (usize::MAX, 0);
                                row_line_strong[j] = 0;
                            }
                            let mut used_q_row = false;
                            if dir == Direction::Rows
                                && let Some(ql) = q_limits_opt
                            {
                                let row_base = line.row * width;
                                if (rows_full_scanned && rows_full_groups[group_index])
                                    || (rows_sampled_scanned
                                        && rows_sampled_groups[group_index]
                                        && (line.row & 1) == 0)
                                {
                                    let y = line.row;
                                    let (ambig, peer_idx, wide_probed, peer_probed) = {
                                        let l = &rm_q.row_lanes[y];
                                        (l.ambig, l.peer_idx, l.wide_probed(), l.peer_probed())
                                    };
                                    if !ambig {
                                        used_q_row = true;
                                        let agrees = peer_idx == u32::MAX;
                                        let (w_lo, w_hi, p_lo, p_hi) = rm_q.row_lanes[y]
                                            .final_bounds(
                                                rm_q.row_lo[y],
                                                rm_q.row_hi[y],
                                                &rm_q.peer_pool,
                                            );
                                        let edges_len = rm_q.row_lanes[y].edges.len();
                                        let raw_len = if wide_probed != 0 {
                                            edges_len.saturating_sub(1)
                                        } else {
                                            edges_len
                                        };
                                        let has_plateau_cand = if wide_probed == 0
                                            && rows_full_scanned
                                        {
                                            super::scan_q::finalize_row_plateau_cand_q(
                                                &mut rm_q.row_lanes[y],
                                                w_lo,
                                                w_hi,
                                            )
                                        } else {
                                            raw_len > 2 * LEAST_PAIRS + 1
                                                && rm_q.row_lanes[y].edges[..raw_len]
                                                    .windows(4)
                                                    .any(|w| {
                                                        w[0].extreme_q() == w[2].extreme_q()
                                                            && w[1].extreme_q() == w[3].extreme_q()
                                                    })
                                        };
                                        if has_plateau_cand {
                                            row_group_had_five = true;
                                            prev_had_five = true;
                                            let mut this_row_wide_hit = false;
                                            if !results[wide].any_row_plateau
                                                && check_row_plateau(
                                                    y,
                                                    rules[wide],
                                                    &mut oracle_line_buf,
                                                    &mut oracle_rgb_buf,
                                                )
                                            {
                                                results[wide].any_row_plateau = true;
                                                this_row_wide_hit = true;
                                            }
                                            if N == 2
                                                && !finished[1 - wide]
                                                && results[wide].any_row_plateau
                                                && !results[1 - wide].any_row_plateau
                                            {
                                                results[1 - wide].any_row_plateau =
                                                    if this_row_wide_hit && agrees {
                                                        true
                                                    } else {
                                                        check_row_plateau(
                                                            y,
                                                            rules[1 - wide],
                                                            &mut oracle_line_buf,
                                                            &mut oracle_rgb_buf,
                                                        )
                                                    };
                                            }
                                        } else {
                                            prev_had_five = false;
                                        }
                                        if raw_len + 1 >= min_edges {
                                            let need_wide = !finished[wide]
                                                || (N == 2 && agrees && !finished[1 - wide]);
                                            if need_wide && wide_probed != 1 {
                                                let primary =
                                                    if finished[wide] { 1 - wide } else { wide };
                                                let (has_run, px) =
                                                    super::scan_q::probe_and_collect_runs_q(
                                                        &mut rm_q.row_lanes[y].edges,
                                                        view,
                                                        row_base,
                                                        1,
                                                        width,
                                                        (w_lo, w_hi),
                                                        limits,
                                                        least,
                                                        band,
                                                        wide_probed == 2,
                                                        &mut extent[primary],
                                                        &mut runs[primary],
                                                    );
                                                rm_q.row_lanes[y].set_wide_probed(if has_run {
                                                    2
                                                } else {
                                                    1
                                                });
                                                if has_run {
                                                    row_line_strong[primary] = px;
                                                    if N == 2
                                                        && agrees
                                                        && !finished[wide]
                                                        && !finished[1 - wide]
                                                    {
                                                        extent[1 - wide] = extent[wide];
                                                        let (left, right) = runs.split_at_mut(1);
                                                        if wide == 0 {
                                                            right[0].extend_from_slice(&left[0]);
                                                        } else {
                                                            left[0].extend_from_slice(&right[0]);
                                                        }
                                                        row_line_strong[1 - wide] = px;
                                                    }
                                                    let need_cache = want_edge_cache
                                                        && ((!finished[wide]
                                                            && edge_cache[wide].strong.len()
                                                                <= 384)
                                                            || (N == 2
                                                                && agrees
                                                                && !finished[1 - wide]
                                                                && edge_cache[1 - wide]
                                                                    .strong
                                                                    .len()
                                                                    <= 384));
                                                    if need_cache {
                                                        super::scan_q::finish_unrefined_q(
                                                            &mut rm_q.row_lanes[y].edges,
                                                            view,
                                                            row_base,
                                                            1,
                                                        );
                                                        if !finished[wide] {
                                                            edge_cache[wide].store_q(
                                                                dir,
                                                                line_index,
                                                                &rm_q.row_lanes[y].edges,
                                                            );
                                                        }
                                                        if N == 2 && agrees && !finished[1 - wide] {
                                                            edge_cache[1 - wide].store_q(
                                                                dir,
                                                                line_index,
                                                                &rm_q.row_lanes[y].edges,
                                                            );
                                                        }
                                                    }
                                                } else if usize::from(least) == LEAST_PAIRS {
                                                    if !finished[wide] {
                                                        edge_cache[wide].store(
                                                            dir,
                                                            line_index,
                                                            &[],
                                                        );
                                                    }
                                                    if N == 2 && agrees && !finished[1 - wide] {
                                                        edge_cache[1 - wide].store(
                                                            dir,
                                                            line_index,
                                                            &[],
                                                        );
                                                    }
                                                }
                                            }
                                            if N == 2
                                                && !agrees
                                                && !finished[1 - wide]
                                                && peer_probed != 1
                                            {
                                                let peer_j = 1 - wide;
                                                let peer_edges =
                                                    &mut rm_q.peer_pool[peer_idx as usize].edges;
                                                let p_raw_len = if peer_probed != 0 {
                                                    peer_edges.len().saturating_sub(1)
                                                } else {
                                                    peer_edges.len()
                                                };
                                                if p_raw_len + 1 >= min_edges {
                                                    let (has_run, px) =
                                                        super::scan_q::probe_and_collect_runs_q(
                                                            peer_edges,
                                                            view,
                                                            row_base,
                                                            1,
                                                            width,
                                                            (p_lo, p_hi),
                                                            limits,
                                                            least,
                                                            band,
                                                            peer_probed == 2,
                                                            &mut extent[peer_j],
                                                            &mut runs[peer_j],
                                                        );
                                                    rm_q.row_lanes[y].set_peer_probed(if has_run {
                                                        2
                                                    } else {
                                                        1
                                                    });
                                                    if has_run {
                                                        row_line_strong[peer_j] = px;
                                                        if want_edge_cache
                                                            && edge_cache[peer_j].strong.len()
                                                                <= 384
                                                        {
                                                            let peer_edges = &mut rm_q.peer_pool
                                                                [peer_idx as usize]
                                                                .edges;
                                                            super::scan_q::finish_unrefined_q(
                                                                peer_edges, view, row_base, 1,
                                                            );
                                                            edge_cache[peer_j].store_q(
                                                                dir, line_index, peer_edges,
                                                            );
                                                        }
                                                    } else if usize::from(least) == LEAST_PAIRS {
                                                        edge_cache[peer_j].store(
                                                            dir,
                                                            line_index,
                                                            &[],
                                                        );
                                                    }
                                                } else if p_raw_len + 1 < 2 * LEAST_PAIRS {
                                                    edge_cache[peer_j].store(dir, line_index, &[]);
                                                }
                                            }
                                        } else if raw_len + 1 < 2 * LEAST_PAIRS {
                                            for bucket in &mut edge_cache[..N] {
                                                bucket.store(dir, line_index, &[]);
                                            }
                                        }
                                    }
                                } else {
                                    let (w_lo, w_hi, p_lo, p_hi, has_plateau_cand) =
                                        if N == 2 && peer_dark < wide_dark && !finished[1 - wide] {
                                            super::scan_q::scan_row_q::<true>(
                                                view,
                                                row_base,
                                                width,
                                                row_blocks,
                                                ql,
                                                &mut rm_q.row_lane,
                                                &mut rm_q.row_peer_pool,
                                            )
                                        } else {
                                            super::scan_q::scan_row_q::<false>(
                                                view,
                                                row_base,
                                                width,
                                                row_blocks,
                                                ql,
                                                &mut rm_q.row_lane,
                                                &mut rm_q.row_peer_pool,
                                            )
                                        };
                                    if !rm_q.row_lane.ambig {
                                        used_q_row = true;
                                        let agrees = rm_q.row_lane.peer_idx == u32::MAX;
                                        if has_plateau_cand {
                                            row_group_had_five = true;
                                            prev_had_five = true;
                                            if !results[wide].any_row_plateau {
                                                results[wide].any_row_plateau = check_row_plateau(
                                                    line.row,
                                                    rules[wide],
                                                    &mut oracle_line_buf,
                                                    &mut oracle_rgb_buf,
                                                );
                                            }
                                            if N == 2
                                                && !finished[1 - wide]
                                                && results[wide].any_row_plateau
                                                && !results[1 - wide].any_row_plateau
                                            {
                                                results[1 - wide].any_row_plateau = if agrees {
                                                    true
                                                } else {
                                                    check_row_plateau(
                                                        line.row,
                                                        rules[1 - wide],
                                                        &mut oracle_line_buf,
                                                        &mut oracle_rgb_buf,
                                                    )
                                                };
                                            }
                                        } else {
                                            prev_had_five = false;
                                        }
                                        if rm_q.row_lane.edges.len() + 1 >= min_edges {
                                            let need_wide = !finished[wide]
                                                || (N == 2 && agrees && !finished[1 - wide]);
                                            if need_wide {
                                                let primary =
                                                    if finished[wide] { 1 - wide } else { wide };
                                                let (has_run, px) =
                                                    super::scan_q::probe_and_collect_runs_q(
                                                        &mut rm_q.row_lane.edges,
                                                        view,
                                                        row_base,
                                                        1,
                                                        width,
                                                        (w_lo, w_hi),
                                                        limits,
                                                        least,
                                                        band,
                                                        false,
                                                        &mut extent[primary],
                                                        &mut runs[primary],
                                                    );
                                                if has_run {
                                                    row_line_strong[primary] = px;
                                                    if N == 2
                                                        && agrees
                                                        && !finished[wide]
                                                        && !finished[1 - wide]
                                                    {
                                                        extent[1 - wide] = extent[wide];
                                                        let (left, right) = runs.split_at_mut(1);
                                                        if wide == 0 {
                                                            right[0].extend_from_slice(&left[0]);
                                                        } else {
                                                            left[0].extend_from_slice(&right[0]);
                                                        }
                                                        row_line_strong[1 - wide] = px;
                                                    }
                                                    let need_cache = want_edge_cache
                                                        && ((!finished[wide]
                                                            && edge_cache[wide].strong.len()
                                                                <= 384)
                                                            || (N == 2
                                                                && agrees
                                                                && !finished[1 - wide]
                                                                && edge_cache[1 - wide]
                                                                    .strong
                                                                    .len()
                                                                    <= 384));
                                                    if need_cache {
                                                        super::scan_q::finish_unrefined_q(
                                                            &mut rm_q.row_lane.edges,
                                                            view,
                                                            row_base,
                                                            1,
                                                        );
                                                        if !finished[wide] {
                                                            edge_cache[wide].store_q(
                                                                dir,
                                                                line_index,
                                                                &rm_q.row_lane.edges,
                                                            );
                                                        }
                                                        if N == 2 && agrees && !finished[1 - wide] {
                                                            edge_cache[1 - wide].store_q(
                                                                dir,
                                                                line_index,
                                                                &rm_q.row_lane.edges,
                                                            );
                                                        }
                                                    }
                                                } else if usize::from(least) == LEAST_PAIRS {
                                                    if !finished[wide] {
                                                        edge_cache[wide].store(
                                                            dir,
                                                            line_index,
                                                            &[],
                                                        );
                                                    }
                                                    if N == 2 && agrees && !finished[1 - wide] {
                                                        edge_cache[1 - wide].store(
                                                            dir,
                                                            line_index,
                                                            &[],
                                                        );
                                                    }
                                                }
                                            }
                                            if N == 2 && !agrees && !finished[1 - wide] {
                                                let peer_j = 1 - wide;
                                                let peer_edges = &mut rm_q.row_peer_pool
                                                    [rm_q.row_lane.peer_idx as usize]
                                                    .edges;
                                                if peer_edges.len() + 1 >= min_edges {
                                                    let (has_run, px) =
                                                        super::scan_q::probe_and_collect_runs_q(
                                                            peer_edges,
                                                            view,
                                                            row_base,
                                                            1,
                                                            width,
                                                            (p_lo, p_hi),
                                                            limits,
                                                            least,
                                                            band,
                                                            false,
                                                            &mut extent[peer_j],
                                                            &mut runs[peer_j],
                                                        );
                                                    if has_run {
                                                        row_line_strong[peer_j] = px;
                                                        if want_edge_cache
                                                            && edge_cache[peer_j].strong.len()
                                                                <= 384
                                                        {
                                                            super::scan_q::finish_unrefined_q(
                                                                peer_edges, view, row_base, 1,
                                                            );
                                                            edge_cache[peer_j].store_q(
                                                                dir, line_index, peer_edges,
                                                            );
                                                        }
                                                    } else if usize::from(least) == LEAST_PAIRS {
                                                        edge_cache[peer_j].store(
                                                            dir,
                                                            line_index,
                                                            &[],
                                                        );
                                                    }
                                                } else if usize::from(least) == LEAST_PAIRS {
                                                    edge_cache[peer_j].store(dir, line_index, &[]);
                                                }
                                            }
                                        } else if rm_q.row_lane.edges.len() + 1 < 2 * LEAST_PAIRS {
                                            for bucket in &mut edge_cache[..N] {
                                                bucket.store(dir, line_index, &[]);
                                            }
                                        }
                                    }
                                }
                            }
                            if !used_q_row {
                                let input: &[u32] = match input_opt {
                                    Some(s) => s,
                                    None => view.oracle.row_slice(
                                        line.row,
                                        width,
                                        &mut oracle_line_buf,
                                        &mut oracle_rgb_buf,
                                    ),
                                };
                                let (_, five, agrees) = find_edges_absolute_raw(
                                    input, a.0, wide_dark, peer_dark, row_blocks, &mut edges,
                                );
                                if dir == Direction::Rows && five {
                                    row_group_had_five = true;
                                    prev_had_five = true;
                                    if !results[wide].any_row_plateau {
                                        results[wide].any_row_plateau =
                                            super::detector::plateau::has_possible_plateau_run(
                                                input,
                                                rules[wide],
                                            );
                                    }
                                    if N == 2
                                        && results[wide].any_row_plateau
                                        && !results[1 - wide].any_row_plateau
                                    {
                                        results[1 - wide].any_row_plateau = if agrees {
                                            true
                                        } else {
                                            super::detector::plateau::has_possible_plateau_run(
                                                input,
                                                rules[1 - wide],
                                            )
                                        };
                                    }
                                } else {
                                    prev_had_five = false;
                                }
                                // Edge-count dominance: if wide has < min_edges, peer cannot have >= min_edges.
                                if edges.len() + 1 >= min_edges {
                                    let need_wide = !finished[wide]
                                        || (N == 2 && agrees && !finished[1 - wide]);
                                    if need_wide
                                        && Lane::probe_and_finish_edges(
                                            &mut edges,
                                            input,
                                            0,
                                            1,
                                            input.len(),
                                            None,
                                            a.0,
                                            wide_dark,
                                            limits,
                                            least,
                                        )
                                    {
                                        for j in 0..N {
                                            if finished[j] || (j != wide && !agrees) {
                                                continue;
                                            }
                                            edge_cache[j].store(dir, line_index, &edges);
                                            let mut prev_se = 0_usize;
                                            regular_runs(&edges, limits, |start, end, cut| {
                                                if let Some(chain) =
                                                    in_band(&edges, start, end, cut, limits)
                                                    && chain.pairs >= least
                                                {
                                                    let range = (edges[start].at, edges[end].at);
                                                    extent[j].0 = extent[j].0.min(range.0);
                                                    extent[j].1 = extent[j].1.max(range.1);
                                                    row_line_strong[j] += range
                                                        .1
                                                        .saturating_sub(prev_se.max(range.0));
                                                    prev_se = prev_se.max(range.1);
                                                    if fine_unit * (u64::from(chain.period) + 1)
                                                        > band.finest
                                                    {
                                                        runs[j].push(range);
                                                    }
                                                }
                                            });
                                        }
                                    } else if need_wide && usize::from(least) == LEAST_PAIRS {
                                        if !finished[wide] {
                                            edge_cache[wide].store(dir, line_index, &[]);
                                        }
                                        if N == 2 && agrees && !finished[1 - wide] {
                                            edge_cache[1 - wide].store(dir, line_index, &[]);
                                        }
                                    }
                                    if N == 2 && !agrees && !finished[1 - wide] {
                                        let peer_idx = 1 - wide;
                                        let _ = find_edges_absolute_raw(
                                            input,
                                            a.0,
                                            peer_dark,
                                            u32::MAX,
                                            row_blocks,
                                            &mut edges,
                                        );
                                        if Lane::probe_and_finish_edges(
                                            &mut edges,
                                            input,
                                            0,
                                            1,
                                            input.len(),
                                            None,
                                            a.0,
                                            peer_dark,
                                            limits,
                                            least,
                                        ) {
                                            edge_cache[peer_idx].store(dir, line_index, &edges);
                                            let mut prev_se = 0_usize;
                                            regular_runs(&edges, limits, |start, end, cut| {
                                                if let Some(chain) =
                                                    in_band(&edges, start, end, cut, limits)
                                                    && chain.pairs >= least
                                                {
                                                    let range = (edges[start].at, edges[end].at);
                                                    extent[peer_idx].0 =
                                                        extent[peer_idx].0.min(range.0);
                                                    extent[peer_idx].1 =
                                                        extent[peer_idx].1.max(range.1);
                                                    row_line_strong[peer_idx] += range
                                                        .1
                                                        .saturating_sub(prev_se.max(range.0));
                                                    prev_se = prev_se.max(range.1);
                                                    if fine_unit * (u64::from(chain.period) + 1)
                                                        > band.finest
                                                    {
                                                        runs[peer_idx].push(range);
                                                    }
                                                }
                                            });
                                        } else if usize::from(least) == LEAST_PAIRS {
                                            edge_cache[peer_idx].store(dir, line_index, &[]);
                                        }
                                    }
                                } else if edges.len() + 1 < 2 * LEAST_PAIRS {
                                    for bucket in &mut edge_cache[..N] {
                                        bucket.store(dir, line_index, &[]);
                                    }
                                }
                            }
                            previous = input_opt;
                        } else {
                            let input = input_opt.expect("legacy input slice");
                            let mut shared = None;
                            prev_had_five = false;
                            for j in 0..N {
                                if finished[j] {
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
                                        input, critical, min_edges, row_blocks, &mut edges,
                                    );
                                    if j + 1 < N
                                        && !critical.can_disagree_within(
                                            rules[j + 1],
                                            cutoff,
                                            line_max,
                                        )
                                    {
                                        shared = Some(five);
                                    }
                                    five
                                };
                                if dir == Direction::Rows && five {
                                    row_group_had_five = true;
                                    prev_had_five = true;
                                    if !results[j].any_row_plateau {
                                        results[j].any_row_plateau =
                                            super::detector::plateau::has_possible_plateau_run(
                                                input, critical,
                                            );
                                    }
                                }

                                if !edges.is_empty() {
                                    edge_cache[j].store(dir, group_index * BAND_ROWS + i, &edges);
                                }
                                if edges.len() >= min_edges {
                                    regular_runs(&edges, limits, |start, end, cut| {
                                        if let Some(chain) =
                                            in_band(&edges, start, end, cut, limits)
                                            && chain.pairs >= least
                                        {
                                            let range = (edges[start].at, edges[end].at);
                                            extent[j].0 = extent[j].0.min(range.0);
                                            extent[j].1 = extent[j].1.max(range.1);
                                            if fine_unit * (u64::from(chain.period) + 1)
                                                > band.finest
                                            {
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
                        if extent[j].0 < extent[j].1 {
                            group_had_strong[j] = true;
                            if dir == Direction::Rows {
                                row_strong_px[j] =
                                    row_strong_px[j].saturating_add(row_line_strong[j]);
                            }
                            if edge_cache[j].strong.len() <= 384 {
                                edge_cache[j]
                                    .strong
                                    .push((dir, group_index * BAND_ROWS + i));
                            }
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
                            sum[j] =
                                sum[j].saturating_add(to.saturating_sub(previous_end.max(from)));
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
                                    mark_bit_range(
                                        active_cols,
                                        line.column + from,
                                        line.column + to,
                                    );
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
                                    marks.resize(plane_len.div_ceil(64), 0);
                                    for (r_dir, r_line_idx, r_from, r_to) in
                                        deferred_runs[j].drain(..)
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
                                                let (word, bit) =
                                                    (pixel / 64, 1_u64 << (pixel % 64));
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
                    if !finished[j]
                        && !group_had_strong[j]
                        && (dir != Direction::Rows
                            || !row_group_had_five
                            || !results[j].any_row_plateau)
                        && let Some(co) = clean_out[j].as_mut()
                    {
                        co.full[dir.index()].set(group_index);
                    }
                    if !finished[j] && bitmap_active[j] && exceeds(results[j].covered as u64) {
                        finished[j] = true;
                        if dir == Direction::Rows {
                            results[j].any_row_plateau = true;
                        }
                    }
                    if row_major_group
                        && !finished[j]
                        && !results[j].any_row_plateau
                        && remaining_cand[j] > 0
                        && !exceeds(sum[j].saturating_add(remaining_cand[j]) as u64)
                        && (!needs_empty_proof
                            || sum[j] > 16384
                            || edge_cache[j].strong.len() > 384)
                    {
                        results[j].covered = sum[j];
                        finished[j] = true;
                        results[j].skipped_candidates = true;
                    }
                }
                if finished.iter().all(|&v| v) {
                    break 'scans;
                }
            }
        }
    }
    // When the sum never exceeded the area cap, the bitmap was never needed; report `sum`
    // (0 iff exact union is 0, and <= limit so `!exceeds(covered)` matches exact union).
    for j in 0..N {
        if !bitmap_active[j] && !finished[j] {
            results[j].covered = sum[j];
        }
        if !finished[j] && !possible_overlap[j] {
            results[j].covered = 0;
        }
    }
    let mut sums = sum.into_iter();
    let mut unref = unrefined.into_iter();
    let bounds = results.map(|bound| {
        let s = sums.next().unwrap();
        let u = unref.next().unwrap();
        (bound, u || exceeds(s as u64))
    });
    (bounds, clean_out)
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
pub(super) struct Line {
    pub(super) column: usize,
    pub(super) row: usize,
    pub(super) length: usize,
}

impl Line {
    /// The index in the frame of the sample `at` steps from the line's first pixel.
    pub(super) fn pixel(self, direction: Direction, width: usize, at: usize) -> usize {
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
    /// Luminance of joined dot rows, allocated only for a matching lattice.
    pub(super) dot_rows: Vec<u32>,
    /// The plane the motion window of the detector that scans writes its new tracks into.
    pub(super) tracks: super::motion::SpareTracks,
    /// Cached per-direction scan lines for [`covered_pixels_bounded`].
    pub(super) bound_lines: Option<BoundLines>,
    /// Reusable luminance buffer for pre-trial / async reference witnessing.
    pub(crate) witness_lum: Vec<u32>,
    /// Reusable 16×16 block-range buffer for pre-trial / async reference witnessing.
    pub(crate) witness_blocks: Vec<(u32, u32)>,
    /// Reusable fallback pre-scan scratch for pre-trial / async reference witnessing.
    pub(super) witness_scratch: Option<Box<super::detector::PreScanScratch>>,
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
            let start = self.starts[index];
            let mut pixel = line.pixel(self.direction, width, from) - band_base;
            for &sample in &staged[start + from..start + to] {
                if sample != ChainSample::default() {
                    if !cleared {
                        of_band.fill(ChainSample::default());
                        cleared = true;
                    }
                    of_band[pixel] = sample;
                }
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
                let start = self.starts[index];
                let mut pixel = line.pixel(self.direction, width, from) - band_base;
                for &sample in &staged[start + from..start + to] {
                    if sample != ChainSample::default() {
                        if !cleared {
                            of_band.fill(ChainSample::default());
                            cleared = true;
                        }
                        of_band[pixel] = sample;
                    }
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

    #[cfg(test)]
    pub(super) fn detailed<'a>(
        &'a mut self,
        luminance: &[u32],
        critical: CriticalDifference,
        band: &Band,
        bands: &Bands,
        staged: &'a mut Vec<ChainSample>,
        reuse_min: Option<u32>,
    ) -> Detailed<'a> {
        self.detailed_with_small(luminance, critical, band, bands, staged, reuse_min, None)
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "scans rows and three staged directions in parallel and builds band halo buckets"
    )]
    pub(super) fn detailed_with_small<'a>(
        &'a mut self,
        luminance: &[u32],
        critical: CriticalDifference,
        band: &Band,
        bands: &Bands,
        staged: &'a mut Vec<ChainSample>,
        reuse_min: Option<u32>,
        small_hint: Option<bool>,
    ) -> Detailed<'a> {
        // The two absolute rules can disagree only when the darker sample
        // reaches the cutoff and the brighter exceeds it by the least change.
        // Keep every group that has no such bright sample in its lines.
        let width = self.width;
        let height = luminance.len() / width;
        let mut small = small_hint;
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
        let jobs: Vec<_> = self
            .lines
            .iter_mut()
            .zip([&mut *staged, right, left])
            .collect();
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
            target.resize(luminance.len(), ChainSample::default());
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
        let build_halo1 = num_bands <= 128;
        let per_dir: Vec<_> = bands.run(self.lines.iter().collect(), |lines| {
            let edged: Vec<usize> = lines
                .spans
                .iter()
                .enumerate()
                .filter_map(|(i, &(lo, hi))| (lo < hi).then_some(i))
                .collect();
            let buckets = build_halo1.then(|| {
                let mut counts = vec![0_usize; num_bands];
                let masks = &lines.band_masks;
                for &idx in &edged {
                    let [m0, m1] = masks[idx];
                    let mut w0 = m0 | (m0 << 1) | (m0 >> 1) | (m1 << 63);
                    while w0 != 0 {
                        let b = w0.trailing_zeros() as usize;
                        w0 &= w0 - 1;
                        if b < num_bands {
                            counts[b] += 1;
                        }
                    }
                    let mut w1 = m1 | (m1 << 1) | (m1 >> 1) | (m0 >> 63);
                    while w1 != 0 {
                        let b = 64 + w1.trailing_zeros() as usize;
                        w1 &= w1 - 1;
                        if b < num_bands {
                            counts[b] += 1;
                        }
                    }
                }
                let mut buckets: Vec<Vec<usize>> =
                    counts.into_iter().map(Vec::with_capacity).collect();
                for &idx in &edged {
                    let [m0, m1] = masks[idx];
                    let mut w0 = m0 | (m0 << 1) | (m0 >> 1) | (m1 << 63);
                    while w0 != 0 {
                        let b = w0.trailing_zeros() as usize;
                        w0 &= w0 - 1;
                        if b < num_bands {
                            buckets[b].push(idx);
                        }
                    }
                    let mut w1 = m1 | (m1 << 1) | (m1 >> 1) | (m0 >> 63);
                    while w1 != 0 {
                        let b = 64 + w1.trailing_zeros() as usize;
                        w1 &= w1 - 1;
                        if b < num_bands {
                            buckets[b].push(idx);
                        }
                    }
                }
                buckets
            });
            (edged, buckets)
        });
        let mut iter = per_dir.into_iter();
        let (e0, b0) = iter.next().expect("3 line directions");
        let (e1, b1) = iter.next().expect("3 line directions");
        let (e2, b2) = iter.next().expect("3 line directions");
        let edged = [e0, e1, e2];
        let halo1_bands = if let (Some(b0), Some(b1), Some(b2)) = (b0, b1, b2) {
            Some([b0, b1, b2])
        } else {
            None
        };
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
    #[expect(
        clippy::too_many_arguments,
        reason = "band geometry, empty-skip flag and reusable per-direction scratch"
    )]
    pub(super) fn read<'a>(
        &'a self,
        width: usize,
        band: usize,
        halo: usize,
        first: usize,
        end: usize,
        allow_empty_skip: bool,
        temp: &'a mut [Vec<ChainSample>; 3],
    ) -> ([&'a [ChainSample]; 4], [bool; 4]) {
        let len = (end - first) * width;
        let mut wrote = [false; 3];
        if halo <= BAND_ROWS
            && let Some(buckets) = self.halo1_bands.as_ref()
        {
            for (i, of_band) in temp.iter_mut().enumerate() {
                if allow_empty_skip && buckets[i][band].is_empty() {
                    continue;
                }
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
        if !allow_empty_skip {
            for (i, of_band) in temp.iter_mut().enumerate() {
                if !wrote[i] {
                    of_band.fill(ChainSample::default());
                }
            }
        }
        let rows = &self.rows[first * width..end * width];
        let rows_any = !self.rows_empty && rows.iter().any(|s| s.pairs != 0);
        (
            [
                rows,
                if !allow_empty_skip || wrote[0] {
                    &temp[0]
                } else {
                    &[]
                },
                if !allow_empty_skip || wrote[1] {
                    &temp[1]
                } else {
                    &[]
                },
                if !allow_empty_skip || wrote[2] {
                    &temp[2]
                } else {
                    &[]
                },
            ],
            [rows_any, wrote[0], wrote[1], wrote[2]],
        )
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
                            compact_period(c.period) | (u16::from(edges[i].rising) << 14) | 32768,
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
                                samples[k - from] = ChainSample::new(
                                    c.pairs,
                                    u8::from(edges[at].rising),
                                    0,
                                    0,
                                    c.period,
                                );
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

impl BoundLines {
    pub(super) fn rm_q(&self) -> &super::scan_q::FastRowMajorQ {
        &self.rm_q
    }

    pub(super) fn rm_q_mut(&mut self) -> &mut super::scan_q::FastRowMajorQ {
        &mut self.rm_q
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
    use crate::rule_set::{Comparison, CriticalDifference, MichelsonContrast};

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
                        shared.read(width, 0, height, 0, height, false, &mut one),
                        independent.read(width, 0, height, 0, height, false, &mut two),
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

                    let ([result], _) = covered_union(
                        crate::pattern::scan_q::PlaneView::exact(&pixels),
                        w,
                        [CRITICAL],
                        None,
                        &band,
                        least,
                        Some(&bounds),
                        true,
                        false,
                        None,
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
    #[expect(
        clippy::too_many_lines,
        reason = "verifies compact peer reuse against full maps across tile boundaries"
    )]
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
            let _ = super::covered_union(
                crate::pattern::scan_q::PlaneView::exact(&plane),
                width,
                threshold,
                Some(cd(160)),
                &band,
                6,
                Some(&blocks),
                true,
                false,
                None,
                &mut lines,
                &mut Default::default(),
                &mut cache,
                &|n| n > 0,
            );
            let mut lines = lines.unwrap();
            let (mut prior, mut compact) = (None, super::CompactPlanes::default());
            // Force a cache miss too. Every missing edge list needs its own scan.
            cache[1].spans[Direction::Rows.index()][31] = None;
            let mut dirty = vec![false; tiles.count()];
            let mut fine_mask = Vec::new();
            for (i, &critical) in threshold.iter().enumerate() {
                let reuse = (i == 1).then_some((&cache[0], dirty.as_mut_slice()));
                let any_fine = super::compact_planes(
                    &mut compact,
                    width,
                    crate::pattern::scan_q::PlaneView::exact(&plane),
                    critical,
                    &band,
                    &cache[i],
                    &mut lines,
                    6,
                    rule.checkerboards_exempt,
                    reuse,
                    None,
                    None,
                    Some(&mut fine_mask),
                    false,
                    None,
                );
                let (dropped, mapped, packed) = if !any_fine && i == 0 {
                    (crate::pattern::Dropped::default(), 0, Vec::new())
                } else {
                    frame_map::compact_presence(
                        &compact,
                        tiles,
                        width,
                        rule,
                        &mut prior,
                        if i == 0 { &[] } else { &dirty },
                        if i == 0 { Some(&fine_mask) } else { None },
                        i == 0,
                    )
                };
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

    /// A critical difference that equal luminances would reach if they counted as a change: an
    /// inclusive contrast at every darker state, black included.
    const fn inclusive_contrast(numerator: u32, denominator: u32) -> CriticalDifference {
        CriticalDifference {
            least_change_cd_m2: 1,
            darker_state_below_cd_m2: Some(0),
            bright_state_contrast: Some(MichelsonContrast {
                numerator,
                denominator,
                comparison: Comparison::OrMore,
            }),
        }
    }

    /// The least change of 0 cd/m2, which equal luminances differ by.
    const NO_LEAST_CHANGE: CriticalDifference = CriticalDifference {
        least_change_cd_m2: 0,
        darker_state_below_cd_m2: None,
        bright_state_contrast: None,
    };

    #[test]
    fn a_uniform_line_has_no_edge_under_a_limit_that_equal_luminances_meet() {
        let mut edges = Vec::new();
        for critical in [
            inclusive_contrast(1, 1),
            inclusive_contrast(1, 17),
            inclusive_contrast(0, 1),
            NO_LEAST_CHANGE,
        ] {
            for level in [0, 1, cd(200)] {
                for samples in [vec![level; 3], vec![level; 40]] {
                    find_edges(&samples, critical, &mut edges);
                    assert_eq!(edges, [] as [Edge; 0], "{critical:?} at {level}");
                }
            }
        }
    }

    #[test]
    fn a_line_that_changes_keeps_its_edges_under_an_inclusive_contrast_of_one() {
        let mut edges = Vec::new();
        // Only black against light has a contrast of 1.
        find_edges(
            &[0, 0, cd(200), cd(200), 0, 0],
            inclusive_contrast(1, 1),
            &mut edges,
        );
        let senses: Vec<(usize, bool)> = edges.iter().map(|edge| (edge.at, edge.rising)).collect();
        assert_eq!(senses, [(0, false), (2, true), (4, false), (6, true)]);
        find_edges(
            &[cd(200), cd(200), 0, 0, 1, 1],
            inclusive_contrast(1, 1),
            &mut edges,
        );
        let senses: Vec<(usize, bool)> = edges.iter().map(|edge| (edge.at, edge.rising)).collect();
        assert_eq!(senses, [(0, true), (2, false), (4, true), (6, false)]);
        find_edges(&[1, cd(200), 1], inclusive_contrast(1, 1), &mut edges);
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
        assert_eq!(six[40].period(), 20 * 16);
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
        let whole = chains(&line(60, 60))[400].period();
        for (first, last, pairs) in [(15, 15, 8), (14, 14, 7), (1, 1, 7), (1, 60, 7), (15, 1, 7)] {
            let chains = chains(&line(first, last));
            let end = 100 + first + 6 * 120 + 60 + last;
            assert_eq!(chains[100].pairs, pairs, "first {first}, last {last}");
            assert_eq!(chains[100].to_start, 0, "first {first}, last {last}");
            assert_eq!(chains[end - 1].pairs, pairs, "first {first}, last {last}");
            assert_eq!(chains[end - 1].to_end, 0, "first {first}, last {last}");
            if first == 1 {
                assert_eq!(chains[100].period(), whole, "last {last}");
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

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "randomized 12,000-line fuzz test covering 6 distinct luminance profile families"
    )]
    fn strong_line_ub_span_fuzz_never_underestimates_exact_strong_pixels() {
        use super::{
            ChainLimits, Direction, Lane, LaneLimits, strong_chain_span_bounds,
            strong_line_ub_span, write_chains,
        };
        use crate::pattern::Band;
        use crate::viewing_condition::ViewingCondition;

        let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next_u64 = || -> u64 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let mut next_mod = |bound: usize| -> usize {
            usize::try_from(next_u64() % u64::try_from(bound).unwrap()).unwrap()
        };

        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let base_limits = ChainLimits::new(Direction::Rows, &band);
        let lane_limits = LaneLimits::new(cd(20), cd(160), cd(160));
        let mut scanner = Lane::default();
        let mut tighter_count = 0_usize;
        let mut strong_hit_cases = 0_usize;

        for case in 0..12_000_usize {
            let len = 32 + next_mod(480);
            let least = [2_u8, 5, 6, 8][case % 4];
            let longest = [8_usize, 16, 24, 48, base_limits.longest][(case / 4) % 5];
            let limits = ChainLimits {
                longest,
                ..base_limits
            };

            let mut samples = vec![cd(10); len];
            match case % 6 {
                0 => {
                    // Localized stripe cluster inside a wide flat line (with optional ramps).
                    let cluster_len = (16 + next_mod(80)).min(len);
                    let offset = next_mod(len - cluster_len + 1);
                    let half = 1 + next_mod(8);
                    let ramp = next_mod(3);
                    for (i, slot) in samples[offset..offset + cluster_len].iter_mut().enumerate() {
                        let phase = i % (2 * half);
                        *slot = if phase < half {
                            if ramp > 0 && phase == 0 {
                                cd(100)
                            } else {
                                cd(200)
                            }
                        } else if ramp > 0 && phase == half {
                            cd(100)
                        } else {
                            cd(10)
                        };
                    }
                }
                1 => {
                    // Pure random high-contrast noise.
                    for v in &mut samples {
                        *v = cd(u32::try_from(next_mod(220)).unwrap());
                    }
                }
                2 => {
                    // Boundary-touching stripes at start or end with gradual ramps.
                    let at_start = next_mod(2) == 0;
                    let half = 1 + next_mod(12);
                    let count = (12 + next_mod(20)) * half;
                    let start = if at_start {
                        0
                    } else {
                        len.saturating_sub(count)
                    };
                    let stop = len.min(start + count);
                    for (idx, slot) in samples[start..stop].iter_mut().enumerate() {
                        let phase = idx % (2 * half);
                        let level = if phase < half {
                            10 + u32::try_from((phase + 1) * 190 / half).unwrap()
                        } else {
                            200 - u32::try_from(((phase - half) + 1) * 190 / half).unwrap()
                        };
                        *slot = cd(level);
                    }
                }
                3 => {
                    // Two separated clusters with stray outlier edges.
                    for _ in 0..2 {
                        let offset = next_mod(len);
                        let span = (10 + next_mod(40)).min(len - offset);
                        let half = 1 + next_mod(5);
                        for (i, slot) in samples[offset..offset + span].iter_mut().enumerate() {
                            *slot = if (i / half).is_multiple_of(2) {
                                cd(190)
                            } else {
                                cd(5)
                            };
                        }
                    }
                }
                4 => {
                    // Long monotonic ramps into and out of a short burst (maximizes edge refinement shift!).
                    let mid_start = (len / 4).max(4);
                    let mid_end = (len * 3 / 4).min(len.saturating_sub(4));
                    for (i, v) in samples.iter_mut().enumerate().take(mid_start) {
                        *v = cd(10 + u32::try_from(i * 180 / mid_start).unwrap());
                    }
                    let half = 1 + next_mod(6);
                    for (i, v) in samples.iter_mut().enumerate().take(mid_end).skip(mid_start) {
                        *v = if ((i - mid_start) / half).is_multiple_of(2) {
                            cd(190)
                        } else {
                            cd(10)
                        };
                    }
                    let tail = (len - mid_end).max(1);
                    for (i, slot) in samples[mid_end..].iter_mut().enumerate() {
                        *slot = cd(190 - u32::try_from(i * 180 / tail).unwrap());
                    }
                }
                _ => {
                    // Mixed random steps + localized regular burst.
                    for v in &mut samples {
                        if next_mod(11) == 0 {
                            *v = cd(u32::try_from(next_mod(210)).unwrap());
                        }
                    }
                    let offset = next_mod(len);
                    let half = 1 + next_mod(7);
                    let count = (2 * usize::from(least) + 4) * half;
                    let stop = len.min(offset + count);
                    for (idx, slot) in samples[offset..stop].iter_mut().enumerate() {
                        *slot = if (idx / half).is_multiple_of(2) {
                            cd(205)
                        } else {
                            cd(15)
                        };
                    }
                }
            }

            scanner.reset();
            let first = samples[0].cast_signed();
            let (mut lo, mut hi) = (first, first);
            for (i, &v) in samples.iter().enumerate().skip(1) {
                scanner.take(i, v.cast_signed(), &mut lo, &mut hi, lane_limits);
            }
            let raw_m = scanner.edges.len();
            let raw_bounds = if raw_m >= 3 {
                Some([
                    scanner.edges[1].at,
                    scanner.edges[2].at,
                    scanner.edges[raw_m - 2].at,
                    scanner.edges[raw_m - 1].at,
                ])
            } else {
                None
            };
            let raw_ub =
                strong_line_ub_span(raw_m, least, longest, len, raw_bounds.unwrap_or([0; 4]));
            if raw_bounds.is_some() && raw_m >= 2 * usize::from(least) - 1 {
                let step = (2 * usize::from(least) - 3).max(1);
                let max_runs = 1 + (raw_m - (2 * usize::from(least) - 1)) / step;
                let old_ub = len.min(usize::midpoint(raw_m, max_runs).saturating_mul(longest));
                if raw_ub < old_ub {
                    tighter_count += 1;
                }
            }

            let min_edges = 2 * usize::from(least);
            scanner.finish(&samples, 0, 1, len, lo, hi, min_edges);
            let mut out = vec![ChainSample::default(); len];
            if scanner.edges.len() >= min_edges {
                write_chains(&scanner.edges, limits, &mut out);
            }
            let exact_strong: usize = out.iter().filter(|s| s.pairs >= least).count();
            if exact_strong > 0 {
                strong_hit_cases += 1;
            }
            assert!(
                exact_strong <= raw_ub,
                "case {case}: exact_strong={exact_strong} > raw_ub={raw_ub} (len={len}, m={raw_m}, least={least}, longest={longest})"
            );
            if exact_strong > 0
                && let Some(ends) = raw_bounds
            {
                let (lo_at, hi_at) =
                    strong_chain_span_bounds(ends[0], ends[1], ends[2], ends[3], longest, len);
                for (x, s) in out.iter().enumerate() {
                    if s.pairs >= least {
                        assert!(
                            (lo_at..hi_at).contains(&x),
                            "case {case}: strong px x={x} outside raw [{lo_at}, {hi_at})"
                        );
                    }
                }
            }
            // Also check post-refinement bounds (`scanner.edges` after `finish`, stripping sentinel).
            let ref_m = scanner.edges.len().saturating_sub(1);
            if ref_m >= 3 && scanner.edges.last().is_some_and(|e| e.at == len) {
                let ref_ub = strong_line_ub_span(
                    ref_m,
                    least,
                    longest,
                    len,
                    [
                        scanner.edges[1].at,
                        scanner.edges[2].at,
                        scanner.edges[ref_m - 2].at,
                        scanner.edges[ref_m - 1].at,
                    ],
                );
                assert!(
                    exact_strong <= ref_ub,
                    "case {case}: exact_strong={exact_strong} > ref_ub={ref_ub}"
                );
            }
        }
        assert!(
            strong_hit_cases > 500,
            "fuzz generated too few strong hits: {strong_hit_cases}"
        );
        assert!(
            tighter_count > 500,
            "span clipping should tighten many localized cases: {tighter_count}"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "24-frame sequential dirty-band and coherent-pruning equivalence test across Stage 0 and Stage 1"
    )]
    fn compact_dirty_band_clear_and_coherent_pruning_match_full_compact() {
        use crate::pattern::{
            Band,
            frame_map::{self, MapRule, Tiles},
        };
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (128_usize, 128_usize);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let tiles = Tiles::new(band.tile, width, height);
        let rule = MapRule {
            strong_pairs: 6,
            finest: band.finest,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        let threshold = [
            CriticalDifference {
                least_change_cd_m2: 20,
                darker_state_below_cd_m2: Some(160),
                bright_state_contrast: None,
            },
            CriticalDifference {
                least_change_cd_m2: 20,
                darker_state_below_cd_m2: None,
                bright_state_contrast: None,
            },
        ];
        // Limit set so small patterns stay under limit (triggering pruning) while dense ones exceed.
        let limit_px = (width * height / 4) as u64;
        let exceeds = |n: u64| n > limit_px;

        let mut lines_pruned = super::BoundLines::new(width, height);
        let mut lines_full = super::BoundLines::new(width, height);
        let mut compact_pruned = super::CompactPlanes::default();
        let mut compact_full = super::CompactPlanes::default();
        let mut fine_pruned = Vec::new();
        let mut fine_full = Vec::new();

        for frame_idx in 0..24_usize {
            let direct_all = (frame_idx & 1) == 1;
            let plane: Vec<u32> = (0..width * height)
                .map(|p| {
                    let x = p % width;
                    let y = p / width;
                    match frame_idx % 8 {
                        0 => {
                            // Top-band horizontal stripes only (incoherent if broken every row).
                            if y < 24 && (x / 3).is_multiple_of(2) {
                                if y.is_multiple_of(2) { cd(200) } else { cd(10) }
                            } else {
                                cd(20)
                            }
                        }
                        1 => {
                            // Bottom-band coherent stripes + checkerboard patch.
                            let bright = y >= 96
                                && if x < 64 {
                                    (x / 4).is_multiple_of(2)
                                } else {
                                    ((x / 4) ^ (y / 4)).is_multiple_of(2)
                                };
                            if bright { cd(210) } else { cd(15) }
                        }
                        2 => {
                            // Small checkerboard + isolated incoherent stripes (well under limit).
                            if (32..64).contains(&y) && (32..64).contains(&x) {
                                if ((x / 3) ^ (y / 3)).is_multiple_of(2) {
                                    cd(220)
                                } else {
                                    cd(10)
                                }
                            } else if y == 80 && (x / 3).is_multiple_of(2) {
                                cd(220)
                            } else {
                                cd(20)
                            }
                        }
                        3 => {
                            // Dense frame exceeding limit (must keep exact `dropped.two_directional`!).
                            if ((x / 3) ^ (y / 3)).is_multiple_of(2) {
                                cd(215)
                            } else {
                                cd(15)
                            }
                        }
                        4 => {
                            // Bright region diverging between threshold[0] (dark<160) and threshold[1] (no dark cap).
                            if y < 64 && (x / 4).is_multiple_of(2) {
                                cd(210)
                            } else if y < 64 {
                                cd(180)
                            } else if ((x + y) / 4).is_multiple_of(2) && x < 48 {
                                cd(200)
                            } else {
                                cd(10)
                            }
                        }
                        5 => {
                            // Pure flat frame (verifies dirty-band clear leaves ZERO stale pixels!).
                            cd(50)
                        }
                        6 => {
                            // Diagonal stripes in middle bands + edge-adjacent incoherent neighbor.
                            let bright = ((40..76).contains(&y)
                                && (24..88).contains(&x)
                                && ((x + y) / 3).is_multiple_of(2))
                                || ((76..84).contains(&y)
                                    && (24..88).contains(&x)
                                    && (x / 2).is_multiple_of(2)
                                    && y.is_multiple_of(2));
                            if bright { cd(210) } else { cd(10) }
                        }
                        _ => {
                            // Coherent vertical stripes on right half + incoherent noise on left.
                            if x >= 80 && (y / 4).is_multiple_of(2) {
                                cd(205)
                            } else if x < 48 && ((x * 7 + y * 13) % 5 == 0) {
                                cd(200)
                            } else {
                                cd(10)
                            }
                        }
                    }
                })
                .collect();

            let mut cache_p: [super::EdgeCache; 2] = Default::default();
            let mut cache_f: [super::EdgeCache; 2] = Default::default();
            cache_p[0].reset(&lines_pruned);
            cache_p[1].reset(&lines_pruned);
            cache_f[0].reset(&lines_full);
            cache_f[1].reset(&lines_full);
            lines_pruned.invalidate_rm_q();
            lines_full.invalidate_rm_q();

            let mut prior_p = None;
            let mut prior_f = None;
            let mut dirty_p = vec![false; tiles.count()];
            let mut dirty_f = vec![false; tiles.count()];

            for (stage, &crit) in threshold.iter().enumerate() {
                let reuse_p = (stage == 1 && prior_p.is_some())
                    .then_some((&cache_p[0], dirty_p.as_mut_slice()));
                let reuse_f = (stage == 1 && prior_f.is_some())
                    .then_some((&cache_f[0], dirty_f.as_mut_slice()));

                let any_p = super::compact_planes(
                    &mut compact_pruned,
                    width,
                    crate::pattern::scan_q::PlaneView::exact(&plane),
                    crit,
                    &band,
                    &cache_p[stage],
                    &mut lines_pruned,
                    6,
                    true,
                    reuse_p,
                    None,
                    None,
                    Some(&mut fine_pruned),
                    direct_all,
                    Some(&exceeds),
                );
                let any_f = super::compact_planes(
                    &mut compact_full,
                    width,
                    crate::pattern::scan_q::PlaneView::exact(&plane),
                    crit,
                    &band,
                    &cache_f[stage],
                    &mut lines_full,
                    6,
                    true,
                    reuse_f,
                    None,
                    None,
                    Some(&mut fine_full),
                    direct_all,
                    None,
                );
                assert_eq!(any_p, any_f, "frame {frame_idx} stage {stage} any_fine");

                let no_prior_p = stage == 0 || prior_p.is_none();
                let (drop_p, map_p, pres_p) = if stage == 0 && !any_p {
                    (crate::pattern::Dropped::default(), 0, Vec::new())
                } else {
                    frame_map::compact_presence(
                        &compact_pruned,
                        tiles,
                        width,
                        rule,
                        &mut prior_p,
                        if no_prior_p { &[] } else { &dirty_p },
                        if no_prior_p { Some(&fine_pruned) } else { None },
                        stage == 0,
                    )
                };
                let no_prior_f = stage == 0 || prior_f.is_none();
                let (drop_f, map_f, pres_f) = if stage == 0 && !any_f {
                    (crate::pattern::Dropped::default(), 0, Vec::new())
                } else {
                    frame_map::compact_presence(
                        &compact_full,
                        tiles,
                        width,
                        rule,
                        &mut prior_f,
                        if no_prior_f { &[] } else { &dirty_f },
                        if no_prior_f { Some(&fine_full) } else { None },
                        stage == 0,
                    )
                };

                assert_eq!(map_p, map_f, "frame {frame_idx} stage {stage} mapped");
                assert_eq!(pres_p, pres_f, "frame {frame_idx} stage {stage} presence");
                assert_eq!(
                    drop_p.either, drop_f.either,
                    "frame {frame_idx} stage {stage} dropped.either"
                );
                assert_eq!(
                    drop_p.incoherent, drop_f.incoherent,
                    "frame {frame_idx} stage {stage} dropped.incoherent"
                );
                if exceeds(drop_f.either) {
                    assert_eq!(
                        drop_p.two_directional, drop_f.two_directional,
                        "frame {frame_idx} stage {stage} dropped.two_directional when exceeds(either)"
                    );
                }
            }
        }
    }

    fn compute_block_ranges(plane: &[u32], width: usize, height: usize) -> Vec<(u32, u32)> {
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
        for y in 0..height {
            let by = y / BAND_ROWS;
            for x in 0..width {
                let bx = x / BAND_ROWS;
                let v = plane[y * width + x];
                let slot = &mut ranges[by * block_cols + bx];
                slot.0 = slot.0.min(v);
                slot.1 = slot.1.max(v);
            }
        }
        ranges
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive adversarial and randomized differential verification of #3A regularity-span block-envelope skip"
    )]
    fn regularity_span_block_envelope_never_underestimates_adversarial_and_random() {
        use super::Chains;
        use crate::bands::Bands;
        use crate::pattern::Band;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let crit_wide = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_160 = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };

        let dims: [(usize, usize); 4] = [(192, 108), (113, 89), (160, 120), (64, 64)];
        let mut rng = 0x5eed_cafe_1234_5678_u64;
        let mut next_u64 = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        for (width, height) in dims {
            let band = Band::new(
                ViewingCondition::Default,
                u32::try_from(width).unwrap(),
                u32::try_from(height).unwrap(),
            );
            let lines = super::BoundLines::new(width, height);
            let block_cols = width.div_ceil(BAND_ROWS);
            let bands = Bands::new(width);
            let mut chains = Chains::new(width, height);
            let mut samples = Vec::new();

            // Build adversarial frames + randomized frames.
            let mut frames: Vec<(&'static str, Vec<u32>)> = Vec::new();

            // 1. 1-block isolated stripes (interior, corners, edges).
            for &(bx0, by0, label) in &[
                (0usize, 0usize, "corner_tl"),
                (width.saturating_sub(16), 0, "corner_tr"),
                (0, height.saturating_sub(16), "corner_bl"),
                (
                    width.saturating_sub(16),
                    height.saturating_sub(16),
                    "corner_br",
                ),
                (width / 2, height / 2, "interior_1blk"),
            ] {
                let mut plane = vec![cd(50); width * height];
                for y in by0..(by0 + 16).min(height) {
                    for x in bx0..(bx0 + 16).min(width) {
                        if (x - bx0) % 2 == 0 {
                            plane[y * width + x] = cd(120);
                        } else {
                            plane[y * width + x] = cd(10);
                        }
                    }
                }
                frames.push((label, plane));
            }

            // 2. Soft-shoulder `move_to_the_middle` adversarial pull-back in clean prefix + suffix:
            // `samples[0] = 0`, `samples[1..p_L] = 19.99 cd/m^2` (no edge in prefix!), then stripes!
            {
                let mut plane = vec![cd(20) - 1; width * height];
                let p_l = 32.min(width / 2);
                let p_r = (p_l + 32).min(width);
                for y in 16..32.min(height) {
                    plane[y * width] = 0;
                    for x in p_l..p_r {
                        plane[y * width + x] = if (x - p_l) % 3 == 0 { cd(25) } else { 0 };
                    }
                    if width > 1 {
                        plane[y * width + width - 1] = 0;
                    }
                }
                frames.push(("soft_shoulder_pullback", plane));
            }

            // 3. Diagonal DR & DL stripes at multiple phases & offsets including corners.
            for phase in 0..4 {
                let mut plane = vec![cd(40); width * height];
                let r0 = (phase * 11).min(height.saturating_sub(24));
                let c0 = (phase * 13).min(width.saturating_sub(24));
                for y in r0..(r0 + 28).min(height) {
                    for x in c0..(c0 + 28).min(width) {
                        let pat = if phase % 2 == 0 {
                            (x + y + phase) % 4 < 2
                        } else {
                            (x + height - y + phase) % 4 < 2
                        };
                        plane[y * width + x] = if pat { cd(130) } else { cd(15) };
                    }
                }
                frames.push(("diag_patch", plane));
            }

            // 4. Checkerboard + plateau + bright (>160) with tiny dark patch (<160).
            {
                let mut plane = vec![cd(180); width * height];
                // Bright stripes across top half (>160 cd/m^2 -> active for wide, inactive for 160).
                for y in 0..(height / 2) {
                    for x in 0..width {
                        plane[y * width + x] = if (x / 2) % 2 == 0 { cd(240) } else { cd(175) };
                    }
                }
                // Tiny dark patch in bottom-right (<160 cd/m^2).
                for y in height.saturating_sub(20)..height {
                    for x in width.saturating_sub(20)..width {
                        plane[y * width + x] = if (x ^ y) % 2 == 0 { cd(100) } else { cd(10) };
                    }
                }
                frames.push(("bright_with_tiny_dark", plane));
            }
            {
                // Plateau rows (flat alternating 0 / 200 every 2px on 2 adjacent rows -> coherent!).
                let mut plane = vec![cd(50); width * height];
                let plat_y = (height / 3).min(height - 2);
                for y in plat_y..=plat_y + 1 {
                    for x in 0..width {
                        plane[y * width + x] = if (x / 2) % 2 == 0 { cd(200) } else { 0 };
                    }
                }
                frames.push(("plateau_row", plane));
            }
            {
                // Localized 2D plateau cross (row plateau + col plateau crossing in a small patch
                // that stays under the 25% area limit so #3A skips AND MUST detect the cross!).
                let mut plane = vec![cd(50); width * height];
                let r0 = (height / 4).min(height.saturating_sub(24));
                let c0 = (width / 4).min(width.saturating_sub(24));
                let r1 = (r0 + 24).min(height);
                let c1 = (c0 + 24).min(width);
                for y in r0..r1 {
                    for x in c0..c1 {
                        plane[y * width + x] = if ((x - c0) / 2).is_multiple_of(2)
                            ^ ((y - r0) / 2).is_multiple_of(2)
                        {
                            cd(200)
                        } else {
                            0
                        };
                    }
                }
                frames.push(("plateau_cross", plane));
            }

            // 5. Randomized multi-direction localized patches & soft ramps.
            for _ in 0..20 {
                let bg = cd((next_u64() % 180) as u32);
                let mut plane = vec![bg; width * height];
                let patches = 1 + (next_u64() % 4) as usize;
                for _ in 0..patches {
                    let pw = 8 + usize::try_from(next_u64() % (width / 2).max(1) as u64).unwrap();
                    let ph = 8 + usize::try_from(next_u64() % (height / 2).max(1) as u64).unwrap();
                    let x0 = usize::try_from(next_u64() % (width - pw + 1).max(1) as u64).unwrap();
                    let y0 = usize::try_from(next_u64() % (height - ph + 1).max(1) as u64).unwrap();
                    let period = 1 + usize::try_from(next_u64() % 5).unwrap();
                    let mode = next_u64() % 5;
                    let lo = cd((next_u64() % 180) as u32);
                    let hi = lo.saturating_add(cd(25 + (next_u64() % 60) as u32));
                    for y in y0..(y0 + ph).min(height) {
                        for x in x0..(x0 + pw).min(width) {
                            let lit = match mode {
                                0 => ((x - x0) / period).is_multiple_of(2),
                                1 => ((y - y0) / period).is_multiple_of(2),
                                2 => ((x + y) / period).is_multiple_of(2),
                                3 => ((x + height - y) / period).is_multiple_of(2),
                                _ => (next_u64() & 1) == 0,
                            };
                            plane[y * width + x] = if lit { hi } else { lo };
                        }
                    }
                }
                frames.push(("random_patch", plane));
            }

            for (label, plane) in &frames {
                let block_ranges = compute_block_ranges(plane, width, height);
                let limit = (width * height / 4) as u64;
                let exceeds = |c: u64| c > limit;
                for &least in &[4_u8, 5_u8, 6_u8] {
                    for &crit in &[crit_wide, crit_160] {
                        let (union_px, union_mask, _ub_rows, full_col_plat) =
                            super::regularity_span_block_union(
                                &block_ranges,
                                width,
                                height,
                                crit,
                                &band,
                                least,
                                &lines.all,
                                &lines.spans,
                                None,
                                None,
                                &|_| false,
                            );
                        assert_eq!(
                            union_px,
                            union_mask.area_px(width, height, block_cols),
                            "incremental marked_px mismatch for {label} {width}x{height} least={least}"
                        );
                        let (early_px, early_mask, _early_ub, early_col_plat) =
                            super::regularity_span_block_union(
                                &block_ranges,
                                width,
                                height,
                                crit,
                                &band,
                                least,
                                &lines.all,
                                &lines.spans,
                                None,
                                None,
                                &exceeds,
                            );
                        if exceeds(union_px) {
                            assert_eq!(
                                early_px,
                                u64::MAX,
                                "early exit must abort when exceeds(union_px) for {label} {width}x{height}"
                            );
                        } else {
                            assert_eq!(
                                early_px, union_px,
                                "early exit must match full union_px when !exceeds for {label} {width}x{height}"
                            );
                            assert_eq!(early_mask.as_slice(), union_mask.as_slice());
                            assert_eq!(early_col_plat, full_col_plat);
                        }
                        // Compute exact ground-truth strong-chain union pixel-by-pixel across all 4 dirs.
                        let mut exact_covered = vec![false; width * height];
                        for dir in DIRECTIONS {
                            chains.scan(dir, plane, crit, &band, &bands, &mut samples);
                            for (idx, s) in chains.samples.iter().enumerate() {
                                if s.pairs >= least {
                                    exact_covered[idx] = true;
                                    let by = (idx / width) / BAND_ROWS;
                                    let bx = (idx % width) / BAND_ROWS;
                                    let bidx = by * block_cols + bx;
                                    let marked = (union_mask.as_slice()[bidx >> 6]
                                        & (1_u64 << (bidx & 63)))
                                        != 0;
                                    assert!(
                                        marked,
                                        "FALSE NEGATIVE: {label} {width}x{height} least={least} dir={dir:?} pixel=({}, {}) NOT in union_mask!",
                                        idx % width,
                                        idx / width,
                                    );
                                }
                            }
                        }
                        let exact_count = exact_covered.iter().filter(|&&b| b).count() as u64;
                        assert!(
                            union_px >= exact_count,
                            "FALSE NEGATIVE area: {label} {width}x{height} least={least}: union_px={union_px} < exact={exact_count}"
                        );

                        // Also test full `covered_union` with `#3A` enabled (`allow_sampled = false`)
                        // vs unskipped (`block_ranges = None`), AND `allow_sampled = true`.
                        for allow_sampled in [false, true] {
                            let mut lines_fast = None;
                            let mut lines_ref = None;
                            let mut marks_fast = [Vec::new(), Vec::new()];
                            let mut marks_ref = [Vec::new(), Vec::new()];
                            let mut cache_fast: [super::EdgeCache; 2] = Default::default();
                            let mut cache_ref: [super::EdgeCache; 2] = Default::default();
                            let ([res_3a], _) = super::covered_union(
                                crate::pattern::scan_q::PlaneView::exact(plane),
                                width,
                                [crit],
                                None,
                                &band,
                                least,
                                Some(&block_ranges),
                                false,
                                allow_sampled,
                                None,
                                &mut lines_fast,
                                &mut marks_fast,
                                &mut cache_fast,
                                &exceeds,
                            );
                            let ([res_ref], _) = super::covered_union(
                                crate::pattern::scan_q::PlaneView::exact(plane),
                                width,
                                [crit],
                                None,
                                &band,
                                least,
                                None,
                                false,
                                false,
                                None,
                                &mut lines_ref,
                                &mut marks_ref,
                                &mut cache_ref,
                                &exceeds,
                            );
                            if !exceeds(res_3a.0.covered as u64) {
                                if !allow_sampled {
                                    assert!(
                                        !exceeds(exact_count)
                                            || res_3a.0.covered as u64 >= exact_count,
                                        "{label} {width}x{height} least={least}: covered_union skipped with {} < exact {exact_count}",
                                        res_3a.0.covered
                                    );
                                }
                                let block_rows = height.div_ceil(BAND_ROWS);
                                let ref_possible_cross = res_ref.0.any_row_plateau
                                    && exact_count > 0
                                    && (0..block_cols).any(|bx| {
                                        let c0 = bx * BAND_ROWS;
                                        let c1 = (c0 + BAND_ROWS).min(width);
                                        let any_col = (c0..c1).any(|c| {
                                            (res_ref.0.active_cols[c / 64] & (1_u64 << (c % 64)))
                                                != 0
                                        });
                                        any_col
                                            && super::block_col_edge_ub(
                                                &block_ranges,
                                                height,
                                                block_cols,
                                                block_rows,
                                                bx,
                                                crit,
                                            ) > 2 * super::LEAST_PAIRS
                                    })
                                    && (0..height).any(|r| {
                                        (res_ref.0.active_rows[r / 64] & (1_u64 << (r % 64))) != 0
                                            && super::super::detector::plateau::has_possible_plateau_run(
                                                &plane[r * width..(r + 1) * width],
                                                crit,
                                            )
                                    });
                                if ref_possible_cross {
                                    assert!(
                                        res_3a.0.any_row_plateau,
                                        "{label} {width}x{height} least={least} sampled={allow_sampled}: missed active plateau cross on skip!"
                                    );
                                    for (w_idx, &ref_w) in res_ref.0.active_rows.iter().enumerate()
                                    {
                                        assert_eq!(
                                            ref_w & res_3a.0.active_rows[w_idx],
                                            ref_w,
                                            "{label} {width}x{height}: active_rows on #3A skip missing ref row!"
                                        );
                                    }
                                    for (w_idx, &ref_w) in res_ref.0.active_cols.iter().enumerate()
                                    {
                                        assert_eq!(
                                            ref_w & res_3a.0.active_cols[w_idx],
                                            ref_w,
                                            "{label} {width}x{height}: active_cols on #3A skip missing ref col!"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test comparing tile-run diagonal deposit against exact scalar pixel loop"
    )]
    fn deposit_sampled_run_tile_run_matches_scalar_bit_for_bit() {
        #[expect(
            clippy::too_many_arguments,
            reason = "reference scalar pixel deposit matching deposit_sampled_run_into_tiles"
        )]
        fn scalar_deposit(
            ub: &mut [u16],
            di: usize,
            ln: super::Line,
            slot: usize,
            from: usize,
            to: usize,
            side: usize,
            tile_cols: usize,
            height: usize,
        ) {
            match di {
                2 => {
                    let d_mod3 = slot % 3;
                    for offset in from..to {
                        let x = ln.column + offset;
                        let y = ln.row + offset;
                        let tx = x / side;
                        let ty = y / side;
                        let t = ty * tile_cols + tx;
                        ub[t] = ub[t].saturating_add(1);
                        if d_mod3 == 1 {
                            if x > 0 && y + 1 < height {
                                let wt = ((y + 1) / side) * tile_cols + (x - 1) / side;
                                ub[wt] = ub[wt].saturating_add(1);
                            }
                        } else if !x.is_multiple_of(side) && !(y + 1).is_multiple_of(side) {
                            ub[t] = ub[t].saturating_add(1);
                        } else {
                            if x > 0 {
                                let wt1 = ty * tile_cols + (x - 1) / side;
                                ub[wt1] = ub[wt1].saturating_add(1);
                            }
                            if y + 1 < height {
                                let wt2 = ((y + 1) / side) * tile_cols + tx;
                                ub[wt2] = ub[wt2].saturating_add(1);
                            }
                        }
                    }
                }
                3 => {
                    let d_mod3 = slot % 3;
                    for offset in from..to {
                        let x = ln.column - offset;
                        let y = ln.row + offset;
                        let tx = x / side;
                        let ty = y / side;
                        let t = ty * tile_cols + tx;
                        ub[t] = ub[t].saturating_add(1);
                        if d_mod3 == 1 {
                            if x > 0 && y > 0 {
                                let wt = ((y - 1) / side) * tile_cols + (x - 1) / side;
                                ub[wt] = ub[wt].saturating_add(1);
                            }
                        } else if !x.is_multiple_of(side) && !y.is_multiple_of(side) {
                            ub[t] = ub[t].saturating_add(1);
                        } else {
                            if x > 0 {
                                let wt1 = ty * tile_cols + (x - 1) / side;
                                ub[wt1] = ub[wt1].saturating_add(1);
                            }
                            if y > 0 {
                                let wt2 = ((y - 1) / side) * tile_cols + tx;
                                ub[wt2] = ub[wt2].saturating_add(1);
                            }
                        }
                    }
                }
                _ => unreachable!(),
            }
        }

        for &(width, height) in &[(113usize, 89usize), (128, 108), (64, 64)] {
            let bl = super::BoundLines::new(width, height);
            for side in [15usize, 16, 32] {
                let tile_cols = width.div_ceil(side);
                let tile_rows = height.div_ceil(side);
                let tile_count = tile_cols * tile_rows;
                for di in [2usize, 3] {
                    let mut fast = vec![0_u16; tile_count];
                    let mut expected = vec![0_u16; tile_count];
                    for (li, &ln) in bl.all[di].iter().enumerate() {
                        let slot = if di == 2 {
                            if li < width {
                                height - 1 + li
                            } else {
                                height - 2 - (li - width)
                            }
                        } else {
                            li
                        };
                        if slot % 3 == 2 || ln.length < 2 {
                            continue;
                        }
                        let from = li % (ln.length / 2).max(1);
                        let to = ln.length - (li % 3).min(ln.length - from);
                        super::deposit_sampled_run_into_tiles(
                            &mut fast, di, ln, slot, from, to, side, tile_cols, height,
                        );
                        scalar_deposit(
                            &mut expected,
                            di,
                            ln,
                            slot,
                            from,
                            to,
                            side,
                            tile_cols,
                            height,
                        );
                    }
                    assert_eq!(
                        fast, expected,
                        "tile-run DR/DL deposit mismatch for {width}x{height} side={side} di={di}"
                    );
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test of #3B pre-probe tile-capped coherence bound against exact frame_map mapped count"
    )]
    fn pre_probe_tile_bound_never_underestimates_mapped() {
        use super::Chains;
        use crate::bands::Bands;
        use crate::pattern::{
            Band,
            frame_map::{self, MapPixel, MapRule, Tiles},
        };
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let width: usize = 160;
        let height: usize = 120;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let tiles = Tiles::new(band.tile, width, height);
        let crit = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let bands = Bands::new(width);
        let mut rng = 0x1357_9bdf_2468_ace0_u64;
        let mut next_u64 = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        for case in 0..32 {
            let mut plane = vec![cd(40); width * height];
            match case {
                0 => {
                    // Dense localized 4-dir overlapping checkerboard/stripes in a 48x48 region
                    // (scalar 34/7 * 4-dir cand_w is huge, while tile-capped bound stays tight).
                    for y in 24..72 {
                        for x in 40..88 {
                            plane[y * width + x] = if ((x / 2) + (y / 2)) % 2 == 0 {
                                cd(210)
                            } else {
                                cd(10)
                            };
                        }
                    }
                }
                1 => {
                    // Soft-shoulder ramp + diagonal stripes near frame edges.
                    for y in 0..height {
                        plane[y * width] = 0;
                        for x in 1..32 {
                            plane[y * width + x] = cd(20) - 1;
                        }
                        for x in 32..68 {
                            plane[y * width + x] = if (x + y) % 4 < 2 { cd(180) } else { 0 };
                        }
                    }
                }
                _ => {
                    let patches = 1 + (next_u64() % 4) as usize;
                    for _ in 0..patches {
                        let pw = 16 + usize::try_from(next_u64() % 64).unwrap();
                        let ph = 16 + usize::try_from(next_u64() % 48).unwrap();
                        let x0 = usize::try_from(next_u64() % (width - pw + 1) as u64).unwrap();
                        let y0 = usize::try_from(next_u64() % (height - ph + 1) as u64).unwrap();
                        let p = 1 + usize::try_from(next_u64() % 4).unwrap();
                        let mode = next_u64() % 4;
                        for y in y0..y0 + ph {
                            for x in x0..x0 + pw {
                                let lit = match mode {
                                    0 => ((x - x0) / p).is_multiple_of(2),
                                    1 => ((y - y0) / p).is_multiple_of(2),
                                    2 => ((x + y) / p).is_multiple_of(2),
                                    _ => ((x + height - y) / p).is_multiple_of(2),
                                };
                                plane[y * width + x] = if lit { cd(200) } else { cd(10) };
                            }
                        }
                    }
                }
            }

            let least = 5_u8;
            let rule = MapRule {
                strong_pairs: least,
                finest: band.finest,
                checkerboards_exempt: false,
                dot_pitch: None,
            };
            let mut chains = Chains::new(width, height);
            let mut samples = Vec::new();
            let mut map = vec![MapPixel::default(); width * height];
            let mut roles = Vec::new();
            let mut band_tests = Vec::new();
            let _ = frame_map::build_with_scratch(
                &mut chains,
                |c, dir| c.scan(dir, &plane, crit, &band, &bands, &mut samples),
                tiles,
                rule,
                &bands,
                &mut map,
                &mut roles,
                &mut band_tests,
            );
            let exact_mapped = map.iter().filter(|m| m.pairs > 0).count() as u64;

            // Run `covered_union` with `allow_sampled = true` and `block_ranges = None` so `#3A`
            // does NOT fire and `#3B` is directly exercised!
            let limit = (width * height / 4) as u64;
            let exceeds = |c: u64| c > limit;
            let mut bl = None;
            let mut bm = [Vec::new(), Vec::new()];
            let mut ec: [super::EdgeCache; 2] = Default::default();
            let ([res], _) = super::covered_union(
                crate::pattern::scan_q::PlaneView::exact(&plane),
                width,
                [crit],
                None,
                &band,
                least,
                None,
                false,
                true,
                None,
                &mut bl,
                &mut bm,
                &mut ec,
                &exceeds,
            );
            if !exceeds(res.0.covered as u64) {
                assert!(
                    !exceeds(exact_mapped),
                    "case {case}: #3B/sampled bound {} <= {limit} but exact_mapped={exact_mapped} > {limit}!",
                    res.0.covered
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test verifying #6B exact total_fine weak-chain pruning when upper_fine > limit >= exact_total_fine"
    )]
    fn exact_total_fine_prunes_when_upper_fine_exceeds_and_matches_full_bit_for_bit() {
        use crate::pattern::{
            Band,
            frame_map::{self, MapRule, Tiles},
        };
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 160;
        let height: usize = 128;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let tiles = Tiles::new(band.tile, width, height);
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let crit_a = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_b = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };

        // Create a textured frame where MANY tiles have a few fine pixels each (so
        // `fine_tiles * 256` is large, while `exact_total_fine` is much smaller),
        // PLUS one coherent striped tile with an 8-neighbor edge tile and one checkerboard tile.
        let mut plane = vec![cd(40); width * height];
        // Put 1 thin horizontal stripe row (incoherent!) in every tile row so almost every tile
        // gets `fine > 0` (~16 px/tile -> ~1,280 exact fine px vs ~20,480 upper_fine!).
        for ty in 0..(height / 16) {
            let y = ty * 16 + 7;
            for x in 0..width {
                plane[y * width + x] = if (x / 2) % 2 == 0 { cd(210) } else { cd(10) };
            }
        }
        // Coherent stripe block in tile (1, 1) + partial neighbor in tile (1, 2).
        for y in 16..32 {
            for x in 16..36 {
                plane[y * width + x] = if (x / 2) % 2 == 0 { cd(210) } else { cd(10) };
            }
        }
        // Checkerboard block in tile (3, 3) (must be dropped by weak chains!).
        for y in 48..64 {
            for x in 48..64 {
                plane[y * width + x] = if ((x / 2) + (y / 2)) % 2 == 0 {
                    cd(210)
                } else {
                    cd(10)
                };
            }
        }

        // First compute exact ground truth without pruning (`prune_weak_if_not_exceeds = None`).
        let least = 5_u8;
        let mut full_compact = super::CompactPlanes::default();
        let mut full_lines = super::BoundLines::new(width, height);
        let mut full_cache = super::EdgeCache::default();
        full_cache.reset(&full_lines);
        let mut full_fine = Vec::new();
        let any_full = super::compact_planes(
            &mut full_compact,
            width,
            crate::pattern::scan_q::PlaneView::exact(&plane),
            crit_a,
            &band,
            &full_cache,
            &mut full_lines,
            least,
            true,
            None,
            None,
            None,
            Some(&mut full_fine),
            false,
            None,
        );
        assert!(any_full);
        let fine_tiles: u64 = full_fine.iter().map(|&w| u64::from(w.count_ones())).sum();
        let upper_fine = fine_tiles * u64::from(band.tile) * u64::from(band.tile);
        let rule_chk = MapRule {
            strong_pairs: least,
            finest: band.finest,
            checkerboards_exempt: true,
            dot_pitch: None,
        };
        let (drop_f, map_f, _pres_f) = frame_map::compact_presence(
            &full_compact,
            tiles,
            width,
            rule_chk,
            &mut None,
            &[],
            Some(&full_fine),
            false,
        );
        let exact_total_fine = map_f + drop_f.either;
        assert!(
            exact_total_fine < upper_fine,
            "test setup must have exact_total_fine ({exact_total_fine}) < upper_fine ({upper_fine})"
        );

        // Test at `limit = exact_total_fine` (MUST prune via exact count even though `upper_fine > limit`!),
        // `limit = exact_total_fine - 1` (MUST NOT prune -> exact `two_directional`),
        // and `limit = exact_total_fine + 50` (MUST prune via exact count!).
        for (limit, expect_pruned) in [
            (exact_total_fine, true),
            (exact_total_fine.saturating_sub(1), false),
            (exact_total_fine + 50, true),
        ] {
            let exceeds = |c: u64| c > limit;
            for checkerboards_exempt in [true, false] {
                let rule = MapRule {
                    strong_pairs: least,
                    finest: band.finest,
                    checkerboards_exempt,
                    dot_pitch: None,
                };
                let mut planes_pruned = super::CompactPlanes::default();
                let mut planes_full = super::CompactPlanes::default();
                let mut lines_pruned = super::BoundLines::new(width, height);
                let mut lines_full = super::BoundLines::new(width, height);
                let mut cache_pruned: [super::EdgeCache; 2] = Default::default();
                let mut cache_full: [super::EdgeCache; 2] = Default::default();
                cache_pruned[0].reset(&lines_pruned);
                cache_pruned[1].reset(&lines_pruned);
                cache_full[0].reset(&lines_full);
                cache_full[1].reset(&lines_full);
                let mut mask_pruned = Vec::new();
                let mut mask_full = Vec::new();
                let mut prior_pruned = None;
                let mut prior_full = None;
                let mut dirty_pruned = vec![false; tiles.count()];
                let mut dirty_full = vec![false; tiles.count()];

                for (stage, &crit) in [crit_a, crit_b].iter().enumerate() {
                    let reuse_p = (stage == 1 && prior_pruned.is_some())
                        .then_some((&cache_pruned[0], dirty_pruned.as_mut_slice()));
                    let reuse_f = (stage == 1 && prior_full.is_some())
                        .then_some((&cache_full[0], dirty_full.as_mut_slice()));
                    let ap = super::compact_planes(
                        &mut planes_pruned,
                        width,
                        crate::pattern::scan_q::PlaneView::exact(&plane),
                        crit,
                        &band,
                        &cache_pruned[stage],
                        &mut lines_pruned,
                        least,
                        checkerboards_exempt,
                        reuse_p,
                        None,
                        None,
                        Some(&mut mask_pruned),
                        false,
                        Some(&exceeds),
                    );
                    if stage == 0 && checkerboards_exempt {
                        assert_eq!(
                            lines_pruned.stage0_rc_pruned, expect_pruned,
                            "limit={limit} exact={exact_total_fine} upper={upper_fine}"
                        );
                    }
                    let af = super::compact_planes(
                        &mut planes_full,
                        width,
                        crate::pattern::scan_q::PlaneView::exact(&plane),
                        crit,
                        &band,
                        &cache_full[stage],
                        &mut lines_full,
                        least,
                        checkerboards_exempt,
                        reuse_f,
                        None,
                        None,
                        Some(&mut mask_full),
                        false,
                        None,
                    );
                    assert_eq!(ap, af);
                    let (dp, mp, pp) = frame_map::compact_presence(
                        &planes_pruned,
                        tiles,
                        width,
                        rule,
                        &mut prior_pruned,
                        if stage == 0 { &[] } else { &dirty_pruned },
                        if stage == 0 { Some(&mask_pruned) } else { None },
                        stage == 0,
                    );
                    let (df, mf, pf) = frame_map::compact_presence(
                        &planes_full,
                        tiles,
                        width,
                        rule,
                        &mut prior_full,
                        if stage == 0 { &[] } else { &dirty_full },
                        if stage == 0 { Some(&mask_full) } else { None },
                        stage == 0,
                    );
                    assert_eq!(
                        mp, mf,
                        "limit={limit} chk={checkerboards_exempt} stage={stage} mapped"
                    );
                    assert_eq!(
                        pp, pf,
                        "limit={limit} chk={checkerboards_exempt} stage={stage} presence"
                    );
                    assert_eq!(
                        dp.either, df.either,
                        "limit={limit} chk={checkerboards_exempt} stage={stage} dropped.either"
                    );
                    assert_eq!(
                        dp.incoherent, df.incoherent,
                        "limit={limit} chk={checkerboards_exempt} stage={stage} dropped.incoherent"
                    );
                    if exceeds(df.either) {
                        assert_eq!(
                            dp.two_directional, df.two_directional,
                            "limit={limit} chk={checkerboards_exempt} stage={stage} dropped.two_directional"
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test verifying Stage-1 diagonal missing-group peer preservation across both wide/peer orders"
    )]
    fn stage1_missing_diag_group_preserves_valid_groups_and_matches_independent_scan() {
        use crate::pattern::{
            Band,
            frame_map::{self, MapRule, Tiles},
        };
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        let width: usize = 128;
        let height: usize = 128;
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let tiles = Tiles::new(band.tile, width, height);
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let crit_wide = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_peer = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };

        // Construct a frame containing:
        // - Top-left quadrant: DR diagonal stripes strictly < 160 cd/m^2 (`peer_idx == u32::MAX`)
        // - Top-right quadrant: DL diagonal stripes > 160 cd/m^2 (`peer_idx != u32::MAX`, diverged!)
        // - Bottom-left quadrant: DL diagonal stripes strictly < 160 cd/m^2 (`peer_idx == u32::MAX`)
        // - Bottom-right quadrant: DR diagonal stripes > 160 cd/m^2 (`peer_idx != u32::MAX`, diverged!)
        let mut plane = vec![cd(40); width * height];
        for y in 0..height {
            for x in 0..width {
                let v = match (y < 64, x < 64) {
                    (true, true) => {
                        if ((x + y) / 3) % 2 == 0 {
                            cd(120)
                        } else {
                            cd(20)
                        }
                    }
                    (true, false) => {
                        if ((x.wrapping_sub(y)) / 3) % 2 == 0 {
                            cd(230)
                        } else {
                            cd(175)
                        }
                    }
                    (false, true) => {
                        if ((x.wrapping_sub(y)) / 3) % 2 == 0 {
                            cd(130)
                        } else {
                            cd(15)
                        }
                    }
                    (false, false) => {
                        if ((x + y) / 3) % 2 == 0 {
                            cd(235)
                        } else {
                            cd(180)
                        }
                    }
                };
                plane[y * width + x] = v;
            }
        }

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
        for y in 0..height {
            for x in 0..width {
                let v = plane[y * width + x];
                let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                block_ranges[b].0 = block_ranges[b].0.min(v);
                block_ranges[b].1 = block_ranges[b].1.max(v);
            }
        }

        let least = 5_u8;
        let view = crate::pattern::scan_q::PlaneView::exact(&plane);
        for (order_label, crit_a, crit_b) in [
            ("wide_then_peer", crit_wide, crit_peer),
            ("peer_then_wide", crit_peer, crit_wide),
        ] {
            for checkerboards_exempt in [true, false] {
                let mut lines = super::BoundLines::new(width, height);
                let mut cache: [super::EdgeCache; 2] = Default::default();
                cache[0].reset(&lines);
                cache[1].reset(&lines);
                assert!(super::pre_scan_rm_q_pair(
                    view,
                    width,
                    crit_a,
                    crit_b,
                    least,
                    checkerboards_exempt,
                    &block_ranges,
                    &mut lines,
                ));

                // Stage 0 on `crit_a`.
                let mut planes = super::CompactPlanes::default();
                let mut mask = Vec::new();
                let any_a = super::compact_planes(
                    &mut planes,
                    width,
                    view,
                    crit_a,
                    &band,
                    &cache[0],
                    &mut lines,
                    least,
                    checkerboards_exempt,
                    None,
                    Some(&block_ranges),
                    None,
                    Some(&mut mask),
                    true,
                    None,
                );
                assert!(
                    any_a,
                    "{order_label} chk={checkerboards_exempt}: Stage 0 must find patterns"
                );

                // Intentionally invalidate 1 DR group and 1 DL group before Stage 1 to simulate
                // a diagonal group missing from Stage 0's `valid_groups`.
                let down_right_missing = lines.rm_q.valid_groups[Direction::DownRight.index()]
                    .iter()
                    .position(|&v| v)
                    .expect("at least one valid DR group");
                let down_left_missing = lines.rm_q.valid_groups[Direction::DownLeft.index()]
                    .iter()
                    .position(|&v| v)
                    .expect("at least one valid DL group");
                lines.rm_q.valid_groups[Direction::DownRight.index()][down_right_missing] = false;
                lines.rm_q.valid_groups[Direction::DownLeft.index()][down_left_missing] = false;

                let rule = MapRule {
                    strong_pairs: least,
                    finest: band.finest,
                    checkerboards_exempt,
                    dot_pitch: None,
                };
                let mut prior = None;
                let _ = frame_map::compact_presence(
                    &planes,
                    tiles,
                    width,
                    rule,
                    &mut prior,
                    &[],
                    Some(&mask),
                    true,
                );

                // Stage 1 on `crit_b` (must scan missing diag groups WITH peer and keep `valid_groups`!).
                let mut dirty = vec![false; tiles.count()];
                let _ = super::compact_planes(
                    &mut planes,
                    width,
                    view,
                    crit_b,
                    &band,
                    &cache[1],
                    &mut lines,
                    least,
                    checkerboards_exempt,
                    Some((&cache[0], dirty.as_mut_slice())),
                    Some(&block_ranges),
                    None,
                    Some(&mut mask),
                    true,
                    None,
                );
                assert!(
                    lines.rm_q.valid_groups[Direction::DownRight.index()][down_right_missing],
                    "{order_label} chk={checkerboards_exempt}: Stage 1 must restore DR valid_groups with peer"
                );
                assert!(
                    lines.rm_q.valid_groups[Direction::DownLeft.index()][down_left_missing],
                    "{order_label} chk={checkerboards_exempt}: Stage 1 must restore DL valid_groups with peer"
                );
                let (drop_s1, map_s1, pres_s1) = frame_map::compact_presence(
                    &planes, tiles, width, rule, &mut prior, &dirty, None, false,
                );

                // Independent ground-truth Stage-0 scan on `crit_b`.
                let mut ref_planes = super::CompactPlanes::default();
                let mut ref_lines = super::BoundLines::new(width, height);
                let mut ref_cache = super::EdgeCache::default();
                ref_cache.reset(&ref_lines);
                let mut ref_mask = Vec::new();
                let any_ref = super::compact_planes(
                    &mut ref_planes,
                    width,
                    view,
                    crit_b,
                    &band,
                    &ref_cache,
                    &mut ref_lines,
                    least,
                    checkerboards_exempt,
                    None,
                    Some(&block_ranges),
                    None,
                    Some(&mut ref_mask),
                    true,
                    None,
                );
                let (drop_ref, map_ref, pres_ref) = if any_ref {
                    frame_map::compact_presence(
                        &ref_planes,
                        tiles,
                        width,
                        rule,
                        &mut None,
                        &[],
                        Some(&ref_mask),
                        false,
                    )
                } else {
                    (frame_map::Dropped::default(), 0, Vec::new())
                };

                assert_eq!(
                    planes, ref_planes,
                    "{order_label} chk={checkerboards_exempt}: Stage-1 compact planes must match independent scan bit-for-bit"
                );
                assert_eq!(
                    map_s1, map_ref,
                    "{order_label} chk={checkerboards_exempt}: mapped"
                );
                assert_eq!(
                    pres_s1, pres_ref,
                    "{order_label} chk={checkerboards_exempt}: presence"
                );
                assert_eq!(
                    drop_s1, drop_ref,
                    "{order_label} chk={checkerboards_exempt}: dropped"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave R3 differential test verifying dirty-band CompactPlanes clearing across sparse, dense, diagonal, empty, and peer-diff frames"
    )]
    fn compact_planes_dirty_band_clearing_matches_full_zero_fill_bit_exact() {
        use crate::pattern::Band;
        use crate::pattern::scan_q::{ExactLuminance, PlaneView, quantize_row};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (128_usize, 128_usize);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).expect("width"),
            u32::try_from(height).expect("height"),
        );
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let lo = 10 * cd;
        let hi = 120 * cd;
        let crit_a = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_b = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };

        let make_plane = |f: &dyn Fn(usize, usize) -> u32| -> Vec<u32> {
            let mut p = vec![lo; width * height];
            for y in 0..height {
                for x in 0..width {
                    p[y * width + x] = f(x, y);
                }
            }
            p
        };

        let frames = [
            // 0: Sparse vertical stripes in top-left bands (y < 32)
            make_plane(&|x, y| {
                if y < 32 && x < 64 && (x / 4).is_multiple_of(2) {
                    hi
                } else {
                    lo
                }
            }),
            // 1: Sparse horizontal stripes in bottom-right bands (y >= 64)
            make_plane(&|x, y| {
                if y >= 64 && x >= 48 && (y / 4).is_multiple_of(2) {
                    hi
                } else {
                    lo
                }
            }),
            // 2: Dense diagonal stripes across entire frame
            make_plane(&|x, y| {
                if ((x + y) / 4).is_multiple_of(2) {
                    hi
                } else {
                    lo
                }
            }),
            // 3: Completely empty frame
            make_plane(&|_, _| lo),
            // 4: Alternating bright/dark diagonal + anti-diagonal stripes
            make_plane(&|x, y| {
                if (16..64).contains(&y) && ((x + height - y) / 4).is_multiple_of(2) {
                    200 * cd
                } else {
                    170 * cd
                }
            }),
            // 5: Sparse vertical stripes in middle bands (32..48)
            make_plane(&|x, y| {
                if (32..48).contains(&y) && (x / 4).is_multiple_of(2) {
                    hi
                } else {
                    lo
                }
            }),
        ];

        let mut reused = super::CompactPlanes::default();
        let mut reused_lines = super::BoundLines::new(width, height);
        let mut reused_cache = super::EdgeCache::default();
        let mut reused_peer_cache = super::EdgeCache::default();
        let mut reused_mask = Vec::new();
        let mut dirty_tiles = Vec::new();

        for (fi, plane) in frames.iter().enumerate() {
            let mut pq = vec![0_i16; plane.len()];
            quantize_row(plane, &mut pq);
            let view = PlaneView {
                oracle: ExactLuminance::Plane(plane),
                plane_q: Some(&pq),
            };
            reused_lines.invalidate_rm_q();
            reused_cache.reset(&reused_lines);
            let any_reused = super::compact_planes(
                &mut reused,
                width,
                view,
                crit_a,
                &band,
                &reused_cache,
                &mut reused_lines,
                6,
                true,
                None,
                None,
                None,
                Some(&mut reused_mask),
                false,
                None,
            );

            // Reference: brand-new zeroed CompactPlanes on every frame!
            let mut fresh = super::CompactPlanes::default();
            let mut fresh_lines = super::BoundLines::new(width, height);
            let mut fresh_cache = super::EdgeCache::default();
            fresh_cache.reset(&fresh_lines);
            let mut fresh_mask = Vec::new();
            let any_fresh = super::compact_planes(
                &mut fresh,
                width,
                view,
                crit_a,
                &band,
                &fresh_cache,
                &mut fresh_lines,
                6,
                true,
                None,
                None,
                None,
                Some(&mut fresh_mask),
                false,
                None,
            );
            assert_eq!(any_reused, any_fresh, "frame {fi}: any_fine mismatch");
            assert_eq!(
                reused, fresh,
                "frame {fi}: dirty-band cleared CompactPlanes must match fresh zeroed plane bit-exact"
            );

            // Exercise Stage-1 peer diff path on bright frame 4 as well!
            if fi == 4 {
                let tiles = super::super::frame_map::Tiles::new(band.tile, width, height);
                dirty_tiles.clear();
                dirty_tiles.resize(tiles.count(), false);
                reused_peer_cache.reset(&reused_lines);
                let _ = super::compact_planes(
                    &mut reused,
                    width,
                    view,
                    crit_b,
                    &band,
                    &reused_peer_cache,
                    &mut reused_lines,
                    6,
                    true,
                    Some((&reused_cache, dirty_tiles.as_mut_slice())),
                    None,
                    None,
                    Some(&mut reused_mask),
                    false,
                    None,
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 180 differential test verifying spatial-order buckets and post-row 1x BlockUnionMask early exit vs brute-force exact coverage across clean, borderline, high-edge, and ambig frames"
    )]
    fn wave_180_spatial_buckets_and_post_row_block_union_match_exact_coverage() {
        use crate::pattern::Band;
        use crate::pattern::scan_q::{ExactLuminance, PlaneView, quantize_row};
        use crate::viewing_condition::ViewingCondition;

        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let crit_itu = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_nhk = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(200),
            bright_state_contrast: None,
        };

        let dims: &[(usize, usize)] = &[(256, 160), (576, 192)];
        for &(width, height) in dims {
            let pixels = width * height;
            let band = Band::new(ViewingCondition::Default, 1920, 1080);
            let block_cols = width.div_ceil(BAND_ROWS);
            let block_rows = height.div_ceil(BAND_ROWS);

            // 4 adversarial frames:
            // 0: Localized col/diag stripe patch (clean — exercises post-row BlockUnionMask exit!)
            // 1: High-edge (>64 edges) noisy rows + small col/diag patch (clean — exercises bucket 3/4 skip!)
            // 2: Borderline stripe area across all 4 dirs + ambig quantization ties
            // 3: Dense diagonal + column stripes exceeding limit
            let mut frames: Vec<(&str, Vec<u32>)> = Vec::new();
            {
                let mut f0 = vec![10 * cd; pixels];
                for y in 16..96 {
                    for x in 32..96 {
                        if ((x / 3) + (y / 3)) & 1 == 0 {
                            f0[y * width + x] = 220 * cd;
                        }
                    }
                }
                frames.push(("localized_clean", f0));
            }
            {
                let mut f1 = vec![10 * cd; pixels];
                // >70 non-periodic edges on rows 0..32 (triggers edges.len() > 64 bucket)
                for y in 0..32 {
                    for x in (0..width).step_by(3) {
                        f1[y * width + x] = if (x % 9) < 3 { 230 * cd } else { 180 * cd };
                    }
                }
                for y in 48..112 {
                    for x in 128..192 {
                        if ((x + y) / 4) & 1 == 0 {
                            f1[y * width + x] = 225 * cd;
                        }
                    }
                }
                frames.push(("high_edge_clean", f1));
            }
            {
                let mut f2 = vec![10 * cd; pixels];
                // Ambig-inducing luminance right near dark=160 and change=20 quantization boundaries
                let near_dark = 160 * cd - 1;
                let near_bright = 180 * cd - 1;
                for y in 0..height {
                    for x in 0..width {
                        if x < width / 2 && y < height / 2 {
                            f2[y * width + x] = if ((x / 4) & 1) == 0 {
                                near_dark
                            } else {
                                near_bright
                            };
                        } else if x >= width / 2 && y >= height / 2 {
                            f2[y * width + x] = if (((x + y) / 4) & 1) == 0 {
                                15 * cd
                            } else {
                                210 * cd
                            };
                        }
                    }
                }
                frames.push(("borderline_ambig", f2));
            }
            {
                let mut f3 = vec![10 * cd; pixels];
                for y in 0..height {
                    for x in 0..width {
                        if ((x.wrapping_sub(y)) / 4) & 1 == 0 {
                            f3[y * width + x] = 235 * cd;
                        }
                    }
                }
                frames.push(("dense_exceeding", f3));
            }

            let limits_to_test: &[u64] = &[
                (pixels as u64) / 4,
                (pixels as u64) / 8,
                (pixels as u64) / 16,
            ];
            for (label, plane) in &frames {
                let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
                for y in 0..height {
                    for x in 0..width {
                        let v = plane[y * width + x];
                        let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                        block_ranges[b].0 = block_ranges[b].0.min(v);
                        block_ranges[b].1 = block_ranges[b].1.max(v);
                    }
                }
                let mut pq = vec![0_i16; pixels];
                quantize_row(plane, &mut pq);
                let view = PlaneView {
                    oracle: ExactLuminance::Plane(plane),
                    plane_q: Some(&pq),
                };

                // True exact brute-force strong-chain pixel union via full `compact_planes`!
                let crits = [crit_itu, crit_nhk];
                let mut ref_covs = [0_u64; 2];
                let mut ref_active_rows = [
                    vec![0_u64; height.div_ceil(64)],
                    vec![0_u64; height.div_ceil(64)],
                ];
                let mut ref_active_cols = [
                    vec![0_u64; width.div_ceil(64)],
                    vec![0_u64; width.div_ceil(64)],
                ];
                for j in 0..2 {
                    let mut cp = super::CompactPlanes::default();
                    let mut bl = super::BoundLines::new(width, height);
                    let mut ec_ref = super::EdgeCache::default();
                    ec_ref.reset(&bl);
                    let _ = super::compact_planes(
                        &mut cp,
                        width,
                        view,
                        crits[j],
                        &band,
                        &ec_ref,
                        &mut bl,
                        5,
                        false,
                        None,
                        Some(&block_ranges),
                        None,
                        None,
                        true,
                        None,
                    );
                    for r in 0..height {
                        for c in 0..width {
                            let p = r * width + c;
                            if (0..4).any(|di| cp.planes[di][p] >= 32768) {
                                ref_covs[j] += 1;
                                ref_active_rows[j][r / 64] |= 1_u64 << (r % 64);
                                ref_active_cols[j][c / 64] |= 1_u64 << (c % 64);
                            }
                        }
                    }
                }

                for &lim in limits_to_test {
                    let exceeds = |c: u64| c > lim;
                    for allow_sampled in [false, true] {
                        let mut cache = None;
                        let mut bitmaps = [Vec::new(), Vec::new()];
                        let mut ec = [super::EdgeCache::default(), super::EdgeCache::default()];
                        let (got, _) = super::covered_union::<2>(
                            view,
                            width,
                            [crit_itu, crit_nhk],
                            Some(160 * cd),
                            &band,
                            5,
                            Some(&block_ranges),
                            false,
                            allow_sampled,
                            None,
                            &mut cache,
                            &mut bitmaps,
                            &mut ec,
                            &exceeds,
                        );
                        for j in 0..2 {
                            let ref_cov = ref_covs[j];
                            let got_cov = got[j].0.covered as u64;
                            if exceeds(ref_cov) {
                                assert!(
                                    exceeds(got_cov),
                                    "{label} {width}x{height} lim={lim} sampled={allow_sampled} j={j}: false-clean! ref_cov={ref_cov} got_cov={got_cov}"
                                );
                            }
                            if !exceeds(got_cov) {
                                // Every active row/col in exact reference must be marked when clean!
                                for (wi, &rw) in ref_active_rows[j].iter().enumerate() {
                                    assert_eq!(
                                        rw & got[j].0.active_rows[wi],
                                        rw,
                                        "{label} {width}x{height} lim={lim} sampled={allow_sampled} j={j}: active_rows missing ref bit at word {wi}"
                                    );
                                }
                                for (wi, &cw) in ref_active_cols[j].iter().enumerate() {
                                    assert_eq!(
                                        cw & got[j].0.active_cols[wi],
                                        cw,
                                        "{label} {width}x{height} lim={lim} sampled={allow_sampled} j={j}: active_cols missing ref bit at word {wi}"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 180 differential test verifying Stage-1 StrongOnly/zero-pad WeakMasked + s0_guaranteed_zero diff + backfill match full CompactWriteMode::All bit-for-bit"
    )]
    fn wave_180_stage1_strong_only_and_weak_masked_match_full_compact_bit_exact() {
        use crate::pattern::scan_q::{ExactLuminance, PlaneView, quantize_row};
        use crate::pattern::{Band, frame_map};
        use crate::viewing_condition::ViewingCondition;

        let (width, height) = (256_usize, 160_usize);
        let pixels = width * height;
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let crit_itu = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_nhk = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(200),
            bright_state_contrast: None,
        };

        // Construct a frame exercising every Stage-1 case simultaneously:
        // 1. Top-left (0..48, 0..48) & top-right (208..256, 0..48): Stage 0 + Stage 1 fine
        //    checkerboard (disjoint tiles on same rows -> exercises seg_mask gap skip!).
        // 2. Top-middle gap (80..176, 0..48): strong coarse stripes (period 16) in gap!
        // 3. Middle-left (16..96, 64..112): bright-only (175 <-> 235) checkerboard -> ZERO in
        //    Stage 0 (`dark <= 160`, `s0_guaranteed_zero = true`!), BRAND-NEW fine tiles in
        //    Stage 1 (`dark <= 200` -> exercises Stage-1 StrongOnly + backfill!).
        // 4. Bottom-right (144..240, 112..152): bright-only (175 <-> 235) weak 3-pair stripes on
        //    lines hitting NO Stage-0 fine tiles -> exercises Stage-1 StrongOnly elision.
        let mut plane = vec![10 * cd; pixels];
        for y in 0..48 {
            for x in 0..48 {
                if ((x / 3) ^ (y / 3)) & 1 == 0 {
                    plane[y * width + x] = 230 * cd;
                }
            }
            for x in 80..176 {
                if (x / 8) & 1 == 0 {
                    plane[y * width + x] = 225 * cd;
                }
            }
            for x in 208..256 {
                if ((x / 3) ^ (y / 3)) & 1 == 0 {
                    plane[y * width + x] = 230 * cd;
                }
            }
        }
        for y in 64..112 {
            for x in 16..96 {
                plane[y * width + x] = if ((x / 3) ^ (y / 3)) & 1 == 0 {
                    235 * cd
                } else {
                    175 * cd
                };
            }
        }
        for y in 112..152 {
            for x in 144..180 {
                plane[y * width + x] = if ((x - 144) / 6) & 1 == 0 {
                    235 * cd
                } else {
                    175 * cd
                };
            }
        }

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
        for y in 0..height {
            for x in 0..width {
                let v = plane[y * width + x];
                let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                block_ranges[b].0 = block_ranges[b].0.min(v);
                block_ranges[b].1 = block_ranges[b].1.max(v);
            }
        }
        let mut pq = vec![0_i16; pixels];
        quantize_row(&plane, &mut pq);
        let view = PlaneView {
            oracle: ExactLuminance::Plane(&plane),
            plane_q: Some(&pq),
        };

        let tiles = frame_map::Tiles::new(band.tile, width, height);
        let least = 5_u8;
        let rule = frame_map::MapRule {
            strong_pairs: least,
            finest: band.finest,
            checkerboards_exempt: true,
            dot_pitch: None,
        };

        for prune_s0 in [false, true] {
            // Pre-populate paired rm_q via covered_union::<2> (just like production!)
            let mut lines_opt = None;
            let mut bitmaps = [Vec::new(), Vec::new()];
            let mut ec = [super::EdgeCache::default(), super::EdgeCache::default()];
            let _ = super::covered_union::<2>(
                view,
                width,
                [crit_itu, crit_nhk],
                Some(160 * cd),
                &band,
                least,
                Some(&block_ranges),
                false,
                false,
                None,
                &mut lines_opt,
                &mut bitmaps,
                &mut ec,
                &|c| c > (pixels as u64) / 16,
            );
            let mut lines = lines_opt.expect("lines");
            let mut planes = super::CompactPlanes::default();
            let mut fine_mask = Vec::new();
            let mut s0_cache = super::EdgeCache::default();
            let mut s1_cache = super::EdgeCache::default();
            s0_cache.reset(&lines);
            s1_cache.reset(&lines);
            let prune_pred = |c: u64| c > (pixels as u64) / 2;
            let prune_arg: Option<&dyn Fn(u64) -> bool> =
                if prune_s0 { Some(&prune_pred) } else { None };
            let _ = super::compact_planes(
                &mut planes,
                width,
                view,
                crit_itu,
                &band,
                &s0_cache,
                &mut lines,
                least,
                true,
                None,
                Some(&block_ranges),
                None,
                Some(&mut fine_mask),
                false,
                prune_arg,
            );
            let mut dirty = vec![false; tiles.count()];
            let _ = super::compact_planes(
                &mut planes,
                width,
                view,
                crit_nhk,
                &band,
                &s1_cache,
                &mut lines,
                least,
                true,
                Some((&s0_cache, dirty.as_mut_slice())),
                Some(&block_ranges),
                None,
                Some(&mut fine_mask),
                false,
                prune_arg,
            );
            let (drop_s1, map_s1, pres_s1) = frame_map::compact_presence(
                &planes,
                tiles,
                width,
                rule,
                &mut None,
                &[],
                None,
                false,
            );

            // Reference: independent direct_all = true (full CompactWriteMode::All) for crit_nhk
            let mut ref_planes = super::CompactPlanes::default();
            let mut ref_lines = super::BoundLines::new(width, height);
            let mut ref_cache = super::EdgeCache::default();
            ref_cache.reset(&ref_lines);
            let mut ref_mask = Vec::new();
            let _ = super::compact_planes(
                &mut ref_planes,
                width,
                view,
                crit_nhk,
                &band,
                &ref_cache,
                &mut ref_lines,
                least,
                true,
                None,
                Some(&block_ranges),
                None,
                Some(&mut ref_mask),
                true,
                None,
            );
            let (drop_ref, map_ref, pres_ref) = frame_map::compact_presence(
                &ref_planes,
                tiles,
                width,
                rule,
                &mut None,
                &[],
                Some(&ref_mask),
                false,
            );

            assert_eq!(
                map_s1, map_ref,
                "prune_s0={prune_s0}: Stage-1 mapped mismatch"
            );
            assert_eq!(
                pres_s1, pres_ref,
                "prune_s0={prune_s0}: Stage-1 presence mismatch"
            );
            assert_eq!(
                drop_s1.either, drop_ref.either,
                "prune_s0={prune_s0}: Stage-1 dropped.either mismatch"
            );
            assert_eq!(
                drop_s1.incoherent, drop_ref.incoherent,
                "prune_s0={prune_s0}: Stage-1 dropped.incoherent mismatch"
            );
            if !prune_s0 {
                assert_eq!(
                    drop_s1.two_directional, drop_ref.two_directional,
                    "prune_s0={prune_s0}: Stage-1 dropped.two_directional mismatch"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "Wave 185 exhaustive + randomized differential test of 256-bit tile_masks_16 pixel union vs brute-force grid and exact frame_map agreeing counts"
    )]
    fn wave_185_tile_masks_16_exact_pixel_union_and_soundness() {
        // 1. Exhaustive bit-for-bit verification of `deposit_sampled_run_into_tile_masks_16`
        //    against a brute-force `width * height` boolean grid across all 4 directions,
        //    all sampled residues (`y%2==0`, `x%2==0`, `d%3==0/1`), tile borders, and non-16 dims.
        let deposit_ref = |grid: &mut [bool],
                           width: usize,
                           height: usize,
                           di: usize,
                           ln: super::Line,
                           slot: usize,
                           from: usize,
                           to: usize| {
            let mut mark = |x: usize, y: usize| {
                assert!(x < width && y < height, "out-of-bounds witness ({x}, {y})");
                grid[y * width + x] = true;
            };
            match di {
                0 => {
                    let y = ln.row;
                    for x in from..to {
                        mark(x, y);
                        if y > 0 {
                            mark(x, y - 1);
                        }
                    }
                }
                1 => {
                    let x = ln.column;
                    for y in from..to {
                        mark(x, y);
                        if x > 0 {
                            mark(x - 1, y);
                        }
                    }
                }
                2 => {
                    let d_mod3 = slot % 3;
                    for off in from..to {
                        let x = ln.column + off;
                        let y = ln.row + off;
                        mark(x, y);
                        if d_mod3 == 1 {
                            if x > 0 && y + 1 < height {
                                mark(x - 1, y + 1);
                            }
                        } else {
                            if x > 0 {
                                mark(x - 1, y);
                            }
                            if y + 1 < height {
                                mark(x, y + 1);
                            }
                        }
                    }
                }
                _ => {
                    let d_mod3 = slot % 3;
                    for off in from..to {
                        let x = ln.column - off;
                        let y = ln.row + off;
                        mark(x, y);
                        if d_mod3 == 1 {
                            if x > 0 && y > 0 {
                                mark(x - 1, y - 1);
                            }
                        } else {
                            if x > 0 {
                                mark(x - 1, y);
                            }
                            if y > 0 {
                                mark(x, y - 1);
                            }
                        }
                    }
                }
            }
        };

        let mut rng = 0x517c_c1b7_2722_0a95_u64;
        let mut next_u64 = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        for &(width, height) in &[(16usize, 16usize), (64, 64), (113, 89), (128, 108)] {
            let bl = super::BoundLines::new(width, height);
            let tile_cols = width.div_ceil(16);
            let tile_rows = height.div_ceil(16);
            let tile_count = tile_cols * tile_rows;
            let mut masks = vec![[0_u64; 4]; tile_count];
            let mut ub = vec![0_u16; tile_count];
            let mut touched: Vec<u32> = Vec::new();

            // Test each direction individually AND all 4 combined (overlapping noisy tiles).
            for mode in 0..5 {
                let mut ref_grid = vec![false; width * height];
                let mut scalar_ub = vec![0_u16; tile_count];
                let dirs: &[usize] = if mode < 4 { &[mode] } else { &[0, 1, 2, 3] };
                for &di in dirs {
                    for (li, &ln) in bl.all[di].iter().enumerate() {
                        let slot = match di {
                            0 | 1 => {
                                if (li & 1) != 0 {
                                    continue;
                                }
                                li
                            }
                            2 => {
                                let d = if li < width {
                                    height - 1 + li
                                } else {
                                    height - 2 - (li - width)
                                };
                                if d % 3 == 2 {
                                    continue;
                                }
                                d
                            }
                            _ => {
                                if li % 3 == 2 {
                                    continue;
                                }
                                li
                            }
                        };
                        if ln.length < 2 {
                            continue;
                        }
                        // Exercise both full-line and random partial runs crossing tile borders.
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "test PRNG draw fits usize"
                        )]
                        let r = next_u64() as usize;
                        let from = if mode == 4 {
                            (r % ln.length) / 2
                        } else {
                            r % (ln.length / 2).max(1)
                        };
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "test PRNG draw fits usize"
                        )]
                        let to =
                            (from + 1 + (next_u64() as usize) % (ln.length - from)).min(ln.length);
                        super::deposit_sampled_run_into_tile_masks_16(
                            &mut masks,
                            &mut ub,
                            &mut touched,
                            di,
                            ln,
                            slot,
                            from,
                            to,
                            tile_cols,
                            height,
                        );
                        super::deposit_sampled_run_into_tiles(
                            &mut scalar_ub,
                            di,
                            ln,
                            slot,
                            from,
                            to,
                            16,
                            tile_cols,
                            height,
                        );
                        deposit_ref(&mut ref_grid, width, height, di, ln, slot, from, to);
                    }
                }
                super::update_ub_from_tile_masks_16(&masks, &mut ub, &touched);
                // Verify bit-for-bit equality of every pixel and every tile popcnt.
                let mut ref_tile_ub = vec![0_u16; tile_count];
                for y in 0..height {
                    for x in 0..width {
                        let t = (y >> 4) * tile_cols + (x >> 4);
                        let ry = y & 15;
                        let rx = x & 15;
                        let bit = ((masks[t][ry >> 2] >> (((ry & 3) << 4) | rx)) & 1) != 0;
                        assert_eq!(
                            bit,
                            ref_grid[y * width + x],
                            "pixel bit mismatch {width}x{height} mode={mode} ({x},{y})"
                        );
                        if ref_grid[y * width + x] {
                            ref_tile_ub[t] += 1;
                        }
                    }
                }
                assert_eq!(
                    ub, ref_tile_ub,
                    "tile popcnt mismatch {width}x{height} mode={mode}"
                );
                // Verify soundness: mask popcnt <= scalar_ub (strictly tighter on overlaps!)
                for t in 0..tile_count {
                    assert!(
                        ub[t] <= scalar_ub[t],
                        "mask ub[{}]={} exceeded scalar_ub={}",
                        t,
                        ub[t],
                        scalar_ub[t]
                    );
                }
                if mode == 4 && width >= 64 {
                    let mask_bound = super::eval_tile_coherence_bound(
                        &mut ub.clone(),
                        tile_cols,
                        tile_rows,
                        16,
                        width,
                        height,
                    );
                    let scalar_bound = super::eval_tile_coherence_bound(
                        &mut scalar_ub,
                        tile_cols,
                        tile_rows,
                        16,
                        width,
                        height,
                    );
                    assert!(
                        mask_bound <= scalar_bound,
                        "4-dir mask bound {mask_bound} exceeded scalar bound {scalar_bound}"
                    );
                }
                // Verify touched-only cleanup zeroes every mask and ub slot completely.
                super::clear_tile_masks_16(&mut masks, &mut ub, &mut touched);
                assert_eq!(touched, Vec::<u32>::new());
                assert!(masks.iter().all(|&m| m == [0_u64; 4]));
                assert!(ub.iter().all(|&v| v == 0));
            }
        }

        // 2. Verify strict tightening on a multi-direction localized overlapping noisy patch
        //    AND exact soundness (`popcnt(tile_masks[t]) >= max_m agreeing[m](t)`) on full 4-dir
        //    strong grids (covering all 3 coherence modes: ordinary, across, along).
        let width = 128_usize;
        let height = 128_usize;
        let tile_cols = width / 16;
        let tile_rows = height / 16;
        let tile_count = tile_cols * tile_rows;
        let bl = super::BoundLines::new(width, height);
        let mut masks = vec![[0_u64; 4]; tile_count];
        let mut ub = vec![0_u16; tile_count];
        let mut touched: Vec<u32> = Vec::new();
        let mut scalar_ub = vec![0_u16; tile_count];

        // Deposit 4 overlapping directions over a localized 32x32 patch at (32..64, 32..64):
        // scalar_ub adds +2 per direction (up to 8x), saturating tiles to 256, whereas
        // tile_masks_16 counts each unique pixel once.
        let mut strong_planes = [
            vec![false; width * height],
            vec![false; width * height],
            vec![false; width * height],
            vec![false; width * height],
        ];
        // Put stripes only on rows y in 36..44, cols x in 36..44, and diagonals passing through (36..44, 36..44).
        for y in 36..44 {
            for x in 36..44 {
                for p in &mut strong_planes {
                    p[y * width + x] = true;
                }
            }
        }
        // Deposit every sampled line's strong pixels from `strong_planes` into both `masks` and `scalar_ub`.
        for (di, (dir_lines, strong_plane)) in bl.all.iter().zip(&strong_planes).enumerate() {
            for (li, &ln) in dir_lines.iter().enumerate() {
                let slot = match di {
                    0 | 1 => {
                        if (li & 1) != 0 {
                            continue;
                        }
                        li
                    }
                    2 => {
                        let d = if li < width {
                            height - 1 + li
                        } else {
                            height - 2 - (li - width)
                        };
                        if d % 3 == 2 {
                            continue;
                        }
                        d
                    }
                    _ => {
                        if li % 3 == 2 {
                            continue;
                        }
                        li
                    }
                };
                let mut off = 0_usize;
                while off < ln.length {
                    let (x, y) = match di {
                        0 => (off, ln.row),
                        1 => (ln.column, off),
                        2 => (ln.column + off, ln.row + off),
                        _ => (ln.column - off, ln.row + off),
                    };
                    if strong_plane[y * width + x] {
                        let start = off;
                        while off < ln.length {
                            let (cx, cy) = match di {
                                0 => (off, ln.row),
                                1 => (ln.column, off),
                                2 => (ln.column + off, ln.row + off),
                                _ => (ln.column - off, ln.row + off),
                            };
                            if !strong_plane[cy * width + cx] {
                                break;
                            }
                            off += 1;
                        }
                        super::deposit_sampled_run_into_tile_masks_16(
                            &mut masks,
                            &mut ub,
                            &mut touched,
                            di,
                            ln,
                            slot,
                            start,
                            off,
                            tile_cols,
                            height,
                        );
                        super::deposit_sampled_run_into_tiles(
                            &mut scalar_ub,
                            di,
                            ln,
                            slot,
                            start,
                            off,
                            16,
                            tile_cols,
                            height,
                        );
                    } else {
                        off += 1;
                    }
                }
            }
        }
        super::update_ub_from_tile_masks_16(&masks, &mut ub, &touched);
        // Compute exact agreeing pixel count per tile for every (dir, mode) combination!
        for t_y in 0..tile_rows {
            for t_x in 0..tile_cols {
                let t = t_y * tile_cols + t_x;
                let mut exact_union = 0_u16;
                for y in t_y * 16..(t_y + 1) * 16 {
                    for x in t_x * 16..(t_x + 1) * 16 {
                        let p = y * width + x;
                        let a_row = strong_planes[0][p]
                            && y + 1 < height
                            && strong_planes[0][(y + 1) * width + x];
                        let a_col = strong_planes[1][p]
                            && x + 1 < width
                            && strong_planes[1][y * width + x + 1];
                        let agree_right = strong_planes[2][p]
                            && ((x + 1 < width
                                && y > 0
                                && strong_planes[2][(y - 1) * width + x + 1])
                                || (x + 1 < width && strong_planes[2][y * width + x + 1])
                                || (y > 0 && strong_planes[2][(y - 1) * width + x]));
                        let agree_left = strong_planes[3][p]
                            && ((x + 1 < width
                                && y + 1 < height
                                && strong_planes[3][(y + 1) * width + x + 1])
                                || (x + 1 < width && strong_planes[3][y * width + x + 1])
                                || (y + 1 < height && strong_planes[3][(y + 1) * width + x]));
                        if a_row || a_col || agree_right || agree_left {
                            exact_union += 1;
                        }
                    }
                }
                assert!(
                    ub[t] >= exact_union,
                    "tile {t}: mask popcnt {} < exact agreeing union {}",
                    ub[t],
                    exact_union
                );
            }
        }
        let mask_bound = super::eval_tile_coherence_bound(
            &mut ub.clone(),
            tile_cols,
            tile_rows,
            16,
            width,
            height,
        );
        let scalar_bound = super::eval_tile_coherence_bound(
            &mut scalar_ub,
            tile_cols,
            tile_rows,
            16,
            width,
            height,
        );
        assert!(
            mask_bound < scalar_bound,
            "256-bit tile mask bound ({mask_bound}) must be strictly tighter than scalar +2 bound ({scalar_bound}) on 4-dir overlapping patch"
        );
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies Tier A and Tier B all4_q_ready tile-union helpers and end-to-end early exits across boundaries, edge tiles, and 4-dir overlap"
    )]
    fn wave229d_tier_a_and_tier_b_all4_early_exit_exact_boundary_edge_tiles_and_overlap() {
        use super::{
            BlockUnionMask, BoundLines, EdgeCache, add_all4_segment_tier_b, covered_union,
            mark_all4_segment_tier_a,
        };
        use crate::pattern::Band;
        use crate::pattern::scan_q::{ExactLuminance, PlaneView, quantize_row};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        // 1. Direct pixel-by-pixel differential verification of Tier A (`mark_all4_segment_tier_a`)
        //    and Tier B (`add_all4_segment_tier_b`) across all 4 directions on an edge-tile frame
        //    (`104x72`: right edge bw=8, bottom edge bh=8, bottom-right corner 8x8=64 px).
        let (w_irreg, h_irreg) = (104_usize, 72_usize);
        let bcols = w_irreg.div_ceil(BAND_ROWS);
        let brows = h_irreg.div_ceil(BAND_ROWS);
        let last_bw = (w_irreg - (bcols - 1) * BAND_ROWS) as u64;
        let bl = BoundLines::new(w_irreg, h_irreg);
        for (di, lines) in bl.all.iter().enumerate() {
            for (li, &ln) in lines.iter().enumerate().step_by(3) {
                for &(from, to) in &[
                    (0, ln.length),
                    (ln.length / 5, (ln.length * 4) / 5),
                    (ln.length.saturating_sub(19), ln.length),
                ] {
                    if from >= to {
                        continue;
                    }
                    let mut ref_counts = vec![0_u16; bcols * brows];
                    for at in from..to {
                        let (x, y) = match di {
                            0 => (at, ln.row),
                            1 => (ln.column, at),
                            2 => (ln.column + at, ln.row + at),
                            _ => (ln.column - at, ln.row + at),
                        };
                        let t = (y / BAND_ROWS) * bcols + (x / BAND_ROWS);
                        ref_counts[t] += 1;
                    }
                    let mut ref_tile_area = 0_u64;
                    let mut ref_cap_total = 0_u64;
                    for (t, &c) in ref_counts.iter().enumerate() {
                        if c > 0 {
                            let by = t / bcols;
                            let bx = t % bcols;
                            let bw = BAND_ROWS.min(w_irreg - bx * BAND_ROWS) as u64;
                            let bh = BAND_ROWS.min(h_irreg - by * BAND_ROWS) as u64;
                            let cap = bw * bh;
                            ref_tile_area += cap;
                            ref_cap_total += u64::from(c).min(cap);
                        }
                    }

                    // Tier A exact match + exact boundary abort (`marked_px == limit` vs `> limit`).
                    let mut mask_ok = BlockUnionMask::new(bcols * brows);
                    let mut px_ok = 0_u64;
                    let ok = mark_all4_segment_tier_a(
                        &mut mask_ok,
                        di,
                        ln,
                        from,
                        to,
                        w_irreg,
                        h_irreg,
                        bcols,
                        last_bw,
                        &mut px_ok,
                        &|px| px > ref_tile_area,
                    );
                    assert!(ok, "Tier A must accept exact boundary di={di} li={li}");
                    assert_eq!(
                        px_ok, ref_tile_area,
                        "Tier A clipped area mismatch di={di} li={li}"
                    );
                    assert_eq!(
                        mask_ok.area_px(w_irreg, h_irreg, bcols),
                        ref_tile_area,
                        "Tier A mask area mismatch di={di} li={li}"
                    );
                    if ref_tile_area > 0 {
                        let mut mask_abort = BlockUnionMask::new(bcols * brows);
                        let mut px_abort = 0_u64;
                        let aborted = !mark_all4_segment_tier_a(
                            &mut mask_abort,
                            di,
                            ln,
                            from,
                            to,
                            w_irreg,
                            h_irreg,
                            bcols,
                            last_bw,
                            &mut px_abort,
                            &|px| px > ref_tile_area - 1,
                        );
                        assert!(
                            aborted,
                            "Tier A must abort immediately when marked_px > limit di={di} li={li}"
                        );
                    }

                    // Tier B exact match + exact boundary abort.
                    let mut ub = vec![0_u16; bcols * brows];
                    let mut touched = Vec::new();
                    let mut total_ok = 0_u64;
                    let ok_b = add_all4_segment_tier_b(
                        &mut ub,
                        &mut touched,
                        di,
                        ln,
                        from,
                        to,
                        w_irreg,
                        h_irreg,
                        bcols,
                        &mut total_ok,
                        &|px| px > ref_cap_total,
                    );
                    assert!(ok_b, "Tier B must accept exact boundary di={di} li={li}");
                    assert_eq!(
                        total_ok, ref_cap_total,
                        "Tier B total mismatch di={di} li={li}"
                    );
                    assert_eq!(
                        ub, ref_counts,
                        "Tier B per-tile counts mismatch di={di} li={li}"
                    );
                    if ref_cap_total > 0 {
                        let mut ub_ab = vec![0_u16; bcols * brows];
                        let mut touched_ab = Vec::new();
                        let mut total_ab = 0_u64;
                        let aborted_b = !add_all4_segment_tier_b(
                            &mut ub_ab,
                            &mut touched_ab,
                            di,
                            ln,
                            from,
                            to,
                            w_irreg,
                            h_irreg,
                            bcols,
                            &mut total_ab,
                            &|px| px > ref_cap_total - 1,
                        );
                        assert!(
                            aborted_b,
                            "Tier B must abort immediately when running_total > limit di={di} li={li}"
                        );
                    }
                }
            }
        }

        // Verify explicit bottom-right 8x8 corner tile (`64 px`, NOT `256 px`), and aligned
        // `touched_tiles * 256 == limit` vs `> limit` boundary.
        {
            let mut mask = BlockUnionMask::new(bcols * brows);
            let mut px = 0_u64;
            let row_ln = bl.all[0][h_irreg - 1];
            assert!(mark_all4_segment_tier_a(
                &mut mask,
                0,
                row_ln,
                w_irreg - 4,
                w_irreg,
                w_irreg,
                h_irreg,
                bcols,
                last_bw,
                &mut px,
                &|v| v > 64,
            ));
            assert_eq!(px, 64, "bottom-right 8x8 edge tile must contribute 64 px");
            // Adding a full interior tile pushes `64 + 256 = 320` over `319` immediately.
            let mut px2 = px;
            assert!(!mark_all4_segment_tier_a(
                &mut mask,
                0,
                bl.all[0][0],
                0,
                16,
                w_irreg,
                h_irreg,
                bcols,
                last_bw,
                &mut px2,
                &|v| v > 319,
            ));
            assert_eq!(px2, 320);

            // Aligned `128x128`: `touched_tiles * 256 == limit` passes, `limit - 1` aborts.
            let bl128 = BoundLines::new(128, 128);
            let mut m_eq = BlockUnionMask::new(64);
            let mut px_eq = 0_u64;
            assert!(mark_all4_segment_tier_a(
                &mut m_eq,
                0,
                bl128.all[0][0],
                0,
                64,
                128,
                128,
                8,
                16,
                &mut px_eq,
                &|v| v > 4 * 256,
            ));
            assert_eq!(px_eq, 4 * 256);
            let mut m_gt = BlockUnionMask::new(64);
            let mut px_gt = 0_u64;
            assert!(!mark_all4_segment_tier_a(
                &mut m_gt,
                0,
                bl128.all[0][0],
                0,
                64,
                128,
                128,
                8,
                16,
                &mut px_gt,
                &|v| v > 4 * 256 - 1,
            ));
        }

        // 2. End-to-end `covered_union` verification on localized 4-direction overlapping patches
        //    (aligned `128x128` AND edge-tile `136x104`), with staggered 1-pixel background spikes
        //    so `#3A` aborts and `all4_q_ready` Tier A / Tier B actually execute across both
        //    `allow_sampled = false` (`full_all4_scanned = true`) and `allow_sampled = true`.
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let crit_peer = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_wide = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        for &(width, height) in &[(256_usize, 192_usize), (264_usize, 184_usize)] {
            let band = Band::new(
                ViewingCondition::Default,
                u32::try_from(width).unwrap(),
                u32::try_from(height).unwrap(),
            );
            let mut plane = vec![cd(40); width * height];
            // Staggered 1-pixel spikes at aperiodic `(sx, sy)` positions make every `16x16` block
            // hot for `#3A` (so `#3A` aborts) without creating periodic chains on any line.
            let bc = width.div_ceil(BAND_ROWS);
            let br_rows = height.div_ceil(BAND_ROWS);
            for by in 0..br_rows {
                for bx in 0..bc {
                    let sy = (by * BAND_ROWS + ((bx * 5 + by * 7) % 14) + 1).min(height - 1);
                    let sx = (bx * BAND_ROWS + ((by * 3 + bx * 11) % 13) + 1).min(width - 1);
                    plane[sy * width + sx] = cd(140);
                    if sx + 1 < width {
                        plane[sy * width + sx + 1] = cd(10);
                    }
                }
            }
            // Dense 4-dir overlapping checkerboard/stripe patch in bottom-right `44x44` corner
            // (hits edge tiles on `136x104`).
            let y0 = height - 44;
            let x0 = width - 44;
            for y in y0..height {
                for x in x0..width {
                    plane[y * width + x] = if ((x / 2) ^ (y / 2)) & 1 == 0 {
                        cd(140)
                    } else {
                        cd(10)
                    };
                }
            }
            // Sparse horizontal strips in separate `16x16` tiles so Tier A's `marked_px` exceeds a
            // tight limit while Tier B's per-tile capped sum stays under it.
            for strip in 0..3 {
                let sy = strip * 16 + 2;
                for x in 0..48 {
                    plane[sy * width + x] = if (x / 2) & 1 == 0 { cd(140) } else { cd(10) };
                    plane[(sy + 1) * width + x] = plane[sy * width + x];
                }
            }
            let br = compute_block_ranges(&plane, width, height);
            let mut pq = vec![0_i16; plane.len()];
            quantize_row(&plane, &mut pq);
            let view = PlaneView {
                oracle: ExactLuminance::Plane(&plane),
                plane_q: Some(&pq),
            };

            // Compute exact unskipped fine strong-pixel union via `Chains::scan` across all 4 directions.
            let bands_ref = crate::bands::Bands::new(width);
            let fine_unit = super::PERIOD_UNITS / u64::from(super::CHAIN_PERIOD_UNITS);
            let mut exact_union = vec![false; width * height];
            let mut chains_ref = super::Chains::new(width, height);
            let mut samples_ref = Vec::new();
            for dir in super::DIRECTIONS {
                chains_ref.scan(dir, &plane, crit_wide, &band, &bands_ref, &mut samples_ref);
                for (px_idx, s) in chains_ref.samples.iter().enumerate() {
                    if s.pairs >= 5 && fine_unit * (u64::from(s.period()) + 1) > band.finest {
                        exact_union[px_idx] = true;
                    }
                }
            }
            let exact_px = exact_union.iter().filter(|&&b| b).count() as u64;
            assert!(
                exact_px > 500 && exact_px < (width * height) as u64 / 4,
                "{width}x{height}: unexpected exact_px={exact_px}"
            );
            let bl_check = BoundLines::new(width, height);
            let (u3a, _, _, _) = super::regularity_span_block_union(
                &br,
                width,
                height,
                crit_wide,
                &band,
                5,
                &bl_check.all,
                &bl_check.spans,
                None,
                None,
                &|px| px > exact_px + 3072,
            );
            assert_eq!(
                u3a,
                u64::MAX,
                "#3A must abort on staggered-spike frame so all4_q_ready Tier A/B is exercised"
            );

            for &limit in &[
                exact_px / 2,
                exact_px - 1,
                exact_px,
                exact_px + 256,
                exact_px + 1024,
                exact_px + 3072,
            ] {
                let exceeds = |px: u64| px > limit;
                for allow_sampled in [false, true] {
                    for needs_empty_proof in [false, true] {
                        let mut lines = None;
                        let mut marks = [Vec::new(), Vec::new()];
                        let mut cache = [EdgeCache::default(), EdgeCache::default()];
                        let ([res_p, res_w], _) = covered_union(
                            view,
                            width,
                            [crit_peer, crit_wide],
                            None,
                            &band,
                            5,
                            Some(&br),
                            needs_empty_proof,
                            allow_sampled,
                            None,
                            &mut lines,
                            &mut marks,
                            &mut cache,
                            &exceeds,
                        );
                        for (tag, res) in [("peer", &res_p.0), ("wide", &res_w.0)] {
                            if exceeds(exact_px) {
                                assert!(
                                    exceeds(res.covered as u64),
                                    "{width}x{height} {tag} limit={limit} sampled={allow_sampled} empty={needs_empty_proof}: missed bust (covered={} exact={exact_px})",
                                    res.covered
                                );
                            } else if !exceeds(res.covered as u64) {
                                assert!(
                                    res.covered > 0 || res.skipped_candidates,
                                    "{width}x{height} {tag} limit={limit}: falsely proved Empty"
                                );
                            }
                        }
                        if (!allow_sampled || band.tile == 16)
                            && let Some(bl_used) = lines.as_ref()
                        {
                            assert!(
                                bl_used.tile_ub[0].iter().all(|&v| v == 0),
                                "cached_tile_ub[0] must be zeroed after all4 Tier B"
                            );
                            assert!(
                                bl_used.tile_touched[0].is_empty(),
                                "cached_tile_touched[0] must be empty after all4 Tier B"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies column-plateau gate (any_active_col_plat) and Plan 1 single-pass wide->peer row plateau check"
    )]
    fn wave229d_col_plateau_gate_and_plan1_single_pass_wide_peer_plateau() {
        use super::{BoundLines, CleanBitset, EdgeCache, block_col_edge_ub, covered_union};
        use crate::pattern::Band;
        use crate::pattern::detector::plateau;
        use crate::pattern::scan_q::{ExactLuminance, PlaneView, quantize_row};
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        let bit_is_set = |bs: &CleanBitset, idx: usize| -> bool {
            (bs.as_words()[idx >> 6] & (1_u64 << (idx & 63))) != 0
        };
        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        // Plan 1 style pair: `rules[0]` = peer (`dark < 160`, stricter), `rules[1]` = wide (`dark = None`),
        // so `wide == 1` and `peer == 0`.
        let crit_peer = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let crit_wide = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let (width, height) = (192_usize, 96_usize);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );

        // Part A: Column-plateau gate (`any_active_col_plat == false`).
        // Wide vertical bars of width 16 on `by = 0` (`y in 0..16`, alternating `cd(140)` / `cd(10)`)
        // and irregular flat 16px blocks on `by = 2` (`y in 32..48`):
        // - Every `16x16` block is internally flat (`bmin == bmax`), so every column block has at
        //   most 3 vertical block-boundary transitions (`ub_cols <= 3 <= 2 * LEAST_PAIRS = 4` ->
        //   `any_active_col_plat == false`)!
        // - `by = 0` has genuine 2-level row plateau runs (`11` edges > `2 * LEAST_PAIRS`), and
        //   BOTH `by = 0` and `by = 2` have `>= 8` edges so `#3A` marks `3072 + 3072 = 6144 >
        //   limit_a = 5000` and aborts, forcing `check_lazy_row_plateau` /
        //   `check_all_row_plateaus_for` to run.
        let limit_a = 5000_u64;
        let exceeds_a = |px: u64| px > limit_a;
        let mut no_col_plat = vec![cd(40); width * height];
        for y in 0..16 {
            for x in 0..width {
                let bx = x / BAND_ROWS;
                no_col_plat[y * width + x] = if (bx & 1) == 0 { cd(140) } else { cd(10) };
            }
        }
        let irreg_levels = [
            cd(140),
            cd(10),
            cd(140),
            cd(140),
            cd(10),
            cd(90),
            cd(10),
            cd(140),
            cd(10),
            cd(140),
            cd(10),
            cd(140),
        ];
        for y in 32..48 {
            for x in 0..width {
                no_col_plat[y * width + x] = irreg_levels[x / BAND_ROWS];
            }
        }
        let br_no_col = compute_block_ranges(&no_col_plat, width, height);
        let mut pq_no_col = vec![0_i16; no_col_plat.len()];
        quantize_row(&no_col_plat, &mut pq_no_col);
        let view_no_col = PlaneView {
            oracle: ExactLuminance::Plane(&no_col_plat),
            plane_q: Some(&pq_no_col),
        };
        let bl_a = BoundLines::new(width, height);
        let (u3a_a, _, _, _) = super::regularity_span_block_union(
            &br_no_col,
            width,
            height,
            crit_wide,
            &band,
            5,
            &bl_a.all,
            &bl_a.spans,
            None,
            None,
            &exceeds_a,
        );
        assert_eq!(
            u3a_a,
            u64::MAX,
            "Part A must bypass #3A to exercise col-plateau gate"
        );

        for allow_sampled in [true, false] {
            let mut lines = None;
            let mut marks = [Vec::new(), Vec::new()];
            let mut cache = [EdgeCache::default(), EdgeCache::default()];
            let ([res_p, res_w], [clean_p, clean_w]) = covered_union(
                view_no_col,
                width,
                [crit_peer, crit_wide],
                None,
                &band,
                5,
                Some(&br_no_col),
                false,
                allow_sampled,
                None,
                &mut lines,
                &mut marks,
                &mut cache,
                &exceeds_a,
            );
            assert!(
                !res_p.0.any_row_plateau && !res_w.0.any_row_plateau,
                "col-plateau gate must skip row plateau check when ub_cols <= 2 * LEAST_PAIRS (sampled={allow_sampled})"
            );
            let bcols = width.div_ceil(BAND_ROWS);
            let brows = height.div_ceil(BAND_ROWS);
            assert!(
                (0..bcols).all(|bx| {
                    block_col_edge_ub(&br_no_col, height, bcols, brows, bx, crit_wide)
                        <= 2 * super::LEAST_PAIRS
                }),
                "Part A setup must have ub_cols <= 2 * LEAST_PAIRS for every column block"
            );
            assert!(
                (0..8).any(|r| plateau::has_possible_plateau_run(
                    &no_col_plat[r * width..(r + 1) * width],
                    crit_wide,
                )),
                "Part A setup must have actual row plateaus on band 0"
            );
            // Band 0 actually HAS row plateaus; skipping via col-plateau gate must NOT falsely mark
            // `no_row_plateau` or `full[0]` clean on band 0!
            assert!(
                !bit_is_set(&clean_p.as_ref().unwrap().no_row_plateau, 0)
                    && !bit_is_set(&clean_w.as_ref().unwrap().no_row_plateau, 0),
                "col-plateau gate must not falsely mark band 0 no_row_plateau (sampled={allow_sampled})"
            );
            assert!(
                !bit_is_set(&clean_p.as_ref().unwrap().full[0], 0)
                    && !bit_is_set(&clean_w.as_ref().unwrap().full[0], 0),
                "col-plateau gate must not falsely mark band 0 full[0] clean (sampled={allow_sampled})"
            );
        }

        // Part B: Plan 1 (`wide = 1`, `peer = 0`) single-pass `wide -> peer` plateau check with
        // active column plateaus (`ub_cols > 2 * LEAST_PAIRS`) and `#3A` bypassed via staggered
        // even-row spikes.
        let limit_b = (width * height) as u64 / 2;
        let exceeds_b = |px: u64| px > limit_b;
        let make_base_with_col_plat = || -> Vec<u32> {
            let mut p = vec![cd(40); width * height];
            let bc = width.div_ceil(BAND_ROWS);
            let br_rows = height.div_ceil(BAND_ROWS);
            for by in 0..br_rows {
                for bx in 0..bc {
                    // Place staggered spikes only on even rows so odd rows stay clean for tests.
                    let sy = by * BAND_ROWS + ((bx % 8) * 2);
                    let sx = bx * BAND_ROWS + 1;
                    p[sy * width + sx] = cd(140);
                    if sx + 1 < width {
                        p[sy * width + sx + 1] = cd(10);
                    }
                }
            }
            // Localized vertical stripe column on x in 176..184 (32 rows tall, alternating every
            // 2 rows -> 15 vertical edges > 2 * LEAST_PAIRS = 10 -> `any_active_col_plat == true`).
            for y in 48..80 {
                let v = if (y / 2) & 1 == 0 { cd(140) } else { cd(10) };
                for x in 176..184 {
                    p[y * width + x] = v;
                }
            }
            p
        };

        let s1_both_clean = make_base_with_col_plat();

        let mut s2_wide_only = make_base_with_col_plat();
        for x in 0..48 {
            s2_wide_only[5 * width + x] = if (x / 2) & 1 == 0 { cd(230) } else { cd(175) };
        }

        let mut s3_wide_then_peer = s2_wide_only.clone();
        for x in 0..48 {
            s3_wide_then_peer[35 * width + x] = if (x / 2) & 1 == 0 { cd(140) } else { cd(10) };
        }

        let mut s4_peer_direct = make_base_with_col_plat();
        for x in 0..48 {
            s4_peer_direct[7 * width + x] = if (x / 2) & 1 == 0 { cd(140) } else { cd(10) };
        }

        let scenarios: [(&str, Vec<u32>, bool, bool); 4] = [
            ("both_clean", s1_both_clean, false, false),
            ("wide_only_odd_row", s2_wide_only, false, true),
            ("wide_then_peer_odd_rows", s3_wide_then_peer, true, true),
            ("peer_direct_odd_row", s4_peer_direct, true, true),
        ];

        for (name, plane, exp_peer, exp_wide) in &scenarios {
            let br = compute_block_ranges(plane, width, height);
            let (u3a_b, _, _, _) = super::regularity_span_block_union(
                &br,
                width,
                height,
                crit_wide,
                &band,
                5,
                &bl_a.all,
                &bl_a.spans,
                None,
                None,
                &exceeds_b,
            );
            assert_eq!(u3a_b, u64::MAX, "{name}: Part B must bypass #3A");

            let mut pq = vec![0_i16; plane.len()];
            quantize_row(plane, &mut pq);

            let ref_peer = (0..height).any(|r| {
                plateau::has_possible_plateau_run(&plane[r * width..(r + 1) * width], crit_peer)
            });
            let ref_wide = (0..height).any(|r| {
                plateau::has_possible_plateau_run(&plane[r * width..(r + 1) * width], crit_wide)
            });
            assert_eq!(ref_peer, *exp_peer, "{name}: test setup peer expectation");
            assert_eq!(ref_wide, *exp_wide, "{name}: test setup wide expectation");

            for allow_sampled in [true, false] {
                for with_plane_q in [true, false] {
                    let view = PlaneView {
                        oracle: ExactLuminance::Plane(plane),
                        plane_q: with_plane_q.then_some(pq.as_slice()),
                    };
                    let mut lines = None;
                    let mut marks = [Vec::new(), Vec::new()];
                    let mut cache = [EdgeCache::default(), EdgeCache::default()];
                    let ([res_p, res_w], [clean_p, clean_w]) = covered_union(
                        view,
                        width,
                        [crit_peer, crit_wide],
                        None,
                        &band,
                        5,
                        Some(&br),
                        false,
                        allow_sampled,
                        None,
                        &mut lines,
                        &mut marks,
                        &mut cache,
                        &exceeds_b,
                    );
                    assert_eq!(
                        res_p.0.any_row_plateau, *exp_peer,
                        "{name} peer mismatch (sampled={allow_sampled}, plane_q={with_plane_q})"
                    );
                    assert_eq!(
                        res_w.0.any_row_plateau, *exp_wide,
                        "{name} wide mismatch (sampled={allow_sampled}, plane_q={with_plane_q})"
                    );
                    if !*exp_peer && !*exp_wide {
                        for gi in 0..height.div_ceil(BAND_ROWS) {
                            assert!(
                                bit_is_set(&clean_p.as_ref().unwrap().no_row_plateau, gi),
                                "{name} peer missing no_row_plateau[{gi}] (sampled={allow_sampled}, plane_q={with_plane_q}, cov_p={}, skip_p={}, cov_w={}, skip_w={}, nrp_p={:?}, nrp_w={:?}, full_p0={:?}, full_w0={:?})",
                                res_p.0.covered,
                                res_p.0.skipped_candidates,
                                res_w.0.covered,
                                res_w.0.skipped_candidates,
                                clean_p.as_ref().unwrap().no_row_plateau.as_words(),
                                clean_w.as_ref().unwrap().no_row_plateau.as_words(),
                                clean_p.as_ref().unwrap().full[0].as_words(),
                                clean_w.as_ref().unwrap().full[0].as_words(),
                            );
                            assert!(
                                bit_is_set(&clean_w.as_ref().unwrap().no_row_plateau, gi),
                                "{name} wide missing no_row_plateau[{gi}] (sampled={allow_sampled}, plane_q={with_plane_q}, cov_p={}, skip_p={}, cov_w={}, skip_w={})",
                                res_p.0.covered,
                                res_p.0.skipped_candidates,
                                res_w.0.covered,
                                res_w.0.skipped_candidates,
                            );
                        }
                    }
                    if *exp_wide && !*exp_peer {
                        assert!(
                            !bit_is_set(&clean_w.as_ref().unwrap().no_row_plateau, 0),
                            "{name} wide falsely set no_row_plateau[0] (sampled={allow_sampled}, plane_q={with_plane_q})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "verifies Stage-1 peer_probed==1 skip (both s0_guaranteed_zero and s0_lo..s0_hi clear) and S1WeakMode::Masked strong-probe skip against independent compact_planes"
    )]
    fn wave231c_stage1_peer_probed_clean_skip_matches_independent_bit_exact() {
        use super::{BoundLines, CompactPlanes, EdgeCache, compact_planes, covered_union};
        use crate::pattern::Band;
        use crate::pattern::frame_map::{MapRule, Tiles, compact_presence};
        use crate::pattern::scan_q::PlaneView;
        use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
        use crate::viewing_condition::ViewingCondition;

        let cd = |v: u32| v * LUMINANCE_UNITS_PER_CD_M2;
        let crit_wide = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: None,
            bright_state_contrast: None,
        };
        let crit_peer = CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2: Some(160),
            bright_state_contrast: None,
        };
        let (width, height) = (192_usize, 96_usize);
        let band = Band::new(
            ViewingCondition::Default,
            u32::try_from(width).unwrap(),
            u32::try_from(height).unwrap(),
        );
        let least = 5_u8;
        let tiles = Tiles::new(band.tile, width, height);

        // Construct a single plane exercising ALL THREE Stage-1 `peer_probed == 1` paths.
        // Place Regions 3 & 4 in rows `0..32` BEFORE Region 1 (rows `64..96`) so `covered_union`
        // probes Regions 3 & 4 FIRST before busting `exceeds` on Region 1:
        // 1. Rows `0..16` (Region 3): irregular alternating dark + bright edges (`>= 12` edges on
        //    both wide and peer, alternating short `2+2=4` and long `14+14=28` periods -> zero
        //    regular 5-pair runs -> `wide_probed == 1` AND `peer_probed == 1`, Stage 0 wrote
        //    nothing -> `s0_guaranteed_zero == true` fast `continue`!).
        // 2. Rows `16..32` (Region 4): bright (`180 <-> 230`) regular 6-pair strong stripes in
        //    cols `0..64` (`wide_probed == 2` and Stage 0 writes nonzero strong pixels ->
        //    `s0_lo < s0_hi`!) followed by irregular dark (`20 <-> 130`, `>= 12` edges, alternating
        //    `2+2=4` and `12+12=24` periods -> zero strong runs -> `peer_probed == 1`, so Stage 1
        //    MUST clear `s0_lo..s0_hi` and mark dirty!).
        // 3. Rows `64..96`, cols `0..48` (Region 1): dark-range strong fine stripes (`10..130`) so
        //    Stage 0 produces fine tiles in rows `64..96` while rows `0..32` have NO fine tiles
        //    (`S1WeakMode::None` in Stage 1).
        // 4. Rows `64..80`, cols `52..192` (Region 2): irregular dark + bright edges (`peer_probed == 1`
        //    while `s1_weak == S1WeakMode::Masked` because rows `64..80` hit fine tiles at cols `0..48`!).
        let mut plane = vec![cd(180); width * height];
        // Truly irregular widths: consecutive pair periods alternate `4, 24, 4, 26, 4, 22, ...`
        // (6x ratio >> REGULARITY_TOLERANCE), guaranteeing >= 12 edges and ZERO 5-pair regular runs.
        let irregular_widths: &[usize] = &[2, 2, 12, 12, 2, 2, 13, 13, 2, 2, 11, 11, 2, 2, 12, 12];
        // Region 3: rows 0..16 -> `wide_probed == 1 && peer_probed == 1`, `s0_guaranteed_zero == true`.
        for y in 0..16 {
            let mut x = 4_usize;
            for (idx, &w) in irregular_widths.iter().enumerate() {
                let val = if idx % 2 == 0 {
                    cd(25)
                } else if idx % 4 == 1 {
                    cd(130)
                } else {
                    cd(230)
                };
                for dx in 0..w {
                    if x + dx < width {
                        plane[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
            for k in 0..4 {
                let bx = 152 + k * 8;
                if bx + 3 < width {
                    plane[y * width + bx] = cd(230);
                    plane[y * width + bx + 1] = cd(230);
                    plane[y * width + bx + 2] = cd(185);
                    plane[y * width + bx + 3] = cd(185);
                }
            }
        }
        // Region 4: rows 16..32 -> `wide_probed == 2` (bright 6-pair strong stripes in cols 0..64)
        // + `peer_probed == 1` (irregular dark edges in cols 68..192).
        for y in 16..32 {
            for x in 0..64 {
                plane[y * width + x] = if (x / 5) % 2 == 0 { cd(180) } else { cd(230) };
            }
            let mut x = 68_usize;
            let irreg_r4: &[usize] = &[2, 2, 11, 11, 2, 2, 12, 12, 2, 2, 10, 10, 2, 2, 11, 11];
            for (idx, &w) in irreg_r4.iter().enumerate() {
                let val = if idx % 2 == 0 { cd(20) } else { cd(130) };
                for dx in 0..w {
                    if x + dx < width {
                        plane[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
        }
        // Region 1: dark fine stripes in rows 64..96, cols 0..48.
        for y in 64..96 {
            for x in 0..48 {
                plane[y * width + x] = match x % 6 {
                    0 => cd(10) + u32::try_from(y % 5).unwrap() * 100,
                    1 => cd(45),
                    2 => cd(90),
                    3 => cd(130) + u32::try_from(y % 7).unwrap() * 100,
                    4 => cd(85),
                    _ => cd(40),
                };
            }
        }
        // Region 2: rows 64..80, cols 52..192 -> irregular dark + bright edges (`S1WeakMode::Masked`).
        for y in 64..80 {
            let mut x = 52_usize;
            for (idx, &w) in irregular_widths.iter().enumerate() {
                let val = if idx % 2 == 0 {
                    cd(20)
                } else if idx % 4 == 1 {
                    cd(135)
                } else {
                    cd(225)
                };
                for dx in 0..w {
                    if x + dx < width {
                        plane[y * width + x + dx] = val;
                    }
                }
                x += w;
            }
        }

        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        let mut block_ranges = vec![(u32::MAX, 0_u32); block_cols * block_rows];
        for y in 0..height {
            for x in 0..width {
                let v = plane[y * width + x];
                let b = (y / BAND_ROWS) * block_cols + (x / BAND_ROWS);
                block_ranges[b].0 = block_ranges[b].0.min(v);
                block_ranges[b].1 = block_ranges[b].1.max(v);
            }
        }

        let view = PlaneView::exact(&plane);
        let exceeds = |px: u64| px > 1200;

        for chk in [false, true] {
            for record_runs in [false, true] {
                let mut lines = Some(BoundLines::new(width, height));
                let mut marks = [Vec::new(), Vec::new()];
                let mut caches = [EdgeCache::default(), EdgeCache::default()];
                let _ = covered_union(
                    view,
                    width,
                    [crit_wide, crit_peer],
                    None,
                    &band,
                    least,
                    Some(&block_ranges),
                    false,
                    false,
                    None,
                    &mut lines,
                    &mut marks,
                    &mut caches,
                    &exceeds,
                );
                let bl = lines.as_mut().unwrap();
                assert_eq!(
                    bl.rm_q.valid_least, least,
                    "covered_union must set valid_least"
                );
                let r3_probed = (0..16).any(|r| {
                    let l = &bl.rm_q.row_lanes[r];
                    !l.ambig
                        && l.peer_idx != u32::MAX
                        && l.wide_probed() == 1
                        && l.peer_probed() == 1
                });
                let r4_probed = (16..32).any(|r| {
                    let l = &bl.rm_q.row_lanes[r];
                    !l.ambig
                        && l.peer_idx != u32::MAX
                        && l.wide_probed() == 2
                        && l.peer_probed() == 1
                });
                assert!(
                    r3_probed,
                    "expected Region 3 (rows 0..16) to hit wide_probed==1 && peer_probed==1"
                );
                assert!(
                    r4_probed,
                    "expected Region 4 (rows 16..32) to hit wide_probed==2 && peer_probed==1"
                );

                bl.record_strong_runs = record_runs;
                let mut compact_pair = CompactPlanes::default();
                let mut fine_mask = Vec::new();
                let any_s0 = compact_planes(
                    &mut compact_pair,
                    width,
                    view,
                    crit_wide,
                    &band,
                    &caches[0],
                    bl,
                    least,
                    chk,
                    None,
                    Some(&block_ranges),
                    None,
                    Some(&mut fine_mask),
                    false,
                    Some(&exceeds),
                );
                assert!(any_s0, "Stage 0 must detect Region 1 fine stripes");
                // Confirm Stage 0 wrote nonzero strong pixels in Region 4 (so Stage 1 must clear them).
                let r4_had_s0 = (16..32).any(|r| {
                    let (lo, hi) = bl.s0_span[0][r];
                    lo < hi
                });
                assert!(
                    r4_had_s0,
                    "Stage 0 must write nonzero strong pixels in Region 4"
                );

                let rule = MapRule {
                    strong_pairs: least,
                    finest: band.finest,
                    checkerboards_exempt: chk,
                    dot_pitch: None,
                };
                let mut prior = None;
                let _ = compact_presence(
                    &compact_pair,
                    tiles,
                    width,
                    rule,
                    &mut prior,
                    &[],
                    Some(&fine_mask),
                    true,
                );

                let mut dirty = vec![false; tiles.count()];
                let _ = compact_planes(
                    &mut compact_pair,
                    width,
                    view,
                    crit_peer,
                    &band,
                    &caches[1],
                    bl,
                    least,
                    chk,
                    Some((&caches[0], dirty.as_mut_slice())),
                    Some(&block_ranges),
                    None,
                    Some(&mut fine_mask),
                    false,
                    Some(&exceeds),
                );
                // Confirm Region 4 pixels were cleared to 0 on output[0] and strong runs cleared.
                for r in 16..32 {
                    let row = &compact_pair[0][r * width..(r + 1) * width];
                    assert!(
                        row.iter().all(|&v| v == 0),
                        "chk={chk} record_runs={record_runs}: row {r} must be cleared to 0 by Stage 1 peer_probed==1 skip"
                    );
                    if record_runs {
                        assert_eq!(
                            bl.line_strong_range[0][r].1, 0,
                            "row {r} strong run count must be cleared to 0"
                        );
                    }
                }

                let (drop_pair, mapped_pair, pres_pair) = compact_presence(
                    &compact_pair,
                    tiles,
                    width,
                    rule,
                    &mut prior,
                    &dirty,
                    None,
                    false,
                );

                // Independent fresh Stage 0 scan directly for `crit_peer`.
                let mut bl_ref = BoundLines::new(width, height);
                let mut cache_ref = EdgeCache::default();
                cache_ref.reset(&bl_ref);
                let mut compact_ref = CompactPlanes::default();
                let mut fine_ref = Vec::new();
                let _ = compact_planes(
                    &mut compact_ref,
                    width,
                    view,
                    crit_peer,
                    &band,
                    &cache_ref,
                    &mut bl_ref,
                    least,
                    chk,
                    None,
                    Some(&block_ranges),
                    None,
                    Some(&mut fine_ref),
                    false,
                    Some(&exceeds),
                );
                let (drop_ref, mapped_ref, pres_ref) = compact_presence(
                    &compact_ref,
                    tiles,
                    width,
                    rule,
                    &mut None,
                    &[],
                    Some(&fine_ref),
                    false,
                );

                assert_eq!(
                    mapped_pair, mapped_ref,
                    "chk={chk} record_runs={record_runs}: mapped mismatch"
                );
                assert_eq!(
                    drop_pair.either, drop_ref.either,
                    "chk={chk} record_runs={record_runs}: dropped.either mismatch"
                );
                assert_eq!(
                    drop_pair.incoherent, drop_ref.incoherent,
                    "chk={chk} record_runs={record_runs}: dropped.incoherent mismatch"
                );
                assert_eq!(
                    pres_pair, pres_ref,
                    "chk={chk} record_runs={record_runs}: packed presence mismatch"
                );
            }
        }
    }

    #[test]
    fn deposit_sampled_run_into_tiles_side16_matches_general() {
        for (width, height) in [(64_usize, 64_usize), (97, 73), (131, 83)] {
            let tile_cols = width.div_ceil(16);
            let tile_rows = height.div_ceil(16);
            let n_tiles = tile_cols * tile_rows;
            let bl = super::BoundLines::new(width, height);
            let mut fast = vec![0_u16; n_tiles];
            let mut general = vec![0_u16; n_tiles];
            for (di, lines) in bl.all.iter().enumerate() {
                for (slot, &ln) in lines.iter().enumerate() {
                    if ln.length == 0 {
                        continue;
                    }
                    let spans = [
                        (0, ln.length),
                        (0, 1.min(ln.length)),
                        (15.min(ln.length), 17.min(ln.length)),
                        (16.min(ln.length), ln.length),
                        (
                            3.min(ln.length),
                            ln.length.saturating_sub(2).max(3.min(ln.length)),
                        ),
                    ];
                    for &(from, to) in &spans {
                        if from >= to {
                            continue;
                        }
                        fast.fill(0);
                        general.fill(0);
                        super::deposit_sampled_run_into_tiles(
                            &mut fast, di, ln, slot, from, to, 16, tile_cols, height,
                        );
                        super::deposit_sampled_run_into_tiles_general(
                            &mut general,
                            di,
                            ln,
                            slot,
                            from,
                            to,
                            16,
                            tile_cols,
                            height,
                        );
                        assert_eq!(
                            fast, general,
                            "{width}x{height} di={di} slot={slot} [{from}..{to})"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn line_seg_mask_side16_matches_general() {
        for (width, height) in [(64_usize, 64_usize), (97, 73), (131, 83)] {
            let tile_cols = width.div_ceil(16);
            let tile_rows = height.div_ceil(16);
            let n_tiles = tile_cols * tile_rows;
            let words = n_tiles.div_ceil(64);
            let mut masks = Vec::new();
            // Sparse single-tile masks, checkerboard, and pseudo-random mask.
            for &t in &[0_usize, 1, tile_cols, tile_cols + 1, n_tiles - 1] {
                let mut m = vec![0_u64; words];
                m[t >> 6] |= 1_u64 << (t & 63);
                masks.push(m);
            }
            let mut prng = vec![0_u64; words];
            let mut s = 0xD1B5_4A32_D192_ED03_u64;
            for w in &mut prng {
                s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                *w = s;
            }
            masks.push(prng);

            let bl = super::BoundLines::new(width, height);
            for (mi, fine_mask) in masks.iter().enumerate() {
                for (di, dir) in DIRECTIONS.iter().copied().enumerate() {
                    for (slot, &ln) in bl.all[di].iter().enumerate() {
                        let fast =
                            super::line_seg_mask(dir, ln, width, height, 16, tile_cols, fine_mask);
                        let general = if ln.length > 2048 {
                            ([u64::MAX, u64::MAX], true)
                        } else {
                            super::line_seg_mask_general(
                                dir, ln, width, height, 16, tile_cols, fine_mask,
                            )
                        };
                        assert_eq!(
                            fast, general,
                            "{width}x{height} mi={mi} dir={dir:?} slot={slot}"
                        );
                    }
                }
            }
        }
    }
}
