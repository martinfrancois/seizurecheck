//! Finds the strong runs of a plane without keeping the edges.
//!
//! The lines of a direction lie in groups of 16, which the [`kernel`] reads in lock-step. It
//! settles the exact place of each edge when its stripe has ended, looks for regular runs on these
//! places and hands out the strong ones. A line without a strong run leaves nothing behind.
//!
//! The plane is read a strip of rows at a time: first the rows of the strip, 16 of them turned so
//! that a step holds one sample of each, then its columns and its diagonals, while the strip is
//! still in the near caches.
//!
//! Under two dark limits a group is read under the lower one. Only from the strip on in which that
//! limit holds up an edge is it read again under the higher one: until then both see the same
//! edges.
//!
mod kernel;

use core::ops::Range;

use fearless_simd::Avx2;

use self::kernel::{
    COLUMNS, Course as Samples, DIAGONALS, Group, Lanes16, MORE_DIAGONALS, NEIGHBOURS, NO_GROUP,
    Rule, SHIFT, STRIP, Steps, Strong, THIRDS, WINDOW, line_of,
};
use super::runs::{Reads, Run, Sifted};
use super::{FastLaneLimitsQ, FastRowMajorQ, PlaneView};
use crate::bands::BAND_ROWS;
use crate::pattern::Band;
use crate::pattern::scan::{ChainLimits, DIRECTIONS, Direction};
use crate::simd;

/// The most samples of a row that the groups of a window of diagonals need.
const SIDE: usize = WINDOW[MORE_DIAGONALS];

/// The narrowest plane that holds the window of every kind of group.
const NARROWEST: usize = 64;

/// The longest line, and the longest period that a band may allow. Eight times a period has to fit
/// into 16 bits.
const LONGEST: usize = i16::MAX as usize / 8;

/// A plane that the sift can read, and what it looks for there.
#[derive(Clone, Copy)]
pub(in crate::pattern) struct SiftRule<'a> {
    avx2: Avx2,
    plane: &'a [i16],
    view: PlaneView<'a>,
    width: usize,
    height: usize,
    limits: FastLaneLimitsQ,
    /// Whether the lines are also read under the narrower dark limit.
    has_peer: bool,
    /// Along a row or a column, and along a diagonal.
    chain: [ChainLimits; 2],
    finest: u64,
    /// The fewest pairs of a strong run.
    least: u8,
}

impl<'a> SiftRule<'a> {
    /// `None` where the lines have to be scanned in full. `least` is the fewest pairs of a strong
    /// run.
    pub(in crate::pattern) fn new(
        view: PlaneView<'a>,
        width: usize,
        height: usize,
        limits: FastLaneLimitsQ,
        has_peer: bool,
        band: &Band,
        least: u8,
    ) -> Option<Self> {
        let avx2 = simd::avx2()?;
        let plane = view.plane_q?.get(..width * height)?;
        let chain = [Direction::Rows, Direction::DownRight]
            .map(|direction| ChainLimits::new(direction, band));
        let fits = width >= NARROWEST
            && width.max(height) <= LONGEST
            && height >= 2
            && chain.iter().all(|limits| limits.longest <= LONGEST);
        fits.then_some(Self {
            avx2,
            plane,
            view,
            width,
            height,
            limits,
            has_peer,
            chain,
            finest: band.finest,
            least,
        })
    }

    /// What the kernel looks for along a direction: under the lower dark limit and the higher one
    /// if there are two, else under the only one.
    fn rules(&self, direction: Direction) -> (Rule, Option<Rule>) {
        let chain = self.chain[usize::from(direction.index() > 1)];
        let rule = |dark| Rule {
            change: self.limits.change_m1_i16 + 1,
            exact_change: self.limits.raw.change.cast_unsigned(),
            dark,
            longest: i16::try_from(chain.longest).expect("a short period"),
            least: self.least,
            step: chain.step,
            coarsest: chain.coarsest,
            finest: self.finest,
        };
        let wide = rule(self.limits.dark_q);
        if self.has_peer {
            (rule(self.limits.peer_q), Some(wide))
        } else {
            (wide, None)
        }
    }
}

/// Where a line lies in the plane.
#[derive(Clone, Copy)]
struct Course {
    /// The place of its first sample: the row, or the column if the line is a row.
    first_place: usize,
    first_pixel: usize,
    stride: usize,
    length: usize,
}

impl Course {
    fn of(direction: Direction, slot: usize, width: usize, height: usize) -> Self {
        let (first_place, length, column) = match direction {
            Direction::Rows => (0, width, slot * width),
            Direction::Columns => (0, height, slot),
            Direction::DownRight => {
                let from = (height - 1).saturating_sub(slot);
                let to = height.min(width + height - 1 - slot);
                (from, to - from, slot + from - (height - 1))
            }
            Direction::DownLeft => {
                let from = (slot + 1).saturating_sub(width);
                (from, height.min(slot + 1) - from, slot - from)
            }
        };
        let row = if direction == Direction::Rows {
            0
        } else {
            first_place
        };
        Self {
            first_place,
            first_pixel: row * width + column,
            stride: direction.stride(width),
            length,
        }
    }
}

/// The lines of a group's lanes.
#[derive(Clone, Debug)]
struct Lanes {
    /// The slots of the lines.
    slots: [usize; 16],
    /// The first place of each line and the one past its last, both with [`SHIFT`] added.
    start: Lanes16,
    end: Lanes16,
    /// Where the sample at the place 0 less [`SHIFT`] would lie, and the first sample.
    base: [usize; 16],
    first: [usize; 16],
    /// The samples from one place of a line to the next.
    stride: usize,
    /// The first place of them all, and the one past the last.
    from: usize,
    to: usize,
    /// One bit for each lane with a line.
    used: u16,
}

impl Lanes {
    /// The lanes whose line `slot` is one of `slots`, which end with the last line of the direction.
    fn new(
        direction: Direction,
        slot: impl Fn(usize) -> usize,
        slots: Range<usize>,
        (width, height): (usize, usize),
    ) -> Self {
        let mut lanes = Self {
            slots: core::array::from_fn(slot),
            start: [SHIFT; 16],
            end: [SHIFT; 16],
            base: [0; 16],
            first: [0; 16],
            stride: direction.stride(width),
            from: usize::MAX,
            to: 0,
            used: 0,
        };
        let place = |at: usize| i16::try_from(at).expect("a place of a short line") + SHIFT;
        for lane in 0..16 {
            let used = slots.contains(&lanes.slots[lane]);
            // A lane without a line of its own still reads samples. Of rows they are those of the
            // group's first row. Of columns they are those of a column of the window before. Of
            // diagonals they are all the same, so such a lane never has an edge.
            let line = match direction {
                Direction::Rows if !used => lanes.slots[0],
                _ => lanes.slots[lane],
            };
            if line >= slots.end {
                continue;
            }
            let course = Course::of(direction, line, width, height);
            let (from, to) = (course.first_place, course.first_place + course.length);
            (lanes.start[lane], lanes.end[lane]) = (place(from), place(to));
            lanes.first[lane] = course.first_pixel;
            let shifted = usize::from(lanes.start[lane].cast_unsigned());
            lanes.base[lane] = course.first_pixel.wrapping_sub(shifted * lanes.stride);
            if used {
                (lanes.from, lanes.to) = (lanes.from.min(from), lanes.to.max(to));
                lanes.used |= 1 << lane;
            }
        }
        lanes
    }
}

/// The first line of the window that should start at `line`. The last window of columns may start
/// further left, so that it lies in the plane, and shares some columns with its neighbour.
fn first_line(direction: Direction, kind: usize, line: usize, width: usize) -> usize {
    let last = match direction {
        Direction::Columns => width - WINDOW[kind],
        _ => line,
    };
    // Such a window holds every second column: the even ones if it starts at one, else the odd
    // ones.
    let other = kind == COLUMNS && last % 2 != line % 2;
    line.min(last - usize::from(other))
}

/// The place of a diagonal down and to the right among the lines of its direction, which count from
/// the top left corner to the right and then down the left side.
const fn down_right_line(slot: usize, width: usize, height: usize) -> usize {
    if slot + 1 >= height {
        slot + 1 - height
    } else {
        width + height - 2 - slot
    }
}

/// What the groups of one call share.
struct Call<'a> {
    rule: &'a SiftRule<'a>,
    /// Along a row or a column, and along a diagonal.
    rules: [(Rule, Option<Rule>); 2],
    strong: &'a mut Vec<Strong>,
    found: &'a mut Sifted,
}

/// Gives the runs that the kernel has handed out their lines and the dark limits `flags`.
fn tag(runs: &mut Vec<Run>, strong: &mut Vec<Strong>, lanes: &Lanes, active: u16, flags: u16) {
    for strong in strong.drain(..) {
        let lane = usize::from(strong.lane);
        if active >> lane & 1 == 0 {
            continue;
        }
        let along = |place: i16| (place - lanes.start[lane]).cast_unsigned();
        runs.push(Run {
            slot: short(lanes.slots[lane]),
            from: along(strong.from),
            to: along(strong.to),
            flags: flags | if strong.fine { Run::FINE } else { 0 },
        });
    }
}

/// The groups of one direction.
struct Groups {
    direction: Direction,
    /// The kinds of the groups that read the same window of lines, and how many lines it has.
    kinds: &'static [usize],
    wide: usize,
    /// How far behind the start of its window the first row or column of a group lies.
    ahead: usize,
    lanes: Vec<Lanes>,
    /// The lanes of each group whose lines are to be read, as in [`Lanes::used`].
    active: Vec<u16>,
    /// The state under the first rule.
    first: Vec<Group>,
    /// The state under the second rule, once the two rules may see different edges.
    second: Vec<Group>,
    apart: Vec<bool>,
}

impl Groups {
    /// The groups of a direction for the lines that `reads` names.
    fn new(direction: Direction, reads: Reads, width: usize, height: usize) -> Self {
        let (kinds, wide): (&[usize], _) = match (reads, direction) {
            (Reads::EveryLine, _) => (&[NEIGHBOURS], 16),
            (_, Direction::Rows) => (&[NEIGHBOURS], 32),
            (_, Direction::Columns) => (&[COLUMNS], 32),
            (Reads::Sampled, _) => (&[DIAGONALS, MORE_DIAGONALS], 48),
            (Reads::Rest, _) => (&[THIRDS], 48),
        };
        // The odd rows and columns.
        let straight = matches!(direction, Direction::Rows | Direction::Columns);
        let ahead = usize::from(reads == Reads::Rest && straight);
        let count = match direction {
            Direction::Rows => height,
            Direction::Columns => width,
            _ => width + height - 1,
        };
        let mut lanes = Vec::new();
        for window in 0..count.div_ceil(wide) {
            let first = first_line(direction, kinds[0], window * wide + ahead, width);
            lanes.extend(kinds.iter().map(|&kind| {
                let slot = |lane| match direction {
                    Direction::Rows => first + lane * (wide / 16),
                    _ => first + line_of(kind, lane),
                };
                Lanes::new(direction, slot, window * wide..count, (width, height))
            }));
        }
        let groups = lanes.len();
        Self {
            direction,
            kinds,
            wide,
            ahead,
            lanes,
            active: vec![0; groups],
            first: vec![NO_GROUP; groups],
            second: vec![NO_GROUP; groups],
            apart: vec![false; groups],
        }
    }

    /// Marks the lanes whose lines `is_read` tells to read. Returns whether there are any.
    fn activate(&mut self, is_read: impl Fn(usize) -> bool) -> bool {
        let mut any = 0;
        for (active, lanes) in self.active.iter_mut().zip(&self.lanes) {
            *active = 0;
            for (lane, &slot) in lanes.slots.iter().enumerate() {
                let line = lanes.used & 1 << lane;
                if line != 0 && is_read(slot) {
                    *active |= line;
                }
            }
            any |= *active;
        }
        any != 0
    }

    /// Reads a strip of a group, whose lines begin there if none has begun before.
    fn read(&mut self, call: &mut Call<'_>, group: usize, samples: &[i16], steps: Steps) {
        let SiftRule {
            avx2, plane, view, ..
        } = *call.rule;
        let kind = self.kinds[group % self.kinds.len()];
        let (lanes, active) = (&self.lanes[group], self.active[group]);
        let runs = &mut call.found.runs[self.direction.index()];
        let strong = &mut *call.strong;
        let sign = self.direction == Direction::Rows;
        let course = Samples {
            plane,
            view,
            base: &lanes.base,
            first: &lanes.first,
            start: &lanes.start,
            end: &lanes.end,
            stride: lanes.stride,
        };
        let (first, second) = call.rules[usize::from(self.direction.index() > 1)];
        if lanes.from >= steps.place {
            kernel::begin(&mut self.first[group], &lanes.start);
            self.apart[group] = false;
        }
        let read = |state: &mut Group, rule: Rule, strong: &mut Vec<Strong>| {
            kernel::read_kind(
                kind, avx2, state, samples, steps, rule, sign, course, strong,
            )
        };
        let Some(second) = second else {
            read(&mut self.first[group], first, strong);
            return tag(runs, strong, lanes, active, Run::WIDE);
        };
        if !self.apart[group] {
            self.second[group] = self.first[group];
        }
        let held = read(&mut self.first[group], first, strong);
        // Until the lower dark limit holds an edge up, the two rules see the same edges.
        let both = Run::WIDE | Run::NARROW;
        tag(
            runs,
            strong,
            lanes,
            active,
            if held { Run::NARROW } else { both },
        );
        if held {
            read(&mut self.second[group], second, strong);
            tag(runs, strong, lanes, active, Run::WIDE);
            self.apart[group] = true;
        }
    }

    /// Ends the lines of a group.
    fn end(&mut self, call: &mut Call<'_>, group: usize) {
        let SiftRule {
            avx2, plane, view, ..
        } = *call.rule;
        let (lanes, active) = (&self.lanes[group], self.active[group]);
        let found = &mut *call.found;
        let runs = &mut found.runs[self.direction.index()];
        let strong = &mut *call.strong;
        let course = Samples {
            plane,
            view,
            base: &lanes.base,
            first: &lanes.first,
            start: &lanes.start,
            end: &lanes.end,
            stride: lanes.stride,
        };
        let (first, second) = call.rules[usize::from(self.direction.index() > 1)];
        let apart = self.apart[group];
        let mut signs = kernel::finish(
            avx2,
            &mut self.first[group],
            &lanes.end,
            first,
            course,
            strong,
        );
        let flags = match second {
            None => Run::WIDE,
            Some(_) if apart => Run::NARROW,
            Some(_) => Run::WIDE | Run::NARROW,
        };
        tag(runs, strong, lanes, active, flags);
        if let Some(second) = second.filter(|_| apart) {
            // The sign of a plateau is that of the higher dark limit.
            let state = &mut self.second[group];
            signs = kernel::finish(avx2, state, &lanes.end, second, course, strong);
            tag(runs, strong, lanes, active, Run::WIDE);
        }
        if self.direction == Direction::Rows {
            let rows =
                (0..16).filter(|lane| active >> lane & 1 != 0 && signs >> (2 * lane) & 1 != 0);
            found
                .plateau_rows
                .extend(rows.map(|lane| short(lanes.slots[lane])));
        }
    }

    /// Reads the rows of the groups that begin in the strip `strip` of rows, from their first
    /// sample to their last. `turned` holds the step before a strip of a row, and its steps.
    fn read_rows(&mut self, call: &mut Call<'_>, strip: Range<usize>, turned: &mut [Lanes16]) {
        let SiftRule {
            avx2, plane, width, ..
        } = *call.rule;
        for group in 0..self.lanes.len() {
            let lanes = &self.lanes[group];
            if self.active[group] == 0 || !strip.contains(&lanes.slots[0]) {
                continue;
            }
            let rows = lanes.first;
            for x in (0..width).step_by(STRIP) {
                let count = STRIP.min(width - x);
                // The last step of the strip before. The first step of a row has no edge.
                turned[0] = turned[STRIP];
                for block in (0..count).step_by(16) {
                    // The last block of a row may be short: then the 16 samples that end the row
                    // are turned.
                    let from = (x + block).min(width - 16);
                    let skipped = x + block - from;
                    let chunks: [&[i16; 16]; 16] = core::array::from_fn(|lane| {
                        let row = &plane[rows[lane] + from..];
                        row.first_chunk().expect("16 samples of a row")
                    });
                    let mut steps = [[0; 16]; 16];
                    kernel::turn(avx2, chunks, &mut steps);
                    let taken = (16 - skipped).min(count - block);
                    turned[1 + block..1 + block + taken]
                        .copy_from_slice(&steps[skipped..skipped + taken]);
                }
                let steps = Steps {
                    from: 16,
                    step: 16,
                    count,
                    place: x,
                };
                self.read(call, group, turned.as_flattened(), steps);
            }
            self.end(call, group);
        }
    }

    /// Reads the strip from row `y` on of the columns or of the diagonals of one direction, and
    /// ends the groups that are over.
    fn read_strip(
        &mut self,
        call: &mut Call<'_>,
        y: usize,
        (ends, side): (&[Vec<i16>; 2], &mut [i16]),
    ) {
        let rule = call.rule;
        let count = STRIP.min(rule.height - y);
        let direction = self.direction;
        let mut slanted = Slanted {
            direction,
            ends,
            side,
        };
        let kinds = self.kinds.len();
        for window in 0..self.lanes.len() / kinds {
            let of_window = window * kinds..(window + 1) * kinds;
            let runs = |groups: &Self, group: usize| {
                let lanes = &groups.lanes[group];
                groups.active[group] != 0 && lanes.from < y + count && y < lanes.to
            };
            if !of_window.clone().any(|group| runs(self, group)) {
                continue;
            }
            let first = window * self.wide;
            let (samples, steps) = if direction == Direction::Columns {
                let line = first + self.ahead;
                let column = first_line(direction, self.kinds[0], line, rule.width);
                let steps = Steps {
                    from: y * rule.width + column,
                    step: rule.width,
                    count,
                    place: y,
                };
                (rule.plane, steps)
            } else {
                let wide = WINDOW[self.kinds[kinds - 1]];
                slanted.samples(rule, (first, wide), y, count)
            };
            for group in of_window {
                if runs(self, group) {
                    self.read(call, group, samples, steps);
                    if self.lanes[group].to <= y + count {
                        self.end(call, group);
                    }
                }
            }
        }
    }
}

/// Notes the first and the last sample of every diagonal.
fn note_ends(rule: &SiftRule<'_>, direction: Direction, [heads, tails]: &mut [Vec<i16>; 2]) {
    let (width, height) = (rule.width, rule.height);
    for ends in [&mut *heads, &mut *tails] {
        ends.resize(width + height - 1 + 2 * SIDE, 0);
    }
    for slot in 0..width + height - 1 {
        let course = Course::of(direction, slot, width, height);
        let last = course.first_pixel + (course.length - 1) * course.stride;
        (heads[slot], tails[slot]) = (rule.plane[course.first_pixel], rule.plane[last]);
    }
}

/// The windows of the diagonals of one direction.
struct Slanted<'a> {
    direction: Direction,
    /// The first and the last sample of every diagonal, in the order of their slots. A lane holds
    /// them where its line hasn't begun or is over.
    ends: &'a [Vec<i16>; 2],
    /// The windows of one strip, where they reach past the sides of the plane.
    side: &'a mut [i16],
}

impl Slanted<'_> {
    /// The `wide` samples in each row from the diagonal `slot` on, for the strip from row `y` on
    /// and for the row before it. They come from the plane, or from a copy where the window
    /// reaches past its sides.
    fn samples<'s>(
        &'s mut self,
        rule: &SiftRule<'s>,
        (slot, wide): (usize, usize),
        y: usize,
        count: usize,
    ) -> (&'s [i16], Steps) {
        let (width, height) = (rule.width, rule.height);
        let to_left = self.direction == Direction::DownLeft;
        // The column of the window's first sample in a row, plus the height.
        let column = |row: usize| {
            if to_left {
                slot + height - row
            } else {
                slot + 1 + row
            }
        };
        // An edge step looks at the sample before.
        let above = usize::from(y > 0);
        let (first, last) = (column(y - above), column(y + count - 1));
        let inside = first.min(last) >= height && first.max(last) + wide <= height + width;
        if inside {
            let steps = Steps {
                from: y * width + column(y) - height,
                step: self.direction.stride(width),
                count,
                place: y,
            };
            return (rule.plane, steps);
        }
        let [heads, tails] = self.ends;
        let (on_left, on_right) = if to_left {
            (tails, heads)
        } else {
            (heads, tails)
        };
        for (row, window) in (y - above..y + count).zip(self.side.chunks_exact_mut(wide)) {
            let column = column(row);
            // The samples that lie left of the plane, and those before its right side.
            let before = height.saturating_sub(column).min(wide);
            let within = (height + width).saturating_sub(column).min(wide);
            window[..before].copy_from_slice(&on_left[slot..][..before]);
            if before < within {
                let from = row * width + column + before - height;
                window[before..within].copy_from_slice(&rule.plane[from..][..within - before]);
            }
            window[within..].copy_from_slice(&on_right[slot..][within..wide]);
        }
        let steps = Steps {
            from: above * wide,
            step: wide,
            count,
            place: y,
        };
        (self.side, steps)
    }
}

/// The groups of the four directions for planes of one size.
struct Layout {
    size: (usize, usize),
    groups: [Groups; 4],
}

/// The scratch of the sift.
#[derive(Default)]
pub(super) struct Sift {
    found: Sifted,
    /// For each of [`Reads`].
    layouts: [Option<Layout>; 3],
    /// The first and the last sample of every diagonal, down and to the right and down and to the
    /// left.
    ends: [[Vec<i16>; 2]; 2],
    side: Vec<i16>,
    /// The step before a strip of a row, and the steps of the strip.
    turned: Vec<Lanes16>,
    strong: Vec<Strong>,
}

impl core::fmt::Debug for Sift {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("Sift")
    }
}

impl Sift {
    /// Finds the strong runs of the lines that `reads` names.
    fn read(&mut self, rule: &SiftRule<'_>, reads: Reads, active: [&[bool]; 4]) {
        let (width, height) = (rule.width, rule.height);
        let layout = &mut self.layouts[reads as usize];
        layout.take_if(|layout| layout.size != (width, height));
        let layout = layout.get_or_insert_with(|| Layout {
            size: (width, height),
            groups: DIRECTIONS.map(|direction| Groups::new(direction, reads, width, height)),
        });
        self.side.resize(SIDE * (1 + STRIP), 0);
        self.turned.resize(STRIP + 1, [0; 16]);
        let mut does = [false; 4];
        for (index, groups) in layout.groups.iter_mut().enumerate() {
            let to_right = groups.direction == Direction::DownRight;
            does[index] = groups.activate(|slot| {
                let line = if to_right {
                    down_right_line(slot, width, height)
                } else {
                    slot
                };
                active[index][line / BAND_ROWS]
            });
            if does[index] && index >= 2 {
                note_ends(rule, groups.direction, &mut self.ends[index - 2]);
            }
        }
        let mut call = Call {
            rule,
            rules: [Direction::Rows, Direction::DownRight].map(|direction| rule.rules(direction)),
            strong: &mut self.strong,
            found: &mut self.found,
        };
        let [rows, others @ ..] = &mut layout.groups;
        for y in (0..height).step_by(STRIP) {
            if does[0] {
                let strip = y..y + STRIP.min(height - y);
                rows.read_rows(&mut call, strip, &mut self.turned);
            }
            for (index, groups) in others.iter_mut().enumerate() {
                if does[index + 1] {
                    let ends = &self.ends[index.saturating_sub(1)];
                    groups.read_strip(&mut call, y, (ends, &mut self.side[..]));
                }
            }
        }
    }
}

impl FastRowMajorQ {
    /// Finds the strong runs of the lines that `reads` names, and the rows among them that may hold
    /// a plateau. `active` tells by [`Direction::index`] which groups of 16 lines are read. The
    /// lists of edges keep what they hold.
    pub(in crate::pattern) fn sift(
        &mut self,
        rule: &SiftRule<'_>,
        reads: Reads,
        active: [&[bool]; 4],
    ) -> &Sifted {
        let sift = &mut **self.sift.get_or_insert_default();
        sift.found.clear();
        sift.read(rule, reads, active);
        &sift.found
    }
}

fn short(slot: usize) -> u16 {
    u16::try_from(slot).expect("a line of a low plane")
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::*;
    use crate::pattern::scan::lines;
    use crate::pattern::scan_fast::FastLaneLimits;
    use crate::pattern::scan_fast::tests::soft_lines;
    use crate::pattern::scan_q::{
        ExactLuminance, FullPass, SampledPass, finalize_row_plateau_cand_q,
        probe_and_collect_strong_pixels_q, quantize_row, scan_all4_q,
    };
    use crate::photometry::LUMINANCE_UNITS_PER_CD_M2 as CD;
    use crate::viewing_condition::ViewingCondition;

    impl Reads {
        /// Whether the line at a [slot](Direction::slot) is one of them.
        const fn holds(self, direction: Direction, slot: usize) -> bool {
            let sampled = match direction {
                Direction::Rows | Direction::Columns => slot.is_multiple_of(2),
                Direction::DownRight | Direction::DownLeft => slot % 3 != 2,
            };
            match self {
                Self::EveryLine => true,
                Self::Sampled => sampled,
                Self::Rest => !sampled,
            }
        }
    }

    struct Random(u32);

    impl Random {
        fn below(&mut self, limit: u32) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            (self.0 >> 8) % limit
        }

        fn of<T: Copy>(&mut self, values: &[T]) -> T {
            values[self.below(u32::try_from(values.len()).unwrap()) as usize]
        }

        /// Stripes at some angle whose width may drift, with noise, in a part of the plane.
        fn stripes(&mut self, width: usize, height: usize, change: u32) -> Vec<u32> {
            let (across, down) = self.of(&[(0, 8), (8, 0), (8, 8), (-8, 8), (3, 7), (7, -2)]);
            let period = self.of(&[16_i32, 24, 40, 64, 72, 120, 400]);
            let drift = self.of(&[0_i32, 0, 1, 3]);
            let dark = self.of(&[0, 1, 255, 40 * CD, 150 * CD, 159 * CD, 170 * CD]);
            let light = (dark + change + self.of(&[0, 1, 255, 300, 9 * CD, 90 * CD])).min(254 * CD);
            let noise = self.of(&[1, 2, 300, CD, 12 * CD]);
            let rare = self.of(&[1, 3, 40]);
            let edge = self.below(u32::try_from(width).unwrap()) as usize;
            let mut plane = Vec::with_capacity(width * height);
            for y in 0..height {
                for x in 0..width {
                    let [column, row] = [x, y].map(|at| i32::try_from(at).unwrap());
                    let along = across * column + down * row;
                    let phase = (along + drift * along / 64).rem_euclid(period);
                    let level = if x < edge && phase * 2 < period {
                        light
                    } else {
                        dark
                    };
                    let noise = if self.below(rare) == 0 { noise } else { 1 };
                    plane.push((level + self.below(noise)).min(254 * CD));
                }
            }
            plane
        }
    }

    /// Finds the strong runs with the scan that keeps lists, into `found`: the slow form.
    fn scan_lists(
        lists: &mut FastRowMajorQ,
        found: &mut Sifted,
        rule: &SiftRule<'_>,
        reads: Reads,
        active: [&[bool]; 4],
    ) {
        let (width, height) = (rule.width, rule.height);
        let [rows, columns, right, left] = active;
        let [do_rows, do_columns, do_right, do_left] = active.map(|groups| groups.contains(&true));
        let scan = if reads == Reads::Sampled {
            scan_all4_q::<SampledPass>
        } else {
            scan_all4_q::<FullPass>
        };
        scan(
            rule.has_peer,
            rule.view,
            width,
            height,
            rule.limits,
            None,
            width.div_ceil(BAND_ROWS),
            do_rows,
            do_columns,
            do_right,
            do_left,
            rows,
            columns,
            right,
            left,
            false,
            lists,
        );
        let mut runs = Vec::new();
        for (direction, groups) in DIRECTIONS.into_iter().zip(active) {
            let limits = rule.chain[usize::from(direction.index() > 1)];
            for (line, place) in lines(direction, width, height).enumerate() {
                let slot = direction.slot(line, width, height);
                if !groups[line / BAND_ROWS] || !reads.holds(direction, slot) {
                    continue;
                }
                let (lane, lo, hi) = lists.lane_and_bounds(direction, slot);
                let (lo, hi, peer_lo, peer_hi) = lane.final_bounds(lo, hi, &lists.peer_pool);
                let peer = lane.peer_idx;
                let is_row = direction == Direction::Rows;
                if is_row && finalize_row_plateau_cand_q(&mut lists.row_lanes[slot], lo, hi) {
                    found.plateau_rows.push(short(slot));
                }
                let mut collect = |edges: &mut Vec<_>, bounds, flags: u16| {
                    runs.clear();
                    probe_and_collect_strong_pixels_q(
                        edges,
                        rule.view,
                        place.pixel(direction, width, 0),
                        direction.stride(width),
                        place.length,
                        bounds,
                        limits,
                        rule.least,
                        rule.finest,
                        &mut runs,
                    );
                    found.runs[direction.index()].extend(runs.iter().map(|&(from, to)| Run {
                        slot: short(slot),
                        from,
                        to: to & 0x7FFF,
                        flags: flags | if to & 0x8000 == 0 { 0 } else { Run::FINE },
                    }));
                };
                let agree = rule.has_peer && peer == u32::MAX;
                let flags = Run::WIDE | if agree { Run::NARROW } else { 0 };
                collect(&mut lists.lane_mut(direction, slot).edges, (lo, hi), flags);
                if peer != u32::MAX {
                    let edges = &mut lists.peer_pool[peer as usize].edges;
                    collect(edges, (peer_lo, peer_hi), Run::NARROW);
                }
            }
        }
    }

    /// The runs of one direction under one dark limit. The lines are in the order of their slots,
    /// the runs of a line in the order in which they came.
    fn under(sifted: &Sifted, direction: usize, limit: u16) -> Vec<(u16, u16, u16, bool)> {
        let of_limit = sifted.runs[direction]
            .iter()
            .filter(|run| run.flags & limit != 0);
        let mut runs: Vec<_> = of_limit
            .map(|run| (run.slot, run.from, run.to, run.flags & Run::FINE != 0))
            .collect();
        runs.sort_by_key(|run| run.0);
        runs
    }

    /// The sift finds the strong runs and the rows with the sign of a plateau that the scan with
    /// lists finds, under both dark limits: the same ends of each run, cut stripes included, and
    /// the same answer on whether its period is fine.
    #[test]
    fn a_sift_finds_the_strong_runs_of_the_lists() {
        if simd::avx2().is_none() {
            return;
        }
        let band = Band::new(ViewingCondition::Default, 1920, 1080);
        let mut random = Random(0x2545_F491);
        let mut sifted = FastRowMajorQ::default();
        let (mut strong, mut fine, mut apart, mut plateaus) = ([0; 4], 0, 0, 0);
        for picture in 0..600 {
            let width = 64 + random.below(200) as usize;
            let height = random.of(&[2, 16, 63, 64, 65, 130, 197, 300]);
            let change = random.of(&[20 * CD, 20 * CD, 2 * CD, 512]);
            let plane = if picture % 4 == 0 {
                soft_lines(random.of(&DIRECTIONS), width, height, 200, picture)
            } else {
                random.stripes(width, height, change)
            };
            let mut quantized = vec![0; plane.len()];
            quantize_row(&plane, &mut quantized);
            let view = PlaneView {
                oracle: ExactLuminance::Plane(&plane),
                plane_q: Some(&quantized),
            };
            let (wide, narrow) = random.of(&[
                (u32::MAX, 160 * CD - 1),
                (180 * CD - 1, 150 * CD - 1),
                (160 * CD - 1, u32::MAX),
                (u32::MAX, u32::MAX),
            ]);
            let has_peer = narrow < wide;
            let limits = FastLaneLimits::new(change, wide, narrow);
            let limits = FastLaneLimitsQ::try_new(limits, width, height, true).expect("SDR");
            let least = random.of(&[2, 3, 6, 6]);

            let mut some = |lines: usize| -> Vec<bool> {
                let groups = 0..lines.div_ceil(BAND_ROWS);
                groups.map(|_| random.below(5) > 0).collect()
            };
            let diagonals = width + height - 1;
            let groups = [height, width, diagonals, diagonals].map(&mut some);
            let groups = groups.each_ref().map(Vec::as_slice);
            let reads = random.of(&[Reads::EveryLine, Reads::Sampled, Reads::Rest]);
            let rule = SiftRule::new(view, width, height, limits, has_peer, &band, least);
            let rule = rule.expect("a plane for the sift");
            let mut listed = Sifted::default();
            scan_lists(
                &mut FastRowMajorQ::default(),
                &mut listed,
                &rule,
                reads,
                groups,
            );
            // A second plane finds the scratch of the one before.
            for round in 0..2 {
                let found = sifted.sift(&rule, reads, groups);
                let what = format!(
                    "picture {picture}, round {round}, {width}x{height}, {reads:?}, least {least}"
                );
                assert_eq!(listed.plateau_rows, found.plateau_rows, "{what}");
                for direction in DIRECTIONS {
                    let index = direction.index();
                    for limit in [Run::WIDE, Run::NARROW] {
                        let (listed, found) =
                            (under(&listed, index, limit), under(found, index, limit));
                        assert!(has_peer || limit == Run::WIDE || found.is_empty(), "{what}");
                        assert_eq!(listed, found, "{direction:?}, limit {limit}, {what}");
                    }
                }
            }
            for direction in DIRECTIONS {
                let index = direction.index();
                let [wide, narrow] =
                    [Run::WIDE, Run::NARROW].map(|limit| under(&listed, index, limit));
                strong[index] += wide.len();
                fine += wide.iter().filter(|run| run.3).count();
                apart += usize::from(has_peer && wide != narrow);
            }
            plateaus += listed.plateau_rows.len();
        }
        let asked = kernel::ASKED
            .each_ref()
            .map(|count| count.load(Ordering::Relaxed));
        let counts = format!(
            "strong runs {strong:?}, {fine} fine, {apart} directions apart, {plateaus} plateau rows, \
             asked {asked:?}"
        );
        assert!(strong.iter().all(|&runs| runs > 2_000), "{counts}");
        assert!(fine > 1_000 && apart > 100 && plateaus > 100, "{counts}");
        assert!(asked.iter().all(|&times| times > 100), "{counts}");
    }
}
