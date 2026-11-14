//! Windows: how many pixels of a set lie in a rectangle of the frame, for
//! every position of the rectangle.
//!
//! An integral image holds, for every corner of the pixel grid, how many
//! pixels of the set lie above and left of it. Four reads then count the
//! pixels of any rectangle, so every window position is measured exactly,
//! see `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`.

use super::counting::Bounds;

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
    /// Counts the set whose members `cells` names, row by row from the top
    /// left of a frame of `width` by `height` pixels. The frame must have
    /// fewer than 2^32 pixels, so that every count fits 32 bits. The
    /// analysis refuses a larger frame when a rule set measures windows.
    pub(crate) fn fill(
        &mut self,
        width: usize,
        height: usize,
        cells: impl IntoIterator<Item = bool>,
    ) {
        let stride = width + 1;
        self.width = width;
        self.height = height;
        self.sums.clear();
        self.sums.resize(stride * (height + 1), 0);
        let mut cells = cells.into_iter();
        for row in 0..height {
            let (above, below) = self.sums.split_at_mut((row + 1) * stride);
            let above = &above[row * stride..];
            let mut in_this_row = 0_u32;
            for column in 0..width {
                in_this_row += u32::from(cells.next().expect("one cell per pixel"));
                below[column + 1] = above[column + 1] + in_this_row;
            }
        }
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
    pub(crate) fn densest_window(&self, width: u32, height: u32) -> (u32, Bounds) {
        let positions = self.positions(width, height);
        let mut best = (0, 0, 0);
        for top in 0..positions.rows {
            for left in 0..positions.columns {
                let count = self.count(left, top, left + positions.width, top + positions.height);
                if count > best.0 {
                    best = (count, left, top);
                }
            }
        }
        let (count, left, top) = best;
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
    /// pixels on `set` with `passes`, and returns whether any position
    /// passed.
    pub(crate) fn mark(
        &mut self,
        set: &Integral,
        width: u32,
        height: u32,
        passes: impl Fn(u32) -> bool,
    ) -> bool {
        let positions = set.positions(width, height);
        self.positions = positions;
        self.passed.fill(
            positions.columns,
            positions.rows,
            (0..positions.rows).flat_map(|top| {
                let passes = &passes;
                (0..positions.columns).map(move |left| {
                    passes(set.count(left, top, left + positions.width, top + positions.height))
                })
            }),
        );
        self.passed.total() > 0
    }

    /// Tests the counts of every position of a square box of `side` pixels
    /// on `set` and on `other` with `passes`, and returns whether any
    /// position passed. The two sets are as large as each other.
    pub(crate) fn mark_two(
        &mut self,
        set: &Integral,
        other: &Integral,
        side: u32,
        passes: impl Fn(u32, u32) -> bool,
    ) -> bool {
        let positions = set.positions(side, side);
        self.positions = positions;
        self.passed.fill(
            positions.columns,
            positions.rows,
            (0..positions.rows).flat_map(|top| {
                let passes = &passes;
                (0..positions.columns).map(move |left| {
                    let (right, bottom) = (left + positions.width, top + positions.height);
                    passes(
                        set.count(left, top, right, bottom),
                        other.count(left, top, right, bottom),
                    )
                })
            }),
        );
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
