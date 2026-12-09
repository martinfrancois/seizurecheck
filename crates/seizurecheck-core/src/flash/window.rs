//! Windows: how many pixels of a set lie in a rectangle of the frame, for
//! every position of the rectangle.
//!
//! An integral image holds, for every corner of the pixel grid, how many
//! pixels of the set lie above and left of it. Four reads then count the
//! pixels of any rectangle, so every window position is measured exactly,
//! see `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`.

use super::counting::Bounds;
use crate::bands::{BAND_ROWS, Bands};

/// How many pixels of a set lie above and left of each grid corner.
#[derive(Clone, Debug, Default)]
pub(crate) struct Integral {
    width: usize,
    height: usize,
    /// `(height + 1)` rows of `(width + 1)` sums. The first row and the
    /// first column are 0.
    sums: Vec<u32>,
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
        // Clearing all rows would put a pass back on the analysis thread, see
        // docs/adr/0181-sums-over-the-whole-frame-are-counted-on-the-bands-and-carried-down.md.
        // So the bands overwrite every sum below the first row, and each band starts from 0.
        self.sums.resize(stride * (height + 1), 0);
        self.sums[..stride].fill(0);
        let jobs = Bands::of_grid_mut(&mut self.sums[stride..], stride)
            .enumerate()
            .collect();
        bands.run(jobs, |(band, of_band)| {
            let mut above: Option<&mut [u32]> = None;
            for (offset, sums) in of_band.chunks_exact_mut(stride).enumerate() {
                let first_pixel = (Bands::first_row(band) + offset) * width;
                // The first sum of a row counts no column.
                sums[0] = 0;
                let mut in_this_row = 0_u32;
                for column in 0..width {
                    in_this_row += u32::from(is_member(first_pixel + column));
                    let in_rows_above = above.as_ref().map_or(0, |above| above[column + 1]);
                    sums[column + 1] = in_rows_above + in_this_row;
                }
                above = Some(sums);
            }
        });
        // What the bands above each band hold, one row per band: 0 for the
        // first band, then the row above plus the last row of the band above.
        let mut above_each_band = vec![0_u32; stride];
        let mut band_ends = Bands::of_grid(&self.sums[stride..], stride);
        band_ends.next_back();
        for of_band in band_ends {
            let last_row = &of_band[of_band.len() - stride..];
            let start = above_each_band.len();
            above_each_band.extend_from_within(start - stride..);
            for (above, sum) in above_each_band[start..].iter_mut().zip(last_row) {
                *above += sum;
            }
        }
        let jobs = Bands::of_grid_mut(&mut self.sums[stride..], stride)
            .zip(above_each_band.chunks_exact(stride))
            .skip(1)
            .collect();
        bands.run(jobs, |(of_band, above): (&mut [u32], &[u32])| {
            for sums in of_band.chunks_exact_mut(stride) {
                for (sum, above) in sums.iter_mut().zip(above) {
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
    /// of the set: the count, and the place of the first such window in row
    /// order.
    ///
    /// The rows of positions are searched in groups of [`BAND_ROWS`] on the threads of `bands`. Each
    /// group keeps its first place with the most pixels, if any holds one; the groups are joined in
    /// row order, a later one's place kept only when it holds more, so the place is the first in row
    /// order on any number of threads (ADR 0371).
    pub(crate) fn densest_window(&self, width: u32, height: u32, bands: &Bands) -> (u32, Bounds) {
        let positions = self.positions(width, height);
        let groups = (0..positions.rows)
            .step_by(BAND_ROWS)
            .map(|top| top..(top + BAND_ROWS).min(positions.rows))
            .collect();
        let of_groups = bands.run(groups, |tops| {
            let mut best = (0, 0, 0);
            for top in tops {
                for left in 0..positions.columns {
                    let count =
                        self.count(left, top, left + positions.width, top + positions.height);
                    if count > best.0 {
                        best = (count, left, top);
                    }
                }
            }
            best
        });
        let (count, left, top) =
            of_groups.into_iter().fold(
                (0, 0, 0),
                |best, group| if group.0 > best.0 { group } else { best },
            );
        let edge = |pixels: usize| u32::try_from(pixels).expect("a frame edge fits in 32 bits");
        (
            count,
            Bounds {
                left: edge(left),
                top: edge(top),
                right: edge(left + positions.width),
                bottom: edge(top + positions.height),
            },
        )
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
        self.passed
            .fill(positions.columns, positions.rows, bands, |position| {
                let (top, left) = (position / positions.columns, position % positions.columns);
                passes(set.count(left, top, left + positions.width, top + positions.height))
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

    #[test]
    fn the_densest_window_is_the_first_in_row_order_whatever_the_threads() {
        // A case: which pixels are members, the window's width and height, and the count and
        // place expected.
        type Case<'a> = (
            &'a (dyn Fn(usize) -> bool + Sync),
            (u32, u32),
            (u32, Bounds),
        );
        // A frame 5 pixels wide and 40 high has 39 rows of positions for a window 2 high, in
        // groups of 16 rows: 0 to 15, 16 to 31 and 32 to 38. Three blocks of 2 x 2 members, at
        // column 1 and row 3 and at column 2 and row 10 in the first group, and at column 2 and
        // row 30 in the second, hold 4 members each: the first in row order wins, within its group
        // and across the groups. A block of 3 x 2 at row 30 holds 6 in a window of 3 x 2, more
        // than the block at row 3, so it wins from the later group, and one at row 36 wins from
        // the last group, which has fewer rows. Of two blocks of 2 x 2 at column 3 and row 5 and
        // at column 0 and row 8, the one in the earlier row wins although it lies further right,
        // and of two at columns 0 and 3 of row 20, the one further left.
        // A window as large as the frame has one place.
        let block = |left: usize, top: usize, width: usize| {
            move |index: usize| {
                let (row, column) = (index / 5, index % 5);
                (top..top + 2).contains(&row) && (left..left + width).contains(&column)
            }
        };
        let (first, same_group, later) = (block(1, 3, 2), block(2, 10, 2), block(2, 30, 2));
        let (wider, last_group) = (block(1, 30, 3), block(2, 36, 3));
        let (right_above, left_below) = (block(3, 5, 2), block(0, 8, 2));
        let (left, right) = (block(0, 20, 2), block(3, 20, 2));
        let at = |left, top, right, bottom| Bounds {
            left,
            top,
            right,
            bottom,
        };
        let cases: [Case<'_>; 7] = [
            (
                &|index| first(index) || same_group(index) || later(index),
                (2, 2),
                (4, at(1, 3, 3, 5)),
            ),
            (
                &|index| first(index) || wider(index),
                (3, 2),
                (6, at(1, 30, 4, 32)),
            ),
            (
                &|index| first(index) || last_group(index),
                (3, 2),
                (6, at(2, 36, 5, 38)),
            ),
            (
                &|index| right_above(index) || left_below(index),
                (2, 2),
                (4, at(3, 5, 5, 7)),
            ),
            (
                &|index| left(index) || right(index),
                (2, 2),
                (4, at(0, 20, 2, 22)),
            ),
            (&|_| false, (2, 2), (0, at(0, 0, 2, 2))),
            (
                &|index| first(index) || later(index),
                (5, 40),
                (8, at(0, 0, 5, 40)),
            ),
        ];
        let mut set = Integral::default();
        for (members, (window_width, window_height), expected) in cases {
            for count in [1, 2, 3, 16] {
                let threads = NonZeroUsize::new(count).expect("at least one thread");
                let bands = Bands::with_threads(5, threads).expect("threads");
                set.fill(5, 40, &bands, members);
                assert_eq!(
                    set.densest_window(window_width, window_height, &bands),
                    expected,
                    "window {window_width} x {window_height} on {count} threads"
                );
            }
        }
    }
}
