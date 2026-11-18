//! The level of each pattern pixel's stripe along its primary direction. A stripe of two samples
//! uses their mean unless their difference reaches the rule set's critical difference.
//! A single sample needs agreeing neighbours. Wider stripes average their interior.
//! See `docs/adr/0239-follow-pulsing-stripes-two-samples.md`.

use super::frame_map::MapPixel;
use super::scan::{DIRECTIONS, OUT_OF_REACH};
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
        }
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
        let level = self.stripe_level(luminance, map, here, column, row);
        self.keep(column, row, level);
        level
    }

    /// Records that the pixel at `column` and `row` takes no level.
    pub(crate) fn skip(&mut self, column: usize, row: usize) {
        self.keep(column, row, NO_LEVEL);
    }

    /// Keeps `level` as that of the pixel at `column` and `row`, for the pixels after it.
    fn keep(&mut self, column: usize, row: usize, level: u32) {
        if row != self.row {
            self.rows.swap(0, 1);
            self.row = row;
        }
        self.rows[1][column] = level;
    }

    /// The level of [`Self::of`], from the pixel one sample back along the line where it lies on
    /// the same stripe, else from the stripe's samples.
    fn stripe_level(
        &self,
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
        let (Some(first), Some(last)) = (
            end(-isize::from(here.to_start)),
            end(isize::from(here.to_end)),
        ) else {
            return NO_LEVEL;
        };
        // Reject a single-sample level while a drifting slope makes its neighbours critically
        // different. See docs/adr/0244-count-single-sample-pulses.md.
        if here.stripe_width() == 0 {
            let (Some(left), Some(right)) = (end(-1), end(1)) else {
                return NO_LEVEL;
            };
            let a = luminance[left];
            let b = luminance[right];
            return if self.critical.is_reached(a.min(b), a.max(b)) {
                NO_LEVEL
            } else {
                luminance[first]
            };
        }
        // As a soft edge drifts through a sample, a critically different pair does not
        // give one level for the stripe (ADR 0239).
        if here.stripe_width() == 1 {
            let a = luminance[first];
            let b = luminance[last];
            return if self.critical.is_reached(a.min(b), a.max(b)) {
                NO_LEVEL
            } else {
                a.midpoint(b)
            };
        }
        let stride = isize::try_from(width).expect("a frame width") * down + across;
        let trim = isize::from(TRIM);
        let to = isize::from(here.to_start) + isize::from(here.to_end) - trim;
        let sum: u64 = (trim..=to)
            .map(|steps| u64::from(luminance[sample_at(first, stride, steps)]))
            .sum();
        let samples = u64::try_from(to - trim + 1).expect("a stripe's samples");
        u32::try_from(sum / samples).expect("a mean of u32 values")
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
}
