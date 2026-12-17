//! The bounded flat-stripe reading of ADR 0281.
#![deny(clippy::float_arithmetic)]

mod lattice;

use super::super::scan::LEAST_PAIRS;
use super::super::scan_q::{BoundPlane, EdgeQ, FastRowMajorQ, PlaneView};
use crate::bands::{BAND_ROWS, Bands};
use crate::flash::detection::FastCritical;
use crate::rule_set::CriticalDifference;
use core::cmp::Ordering;
use core::ops::Range;
use lattice::{Fit, Pitch};

/// Flag bits in [`LineRuns::flags`].
const INCOMING: u8 = 1;
const OUTGOING: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RunMeta {
    levels: [u32; 2],
    first_rises: bool,
    /// Offset and length in [`LineRuns::positions`] and [`LineRuns::flags`].
    start: u32,
    len: u32,
    pitch: Pitch,
    sampled_pitch: Pitch,
    direction: Ordering,
    last_move: u32,
    turn: u32,
}

impl RunMeta {
    fn range(&self) -> Range<usize> {
        let start = self.start as usize;
        start..start + self.len as usize
    }

    fn pitch_at(&self, from: u32) -> Pitch {
        if self.last_move >= from {
            self.pitch
        } else {
            self.sampled_pitch
        }
    }

    fn corresponds(
        &self,
        positions: &[u32],
        previous: &Self,
        prev_positions: &[u32],
        from: u32,
    ) -> bool {
        if self.levels != previous.levels
            || self.first_rises != previous.first_rises
            || self.len != previous.len
            || self.pitch.intersection(previous.pitch_at(from)).is_none()
        {
            return false;
        }
        positions
            .iter()
            .zip(prev_positions)
            .enumerate()
            .all(|(i, (&now, &old))| {
                if now.abs_diff(old) > 1 {
                    return false;
                }
                // The nearest possible alternative of the same polarity lies two edges away.
                [i.checked_sub(2), i.checked_add(2)]
                    .into_iter()
                    .flatten()
                    .all(|j| {
                        positions.get(j).is_none_or(|p| p.abs_diff(old) > 1)
                            && prev_positions.get(j).is_none_or(|p| p.abs_diff(now) > 1)
                    })
            })
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "flat position and flag slices of the current and previous runs"
    )]
    fn observe(
        &mut self,
        positions: &[u32],
        flags: &mut [u8],
        previous: &Self,
        prev_positions: &[u32],
        prev_flags: &[u8],
        frame: u32,
        from: u32,
    ) {
        let mut direction = Ordering::Equal;
        for (new, old) in positions.iter().zip(prev_positions) {
            let step = new.cmp(old);
            if step != Ordering::Equal {
                if direction == step.reverse() {
                    return;
                }
                direction = step;
            }
        }
        self.pitch = self
            .sampled_pitch
            .intersection(previous.pitch_at(from))
            .expect("corresponding pitch");
        if previous.last_move >= from {
            self.last_move = previous.last_move;
            self.turn = previous.turn;
            self.direction = previous.direction;
            if direction != Ordering::Equal && direction == previous.direction.reverse() {
                self.turn = frame;
                for (flag, &prev) in flags.iter_mut().zip(prev_flags) {
                    *flag = if prev & OUTGOING != 0 { INCOMING } else { 0 };
                }
            } else {
                flags.copy_from_slice(prev_flags);
            }
        }
        if direction != Ordering::Equal {
            self.direction = direction;
            self.last_move = frame;
            for (flag, (&now, &old)) in flags.iter_mut().zip(positions.iter().zip(prev_positions)) {
                if now != old {
                    *flag |= OUTGOING;
                }
            }
        }
    }

    /// Whether the run turned at frame `from` or later.
    fn turned_since(&self, from: u32) -> bool {
        self.turn >= from
    }
}

/// Flat storage for every tracked run on one row or column, reusing its backing
/// allocations across frames instead of allocating per run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct LineRuns {
    runs: Vec<RunMeta>,
    positions: Vec<u32>,
    /// Bit 0 = [`INCOMING`], bit 1 = [`OUTGOING`].
    flags: Vec<u8>,
}

impl LineRuns {
    fn clear(&mut self) {
        self.runs.clear();
        self.positions.clear();
        self.flags.clear();
    }

    fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    fn clone_from_runs(&mut self, other: &Self) {
        self.runs.clear();
        self.runs.extend_from_slice(&other.runs);
        self.positions.clear();
        self.positions.extend_from_slice(&other.positions);
        self.flags.clear();
        self.flags.extend_from_slice(&other.flags);
    }
}

/// Exact fast reject for [`LineScan::read_slice_into_raw`]: a raw plateau run
/// requires strictly more than `2 * LEAST_PAIRS` (at least 11) transitions
/// alternating between the exact same two `u32` levels that reach `critical`.
#[inline]
#[expect(
    clippy::too_many_lines,
    reason = "4-wide SSE2 pre-filter and alternating 2-level plateau run check stay inline together"
)]
pub(in crate::pattern) fn has_possible_plateau_run(
    samples: &[u32],
    critical: CriticalDifference,
) -> bool {
    const MIN_EDGES: usize = 2 * LEAST_PAIRS + 1;
    let n = samples.len();
    if n <= MIN_EDGES {
        return false;
    }
    // Branchless 4-wide SSE2 necessary-condition filter: every plateau edge is a direct
    // adjacent jump `|samples[i] - samples[i - 1]| >= min_change`. On SDR/HDR luminances
    // (`< 2^30`), `i32` difference cannot overflow and rejects >99.9% of rows with zero
    // branch mispredictions.
    let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    let abs_min = u64::from(critical.least_change_cd_m2) * units;
    let min_change_u64 = match (
        critical.bright_state_contrast,
        critical.darker_state_below_cd_m2,
    ) {
        (None, _) => abs_min,
        (Some(mc), Some(cutoff)) if mc.denominator > 0 => {
            let bright_min =
                (2_u128 * u128::from(cutoff) * u128::from(units) * u128::from(mc.numerator))
                    / u128::from(mc.denominator);
            abs_min.min(u64::try_from(bright_min).unwrap_or(u64::MAX))
        }
        _ => 0,
    };
    #[expect(
        clippy::needless_bitwise_bool,
        reason = "branchless bitwise logic preserves SSE2 auto-vectorization"
    )]
    if min_change_u64 > 0 && min_change_u64 < (1_u64 << 30) {
        #[expect(clippy::cast_possible_truncation, reason = "checked < 2^30")]
        let change_m1 = (min_change_u64 - 1) as i32;
        let neg_change_m1 = -change_m1;
        let a_slice = &samples[..n - 1];
        let b_slice = &samples[1..];
        let pairs = n - 1;
        let n8 = pairs & !7;
        let mut or_acc = [0_u32; 4];
        let mut hits = [0_u32; 4];
        let mut i = 0_usize;
        while i < n8 {
            let a: &[u32; 8] = a_slice[i..i + 8].try_into().unwrap();
            let b: &[u32; 8] = b_slice[i..i + 8].try_into().unwrap();
            for k in 0..4 {
                let a0 = a[k];
                let b0 = b[k];
                or_acc[k] |= a0 | b0;
                let d0 = a0.cast_signed().wrapping_sub(b0.cast_signed());
                let h0 = u32::from((d0 > change_m1) | (d0 < neg_change_m1));
                let a1 = a[k + 4];
                let b1 = b[k + 4];
                or_acc[k] |= a1 | b1;
                let d1 = a1.cast_signed().wrapping_sub(b1.cast_signed());
                let h1 = u32::from((d1 > change_m1) | (d1 < neg_change_m1));
                hits[k] += h0 + h1;
            }
            i += 8;
        }
        let mut or_all = or_acc[0] | or_acc[1] | or_acc[2] | or_acc[3];
        let mut hit_all = hits[0] + hits[1] + hits[2] + hits[3];
        while i < pairs {
            let a0 = a_slice[i];
            let b0 = b_slice[i];
            or_all |= a0 | b0;
            let d0 = a0.cast_signed().wrapping_sub(b0.cast_signed());
            hit_all += u32::from((d0 > change_m1) | (d0 < neg_change_m1));
            i += 1;
        }
        if (or_all & 0xC000_0000) == 0 && (hit_all as usize) < MIN_EDGES {
            return false;
        }
    }
    let Some((&first, rest)) = samples.split_first() else {
        return false;
    };
    let fast = FastCritical::new(critical);
    let mut prev = first;
    let mut last = first;
    let mut edges = 0_usize;
    // 0 = unchecked, 1 = qualifies, 2 = below critical difference.
    let mut pair_state = 0_u8;
    for &value in rest {
        if value == last {
            continue;
        }
        if value == prev {
            if pair_state == 0 {
                let (lo, hi) = if prev < last {
                    (prev, last)
                } else {
                    (last, prev)
                };
                pair_state = if fast.is_reached(lo, hi) { 1 } else { 2 };
            }
            if pair_state == 1 {
                edges += 1;
                if edges >= MIN_EDGES {
                    return true;
                }
            }
        } else {
            edges = 1;
            pair_state = 0;
        }
        prev = last;
        last = value;
    }
    false
}

/// Sound necessary-condition filter on biased-`i16` (`lum >> 8`) samples for
/// [`has_possible_plateau_run`]: every true `u32` plateau run with minimum jump `M`
/// has `|q(hi) - q(lo)| >= (M >> 8)` and at least `2 * LEAST_PAIRS + 1` alternating
/// 2-level transitions in `i16`. Returns `true` whenever a `u32` plateau run is possible.
#[inline]
pub(in crate::pattern) fn has_possible_plateau_run_q(
    samples_q: &[i16],
    critical: CriticalDifference,
) -> bool {
    const MIN_EDGES: usize = 2 * LEAST_PAIRS + 1;
    let len = samples_q.len();
    if len <= MIN_EDGES {
        return false;
    }
    let units = u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    let abs_min = u64::from(critical.least_change_cd_m2) * units;
    let min_change_u64 = match (
        critical.bright_state_contrast,
        critical.darker_state_below_cd_m2,
    ) {
        (None, _) => abs_min,
        (Some(mc), Some(cutoff)) if mc.denominator > 0 => {
            let bright_min =
                (2_u128 * u128::from(cutoff) * u128::from(units) * u128::from(mc.numerator))
                    / u128::from(mc.denominator);
            abs_min.min(u64::try_from(bright_min).unwrap_or(u64::MAX))
        }
        _ => 0,
    };
    let min_change_q = min_change_u64 >> 8;
    if min_change_q == 0 || min_change_q > u64::from(u16::MAX) {
        return true;
    }
    #[expect(clippy::cast_possible_truncation, reason = "checked 1..=u16::MAX")]
    let min_q_i32 = min_change_q as i32;
    let a_slice = &samples_q[..len - 1];
    let b_slice = &samples_q[1..];
    let pairs = len - 1;
    let n8 = pairs & !7;
    let mut hits = 0_usize;
    let mut idx = 0_usize;
    while idx < n8 {
        let left: &[i16; 8] = a_slice[idx..idx + 8].try_into().unwrap();
        let right: &[i16; 8] = b_slice[idx..idx + 8].try_into().unwrap();
        for lane in 0..8 {
            let diff = (i32::from(left[lane]) - i32::from(right[lane])).abs();
            hits += usize::from(diff >= min_q_i32);
        }
        idx += 8;
    }
    while idx < pairs {
        let diff = (i32::from(a_slice[idx]) - i32::from(b_slice[idx])).abs();
        hits += usize::from(diff >= min_q_i32);
        idx += 1;
    }
    if hits < MIN_EDGES {
        return false;
    }
    let Some((&first, rest)) = samples_q.split_first() else {
        return false;
    };
    let mut prev = first;
    let mut last = first;
    let mut edges = 0_usize;
    let mut pair_ok = false;
    for &value in rest {
        if value == last {
            continue;
        }
        if value == prev {
            if pair_ok {
                edges += 1;
                if edges >= MIN_EDGES {
                    return true;
                }
            }
        } else {
            edges = 1;
            pair_ok = (i32::from(value) - i32::from(last)).abs() >= min_q_i32;
        }
        prev = last;
        last = value;
    }
    false
}

#[derive(Default)]
struct LineScan {
    edges: Vec<u32>,
    fit: Fit,
    /// Raw runs parsed from the most recently scanned distinct line in this band/group.
    raw: LineRuns,
    /// Scratch for matching history; after a non-empty swap, holds the previous
    /// line's pre-frame runs for equal-adjacent-line dedup.
    next: LineRuns,
}

impl LineScan {
    fn finish_levels(
        &mut self,
        one: u32,
        other: u32,
        first_rises: bool,
        critical: CriticalDifference,
    ) {
        let levels = [one.min(other), one.max(other)];
        if self.edges.len() <= 2 * LEAST_PAIRS || !critical.is_reached(levels[0], levels[1]) {
            self.edges.clear();
            return;
        }
        let mut start = 0;
        while self.edges.len() - start > 2 * LEAST_PAIRS {
            let (length, pitch) = self.fit.prefix(&self.edges[start..]);
            if length <= 2 * LEAST_PAIRS {
                start += 1;
                continue;
            }
            let pos_start = u32::try_from(self.raw.positions.len()).expect("positions fit in u32");
            let pos_len = u32::try_from(length).expect("run length fits in u32");
            self.raw
                .positions
                .extend_from_slice(&self.edges[start..start + length]);
            self.raw.flags.resize(self.raw.flags.len() + length, 0);
            self.raw.runs.push(RunMeta {
                levels,
                first_rises: first_rises == start.is_multiple_of(2),
                start: pos_start,
                len: pos_len,
                pitch,
                sampled_pitch: pitch,
                direction: Ordering::Equal,
                last_move: 0,
                turn: 0,
            });
            start += length - 1;
        }
        self.edges.clear();
    }

    fn read_slice_into_raw(&mut self, samples: &[u32], critical: CriticalDifference) {
        if !has_possible_plateau_run(samples, critical) {
            return;
        }
        let Some((&first, rest)) = samples.split_first() else {
            return;
        };
        let fast = FastCritical::new(critical);
        let (mut previous, mut last) = (first, first);
        let mut first_edge = 0;
        let mut first_rises = false;
        // 0 = pair unchecked, 1 = qualifies, 2 = below critical difference.
        let mut pair_state = 0_u8;
        for (offset, &value) in rest.iter().enumerate() {
            if value == last {
                continue;
            }
            let at = offset + 1;
            if value == previous {
                if pair_state == 0 {
                    let (lo, hi) = if previous < last {
                        (previous, last)
                    } else {
                        (last, previous)
                    };
                    pair_state = if fast.is_reached(lo, hi) { 1 } else { 2 };
                }
                if pair_state == 1 {
                    // Returning to the preceding level gives the first pair of alternating edges.
                    if self.edges.is_empty() {
                        self.edges.push(
                            u32::try_from(first_edge).expect("a frame dimension fits in u32"),
                        );
                    }
                    self.edges
                        .push(u32::try_from(at).expect("a frame dimension fits in u32"));
                }
            } else {
                if !self.edges.is_empty() {
                    self.finish_levels(previous, last, first_rises, critical);
                }
                first_edge = at;
                first_rises = value > last;
                pair_state = 0;
            }
            previous = last;
            last = value;
        }
        if !self.edges.is_empty() {
            self.finish_levels(previous, last, first_rises, critical);
        }
    }

    /// Reads `samples` (reusing the previous adjacent line's parse or matched
    /// runs when samples—and prior runs—match), matches against `previous`, and
    /// leaves the new runs in `previous`.
    #[expect(
        clippy::too_many_arguments,
        reason = "line samples, adjacency dedup hint, previous runs, rule and frame bounds"
    )]
    fn observe_line(
        &mut self,
        samples: &[u32],
        same_samples_as_prev: bool,
        prev_line_new: Option<&LineRuns>,
        previous: &mut LineRuns,
        critical: CriticalDifference,
        frame: u32,
        from: u32,
    ) {
        if same_samples_as_prev {
            if self.raw.is_empty() {
                previous.clear();
                return;
            }
            if let Some(prev_new) = prev_line_new
                && *previous == self.next
            {
                previous.clone_from_runs(prev_new);
                return;
            }
        } else {
            self.raw.clear();
            self.read_slice_into_raw(samples, critical);
            if self.raw.is_empty() {
                previous.clear();
                return;
            }
        }
        self.next.clone_from_runs(&self.raw);
        match_history(&mut self.next, previous, frame, from);
        core::mem::swap(previous, &mut self.next);
    }

    fn has_raw_runs(&mut self, samples: &[u32], critical: CriticalDifference) -> bool {
        self.raw.clear();
        self.read_slice_into_raw(samples, critical);
        !self.raw.is_empty()
    }
}

fn match_history(current: &mut LineRuns, previous: &LineRuns, frame: u32, from: u32) {
    let prev_runs = &previous.runs;
    let prev_positions = &previous.positions;
    let prev_flags = &previous.flags;
    for run in &mut current.runs {
        let range = run.range();
        let positions = &current.positions[range.clone()];
        let start = positions[0];
        let lo = prev_runs
            .partition_point(|p| prev_positions[p.start as usize] < start.saturating_sub(1));
        let mut candidates = prev_runs[lo..]
            .iter()
            .take_while(|p| prev_positions[p.start as usize] <= start.saturating_add(1))
            .filter(|p| run.corresponds(positions, p, &prev_positions[p.range()], from));
        if let Some(old) = candidates.next()
            && candidates.next().is_none()
        {
            // A retained run has at least four sample intervals. Successive runs can
            // share their end boundary, so two starts cannot both match one old start.
            let old_range = old.range();
            run.observe(
                positions,
                &mut current.flags[range],
                old,
                &prev_positions[old_range.clone()],
                &prev_flags[old_range],
                frame,
                from,
            );
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct PlateauMotion {
    lines: [Vec<LineRuns>; 2],
    /// Per-pixel row and column ownership, bounded by observed stripe edges.
    pub(super) claim: Vec<u8>,
    /// Whether any line currently holds at least one tracked run.
    pub(super) has_any_runs: bool,
    /// Whether `claim` currently holds any non-zero byte.
    pub(super) has_any_claim: bool,
    /// Whether `claim` writes were deferred on a `history_only` frame and must be rebuilt
    /// before `claim` is read.
    pub(super) claim_stale: bool,
    /// Most recent `from` frame cutoff passed to `observe*`, used by [`Self::ensure_claims`].
    last_from: u32,
}

/// The bit of [`PlateauMotion::claim`] that a row sets.
const ROW_AXIS: u8 = 1;
/// The bit of [`PlateauMotion::claim`] that a column sets.
const COLUMN_AXIS: u8 = 2;
/// A pixel that both its row and its column claim.
pub(in crate::pattern) const BOTH_AXES: u8 = ROW_AXIS | COLUMN_AXIS;

/// Checks the current raw runs for a row and column that meet at a pixel whose
/// row and column are both marked in `active_rows` / `active_cols`.
///
/// The moving parts of a tracked run lie within its outer two edges, so a turn
/// needs such a crossing. A crossing at an unmapped pixel cannot affect `area::find`,
/// so restricting to `active_rows` × `active_cols` is exact when those masks
/// cover every pixel with `map.pairs > 0`.
#[expect(
    clippy::too_many_lines,
    reason = "picks the active bands and column blocks, scans the axis with fewer active lines first and tests the other for a crossing; both orders share those selections"
)]
pub(super) fn possible_cross_active(
    plane: &[u32],
    width: usize,
    critical: CriticalDifference,
    bands: &Bands,
    active_rows: &[u64],
    active_cols: &[u64],
    block_ranges: Option<&[(u32, u32)]>,
) -> bool {
    if active_rows.iter().all(|&w| w == 0) || active_cols.iter().all(|&w| w == 0) {
        return false;
    }
    let height = plane.len() / width;
    let min_edges = 2 * LEAST_PAIRS + 1;
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let mut active_band_jobs: Vec<(usize, &[u32])> = Vec::new();
    for (by, band_slice) in plane.chunks(width * BAND_ROWS).enumerate() {
        let r0 = by * BAND_ROWS;
        let r1 = (r0 + BAND_ROWS).min(height);
        let any_row_active = (r0..r1).any(|r| (active_rows[r / 64] & (1_u64 << (r % 64))) != 0);
        if !any_row_active {
            continue;
        }
        if let Some(ranges) = block_ranges
            && super::super::scan::block_row_edge_ub(ranges, width, block_cols, by, critical)
                < min_edges
        {
            continue;
        }
        active_band_jobs.push((by, band_slice));
    }
    if active_band_jobs.is_empty() {
        return false;
    }
    let col_block_ok: Option<Vec<bool>> = block_ranges.map(|ranges| {
        (0..block_cols)
            .map(|bx| {
                let c0 = bx * BAND_ROWS;
                let c1 = (c0 + BAND_ROWS).min(width);
                let any_col = (c0..c1).any(|c| (active_cols[c / 64] & (1_u64 << (c % 64))) != 0);
                any_col
                    && super::super::scan::block_col_edge_ub(
                        ranges, height, block_cols, block_rows, bx, critical,
                    ) >= min_edges
            })
            .collect()
    });
    if col_block_ok
        .as_ref()
        .is_some_and(|ok| ok.iter().all(|&v| !v))
    {
        return false;
    }
    // When far fewer active columns than active rows exist (common on vertical-band
    // edge regions), scanning columns first avoids scanning hundreds of rows only to
    // find zero column plateau runs.
    let active_row_count: u32 = active_rows.iter().map(|w| w.count_ones()).sum();
    let active_col_count: u32 = active_cols.iter().map(|w| w.count_ones()).sum();
    if active_col_count * 2 < active_row_count {
        let mut col_groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for bx in 0..block_cols {
            if col_block_ok.as_ref().is_some_and(|ok| !ok[bx]) {
                continue;
            }
            let c0 = bx * BAND_ROWS;
            let c1 = (c0 + BAND_ROWS).min(width);
            let cols: Vec<usize> = (c0..c1)
                .filter(|&c| (active_cols[c / 64] & (1_u64 << (c % 64))) != 0)
                .collect();
            if !cols.is_empty() {
                col_groups.push((c0, cols));
            }
        }
        if col_groups.is_empty() {
            return false;
        }
        let col_hits: Vec<Vec<(usize, Range<usize>)>> = bands.run_scratch(
            col_groups,
            || (LineScan::default(), Vec::<u32>::new()),
            |(scan, gathered), (c0, cols)| {
                let mut hits = Vec::new();
                let group_cols = (width - c0).min(BAND_ROWS);
                if cols.len() >= 4 {
                    gathered.resize(group_cols * height, 0);
                    super::super::scan::gather_columns(plane, width, c0, gathered);
                    for col in cols {
                        let samples = &gathered[(col - c0) * height..(col - c0 + 1) * height];
                        scan.raw.clear();
                        scan.read_slice_into_raw(samples, critical);
                        for run in &scan.raw.runs {
                            let positions = &scan.raw.positions[run.range()];
                            hits.push((
                                col,
                                positions[0] as usize..*positions.last().unwrap() as usize,
                            ));
                        }
                    }
                } else {
                    for col in cols {
                        gathered.clear();
                        gathered.extend(plane.chunks_exact(width).map(|r| r[col]));
                        scan.raw.clear();
                        scan.read_slice_into_raw(gathered, critical);
                        for run in &scan.raw.runs {
                            let positions = &scan.raw.positions[run.range()];
                            hits.push((
                                col,
                                positions[0] as usize..*positions.last().unwrap() as usize,
                            ));
                        }
                    }
                }
                hits
            },
        );
        let mut col_ranges: Vec<Vec<Range<usize>>> = Vec::new();
        let mut row_candidates = vec![0_u64; active_rows.len()];
        let mut any_col_hit = false;
        for hits in col_hits {
            for (col, range) in hits {
                if !any_col_hit {
                    col_ranges.resize_with(width, Vec::new);
                    any_col_hit = true;
                }
                let start = range.start;
                let end = range.end;
                col_ranges[col].push(range);
                for r in start..end {
                    if (active_rows[r / 64] & (1_u64 << (r % 64))) != 0 {
                        row_candidates[r / 64] |= 1_u64 << (r % 64);
                    }
                }
            }
        }
        if !any_col_hit {
            return false;
        }
        let filtered_bands: Vec<(usize, &[u32])> = active_band_jobs
            .into_iter()
            .filter(|&(by, _)| {
                let r0 = by * BAND_ROWS;
                let r1 = (r0 + BAND_ROWS).min(height);
                (r0..r1).any(|r| (row_candidates[r / 64] & (1_u64 << (r % 64))) != 0)
            })
            .collect();
        if filtered_bands.is_empty() {
            return false;
        }
        let col_ranges = &col_ranges;
        return bands
            .run_scratch(
                filtered_bands,
                LineScan::default,
                |scan, (by, band_slice)| {
                    let r0 = by * BAND_ROWS;
                    for (offset, samples) in band_slice.chunks_exact(width).enumerate() {
                        let row = r0 + offset;
                        if (row_candidates[row / 64] & (1_u64 << (row % 64))) == 0 {
                            continue;
                        }
                        scan.raw.clear();
                        scan.read_slice_into_raw(samples, critical);
                        if scan.raw.runs.iter().any(|run| {
                            let positions = &scan.raw.positions[run.range()];
                            let c_start = positions[0] as usize;
                            let c_end = *positions.last().unwrap() as usize;
                            col_ranges[c_start..c_end]
                                .iter()
                                .flatten()
                                .any(|r| r.contains(&row))
                        }) {
                            return true;
                        }
                    }
                    false
                },
            )
            .into_iter()
            .any(|x| x);
    }
    let band_hits: Vec<Vec<(usize, Range<usize>)>> = bands.run_scratch(
        active_band_jobs,
        LineScan::default,
        |scan, (by, band_slice)| {
            let mut hits = Vec::new();
            let mut prev: Option<&[u32]> = None;
            let mut last_ranges: Vec<Range<usize>> = Vec::new();
            let r0 = by * BAND_ROWS;
            for (offset, samples) in band_slice.chunks_exact(width).enumerate() {
                let row = r0 + offset;
                if (active_rows[row / 64] & (1_u64 << (row % 64))) == 0 {
                    continue;
                }
                if prev != Some(samples) {
                    scan.raw.clear();
                    scan.read_slice_into_raw(samples, critical);
                    last_ranges.clear();
                    for run in &scan.raw.runs {
                        let positions = &scan.raw.positions[run.range()];
                        last_ranges
                            .push(positions[0] as usize..*positions.last().unwrap() as usize);
                    }
                    prev = Some(samples);
                }
                for range in &last_ranges {
                    hits.push((row, range.clone()));
                }
            }
            hits
        },
    );
    let mut row_ranges: Vec<Vec<Range<usize>>> = Vec::new();
    let mut col_candidates = vec![0_u64; active_cols.len()];
    let mut any_hit = false;
    for hits in band_hits {
        for (row, range) in hits {
            if !any_hit {
                row_ranges.resize_with(height, Vec::new);
                any_hit = true;
            }
            let start = range.start;
            let end = range.end;
            row_ranges[row].push(range);
            for c in start..end {
                if (active_cols[c / 64] & (1_u64 << (c % 64))) != 0 {
                    col_candidates[c / 64] |= 1_u64 << (c % 64);
                }
            }
        }
    }
    if !any_hit {
        return false;
    }
    let mut col_groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for bx in 0..block_cols {
        if col_block_ok.as_ref().is_some_and(|ok| !ok[bx]) {
            continue;
        }
        let c0 = bx * BAND_ROWS;
        let c1 = (c0 + BAND_ROWS).min(width);
        let cols: Vec<usize> = (c0..c1)
            .filter(|&c| (col_candidates[c / 64] & (1_u64 << (c % 64))) != 0)
            .collect();
        if !cols.is_empty() {
            col_groups.push((c0, cols));
        }
    }
    if col_groups.is_empty() {
        return false;
    }
    let row_ranges = &row_ranges;
    bands
        .run_scratch(
            col_groups,
            || (LineScan::default(), Vec::<u32>::new()),
            |(scan, gathered), (c0, cols)| {
                let group_cols = (width - c0).min(BAND_ROWS);
                if cols.len() >= 4 {
                    gathered.resize(group_cols * height, 0);
                    super::super::scan::gather_columns(plane, width, c0, gathered);
                    for col in cols {
                        let samples = &gathered[(col - c0) * height..(col - c0 + 1) * height];
                        scan.raw.clear();
                        scan.read_slice_into_raw(samples, critical);
                        if scan.raw.runs.iter().any(|run| {
                            let positions = &scan.raw.positions[run.range()];
                            let r_start = positions[0] as usize;
                            let r_end = *positions.last().unwrap() as usize;
                            row_ranges[r_start..r_end]
                                .iter()
                                .flatten()
                                .any(|r| r.contains(&col))
                        }) {
                            return true;
                        }
                    }
                    false
                } else {
                    for col in cols {
                        gathered.clear();
                        gathered.extend(plane.chunks_exact(width).map(|r| r[col]));
                        scan.raw.clear();
                        scan.read_slice_into_raw(gathered, critical);
                        if scan.raw.runs.iter().any(|run| {
                            let positions = &scan.raw.positions[run.range()];
                            let r_start = positions[0] as usize;
                            let r_end = *positions.last().unwrap() as usize;
                            row_ranges[r_start..r_end]
                                .iter()
                                .flatten()
                                .any(|r| r.contains(&col))
                        }) {
                            return true;
                        }
                    }
                    false
                }
            },
        )
        .into_iter()
        .any(|x| x)
}

/// [`PlaneView`]-aware wrapper for [`possible_cross_active`]: when `view.plane_q` is present,
/// rejects non-plateau active rows/columns directly on `2 B/px` `plane_q` and decodes exact `u32`
/// samples via `view.oracle` only for surviving candidates.
#[expect(
    clippy::too_many_lines,
    reason = "plane view, geometry, rule, worker pool, active row/col bitsets and optional block envelopes"
)]
pub(super) fn possible_cross_active_view(
    view: PlaneView<'_>,
    width: usize,
    critical: CriticalDifference,
    bands: &Bands,
    active_rows: &[u64],
    active_cols: &[u64],
    block_ranges: Option<&[(u32, u32)]>,
) -> bool {
    let Some(pq) = view.plane_q else {
        if let super::super::scan_q::ExactLuminance::Plane(plane) = view.oracle {
            return possible_cross_active(
                plane,
                width,
                critical,
                bands,
                active_rows,
                active_cols,
                block_ranges,
            );
        }
        let mut materialized = Vec::new();
        let plane = view.oracle.materialize_into(&mut materialized);
        return possible_cross_active(
            plane,
            width,
            critical,
            bands,
            active_rows,
            active_cols,
            block_ranges,
        );
    };
    if active_rows.iter().all(|&w| w == 0) || active_cols.iter().all(|&w| w == 0) {
        return false;
    }
    let height = pq.len() / width;
    let min_edges = 2 * LEAST_PAIRS + 1;
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let mut active_band_jobs: Vec<(usize, &[i16])> = Vec::new();
    for (by, band_slice) in pq.chunks(width * BAND_ROWS).enumerate() {
        let r0 = by * BAND_ROWS;
        let r1 = (r0 + BAND_ROWS).min(height);
        let any_row_active = (r0..r1).any(|r| (active_rows[r / 64] & (1_u64 << (r % 64))) != 0);
        if !any_row_active {
            continue;
        }
        if let Some(ranges) = block_ranges
            && super::super::scan::block_row_edge_ub(ranges, width, block_cols, by, critical)
                < min_edges
        {
            continue;
        }
        active_band_jobs.push((by, band_slice));
    }
    if active_band_jobs.is_empty() {
        return false;
    }
    let col_block_ok: Option<Vec<bool>> = block_ranges.map(|ranges| {
        (0..block_cols)
            .map(|bx| {
                let c0 = bx * BAND_ROWS;
                let c1 = (c0 + BAND_ROWS).min(width);
                let any_col = (c0..c1).any(|c| (active_cols[c / 64] & (1_u64 << (c % 64))) != 0);
                any_col
                    && super::super::scan::block_col_edge_ub(
                        ranges, height, block_cols, block_rows, bx, critical,
                    ) >= min_edges
            })
            .collect()
    });
    if col_block_ok
        .as_ref()
        .is_some_and(|ok| ok.iter().all(|&v| !v))
    {
        return false;
    }
    let oracle = view.oracle;
    let band_hits: Vec<Vec<(usize, Range<usize>)>> = bands.run_scratch(
        active_band_jobs,
        || {
            (
                LineScan::default(),
                Vec::<u32>::new(),
                Vec::<[u8; 3]>::new(),
            )
        },
        |(scan, row_u32, rgb_buf), (by, band_slice)| {
            let mut hits = Vec::new();
            let r0 = by * BAND_ROWS;
            for (offset, samples_q) in band_slice.chunks_exact(width).enumerate() {
                let row = r0 + offset;
                if (active_rows[row / 64] & (1_u64 << (row % 64))) == 0 {
                    continue;
                }
                if !has_possible_plateau_run_q(samples_q, critical) {
                    continue;
                }
                let samples = oracle.row_slice(row, width, row_u32, rgb_buf);
                scan.raw.clear();
                scan.read_slice_into_raw(samples, critical);
                for run in &scan.raw.runs {
                    let positions = &scan.raw.positions[run.range()];
                    hits.push((
                        row,
                        positions[0] as usize..*positions.last().unwrap() as usize,
                    ));
                }
            }
            hits
        },
    );
    let mut row_ranges: Vec<Vec<Range<usize>>> = Vec::new();
    let mut col_candidates = vec![0_u64; active_cols.len()];
    let mut any_hit = false;
    for hits in band_hits {
        for (row, range) in hits {
            if !any_hit {
                row_ranges.resize_with(height, Vec::new);
                any_hit = true;
            }
            let start = range.start;
            let end = range.end;
            row_ranges[row].push(range);
            for c in start..end {
                if (active_cols[c / 64] & (1_u64 << (c % 64))) != 0 {
                    col_candidates[c / 64] |= 1_u64 << (c % 64);
                }
            }
        }
    }
    if !any_hit {
        return false;
    }
    let mut col_groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for bx in 0..block_cols {
        if col_block_ok.as_ref().is_some_and(|ok| !ok[bx]) {
            continue;
        }
        let c0 = bx * BAND_ROWS;
        let c1 = (c0 + BAND_ROWS).min(width);
        let cols: Vec<usize> = (c0..c1)
            .filter(|&c| (col_candidates[c / 64] & (1_u64 << (c % 64))) != 0)
            .collect();
        if !cols.is_empty() {
            col_groups.push((c0, cols));
        }
    }
    if col_groups.is_empty() {
        return false;
    }
    let row_ranges = &row_ranges;
    bands
        .run_scratch(
            col_groups,
            || (LineScan::default(), Vec::<i16>::new(), Vec::<u32>::new()),
            |(scan, col_q, col_u32), (_c0, cols)| {
                for col in cols {
                    col_q.clear();
                    col_q.extend(pq.chunks_exact(width).map(|r| r[col]));
                    if !has_possible_plateau_run_q(col_q, critical) {
                        continue;
                    }
                    col_u32.clear();
                    col_u32.reserve(height);
                    for y in 0..height {
                        col_u32.push(oracle.get(y * width + col));
                    }
                    scan.raw.clear();
                    scan.read_slice_into_raw(col_u32, critical);
                    if scan.raw.runs.iter().any(|run| {
                        let positions = &scan.raw.positions[run.range()];
                        let r_start = positions[0] as usize;
                        let r_end = *positions.last().unwrap() as usize;
                        row_ranges[r_start..r_end]
                            .iter()
                            .flatten()
                            .any(|r| r.contains(&col))
                    }) {
                        return true;
                    }
                }
                false
            },
        )
        .into_iter()
        .any(|x| x)
}

/// A frame without raw runs breaks every correspondence with earlier stripes.
///
/// Probes 3 representative rows (`height / 2`, `height / 4`, `0`) directly from `plane`'s
/// exact-row oracle before materializing an `8.3 MiB` `Vec<u32>` or touching `bands`.
pub(crate) fn clears_plateau(
    plane: &BoundPlane,
    critical: CriticalDifference,
    bands: &Bands,
) -> bool {
    let width = bands.width();
    if width == 0 || plane.len() == 0 {
        return true;
    }
    let height = plane.len() / width;
    let oracle = plane.as_view().oracle;
    let mut row_buf = Vec::new();
    let mut rgb_buf = Vec::new();
    let mut scan = LineScan::default();
    let mut prev_y = usize::MAX;
    for y in [height / 2, height / 4, 0] {
        if y >= height || y == prev_y {
            continue;
        }
        prev_y = y;
        let samples = oracle.row_slice(y, width, &mut row_buf, &mut rgb_buf);
        scan.raw.clear();
        scan.read_slice_into_raw(samples, critical);
        if !scan.raw.is_empty() {
            return false;
        }
    }
    let mat = plane.materialize_u32(bands);
    clears_plateau_slice(&mat, critical, bands)
}

/// Full row+column plateau check over an already-materialized `u32` luminance plane.
pub(crate) fn clears_plateau_slice(
    plane: &[u32],
    critical: CriticalDifference,
    bands: &Bands,
) -> bool {
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

    let width = bands.width();
    if width == 0 || plane.is_empty() {
        return true;
    }
    let height = plane.len() / width;
    let found = AtomicBool::new(false);
    let row_jobs: Vec<&[u32]> = bands.of(plane).collect();
    bands.run_scratch(row_jobs, LineScan::default, |scan, band_slice| {
        if found.load(AtomicOrdering::Relaxed) {
            return;
        }
        let mut prev: Option<&[u32]> = None;
        for samples in band_slice.chunks_exact(width) {
            if prev == Some(samples) {
                continue;
            }
            prev = Some(samples);
            scan.raw.clear();
            scan.read_slice_into_raw(samples, critical);
            if !scan.raw.is_empty() {
                found.store(true, AtomicOrdering::Relaxed);
                return;
            }
        }
    });
    if found.load(AtomicOrdering::Relaxed) {
        return false;
    }
    let col_groups: Vec<usize> = (0..width.div_ceil(BAND_ROWS)).collect();
    bands.run_scratch(
        col_groups,
        || (Vec::<u32>::new(), LineScan::default()),
        |(gathered, scan), group| {
            if found.load(AtomicOrdering::Relaxed) {
                return;
            }
            let first_col = group * BAND_ROWS;
            let count = (width - first_col).min(BAND_ROWS);
            let need = count * height;
            if gathered.len() < need {
                gathered.resize(need, 0);
            }
            let gathered = &mut gathered[..need];
            super::super::scan::gather_columns(plane, width, first_col, gathered);
            for offset in 0..count {
                if found.load(AtomicOrdering::Relaxed) {
                    return;
                }
                let col_samples = &gathered[offset * height..(offset + 1) * height];
                if offset > 0 && col_samples == &gathered[(offset - 1) * height..offset * height] {
                    continue;
                }
                scan.raw.clear();
                scan.read_slice_into_raw(col_samples, critical);
                if !scan.raw.is_empty() {
                    found.store(true, AtomicOrdering::Relaxed);
                    return;
                }
            }
        },
    );
    !found.load(AtomicOrdering::Relaxed)
}

impl PlateauMotion {
    /// Whether `claim` may hold non-zero bytes or is stale from a `history_only` frame.
    pub(super) const fn has_claim_or_stale(&self) -> bool {
        self.has_any_claim || self.claim_stale
    }

    /// Materializes `self.claim` from `self.lines` if prior `history_only` frames deferred claim
    /// writes. No-op when `self.claim` is already up to date.
    pub(super) fn ensure_claims(&mut self, pixels: usize, bands: &Bands) {
        if !self.claim_stale {
            if self.claim.len() != pixels {
                self.claim.resize(pixels, 0);
            }
            return;
        }
        self.claim.resize(pixels, 0);
        if !self.has_any_runs {
            self.claim.fill(0);
            self.has_any_claim = false;
            self.claim_stale = false;
            return;
        }
        let from = self.last_from;
        let [rows, columns] = &self.lines;
        let mut any_turned = rows
            .iter()
            .any(|line| line.runs.iter().any(|run| run.turned_since(from)));
        let mut turned_columns = Vec::new();
        for (col, line) in columns.iter().enumerate() {
            if line.runs.iter().any(|run| run.turned_since(from)) {
                any_turned = true;
                turned_columns.push(col);
            }
        }
        if !any_turned {
            self.claim.fill(0);
            self.has_any_claim = false;
            self.claim_stale = false;
            return;
        }
        let width = bands.width();
        let jobs = bands
            .of_mut(&mut self.claim)
            .zip(rows.chunks(BAND_ROWS))
            .enumerate()
            .collect();
        let claimed = bands.run(jobs, |(band, (claim, lines))| {
            let first_row = Bands::first_row(band);
            claim.fill(0);
            let mut any = false;
            for (previous, of_row) in lines.iter().zip(claim.chunks_mut(width)) {
                any |= claim_row(of_row, previous, from);
            }
            for &column in &turned_columns {
                any |= claim_column(claim, &columns[column], column, width, first_row, from);
            }
            any
        });
        self.has_any_claim = claimed.contains(&true);
        self.claim_stale = false;
    }

    /// Clears runs and claims for a frame that cannot contain any critical edge.
    pub(super) fn observe_empty(&mut self, pixels: usize, history_only: bool) {
        if self.has_any_runs {
            for axis in &mut self.lines {
                for line in axis {
                    line.clear();
                }
            }
            self.has_any_runs = false;
        }
        if history_only {
            self.claim_stale |= self.has_any_claim || self.claim.len() != pixels;
            self.has_any_claim = false;
            return;
        }
        let must_zero = self.has_any_claim || self.claim_stale;
        self.claim.resize(pixels, 0);
        if must_zero {
            self.claim.fill(0);
        }
        self.has_any_claim = false;
        self.claim_stale = false;
    }

    /// Updates runs and claims for a frame whose luminance plane is identical
    /// to the frame immediately before it.
    pub(super) fn observe_repeat(
        &mut self,
        pixels: usize,
        from: u32,
        history_only: bool,
        bands: &Bands,
    ) {
        self.last_from = from;
        if !self.has_any_runs {
            if !history_only && (self.claim_stale || self.claim.len() != pixels) {
                let must_zero = self.has_any_claim || self.claim_stale;
                self.claim.resize(pixels, 0);
                if must_zero {
                    self.claim.fill(0);
                }
                self.has_any_claim = false;
                self.claim_stale = false;
            }
            return;
        }
        let mut any_expired = false;
        let mut any_turned = false;
        let mut turned_columns = Vec::new();
        for (axis_index, axis) in self.lines.iter_mut().enumerate() {
            for (line_index, line) in axis.iter_mut().enumerate() {
                let mut line_turned = false;
                for run in &mut line.runs {
                    if run.last_move != 0 && run.last_move < from {
                        if run.turn != 0 {
                            any_expired = true;
                        }
                        run.pitch = run.sampled_pitch;
                        run.direction = Ordering::Equal;
                        run.last_move = 0;
                        run.turn = 0;
                        line.flags[run.range()].fill(0);
                    } else if run.turned_since(from) {
                        line_turned = true;
                    } else if run.turn != 0 {
                        any_expired = true;
                    }
                }
                if line_turned {
                    any_turned = true;
                    if !history_only && axis_index == 1 {
                        turned_columns.push(line_index);
                    }
                }
            }
        }
        if history_only {
            if any_expired || any_turned || self.has_any_claim || self.claim.len() != pixels {
                self.claim_stale = true;
                self.has_any_claim = false;
            }
            return;
        }
        if !any_expired && !self.claim_stale && self.claim.len() == pixels {
            return;
        }
        if !any_turned {
            let must_zero = self.has_any_claim || self.claim_stale;
            self.claim.resize(pixels, 0);
            if must_zero {
                self.claim.fill(0);
            }
            self.has_any_claim = false;
            self.claim_stale = false;
            return;
        }
        self.claim.resize(pixels, 0);
        let width = bands.width();
        let [rows, columns] = &self.lines;
        let jobs = bands
            .of_mut(&mut self.claim)
            .zip(rows.chunks(BAND_ROWS))
            .enumerate()
            .collect();
        let claimed = bands.run(jobs, |(band, (claim, lines))| {
            let first_row = Bands::first_row(band);
            claim.fill(0);
            let mut any = false;
            for (previous, of_row) in lines.iter().zip(claim.chunks_mut(width)) {
                any |= claim_row(of_row, previous, from);
            }
            for &column in &turned_columns {
                any |= claim_column(claim, &columns[column], column, width, first_row, from);
            }
            any
        });
        self.has_any_claim = claimed.contains(&true);
        self.claim_stale = false;
    }

    /// Reads every row and every column of `plane` on the threads of `bands`: the columns in
    /// groups of [`BAND_ROWS`], then each band its rows, and each band writes the claims of its
    /// own pixels. A line reads only its own samples and its own runs of the frame before, and a
    /// claim is the union of a row's and a column's bit, so no claim depends on the number of
    /// threads, see `docs/adr/0315-the-reading-of-bounded-flat-stripes-runs-on-the-bands.md`.
    #[cfg(test)]
    pub(super) fn observe(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        bands: &Bands,
    ) {
        self.observe_with_dedup(plane, critical, frame, from, false, bands, true);
    }

    /// Like [`Self::observe`], skipping per-pixel `claim` writes when `history_only` is true.
    pub(super) fn observe_maybe_history(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        history_only: bool,
        bands: &Bands,
    ) {
        self.observe_with_dedup(plane, critical, frame, from, history_only, bands, true);
    }

    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "plateau state, frame luminance, rule, bounds, history_only flag, pool and dedup toggle"
    )]
    fn observe_with_dedup(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        history_only: bool,
        bands: &Bands,
        dedup: bool,
    ) {
        self.last_from = from;
        let width = bands.width();
        let height = plane.len() / width;
        let [rows, columns] = &mut self.lines;
        rows.resize_with(height, LineRuns::default);
        columns.resize_with(width, LineRuns::default);
        let groups = columns.chunks_mut(BAND_ROWS).enumerate().collect();
        // The columns with a run that turned at `from` or later, the only ones that can claim.
        let col_results = bands.run_scratch(
            groups,
            || (Vec::<u32>::new(), LineScan::default()),
            |(gathered, scan), (group, lines)| {
                let first_col = group * BAND_ROWS;
                let count = lines.len();
                let need = count * height;
                if gathered.len() < need {
                    gathered.resize(need, 0);
                }
                let gathered = &mut gathered[..need];
                super::super::scan::gather_columns(plane, width, first_col, gathered);
                let mut turned = Vec::new();
                let mut any_runs = false;
                for offset in 0..lines.len() {
                    let col_samples = &gathered[offset * height..(offset + 1) * height];
                    let same_samples = dedup
                        && offset > 0
                        && col_samples == &gathered[(offset - 1) * height..offset * height];
                    let (done, rest) = lines.split_at_mut(offset);
                    let previous = &mut rest[0];
                    scan.observe_line(
                        col_samples,
                        same_samples,
                        dedup.then(|| done.last()).flatten(),
                        previous,
                        critical,
                        frame,
                        from,
                    );
                    any_runs |= !previous.is_empty();
                    if !history_only && previous.runs.iter().any(|run| run.turned_since(from)) {
                        turned.push(first_col + offset);
                    }
                }
                (turned, any_runs)
            },
        );
        let mut turned = Vec::new();
        let mut any_runs = false;
        for (group_turned, group_runs) in col_results {
            if !history_only {
                turned.extend(group_turned);
            }
            any_runs |= group_runs;
        }
        if history_only {
            let jobs = rows.chunks_mut(BAND_ROWS).enumerate().collect();
            let row_runs = bands.run_scratch(jobs, LineScan::default, |scan, (band, lines)| {
                let first_row = Bands::first_row(band);
                let mut band_runs = false;
                for offset in 0..lines.len() {
                    let row = first_row + offset;
                    let row_samples = &plane[row * width..(row + 1) * width];
                    let same_samples = dedup
                        && offset > 0
                        && row_samples == &plane[(row - 1) * width..row * width];
                    let (done, rest) = lines.split_at_mut(offset);
                    let previous = &mut rest[0];
                    scan.observe_line(
                        row_samples,
                        same_samples,
                        dedup.then(|| done.last()).flatten(),
                        previous,
                        critical,
                        frame,
                        from,
                    );
                    band_runs |= !previous.is_empty();
                }
                band_runs
            });
            for band_runs in row_runs {
                any_runs |= band_runs;
            }
            self.has_any_runs = any_runs;
            if any_runs || self.has_any_claim || self.claim.len() != plane.len() {
                self.claim_stale = true;
            }
            self.has_any_claim = false;
            return;
        }
        let columns = &*columns;
        let must_zero_claim = self.has_any_claim || self.claim_stale;
        self.claim.resize(plane.len(), 0);
        let jobs = bands
            .of_mut(&mut self.claim)
            .zip(rows.chunks_mut(BAND_ROWS))
            .enumerate()
            .collect();
        let row_results =
            bands.run_scratch(jobs, LineScan::default, |scan, (band, (claim, lines))| {
                let first_row = Bands::first_row(band);
                if must_zero_claim {
                    claim.fill(0);
                }
                let mut band_runs = false;
                let mut band_claim = false;
                for offset in 0..lines.len() {
                    let row = first_row + offset;
                    let row_samples = &plane[row * width..(row + 1) * width];
                    let same_samples = dedup
                        && offset > 0
                        && row_samples == &plane[(row - 1) * width..row * width];
                    let (done, rest) = lines.split_at_mut(offset);
                    let previous = &mut rest[0];
                    scan.observe_line(
                        row_samples,
                        same_samples,
                        dedup.then(|| done.last()).flatten(),
                        previous,
                        critical,
                        frame,
                        from,
                    );
                    band_runs |= !previous.is_empty();
                    let of_row = &mut claim[offset * width..(offset + 1) * width];
                    band_claim |= claim_row(of_row, previous, from);
                }
                for &column in &turned {
                    band_claim |=
                        claim_column(claim, &columns[column], column, width, first_row, from);
                }
                (band_runs, band_claim)
            });
        let mut any_claim = false;
        for (band_runs, band_claim) in row_results {
            any_runs |= band_runs;
            any_claim |= band_claim;
        }
        self.has_any_runs = any_runs;
        self.has_any_claim = any_claim;
        self.claim_stale = false;
    }

    /// `rm_q`-gated equivalent of [`Self::observe`]: proves zero raw plateau runs on non-ambiguous
    /// rows and columns whose `rm_q` lane lacks the 4-extreme alternating signature (or whose group
    /// was skipped with `edge_ub < 2 * LEAST_PAIRS + 1`), skipping `gather_columns` and
    /// `observe_line` on those lines while preserving 100% bit-exact state and claims.
    #[expect(
        clippy::too_many_arguments,
        reason = "plateau state, exact luminance plane, rule, frame bounds, history_only flag, worker pool and pre-scanned rm_q"
    )]
    pub(super) fn observe_with_rm_q(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        history_only: bool,
        bands: &Bands,
        rm_q: &FastRowMajorQ,
        use_peer: bool,
    ) {
        let width = bands.width();
        let height = plane.len() / width;
        let Some((row_cand, col_cand)) =
            plateau_candidates_from_rm_q(plane, width, height, rm_q, use_peer, critical)
        else {
            self.last_from = from;
            self.observe_empty(plane.len(), history_only);
            return;
        };
        self.observe_with_candidates(
            plane,
            critical,
            frame,
            from,
            history_only,
            bands,
            &row_cand,
            &col_cand,
        );
    }

    /// Advances bounded flat-stripe motion using precomputed candidate row/column masks from
    /// [`plateau_candidates_from_rm_q`].
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "plateau state, exact luminance plane, rule, frame bounds, history_only flag, worker pool and candidate row/col masks"
    )]
    pub(super) fn observe_with_candidates(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        history_only: bool,
        bands: &Bands,
        row_cand: &[bool],
        col_cand: &[bool],
    ) {
        self.last_from = from;
        let width = bands.width();
        let height = plane.len() / width;
        let any_row_cand = !row_cand.is_empty();
        let any_col_cand = !col_cand.is_empty();
        if !any_row_cand && !any_col_cand {
            self.observe_empty(plane.len(), history_only);
            return;
        }
        let had_runs = self.has_any_runs;
        let [rows, columns] = &mut self.lines;
        rows.resize_with(height, LineRuns::default);
        columns.resize_with(width, LineRuns::default);
        let mut turned = Vec::new();
        let mut any_runs = false;
        if any_col_cand {
            let col_cand_ref = col_cand;
            let groups: Vec<_> = columns
                .chunks_mut(BAND_ROWS)
                .enumerate()
                .filter(|(group, lines)| {
                    let first_col = group * BAND_ROWS;
                    let has_cand = col_cand_ref[first_col..first_col + lines.len()]
                        .iter()
                        .any(|&c| c);
                    has_cand || (had_runs && lines.iter().any(|l| !l.is_empty()))
                })
                .collect();
            let col_results = if groups.is_empty() {
                Vec::new()
            } else {
                bands.run_scratch(
                    groups,
                    || (Vec::<u32>::new(), LineScan::default()),
                    |(gathered, scan), (group, lines)| {
                        let first_col = group * BAND_ROWS;
                        let count = lines.len();
                        let cand_count = col_cand_ref[first_col..first_col + count]
                            .iter()
                            .filter(|&&c| c)
                            .count();
                        if cand_count == 0 {
                            if had_runs {
                                for line in lines.iter_mut() {
                                    line.clear();
                                }
                            }
                            return (Vec::new(), false);
                        }
                        let mut group_turned = Vec::new();
                        let mut group_runs = false;
                        if cand_count <= 4 {
                            if gathered.len() < height {
                                gathered.resize(height, 0);
                            }
                            let col_samples = &mut gathered[..height];
                            for (offset, previous) in lines.iter_mut().enumerate() {
                                let col = first_col + offset;
                                if !col_cand_ref[col] {
                                    if had_runs {
                                        previous.clear();
                                    }
                                    continue;
                                }
                                for (r, dst) in col_samples.iter_mut().enumerate() {
                                    *dst = plane[r * width + col];
                                }
                                scan.observe_line(
                                    col_samples,
                                    false,
                                    None,
                                    previous,
                                    critical,
                                    frame,
                                    from,
                                );
                                group_runs |= !previous.is_empty();
                                if !history_only
                                    && previous.runs.iter().any(|run| run.turned_since(from))
                                {
                                    group_turned.push(col);
                                }
                            }
                        } else {
                            let need = count * height;
                            if gathered.len() < need {
                                gathered.resize(need, 0);
                            }
                            let gathered = &mut gathered[..need];
                            super::super::scan::gather_columns(plane, width, first_col, gathered);
                            let mut last_scanned: Option<usize> = None;
                            for offset in 0..count {
                                let col = first_col + offset;
                                if !col_cand_ref[col] {
                                    if had_runs {
                                        lines[offset].clear();
                                    }
                                    continue;
                                }
                                let col_samples = &gathered[offset * height..(offset + 1) * height];
                                let same_samples = last_scanned == Some(offset.wrapping_sub(1))
                                    && offset > 0
                                    && col_samples
                                        == &gathered[(offset - 1) * height..offset * height];
                                let (done, rest) = lines.split_at_mut(offset);
                                let previous = &mut rest[0];
                                scan.observe_line(
                                    col_samples,
                                    same_samples,
                                    same_samples.then(|| done.last()).flatten(),
                                    previous,
                                    critical,
                                    frame,
                                    from,
                                );
                                last_scanned = Some(offset);
                                group_runs |= !previous.is_empty();
                                if !history_only
                                    && previous.runs.iter().any(|run| run.turned_since(from))
                                {
                                    group_turned.push(col);
                                }
                            }
                        }
                        (group_turned, group_runs)
                    },
                )
            };
            for (group_turned, group_runs) in col_results {
                if !history_only {
                    turned.extend(group_turned);
                }
                any_runs |= group_runs;
            }
        } else if had_runs {
            for col in columns.iter_mut() {
                col.clear();
            }
        }
        if history_only {
            if any_row_cand {
                let row_cand_ref = row_cand;
                let jobs: Vec<_> = rows
                    .chunks_mut(BAND_ROWS)
                    .enumerate()
                    .filter(|(band, lines)| {
                        let first_row = Bands::first_row(*band);
                        let has_cand = row_cand_ref[first_row..first_row + lines.len()]
                            .iter()
                            .any(|&c| c);
                        has_cand || (had_runs && lines.iter().any(|l| !l.is_empty()))
                    })
                    .collect();
                let row_runs = if jobs.is_empty() {
                    Vec::new()
                } else {
                    bands.run_scratch(jobs, LineScan::default, |scan, (band, lines)| {
                        let first_row = Bands::first_row(band);
                        let mut band_runs = false;
                        let mut last_scanned: Option<usize> = None;
                        for offset in 0..lines.len() {
                            let row = first_row + offset;
                            if !row_cand_ref[row] {
                                if had_runs {
                                    lines[offset].clear();
                                }
                                continue;
                            }
                            let row_samples = &plane[row * width..(row + 1) * width];
                            let same_samples = last_scanned == Some(offset.wrapping_sub(1))
                                && offset > 0
                                && row_samples == &plane[(row - 1) * width..row * width];
                            let (done, rest) = lines.split_at_mut(offset);
                            let previous = &mut rest[0];
                            scan.observe_line(
                                row_samples,
                                same_samples,
                                same_samples.then(|| done.last()).flatten(),
                                previous,
                                critical,
                                frame,
                                from,
                            );
                            last_scanned = Some(offset);
                            band_runs |= !previous.is_empty();
                        }
                        band_runs
                    })
                };
                for band_runs in row_runs {
                    any_runs |= band_runs;
                }
            } else if had_runs {
                for row in rows.iter_mut() {
                    row.clear();
                }
            }
            self.has_any_runs = any_runs;
            if any_runs || self.has_any_claim || self.claim.len() != plane.len() {
                self.claim_stale = true;
            }
            self.has_any_claim = false;
            return;
        }
        let columns = &*columns;
        let must_zero_claim = self.has_any_claim || self.claim_stale;
        self.claim.resize(plane.len(), 0);
        if !any_row_cand && turned.is_empty() {
            if had_runs {
                for row in rows.iter_mut() {
                    row.clear();
                }
            }
            if must_zero_claim {
                self.claim.fill(0);
            }
            self.has_any_runs = any_runs;
            self.has_any_claim = false;
            self.claim_stale = false;
            return;
        }
        let row_cand_ref = row_cand;
        let turned_ref = &turned;
        let need_all_bands = must_zero_claim || !turned_ref.is_empty();
        let jobs: Vec<_> = bands
            .of_mut(&mut self.claim)
            .zip(rows.chunks_mut(BAND_ROWS))
            .enumerate()
            .filter(|(band, (_, lines))| {
                if need_all_bands {
                    return true;
                }
                let first_row = Bands::first_row(*band);
                let has_cand = any_row_cand
                    && row_cand_ref[first_row..first_row + lines.len()]
                        .iter()
                        .any(|&c| c);
                has_cand || (had_runs && lines.iter().any(|l| !l.is_empty()))
            })
            .collect();
        let row_results = if jobs.is_empty() {
            Vec::new()
        } else {
            bands.run_scratch(jobs, LineScan::default, |scan, (band, (claim, lines))| {
                let first_row = Bands::first_row(band);
                if must_zero_claim {
                    claim.fill(0);
                }
                let mut band_runs = false;
                let mut band_claim = false;
                let mut last_scanned: Option<usize> = None;
                for offset in 0..lines.len() {
                    let row = first_row + offset;
                    if !any_row_cand || !row_cand_ref[row] {
                        if had_runs {
                            lines[offset].clear();
                        }
                        continue;
                    }
                    let row_samples = &plane[row * width..(row + 1) * width];
                    let same_samples = last_scanned == Some(offset.wrapping_sub(1))
                        && offset > 0
                        && row_samples == &plane[(row - 1) * width..row * width];
                    let (done, rest) = lines.split_at_mut(offset);
                    let previous = &mut rest[0];
                    scan.observe_line(
                        row_samples,
                        same_samples,
                        same_samples.then(|| done.last()).flatten(),
                        previous,
                        critical,
                        frame,
                        from,
                    );
                    last_scanned = Some(offset);
                    band_runs |= !previous.is_empty();
                    let of_row = &mut claim[offset * width..(offset + 1) * width];
                    band_claim |= claim_row(of_row, previous, from);
                }
                for &column in turned_ref {
                    band_claim |=
                        claim_column(claim, &columns[column], column, width, first_row, from);
                }
                (band_runs, band_claim)
            })
        };
        let mut any_claim = false;
        for (band_runs, band_claim) in row_results {
            any_runs |= band_runs;
            any_claim |= band_claim;
        }
        self.has_any_runs = any_runs;
        self.has_any_claim = any_claim;
        self.claim_stale = false;
    }
}

/// Extracts exact row and column masks that contain at least one raw plateau run under
/// `critical`, gated by a pre-scanned `rm_q`. Returns `None` with zero heap allocations when
/// neither axis has any raw plateau run.
///
/// Any row or column flagged by `rm_q` (whether due to `ambig`, quantized `i16` slack, or
/// irregular transitions) is verified immediately via [`LineScan::read_slice_into_raw`] so false
/// candidates never escape into Phase 2 or spuriously break peer plateau equivalence.
#[expect(
    clippy::too_many_lines,
    reason = "checks rm_q row and column candidates with exact raw-run verification and batched column gathers"
)]
pub(super) fn plateau_candidates_from_rm_q(
    plane: &[u32],
    width: usize,
    height: usize,
    rm_q: &FastRowMajorQ,
    use_peer: bool,
    critical: CriticalDifference,
) -> Option<(Vec<bool>, Vec<bool>)> {
    let row_groups = &rm_q.valid_groups[0];
    let col_groups = &rm_q.valid_groups[1];
    let mut scan = LineScan::default();
    let mut row_cand: Vec<bool> = Vec::new();
    let mut last_row_checked: Option<(usize, bool)> = None;
    for y in 0..height {
        let gi = y / BAND_ROWS;
        if !row_groups.get(gi).copied().unwrap_or(false) {
            continue;
        }
        let lane = &rm_q.row_lanes[y];
        let lane_cand = if lane.ambig {
            true
        } else {
            let (wl, wh, pl, ph) =
                lane.final_bounds(rm_q.row_lo[y], rm_q.row_hi[y], &rm_q.peer_pool);
            let (edges, lo, hi) = if use_peer && lane.peer_idx != u32::MAX {
                (&rm_q.peer_pool[lane.peer_idx as usize].edges, pl, ph)
            } else {
                (&lane.edges, wl, wh)
            };
            lane_has_plateau_cand_q(edges, width, lo, hi)
        };
        if !lane_cand {
            continue;
        }
        let row_samples = &plane[y * width..(y + 1) * width];
        let has_runs = if let Some((prev_y, prev_has)) = last_row_checked
            && prev_y + 1 == y
            && row_samples == &plane[prev_y * width..y * width]
        {
            prev_has
        } else {
            scan.has_raw_runs(row_samples, critical)
        };
        last_row_checked = Some((y, has_runs));
        if has_runs {
            if row_cand.is_empty() {
                row_cand.resize(height, false);
            }
            row_cand[y] = true;
        }
    }
    let mut col_cand: Vec<bool> = Vec::new();
    let mut col_buf: Vec<u32> = Vec::new();
    let mut group_cands = [0_usize; BAND_ROWS];
    let num_col_groups = width.div_ceil(BAND_ROWS);
    for gi in 0..num_col_groups {
        if !col_groups.get(gi).copied().unwrap_or(false) {
            continue;
        }
        let first_col = gi * BAND_ROWS;
        let end_col = (first_col + BAND_ROWS).min(width);
        let mut cand_len = 0_usize;
        for x in first_col..end_col {
            let lane = &rm_q.col_lanes[x];
            let lane_cand = if lane.ambig {
                true
            } else {
                let (wl, wh, pl, ph) =
                    lane.final_bounds(rm_q.col_lo[x], rm_q.col_hi[x], &rm_q.peer_pool);
                let (edges, lo, hi) = if use_peer && lane.peer_idx != u32::MAX {
                    (&rm_q.peer_pool[lane.peer_idx as usize].edges, pl, ph)
                } else {
                    (&lane.edges, wl, wh)
                };
                lane_has_plateau_cand_q(edges, height, lo, hi)
            };
            if lane_cand {
                group_cands[cand_len] = x;
                cand_len += 1;
            }
        }
        if cand_len == 0 {
            continue;
        }
        if cand_len <= 4 {
            col_buf.resize(height, 0);
            for &x in &group_cands[..cand_len] {
                for (r, dst) in col_buf.iter_mut().enumerate() {
                    *dst = plane[r * width + x];
                }
                if scan.has_raw_runs(&col_buf, critical) {
                    if col_cand.is_empty() {
                        col_cand.resize(width, false);
                    }
                    col_cand[x] = true;
                }
            }
        } else {
            let count = end_col - first_col;
            let need = count * height;
            if col_buf.len() < need {
                col_buf.resize(need, 0);
            }
            let gathered = &mut col_buf[..need];
            super::super::scan::gather_columns(plane, width, first_col, gathered);
            let mut last_col_checked: Option<(usize, bool)> = None;
            for &x in &group_cands[..cand_len] {
                let offset = x - first_col;
                let samples = &gathered[offset * height..(offset + 1) * height];
                let has_runs = if let Some((prev_off, prev_has)) = last_col_checked
                    && prev_off + 1 == offset
                    && samples == &gathered[prev_off * height..offset * height]
                {
                    prev_has
                } else {
                    scan.has_raw_runs(samples, critical)
                };
                last_col_checked = Some((offset, has_runs));
                if has_runs {
                    if col_cand.is_empty() {
                        col_cand.resize(width, false);
                    }
                    col_cand[x] = true;
                }
            }
        }
    }
    if row_cand.is_empty() && col_cand.is_empty() {
        None
    } else {
        Some((row_cand, col_cand))
    }
}

/// Returns whether `crit_a` and `crit_b` produce 100% identical raw [`LineRuns`] on every
/// candidate row in `row_cand` and every candidate column in `col_cand`.
///
/// Lines whose 16×16 blocks all stay strictly below `cutoff` are accepted in O(blocks) without
/// reading pixels; lines touching any block with `hi >= cutoff` compare exact
/// [`LineScan::read_slice_into_raw`] output under `crit_a` and `crit_b`. Because
/// [`PlateauMotion::observe_with_candidates`] reads `plane` and `critical` solely through
/// `read_slice_into_raw`, equality here guarantees bit-identical plateau state and claims.
#[expect(
    clippy::too_many_arguments,
    reason = "exact per-candidate-line raw plateau run comparison across rows and columns with block-range fast path"
)]
pub(super) fn candidate_lines_raw_runs_identical(
    plane: &[u32],
    width: usize,
    height: usize,
    row_cand: &[bool],
    col_cand: &[bool],
    cutoff: u32,
    block_ranges: &[(u32, u32)],
    crit_a: CriticalDifference,
    crit_b: CriticalDifference,
) -> bool {
    if plane.len() != width * height {
        return false;
    }
    let block_cols = width.div_ceil(BAND_ROWS);
    let block_rows = height.div_ceil(BAND_ROWS);
    let blocks_ok = block_ranges.len() == block_cols * block_rows;
    let mut scan_a = LineScan::default();
    let mut scan_b = LineScan::default();
    let mut last_row_ok: Option<usize> = None;
    for (y, &is_cand) in row_cand.iter().enumerate() {
        if !is_cand {
            continue;
        }
        if blocks_ok {
            let by = y / BAND_ROWS;
            let row_blocks = &block_ranges[by * block_cols..(by + 1) * block_cols];
            if row_blocks.iter().all(|&(_, hi)| hi < cutoff) {
                continue;
            }
        }
        let samples = &plane[y * width..(y + 1) * width];
        if let Some(prev_y) = last_row_ok
            && samples == &plane[prev_y * width..(prev_y + 1) * width]
        {
            continue;
        }
        scan_a.raw.clear();
        scan_a.read_slice_into_raw(samples, crit_a);
        scan_b.raw.clear();
        scan_b.read_slice_into_raw(samples, crit_b);
        if scan_a.raw != scan_b.raw {
            return false;
        }
        last_row_ok = Some(y);
    }
    let mut col_buf: Vec<u32> = Vec::new();
    let mut group_cands = [0_usize; BAND_ROWS];
    for bx in 0..block_cols {
        let first_col = bx * BAND_ROWS;
        let end_col = (first_col + BAND_ROWS).min(width);
        let mut cand_len = 0_usize;
        for (x, &is_cand) in col_cand.iter().enumerate().take(end_col).skip(first_col) {
            if is_cand {
                group_cands[cand_len] = x;
                cand_len += 1;
            }
        }
        if cand_len == 0 {
            continue;
        }
        if blocks_ok && (0..block_rows).all(|by| block_ranges[by * block_cols + bx].1 < cutoff) {
            continue;
        }
        if cand_len <= 4 {
            col_buf.resize(height, 0);
            for &x in &group_cands[..cand_len] {
                for (r, dst) in col_buf.iter_mut().enumerate() {
                    *dst = plane[r * width + x];
                }
                scan_a.raw.clear();
                scan_a.read_slice_into_raw(&col_buf, crit_a);
                scan_b.raw.clear();
                scan_b.read_slice_into_raw(&col_buf, crit_b);
                if scan_a.raw != scan_b.raw {
                    return false;
                }
            }
        } else {
            let count = end_col - first_col;
            let need = count * height;
            if col_buf.len() < need {
                col_buf.resize(need, 0);
            }
            let gathered = &mut col_buf[..need];
            super::super::scan::gather_columns(plane, width, first_col, gathered);
            let mut last_off_ok: Option<usize> = None;
            for &x in &group_cands[..cand_len] {
                let offset = x - first_col;
                let samples = &gathered[offset * height..(offset + 1) * height];
                if let Some(prev_off) = last_off_ok
                    && samples == &gathered[prev_off * height..(prev_off + 1) * height]
                {
                    continue;
                }
                scan_a.raw.clear();
                scan_a.read_slice_into_raw(samples, crit_a);
                scan_b.raw.clear();
                scan_b.read_slice_into_raw(samples, crit_b);
                if scan_a.raw != scan_b.raw {
                    return false;
                }
                last_off_ok = Some(offset);
            }
        }
    }
    true
}

/// Read-only necessary condition for a raw plateau run (`>= 2 * LEAST_PAIRS + 1` alternating
/// transitions between two exact luminance levels) on a non-ambiguous `rm_q` edge list.
/// Works identically whether or not `edges` already has its trailing frame-end sentinel (`at == line_len`).
#[inline]
fn lane_has_plateau_cand_q(edges: &[EdgeQ], line_len: usize, lo: i16, hi: i16) -> bool {
    let raw_len = if edges.last().is_some_and(|e| e.at() == line_len) {
        edges.len() - 1
    } else {
        edges.len()
    };
    if raw_len <= 2 * LEAST_PAIRS + 1 {
        return false;
    }
    let finalized = &edges[..raw_len - 1];
    if finalized
        .windows(4)
        .any(|w| w[0].extreme_q() == w[2].extreme_q() && w[1].extreme_q() == w[3].extreme_q())
    {
        return true;
    }
    let last = edges[raw_len - 1];
    let last_ext = if last.rising() { hi } else { lo };
    let prev = &edges[raw_len - 4..raw_len - 1];
    prev[0].extreme_q() == prev[2].extreme_q() && prev[1].extreme_q() == last_ext
}

/// The samples of a line between two neighbouring edges that both moved, in each run that turned
/// at frame `from` or later, as ranges of samples cut to `within`. Only the edges near `within`
/// are read, so a band reads few of a column's edges.
fn moved_stretches(
    line: &LineRuns,
    from: u32,
    within: Range<usize>,
) -> impl Iterator<Item = Range<usize>> + '_ {
    line.runs
        .iter()
        .filter(move |run| run.turned_since(from))
        .flat_map(move |run| {
            let range = run.range();
            let positions = &line.positions[range.clone()];
            let flags = &line.flags[range];
            // The last edge at or before the start of `within` begins the first stretch that
            // can reach into it.
            let first = positions
                .partition_point(|&at| at as usize <= within.start)
                .saturating_sub(1);
            positions
                .windows(2)
                .enumerate()
                .skip(first)
                .take_while(move |(_, w)| (w[0] as usize) < within.end)
                .filter(move |&(j, _)| flags[j] != 0 && flags[j + 1] != 0)
                .map(move |(_, w)| {
                    (w[0] as usize).max(within.start)..(w[1] as usize).min(within.end)
                })
        })
}

/// Claims for the row the pixels of `of_row` that [`moved_stretches`] of its `runs` cover.
fn claim_row(of_row: &mut [u8], runs: &LineRuns, from: u32) -> bool {
    let mut any = false;
    for stretch in moved_stretches(runs, from, 0..of_row.len()) {
        any |= !stretch.is_empty();
        for claim in &mut of_row[stretch] {
            *claim |= ROW_AXIS;
        }
    }
    any
}

/// Claims for the column the pixels of `claim`, the band of rows from `first_row` of a frame
/// `width` pixels wide, that [`moved_stretches`] of the column's `runs` cover.
fn claim_column(
    claim: &mut [u8],
    runs: &LineRuns,
    column: usize,
    width: usize,
    first_row: usize,
    from: u32,
) -> bool {
    let rows = first_row..first_row + claim.len() / width;
    let mut any = false;
    for stretch in moved_stretches(runs, from, rows) {
        any |= !stretch.is_empty();
        for row in stretch {
            claim[(row - first_row) * width + column] |= COLUMN_AXIS;
        }
    }
    any
}

#[cfg(test)]
#[path = "../../../tests/fixtures/held_stripes.rs"]
mod held_stripes;

#[cfg(test)]
mod tests {
    use super::{BOTH_AXES, PlateauMotion, clears_plateau};
    use crate::bands::Bands;
    use crate::rule_set::CriticalDifference;

    const CRITICAL: CriticalDifference = CriticalDifference {
        least_change_cd_m2: 20,
        darker_state_below_cd_m2: None,
        bright_state_contrast: None,
    };

    // A held central square shares rows and columns with the moving outer stripes.
    fn picture(shift: usize) -> Vec<u32> {
        (0..96 * 96)
            .map(|i| {
                let (x, y) = (i % 96, i / 96);
                let center = (24..72).contains(&x) && (24..72).contains(&y);
                let phase = if center { 0 } else { shift };
                if ((x + y + phase) / 5) % 2 == 0 {
                    0
                } else {
                    200 << 16
                }
            })
            .collect()
    }

    #[test]
    fn the_supplement_owns_no_pixels_in_the_held_source_regions() {
        use super::held_stripes::HeldPart;
        use crate::colour::{Primaries, Range};
        use crate::frame::BitDepth;
        use crate::photometry::{Photometer, PhotometricModel};

        let meter = Photometer::new(
            PhotometricModel::Srgb,
            BitDepth::new(8).unwrap(),
            Range::Full,
            Primaries::Bt709,
        );
        let levels: Vec<_> = (0..256).map(|v| meter.luminance([v; 3])).collect();
        for part in [
            HeldPart::Center,
            HeldPart::LowerHalf,
            HeldPart::UnequalLowerHalf,
        ] {
            // The gray surround is constant. One visible sample beyond each side
            // presents the same observed boundaries as the full 1920 by 1080 drawing.
            let coords = (95..817).flat_map(|y| (95..1105).map(move |x| (x, y)));
            let mut motion = PlateauMotion::default();
            let mut any = false;
            for f in 0..180_u32 {
                let plane: Vec<_> = coords
                    .clone()
                    .map(|(x, y)| levels[usize::from(part.grey(f, x, y))])
                    .collect();
                motion.observe(
                    &plane,
                    CRITICAL,
                    f + 1,
                    (f + 1).saturating_sub(29).max(1),
                    &Bands::new(1010),
                );
                for ((x, y), &mask) in coords.clone().zip(&motion.claim) {
                    if mask == BOTH_AXES {
                        assert!(
                            (96..1104).contains(&x) && (96..816).contains(&y) && !part.held(x, y),
                            "{part:?}, frame {f}, ({x},{y})"
                        );
                        any = true;
                    }
                }
            }
            assert!(any, "{part:?} never read any moving stripe");
        }
    }

    #[test]
    fn a_displacement_after_a_long_display_starts_a_fresh_leg() {
        use crate::frame::TimeBase;
        use crate::pattern::{motion::TURN_MEMORY, timeline::Timeline};

        for duplicate in [false, true] {
            let mut timeline = Timeline::new(TimeBase::new(1, 1000).expect("milliseconds"));
            let mut motion = PlateauMotion::default();
            for (pts, shift) in [(0, 0), (1100, 0), (1200, 1), (1300, 0)] {
                if pts == 1100 && !duplicate {
                    continue;
                }
                timeline.push(pts);
                let frame = timeline.frames();
                motion.observe(
                    &picture(shift),
                    CRITICAL,
                    frame,
                    timeline.oldest_within(frame, TURN_MEMORY),
                    &Bands::new(96),
                );
                assert_eq!(motion.claim.contains(&BOTH_AXES), pts == 1300);
            }
        }
    }

    #[test]
    fn a_held_or_drifting_suffix_cannot_refresh_a_reversal() {
        use crate::frame::TimeBase;
        use crate::pattern::{motion::TURN_MEMORY, timeline::Timeline};

        // A shift at 100 ms reverses at 300 ms. Afterward, either hold the last
        // picture or continue in that direction. Also start a fresh history on
        // the returning picture, where the earlier displacement is unavailable.
        for drift in [false, true] {
            for duplicate in [false, true] {
                for start in [0, 300] {
                    let mut timeline = Timeline::new(TimeBase::new(1, 1000).expect("milliseconds"));
                    let mut motion = PlateauMotion::default();
                    let events = [
                        (0, 2),
                        (100, 1),
                        (300, 2),
                        (700, 2 + usize::from(drift)),
                        (1299, 2 + usize::from(drift)),
                        (1300, 2 + 2 * usize::from(drift)),
                    ];
                    for (pts, shift) in events.into_iter().filter(|&(pts, _)| pts >= start) {
                        for t in [
                            Some(pts),
                            duplicate.then_some(pts + 1).filter(|_| pts < 1299),
                        ]
                        .into_iter()
                        .flatten()
                        {
                            timeline.push(t);
                            let frame = timeline.frames();
                            let from = timeline.oldest_within(frame, TURN_MEMORY);
                            motion.observe(&picture(shift), CRITICAL, frame, from, &Bands::new(96));
                            assert_eq!(
                                motion.claim.contains(&BOTH_AXES),
                                start == 0 && (300..1300).contains(&t),
                                "timestamp {t} with history from {start}, drift {drift}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn only_moving_bounded_stripes_own_the_turn_until_its_observation_expires() {
        let mut motion = PlateauMotion::default();
        for (frame, shift, from) in [(1, 0, 1), (2, 1, 1), (3, 0, 1), (4, 0, 3), (5, 0, 4)] {
            motion.observe(&picture(shift), CRITICAL, frame, from, &Bands::new(96));
            let mut owns = false;
            for (i, sample) in motion.claim.iter().enumerate() {
                if *sample == BOTH_AXES {
                    assert!(!(24..72).contains(&(i % 96)) || !(24..72).contains(&(i / 96)));
                    owns = true;
                }
            }
            assert_eq!(owns, frame == 3 || frame == 4);
        }
    }

    /// Stripes 5 samples apart between samples 8 and 86 of each line along them, on a surround
    /// of a third level, moved `shift` samples, in a plane 88 samples along the stripes' axis and
    /// `across` samples across it. With `columns` the stripes lie across the columns, so each
    /// column reads them. Line 17 across, in the second band or group, holds still.
    fn stripes(shift: usize, columns: bool, across: usize) -> (Vec<u32>, usize) {
        let (width, height) = if columns { (across, 88) } else { (88, across) };
        let mut plane = Vec::with_capacity(width * height);
        for y in 0..height {
            for x in 0..width {
                let (at, line) = if columns { (y, x) } else { (x, y) };
                let shift = if line == 17 { 0 } else { shift };
                plane.push(if !(8..86).contains(&at) {
                    100 << 16
                } else if ((at + shift) / 5) % 2 == 1 {
                    200 << 16
                } else {
                    0
                });
            }
        }
        (plane, width)
    }

    #[test]
    fn flat_stripes_on_either_axis_rule_out_a_restart() {
        for columns in [false, true] {
            let (plane, width) = stripes(0, columns, 20);
            let bands = Bands::new(width);
            let bound = super::BoundPlane::Exact(std::sync::Arc::new(plane));
            assert!(!clears_plateau(&bound, CRITICAL, &bands));
        }
    }

    #[test]
    fn every_number_of_threads_claims_the_pixels_between_the_edges_that_turned() {
        use core::num::NonZeroUsize;

        // The edges at samples 10, 15 up to 85 move one sample back and return, so the turn at
        // frame 3 claims samples 10 to 84 of every moving line until the observation expires at
        // frame 5. A row claims with bit 1 and a column with bit 2. Along the columns the claims
        // reach into all six bands of the 88 rows, the last of which holds 8 rows, and 20
        // columns are two groups of columns. Line 17 never moves and claims nothing.
        for (columns, bit) in [(true, 2), (false, 1)] {
            for across in [1, 20] {
                for threads in [1, 2, 3, 16] {
                    let threads = NonZeroUsize::new(threads).expect("threads");
                    let width = stripes(0, columns, across).1;
                    let bands = Bands::with_threads(width, threads).expect("threads");
                    let mut motion = PlateauMotion::default();
                    for (frame, shift, from) in
                        [(1, 0, 1), (2, 1, 1), (3, 0, 1), (4, 0, 3), (5, 0, 4)]
                    {
                        let plane = stripes(shift, columns, across).0;
                        motion.observe(&plane, CRITICAL, frame, from, &bands);
                        assert_eq!(motion.claim.len(), 88 * across);
                        let turned = frame == 3 || frame == 4;
                        for (row, claims) in motion.claim.chunks(width).enumerate() {
                            for (column, &claim) in claims.iter().enumerate() {
                                let (along, line) = if columns {
                                    (row, column)
                                } else {
                                    (column, row)
                                };
                                let expected = if turned && (10..85).contains(&along) && line != 17
                                {
                                    bit
                                } else {
                                    0
                                };
                                assert_eq!(
                                    claim, expected,
                                    "{threads} threads, frame {frame}, row {row}, column \
                                     {column}, columns {columns}, {across} across"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn equal_adjacent_line_dedup_matches_direct_observation_frame_by_frame() {
        let (width, height) = (96, 96);
        let bands = Bands::new(width);
        let mut deduped = PlateauMotion::default();
        let mut direct = PlateauMotion::default();
        // Mix of identical adjacent rows/columns (vertical/horizontal bands) and
        // lines with diverging prior histories (e.g., rows 5..10 shift only on frame 2,
        // then rejoin rows 0..5 on frame 3 so samples match while previous runs differ!).
        let make_frame = |f: u32| -> Vec<u32> {
            let mut plane = vec![100 << 16; width * height];
            for y in 0..height {
                for x in 0..width {
                    let row_shift = match (f, y) {
                        (1 | 3 | 5, 0..16) | (2, 5..10) => 0,
                        (2, 0..5 | 10..16) | (4, 0..16) => 1,
                        _ => (f as usize) % 2,
                    };
                    if y < 48 {
                        if (8..86).contains(&x) {
                            plane[y * width + x] = if ((x + row_shift) / 5) % 2 == 0 {
                                0
                            } else {
                                200 << 16
                            };
                        }
                    } else if (8..86).contains(&y) {
                        let col_shift = match (f, x) {
                            (2, 0..6) | (4, 0..12) => 1,
                            (2, 6..12) | (3, 0..12) => 0,
                            _ => (f as usize) % 2,
                        };
                        if (8..86).contains(&x) {
                            plane[y * width + x] = if ((y + col_shift) / 5) % 2 == 0 {
                                0
                            } else {
                                200 << 16
                            };
                        }
                    }
                }
            }
            plane
        };
        let mut saw_claim = false;
        for (frame, from) in [(1, 1), (2, 1), (3, 1), (4, 1), (5, 2), (6, 4), (7, 6)] {
            let plane = make_frame(frame);
            deduped.observe_with_dedup(&plane, CRITICAL, frame, from, false, &bands, true);
            direct.observe_with_dedup(&plane, CRITICAL, frame, from, false, &bands, false);
            assert_eq!(
                deduped.claim, direct.claim,
                "claim mismatch at frame {frame}"
            );
            assert_eq!(
                deduped.lines, direct.lines,
                "lines mismatch at frame {frame}"
            );
            assert_eq!(deduped.has_any_runs, direct.has_any_runs);
            assert_eq!(deduped.has_any_claim, direct.has_any_claim);
            saw_claim |= deduped.has_any_claim;
        }
        assert!(saw_claim);
    }

    #[test]
    fn clears_plateau_three_row_fast_reject_matches_full_slice() {
        use super::{BoundPlane, clears_plateau_slice};
        use std::sync::Arc;

        let width = 128;
        let height = 64;
        let bands = Bands::new(width);
        let stripe_row: Vec<u32> = (0..width)
            .map(|x| if (x / 5) % 2 == 0 { 0 } else { 200 << 16 })
            .collect();

        // 1. Clean uniform plane -> both true.
        let clean = vec![50 << 16; width * height];
        assert!(clears_plateau_slice(&clean, CRITICAL, &bands));
        assert!(clears_plateau(
            &BoundPlane::Exact(Arc::new(clean)),
            CRITICAL,
            &bands
        ));

        // 2. Stripes only on each of the 3 fast-reject probe rows AND on a non-probed row.
        for target_row in [0, height / 4, height / 2, height - 1, 7] {
            let mut plane = vec![50 << 16; width * height];
            plane[target_row * width..(target_row + 1) * width].copy_from_slice(&stripe_row);
            let full = clears_plateau_slice(&plane, CRITICAL, &bands);
            let fast = clears_plateau(&BoundPlane::Exact(Arc::new(plane)), CRITICAL, &bands);
            assert_eq!(fast, full, "mismatch on row {target_row}");
            assert!(!fast);
        }

        // 3. Column-only stripes (all 3 probe rows are uniform -> falls through to full column scan).
        let (col_plane, col_width) = stripes(0, true, 20);
        let col_bands = Bands::new(col_width);
        let full = clears_plateau_slice(&col_plane, CRITICAL, &col_bands);
        let fast = clears_plateau(
            &BoundPlane::Exact(Arc::new(col_plane)),
            CRITICAL,
            &col_bands,
        );
        assert_eq!(fast, full);
        assert!(!fast);
    }

    #[test]
    fn history_only_claim_skip_and_lazy_rebuild_match_always_claiming_bit_exact() {
        let width = 128;
        let height = 48;
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(2).unwrap()).unwrap();
        let make_plane = |phase: usize| -> Vec<u32> {
            let mut out = vec![50 << 16; width * height];
            for y in 4..44 {
                for x in 8..120 {
                    let row_hi = ((x + phase) / 4).is_multiple_of(2);
                    let col_hi = ((y + phase) / 4).is_multiple_of(2);
                    out[y * width + x] = if row_hi ^ col_hi { 200 << 16 } else { 0 };
                }
            }
            out
        };
        let empty_plane = vec![50 << 16; width * height];
        let all_rows = vec![true; height];
        let all_cols = vec![true; width];

        let mut reference = PlateauMotion::default();
        let mut deferred = PlateauMotion::default();

        // Sequence exercising:
        // - history_only moving stripes -> turn -> !history_only non-repeat
        // - history_only moving stripes -> !history_only REPEAT (must rebuild stale claims!)
        // - history_only empty -> !history_only repeat
        // - history_only moving stripes -> direct ensure_claims() (end_patterns path)
        let steps: &[(u32, Option<usize>, bool, bool)] = &[
            (1, Some(0), false, true),
            (2, Some(1), false, true),
            (3, Some(2), false, true),
            (4, Some(1), false, true), // turn on history_only
            (5, Some(1), true, false), // !history_only REPEAT immediately after history_only turn!
            (6, Some(0), false, true),
            (7, Some(1), false, false), // !history_only non-repeat
            (8, None, false, true),     // history_only empty
            (9, None, true, false),     // !history_only repeat after empty
            (10, Some(0), false, true),
            (11, Some(1), false, true),
            (12, Some(0), false, true), // turn on history_only, then ensure_claims()
        ];

        for &(frame, phase_opt, is_repeat, history_only) in steps {
            let from = frame.saturating_sub(10).max(1);
            if is_repeat {
                reference.observe_repeat(width * height, from, false, &bands);
                deferred.observe_repeat(width * height, from, history_only, &bands);
            } else if let Some(phase) = phase_opt {
                let plane = make_plane(phase);
                reference.observe_with_candidates(
                    &plane, CRITICAL, frame, from, false, &bands, &all_rows, &all_cols,
                );
                deferred.observe_with_candidates(
                    &plane,
                    CRITICAL,
                    frame,
                    from,
                    history_only,
                    &bands,
                    &all_rows,
                    &all_cols,
                );
            } else {
                reference.observe_empty(empty_plane.len(), false);
                deferred.observe_empty(empty_plane.len(), history_only);
            }
            assert_eq!(
                deferred.has_any_runs, reference.has_any_runs,
                "frame {frame} has_any_runs"
            );
            if !history_only {
                assert_eq!(deferred.claim, reference.claim, "frame {frame} claim");
                assert_eq!(
                    deferred.has_any_claim, reference.has_any_claim,
                    "frame {frame} has_any_claim"
                );
            }
        }
        // Final frame was history_only: ensure_claims must reconstruct bit-exact claims.
        deferred.ensure_claims(width * height, &bands);
        assert_eq!(deferred.claim, reference.claim, "ensure_claims mismatch");
        assert_eq!(
            deferred.has_any_claim, reference.has_any_claim,
            "ensure_claims has_any_claim"
        );
    }

    #[test]
    fn active_only_candidate_jobs_match_full_observe_across_sparse_bands_and_turns() {
        const LOW: u32 = 0;
        const HIGH: u32 = 200 << 16;
        let width = 96_usize; // 6 column groups of 16
        let height = 96_usize; // 6 row bands of 16
        let bands = Bands::with_threads(width, core::num::NonZeroUsize::new(4).unwrap()).unwrap();
        let make_sparse_plane = |phase: usize, active_region: usize| -> Vec<u32> {
            let mut plane = vec![LOW; width * height];
            let (y0, y1, x0, x1) = match active_region {
                0 => (0, 32, 0, 32),   // top-left 2x2 bands
                1 => (64, 96, 64, 96), // bottom-right 2x2 bands (previous top-left runs must clear!)
                _ => (32, 64, 16, 48), // middle bands
            };
            for y in y0..y1 {
                for x in x0..x1 {
                    let stripe_x = ((x + phase) / 4).is_multiple_of(2);
                    let stripe_y = ((y + phase) / 4).is_multiple_of(2);
                    plane[y * width + x] = if stripe_x ^ stripe_y { HIGH } else { LOW };
                }
            }
            plane
        };
        let sparse_cands = |active_region: usize| -> (Vec<bool>, Vec<bool>) {
            let mut row_cand = vec![false; height];
            let mut col_cand = vec![false; width];
            let (y0, y1, x0, x1) = match active_region {
                0 => (0, 32, 0, 32),
                1 => (64, 96, 64, 96),
                _ => (32, 64, 16, 48),
            };
            row_cand[y0..y1].fill(true);
            col_cand[x0..x1].fill(true);
            (row_cand, col_cand)
        };

        let mut direct = PlateauMotion::default();
        let mut filtered = PlateauMotion::default();
        // Exercise: initial sparse active -> move -> turn (creates claims) -> move to disjoint
        // region (must zero stale claims AND clear old runs!) -> history_only -> back to full.
        let steps = [
            (1_u32, 0_usize, 0_usize, false),
            (2, 1, 0, false),
            (3, 0, 0, false), // reversal in region 0 -> claims!
            (4, 0, 1, false), // jump to region 1 -> must zero old claims and clear region 0 runs
            (5, 1, 1, true),  // history_only sparse bands
            (6, 0, 1, false), // reversal in region 1 -> claims!
            (7, 0, 2, false), // jump to region 2
        ];
        for (frame, phase, region, history_only) in steps {
            let from = frame.saturating_sub(10).max(1);
            let plane = make_sparse_plane(phase, region);
            let (row_cand, col_cand) = sparse_cands(region);
            direct.observe(&plane, CRITICAL, frame, from, &bands);
            filtered.observe_with_candidates(
                &plane,
                CRITICAL,
                frame,
                from,
                history_only,
                &bands,
                &row_cand,
                &col_cand,
            );
            assert_eq!(
                filtered.has_any_runs, direct.has_any_runs,
                "frame {frame} has_any_runs"
            );
            if !history_only {
                assert_eq!(filtered.claim, direct.claim, "frame {frame} claim");
                assert_eq!(
                    filtered.has_any_claim, direct.has_any_claim,
                    "frame {frame} has_any_claim"
                );
            }
        }
    }
}
