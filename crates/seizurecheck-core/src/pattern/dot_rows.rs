//! Rows formed by separate dots on a turned square lattice.
//!
//! A translation by one pitch repeats the dots along both lattice axes. Half a pitch
//! puts them in the gaps. Verify both distances throughout a two-tone frame before
//! joining dots along a row. See docs/adr/0237-follow-the-rows-of-a-turned-dot-lattice.md.

pub(super) mod rectangle;

use super::band::{Band, PERIOD_UNITS};
use super::scan_q::{ExactLuminance, PlaneView};
use crate::bands::{BAND_ROWS, Bands};

const SIDE: usize = u64::BITS as usize;

struct Patch {
    dots: [u64; SIDE],
    foreground: u32,
    background: u32,
}

/// Nearest pixel to a fractional step, rounding a tie away from zero.
fn nearest(n: i32, divisor: i32) -> i32 {
    (n + n.signum() * (divisor / 2)) / divisor
}

impl Patch {
    fn read(frame: &[u32], width: usize, x: usize, y: usize) -> Option<Self> {
        let rows = frame[y * width..].chunks_exact(width).take(SIDE);
        let first = frame[y * width + x];
        let mut second = None;
        let mut dots = [0_u64; SIDE];
        let mut count = 0;
        for (bits, row) in dots.iter_mut().zip(rows) {
            for (bit, &sample) in row[x..x + SIDE].iter().enumerate() {
                if sample != first {
                    if sample != *second.get_or_insert(sample) {
                        return None;
                    }
                    *bits |= 1 << bit;
                }
            }
            count += bits.count_ones();
        }
        let second = second?;
        let (foreground, background) = if count > 2048 {
            count = 4096 - count;
            for row in &mut dots {
                *row = !*row;
            }
            (first, second)
        } else {
            (second, first)
        };
        // Equal light and dark areas include checkerboards. A sparse foreground also
        // leaves space between its rows for the half-pitch test. A 2D dot lattice
        // must also vary along both axes, so reject 1D stripes before pitch search.
        if count * 3 >= 4096
            || dots[1..].iter().all(|&row| row == dots[0])
            || dots.iter().all(|&row| row == 0 || row == u64::MAX)
        {
            return None;
        }
        Some(Self {
            dots,
            foreground,
            background,
        })
    }

    fn read_oracle(oracle: ExactLuminance<'_>, width: usize, x: usize, y: usize) -> Option<Self> {
        if let ExactLuminance::Plane(frame) = oracle {
            return Self::read(frame, width, x, y);
        }
        let first = oracle.get(y * width + x);
        let mut second = None;
        let mut dots = [0_u64; SIDE];
        let mut count = 0;
        for (dy, bits) in dots.iter_mut().enumerate() {
            let row_base = (y + dy) * width + x;
            for bit in 0..SIDE {
                let sample = oracle.get(row_base + bit);
                if sample != first {
                    if sample != *second.get_or_insert(sample) {
                        return None;
                    }
                    *bits |= 1 << bit;
                }
            }
            count += bits.count_ones();
        }
        let second = second?;
        let (foreground, background) = if count > 2048 {
            count = 4096 - count;
            for row in &mut dots {
                *row = !*row;
            }
            (first, second)
        } else {
            (second, first)
        };
        if count * 3 >= 4096
            || dots[1..].iter().all(|&row| row == dots[0])
            || dots.iter().all(|&row| row == 0 || row == u64::MAX)
        {
            return None;
        }
        Some(Self {
            dots,
            foreground,
            background,
        })
    }

    /// Counts foreground samples in both copies of the overlapping rectangle, and
    /// samples that change polarity between them.
    fn differences(&self, dx: i32, dy: i32) -> (u32, u32) {
        let (left, right) = (dx.max(0).unsigned_abs(), (-dx).max(0).unsigned_abs());
        let (above, below) = (
            dy.max(0).unsigned_abs() as usize,
            (-dy).max(0).unsigned_abs() as usize,
        );
        let mask = u64::MAX >> dx.unsigned_abs();
        let mut foreground = 0;
        let mut different = 0;
        for (&a, &b) in self.dots[above..].iter().zip(&self.dots[below..]) {
            let a = (a >> left) & mask;
            let b = (b >> right) & mask;
            foreground += a.count_ones() + b.count_ones();
            different += (a ^ b).count_ones();
        }
        (foreground, different)
    }

    fn repeats(&self, dx: i32, dy: i32) -> bool {
        let (count, changed) = self.differences(dx, dy);
        // Rounding the pitch to pixels displaces a larger share of the edge of a fine
        // dot. Allow a mismatch of two pixels per pitch, capped at half the count.
        let span = dx.unsigned_abs().max(dy.unsigned_abs());
        let fine_repeat = span * changed <= 2 * count && 2 * changed <= count;
        count > 0 && (6 * changed <= count || fine_repeat) && self.half_gap(dx, dy)
    }

    fn gap(&self, dx: i32, dy: i32) -> bool {
        let (count, changed) = self.differences(dx, dy);
        count > 0 && 8 * changed >= 7 * count
    }

    fn half_gap(&self, dx: i32, dy: i32) -> bool {
        // At half a pixel either neighbouring sample is equally near the gap.
        let mut xs = dx.div_euclid(2)..=(dx + 1).div_euclid(2);
        let ys = dy.div_euclid(2)..=(dy + 1).div_euclid(2);
        xs.any(|x| ys.clone().any(|y| self.gap(x, y)))
    }

    fn square(&self, dx: i32, dy: i32) -> bool {
        self.repeats(dx, dy) && self.repeats(-dy, dx)
            // A grating can repeat along both vectors. Halfway across the cell
            // diagonally it repeats again, where a lattice of dots has a gap.
            && self.half_gap(dx - dy, dx + dy)
            && self.half_gap(dx + dy, dy - dx)
    }

    fn mismatch(&self, dx: i32, dy: i32) -> u32 {
        let (along, changed_along) = self.differences(dx, dy);
        let (across, changed_across) = self.differences(-dy, dx);
        65_536 * (changed_along + changed_across) / (along + across).max(1)
    }

    fn quarter_pixel_pitch(&self, dx: i32, dy: i32) -> (i32, i32) {
        // A fraction of a pixel matters for fine rows. Compare up to four pitches
        // so that a fractional displacement accumulates to a measurable pixel shift.
        if dx > 10 {
            return (4 * dx, 4 * dy);
        }
        (4 * dx - 2..=4 * dx + 2)
            .flat_map(|x| (4 * dy - 2..=4 * dy + 2).map(move |y| (x, y)))
            .min_by_key(|&(x, y)| {
                (1..=4)
                    .map(|k| self.mismatch(nearest(k * x, 4), nearest(k * y, 4)))
                    .sum::<u32>()
            })
            .expect("the search includes the integer pitch")
    }

    fn pitch(&self) -> Option<(i32, i32)> {
        // Keep at least two pitches in the probe. Search outwards to find the first
        // repeat along the rows before more distant dots also match.
        let (x, y) = (2_i32..=32)
            .flat_map(|dx| (-dx..=dx).map(move |dy| (dx, dy)))
            .find(|&(dx, dy)| dx * dx + dy * dy <= 32 * 32 && self.square(dx, dy))?;
        // Near a diagonal, rounding can put either perpendicular axis first. Compare
        // both slopes by their foreground mismatch before checking the other patches.
        ((x - 2).max(2)..=(x + 2).min(32))
            .flat_map(|dx| (-dx..=dx).map(move |dy| (dx, dy)))
            .filter(|&(dx, dy)| {
                (dy.abs() - y.abs()).abs() <= 2
                    && dx * dx + dy * dy <= 32 * 32
                    && self.square(dx, dy)
            })
            .min_by_key(|&(dx, dy)| self.mismatch(dx, dy))
    }
}

/// For each quarter of a row, nearby dots offer equivalent sample sites. Pick the
/// site nearest a pixel center, then the shortest displacement on a tie.
fn row_offsets((pitch_x, pitch_y): (i32, i32)) -> [(isize, isize); 4] {
    [-2, -1, 0, 1].map(|quarter| {
        let (_, x, y) = (-2..=2)
            .map(|pitch| {
                let step = pitch * 4 + quarter;
                let target_x = step * pitch_x;
                let target_y = step * pitch_y;
                let x = nearest(target_x, 16);
                let y = nearest(target_y, 16);
                let error = (16 * x - target_x).pow(2) + (16 * y - target_y).pow(2);
                (error, x, y)
            })
            .min_by_key(|&(error, x, y)| (error, x * x + y * y))
            .expect("the search includes the unshifted dot");
        (x as isize, y as isize)
    })
}

/// A verified dot lattice and the four sample offsets that join its dots into rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Projection {
    pub(super) pitch: (isize, isize),
    offsets: [(isize, isize); 4],
    foreground: u32,
    background: u32,
}

impl Projection {
    /// Every patch must agree on the pitch and polarity.
    pub(super) fn find(frame: &[u32], width: usize, band: &Band) -> Option<Self> {
        Self::find_view(PlaneView::exact(frame), width, band, None)
    }

    /// Fast-reject on pre-quantized `i16` plane (`plane_q`) when available, falling back to exact
    /// `u32` oracle patch reads so the result is 100% bit-exact with [`Self::find`].
    pub(super) fn find_view(
        view: PlaneView<'_>,
        width: usize,
        band: &Band,
        block_ranges: Option<&[(u32, u32)]>,
    ) -> Option<Self> {
        let len = view.len();
        let height = len / width;
        if width < SIDE || height < SIDE {
            return None;
        }
        let cx = (width - SIDE) / 2;
        let cy = (height - SIDE) / 2;
        if let Some(pq) = view.plane_q {
            let first = pq[cy * width + cx];
            let mut second = None;
            let mut count = 0_usize;
            for r in cy..cy + SIDE {
                let row = &pq[r * width + cx..r * width + cx + SIDE];
                for &sample in row {
                    if sample != first {
                        if sample != *second.get_or_insert(sample) {
                            return None;
                        }
                        count += 1;
                    }
                }
            }
            if second.is_none() {
                if let Some(ranges) = block_ranges {
                    let block_cols = width.div_ceil(BAND_ROWS);
                    let by0 = cy / BAND_ROWS;
                    let by1 = (cy + SIDE - 1) / BAND_ROWS;
                    let bx0 = cx / BAND_ROWS;
                    let bx1 = (cx + SIDE - 1) / BAND_ROWS;
                    let first_lo = ranges[by0 * block_cols + bx0].0;
                    let mut all_const = true;
                    'chk: for by in by0..=by1 {
                        for bx in bx0..=bx1 {
                            let (lo, hi) = ranges[by * block_cols + bx];
                            if lo != first_lo || hi != first_lo {
                                all_const = false;
                                break 'chk;
                            }
                        }
                    }
                    if all_const {
                        return None;
                    }
                }
            } else {
                let fg_count = count.min(4096 - count);
                if fg_count * 3 >= 4096 {
                    return None;
                }
            }
        }
        let center = Patch::read_oracle(view.oracle, width, cx, cy)?;
        let (dx, dy) = center.pitch()?;
        let pitch_squared = u64::from((dx * dx + dy * dy).unsigned_abs()) * PERIOD_UNITS.pow(2);
        if ((dy == 0 || dx == dy.abs()) && center.differences(dx, dy).1 == 0)
            || pitch_squared < band.finest.saturating_pow(2)
            || pitch_squared > band.coarsest.saturating_pow(2)
        {
            return None;
        }

        for y in (0..height).step_by(SIDE) {
            for x in (0..width).step_by(SIDE) {
                let patch = Patch::read_oracle(
                    view.oracle,
                    width,
                    x.min(width - SIDE),
                    y.min(height - SIDE),
                );
                if !patch.is_some_and(|p| {
                    p.foreground == center.foreground
                        && p.background == center.background
                        && p.square(dx, dy)
                }) {
                    return None;
                }
            }
        }
        Some(Self {
            pitch: (dx as isize, dy as isize),
            offsets: row_offsets(center.quarter_pixel_pitch(dx, dy)),
            foreground: center.foreground,
            background: center.background,
        })
    }

    /// Joins four samples along each row so the detector can measure stripe levels.
    pub(super) fn apply<'a>(
        self,
        frame: &[u32],
        bands: &Bands,
        projected: &'a mut Vec<u32>,
    ) -> &'a [u32] {
        let width = bands.width();
        let height = frame.len() / width;
        projected.resize(frame.len(), 0);
        bands.map(projected, |first, pixels| {
            for (y, row) in (first / width..).zip(pixels.chunks_exact_mut(width)) {
                let sources = self.offsets.map(|(dx, dy)| {
                    let y = y.saturating_add_signed(dy).min(height - 1);
                    (dx, &frame[y * width..][..width])
                });
                for (x, sample) in row.iter_mut().enumerate() {
                    let dot = sources.iter().any(|&(dx, source)| {
                        source[x.saturating_add_signed(dx).min(width - 1)] == self.foreground
                    });
                    *sample = if dot {
                        self.foreground
                    } else {
                        self.background
                    };
                }
            }
        });
        projected
    }
}

#[cfg(test)]
mod tests {
    use super::{Patch, Projection, SIDE};
    use crate::pattern::band::Band;
    use crate::viewing_condition::ViewingCondition;

    #[test]
    fn one_dimensional_stripes_are_rejected_without_pitch_search_and_never_match_square() {
        // Test thin vertical and horizontal 1D stripes across periods 4..=20 (duty < 1/3).
        for period in 4..=20 {
            let mut row_bits = 0_u64;
            for bit in 0..SIDE {
                if bit % period == 0 {
                    row_bits |= 1 << bit;
                }
            }
            let vertical = Patch {
                dots: [row_bits; SIDE],
                foreground: 200 << 16,
                background: 0,
            };
            assert!(
                vertical.pitch().is_none(),
                "1D vertical stripe period {period} matched square"
            );

            let mut horiz_dots = [0_u64; SIDE];
            for (y, row) in horiz_dots.iter_mut().enumerate() {
                if y % period == 0 {
                    *row = u64::MAX;
                }
            }
            let horizontal = Patch {
                dots: horiz_dots,
                foreground: 200 << 16,
                background: 0,
            };
            assert!(
                horizontal.pitch().is_none(),
                "1D horizontal stripe period {period} matched square"
            );

            let band = Band::new(ViewingCondition::Default, 128, 128);
            let mut frame = vec![0_u32; 128 * 128];
            for y in 0..128 {
                for x in 0..128 {
                    if x % period == 0 {
                        frame[y * 128 + x] = 200 << 16;
                    }
                }
            }
            assert!(Projection::find(&frame, 128, &band).is_none());
        }
    }
}
