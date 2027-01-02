//! How much of a frame the strong runs of its lines cover, from a sift that gives the runs without
//! the edges.

use super::{
    CoveredBounds, CriticalDifference, DIRECTIONS, Direction, EdgeCache, GroupSkipMasks,
    LEAST_PAIRS, Line, StageCleanGroups, clear_tile_masks_16,
    deposit_sampled_run_into_tile_masks_16, deposit_sampled_run_into_tiles,
    eval_tile_coherence_bound, mark_bit_range, mark_line_part, mark_new_bit_range,
    row_may_hold_plateau, update_ub_from_tile_masks_16,
};
use crate::bands::BAND_ROWS;
use crate::pattern::scan_q::{
    FastLaneLimitsQ, FastRowMajorQ, PlaneView, Run, Sifted, scan_odd_plat_row_q,
};

/// The strong runs of a frame in the order of the lines.
#[derive(Default)]
pub(super) struct StrongLines {
    /// By direction. In place of its slot, a run has the index of its line.
    runs: [Vec<Run>; 4],
    plateau_rows: Vec<u16>,
}

impl StrongLines {
    /// Adds what a sift found on lines that it did not read before.
    pub(super) fn add(&mut self, found: &Sifted, width: usize, height: usize) {
        for direction in DIRECTIONS {
            let runs = &mut self.runs[direction.index()];
            let known = runs.len();
            runs.extend_from_slice(&found.runs[direction.index()]);
            if direction == Direction::DownRight {
                // The slots of this direction count from the bottom left corner to the top right one.
                for run in &mut runs[known..] {
                    let slot = usize::from(run.slot);
                    let line = if slot + 1 >= height {
                        slot + 1 - height
                    } else {
                        width + height - 2 - slot
                    };
                    run.slot = u16::try_from(line).expect("a line of a low plane");
                }
            }
            runs.sort_unstable_by_key(|run| (run.slot, run.from));
        }
        self.plateau_rows.extend_from_slice(&found.plateau_rows);
        self.plateau_rows.sort_unstable();
    }

    /// The lines of a direction with what one rule finds on them, without those where it finds
    /// nothing. `flag` is the one of the rule's dark limit.
    fn of(&self, direction: Direction, flag: u16) -> impl Iterator<Item = StrongLine<'_>> {
        self.runs[direction.index()]
            .chunk_by(|a, b| a.slot == b.slot)
            .filter_map(move |runs| StrongLine::new(runs, flag))
    }
}

/// What one rule finds on a line.
struct StrongLine<'a> {
    index: usize,
    /// From the first strong run to the end of the last one.
    extent: (usize, usize),
    /// The pixels in strong runs, and those in the strong runs that are fine.
    strong: usize,
    fine: usize,
    /// The runs of the line under any rule.
    runs: &'a [Run],
    flag: u16,
}

impl<'a> StrongLine<'a> {
    fn new(runs: &'a [Run], flag: u16) -> Option<Self> {
        let mut line = Self {
            index: usize::from(runs[0].slot),
            extent: (usize::MAX, 0),
            strong: 0,
            fine: 0,
            runs,
            flag,
        };
        let (mut strong_end, mut fine_end) = (0, 0);
        for run in runs.iter().filter(|run| run.flags & flag != 0) {
            let (from, to) = (usize::from(run.from), usize::from(run.to));
            line.extent = (line.extent.0.min(from), line.extent.1.max(to));
            line.strong += to.saturating_sub(strong_end.max(from));
            strong_end = strong_end.max(to);
            if run.flags & Run::FINE != 0 {
                line.fine += to.saturating_sub(fine_end.max(from));
                fine_end = fine_end.max(to);
            }
        }
        (line.extent.0 < line.extent.1).then_some(line)
    }

    /// The strong runs with any flag of `also`. Where two of them overlap, the second one starts at
    /// the end of the first one, so no pixel comes twice.
    fn parts(&self, also: u16) -> impl Iterator<Item = (usize, usize)> {
        let mut end = 0;
        self.runs
            .iter()
            .filter(move |run| run.flags & self.flag != 0 && run.flags & also != 0)
            .filter_map(move |run| {
                let from = end.max(usize::from(run.from));
                end = end.max(usize::from(run.to));
                (from < end).then_some((from, end))
            })
    }
}

/// The memory of [`Searched::judge_part`].
pub(super) struct PartScratch<'a> {
    /// The side of a tile.
    pub(super) side: usize,
    pub(super) most: &'a mut Vec<u16>,
    pub(super) masks: &'a mut Vec<[u64; 4]>,
    pub(super) touched: &'a mut Vec<u32>,
    /// A bit for each pixel.
    pub(super) marks: &'a mut Vec<u64>,
}

/// The rules of a search, and which limits of the sift they have.
#[derive(Clone, Copy)]
pub(super) struct Rules<const N: usize> {
    pub(super) critical: [CriticalDifference; N],
    /// The index of the one with the higher dark limit.
    pub(super) wide: usize,
    pub(super) limits: FastLaneLimitsQ,
    /// Whether the sift read the lines under the lower dark limit too.
    pub(super) has_peer: bool,
}

impl<const N: usize> Rules<N> {
    fn flag(&self, rule: usize) -> u16 {
        if rule == self.wide || !self.has_peer {
            Run::WIDE
        } else {
            Run::NARROW
        }
    }
}

/// The lines of a frame that a sift read, and what it found.
pub(super) struct Searched<'a, const N: usize> {
    pub(super) rules: Rules<N>,
    pub(super) view: PlaneView<'a>,
    pub(super) width: usize,
    pub(super) height: usize,
    pub(super) lines: &'a [Vec<Line>; 4],
    pub(super) block_ranges: Option<&'a [(u32, u32)]>,
    pub(super) skip: Option<&'a GroupSkipMasks>,
    /// The groups of lines that the sift read, by direction.
    pub(super) groups: [&'a [bool]; 4],
    /// Whether it read every line of them, and not only those of the sampled pass.
    pub(super) every_line: bool,
    /// The most edges on a row of each group.
    pub(super) most_edges: &'a [usize],
    /// Whether the columns have enough edges for a plateau.
    pub(super) may_hold_plateau: bool,
    pub(super) found: StrongLines,
}

/// What a rule has in the result of a search.
pub(super) struct Outcome<'a> {
    pub(super) bounds: &'a mut CoveredBounds,
    pub(super) sum: &'a mut usize,
    pub(super) finished: &'a mut bool,
    pub(super) clean: &'a mut Option<StageCleanGroups>,
    /// The first lines with a strong run.
    pub(super) strong: &'a mut Vec<(Direction, usize)>,
}

/// The most pixels of a pattern where strong runs cover `weight` pixels of all lines, estimated from
/// part of them.
fn bound_of_weight(weight: u64) -> u64 {
    34_u64.saturating_mul(weight).div_ceil(7)
}

impl<'a> Outcome<'a> {
    pub(super) fn each<const N: usize>(
        results: &'a mut [CoveredBounds; N],
        sums: &'a mut [usize; N],
        finished: &'a mut [bool; N],
        clean: &'a mut [Option<StageCleanGroups>; N],
        caches: &'a mut [EdgeCache; 2],
    ) -> [Self; N] {
        let mut rest = sums.iter_mut().zip(finished).zip(clean).zip(caches);
        results.each_mut().map(|bounds| {
            let (((sum, finished), clean), cache) = rest.next().expect("one of each per rule");
            Self {
                bounds,
                sum,
                finished,
                clean,
                strong: &mut cache.strong,
            }
        })
    }
}

impl<const N: usize> Searched<'_, N> {
    /// Finishes each rule for which the lines read, a part of all, prove that its patterns stay
    /// within the limit. `known` has for each rule the pixels in the groups left out, as a weight.
    /// A rule whose fine strong runs exceed the limit already is finished too. Returns for each rule
    /// whether it is one of these.
    pub(super) fn judge_part(
        &self,
        known: [u64; N],
        rm_q: &mut FastRowMajorQ,
        mut scratch: PartScratch<'_>,
        mut outcomes: [Outcome<'_>; N],
        exceeds: &impl Fn(u64) -> bool,
    ) -> [bool; N] {
        let mut over = [false; N];
        let mut covers = [false; N];
        let unfinished = outcomes.each_ref().map(|outcome| !*outcome.finished);
        for rule in (0..N).filter(|&rule| unfinished[rule]) {
            let flag = self.rules.flag(rule);
            let mut weight = known[rule];
            let mut fine = [0; 4];
            let mut by_group = self.groups.map(|groups| vec![0_u32; groups.len()]);
            for direction in DIRECTIONS {
                let at = direction.index();
                for line in self.found.of(direction, flag) {
                    weight += 2 * line.strong as u64;
                    fine[at] += line.fine;
                    by_group[at][line.index / BAND_ROWS] +=
                        u32::try_from(line.strong).expect("a line of a low plane");
                }
            }
            let mut bound = bound_of_weight(weight);
            if exceeds(bound) && !exceeds(bound_of_weight(known[rule])) {
                bound = self
                    .part_bound(flag, &mut scratch)
                    .saturating_add(bound_of_weight(known[rule]));
            }
            let within = !exceeds(bound);
            let Outcome {
                bounds,
                sum,
                finished,
                clean,
                ..
            } = &mut outcomes[rule];
            if let Some(clean) = clean {
                for (at, (groups, pixels)) in self.groups.iter().zip(&by_group).enumerate() {
                    for (group, _) in groups.iter().enumerate().filter(|&(_, &read)| read) {
                        if pixels[group] == 0 {
                            clean.sampled[at].set(group);
                        } else if within {
                            clean.push_sampled_spx(at, group, pixels[group]);
                        }
                    }
                }
            }
            if within {
                covers[rule] = bound > 0;
                bounds.covered = usize::try_from(bound).unwrap_or(usize::MAX);
                bounds.skipped_candidates = bound > 0;
                **finished = true;
                continue;
            }
            let most = fine.into_iter().max().unwrap_or(0);
            let least_covered = if exceeds(most as u64) {
                most
            } else if exceeds(fine.iter().sum::<usize>() as u64) {
                self.union(flag, scratch.marks, exceeds)
            } else {
                0
            };
            if exceeds(least_covered as u64) {
                over[rule] = true;
                bounds.covered = least_covered;
                bounds.any_row_plateau = true;
                bounds.skipped_candidates = true;
                **sum = least_covered;
                **finished = true;
            }
        }
        let plateaus = self.row_plateaus(covers, rm_q, &mut outcomes);
        for (rule, outcome) in outcomes.iter_mut().enumerate() {
            if plateaus[rule] {
                outcome.bounds.any_row_plateau = true;
                mark_bit_range(&mut outcome.bounds.active_rows, 0, self.height);
                mark_bit_range(&mut outcome.bounds.active_cols, 0, self.width);
            }
        }
        over
    }

    /// Finishes every rule with the pixels that its fine strong runs cover. Returns for each rule
    /// whether the map of the stripes may follow.
    pub(super) fn judge_every_line(
        &self,
        rm_q: &mut FastRowMajorQ,
        marks: &mut Vec<u64>,
        mut outcomes: [Outcome<'_>; N],
        exceeds: &impl Fn(u64) -> bool,
    ) -> [bool; N] {
        let unfinished = outcomes.each_ref().map(|outcome| !*outcome.finished);
        let mut covers = [false; N];
        let mut has_run: [[Vec<bool>; 4]; N] =
            std::array::from_fn(|_| self.groups.map(|groups| vec![false; groups.len()]));
        for rule in (0..N).filter(|&rule| unfinished[rule]) {
            let Outcome {
                bounds,
                sum,
                finished,
                strong,
                ..
            } = &mut outcomes[rule];
            let flag = self.rules.flag(rule);
            let mut fine = [0; 4];
            let mut neighbours = self.block_ranges.is_none();
            for direction in DIRECTIONS {
                let at = direction.index();
                let mut extents = vec![(usize::MAX, 0); self.width + self.height + 4];
                for line in self.found.of(direction, flag) {
                    fine[at] += line.fine;
                    has_run[rule][at][line.index / BAND_ROWS] = true;
                    if strong.len() <= super::STRONG_LINES_KEPT {
                        strong.push((direction, line.index));
                    }
                    let place = self.lines[at][line.index];
                    for (from, to) in line.parts(Run::FINE) {
                        mark_line_part(
                            direction,
                            place,
                            from,
                            to,
                            &mut bounds.active_rows,
                            &mut bounds.active_cols,
                        );
                    }
                    if !neighbours {
                        let (key, radius, offset) = match direction {
                            Direction::Rows => (place.row + 2, 1, 0),
                            Direction::Columns => (place.column + 2, 1, 0),
                            Direction::DownRight => {
                                (self.height + 1 + place.column - place.row, 2, place.row)
                            }
                            Direction::DownLeft => (place.row + place.column + 2, 2, place.row),
                        };
                        let (start, end) = (line.extent.0 + offset, line.extent.1 + offset);
                        neighbours = extents[key - radius..=key + radius]
                            .iter()
                            .any(|&(from, to)| from <= end && start <= to);
                        extents[key] = (start, end);
                    }
                }
            }
            let most = fine.into_iter().max().unwrap_or(0);
            **sum = fine.iter().sum();
            bounds.covered = if exceeds(most as u64) {
                most
            } else if exceeds(**sum as u64) {
                self.union(flag, marks, exceeds)
            } else {
                **sum
            };
            // Stripes that no neighbour shares are no pattern.
            if !exceeds(bounds.covered as u64) && !neighbours {
                bounds.covered = 0;
            }
            bounds.unsampled_exact = true;
            covers[rule] = bounds.covered > 0;
            **finished = true;
        }
        let plateaus = self.row_plateaus(covers, rm_q, &mut outcomes);
        for rule in (0..N).filter(|&rule| unfinished[rule]) {
            outcomes[rule].bounds.any_row_plateau = plateaus[rule];
            let Some(clean) = &mut *outcomes[rule].clean else {
                continue;
            };
            for (at, groups) in self.groups.iter().enumerate() {
                for (group, _) in groups.iter().enumerate().filter(|&(_, &read)| read) {
                    // A row with too few edges for a pattern may still hold a plateau.
                    let no_plateau = at != 0
                        || self.most_edges[group] <= 2 * LEAST_PAIRS
                        || (self.may_hold_plateau
                            && covers[rule]
                            && !plateaus[rule]
                            && !self.has_plateau_row(group));
                    if !has_run[rule][at][group] && no_plateau {
                        clean.full[at].set(group);
                    }
                }
            }
        }
        std::array::from_fn(|rule| {
            let Outcome { bounds, sum, .. } = &outcomes[rule];
            unfinished[rule]
                && (exceeds(bounds.covered as u64)
                    || (bounds.any_row_plateau && exceeds(**sum as u64)))
        })
    }

    /// The most pixels of a pattern in the frame by the strong runs of part of its lines, tile by
    /// tile.
    fn part_bound(&self, flag: u16, scratch: &mut PartScratch<'_>) -> u64 {
        let PartScratch {
            side,
            most,
            masks,
            touched,
            ..
        } = scratch;
        let (side, width, height) = (*side, self.width, self.height);
        let (columns, rows) = (width.div_ceil(side), height.div_ceil(side));
        let in_masks = side == 16;
        if !in_masks || masks.len() != columns * rows || most.len() != columns * rows {
            masks.clear();
            most.clear();
            most.resize(columns * rows, 0);
            touched.clear();
            if in_masks {
                masks.resize(columns * rows, [0; 4]);
            }
        }
        for direction in DIRECTIONS {
            let at = direction.index();
            for line in self.found.of(direction, flag) {
                let place = self.lines[at][line.index];
                let slot = direction.slot(line.index, width, height);
                for (from, to) in line.parts(u16::MAX) {
                    if in_masks {
                        deposit_sampled_run_into_tile_masks_16(
                            masks, most, touched, at, place, slot, from, to, columns, height,
                        );
                    } else {
                        deposit_sampled_run_into_tiles(
                            most, at, place, slot, from, to, side, columns, height,
                        );
                    }
                }
            }
        }
        if in_masks {
            update_ub_from_tile_masks_16(masks, most, touched);
        }
        let bound = eval_tile_coherence_bound(most, columns, rows, side, width, height);
        if in_masks {
            clear_tile_masks_16(masks, most, touched);
        }
        bound
    }

    /// The pixels in fine strong runs, or a part of them that exceeds the limit.
    fn union(&self, flag: u16, marks: &mut Vec<u64>, exceeds: &impl Fn(u64) -> bool) -> usize {
        marks.clear();
        marks.resize((self.width * self.height).div_ceil(64), 0);
        let mut pixels = 0;
        for direction in DIRECTIONS {
            let stride = direction.stride(self.width);
            for line in self.found.of(direction, flag) {
                let place = self.lines[direction.index()][line.index];
                for (from, to) in line.parts(Run::FINE) {
                    let first = place.pixel(direction, self.width, from);
                    if direction == Direction::Rows {
                        pixels += mark_new_bit_range(marks, first, first + (to - from));
                        continue;
                    }
                    for pixel in (first..).step_by(stride).take(to - from) {
                        let (word, bit) = (pixel / 64, 1_u64 << (pixel % 64));
                        pixels += usize::from(marks[word] & bit == 0);
                        marks[word] |= bit;
                    }
                }
                if exceeds(pixels as u64) {
                    return pixels;
                }
            }
        }
        pixels
    }

    fn has_plateau_row(&self, group: usize) -> bool {
        let rows = &self.found.plateau_rows;
        let first = rows.partition_point(|&row| usize::from(row) < group * BAND_ROWS);
        rows.get(first)
            .is_some_and(|&row| usize::from(row) < (group + 1) * BAND_ROWS)
    }

    /// Looks for a row with a plateau for each rule that `asks`. What the rule with the higher dark
    /// limit does not find, the other one does not find either.
    fn row_plateaus(
        &self,
        asks: [bool; N],
        rm_q: &mut FastRowMajorQ,
        outcomes: &mut [Outcome<'_>; N],
    ) -> [bool; N] {
        let mut holds = [false; N];
        if !self.may_hold_plateau {
            return holds;
        }
        let Rules {
            critical,
            wide,
            limits,
            ..
        } = self.rules;
        if asks[wide] {
            holds[wide] = self.any_row_plateau(
                critical[wide],
                limits.dark_q,
                rm_q,
                &mut outcomes
                    .iter_mut()
                    .filter_map(|outcome| outcome.clean.as_mut())
                    .collect::<Vec<_>>(),
            );
        }
        if N == 2 && asks[1 - wide] && (holds[wide] || !asks[wide]) {
            holds[1 - wide] = self.any_row_plateau(
                critical[1 - wide],
                limits.peer_q,
                rm_q,
                &mut outcomes[1 - wide].clean.iter_mut().collect::<Vec<_>>(),
            );
        }
        holds
    }

    /// Whether a row may hold a plateau. Notes in `clean` the groups of rows before it, which hold
    /// none.
    fn any_row_plateau(
        &self,
        critical: CriticalDifference,
        dark: i16,
        rm_q: &mut FastRowMajorQ,
        clean: &mut [&mut StageCleanGroups],
    ) -> bool {
        let plane = self.view.plane_q.expect("the sift reads this plane");
        let limits = self.rules.limits;
        let columns = self.width.div_ceil(BAND_ROWS);
        let (mut line, mut rgb) = (Vec::new(), Vec::new());
        for (group, &edges) in self.most_edges.iter().enumerate() {
            if self
                .skip
                .is_some_and(|skip| skip.no_row_plateau[group] || skip.full[0][group])
            {
                continue;
            }
            if edges > 2 * LEAST_PAIRS {
                let mut blocks_ready = false;
                for row in (group * BAND_ROWS..self.height).take(BAND_ROWS) {
                    let read = self.groups[0][group] && (self.every_line || row % 2 == 0);
                    let candidate = if read {
                        let row = u16::try_from(row).expect("a row of a low plane");
                        self.found.plateau_rows.binary_search(&row).is_ok()
                    } else {
                        if let Some(ranges) = self.block_ranges
                            && !blocks_ready
                        {
                            let blocks = &ranges[group * columns..(group + 1) * columns];
                            rm_q.prequant_band_plateau(blocks, limits.change_q, dark);
                            blocks_ready = true;
                        }
                        scan_odd_plat_row_q(
                            &plane[row * self.width..(row + 1) * self.width],
                            self.block_ranges.map(|_| &rm_q.rb_q[..columns]),
                            &rm_q.rb_hot,
                            limits.change_m1_i16,
                            dark,
                        )
                    };
                    if candidate
                        && row_may_hold_plateau(
                            self.view, self.width, row, critical, &mut line, &mut rgb,
                        )
                    {
                        return true;
                    }
                }
            }
            for clean in &mut *clean {
                clean.no_row_plateau.set(group);
            }
        }
        false
    }
}

// Without AVX2 there is no sift to compare.
#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::super::{BoundLines, CleanBitset, covered_union};
    use super::*;
    use crate::pattern::Band;
    use crate::pattern::scan_fast::FastLaneLimits;
    use crate::pattern::scan_q::{ExactLuminance, Reads, SiftRule, quantize_row};
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2 as CD;
    use crate::viewing_condition::ViewingCondition;

    struct Random(u32);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            (self.0 >> 8) as usize % limit
        }

        fn of<T: Copy>(&mut self, values: &[T]) -> T {
            values[self.below(values.len())]
        }

        /// A plane with a few patches of stripes at some angle, some of them noisy.
        fn plane(&mut self, width: usize, height: usize) -> Vec<u32> {
            let ground = self.of(&[0, 40, 150, 200]) * CD;
            let mut plane = vec![ground; width * height];
            for _ in 0..=self.below(4) {
                let (across, down) = self.of(&[(0, 1), (1, 0), (1, 1), (-1, 1), (1, 3)]);
                let period = self.of(&[4, 6, 8, 11, 16, 40]);
                let dark = self.of(&[0, 40, 130, 159, 165, 190]) * CD;
                let light = dark + self.of(&[19, 20, 21, 60]) * CD;
                let noise = self.of(&[1, 1, 300, 12 * CD]) as usize;
                let (left, top) = (self.below(width), self.below(height));
                let (right, bottom) = (left + 8 + self.below(width), top + 1 + self.below(height));
                for row in top..bottom.min(height) {
                    for column in left..right.min(width) {
                        let [x, y] = [column, row].map(|at| i32::try_from(at).unwrap());
                        let phase = (across * x + down * y).rem_euclid(period);
                        let level = if phase * 2 < period { light } else { dark };
                        let noise = u32::try_from(self.below(noise)).unwrap();
                        // The plane of 16 bits ends below 255 cd/m2.
                        plane[row * width + column] = (level + noise).min(254 * CD);
                    }
                }
            }
            plane
        }
    }

    fn block_ranges(plane: &[u32], width: usize, height: usize) -> Vec<(u32, u32)> {
        let columns = width.div_ceil(BAND_ROWS);
        let mut ranges = vec![(u32::MAX, 0); columns * height.div_ceil(BAND_ROWS)];
        for (at, &level) in plane.iter().enumerate() {
            let (row, column) = (at / width, at % width);
            let (low, high) = &mut ranges[row / BAND_ROWS * columns + column / BAND_ROWS];
            (*low, *high) = ((*low).min(level), (*high).max(level));
        }
        ranges
    }

    fn rule(darker_state_below_cd_m2: Option<u32>) -> CriticalDifference {
        CriticalDifference {
            least_change_cd_m2: 20,
            darker_state_below_cd_m2,
            bright_state_contrast: None,
        }
    }

    type Found<const N: usize> = (
        [(CoveredBounds, bool); N],
        [Option<StageCleanGroups>; N],
        bool,
        bool,
    );

    /// A search, whether part of the lines was too little, and whether the lists of edges are
    /// filled. Without `quantized`, the search reads lists instead of a sift.
    #[expect(clippy::too_many_arguments, reason = "the arguments of a search")]
    fn search<const N: usize>(
        plane: &[u32],
        quantized: Option<&[i16]>,
        width: usize,
        rules: [CriticalDifference; N],
        band: &Band,
        least: u8,
        ranges: Option<&[(u32, u32)]>,
        (part_first, needs_empty_proof): (bool, bool),
        skip: Option<&GroupSkipMasks>,
        limit: u64,
    ) -> Found<N> {
        let mut lines = None;
        let (results, clean) = covered_union(
            PlaneView {
                oracle: ExactLuminance::Plane(plane),
                plane_q: quantized,
            },
            width,
            rules,
            rules[0].disagreement_cutoff(rules[N - 1]),
            band,
            least,
            ranges,
            needs_empty_proof,
            part_first,
            skip,
            &mut lines,
            &mut [Vec::new(), Vec::new()],
            &mut [EdgeCache::default(), EdgeCache::default()],
            &|pixels| pixels > limit,
        );
        let lines: BoundLines = lines.unwrap();
        let filled = lines.rm_q.valid_plane_ptr != 0;
        (results, clean, lines.part_was_too_little, filled)
    }

    fn is_set(words: &[u64], at: usize) -> bool {
        words[at / 64] >> (at % 64) & 1 != 0
    }

    /// The groups that a search notes as clean have no strong run of the rule, and no row of them
    /// that may hold a plateau. `strong` has a flag for each group of each direction.
    fn check_clean(
        clean: &StageCleanGroups,
        strong: &[Vec<bool>; 4],
        plateau: &[bool],
        label: &str,
    ) {
        for (at, strong) in strong.iter().enumerate() {
            for (group, &strong) in strong.iter().enumerate() {
                let clean = is_set(clean.full[at].as_words(), group);
                assert!(!(clean && strong), "{label}: direction {at} group {group}");
                assert!(!(clean && at == 0 && plateau[group]), "{label}: {group}");
            }
        }
        for (group, &plateau) in plateau.iter().enumerate() {
            let clean = is_set(clean.no_row_plateau.as_words(), group);
            assert!(!(clean && plateau), "{label}: rows of group {group}");
        }
    }

    /// The exact result of a search agrees with another result of the same plane, which may be a
    /// bound from the ranges of the blocks. Both are within the limit.
    fn check_exact(exact: &CoveredBounds, other: &CoveredBounds, label: &str) {
        if other.skipped_candidates {
            assert!(exact.covered <= other.covered, "{label}");
        } else {
            assert_eq!(exact.covered, other.covered, "{label}");
            if exact.covered > 0 {
                assert_eq!(exact.any_row_plateau, other.any_row_plateau, "{label}");
            }
        }
    }

    /// A search that sifts the lines decides as one that reads lists of edges.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one comparison for random planes of all kinds"
    )]
    fn a_search_with_a_sift_finds_what_lists_of_edges_show() {
        if crate::simd::avx2().is_none() {
            return;
        }
        let mut random = Random(0x2545_F491);
        let (mut within, mut beyond, mut nothing, mut plateaus) = (0, 0, 0, 0);
        let (mut enough, mut known_before) = (0, 0);
        for picture in 0..300 {
            let (width, height) = (64 + random.below(260), 32 + random.below(200));
            let [across, down] = [width, height].map(|side| u32::try_from(side).unwrap());
            let band = Band::new(ViewingCondition::Default, across, down);
            let plane = random.plane(width, height);
            let mut quantized = vec![0; plane.len()];
            quantize_row(&plane, &mut quantized);
            let quantized = Some(quantized.as_slice());
            let ranges = block_ranges(&plane, width, height);
            let ranges = (picture % 5 != 0).then_some(ranges.as_slice());
            let least = random.of(&[2, 5, 6]);
            let limit = (width * height / random.of(&[2, 2, 3, 4, 8, 20, 100])) as u64;
            let critical = random.of(&[
                [rule(Some(160)), rule(None)],
                [rule(None), rule(Some(160))],
                [rule(Some(160)), rule(Some(160))],
            ]);
            let label = format!("picture {picture}, {width} x {height}, least {least}");

            let way = (false, picture % 3 == 0);
            let lists = search(
                &plane, None, width, critical, &band, least, ranges, way, None, limit,
            );
            let sifted = search(
                &plane, quantized, width, critical, &band, least, ranges, way, None, limit,
            );
            let mut over = false;
            for (index, ((new, new_sum), (old, _))) in sifted.0.iter().zip(&lists.0).enumerate() {
                let exceeds = new.covered as u64 > limit;
                assert_eq!(exceeds, old.covered as u64 > limit, "{label}, {index}");
                over |= exceeds || (*new_sum && new.any_row_plateau);
                assert!(new.unsampled_exact, "{label}, {index}");
                if exceeds {
                    beyond += 1;
                } else if !old.skipped_candidates && !new.skipped_candidates {
                    assert_eq!(new.covered, old.covered, "{label}, {index}");
                    nothing += usize::from(new.covered == 0);
                    within += usize::from(new.covered > 0);
                    plateaus += usize::from(new.any_row_plateau);
                    // Nobody asks for plateaus where no run covers anything.
                    if new.covered > 0 {
                        assert_eq!(new.any_row_plateau, old.any_row_plateau, "{label}, {index}");
                        assert_eq!(new.active_rows, old.active_rows, "{label}, {index}");
                        assert_eq!(new.active_cols, old.active_cols, "{label}, {index}");
                    }
                }
            }
            if over {
                assert!(sifted.3, "{label}: the map needs the lists");
            }

            // What the lines hold, from a sift of all of them.
            let counts = StageCleanGroups::group_counts(width, height);
            let all = counts.map(|count| vec![true; count]);
            let limits = FastLaneLimits::new(20 * CD, u32::MAX, 160 * CD - 1);
            let limits = FastLaneLimitsQ::try_new(limits, width, height, true).unwrap();
            let view = PlaneView {
                oracle: ExactLuminance::Plane(&plane),
                plane_q: quantized,
            };
            let sift = SiftRule::new(view, width, height, limits, true, &band, least).unwrap();
            let mut scratch = FastRowMajorQ::default();
            let groups = all.each_ref().map(Vec::as_slice);
            let mut found = StrongLines::default();
            found.add(scratch.sift(&sift, Reads::EveryLine, groups), width, height);
            let truth = critical.map(|critical| {
                let flag = if critical.darker_state_below_cd_m2.is_none() {
                    Run::WIDE
                } else {
                    Run::NARROW
                };
                let mut strong = counts.map(|count| vec![false; count]);
                for direction in DIRECTIONS {
                    for line in found.of(direction, flag) {
                        strong[direction.index()][line.index / BAND_ROWS] = true;
                    }
                }
                let mut plateau = vec![false; counts[0]];
                for row in 0..height {
                    let (mut line, mut rgb) = (Vec::new(), Vec::new());
                    plateau[row / BAND_ROWS] |=
                        row_may_hold_plateau(view, width, row, critical, &mut line, &mut rgb);
                }
                (strong, plateau)
            });

            let part_lists = search(
                &plane,
                None,
                width,
                critical,
                &band,
                least,
                ranges,
                (true, true),
                None,
                limit,
            );
            let part = search(
                &plane,
                quantized,
                width,
                critical,
                &band,
                least,
                ranges,
                (true, true),
                None,
                limit,
            );
            // Without the ranges of the blocks, a search of lists reads every line at once.
            let both_read_part = ranges.is_some();
            assert!(
                !part.2 || part_lists.2 || !both_read_part,
                "{label}: part of the lines is enough"
            );
            enough += usize::from(!part.2);
            for (index, ((new, _), (old, _))) in part.0.iter().zip(&part_lists.0).enumerate() {
                if part.2 == part_lists.2 && both_read_part {
                    let beyond = [new, old].map(|result| result.covered as u64 > limit);
                    assert_eq!(beyond[0], beyond[1], "{label}, {index}");
                }
                if both_read_part && old.covered == 0 && !old.skipped_candidates {
                    assert_eq!(new.covered, 0, "{label}, {index}");
                }
                if part.2 && !new.skipped_candidates && new.covered as u64 <= limit {
                    check_exact(new, &sifted.0[index].0, &label);
                }
                if !part.2 && !part_lists.2 && both_read_part && new.covered > 0 {
                    assert_eq!(new.any_row_plateau, old.any_row_plateau, "{label}, {index}");
                }
            }
            for found in [&sifted, &part] {
                for (clean, (strong, plateau)) in found.1.iter().zip(&truth) {
                    if let Some(clean) = clean {
                        check_clean(clean, strong, plateau, &label);
                    }
                }
            }

            // Nothing is lost when what the two searches noted of the groups is known before.
            let ([Some(one), Some(other)], [Some(part_one), Some(part_other)]) =
                (&sifted.1, &part.1)
            else {
                continue;
            };
            let both = |one: &[u64], other: &[u64], count: usize| -> Vec<bool> {
                (0..count)
                    .map(|at| is_set(one, at) && is_set(other, at))
                    .collect()
            };
            let known = |clean: [&[CleanBitset; 4]; 2]| -> [Vec<bool>; 4] {
                std::array::from_fn(|at| {
                    both(clean[0][at].as_words(), clean[1][at].as_words(), counts[at])
                })
            };
            let pixels = |clean: &StageCleanGroups| {
                let mut pixels = counts.map(|count| vec![None; count]);
                for (at, pixels) in pixels.iter_mut().enumerate() {
                    for (group, pixels) in pixels.iter_mut().enumerate() {
                        *pixels = is_set(clean.sampled[at].as_words(), group).then_some(0);
                    }
                }
                for &(at, group, strong) in &clean.sampled_spx {
                    pixels[usize::from(at)][usize::from(group)] = Some(strong);
                }
                // As if some groups had changed since.
                for pixels in pixels
                    .iter_mut()
                    .flat_map(|pixels| pixels.iter_mut().step_by(3))
                {
                    *pixels = None;
                }
                pixels
            };
            let skips = [
                GroupSkipMasks {
                    full: known([&one.full, &other.full]),
                    sampled: known([&one.full, &other.full]),
                    sampled_spx: Vec::new(),
                    no_row_plateau: both(
                        one.no_row_plateau.as_words(),
                        other.no_row_plateau.as_words(),
                        counts[0],
                    ),
                },
                GroupSkipMasks {
                    full: counts.map(|count| vec![false; count]),
                    sampled: known([&part_one.sampled, &part_other.sampled]),
                    sampled_spx: vec![pixels(part_one), pixels(part_other)],
                    no_row_plateau: vec![false; counts[0]],
                },
            ];
            for (skip, part_first) in skips.iter().flat_map(|skip| [(skip, false), (skip, true)]) {
                let again = search(
                    &plane,
                    quantized,
                    width,
                    critical,
                    &band,
                    least,
                    ranges,
                    (part_first, part_first),
                    Some(skip),
                    limit,
                );
                if part_first && !again.2 {
                    continue;
                }
                known_before += usize::from(part_first);
                for ((new, _), (old, _)) in again.0.iter().zip(&sifted.0) {
                    let exceeds = old.covered as u64 > limit;
                    assert_eq!(new.covered as u64 > limit, exceeds, "{label}");
                    if !exceeds && !new.skipped_candidates {
                        check_exact(new, old, &label);
                    }
                }
            }
        }
        let counts = [within, beyond, nothing, plateaus, enough, known_before];
        assert!(counts.iter().all(|&count| count > 30), "{counts:?}");
    }
}
