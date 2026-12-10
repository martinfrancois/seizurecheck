//! The bounded flat-stripe reading of ADR 0281.
#![deny(clippy::float_arithmetic)]

mod lattice;

use super::super::scan::LEAST_PAIRS;
use crate::bands::{BAND_ROWS, Bands};
use crate::rule_set::CriticalDifference;
use core::cmp::Ordering;
use core::ops::Range;
use lattice::{Fit, Pitch};

#[derive(Clone, Debug)]
struct Run {
    levels: [u32; 2],
    first_rises: bool,
    positions: Vec<u32>,
    pitch: Pitch,
    sampled_pitch: Pitch,
    direction: Ordering,
    last_move: u32,
    turn: u32,
    incoming: Vec<bool>,
    outgoing: Vec<bool>,
}

impl Run {
    fn pitch_at(&self, from: u32) -> Pitch {
        if self.last_move >= from {
            self.pitch
        } else {
            self.sampled_pitch
        }
    }

    fn corresponds(&self, previous: &Self, from: u32) -> bool {
        if self.levels != previous.levels
            || self.first_rises != previous.first_rises
            || self.positions.len() != previous.positions.len()
            || self.pitch.intersection(previous.pitch_at(from)).is_none()
        {
            return false;
        }
        self.positions
            .iter()
            .zip(&previous.positions)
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
                        self.positions.get(j).is_none_or(|p| p.abs_diff(old) > 1)
                            && previous
                                .positions
                                .get(j)
                                .is_none_or(|p| p.abs_diff(now) > 1)
                    })
            })
    }

    fn observe(&mut self, previous: &Self, frame: u32, from: u32) {
        let mut direction = Ordering::Equal;
        for (new, old) in self.positions.iter().zip(&previous.positions) {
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
                self.incoming.clone_from(&previous.outgoing);
            } else {
                self.incoming.clone_from(&previous.incoming);
                self.outgoing.clone_from(&previous.outgoing);
            }
        }
        if direction != Ordering::Equal {
            self.direction = direction;
            self.last_move = frame;
            for (moved, (now, old)) in self
                .outgoing
                .iter_mut()
                .zip(self.positions.iter().zip(&previous.positions))
            {
                *moved |= now != old;
            }
        }
    }

    /// Whether the run turned at frame `from` or later.
    fn turned_since(&self, from: u32) -> bool {
        self.turn >= from
    }

    fn moved(&self, index: usize) -> bool {
        self.incoming[index] || self.outgoing[index]
    }
}

#[derive(Default)]
struct LineScan {
    edges: Vec<u32>,
    fit: Fit,
    runs: Vec<Run>,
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
            self.runs.push(Run {
                levels,
                first_rises: first_rises == start.is_multiple_of(2),
                positions: self.edges[start..start + length].to_vec(),
                pitch,
                sampled_pitch: pitch,
                direction: Ordering::Equal,
                last_move: 0,
                turn: 0,
                incoming: vec![false; length],
                outgoing: vec![false; length],
            });
            start += length - 1;
        }
        self.edges.clear();
    }

    fn read_slice(&mut self, samples: &[u32], critical: CriticalDifference) {
        let Some((&first, rest)) = samples.split_first() else {
            return;
        };
        let (mut previous, mut last) = (first, first);
        let mut first_edge = 0;
        let mut first_rises = false;
        for (offset, &value) in rest.iter().enumerate() {
            if value == last {
                continue;
            }
            let at = offset + 1;
            if value == previous {
                // Returning to the preceding level gives the first pair of alternating edges.
                if self.edges.is_empty() {
                    self.edges
                        .push(u32::try_from(first_edge).expect("a frame dimension fits in u32"));
                }
                self.edges
                    .push(u32::try_from(at).expect("a frame dimension fits in u32"));
            } else {
                if !self.edges.is_empty() {
                    self.finish_levels(previous, last, first_rises, critical);
                }
                first_edge = at;
                first_rises = value > last;
            }
            previous = last;
            last = value;
        }
        self.finish_levels(previous, last, first_rises, critical);
    }

    fn match_history(&mut self, previous: &[Run], frame: u32, from: u32) {
        for run in &mut self.runs {
            let start = run.positions[0];
            let lo = previous.partition_point(|p| p.positions[0] < start.saturating_sub(1));
            let mut candidates = previous[lo..]
                .iter()
                .take_while(|p| p.positions[0] <= start.saturating_add(1))
                .filter(|p| run.corresponds(p, from));
            if let Some(old) = candidates.next()
                && candidates.next().is_none()
            {
                // A retained run has at least four sample intervals. Successive runs can
                // share their end boundary, so two starts cannot both match one old start.
                run.observe(old, frame, from);
            }
        }
    }

    /// Reads `samples`, matches its runs with `previous`, the line's runs of the frame
    /// before, and leaves the new runs in `previous`.
    fn observe_slice(
        &mut self,
        samples: &[u32],
        critical: CriticalDifference,
        previous: &mut Vec<Run>,
        frame: u32,
        from: u32,
    ) {
        self.read_slice(samples, critical);
        self.match_history(previous, frame, from);
        core::mem::swap(previous, &mut self.runs);
        self.runs.clear();
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct PlateauMotion {
    lines: [Vec<Vec<Run>>; 2],
    /// Per-pixel row and column ownership, bounded by observed stripe edges.
    pub(super) claim: Vec<u8>,
    /// Whether any line currently holds at least one tracked run.
    has_any_runs: bool,
    /// Whether `claim` currently holds any non-zero byte.
    pub(super) has_any_claim: bool,
}

/// The bit of [`PlateauMotion::claim`] that a row sets.
const ROW_AXIS: u8 = 1;
/// The bit of [`PlateauMotion::claim`] that a column sets.
const COLUMN_AXIS: u8 = 2;
/// A pixel that both its row and its column claim.
pub(in crate::pattern) const BOTH_AXES: u8 = ROW_AXIS | COLUMN_AXIS;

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
            for (line_index, runs) in axis.iter_mut().enumerate() {
                let mut line_turned = false;
                for run in runs.iter_mut() {
                    if run.last_move != 0 && run.last_move < from {
                        if run.turn != 0 {
                            any_expired = true;
                        }
                        run.pitch = run.sampled_pitch;
                        run.direction = Ordering::Equal;
                        run.last_move = 0;
                        run.turn = 0;
                        run.incoming.fill(false);
                        run.outgoing.fill(false);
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
        let width = bands.width();
        let height = plane.len() / width;
        self.claim.resize(plane.len(), 0);
        let [rows, columns] = &mut self.lines;
        rows.resize_with(height, Vec::new);
        columns.resize_with(width, Vec::new);
        let groups = columns.chunks_mut(BAND_ROWS).enumerate().collect();
        // The columns with a run that turned at `from` or later, the only ones that can claim.
        let col_results = bands.run_init(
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
                for (offset, previous) in lines.iter_mut().enumerate() {
                    let col_samples = &gathered[offset * height..(offset + 1) * height];
                    scan.observe_slice(col_samples, critical, previous, frame, from);
                    any_runs |= !previous.is_empty();
                    if previous.iter().any(|run| run.turned_since(from)) {
                        turned.push(first_col + offset);
                    }
                }
                (turned, any_runs)
            },
        );
        let mut turned = Vec::new();
        let mut any_runs = false;
        for (group_turned, group_runs) in col_results {
            turned.extend(group_turned);
            any_runs |= group_runs;
        }
        let columns = &*columns;
        let had_claim = self.has_any_claim;
        let jobs = bands
            .of_mut(&mut self.claim)
            .zip(rows.chunks_mut(BAND_ROWS))
            .enumerate()
            .collect();
        let row_results = bands.run(jobs, |(band, (claim, lines))| {
            let first_row = Bands::first_row(band);
            if had_claim {
                claim.fill(0);
            }
            let mut scan = LineScan::default();
            let mut band_runs = false;
            let mut band_claim = false;
            for ((row, previous), of_row) in (first_row..).zip(lines).zip(claim.chunks_mut(width)) {
                let row_samples = &plane[row * width..(row + 1) * width];
                scan.observe_slice(row_samples, critical, previous, frame, from);
                band_runs |= !previous.is_empty();
                band_claim |= claim_row(of_row, previous, from);
            }
            for &column in &turned {
                band_claim |= claim_column(claim, &columns[column], column, width, first_row, from);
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
    }
}

/// The samples of a line between two neighbouring edges that both moved, in each run that turned
/// at frame `from` or later, as ranges of samples cut to `within`. Only the edges near `within`
/// are read, so a band reads few of a column's edges.
fn moved_stretches(
    runs: &[Run],
    from: u32,
    within: Range<usize>,
) -> impl Iterator<Item = Range<usize>> + '_ {
    runs.iter()
        .filter(move |run| run.turned_since(from))
        .flat_map(move |run| {
            let positions = &run.positions;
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
                .filter(|&(j, _)| run.moved(j) && run.moved(j + 1))
                .map(move |(_, w)| {
                    (w[0] as usize).max(within.start)..(w[1] as usize).min(within.end)
                })
        })
}

/// Claims for the row the pixels of `of_row` that [`moved_stretches`] of its `runs` cover.
fn claim_row(of_row: &mut [u8], runs: &[Run], from: u32) -> bool {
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
    runs: &[Run],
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
    use super::{BOTH_AXES, PlateauMotion};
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
}
