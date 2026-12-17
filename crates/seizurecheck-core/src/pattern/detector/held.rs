//! Stationary observations that share the same repeated luminance plane.
//! Whole-stripe extrema include outliers inside a stripe. See
//! `docs/adr/0283-measure-full-frame-textured-stripes-in-held-pictures.md`.

#![deny(clippy::float_arithmetic)]

mod dots;

use super::DetectorKey;
use crate::pattern::area::PixelStats;
use crate::pattern::band::{Band, CHAIN_PERIOD_UNITS, PERIOD_UNITS};
use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
use crate::rule_set::CriticalDifference;
use dots::Dots;
pub(super) use dots::Native;

#[derive(Clone, Copy)]
struct Range {
    min: u32,
    max: u32,
    max_below_cutoff: Option<u32>,
}

impl Range {
    const EMPTY: Self = Self {
        min: u32::MAX,
        max: 0,
        max_below_cutoff: None,
    };

    fn sample(value: u32, cutoff: Option<u32>) -> Self {
        Self {
            min: value,
            max: value,
            max_below_cutoff: cutoff.filter(|&level| value < level).map(|_| value),
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
            max_below_cutoff: self.max_below_cutoff.max(other.max_below_cutoff),
        }
    }

    fn rises_to(self, other: Self, critical: CriticalDifference) -> Option<bool> {
        if self.below(other, critical) {
            Some(true)
        } else if other.below(self, critical) {
            Some(false)
        } else {
            None
        }
    }

    /// Whether every light value clears every dark value under the rule. If the dark
    /// stripe straddles the rule's HDR cutoff, check both branches at their closest levels.
    fn below(self, light: Self, critical: CriticalDifference) -> bool {
        self.max < light.min
            && critical.is_reached(self.max, light.min)
            && self
                .max_below_cutoff
                .is_none_or(|dark| dark == self.max || critical.is_reached(dark, light.min))
    }
}

/// A repeated picture, including one with no eligible stationary observation. A frame change breaks the
/// sequence even if a later picture has exactly the same stripes.
#[derive(Clone, Default, Debug)]
pub(super) struct Hold {
    last: u32,
    observation: Option<Observation>,
    onset: u32,
}

#[derive(Clone, Debug)]
pub(super) enum Observation {
    Stripes(PixelStats),
    Dots(Dots),
}

impl Hold {
    pub(super) fn is_continuing(&self, number: u32) -> bool {
        self.last == number - 1
    }

    pub(super) fn repeat(
        &mut self,
        number: u32,
        plane: &[u32],
        width: usize,
        key: DetectorKey,
        band: &Band,
        pairs: &[u8],
    ) {
        if self.last != number - 1 {
            self.onset = number - 1;
            self.observation = stripes(plane, width, key, band, self.onset)
                .map(Observation::Stripes)
                .or_else(|| {
                    Dots::measure(plane, width, key, band, pairs, self.onset).map(Observation::Dots)
                });
        }
        self.last = number;
    }

    pub(super) fn at(&mut self, number: u32) -> Option<&mut Observation> {
        self.observation
            .as_mut()
            .filter(|_| (self.onset..=self.last).contains(&number))
    }
}

fn stripes(
    plane: &[u32],
    width: usize,
    key: DetectorKey,
    band: &Band,
    onset: u32,
) -> Option<PixelStats> {
    let cutoff = key
        .critical_difference
        .darker_state_below_cd_m2
        .and_then(|level| level.checked_mul(LUMINANCE_UNITS_PER_CD_M2));
    let mut columns = vec![Range::EMPTY; width];
    let mut rows = Vec::with_capacity(plane.len() / width);
    for line in plane.chunks_exact(width) {
        let mut row = Range::EMPTY;
        for (column, &value) in columns.iter_mut().zip(line) {
            let sample = Range::sample(value, cutoff);
            *column = column.union(sample);
            row = row.union(sample);
        }
        rows.push(row);
    }
    let (pairs, period) = axis(&columns, key, band).or_else(|| axis(&rows, key, band))?;
    let pixels = u64::try_from(plane.len()).expect("pixel count fits in u64");
    Some(PixelStats {
        pixels,
        pairs,
        shortest: period,
        longest: period,
        even: pixels,
        onset,
    })
}

/// For each aligned block of one stripe width, the range from its start through each
/// line and from each line through its end. Any stripe with another phase overlaps
/// at most two blocks, so checking all its samples needs two reads.
struct Blocks {
    prefixes: Vec<Range>,
    suffixes: Vec<Range>,
}

impl Blocks {
    fn new(lines: &[Range], width: usize) -> Self {
        let mut prefixes = lines.to_vec();
        let mut suffixes = lines.to_vec();
        for (prefix, suffix) in prefixes.chunks_mut(width).zip(suffixes.chunks_mut(width)) {
            let mut left = Range::EMPTY;
            let mut right = Range::EMPTY;
            for (p, s) in prefix.iter_mut().zip(suffix.iter_mut().rev()) {
                left = left.union(*p);
                right = right.union(*s);
                *p = left;
                *s = right;
            }
        }
        Self { prefixes, suffixes }
    }

    fn alternating(&self, first: usize, width: usize, critical: CriticalDifference) -> bool {
        let length = self.prefixes.len();
        let mut previous = self.prefixes[first - 1];
        let mut textured = previous.min != previous.max;
        let mut last_rise = None;
        for start in (first..length).step_by(width) {
            let end = start.saturating_add(width).min(length);
            let stripe = if end == length {
                self.suffixes[start]
            } else {
                self.suffixes[start].union(self.prefixes[end - 1])
            };
            let Some(rises) = previous.rises_to(stripe, critical) else {
                return false;
            };
            if Some(rises) == last_rise {
                return false;
            }
            textured |= stripe.min != stripe.max;
            previous = stripe;
            last_rise = Some(rises);
        }
        textured
    }
}

fn axis(lines: &[Range], key: DetectorKey, band: &Band) -> Option<(u32, u32)> {
    let critical = key.critical_difference;
    let edges: Vec<_> = lines
        .windows(2)
        .enumerate()
        .filter_map(|(i, p)| p[0].rises_to(p[1], critical).map(|_| i + 1))
        .collect();
    let &first = edges.first()?;
    let max_width = lines.len() / (2 * usize::from(key.least_pairs.max(1)));
    // Try the most pairs first. Widths dividing half the image span are the only
    // ones that can show a whole number of periods. A boundary inside a textured
    // stripe is only a possible phase and need not separate two whole stripes.
    for width in first..=max_width {
        let period = 2 * width;
        let units = u64::try_from(period).expect("a frame dimension fits in u32") * PERIOD_UNITS;
        if !lines.len().is_multiple_of(period) || !(band.finest..=band.coarsest).contains(&units) {
            continue;
        }
        let ranges = Blocks::new(lines, width);
        if edges
            .iter()
            .copied()
            .take_while(|&edge| edge <= width)
            .any(|phase| ranges.alternating(phase, width, critical))
        {
            let count = u32::try_from(lines.len() / period).expect("a frame dimension fits in u32");
            let period = u32::try_from(period).expect("a frame dimension fits in u32");
            return Some((count, period.saturating_mul(CHAIN_PERIOD_UNITS)));
        }
    }
    None
}
