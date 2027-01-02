//! Windows: how many pixels of a set lie in a rectangle of the frame, for
//! every position of the rectangle.
//!
//! An integral image holds, for every corner of the pixel grid, how many
//! pixels of the set lie above and left of it. Four reads then count the
//! pixels of any rectangle, so every window position is measured exactly,
//! see `docs/adr/0049-flash-area-windows-scale-with-the-frame.md`.

pub(crate) mod packed;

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
        self.fill_rows(width, height, bands, |row, sums, above| {
            let mut prefix = 0_u32;
            for (column, sum) in sums.iter_mut().enumerate() {
                prefix += u32::from(is_member(column, row));
                *sum = prefix + if above.is_empty() { 0 } else { above[column] };
            }
        });
    }

    /// The first row of a band has no row above it until the prefixes are carried down.
    pub(crate) fn fill_rows(
        &mut self,
        width: usize,
        height: usize,
        bands: &Bands,
        fill: impl Fn(usize, &mut [u32], &[u32]) + Sync,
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
                fill(row, &mut sums[1..], above);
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
            fill(first_row, &mut first_sums[1..], &[]);
            let mut above: &[u32] = first_sums;
            for (offset, sums) in rows.enumerate() {
                let row = first_row + offset + 1;
                sums[0] = 0;
                fill(row, &mut sums[1..], &above[1..]);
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
        self.densest_window_on_with_lb(width, height, active, 0, bands)
    }

    /// Like [`Self::densest_window_on`], seeded with a proven lower bound `min_lb`
    /// achieved by at least one valid window inside the search range so strips and
    /// `16×32` blocks whose exact upper bound is strictly `< min_lb` are pruned in O(1)
    /// while preserving exact `(count, top, left)` tie-breaking.
    #[expect(
        clippy::too_many_lines,
        reason = "tile-strip and 16x32 core-bounded exact densest window search with shared atomic lower bound"
    )]
    pub(crate) fn densest_window_on_with_lb(
        &self,
        width: u32,
        height: u32,
        active: Option<(u64, Bounds)>,
        min_lb: u32,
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
        if top_from >= top_to || left_from >= left_to {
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
        let stride = self.width + 1;
        let sums = &self.sums;
        let shared_lb = core::sync::atomic::AtomicU32::new(min_lb.min(max_possible));
        let cols_len = left_to - left_from;
        let scan_rows = |rows: core::ops::Range<usize>| {
            const STRIP_H: usize = 16;
            const CHUNK_W: usize = 32;
            let mut best = (0_u32, 0_usize, 0_usize);
            let mut active_chunks: Vec<(usize, usize)> = Vec::new();
            let mut top0 = rows.start;
            while top0 < rows.end {
                let top1 = (top0 + STRIP_H).min(rows.end);
                let global_lb = shared_lb.load(core::sync::atomic::Ordering::Relaxed);
                let strip_need = global_lb.max(best.0.saturating_add(1));
                // O(1) full-strip upper bound over `[left_from, left_to - 1 + w) x [top0, top1 - 1 + h)`.
                let strip_top_off = top0 * stride;
                let strip_bot_off = (top1 - 1 + h) * stride;
                let strip_ub = (sums[strip_bot_off + left_to - 1 + w]
                    - sums[strip_top_off + left_to - 1 + w])
                    - (sums[strip_bot_off + left_from] - sums[strip_top_off + left_from]);
                if strip_ub < strip_need {
                    top0 = top1;
                    continue;
                }
                let use_2d_chunks = cols_len >= CHUNK_W * 2 && (top1 - top0) >= 2;
                if use_2d_chunks {
                    active_chunks.clear();
                    let sh = top1 - top0;
                    let core_h = h.saturating_sub(sh - 1);
                    let core_top_off = (top1 - 1) * stride;
                    let core_bot_off = (top0 + h) * stride;
                    let mut x0 = left_from;
                    while x0 < left_to {
                        let x1 = (x0 + CHUNK_W).min(left_to);
                        let sw = x1 - x0;
                        let r_x = x1 - 1 + w;
                        let rect_cnt = (sums[strip_bot_off + r_x] - sums[strip_top_off + r_x])
                            - (sums[strip_bot_off + x0] - sums[strip_top_off + x0]);
                        let core_w = w.saturating_sub(sw - 1);
                        let block_ub = if core_w > 0 && core_h > 0 {
                            let c_l = x1 - 1;
                            let c_r = x0 + w;
                            let core_cnt = (sums[core_bot_off + c_r] - sums[core_top_off + c_r])
                                - (sums[core_bot_off + c_l] - sums[core_top_off + c_l]);
                            let core_area = u32::try_from(core_w * core_h).unwrap_or(u32::MAX);
                            let slack = max_window_pixels.saturating_sub(core_area);
                            core_cnt + (rect_cnt - core_cnt).min(slack)
                        } else {
                            rect_cnt.min(max_window_pixels)
                        };
                        if block_ub >= strip_need {
                            active_chunks.push((x0, x1));
                        }
                        x0 = x1;
                    }
                    if active_chunks.is_empty() {
                        top0 = top1;
                        continue;
                    }
                    for top in top0..top1 {
                        let global_lb = shared_lb.load(core::sync::atomic::Ordering::Relaxed);
                        let mut need = global_lb.max(best.0.saturating_add(1));
                        let top_row = &sums[top * stride..];
                        let bot_row = &sums[(top + h) * stride..];
                        let row_ub = (bot_row[left_to - 1 + w] - top_row[left_to - 1 + w])
                            - (bot_row[left_from] - top_row[left_from]);
                        if row_ub < need {
                            continue;
                        }
                        for &(x0, x1) in &active_chunks {
                            let r_x = x1 - 1 + w;
                            let chunk_ub =
                                (bot_row[r_x] - top_row[r_x]) - (bot_row[x0] - top_row[x0]);
                            if chunk_ub < need {
                                continue;
                            }
                            let t_l = &top_row[x0..x1];
                            let b_l = &bot_row[x0..x1];
                            let t_r = &top_row[x0 + w..x1 + w];
                            let b_r = &bot_row[x0 + w..x1 + w];
                            let need_i = need.cast_signed();
                            let mut row_max = need_i - 1;
                            for i in 0..t_l.len() {
                                let c = ((b_r[i].wrapping_sub(t_r[i]))
                                    .wrapping_sub(b_l[i].wrapping_sub(t_l[i])))
                                .cast_signed();
                                if c > row_max {
                                    row_max = c;
                                }
                            }
                            if row_max >= need_i {
                                let target = row_max.cast_unsigned();
                                for i in 0..t_l.len() {
                                    let count = (b_r[i] - t_r[i]) - (b_l[i] - t_l[i]);
                                    if count == target {
                                        best = (count, x0 + i, top);
                                        shared_lb.fetch_max(
                                            count,
                                            core::sync::atomic::Ordering::Relaxed,
                                        );
                                        if count == max_possible {
                                            return best;
                                        }
                                        need = count.saturating_add(1);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    for top in top0..top1 {
                        let global_lb = shared_lb.load(core::sync::atomic::Ordering::Relaxed);
                        let need = global_lb.max(best.0.saturating_add(1));
                        let top_row = &sums[top * stride..];
                        let bot_row = &sums[(top + h) * stride..];
                        let row_ub = (bot_row[left_to - 1 + w] - top_row[left_to - 1 + w])
                            - (bot_row[left_from] - top_row[left_from]);
                        if row_ub < need {
                            continue;
                        }
                        let t_l = &top_row[left_from..left_to];
                        let b_l = &bot_row[left_from..left_to];
                        let t_r = &top_row[left_from + w..left_to + w];
                        let b_r = &bot_row[left_from + w..left_to + w];
                        let need_i = need.cast_signed();
                        let mut row_max = need_i - 1;
                        for i in 0..t_l.len() {
                            let c = ((b_r[i].wrapping_sub(t_r[i]))
                                .wrapping_sub(b_l[i].wrapping_sub(t_l[i])))
                            .cast_signed();
                            if c > row_max {
                                row_max = c;
                            }
                        }
                        if row_max >= need_i {
                            let target = row_max.cast_unsigned();
                            for i in 0..t_l.len() {
                                let count = (b_r[i] - t_r[i]) - (b_l[i] - t_l[i]);
                                if count == target {
                                    best = (count, left_from + i, top);
                                    shared_lb
                                        .fetch_max(count, core::sync::atomic::Ordering::Relaxed);
                                    if count == max_possible {
                                        return best;
                                    }
                                    break;
                                }
                            }
                        }
                    }
                }
                top0 = top1;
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
    #[expect(
        clippy::too_many_lines,
        reason = "row-strip and 32-column chunk-pruned parallel window threshold test"
    )]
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
        if top_from >= top_to || left_from >= left_to {
            return false;
        }
        let stride = self.width + 1;
        let sums = &self.sums;
        let found = core::sync::atomic::AtomicBool::new(false);
        let band_hits = |rows: core::ops::Range<usize>| {
            const CHUNK_W: usize = 32;
            let use_chunks = (left_to - left_from) >= CHUNK_W * 2;
            for top in rows {
                if found.load(core::sync::atomic::Ordering::Relaxed) {
                    return false;
                }
                let top_row = &sums[top * stride..];
                let bot_row = &sums[(top + h) * stride..];
                let row_ub = (bot_row[left_to - 1 + w] - top_row[left_to - 1 + w])
                    - (bot_row[left_from] - top_row[left_from]);
                if !exceeds(row_ub) {
                    continue;
                }
                if use_chunks {
                    let mut x0 = left_from;
                    while x0 < left_to {
                        let x1 = (x0 + CHUNK_W).min(left_to);
                        let r_x = x1 - 1 + w;
                        let chunk_ub = (bot_row[r_x] - top_row[r_x]) - (bot_row[x0] - top_row[x0]);
                        if exceeds(chunk_ub) {
                            let t_l = &top_row[x0..x1];
                            let b_l = &bot_row[x0..x1];
                            let t_r = &top_row[x0 + w..x1 + w];
                            let b_r = &bot_row[x0 + w..x1 + w];
                            let mut row_max = 0_i32;
                            for i in 0..t_l.len() {
                                let c = ((b_r[i].wrapping_sub(t_r[i]))
                                    .wrapping_sub(b_l[i].wrapping_sub(t_l[i])))
                                .cast_signed();
                                if c > row_max {
                                    row_max = c;
                                }
                            }
                            if exceeds(row_max.cast_unsigned()) {
                                found.store(true, core::sync::atomic::Ordering::Relaxed);
                                return true;
                            }
                        }
                        x0 = x1;
                    }
                } else {
                    let t_l = &top_row[left_from..left_to];
                    let b_l = &bot_row[left_from..left_to];
                    let t_r = &top_row[left_from + w..left_to + w];
                    let b_r = &bot_row[left_from + w..left_to + w];
                    let mut row_max = 0_i32;
                    for i in 0..t_l.len() {
                        let c = ((b_r[i].wrapping_sub(t_r[i]))
                            .wrapping_sub(b_l[i].wrapping_sub(t_l[i])))
                        .cast_signed();
                        if c > row_max {
                            row_max = c;
                        }
                    }
                    if exceeds(row_max.cast_unsigned()) {
                        found.store(true, core::sync::atomic::Ordering::Relaxed);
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

/// Side of one coarse tile in pixels, matching [`crate::bands::BAND_ROWS`].
pub(crate) const COARSE_TILE: usize = crate::bands::BAND_ROWS;

/// Result of a single-pass coarse `any_window_exceeds` test over a `CoarseTiles` grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CoarseAnyExceeds {
    /// An aligned tile rectangle strictly inside a valid window already passes `exceeds`.
    Exceeds,
    /// Every possible window position has an upper bound that does not pass `exceeds`.
    NoneExceeds,
    /// Exact pixel-level evaluation is required, restricted to this candidate crop.
    Crop(Bounds),
}

/// Coarse-tile plan for finding the exact densest window exceeding a threshold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DensestPlan {
    /// Window at `(0, 0)` is completely covered by full tiles and already achieves `w * h`
    /// (maximum possible count at the lexicographically earliest `(top, left)` position).
    Exact(u32, Bounds),
    /// Exact search is required over `crop`, seeded with proven lower bound `min_lb`
    /// (`min_lb == 0` if no aligned lower bound exceeded the threshold).
    Crop { crop: Bounds, min_lb: u32 },
}

/// Reusable scratch buffers for [`CoarseTiles::classify_tile_cover`], avoiding per-frame
/// heap allocations for difference grids, span lists, and tile states.
#[derive(Clone, Debug, Default)]
pub(crate) struct TileCoverScratch {
    guar: Vec<i32>,
    poss: Vec<i32>,
    pub(crate) tile_state: Vec<u8>,
    x_spans: Vec<(usize, usize)>,
    y_spans: Vec<(usize, usize)>,
}

/// Exact three-state coarse-tile classification for sliding-window coverage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TileCoverPlan {
    /// No active pixel can be covered by any qualifying window.
    Empty,
    /// Every active pixel is guaranteed to lie inside a qualifying window.
    AllCovered,
    /// Every active tile is strictly decided (`1` = covered, `0` = uncovered); no pixel integral needed.
    /// Tile states are written into [`TileCoverScratch::tile_state`].
    ExactTiles { tile_w: usize },
    /// Some active tiles (`2`) are ambiguous and require a cropped pixel integral over `crop`.
    /// Tile states are written into [`TileCoverScratch::tile_state`].
    Partial { tile_w: usize, crop: Bounds },
}

/// A `16×16`-tile integral image (`~33 KB` at 1080p) providing exact upper and
/// lower bounds on every sliding window position before falling back to a
/// full-resolution [`Integral`].
#[derive(Clone, Debug, Default)]
pub(crate) struct CoarseTiles {
    frame_width: usize,
    frame_height: usize,
    tile_w: usize,
    tile_h: usize,
    /// `(tile_h + 1)` rows of `(tile_w + 1)` prefix sums.
    sums: Vec<u32>,
}

impl CoarseTiles {
    /// Builds a coarse tile integral table from a flat row-major slice of `tile_h * tile_w` counts.
    pub(crate) fn from_flat_counts(
        frame_width: usize,
        frame_height: usize,
        flat_counts: &[u32],
    ) -> Self {
        let tile_w = frame_width.div_ceil(COARSE_TILE);
        let tile_h = frame_height.div_ceil(COARSE_TILE);
        let stride = tile_w + 1;
        let mut sums = vec![0_u32; stride * (tile_h + 1)];
        for ty in 0..tile_h {
            let above_base = ty * stride;
            let cur_base = (ty + 1) * stride;
            let row_counts = &flat_counts[ty * tile_w..(ty + 1) * tile_w];
            let mut row_acc = 0_u32;
            for (tx, &c) in row_counts.iter().enumerate() {
                row_acc += c;
                sums[cur_base + tx + 1] = sums[above_base + tx + 1] + row_acc;
            }
        }
        Self {
            frame_width,
            frame_height,
            tile_w,
            tile_h,
            sums,
        }
    }

    /// Builds the coarse tile integral from per-band tile counts (`tile_h` bands,
    /// each of length `tile_w`).
    pub(crate) fn from_band_counts(
        frame_width: usize,
        frame_height: usize,
        band_counts: &[Vec<u32>],
    ) -> Self {
        let tile_w = frame_width.div_ceil(COARSE_TILE);
        let tile_h = frame_height.div_ceil(COARSE_TILE);
        let stride = tile_w + 1;
        let mut sums = vec![0_u32; stride * (tile_h + 1)];
        for (ty, row_counts) in band_counts.iter().enumerate() {
            let above_base = ty * stride;
            let cur_base = (ty + 1) * stride;
            let mut row_acc = 0_u32;
            for (tx, &c) in row_counts.iter().enumerate() {
                row_acc += c;
                sums[cur_base + tx + 1] = sums[above_base + tx + 1] + row_acc;
            }
        }
        Self {
            frame_width,
            frame_height,
            tile_w,
            tile_h,
            sums,
        }
    }

    /// Builds [`CoarseTiles`] directly from compact per-band `u16` tile counts (`None` = all-zero band).
    pub(crate) fn from_band_counts_u16(
        frame_width: usize,
        frame_height: usize,
        band_counts: &[Option<&[u16]>],
    ) -> Self {
        let tile_w = frame_width.div_ceil(COARSE_TILE);
        let tile_h = frame_height.div_ceil(COARSE_TILE);
        let stride = tile_w + 1;
        let mut sums = vec![0_u32; stride * (tile_h + 1)];
        for (ty, row_opt) in band_counts.iter().enumerate() {
            let above_base = ty * stride;
            let cur_base = (ty + 1) * stride;
            if let Some(row_counts) = row_opt {
                let mut row_acc = 0_u32;
                for (tx, &c) in row_counts.iter().enumerate() {
                    row_acc += u32::from(c);
                    sums[cur_base + tx + 1] = sums[above_base + tx + 1] + row_acc;
                }
            } else {
                let (above, cur) = sums.split_at_mut(cur_base);
                cur[..stride].copy_from_slice(&above[above_base..above_base + stride]);
            }
        }
        Self {
            frame_width,
            frame_height,
            tile_w,
            tile_h,
            sums,
        }
    }

    /// Builds [`CoarseTiles`] directly from packed per-band `u64` tile counts (four little-endian
    /// `u16` counts per `u64`; `None` = all-zero band).
    #[cfg(test)]
    pub(crate) fn from_band_counts_u64_packed(
        frame_width: usize,
        frame_height: usize,
        band_counts: &[Option<&[u64]>],
    ) -> Self {
        let mut ct = Self::default();
        ct.fill_from_band_counts_u64_packed(frame_width, frame_height, band_counts.iter().copied());
        ct
    }

    /// Rebuilds this [`CoarseTiles`] in place from packed per-band `u64` tile counts (four
    /// little-endian `u16` counts per `u64`; `None` = all-zero band), reusing `self.sums` across
    /// queries with zero heap allocations once sized.
    pub(crate) fn fill_from_band_counts_u64_packed<'a>(
        &mut self,
        frame_width: usize,
        frame_height: usize,
        band_counts: impl IntoIterator<Item = Option<&'a [u64]>>,
    ) {
        let tile_w = frame_width.div_ceil(COARSE_TILE);
        let tile_h = frame_height.div_ceil(COARSE_TILE);
        let stride = tile_w + 1;
        let needed = stride * (tile_h + 1);
        self.frame_width = frame_width;
        self.frame_height = frame_height;
        self.tile_w = tile_w;
        self.tile_h = tile_h;
        self.sums.resize(needed, 0);
        self.sums[..stride].fill(0);
        for (ty, row_opt) in band_counts.into_iter().enumerate() {
            let above_base = ty * stride;
            let cur_base = (ty + 1) * stride;
            let (above_all, cur_all) = self.sums.split_at_mut(cur_base);
            let above = &above_all[above_base..above_base + stride];
            let cur = &mut cur_all[..stride];
            if let Some(row_words) = row_opt {
                cur[0] = 0;
                let mut row_acc = 0_u32;
                let mut tx = 0_usize;
                for &w in row_words {
                    let b = w.to_le_bytes();
                    let c0 = u32::from(u16::from_le_bytes([b[0], b[1]]));
                    let c1 = u32::from(u16::from_le_bytes([b[2], b[3]]));
                    let c2 = u32::from(u16::from_le_bytes([b[4], b[5]]));
                    let c3 = u32::from(u16::from_le_bytes([b[6], b[7]]));
                    if tx + 4 <= tile_w {
                        row_acc += c0;
                        cur[tx + 1] = above[tx + 1] + row_acc;
                        row_acc += c1;
                        cur[tx + 2] = above[tx + 2] + row_acc;
                        row_acc += c2;
                        cur[tx + 3] = above[tx + 3] + row_acc;
                        row_acc += c3;
                        cur[tx + 4] = above[tx + 4] + row_acc;
                        tx += 4;
                    } else {
                        for c in [c0, c1, c2, c3] {
                            if tx < tile_w {
                                row_acc += c;
                                cur[tx + 1] = above[tx + 1] + row_acc;
                                tx += 1;
                            }
                        }
                    }
                }
                for col in tx..tile_w {
                    cur[col + 1] = above[col + 1] + row_acc;
                }
            } else {
                cur.copy_from_slice(above);
            }
        }
    }

    /// Exact 2D core-bounded upper bound on any `w × h` window whose top-left `(x, y)`
    /// lies in tile `(tx, ty)` (`[tx*16..(tx+1)*16) × [ty*16..(ty+1)*16)`).
    #[inline]
    #[expect(
        clippy::similar_names,
        clippy::too_many_arguments,
        reason = "paired x/y tile coordinates and precomputed core window geometry"
    )]
    fn tile_cell_upper_bound(
        &self,
        tx: usize,
        ty: usize,
        tw_in: usize,
        th_in: usize,
        tw_sup: usize,
        th_sup: usize,
        max_win_px: u32,
        core_slack: u32,
        has_core: bool,
    ) -> u32 {
        let end_x = (tx + tw_sup).min(self.tile_w);
        let end_y = (ty + th_sup).min(self.tile_h);
        let rect_cnt = self.count(tx, ty, end_x, end_y);
        if has_core {
            let core_cnt = self.count(tx + 1, ty + 1, tx + tw_in, ty + th_in);
            core_cnt + (rect_cnt - core_cnt).min(core_slack)
        } else {
            rect_cnt.min(max_win_px)
        }
    }

    /// Computes `(best_lb, first_full_tile)` across all valid aligned tile rectangles for a
    /// `w × h` window: `best_lb` is a proven lower bound on the maximum window count, and
    /// `first_full_tile` is the earliest `(tx, ty)` (smallest `ty`, then smallest `tx`) whose
    /// covering tiles are 100% full (guaranteeing exact count `w * h` at `(tx * 16, ty * 16)`).
    #[expect(
        clippy::similar_names,
        reason = "paired x/y tile coordinates and spans"
    )]
    fn aligned_lower_bound(&self, w: usize, h: usize) -> (u32, Option<(usize, usize)>) {
        if w == 0 || h == 0 {
            return (0, None);
        }
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        let max_tx = (self.frame_width - w) / COARSE_TILE;
        let max_ty = (self.frame_height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw_ceil = w.div_ceil(COARSE_TILE);
        let th_ceil = h.div_ceil(COARSE_TILE);
        let mut best = 0_u32;
        let mut first_full: Option<(usize, usize)> = None;
        if tw_in > 0 && th_in > 0 {
            let max_tx_in = (self.frame_width / COARSE_TILE).saturating_sub(tw_in);
            let max_ty_in = (self.frame_height / COARSE_TILE).saturating_sub(th_in);
            for ty in 0..=max_ty_in {
                let ty_in = ty + th_in;
                for tx in 0..=max_tx_in {
                    best = best.max(self.count(tx, ty, tx + tw_in, ty_in));
                }
            }
        }
        // Check if any tile-aligned window `(tx * 16, ty * 16)` is completely covered by full tiles.
        let full_inner_needed =
            u32::try_from((tw_in * COARSE_TILE) * (th_in * COARSE_TILE)).unwrap_or(u32::MAX);
        if tw_in == 0 || th_in == 0 || best == full_inner_needed {
            'find_full: for ty in 0..=max_ty {
                let ty_end = ty + th_ceil;
                let tile_px_h = (ty_end * COARSE_TILE).min(self.frame_height) - ty * COARSE_TILE;
                for tx in 0..=max_tx {
                    let tx_end = tx + tw_ceil;
                    let tile_px_w = (tx_end * COARSE_TILE).min(self.frame_width) - tx * COARSE_TILE;
                    let full_area = u32::try_from(tile_px_w * tile_px_h).unwrap_or(u32::MAX);
                    if self.count(tx, ty, tx_end, ty_end) == full_area {
                        best = max_win_px;
                        first_full = Some((tx, ty));
                        break 'find_full;
                    }
                }
            }
        }
        (best, first_full)
    }

    /// Exact `(lower, upper)` bounds on the maximum pixel count of any `win_w × win_h` window.
    #[expect(
        clippy::similar_names,
        reason = "tile coordinates and spans come in axis pairs (tx/ty, tw/th)"
    )]
    pub(crate) fn max_window_bounds(&self, win_w: u32, win_h: u32) -> (u32, u32) {
        if self.frame_width == 0 || self.frame_height == 0 {
            return (0, 0);
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        if w == 0 || h == 0 {
            return (0, 0);
        }
        let (lower, first_full) = self.aligned_lower_bound(w, h);
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        if first_full.is_some() {
            return (max_win_px, max_win_px);
        }
        let max_tx = (self.frame_width - w) / COARSE_TILE;
        let max_ty = (self.frame_height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw_sup = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th_sup = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let has_core = tw_in >= 2 && th_in >= 2;
        let core_area = if has_core {
            u32::try_from(((tw_in - 1) * COARSE_TILE) * ((th_in - 1) * COARSE_TILE))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let core_slack = max_win_px.saturating_sub(core_area);
        let mut upper = lower;
        for ty in 0..=max_ty {
            for tx in 0..=max_tx {
                upper = upper.max(self.tile_cell_upper_bound(
                    tx, ty, tw_in, th_in, tw_sup, th_sup, max_win_px, core_slack, has_core,
                ));
            }
        }
        (lower, upper)
    }

    #[inline]
    pub(crate) fn total(&self) -> u32 {
        self.sums.last().copied().unwrap_or(0)
    }

    #[inline]
    fn count(&self, tx0: usize, ty0: usize, tx1: usize, ty1: usize) -> u32 {
        let stride = self.tile_w + 1;
        let up_to = |tx: usize| self.sums[ty1 * stride + tx] - self.sums[ty0 * stride + tx];
        up_to(tx1) - up_to(tx0)
    }

    /// Exact maximum upper bound across all positions of a `win_w × win_h` window.
    #[expect(
        clippy::similar_names,
        reason = "tile coordinates and spans come in axis pairs (tx/ty, tw/th), the naming of count"
    )]
    pub(crate) fn max_window_upper_bound(&self, win_w: u32, win_h: u32) -> u32 {
        if self.frame_width == 0 || self.frame_height == 0 {
            return 0;
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        if w == 0 || h == 0 {
            return 0;
        }
        let max_tx = (self.frame_width - w) / COARSE_TILE;
        let max_ty = (self.frame_height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw_sup = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th_sup = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        let has_core = tw_in >= 2 && th_in >= 2;
        let core_area = if has_core {
            u32::try_from(((tw_in - 1) * COARSE_TILE) * ((th_in - 1) * COARSE_TILE))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let core_slack = max_win_px.saturating_sub(core_area);
        let mut best = 0_u32;
        for ty in 0..=max_ty {
            for tx in 0..=max_tx {
                best = best.max(self.tile_cell_upper_bound(
                    tx, ty, tw_in, th_in, tw_sup, th_sup, max_win_px, core_slack, has_core,
                ));
            }
        }
        best
    }

    /// Plans exact densest-window evaluation for windows exceeding `exceeds`:
    /// returns `None` when no window can exceed, `Some(DensestPlan::Exact(..))` when
    /// `(0, 0)` is already completely filled, or `Some(DensestPlan::Crop { crop, min_lb })`
    /// covering every window that can tie or beat the proven aligned lower bound and win
    /// `(top, left)` tie-breaking.
    #[expect(
        clippy::similar_names,
        reason = "paired x/y tile coordinates and spans"
    )]
    pub(crate) fn plan_densest_window(
        &self,
        win_w: u32,
        win_h: u32,
        exceeds: impl Fn(u32) -> bool,
    ) -> Option<DensestPlan> {
        if self.frame_width == 0 || self.frame_height == 0 {
            return None;
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        if w == 0 || h == 0 {
            return None;
        }
        let edge = |n| u32::try_from(n).expect("frame edges fit in 32 bits");
        let (best, first_full) = self.aligned_lower_bound(w, h);
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        if let Some((0, 0)) = first_full {
            return exceeds(max_win_px).then(|| {
                DensestPlan::Exact(
                    max_win_px,
                    Bounds {
                        left: 0,
                        top: 0,
                        right: edge(w),
                        bottom: edge(h),
                    },
                )
            });
        }
        let last_column = (self.frame_width - w) / COARSE_TILE;
        let last_row = (self.frame_height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let has_core = tw_in >= 2 && th_in >= 2;
        let core_area = if has_core {
            u32::try_from(((tw_in - 1) * COARSE_TILE) * ((th_in - 1) * COARSE_TILE))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let core_slack = max_win_px.saturating_sub(core_area);
        let mut left = self.tile_w;
        let mut top = self.tile_h;
        let mut right = 0;
        let mut bottom = 0;
        let ty_limit = first_full.map_or(last_row, |(_, ty_f)| ty_f);
        for ty in 0..=ty_limit {
            let end_y = (ty + th).min(self.tile_h);
            let tx_limit = match first_full {
                Some((tx_f, ty_f)) if ty == ty_f => tx_f,
                _ => last_column,
            };
            for tx in 0..=tx_limit {
                let upper = self.tile_cell_upper_bound(
                    tx, ty, tw_in, th_in, tw, th, max_win_px, core_slack, has_core,
                );
                if upper >= best && exceeds(upper) {
                    let end_x = (tx + tw).min(self.tile_w);
                    left = left.min(tx);
                    top = top.min(ty);
                    right = right.max(end_x);
                    bottom = bottom.max(end_y);
                }
            }
        }
        if right == 0 {
            return None;
        }
        let crop = Bounds {
            left: edge(left * COARSE_TILE),
            top: edge(top * COARSE_TILE),
            right: edge((right * COARSE_TILE).min(self.frame_width)),
            bottom: edge((bottom * COARSE_TILE).min(self.frame_height)),
        };
        let min_lb = if exceeds(best) { best } else { 0 };
        Some(DensestPlan::Crop { crop, min_lb })
    }

    /// Bound all windows that can pass the threshold and tie or beat
    /// the best aligned tile rectangle that fits inside a window.
    pub(crate) fn candidate_pixels(
        &self,
        win_w: u32,
        win_h: u32,
        exceeds: impl Fn(u32) -> bool,
    ) -> Option<Bounds> {
        match self.plan_densest_window(win_w, win_h, exceeds)? {
            DensestPlan::Exact(_, win) => Some(win),
            DensestPlan::Crop { crop, .. } => Some(crop),
        }
    }

    /// Single-pass early-exit coarse `any_window_exceeds` check replacing a double scan of
    /// `max_window_bounds` + `candidate_pixels_any_exceeds`.
    #[expect(
        clippy::similar_names,
        reason = "paired x/y tile coordinates and spans"
    )]
    pub(crate) fn eval_any_exceeds(
        &self,
        win_w: u32,
        win_h: u32,
        exceeds: impl Fn(u32) -> bool,
    ) -> CoarseAnyExceeds {
        if self.frame_width == 0 || self.frame_height == 0 {
            return CoarseAnyExceeds::NoneExceeds;
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        if w == 0 || h == 0 {
            return CoarseAnyExceeds::NoneExceeds;
        }
        let last_column = (self.frame_width - w) / COARSE_TILE;
        let last_row = (self.frame_height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let has_in = tw_in > 0 && th_in > 0;
        let tw = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        let has_core = tw_in >= 2 && th_in >= 2;
        let core_area = if has_core {
            u32::try_from(((tw_in - 1) * COARSE_TILE) * ((th_in - 1) * COARSE_TILE))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let core_slack = max_win_px.saturating_sub(core_area);
        let mut left = self.tile_w;
        let mut top = self.tile_h;
        let mut right = 0;
        let mut bottom = 0;
        for ty in 0..=last_row {
            let end_y = (ty + th).min(self.tile_h);
            for tx in 0..=last_column {
                let upper = self.tile_cell_upper_bound(
                    tx, ty, tw_in, th_in, tw, th, max_win_px, core_slack, has_core,
                );
                if exceeds(upper) {
                    if has_in && exceeds(self.count(tx, ty, tx + tw_in, ty + th_in)) {
                        return CoarseAnyExceeds::Exceeds;
                    }
                    let end_x = (tx + tw).min(self.tile_w);
                    left = left.min(tx);
                    top = top.min(ty);
                    right = right.max(end_x);
                    bottom = bottom.max(end_y);
                }
            }
        }
        if right == 0 {
            return CoarseAnyExceeds::NoneExceeds;
        }
        if has_in {
            let max_tx_in = (self.frame_width / COARSE_TILE).saturating_sub(tw_in);
            let max_ty_in = (self.frame_height / COARSE_TILE).saturating_sub(th_in);
            if max_tx_in > last_column {
                for ty in 0..=max_ty_in {
                    for tx in (last_column + 1)..=max_tx_in {
                        if exceeds(self.count(tx, ty, tx + tw_in, ty + th_in)) {
                            return CoarseAnyExceeds::Exceeds;
                        }
                    }
                }
            }
            if max_ty_in > last_row {
                for ty in (last_row + 1)..=max_ty_in {
                    for tx in 0..=last_column.min(max_tx_in) {
                        if exceeds(self.count(tx, ty, tx + tw_in, ty + th_in)) {
                            return CoarseAnyExceeds::Exceeds;
                        }
                    }
                }
            }
        }
        let edge = |n| u32::try_from(n).expect("frame edges fit in 32 bits");
        CoarseAnyExceeds::Crop(Bounds {
            left: edge(left * COARSE_TILE),
            top: edge(top * COARSE_TILE),
            right: edge((right * COARSE_TILE).min(self.frame_width)),
            bottom: edge((bottom * COARSE_TILE).min(self.frame_height)),
        })
    }

    /// Bound ALL windows whose coarse upper bound passes `exceeds` (without pruning against
    /// `best` or full-tile tie-breaking), needed when testing a subset of pixels (such as
    /// excluding paused runs) whose maximum may lie outside the densest full-set crop.
    #[expect(
        clippy::similar_names,
        reason = "paired x/y tile coordinates and spans"
    )]
    pub(crate) fn candidate_pixels_any_exceeds(
        &self,
        win_w: u32,
        win_h: u32,
        exceeds: impl Fn(u32) -> bool,
    ) -> Option<Bounds> {
        if self.frame_width == 0 || self.frame_height == 0 {
            return None;
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        if w == 0 || h == 0 {
            return None;
        }
        let last_column = (self.frame_width - w) / COARSE_TILE;
        let last_row = (self.frame_height - h) / COARSE_TILE;
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let max_win_px = u32::try_from(w * h).unwrap_or(u32::MAX);
        let has_core = tw_in >= 2 && th_in >= 2;
        let core_area = if has_core {
            u32::try_from(((tw_in - 1) * COARSE_TILE) * ((th_in - 1) * COARSE_TILE))
                .unwrap_or(u32::MAX)
        } else {
            0
        };
        let core_slack = max_win_px.saturating_sub(core_area);
        let mut left = self.tile_w;
        let mut top = self.tile_h;
        let mut right = 0;
        let mut bottom = 0;
        for ty in 0..=last_row {
            let end_y = (ty + th).min(self.tile_h);
            for tx in 0..=last_column {
                let upper = self.tile_cell_upper_bound(
                    tx, ty, tw_in, th_in, tw, th, max_win_px, core_slack, has_core,
                );
                if exceeds(upper) {
                    let end_x = (tx + tw).min(self.tile_w);
                    left = left.min(tx);
                    top = top.min(ty);
                    right = right.max(end_x);
                    bottom = bottom.max(end_y);
                }
            }
        }
        let edge = |n| u32::try_from(n).expect("frame edges fit in 32 bits");
        (right != 0).then(|| Bounds {
            left: edge(left * COARSE_TILE),
            top: edge(top * COARSE_TILE),
            right: edge((right * COARSE_TILE).min(self.frame_width)),
            bottom: edge((bottom * COARSE_TILE).min(self.frame_height)),
        })
    }

    /// Classifies every coarse tile as guaranteed covered, guaranteed uncovered, or ambiguous
    /// under `win_w × win_h` windows exceeding `exceeds`.
    #[expect(
        clippy::similar_names,
        clippy::too_many_lines,
        reason = "paired x/y tile difference arrays for exact lower and upper window coverage bounds"
    )]
    pub(crate) fn classify_tile_cover(
        &self,
        win_w: u32,
        win_h: u32,
        scratch: &mut TileCoverScratch,
        exceeds: impl Fn(u32) -> bool,
    ) -> TileCoverPlan {
        if self.frame_width == 0 || self.frame_height == 0 {
            return TileCoverPlan::Empty;
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        let tw_in = w / COARSE_TILE;
        let th_in = h / COARSE_TILE;
        let tw_sup = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th_sup = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let max_tx = (self.frame_width - w) / COARSE_TILE;
        let max_ty = (self.frame_height - h) / COARSE_TILE;
        let stride = self.tile_w + 1;
        let grid_len = (self.tile_h + 1) * stride;
        scratch.guar.clear();
        scratch.guar.resize(grid_len, 0);
        scratch.poss.clear();
        scratch.poss.resize(grid_len, 0);
        let mark = |buf: &mut [i32], tx0: usize, ty0: usize, tx1: usize, ty1: usize| {
            buf[ty0 * stride + tx0] += 1;
            buf[ty0 * stride + tx1] -= 1;
            buf[ty1 * stride + tx0] -= 1;
            buf[ty1 * stride + tx1] += 1;
        };

        if tw_in > 0 && th_in > 0 {
            scratch.x_spans.clear();
            scratch
                .x_spans
                .extend((0..=max_tx).map(|tx| (tx, tx + tw_in)));
            if !self.frame_width.is_multiple_of(COARSE_TILE) {
                let tx0 = (self.frame_width - w).div_ceil(COARSE_TILE);
                if tx0 < self.tile_w && scratch.x_spans.last() != Some(&(tx0, self.tile_w)) {
                    scratch.x_spans.push((tx0, self.tile_w));
                }
            }
            scratch.y_spans.clear();
            scratch
                .y_spans
                .extend((0..=max_ty).map(|ty| (ty, ty + th_in)));
            if !self.frame_height.is_multiple_of(COARSE_TILE) {
                let ty0 = (self.frame_height - h).div_ceil(COARSE_TILE);
                if ty0 < self.tile_h && scratch.y_spans.last() != Some(&(ty0, self.tile_h)) {
                    scratch.y_spans.push((ty0, self.tile_h));
                }
            }
            for &(ty0, ty1) in &scratch.y_spans {
                for &(tx0, tx1) in &scratch.x_spans {
                    if exceeds(self.count(tx0, ty0, tx1, ty1)) {
                        mark(&mut scratch.guar, tx0, ty0, tx1, ty1);
                    }
                }
            }
        }
        for ty in 0..=max_ty {
            let ty1 = (ty + th_sup).min(self.tile_h);
            for tx in 0..=max_tx {
                let tx1 = (tx + tw_sup).min(self.tile_w);
                if exceeds(self.count(tx, ty, tx1, ty1)) {
                    mark(&mut scratch.poss, tx, ty, tx1, ty1);
                }
            }
        }

        scratch.tile_state.clear();
        scratch.tile_state.resize(self.tile_w * self.tile_h, 0);
        let guar = scratch.guar.as_mut_slice();
        let poss = scratch.poss.as_mut_slice();
        let tile_state = scratch.tile_state.as_mut_slice();
        let mut any_covered = false;
        let mut any_uncovered = false;
        let mut ambig_left = self.tile_w;
        let mut ambig_top = self.tile_h;
        let mut ambig_right = 0_usize;
        let mut ambig_bottom = 0_usize;
        for ty in 0..self.tile_h {
            let mut g_acc = 0_i32;
            let mut p_acc = 0_i32;
            for tx in 0..self.tile_w {
                let idx = ty * stride + tx;
                g_acc += guar[idx];
                p_acc += poss[idx];
                let g_above = if ty > 0 {
                    guar[(ty - 1) * stride + tx]
                } else {
                    0
                };
                let p_above = if ty > 0 {
                    poss[(ty - 1) * stride + tx]
                } else {
                    0
                };
                let g_cov = g_acc + g_above;
                let p_cov = p_acc + p_above;
                guar[idx] = g_cov;
                poss[idx] = p_cov;
                if self.count(tx, ty, tx + 1, ty + 1) == 0 {
                    continue;
                }
                if g_cov > 0 {
                    tile_state[ty * self.tile_w + tx] = 1;
                    any_covered = true;
                } else if p_cov <= 0 {
                    any_uncovered = true;
                } else {
                    tile_state[ty * self.tile_w + tx] = 2;
                    ambig_left = ambig_left.min(tx);
                    ambig_top = ambig_top.min(ty);
                    ambig_right = ambig_right.max(tx + 1);
                    ambig_bottom = ambig_bottom.max(ty + 1);
                }
            }
        }
        if ambig_right == 0 {
            if !any_covered {
                TileCoverPlan::Empty
            } else if !any_uncovered {
                TileCoverPlan::AllCovered
            } else {
                TileCoverPlan::ExactTiles {
                    tile_w: self.tile_w,
                }
            }
        } else {
            let x0 = ambig_left * COARSE_TILE;
            let y0 = ambig_top * COARSE_TILE;
            let x1 = (ambig_right * COARSE_TILE).min(self.frame_width);
            let y1 = (ambig_bottom * COARSE_TILE).min(self.frame_height);
            let crop = Bounds {
                left: u32::try_from(x0.saturating_sub(w - 1)).expect("fits u32"),
                top: u32::try_from(y0.saturating_sub(h - 1)).expect("fits u32"),
                right: u32::try_from((x1 + w - 1).min(self.frame_width)).expect("fits u32"),
                bottom: u32::try_from((y1 + h - 1).min(self.frame_height)).expect("fits u32"),
            };
            TileCoverPlan::Partial {
                tile_w: self.tile_w,
                crop,
            }
        }
    }

    /// Decides whether any `win_w × win_h` window satisfies the monotone predicate
    /// `exceeds` using coarse tile bounds alone: returns `Some(true)` if an aligned
    /// lower bound already exceeds, `Some(false)` if no tile upper bound can exceed,
    /// or `None` when exact full-resolution evaluation is needed.
    #[expect(
        clippy::similar_names,
        reason = "tile coordinates and spans come in axis pairs (tx/ty, tw/th), the naming of count"
    )]
    pub(crate) fn any_window_exceeds(
        &self,
        win_w: u32,
        win_h: u32,
        exceeds: impl Fn(u32) -> bool,
    ) -> Option<bool> {
        if self.frame_width == 0 || self.frame_height == 0 {
            return Some(exceeds(0));
        }
        let w = clipped(win_w, self.frame_width);
        let h = clipped(win_h, self.frame_height);
        let max_tx = (self.frame_width - w) / COARSE_TILE;
        let max_ty = (self.frame_height - h) / COARSE_TILE;
        let tw_sup = (w + COARSE_TILE - 2) / COARSE_TILE + 1;
        let th_sup = (h + COARSE_TILE - 2) / COARSE_TILE + 1;
        let tw_inf = w / COARSE_TILE;
        let th_inf = h / COARSE_TILE;
        let can_align = tw_inf > 0 && th_inf > 0;
        let mut maybe = false;
        for ty in 0..=max_ty {
            let ty_end = (ty + th_sup).min(self.tile_h);
            let y_aligned = can_align && ty * COARSE_TILE + h <= self.frame_height;
            for tx in 0..=max_tx {
                let tx_end = (tx + tw_sup).min(self.tile_w);
                let ub = self.count(tx, ty, tx_end, ty_end);
                if exceeds(ub) {
                    if y_aligned && tx * COARSE_TILE + w <= self.frame_width {
                        let lb = self.count(tx, ty, tx + tw_inf, ty + th_inf);
                        if exceeds(lb) {
                            return Some(true);
                        }
                    }
                    maybe = true;
                }
            }
        }
        (!maybe).then_some(false)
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
    /// whether any position passed. Once a count passes, every larger count must pass.
    pub(crate) fn mark(
        &mut self,
        set: &Integral,
        width: u32,
        height: u32,
        bands: &Bands,
        passes: impl Fn(u32) -> bool + Sync,
    ) -> bool {
        const GROUP: usize = 32;
        let positions = set.positions(width, height);
        self.positions = positions;
        let set_stride = set.width + 1;
        let set_sums = &set.sums;
        let w = positions.width;
        let h = positions.height;
        self.passed.fill_rows(
            positions.columns,
            positions.rows,
            bands,
            |top, sums, above| {
                let top_row = &set_sums[top * set_stride..];
                let bottom_row = &set_sums[(top + h) * set_stride..];
                let up_to = |column: usize| bottom_row[column] - top_row[column];
                let mut prefix = 0_u32;
                let no_above = above.is_empty();
                for (group, chunk) in sums.chunks_mut(GROUP).enumerate() {
                    let first = GROUP * group;
                    let clen = chunk.len();
                    let last = first + clen - 1;
                    // Each window lies inside the union and contains the intersection.
                    // Only test individual positions when those bounds disagree.
                    if !passes(up_to(last + w) - up_to(first)) {
                        if no_above {
                            chunk.fill(prefix);
                        } else {
                            for (dst, &ab) in chunk.iter_mut().zip(&above[first..first + clen]) {
                                *dst = prefix + ab;
                            }
                        }
                    } else if last <= first + w && passes(up_to(first + w) - up_to(last)) {
                        if no_above {
                            for dst in chunk.iter_mut() {
                                prefix += 1;
                                *dst = prefix;
                            }
                        } else {
                            for (dst, &ab) in chunk.iter_mut().zip(&above[first..first + clen]) {
                                prefix += 1;
                                *dst = prefix + ab;
                            }
                        }
                    } else if no_above {
                        for (offset, dst) in chunk.iter_mut().enumerate() {
                            let left = first + offset;
                            prefix += u32::from(passes(up_to(left + w) - up_to(left)));
                            *dst = prefix;
                        }
                    } else {
                        for (offset, (dst, &ab)) in chunk
                            .iter_mut()
                            .zip(&above[first..first + clen])
                            .enumerate()
                        {
                            let left = first + offset;
                            prefix += u32::from(passes(up_to(left + w) - up_to(left)));
                            *dst = prefix + ab;
                        }
                    }
                }
            },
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
    fn marked_windows_match_every_position_including_ties_and_partial_groups() {
        const WIDTH: usize = 130;
        const HEIGHT: usize = 33;
        let mut set = Integral::default();
        let mut cover = Cover::default();
        for threads in [1, 2, 3, 16] {
            let threads = NonZeroUsize::new(threads).expect("at least one thread");
            let bands = Bands::with_threads(WIDTH, threads).expect("threads");
            // The solid rectangle exercises both bounds. Stripes put exactly a quarter of a
            // window in the set when its width is a multiple of four.
            for stripes in [false, true] {
                set.fill(WIDTH, HEIGHT, &bands, |i| {
                    let x = i % WIDTH;
                    if stripes { x.is_multiple_of(4) } else { x < 72 }
                });
                for (width, height) in [(4, 4), (36, 4), (66, 5), (132, 3), (64, 36)] {
                    let positions = set.positions(width, height);
                    for inclusive in [false, true] {
                        let passes = |count: u32| {
                            let area = width * height;
                            4 * count > area || (inclusive && 4 * count == area)
                        };
                        let any = cover.mark(&set, width, height, &bands, passes);
                        let mut expected = false;
                        for top in 0..positions.rows {
                            for left in 0..positions.columns {
                                let right = left + positions.width;
                                let bottom = top + positions.height;
                                let pass = passes(set.count(left, top, right, bottom));
                                expected |= pass;
                                assert_eq!(
                                    cover.passed.count(left, top, left + 1, top + 1),
                                    u32::from(pass),
                                    "{width} by {height} at ({left}, {top})"
                                );
                            }
                        }
                        assert_eq!(any, expected);
                    }
                }
            }
        }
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

    fn brute_force_densest(set: &Integral, win_w: u32, win_h: u32) -> (u32, Bounds) {
        let positions = set.positions(win_w, win_h);
        let w = positions.width;
        let h = positions.height;
        let mut best = (0_u32, 0_usize, 0_usize);
        for top in 0..positions.rows {
            for left in 0..positions.columns {
                let c = set.count(left, top, left + w, top + h);
                if c > best.0 {
                    best = (c, left, top);
                }
            }
        }
        (
            best.0,
            Bounds {
                left: u32::try_from(best.1).expect("fits"),
                top: u32::try_from(best.2).expect("fits"),
                right: u32::try_from(best.1 + w).expect("fits"),
                bottom: u32::try_from(best.2 + h).expect("fits"),
            },
        )
    }

    fn coarse_from_grid(width: usize, height: usize, grid: &[bool]) -> CoarseTiles {
        let tw = width.div_ceil(COARSE_TILE);
        let th = height.div_ceil(COARSE_TILE);
        let mut flat = vec![0_u32; tw * th];
        for y in 0..height {
            for x in 0..width {
                if grid[y * width + x] {
                    flat[(y / COARSE_TILE) * tw + (x / COARSE_TILE)] += 1;
                }
            }
        }
        CoarseTiles::from_flat_counts(width, height, &flat)
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "multi-case test verifying pruned densest window and plans against brute force"
    )]
    fn densest_window_pruned_and_plan_match_brute_force_with_ties() {
        let cases: Vec<(usize, usize, u32, u32, Vec<bool>)> = {
            let mut out = Vec::new();
            // 1. Solid full frame -> Exact((0,0)) fast path!
            out.push((192, 112, 65, 48, vec![true; 192 * 112]));
            // 2. Letterboxed solid frame with top black bars (`y >= 20`, so `ty_full == 2` at `y = 32`,
            //    while `y = 20` is ALSO full and must win tie-breaking!).
            {
                let (w, h) = (192, 128);
                let mut g = vec![false; w * h];
                for y in 20..108 {
                    for x in 0..w {
                        g[y * w + x] = true;
                    }
                }
                out.push((w, h, 65, 48, g));
            }
            // 3. Adversarial tie-breaking: 4 identical disjoint dense patches across different bands & chunks!
            {
                let (w, h) = (210, 125);
                let mut g = vec![false; w * h];
                for &(ox, oy) in &[(130, 60), (20, 60), (140, 17), (14, 17)] {
                    for dy in 0..40 {
                        for dx in 0..50 {
                            g[(oy + dy) * w + (ox + dx)] = (dx + dy) % 3 != 0;
                        }
                    }
                }
                out.push((w, h, 50, 40, g));
            }
            // 4. Deterministic pseudo-random sparse/medium/dense grids including non-16-aligned edges.
            let mut seed = 0x1234_5678_9ABC_DEF0_u64;
            let mut next_u64 = || {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            };
            for &(w, h, ww, wh, pct) in &[
                (177, 103, 53, 37, 35_u64),
                (256, 144, 71, 48, 60),
                (160, 96, 64, 32, 85),
                (70, 50, 19, 17, 50),
                (96, 48, 33, 16, 10),
            ] {
                let mut g = vec![false; w * h];
                for px in &mut g {
                    *px = (next_u64() % 100) < pct;
                }
                out.push((w, h, ww, wh, g));
            }
            out
        };

        for (ci, (w, h, ww, wh, grid)) in cases.iter().enumerate() {
            let coarse = coarse_from_grid(*w, *h, grid);
            let (lo_b, hi_b) = coarse.max_window_bounds(*ww, *wh);
            let mut full_set = Integral::default();
            let b1 = Bands::new(*w);
            full_set.fill(*w, *h, &b1, |i| grid[i]);
            let expected = brute_force_densest(&full_set, *ww, *wh);
            assert!(
                lo_b <= expected.0 && expected.0 <= hi_b,
                "case {ci}: bounds ({lo_b}, {hi_b}) violated exact {}",
                expected.0
            );
            assert!(
                expected.0 <= coarse.max_window_upper_bound(*ww, *wh),
                "case {ci}: upper bound violated"
            );

            for threads in [1, 4] {
                let bands =
                    Bands::with_threads(*w, NonZeroUsize::new(threads).expect("nz")).expect("pool");
                let got = full_set.densest_window_on(*ww, *wh, None, &bands);
                assert_eq!(
                    got, expected,
                    "case {ci} threads={threads} densest mismatch"
                );
                let got_lb = full_set.densest_window_on_with_lb(*ww, *wh, None, lo_b, &bands);
                assert_eq!(
                    got_lb, expected,
                    "case {ci} threads={threads} densest_with_lb mismatch"
                );

                // Verify `plan_densest_window` + cropped `densest_window_on_with_lb` at boundary thresholds!
                for thresh in [
                    0_u32,
                    expected.0.saturating_sub(1),
                    expected.0,
                    expected.0.saturating_add(1),
                ] {
                    let exceeds = |n: u32| n > thresh;
                    let any_got = full_set.any_window_exceeds(*ww, *wh, None, &bands, exceeds);
                    assert_eq!(
                        any_got,
                        exceeds(expected.0),
                        "case {ci} thresh={thresh} any_window_exceeds mismatch"
                    );
                    let plan = coarse.plan_densest_window(*ww, *wh, exceeds);
                    if exceeds(expected.0) {
                        let got_plan = match plan.expect("exceeding grid must have plan") {
                            DensestPlan::Exact(px, wb) => (px, wb),
                            DensestPlan::Crop { crop, min_lb } => {
                                let mut crop_set = Integral::default();
                                let cw = (crop.right - crop.left) as usize;
                                let ch = (crop.bottom - crop.top) as usize;
                                crop_set.fill_coords(cw, ch, &bands, |cx, cy| {
                                    grid[(crop.top as usize + cy) * *w + (crop.left as usize + cx)]
                                });
                                let (cpx, mut wb) = crop_set
                                    .densest_window_on_with_lb(*ww, *wh, None, min_lb, &bands);
                                wb.left += crop.left;
                                wb.right += crop.left;
                                wb.top += crop.top;
                                wb.bottom += crop.top;
                                (cpx, wb)
                            }
                        };
                        assert_eq!(
                            got_plan, expected,
                            "case {ci} thresh={thresh} threads={threads} plan_densest mismatch"
                        );
                    } else {
                        if let Some(DensestPlan::Exact(px, _)) = plan {
                            assert!(exceeds(px));
                            panic!("case {ci} thresh={thresh}: spurious Exact plan");
                        }
                        if let Some(DensestPlan::Crop { crop, min_lb }) = plan {
                            let mut crop_set = Integral::default();
                            let cw = (crop.right - crop.left) as usize;
                            let ch = (crop.bottom - crop.top) as usize;
                            crop_set.fill_coords(cw, ch, &bands, |cx, cy| {
                                grid[(crop.top as usize + cy) * *w + (crop.left as usize + cx)]
                            });
                            let (cpx, _) =
                                crop_set.densest_window_on_with_lb(*ww, *wh, None, min_lb, &bands);
                            assert!(!exceeds(cpx), "case {ci} thresh={thresh}: crop exceeded");
                        }
                    }
                    // Also check `candidate_pixels_any_exceeds` never drops an exceeding window.
                    if exceeds(expected.0) {
                        let any_crop = coarse
                            .candidate_pixels_any_exceeds(*ww, *wh, exceeds)
                            .expect("any_exceeds crop");
                        assert!(
                            any_crop.left <= expected.1.left
                                && any_crop.top <= expected.1.top
                                && any_crop.right >= expected.1.right
                                && any_crop.bottom >= expected.1.bottom,
                            "case {ci} thresh={thresh}: candidate_pixels_any_exceeds missed densest"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn coarse_tiles_from_band_counts_u64_packed_and_reuse_match_u16_bit_exact() {
        let mut reusable = CoarseTiles::default();
        let mut saved_cap = 0_usize;
        // Test 1080p-aligned (width % 64 == 0), odd partial-height, and smaller frame reuse.
        for (case_idx, &(width, height)) in [(384_usize, 240_usize), (256, 136), (384, 232)]
            .iter()
            .enumerate()
        {
            let tile_w = width.div_ceil(COARSE_TILE);
            let tile_h = height.div_ceil(COARSE_TILE);
            let bpr = tile_w.div_ceil(4);
            let mut u16_rows: Vec<Option<Vec<u16>>> = Vec::with_capacity(tile_h);
            let mut u64_rows: Vec<Option<Vec<u64>>> = Vec::with_capacity(tile_h);
            for ty in 0..tile_h {
                if (ty + case_idx).is_multiple_of(3) {
                    u16_rows.push(None);
                    u64_rows.push(None);
                    continue;
                }
                let mut r16 = Vec::with_capacity(tile_w);
                let mut r64 = vec![0_u64; bpr];
                for tx in 0..tile_w {
                    let v = u16::try_from((ty * 37 + tx * 19 + case_idx * 11) % 257).expect("u16");
                    r16.push(v);
                    r64[tx / 4] |= u64::from(v) << ((tx % 4) * 16);
                }
                u16_rows.push(Some(r16));
                u64_rows.push(Some(r64));
            }
            let u16_refs: Vec<Option<&[u16]>> = u16_rows.iter().map(|o| o.as_deref()).collect();
            let u64_refs: Vec<Option<&[u64]>> = u64_rows.iter().map(|o| o.as_deref()).collect();

            let expected = CoarseTiles::from_band_counts_u16(width, height, &u16_refs);
            let packed_fresh = CoarseTiles::from_band_counts_u64_packed(width, height, &u64_refs);
            reusable.fill_from_band_counts_u64_packed(width, height, u64_refs.iter().copied());

            if case_idx == 0 {
                saved_cap = reusable.sums.capacity();
                assert!(saved_cap >= (tile_w + 1) * (tile_h + 1));
            } else {
                assert_eq!(
                    reusable.sums.capacity(),
                    saved_cap,
                    "reused CoarseTiles must not reallocate for smaller/equal frame dimensions"
                );
            }
            assert_eq!(packed_fresh.sums, expected.sums, "case {case_idx} fresh");
            assert_eq!(reusable.sums, expected.sums, "case {case_idx} reused");
            assert_eq!(
                reusable.max_window_bounds(64, 48),
                expected.max_window_bounds(64, 48),
                "case {case_idx} bounds"
            );
        }
    }

    #[test]
    fn classify_tile_cover_reused_scratch_matches_fresh_and_preserves_capacity() {
        let mut reused = TileCoverScratch::default();
        let mut saved_caps = (0_usize, 0_usize, 0_usize);
        let cases: &[(usize, usize, u32, u32, &[u32])] = &[
            (320, 192, 64, 48, &[1, 64, 512, 2000, 10_000]),
            (250, 140, 50, 40, &[1, 100, 400, 5000]),
            (192, 128, 64, 48, &[1, 256, 1024]),
        ];
        let mut saw_plans = [false; 4];
        for (ci, &(w, h, win_w, win_h, thresholds)) in cases.iter().enumerate() {
            let tw = w.div_ceil(COARSE_TILE);
            let th = h.div_ceil(COARSE_TILE);
            let mut flat = vec![0_u32; tw * th];
            for ty in 0..th {
                for tx in 0..tw {
                    flat[ty * tw + tx] = if tx < tw / 3 && ty < th / 2 {
                        256
                    } else if (tx + ty + ci).is_multiple_of(3) {
                        96
                    } else if tx == tw - 1 && ty == th - 1 {
                        16
                    } else {
                        0
                    };
                }
            }
            let coarse = CoarseTiles::from_flat_counts(w, h, &flat);
            for &thresh in thresholds {
                let mut fresh = TileCoverScratch::default();
                let exp_plan =
                    coarse.classify_tile_cover(win_w, win_h, &mut fresh, |c| c >= thresh);
                let got_plan =
                    coarse.classify_tile_cover(win_w, win_h, &mut reused, |c| c >= thresh);
                assert_eq!(got_plan, exp_plan, "case {ci} thresh={thresh}");
                assert_eq!(
                    reused.tile_state, fresh.tile_state,
                    "case {ci} thresh={thresh} tile_state"
                );
                match got_plan {
                    TileCoverPlan::Empty => saw_plans[0] = true,
                    TileCoverPlan::AllCovered => saw_plans[1] = true,
                    TileCoverPlan::ExactTiles { .. } => saw_plans[2] = true,
                    TileCoverPlan::Partial { .. } => saw_plans[3] = true,
                }
                if ci == 0 && thresh == thresholds[0] {
                    saved_caps = (
                        reused.guar.capacity(),
                        reused.poss.capacity(),
                        reused.tile_state.capacity(),
                    );
                    assert!(saved_caps.0 > 0 && saved_caps.1 > 0 && saved_caps.2 > 0);
                } else {
                    assert_eq!(
                        (
                            reused.guar.capacity(),
                            reused.poss.capacity(),
                            reused.tile_state.capacity(),
                        ),
                        saved_caps,
                        "reused TileCoverScratch must not reallocate for <= initial grid"
                    );
                }
            }
        }
        assert!(
            saw_plans[0] && saw_plans[1] && saw_plans[3],
            "expected Empty, AllCovered, and Partial plans to be exercised: {saw_plans:?}"
        );
    }

    #[test]
    fn wave227d_eval_any_exceeds_matches_reference_bounds_and_exact_integral() {
        let bands = Bands::new(320);
        let cases: &[(usize, usize, u32, u32)] = &[
            (192, 128, 64, 48),
            (256, 136, 70, 50), // non-multiple-of-16 window + height (tests right/bottom aligned edge)
            (160, 96, 12, 12),  // sub-tile window (`tw_in == 0`, `th_in == 0`)
        ];
        let mut saw_variants = [false; 3];
        for (ci, &(w, h, win_w, win_h)) in cases.iter().enumerate() {
            let mut pixels = vec![false; w * h];
            for y in 0..h {
                for x in 0..w {
                    // Dense patch near right/bottom edge + medium patch in middle.
                    let in_edge = x >= w.saturating_sub(win_w as usize)
                        && y >= h.saturating_sub(win_h as usize)
                        && (x + y + ci) % 2 == 0;
                    let in_mid = (w / 4..w / 2).contains(&x)
                        && (h / 4..3 * h / 4).contains(&y)
                        && (x * 3 + y * 5 + ci) % 3 != 0;
                    pixels[y * w + x] = in_edge || in_mid;
                }
            }
            let tw = w.div_ceil(COARSE_TILE);
            let th = h.div_ceil(COARSE_TILE);
            let mut flat = vec![0_u32; tw * th];
            for y in 0..h {
                for x in 0..w {
                    if pixels[y * w + x] {
                        flat[(y / COARSE_TILE) * tw + (x / COARSE_TILE)] += 1;
                    }
                }
            }
            let coarse = CoarseTiles::from_flat_counts(w, h, &flat);
            let mut full = Integral::default();
            full.fill(w, h, &bands, |i| pixels[i]);
            let (ref_lo, ref_hi) = coarse.max_window_bounds(win_w, win_h);
            for thresh in [
                1_u32,
                32,
                100,
                400,
                900,
                1600,
                2500,
                4000,
                ref_lo,
                ref_hi,
                ref_hi + 1,
            ] {
                if thresh == 0 {
                    continue;
                }
                let exceeds = |c: u32| c >= thresh;
                let exact = full.any_window_exceeds(win_w, win_h, None, &bands, exceeds);
                let got = coarse.eval_any_exceeds(win_w, win_h, exceeds);
                match got {
                    CoarseAnyExceeds::Exceeds => {
                        saw_variants[0] = true;
                        assert!(
                            exact,
                            "case {ci} thresh={thresh}: Exceeds must guarantee exact=true"
                        );
                    }
                    CoarseAnyExceeds::NoneExceeds => {
                        saw_variants[1] = true;
                        assert!(
                            !exact,
                            "case {ci} thresh={thresh}: NoneExceeds must guarantee exact=false"
                        );
                    }
                    CoarseAnyExceeds::Crop(crop) => {
                        saw_variants[2] = true;
                        let ref_crop = coarse
                            .candidate_pixels_any_exceeds(win_w, win_h, exceeds)
                            .expect("Crop implies candidate_pixels_any_exceeds is Some");
                        assert_eq!(crop, ref_crop, "case {ci} thresh={thresh}: crop mismatch");
                        let cw = (crop.right - crop.left) as usize;
                        let ch = (crop.bottom - crop.top) as usize;
                        let mut cropped = Integral::default();
                        cropped.fill(cw, ch, &bands, |i| {
                            let ry = i / cw;
                            let rx = i % cw;
                            let fy = crop.top as usize + ry;
                            let fx = crop.left as usize + rx;
                            pixels[fy * w + fx]
                        });
                        let crop_exact =
                            cropped.any_window_exceeds(win_w, win_h, None, &bands, exceeds);
                        assert_eq!(
                            crop_exact, exact,
                            "case {ci} thresh={thresh}: cropped exact must match full exact"
                        );
                    }
                }
            }
        }
        assert!(
            saw_variants.iter().all(|&v| v),
            "must exercise Exceeds, NoneExceeds, and Crop: {saw_variants:?}"
        );
    }
}
