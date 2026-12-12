//! The bounded flat-stripe reading of ADR 0281.
#![deny(clippy::float_arithmetic)]

mod lattice;

use super::super::scan::LEAST_PAIRS;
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
/// requires strictly more than `2 * LEAST_PAIRS` (at least 5) transitions
/// alternating between the exact same two `u32` levels that reach `critical`.
#[inline]
pub(in crate::pattern) fn has_possible_plateau_run(
    samples: &[u32],
    critical: CriticalDifference,
) -> bool {
    const MIN_EDGES: usize = 2 * LEAST_PAIRS + 1;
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

/// A frame without raw runs breaks every correspondence with earlier stripes.
pub(crate) fn clears_plateau(plane: &[u32], critical: CriticalDifference, bands: &Bands) -> bool {
    let mut probe = PlateauMotion::default();
    probe.observe(plane, critical, 1, 1, bands);
    !probe.has_any_runs
}

impl PlateauMotion {
    /// Clears runs and claims for a frame that cannot contain any critical edge.
    pub(super) fn observe_empty(&mut self, pixels: usize) {
        self.claim.resize(pixels, 0);
        if self.has_any_runs {
            for axis in &mut self.lines {
                for line in axis {
                    line.clear();
                }
            }
            self.has_any_runs = false;
        }
        if self.has_any_claim {
            self.claim.fill(0);
            self.has_any_claim = false;
        }
    }

    /// Updates runs and claims for a frame whose luminance plane is identical
    /// to the frame immediately before it.
    pub(super) fn observe_repeat(&mut self, from: u32, bands: &Bands) {
        if !self.has_any_runs {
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
                    if axis_index == 1 {
                        turned_columns.push(line_index);
                    }
                }
            }
        }
        if !any_expired {
            return;
        }
        if !any_turned {
            if self.has_any_claim {
                self.claim.fill(0);
                self.has_any_claim = false;
            }
            return;
        }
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
    }

    /// Reads every row and every column of `plane` on the threads of `bands`: the columns in
    /// groups of [`BAND_ROWS`], then each band its rows, and each band writes the claims of its
    /// own pixels. A line reads only its own samples and its own runs of the frame before, and a
    /// claim is the union of a row's and a column's bit, so no claim depends on the number of
    /// threads, see `docs/adr/0315-the-reading-of-bounded-flat-stripes-runs-on-the-bands.md`.
    pub(super) fn observe(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        bands: &Bands,
    ) {
        let _ = self.observe_with_blocks(plane, critical, None, frame, from, None, bands);
    }

    pub(super) fn observe_with_blocks(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        peer_critical: Option<CriticalDifference>,
        frame: u32,
        from: u32,
        block_ranges: Option<&[(u32, u32)]>,
        bands: &Bands,
    ) -> bool {
        self.observe_with_dedup_and_blocks(
            plane,
            critical,
            peer_critical,
            frame,
            from,
            block_ranges,
            bands,
            true,
        )
    }

    #[cfg(test)]
    fn observe_with_dedup(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        frame: u32,
        from: u32,
        bands: &Bands,
        dedup: bool,
    ) {
        self.observe_with_dedup_and_blocks(plane, critical, None, frame, from, None, bands, dedup);
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "luminance plane, critical rule, optional peer critical rule, frame/memory bounds, optional block envelopes, bands and dedup toggle"
    )]
    #[expect(
        clippy::too_many_lines,
        reason = "column and row plateau scans with block-envelope pruning and optional peer disagreement check"
    )]
    fn observe_with_dedup_and_blocks(
        &mut self,
        plane: &[u32],
        critical: CriticalDifference,
        peer_critical: Option<CriticalDifference>,
        frame: u32,
        from: u32,
        block_ranges: Option<&[(u32, u32)]>,
        bands: &Bands,
        dedup: bool,
    ) -> bool {
        let width = bands.width();
        let height = plane.len() / width;
        let block_cols = width.div_ceil(BAND_ROWS);
        let block_rows = height.div_ceil(BAND_ROWS);
        const PLATEAU_MIN_INTERIOR: usize = 2 * LEAST_PAIRS + 1;
        let ub_critical = peer_critical.unwrap_or(critical);
        self.claim.resize(plane.len(), 0);
        let [rows, columns] = &mut self.lines;
        rows.resize_with(height, LineRuns::default);
        columns.resize_with(width, LineRuns::default);
        let groups = columns.chunks_mut(BAND_ROWS).enumerate().collect();
        // The columns with a run that turned at `from` or later, the only ones that can claim.
        let col_results = bands.run_scratch(
            groups,
            || (Vec::<u32>::new(), LineScan::default()),
            |(gathered, scan), (group, lines)| {
                if let Some(ranges) = block_ranges
                    && super::super::scan::block_col_edge_ub(
                        ranges,
                        height,
                        block_cols,
                        block_rows,
                        group,
                        ub_critical,
                    ) < PLATEAU_MIN_INTERIOR
                {
                    for line in lines.iter_mut() {
                        line.clear();
                    }
                    return (Vec::new(), false, false);
                }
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
                let mut any_peer_diff = false;
                for offset in 0..lines.len() {
                    let col_samples = &gathered[offset * height..(offset + 1) * height];
                    let same_samples = dedup
                        && offset > 0
                        && col_samples == &gathered[(offset - 1) * height..offset * height];
                    if let Some(peer_crit) = peer_critical
                        && !any_peer_diff
                        && !same_samples
                        && has_possible_plateau_run(col_samples, peer_crit)
                        && !has_possible_plateau_run(col_samples, critical)
                    {
                        any_peer_diff = true;
                    }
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
                    if previous.runs.iter().any(|run| run.turned_since(from)) {
                        turned.push(first_col + offset);
                    }
                }
                (turned, any_runs, any_peer_diff)
            },
        );
        let mut turned = Vec::new();
        let mut any_runs = false;
        let mut any_peer_diff = false;
        for (group_turned, group_runs, group_peer_diff) in col_results {
            turned.extend(group_turned);
            any_runs |= group_runs;
            any_peer_diff |= group_peer_diff;
        }
        let columns = &*columns;
        let had_claim = self.has_any_claim;
        let jobs = bands
            .of_mut(&mut self.claim)
            .zip(rows.chunks_mut(BAND_ROWS))
            .enumerate()
            .collect();
        let row_results =
            bands.run_scratch(jobs, LineScan::default, |scan, (band, (claim, lines))| {
                let first_row = Bands::first_row(band);
                if had_claim {
                    claim.fill(0);
                }
                if let Some(ranges) = block_ranges
                    && super::super::scan::block_row_edge_ub(
                        ranges,
                        width,
                        block_cols,
                        band,
                        ub_critical,
                    ) < PLATEAU_MIN_INTERIOR
                {
                    for line in lines.iter_mut() {
                        line.clear();
                    }
                    let mut band_claim = false;
                    for &column in &turned {
                        band_claim |=
                            claim_column(claim, &columns[column], column, width, first_row, from);
                    }
                    return (false, band_claim, false);
                }
                let mut band_runs = false;
                let mut band_claim = false;
                let mut band_peer_diff = false;
                for offset in 0..lines.len() {
                    let row = first_row + offset;
                    let row_samples = &plane[row * width..(row + 1) * width];
                    let same_samples = dedup
                        && offset > 0
                        && row_samples == &plane[(row - 1) * width..row * width];
                    if let Some(peer_crit) = peer_critical
                        && !band_peer_diff
                        && !same_samples
                        && has_possible_plateau_run(row_samples, peer_crit)
                        && !has_possible_plateau_run(row_samples, critical)
                    {
                        band_peer_diff = true;
                    }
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
                (band_runs, band_claim, band_peer_diff)
            });
        let mut any_claim = false;
        for (band_runs, band_claim, band_peer_diff) in row_results {
            any_runs |= band_runs;
            any_claim |= band_claim;
            any_peer_diff |= band_peer_diff;
        }
        self.has_any_runs = any_runs;
        self.has_any_claim = any_claim;
        any_peer_diff
    }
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
            assert!(!clears_plateau(&plane, CRITICAL, &bands));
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
            deduped.observe_with_dedup(&plane, CRITICAL, frame, from, &bands, true);
            direct.observe_with_dedup(&plane, CRITICAL, frame, from, &bands, false);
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
}
