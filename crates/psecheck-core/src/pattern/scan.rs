//! The scan: edges and chains of stripes along every line of four directions.
//!
//! `docs/architecture/pattern-model.md`, section "Scan", is the design, and
//! `docs/adr/0096-find-patterns-by-chains-of-edges-along-scan-lines.md` the decision. Each line
//! is scanned on its own and writes only the samples on it, and every pixel lies on one line of
//! each direction, so the lines of a direction can be scanned in any order.

use super::band::{Band, CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use crate::rule_set::CriticalDifference;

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

/// What a chain writes to one sample of its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChainSample {
    /// The stripe pairs of the chain, at most 255. 0 where no chain was kept.
    pub(crate) pairs: u8,
    /// Bit 0: the sample's stripe is light. Bit 1: the chain is even.
    flags: u8,
    /// The distance to the first sample of the sample's stripe, at most 255.
    pub(crate) to_start: u8,
    /// The distance to the last sample of the sample's stripe, at most 255.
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
}

/// The work buffers of one line, kept between lines.
#[derive(Debug, Default)]
pub(crate) struct LineScratch {
    samples: Vec<u32>,
    edges: Vec<Edge>,
}

/// Finds the edges of `samples` into `edges`, with the frame's edge as an edge at the first
/// sample and one past the last sample, each of the sense that alternates with its neighbour.
/// A line without an edge gets none.
fn find_edges(samples: &[u32], critical: CriticalDifference, edges: &mut Vec<Edge>) {
    edges.clear();
    let Some((&first, rest)) = samples.split_first() else {
        return;
    };
    // The slot at the front is for the frame's edge.
    edges.push(Edge {
        at: 0,
        rising: false,
    });
    let (mut lowest, mut highest) = (first, first);
    // None until the first edge, then whether the current stripe is light, with its extreme.
    let mut stripe: Option<(bool, u32)> = None;
    for (offset, &value) in rest.iter().enumerate() {
        let at = offset + 1;
        match stripe {
            None => {
                lowest = lowest.min(value);
                highest = highest.max(value);
                if critical.is_reached(lowest, value) {
                    edges.push(Edge { at, rising: true });
                    stripe = Some((true, value));
                } else if critical.is_reached(value, highest) {
                    edges.push(Edge { at, rising: false });
                    stripe = Some((false, value));
                }
            }
            Some((true, extreme)) => {
                if value > extreme {
                    stripe = Some((true, value));
                } else if critical.is_reached(value, extreme) {
                    edges.push(Edge { at, rising: false });
                    stripe = Some((false, value));
                }
            }
            Some((false, extreme)) => {
                if value < extreme {
                    stripe = Some((false, value));
                } else if critical.is_reached(extreme, value) {
                    edges.push(Edge { at, rising: true });
                    stripe = Some((true, value));
                }
            }
        }
    }
    if edges.len() == 1 {
        edges.clear();
        return;
    }
    edges[0].rising = !edges[1].rising;
    let last = edges[edges.len() - 1].rising;
    edges.push(Edge {
        at: samples.len(),
        rising: !last,
    });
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

/// Splits the edges into chains and writes each chain that is kept to `out`, one entry per
/// sample of the line.
fn write_chains(edges: &[Edge], limits: ChainLimits, out: &mut [ChainSample]) {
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
    let (mut start, mut end) = (0, 0);
    while end + 1 < count {
        let next = end + 1;
        let mut restart = None;
        if next - start >= 2 {
            let next_period = period(edges, next);
            if !(SHORTEST_PERIOD_STEPS..=limits.longest).contains(&next_period) {
                restart = Some(next - 1);
            } else if next - start >= 3 && !joins(next) {
                restart = Some(next - 2);
            }
        }
        if let Some(restart) = restart {
            keep(edges, start, end, limits, out);
            start = restart;
        }
        end = next;
    }
    keep(edges, start, end, limits, out);
}

/// Writes the chain of edges `start..=end` to the samples from its first edge up to and not
/// including its last, when it has [`LEAST_PAIRS`] or more and its mean period is not above the
/// coarse limit. A sample keeps the chain with more pairs, and on a tie the one before.
fn keep(edges: &[Edge], start: usize, end: usize, limits: ChainLimits, out: &mut [ChainSample]) {
    let length = end - start + 1;
    let pairs = length / 2;
    if pairs < LEAST_PAIRS {
        return;
    }
    let span = u64::try_from(edges[end].at - edges[start].at).expect("a line fits in 64 bits");
    let intervals = u64::try_from(length - 1).expect("a line fits in 64 bits");
    let twice_span = 2 * span * limits.step;
    if twice_span > limits.coarsest * intervals {
        return;
    }
    let period =
        u16::try_from(twice_span / ((PERIOD_UNITS / u64::from(CHAIN_PERIOD_UNITS)) * intervals))
            .unwrap_or(u16::MAX);
    let even = (start + 3..=end).all(|index| {
        within(
            self::period(edges, index),
            self::period(edges, index - 1),
            EVEN_TOLERANCE,
        )
    });
    let pairs = u8::try_from(pairs).unwrap_or(u8::MAX);
    for stripe in start..end {
        let (from, to) = (edges[stripe].at, edges[stripe + 1].at);
        let flags = if edges[stripe].rising { LIGHT } else { 0 } | if even { EVEN } else { 0 };
        for (offset, sample) in out[from..to].iter_mut().enumerate() {
            if pairs > sample.pairs {
                *sample = ChainSample {
                    pairs,
                    flags,
                    to_start: u8::try_from(offset).unwrap_or(u8::MAX),
                    to_end: u8::try_from(to - 1 - from - offset).unwrap_or(u8::MAX),
                    period,
                };
            }
        }
    }
}

/// The chains of one line of samples.
fn scan_line(
    samples: &[u32],
    critical: CriticalDifference,
    limits: ChainLimits,
    edges: &mut Vec<Edge>,
    out: &mut [ChainSample],
) {
    find_edges(samples, critical, edges);
    write_chains(edges, limits, out);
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

/// The chains of every line of `direction` over the luminance plane `luminance`, written to
/// `out`, one entry per pixel in row order.
pub(crate) fn scan(
    luminance: &[u32],
    width: usize,
    direction: Direction,
    critical: CriticalDifference,
    band: &Band,
    scratch: &mut LineScratch,
    out: &mut [ChainSample],
) {
    let height = luminance.len() / width;
    let limits = ChainLimits::new(direction, band);
    out.fill(ChainSample::default());
    let mut line_out: Vec<ChainSample> = Vec::new();
    for line in lines(direction, width, height) {
        let pixel = |at: usize| match direction {
            Direction::Rows | Direction::Columns | Direction::DownRight => {
                let (column, row) = match direction {
                    Direction::Rows => (line.column + at, line.row),
                    Direction::Columns => (line.column, line.row + at),
                    _ => (line.column + at, line.row + at),
                };
                row * width + column
            }
            Direction::DownLeft => (line.row + at) * width + line.column - at,
        };
        scratch.samples.clear();
        scratch
            .samples
            .extend((0..line.length).map(|at| luminance[pixel(at)]));
        line_out.clear();
        line_out.resize(line.length, ChainSample::default());
        scan_line(
            &scratch.samples,
            critical,
            limits,
            &mut scratch.edges,
            &mut line_out,
        );
        if scratch.edges.is_empty() {
            continue;
        }
        for (at, &sample) in line_out.iter().enumerate() {
            if sample.pairs > 0 {
                out[pixel(at)] = sample;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ChainLimits, ChainSample, Direction, Edge, find_edges, scan_line, within};
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    use crate::rule_set::CriticalDifference;

    /// The critical difference of ITU-R, Ofcom and ISO on SDR content.
    const CRITICAL: CriticalDifference = CriticalDifference {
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
    fn an_edge_needs_the_critical_difference_from_the_stripes_extreme() {
        let mut edges = Vec::new();
        // 19.99 cd/m2 apart: no edge.
        find_edges(&[cd(30), cd(50) - 1, cd(30)], CRITICAL, &mut edges);
        assert_eq!(edges, [] as [Edge; 0]);
        // 20 cd/m2 apart: an edge at each change, and the frame's edge at both ends.
        find_edges(&[cd(30), cd(50), cd(30)], CRITICAL, &mut edges);
        let senses: Vec<(usize, bool)> = edges.iter().map(|edge| (edge.at, edge.rising)).collect();
        assert_eq!(senses, [(0, false), (1, true), (2, false), (3, true)]);
        // A soft rise makes its edge where it has left the dark extreme by 20 cd/m2.
        find_edges(&[0, cd(10), cd(19), cd(25), cd(200)], CRITICAL, &mut edges);
        assert_eq!(
            edges[1],
            Edge {
                at: 3,
                rising: true
            }
        );
        // A darker stripe at 160 cd/m2 makes no edge on SDR content under ITU-R.
        find_edges(&[cd(160), cd(255), cd(160)], CRITICAL, &mut edges);
        assert_eq!(edges, [] as [Edge; 0]);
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
}
