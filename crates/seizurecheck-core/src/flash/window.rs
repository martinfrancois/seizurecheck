//! Windows: how many pixels of a set lie in a rectangle of the frame, for
//! every position of the rectangle.
//!
//! An integral image holds, for every corner of the pixel grid, how many
//! pixels of the set lie above and left of it. Four reads then count the
//! pixels of any rectangle, so every window position is measured exactly,
//! see `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`.

use super::counting::Bounds;
use crate::bands::Bands;

/// How many pixels of a set lie above and left of each grid corner.
#[derive(Clone, Debug, Default)]
pub(crate) struct Integral {
    width: usize,
    height: usize,
    /// `(height + 1)` rows of `(width + 1)` sums. The first row and the
    /// first column are 0.
    sums: Vec<u32>,
    /// Reusable scratch holding per-band prefix sums for multi-threaded fills.
    band_prefix: Vec<u32>,
}

impl Integral {
    /// Counts the set of the pixels for which `is_member` holds, each pixel
    /// named by its index in row order in a frame of `width` by `height`
    /// pixels. The frame must have fewer than 2^32 pixels, so that every
    /// count fits 32 bits. The analysis refuses a larger frame when a rule
    /// set measures windows.
    ///
    /// The rows are counted on the threads of `bands`, in the bands of
    /// [`Bands::of_grid`]: each band first counts its own rows, then adds
    /// what the bands above it hold. Every sum is a sum of whole numbers, so
    /// it is the same however the rows were split.
    pub(crate) fn fill(
        &mut self,
        width: usize,
        height: usize,
        bands: &Bands,
        is_member: impl Fn(usize) -> bool + Sync,
    ) {
        let stride = width + 1;
        self.width = width;
        self.height = height;
        self.sums.resize(stride * (height + 1), 0);
        self.sums[..stride].fill(0);
        if bands.is_single_threaded() {
            for row in 0..height {
                let row_base = row * width;
                let (above_part, cur_part) = self.sums.split_at_mut((row + 1) * stride);
                let above = &above_part[row * stride + 1..][..width];
                let sums = &mut cur_part[..stride];
                sums[0] = 0;
                let mut in_this_row = 0_u32;
                for (column, (sum, &above_sum)) in sums[1..].iter_mut().zip(above).enumerate() {
                    in_this_row += u32::from(is_member(row_base + column));
                    *sum = above_sum + in_this_row;
                }
            }
            return;
        }
        let jobs = Bands::of_grid_mut(&mut self.sums[stride..], stride)
            .enumerate()
            .collect();
        bands.run(jobs, |(band, of_band)| {
            let mut rows = of_band.chunks_exact_mut(stride);
            let Some(first_sums) = rows.next() else {
                return;
            };
            let first_row = Bands::first_row(band);
            let first_base = first_row * width;
            first_sums[0] = 0;
            let mut in_this_row = 0_u32;
            for (column, sum) in first_sums[1..].iter_mut().enumerate() {
                in_this_row += u32::from(is_member(first_base + column));
                *sum = in_this_row;
            }
            let mut above: &[u32] = first_sums;
            for (offset, sums) in rows.enumerate() {
                let row_base = (first_row + offset + 1) * width;
                sums[0] = 0;
                let mut in_this_row = 0_u32;
                for (column, (sum, &above_sum)) in sums[1..].iter_mut().zip(&above[1..]).enumerate()
                {
                    in_this_row += u32::from(is_member(row_base + column));
                    *sum = above_sum + in_this_row;
                }
                above = sums;
            }
        });
        self.carry_band_prefixes(stride, bands);
    }

    /// Counts the set of grid cells `(column, row)` for which `is_member` holds,
    /// avoiding per-element division when the caller indexes by coordinates.
    pub(crate) fn fill_coords(
        &mut self,
        width: usize,
        height: usize,
        bands: &Bands,
        is_member: impl Fn(usize, usize) -> bool + Sync,
    ) {
        let stride = width + 1;
        self.width = width;
        self.height = height;
        // Clearing all rows would put a pass back on the analysis thread, see
        // docs/adr/0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md.
        // So the bands overwrite every sum below the first row, and each band starts from 0.
        self.sums.resize(stride * (height + 1), 0);
        self.sums[..stride].fill(0);
        if bands.is_single_threaded() {
            for row in 0..height {
                let (above_part, cur_part) = self.sums.split_at_mut((row + 1) * stride);
                let above = &above_part[row * stride + 1..][..width];
                let sums = &mut cur_part[..stride];
                sums[0] = 0;
                let mut in_this_row = 0_u32;
                for (column, (sum, &above_sum)) in sums[1..].iter_mut().zip(above).enumerate() {
                    in_this_row += u32::from(is_member(column, row));
                    *sum = above_sum + in_this_row;
                }
            }
            return;
        }
        let jobs = Bands::of_grid_mut(&mut self.sums[stride..], stride)
            .enumerate()
            .collect();
        bands.run(jobs, |(band, of_band)| {
            let mut rows = of_band.chunks_exact_mut(stride);
            let Some(first_sums) = rows.next() else {
                return;
            };
            let first_row = Bands::first_row(band);
            first_sums[0] = 0;
            let mut in_this_row = 0_u32;
            for (column, sum) in first_sums[1..].iter_mut().enumerate() {
                in_this_row += u32::from(is_member(column, first_row));
                *sum = in_this_row;
            }
            let mut above: &[u32] = first_sums;
            for (offset, sums) in rows.enumerate() {
                let row = first_row + offset + 1;
                sums[0] = 0;
                let mut in_this_row = 0_u32;
                for (column, (sum, &above_sum)) in sums[1..].iter_mut().zip(&above[1..]).enumerate()
                {
                    in_this_row += u32::from(is_member(column, row));
                    *sum = above_sum + in_this_row;
                }
                above = sums;
            }
        });
        self.carry_band_prefixes(stride, bands);
    }

    fn carry_band_prefixes(&mut self, stride: usize, bands: &Bands) {
        // What the bands above each band hold, one row per band: 0 for the
        // first band, then the row above plus the last row of the band above.
        self.band_prefix.clear();
        self.band_prefix.resize(stride, 0);
        let mut band_ends = Bands::of_grid(&self.sums[stride..], stride);
        band_ends.next_back();
        for of_band in band_ends {
            let last_row = &of_band[of_band.len() - stride..];
            let start = self.band_prefix.len();
            self.band_prefix.extend_from_within(start - stride..);
            if last_row[stride - 1] != 0 {
                for (above, sum) in self.band_prefix[start..].iter_mut().zip(last_row) {
                    *above += sum;
                }
            }
        }
        let jobs: Vec<_> = Bands::of_grid_mut(&mut self.sums[stride..], stride)
            .zip(self.band_prefix.chunks_exact(stride))
            .skip(1)
            .filter(|(_, above)| above[stride - 1] != 0)
            .collect();
        if jobs.is_empty() {
            return;
        }
        bands.run(jobs, |(of_band, above): (&mut [u32], &[u32])| {
            for sums in of_band.chunks_exact_mut(stride) {
                for (sum, above) in sums[1..].iter_mut().zip(&above[1..]) {
                    *sum += above;
                }
            }
        });
    }

    /// How many pixels of the set the frame holds.
    pub(crate) fn total(&self) -> u32 {
        self.sums.last().copied().unwrap_or(0)
    }

    /// How many pixels of the set lie in the columns `left..right` of the
    /// rows `top..bottom`.
    pub(crate) fn count(&self, left: usize, top: usize, right: usize, bottom: usize) -> u32 {
        let stride = self.width + 1;
        // The pixels above the bottom edge minus those above the top edge,
        // in the columns up to `right` and up to `left`. Neither difference
        // can pass the pixel count, as a sum of two corners could.
        let up_to =
            |column: usize| self.sums[bottom * stride + column] - self.sums[top * stride + column];
        up_to(right) - up_to(left)
    }

    /// The positions a window of `width` by `height` pixels can take: its
    /// left edge is in `0..columns` and its top edge in `0..rows`. A window
    /// larger than the frame is clipped to the frame and has one position.
    fn positions(&self, width: u32, height: u32) -> Positions {
        let width = clipped(width, self.width);
        let height = clipped(height, self.height);
        Positions {
            width,
            height,
            columns: self.width - width + 1,
            rows: self.height - height + 1,
        }
    }

    /// The window of `width` by `height` pixels that holds the most pixels
    /// of the set, evaluated in parallel on row bands and optionally bounded to
    /// positions overlapping `active` (with an upper bound on pixel count).
    pub(crate) fn densest_window_on(
        &self,
        width: u32,
        height: u32,
        active: Option<(u64, Bounds)>,
        bands: &Bands,
    ) -> (u32, Bounds) {
        let positions = self.positions(width, height);
        let edge = |pixels: usize| u32::try_from(pixels).expect("a frame edge fits in 32 bits");
        let w = positions.width;
        let h = positions.height;
        let max_window_pixels = u32::try_from(w * h).unwrap_or(u32::MAX);
        let (top_from, top_to, left_from, left_to, max_possible) = match active {
            Some((0, _)) => {
                return (
                    0,
                    Bounds {
                        left: 0,
                        top: 0,
                        right: edge(w),
                        bottom: edge(h),
                    },
                );
            }
            Some((pixels, bounds)) => {
                let b_left = usize::try_from(bounds.left).expect("fits");
                let b_top = usize::try_from(bounds.top).expect("fits");
                let b_right = usize::try_from(bounds.right).expect("fits");
                let b_bottom = usize::try_from(bounds.bottom).expect("fits");
                let tf = b_top
                    .saturating_sub(h.saturating_sub(1))
                    .min(positions.rows);
                let tt = b_bottom.min(positions.rows);
                let lf = b_left
                    .saturating_sub(w.saturating_sub(1))
                    .min(positions.columns);
                let lt = b_right.min(positions.columns);
                let cap = u32::try_from(pixels)
                    .unwrap_or(u32::MAX)
                    .min(max_window_pixels);
                (tf, tt, lf, lt, cap)
            }
            None => (0, positions.rows, 0, positions.columns, max_window_pixels),
        };
        let stride = self.width + 1;
        let sums = &self.sums;
        let scan_rows = |rows: core::ops::Range<usize>| {
            let mut best = (0_u32, 0_usize, 0_usize);
            for top in rows {
                let top_row = &sums[top * stride..];
                let bot_row = &sums[(top + h) * stride..];
                for left in left_from..left_to {
                    let right = left + w;
                    let count = (bot_row[right] - top_row[right]) - (bot_row[left] - top_row[left]);
                    if count > best.0 {
                        best = (count, left, top);
                        if count == max_possible {
                            return best;
                        }
                    }
                }
            }
            best
        };
        let best = if bands.is_single_threaded() {
            scan_rows(top_from..top_to)
        } else {
            let band_rows = crate::bands::BAND_ROWS;
            let row_ranges: Vec<_> = (top_from..top_to)
                .step_by(band_rows)
                .map(|start| start..(start + band_rows).min(top_to))
                .collect();
            let best_per_band = bands.run(row_ranges, scan_rows);
            let mut best = (0_u32, 0_usize, 0_usize);
            for candidate in best_per_band {
                if candidate.0 > best.0 {
                    best = candidate;
                }
            }
            best
        };
        let (count, left, top) = best;
        (
            count,
            Bounds {
                left: edge(left),
                top: edge(top),
                right: edge(left + w),
                bottom: edge(top + h),
            },
        )
    }

    /// Whether any window of `width` by `height` pixels holds a count for which
    /// `exceeds` returns `true`, stopping as soon as one is found.
    pub(crate) fn any_window_exceeds(
        &self,
        width: u32,
        height: u32,
        active: Option<(u64, Bounds)>,
        bands: &Bands,
        exceeds: impl Fn(u32) -> bool + Sync,
    ) -> bool {
        let positions = self.positions(width, height);
        let w = positions.width;
        let h = positions.height;
        let (top_from, top_to, left_from, left_to) = match active {
            Some((0, _)) => return exceeds(0),
            Some((_, bounds)) => {
                let b_left = usize::try_from(bounds.left).expect("fits");
                let b_top = usize::try_from(bounds.top).expect("fits");
                let b_right = usize::try_from(bounds.right).expect("fits");
                let b_bottom = usize::try_from(bounds.bottom).expect("fits");
                (
                    b_top
                        .saturating_sub(h.saturating_sub(1))
                        .min(positions.rows),
                    b_bottom.min(positions.rows),
                    b_left
                        .saturating_sub(w.saturating_sub(1))
                        .min(positions.columns),
                    b_right.min(positions.columns),
                )
            }
            None => (0, positions.rows, 0, positions.columns),
        };
        let stride = self.width + 1;
        let sums = &self.sums;
        let band_hits = |rows: core::ops::Range<usize>| {
            for top in rows {
                let top_row = &sums[top * stride..];
                let bot_row = &sums[(top + h) * stride..];
                for left in left_from..left_to {
                    let right = left + w;
                    let count = (bot_row[right] - top_row[right]) - (bot_row[left] - top_row[left]);
                    if exceeds(count) {
                        return true;
                    }
                }
            }
            false
        };
        if bands.is_single_threaded() {
            return band_hits(top_from..top_to);
        }
        let band_rows = crate::bands::BAND_ROWS;
        let row_ranges: Vec<_> = (top_from..top_to)
            .step_by(band_rows)
            .map(|start| start..(start + band_rows).min(top_to))
            .collect();
        bands.run(row_ranges, band_hits).contains(&true)
    }
}

/// A window side in pixels, no longer than the frame's.
fn clipped(side: u32, frame_side: usize) -> usize {
    usize::try_from(side).map_or(frame_side, |side| side.min(frame_side))
}

/// The positions of a window inside a frame.
#[derive(Clone, Copy, Debug, Default)]
struct Positions {
    /// The window's width, clipped to the frame.
    width: usize,
    /// The window's height, clipped to the frame.
    height: usize,
    /// How many places the left edge can take.
    columns: usize,
    /// How many places the top edge can take.
    rows: usize,
}

/// Which pixels lie in at least one window that passed a test.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cover {
    positions: Positions,
    /// The window positions that passed, as a set over the grid of
    /// positions.
    passed: Integral,
}

impl Cover {
    /// Tests the count of every position of a window of `width` by `height`
    /// pixels on `set` with `passes`, on the threads of `bands`, and returns
    /// whether any position passed.
    pub(crate) fn mark(
        &mut self,
        set: &Integral,
        width: u32,
        height: u32,
        bands: &Bands,
        passes: impl Fn(u32) -> bool + Sync,
    ) -> bool {
        let positions = set.positions(width, height);
        self.positions = positions;
        let set_stride = set.width + 1;
        let set_sums = &set.sums;
        let w = positions.width;
        let h = positions.height;
        self.passed
            .fill_coords(positions.columns, positions.rows, bands, |left, top| {
                let top_row = &set_sums[top * set_stride..];
                let bot_row = &set_sums[(top + h) * set_stride..];
                let right = left + w;
                let count = (bot_row[right] - top_row[right]) - (bot_row[left] - top_row[left]);
                passes(count)
            });
        self.passed.total() > 0
    }

    /// Whether the pixel lies in a window that passed.
    pub(crate) fn covers(&self, column: usize, row: usize) -> bool {
        let Positions {
            width,
            height,
            columns,
            rows,
        } = self.positions;
        // The windows that hold the pixel have their left edge in the
        // `width` columns up to the pixel's own, where such positions exist.
        let left = (column + 1).saturating_sub(width);
        let top = (row + 1).saturating_sub(height);
        let right = (column + 1).min(columns);
        let bottom = (row + 1).min(rows);
        left < right && top < bottom && self.passed.count(left, top, right, bottom) > 0
    }
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;

    use super::*;

    /// Whether the pixel at `index` belongs to a set that no band boundary
    /// lines up with.
    fn member(index: usize) -> bool {
        index.is_multiple_of(3) || index % 7 == 1
    }

    #[test]
    fn every_rectangle_holds_the_members_counted_one_by_one_whatever_the_threads() {
        // Empty frames, frames lower than a band, one band high, and with a
        // last band of fewer rows. Before each fill every sum of the image is
        // 7, as if left from a larger frame, so a sum the fill does not write
        // would show. A frame with no row or no column holds no rectangle, so
        // it only shows that the fill does not panic.
        let mut set = Integral::default();
        for (width, height) in [
            (0, 0),
            (0, 4),
            (3, 0),
            (1, 1),
            (5, 3),
            (7, 16),
            (9, 35),
            (4, 50),
        ] {
            for count in [1, 2, 3, 16] {
                let threads = NonZeroUsize::new(count).expect("at least one thread");
                let bands = Bands::with_threads(width, threads).expect("threads");
                set.sums = vec![7; 11 * 52];
                set.fill(width, height, &bands, member);
                for top in 0..=height {
                    for bottom in top..=height {
                        for left in 0..=width {
                            for right in left..=width {
                                let one_by_one = (top..bottom)
                                    .flat_map(|row| (left..right).map(move |column| (row, column)))
                                    .filter(|&(row, column)| member(row * width + column))
                                    .count();
                                assert_eq!(
                                    usize::try_from(set.count(left, top, right, bottom))
                                        .expect("a count fits"),
                                    one_by_one,
                                    "{width} x {height} on {count} threads"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
