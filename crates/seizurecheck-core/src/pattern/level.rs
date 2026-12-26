//! The level of each pattern pixel's stripe along its primary direction. A stripe of two samples
//! uses their mean unless their difference reaches the rule set's critical difference.
//! A single sample needs agreeing neighbours. Wider stripes average their interior.
//! See `docs/adr/0239-follow-pulsing-stripes-two-samples.md`.

use super::frame_map::MapPixel;
use super::motion::Moved;
use super::scan::{DIRECTIONS, OUT_OF_REACH, steps};
use crate::rule_set::CriticalDifference;

/// No level where an end is out of reach or a narrow stripe fails its sample agreement.
pub(crate) const NO_LEVEL: u32 = u32::MAX;

/// The samples left out at each end of a stripe. An edge lies at the middle between its two
/// stripes, so the first sample of a stripe lies on a soft edge's slope; the next one lies past
/// a slope of two pixels.
// With none, slow drifts of narrow stripes with soft edges read as pulses; with 2, stripes of 4
// samples that pulse stay stationary. `docs/adr/0226-a-tile-whose-stripes-step-one-way-and-back-is-changing.md`
// has the measurement.
const TRIM: u8 = 1;

/// Exact 64-bit reciprocal multipliers `ceil(2^64 / d)` for `d in 2..=256`.
///
/// For any `sum <= d * u32::MAX` (`< 2^40`) and `r = (d - (2^64 % d)) % d < 2^8`,
/// `sum * r < 2^48 < 2^64`, so `((u128::from(sum) * u128::from(RECIP[d])) >> 64)` equals
/// `sum / d` bit-for-bit across all valid stripe means.
const RECIP: [u64; 257] = {
    let mut table = [0_u64; 257];
    let mut d = 2_usize;
    while d <= 256 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "for d >= 2, ceil(2^64 / d) <= 2^63 < u64::MAX"
        )]
        {
            table[d] = (1_u128 << 64).div_ceil(d as u128) as u64;
        }
        d += 1;
    }
    table
};

#[inline]
fn mean_u32(sum: u64, samples: usize) -> u32 {
    if samples == 1 {
        u32::try_from(sum).expect("a mean of u32 values")
    } else if let Some(&recip) = RECIP.get(samples) {
        u32::try_from((u128::from(sum) * u128::from(recip)) >> 64).expect("a mean of u32 values")
    } else {
        let denom = u64::try_from(samples).expect("a stripe's samples");
        u32::try_from(sum / denom).expect("a mean of u32 values")
    }
}

/// A stripe of one frame: its first and last pixel, the direction its line runs in and whether it
/// is a light one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StripeKey {
    pub(super) first: usize,
    pub(super) last: usize,
    pub(super) direction: usize,
    pub(super) light: bool,
}

/// What was found out for the last stripe on each line of a band, so that its other pixels need
/// not find it out again. Two lines can share a place. The key names the whole stripe, so that
/// costs time and changes no result.
#[derive(Debug)]
pub(super) struct StripeMemo<T> {
    found: Vec<Option<(StripeKey, T)>>,
    lines: usize,
}

impl<T: Copy> StripeMemo<T> {
    pub(super) const fn new(lines: usize) -> Self {
        Self {
            found: Vec::new(),
            lines,
        }
    }

    /// Forgets the stripes of the band before. The places are made at the first use, because
    /// most bands need none.
    fn reset(&mut self, lines: usize) {
        self.found.clear();
        self.lines = lines;
    }

    /// What `find` gives for the stripe `key` through the pixel at `column` and `row`.
    pub(super) fn of(
        &mut self,
        key: StripeKey,
        (column, row): (usize, usize),
        find: impl FnOnce() -> T,
    ) -> T {
        if self.found.is_empty() {
            self.found.resize(self.lines, None);
        }
        let (across, down) = DIRECTIONS[key.direction].along();
        let line = match (across, down) {
            (_, 0) => 0,
            (0, _) => column,
            _ if across == down => (column + self.lines - row % self.lines) % self.lines,
            _ => (column + row) % self.lines,
        };
        let place = &mut self.found[line];
        if let Some((found, value)) = *place
            && found == key
        {
            return value;
        }
        let value = find();
        *place = Some((key, value));
        value
    }
}

/// The levels of the stripes of one band of rows, taken pixel by pixel in the order of the band.
/// A pixel whose stripe holds the pixel one sample back along its line takes that pixel's level,
/// so the samples of a stripe are added up once for the pixels of one line in one band.
pub(crate) struct Levels {
    /// The levels of the row before and of this row, by column.
    rows: [Vec<u32>; 2],
    /// The row whose levels the second of `rows` holds.
    row: usize,
    width: usize,
    height: usize,
    first_row: usize,
    critical: CriticalDifference,
    peer_cutoff: u32,
    peer_critical: Option<CriticalDifference>,
    any_peer_diverge: bool,
    /// Where the stripes came from that moved too far for a match at two samples.
    pub(super) moved: StripeMemo<Option<Moved>>,
    /// Whether a stripe near one of the band keeps a darker level, or a brighter one.
    pub(super) kept: [StripeMemo<bool>; 2],
}

impl Levels {
    /// The levels of the band from row `first_row` of a frame of `width` by `height` pixels,
    /// none taken yet.
    pub(crate) fn new(
        width: usize,
        height: usize,
        first_row: usize,
        critical: CriticalDifference,
    ) -> Self {
        Self {
            rows: [vec![NO_LEVEL; width], vec![NO_LEVEL; width]],
            row: first_row,
            width,
            height,
            first_row,
            critical,
            peer_cutoff: u32::MAX,
            peer_critical: None,
            any_peer_diverge: false,
            moved: StripeMemo::new(width),
            kept: [StripeMemo::new(width), StripeMemo::new(width)],
        }
    }

    /// Resets the band buffers for another band starting at `first_row`, reusing
    /// the backing row allocations across bands on a worker thread.
    pub(crate) fn reset(
        &mut self,
        width: usize,
        height: usize,
        first_row: usize,
        critical: CriticalDifference,
    ) {
        for row in &mut self.rows {
            row.resize(width, NO_LEVEL);
            row.fill(NO_LEVEL);
        }
        self.row = first_row;
        self.width = width;
        self.height = height;
        self.first_row = first_row;
        self.critical = critical;
        self.peer_cutoff = u32::MAX;
        self.peer_critical = None;
        self.any_peer_diverge = false;
        self.moved.reset(width);
        for kept in &mut self.kept {
            kept.reset(width);
        }
    }

    /// Configures an optional peer critical difference to watch for any level disagreement
    /// at or above `cutoff` during this band.
    pub(crate) fn set_peer_watch(&mut self, watch: Option<(u32, CriticalDifference)>) {
        if let Some((cutoff, crit)) = watch {
            self.peer_cutoff = cutoff;
            self.peer_critical = Some(crit);
        } else {
            self.peer_cutoff = u32::MAX;
            self.peer_critical = None;
        }
        self.any_peer_diverge = false;
    }

    /// Whether any `stripe_level` evaluation since [`Self::reset`] / [`Self::set_peer_watch`]
    /// disagreed with the watched peer critical difference.
    pub(crate) const fn any_peer_diverge(&self) -> bool {
        self.any_peer_diverge
    }

    /// Prepares row state for `row` once before per-column [`Self::of_in_row`] /
    /// [`Self::skip_in_row`] calls.
    #[inline]
    pub(crate) fn begin_row(&mut self, row: usize) {
        self.advance(row);
    }

    /// Like [`Self::of`], assuming [`Self::begin_row`] was already called for `row`.
    #[inline]
    pub(crate) fn of_in_row(
        &mut self,
        luminance: &[u32],
        map: &[MapPixel],
        here: MapPixel,
        column: usize,
        row: usize,
    ) -> u32 {
        debug_assert_eq!(self.row, row);
        let level = self.stripe_level(luminance, map, here, column, row);
        self.rows[1][column] = level;
        level
    }

    /// Like [`Self::skip`], assuming [`Self::begin_row`] was already called for `row`.
    #[inline]
    pub(crate) fn skip_in_row(&mut self, column: usize) {
        self.rows[1][column] = NO_LEVEL;
    }

    /// The level of the stripe of the pixel `here` at `column` and `row` of the frame whose map is
    /// `map` and luminance `luminance`, or [`NO_LEVEL`]. The pixels of the band must come in
    /// order, each once.
    pub(crate) fn of(
        &mut self,
        luminance: &[u32],
        map: &[MapPixel],
        here: MapPixel,
        column: usize,
        row: usize,
    ) -> u32 {
        self.advance(row);
        let level = self.stripe_level(luminance, map, here, column, row);
        self.rows[1][column] = level;
        level
    }

    /// Records that the pixel at `column` and `row` takes no level.
    pub(crate) fn skip(&mut self, column: usize, row: usize) {
        self.advance(row);
        self.rows[1][column] = NO_LEVEL;
    }

    /// Records that no pixel in `range` of `row` takes a level.
    pub(crate) fn skip_range(&mut self, row: usize, range: core::ops::Range<usize>) {
        self.advance(row);
        self.rows[1][range].fill(NO_LEVEL);
    }

    /// Records that no pixel of `row` takes a level.
    pub(crate) fn skip_row(&mut self, row: usize) {
        self.advance(row);
        self.rows[1].fill(NO_LEVEL);
    }

    /// Rotate before lookup so column zero cannot read two rows back.
    /// See `docs/adr/0272-rotate-stripe-level-rows-before-reading.md`.
    fn advance(&mut self, row: usize) {
        if row != self.row {
            self.rows.swap(0, 1);
            self.row = row;
        }
    }

    /// The level of a stripe of one or two samples, from `first` to `last`, or `None` for a wider
    /// one. `sides` gives the samples beside a stripe of one, if the frame has both.
    ///
    /// While a drifting slope makes the samples beside a single one critically different, it gives
    /// no level. See docs/adr/0244-count-single-sample-pulses.md. As a soft edge drifts through a
    /// sample, a critically different pair does not give one level for the stripe (ADR 0239).
    #[inline]
    fn short_stripe(
        &mut self,
        luminance: &[u32],
        here: MapPixel,
        [first, last]: [usize; 2],
        sides: impl FnOnce() -> Option<[usize; 2]>,
    ) -> Option<u32> {
        let (compared, level) = match here.stripe_width() {
            0 => {
                let Some(sides) = sides() else {
                    return Some(NO_LEVEL);
                };
                (sides.map(|side| luminance[side]), luminance[first])
            }
            1 => {
                let pair = [luminance[first], luminance[last]];
                (pair, pair[0].midpoint(pair[1]))
            }
            _ => return None,
        };
        let darker = compared[0].min(compared[1]);
        let brighter = compared[0].max(compared[1]);
        let reached = self.critical.is_reached(darker, brighter);
        if darker >= self.peer_cutoff
            && self
                .peer_critical
                .is_some_and(|peer| peer.is_reached(darker, brighter) != reached)
        {
            self.any_peer_diverge = true;
        }
        Some(if reached { NO_LEVEL } else { level })
    }

    /// Horizontal (`Direction::Rows`) fast path for [`Self::stripe_level`] with direct
    /// contiguous row indexing and slice summation.
    fn stripe_level_rows(
        &mut self,
        luminance: &[u32],
        map: &[MapPixel],
        here: MapPixel,
        column: usize,
        row: usize,
    ) -> u32 {
        let width = self.width;
        let row_base = row * width;
        if here.to_start > 0 && column > 0 {
            let level = self.rows[1][column - 1];
            if level != NO_LEVEL {
                let back = map[row_base + column - 1];
                if back.primary() == 0
                    && back.light() == here.light()
                    && back.to_start + 1 == here.to_start
                    && back.to_end == here.to_end + 1
                {
                    return level;
                }
            }
        }
        let ts = usize::from(here.to_start);
        let te = usize::from(here.to_end);
        if row >= self.height || column < ts || column + te >= width {
            return NO_LEVEL;
        }
        let first = row_base + column - ts;
        let last = row_base + column + te;
        let sides = || {
            (column > 0 && column + 1 < width).then(|| {
                let at = row_base + column;
                [at - 1, at + 1]
            })
        };
        if let Some(level) = self.short_stripe(luminance, here, [first, last], sides) {
            return level;
        }
        let trim = usize::from(TRIM);
        let slice = &luminance[first + trim..=last - trim];
        let sum: u64 = slice.iter().map(|&v| u64::from(v)).sum();
        mean_u32(sum, slice.len())
    }

    /// The level of [`Self::of`], from the pixel one sample back along the line where it lies on
    /// the same stripe, else from the stripe's samples.
    fn stripe_level(
        &mut self,
        luminance: &[u32],
        map: &[MapPixel],
        here: MapPixel,
        column: usize,
        row: usize,
    ) -> u32 {
        let Self { width, height, .. } = *self;
        if here.pairs == 0 || here.to_start == OUT_OF_REACH || here.to_end == OUT_OF_REACH {
            return NO_LEVEL;
        }
        let direction = here.primary();
        if direction == 0 {
            return self.stripe_level_rows(luminance, map, here, column, row);
        }
        let (across, down) = DIRECTIONS[direction].along();
        if here.to_start > 0
            && let (Some(back_column), Some(back_row)) = (
                column.checked_add_signed(-across),
                row.checked_add_signed(-down),
            )
            && back_row >= self.first_row
            && back_column < width
        {
            let back = map[back_row * width + back_column];
            let level = self.rows[usize::from(back_row == row)][back_column];
            if level != NO_LEVEL
                && back.primary() == direction
                && back.light() == here.light()
                && back.to_start + 1 == here.to_start
                && back.to_end == here.to_end + 1
            {
                return level;
            }
        }
        // The ends of a frame map's stripe lie inside the frame, those of a test's map may not.
        let end = |steps: isize| {
            let at_column = column.checked_add_signed(across * steps)?;
            let at_row = row.checked_add_signed(down * steps)?;
            (at_column < width && at_row < height).then_some(at_row * width + at_column)
        };
        let (Some(first), Some(last)) = (end(-steps(here.to_start)), end(steps(here.to_end)))
        else {
            return NO_LEVEL;
        };
        let sides = || Some([end(-1)?, end(1)?]);
        if let Some(level) = self.short_stripe(luminance, here, [first, last], sides) {
            return level;
        }
        let stride = isize::try_from(width).expect("a frame width") * down + across;
        let trim = isize::from(TRIM);
        let to = steps(here.to_start) + steps(here.to_end) - trim;
        let sum: u64 = (trim..=to)
            .map(|steps| u64::from(luminance[sample_at(first, stride, steps)]))
            .sum();
        let samples = usize::try_from(to - trim + 1).expect("a stripe's samples");
        mean_u32(sum, samples)
    }
}

/// The index of the pixel `steps` samples of `stride` from `pixel`, on the same line between two
/// pixels inside the frame.
fn sample_at(pixel: usize, stride: isize, steps: isize) -> usize {
    pixel
        .checked_add_signed(stride * steps)
        .expect("a stripe inside the frame")
}

#[cfg(test)]
mod tests {
    use super::{Levels, NO_LEVEL};
    use crate::pattern::frame_map::MapPixel;
    use crate::pattern::scan::{Direction, tests::CRITICAL};
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2;

    /// The level of every pixel of a frame `width` pixels wide, as one band.
    fn levels(luminance: &[u32], map: &[MapPixel], width: usize) -> Vec<u32> {
        let mut levels = Levels::new(width, map.len() / width, 0, CRITICAL);
        (0..map.len())
            .map(|pixel| levels.of(luminance, map, map[pixel], pixel % width, pixel / width))
            .collect()
    }

    #[test]
    fn a_memo_finds_a_stripe_once_and_mixes_none_up() {
        let key = |first, last, direction| super::StripeKey {
            first,
            last,
            direction,
            light: true,
        };
        let mut memo = super::StripeMemo::new(10);
        assert_eq!(memo.of(key(0, 3, 0), (0, 0), || 1), 1);
        assert_eq!(memo.of(key(0, 3, 0), (3, 0), || 2), 1);
        // Other ends, another direction and the other polarity in the same place are not known.
        assert_eq!(memo.of(key(4, 8, 0), (4, 0), || 3), 3);
        assert_eq!(memo.of(key(0, 3, 0), (0, 0), || 4), 4);
        let dark = super::StripeKey {
            light: false,
            ..key(0, 3, 0)
        };
        assert_eq!(memo.of(dark, (0, 0), || 5), 5);
        for direction in [1, 2, 3] {
            // Rows beyond the number of places wrap around, and a line keeps its place.
            assert_eq!(memo.of(key(0, 9, direction), (5, 23), || 6), 6);
        }
        let ends = key(0, 9, 2);
        assert_eq!(memo.of(ends, (5, 23), || 7), 6);
        assert_eq!(memo.of(ends, (6, 24), || 8), 6);
        memo.reset(10);
        assert_eq!(memo.of(ends, (6, 24), || 9), 9);
    }

    #[test]
    fn a_stripe_uses_its_interior_or_both_samples_when_they_agree() {
        // One row of 8 pixels: a stripe from column 1 to column 6, whose samples next to its
        // edges are lighter than the four between them.
        let luminance = [0, 90, 10, 20, 30, 40, 90, 0];
        let map: Vec<_> = (0..8)
            .map(|column: u8| {
                if (1..=6).contains(&column) {
                    MapPixel::on_stripe(true, column - 1, 6 - column)
                } else {
                    MapPixel::default()
                }
            })
            .collect();
        assert_eq!(
            levels(&luminance, &map, 8),
            [NO_LEVEL, 25, 25, 25, 25, 25, 25, NO_LEVEL]
        );
        // The light pair differs by exactly the critical 20 cd/m2 and has no level.
        // The dark pair differs by 10 cd/m2 and uses its mean.
        let cd = LUMINANCE_UNITS_PER_CD_M2;
        let luminance = [0, 90, 70, 0, 30, 40, 90, 0].map(|value| value * cd);
        let narrow: Vec<_> = (0..8)
            .map(|column: u8| match column {
                1 => MapPixel::on_stripe(true, 0, 1),
                2 => MapPixel::on_stripe(true, 1, 0),
                4 => MapPixel::on_stripe(false, 0, 1),
                5 => MapPixel::on_stripe(false, 1, 0),
                6 => MapPixel::on_stripe(true, 0, 0),
                _ => MapPixel::default(),
            })
            .collect();
        assert_eq!(
            levels(&luminance, &narrow, 8),
            [
                NO_LEVEL,
                NO_LEVEL,
                NO_LEVEL,
                NO_LEVEL,
                35 * cd,
                35 * cd,
                NO_LEVEL,
                NO_LEVEL
            ]
        );
    }

    #[test]
    fn a_stripe_along_a_column_is_taken_down_the_column() {
        // A frame of 2 x 5 pixels whose second column holds a stripe from row 0 to row 4.
        let luminance = [0, 70, 0, 10, 0, 20, 0, 30, 0, 70];
        let map: Vec<_> = (0..10)
            .map(|pixel: u8| {
                if pixel % 2 == 1 {
                    MapPixel::on_stripe(false, pixel / 2, 4 - pixel / 2).along(Direction::Columns)
                } else {
                    MapPixel::default()
                }
            })
            .collect();
        assert_eq!(
            levels(&luminance, &map, 2),
            [
                NO_LEVEL, 20, NO_LEVEL, 20, NO_LEVEL, 20, NO_LEVEL, 20, NO_LEVEL, 20
            ]
        );
    }

    fn scanned_levels() -> (Vec<u32>, Vec<MapPixel>) {
        use crate::bands::Bands;
        use crate::pattern::{
            band::Band,
            frame_map::{self, MapRule, Tiles},
            scan::Chains,
        };
        use crate::viewing_condition::ViewingCondition;
        let (width, height) = (64, 128);
        let band = Band::new(ViewingCondition::Default, 64, 128);
        let bands = Bands::new(width);
        let luminance: Vec<_> = (0..width * height)
            .map(|pixel| {
                if (pixel / width / 4).is_multiple_of(2) {
                    200 * LUMINANCE_UNITS_PER_CD_M2
                } else {
                    0
                }
            })
            .collect();
        let mut chains = Chains::new(width, height);
        let mut map = vec![MapPixel::default(); width * height];
        frame_map::build(
            &mut chains,
            |chains: &mut Chains, direction| {
                chains.scan(
                    direction,
                    &luminance,
                    CRITICAL,
                    &band,
                    &bands,
                    &mut Vec::new(),
                );
            },
            Tiles::new(band.tile, width, height),
            MapRule {
                strong_pairs: 6,
                finest: band.finest,
                checkerboards_exempt: true,
                dot_pitch: None,
            },
            &bands,
            &mut map,
            &mut Vec::new(),
        );
        (luminance, map)
    }

    #[test]
    fn scanner_stripe_at_first_column_reads_the_previous_row() {
        let (luminance, map) = scanned_levels();
        let before = map[4 * 64];
        let here = map[5 * 64];
        assert!(before.pairs >= 6 && here.pairs >= 6);
        assert_eq!(here.primary(), Direction::Columns.index());
        assert_eq!((before.to_start, here.to_start), (0, 1));
        let actual = levels(&luminance, &map, 64);
        assert_eq!(actual[4 * 64], 0);
        assert_eq!(actual[5 * 64], 0);
        assert_eq!(actual[5 * 64 + 1], 0);
    }

    #[test]
    fn diagonal_and_vertical_reads_use_the_preceding_row_or_recompute_after_a_skip() {
        for direction in [
            Direction::Columns,
            Direction::DownRight,
            Direction::DownLeft,
        ] {
            let mut map = vec![MapPixel::default(); 21];
            let mut luminance = vec![0; 21];
            for x in 0_u8..7 {
                map[usize::from(x)] = MapPixel::on_stripe(true, x, 6 - x);
                luminance[usize::from(x)] = 80;
            }
            let (first, second) = match direction {
                Direction::Columns => (7, 14),
                Direction::DownRight => (7, 15),
                Direction::DownLeft => (8, 14),
                Direction::Rows => unreachable!(),
            };
            map[first] = MapPixel::on_stripe(true, 0, 1).along(direction);
            map[second] = MapPixel::on_stripe(true, 1, 0).along(direction);
            luminance[first] = 20;
            luminance[second] = 20;
            let actual = levels(&luminance, &map, 7);
            assert_eq!(actual[first], 20, "{direction:?}");
            assert_eq!(actual[second], 20, "{direction:?}");
            let mut cache = Levels::new(7, 3, 0, CRITICAL);
            for pixel in 0..=second {
                if pixel == first || map[pixel].pairs == 0 {
                    cache.skip(pixel % 7, pixel / 7);
                } else {
                    let value = cache.of(&luminance, &map, map[pixel], pixel % 7, pixel / 7);
                    if pixel == second {
                        assert_eq!(value, 20, "skipped predecessor {direction:?}");
                    }
                }
            }
            let mut band = Levels::new(7, 3, 2, CRITICAL);
            for x in 0..=second % 7 {
                let pixel = 14 + x;
                let value = band.of(&luminance, &map, map[pixel], x, 2);
                if pixel == second {
                    assert_eq!(value, 20, "band start {direction:?}");
                }
            }
        }
    }

    #[test]
    fn scanner_levels_match_stripe_samples_across_band_starts_and_skipped_pixels() {
        let (luminance, map) = scanned_levels();
        let mut checked = 0;
        for first_row in (0..128).step_by(16) {
            let mut cache = Levels::new(64, 128, first_row, CRITICAL);
            for row in first_row..first_row + 16 {
                for column in 0..64 {
                    let pixel = row * 64 + column;
                    let here = map[pixel];
                    if column == 3 || here.pairs == 0 {
                        cache.skip(column, row);
                        continue;
                    }
                    let actual = cache.of(&luminance, &map, here, column, row);
                    assert_eq!(actual, luminance[pixel], "column={column} row={row}");
                    checked += 1;
                }
            }
        }
        assert!(checked > 7_000);
    }

    #[test]
    fn recip_table_division_is_bit_exact_across_all_d_and_boundary_u32_sums() {
        use super::mean_u32;

        for d in 1_usize..=256 {
            let d64 = d as u64;
            let max_sum = d64 * u64::from(u32::MAX);
            let mut probes = vec![
                0_u64,
                1,
                d64.saturating_sub(1),
                d64,
                d64 + 1,
                2 * d64 - 1,
                2 * d64,
                u64::from(u32::MAX),
                u64::from(u32::MAX) + 1,
                max_sum.saturating_sub(d64 + 1),
                max_sum.saturating_sub(d64),
                max_sum.saturating_sub(d64 - 1),
                max_sum.saturating_sub(1),
                max_sum,
            ];
            for k in [
                1_u64,
                7,
                1_000,
                65_535,
                65_536,
                1_000_000,
                u64::from(u32::MAX) / 2,
            ] {
                let base = k.saturating_mul(d64);
                if base <= max_sum {
                    probes.push(base);
                    if base > 0 {
                        probes.push(base - 1);
                    }
                    if base < max_sum {
                        probes.push(base + 1);
                    }
                }
            }
            for sum in probes {
                if sum > max_sum {
                    continue;
                }
                let expected = u32::try_from(sum / d64).expect("fits u32");
                assert_eq!(mean_u32(sum, d), expected, "d={d} sum={sum}");
            }
        }
        // Fallback path above 256 samples remains exact as well.
        for d in [257_usize, 300, 507] {
            let d64 = d as u64;
            for sum in [
                0_u64,
                d64 - 1,
                d64,
                d64 * u64::from(u32::MAX) - 1,
                d64 * u64::from(u32::MAX),
            ] {
                assert_eq!(
                    mean_u32(sum, d),
                    u32::try_from(sum / d64).expect("fits u32")
                );
            }
        }
    }

    #[test]
    fn skip_range_matches_per_pixel_skip() {
        let mut a = Levels::new(32, 8, 0, CRITICAL);
        let mut b = Levels::new(32, 8, 0, CRITICAL);
        let lum = vec![200_u32; 32 * 8];
        let map = vec![MapPixel::on_stripe(true, 1, 1); 32 * 8];
        for row in 0..4 {
            for col in 0..8 {
                let _ = a.of(&lum, &map, map[row * 32 + col], col, row);
                let _ = b.of(&lum, &map, map[row * 32 + col], col, row);
            }
            for col in 8..24 {
                a.skip(col, row);
            }
            b.skip_range(row, 8..24);
            for col in 24..32 {
                assert_eq!(
                    a.of(&lum, &map, map[row * 32 + col], col, row),
                    b.of(&lum, &map, map[row * 32 + col], col, row),
                );
            }
            assert_eq!(a.rows, b.rows, "row={row}");
        }
    }
}
