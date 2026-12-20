//! Flashes that move: the changes of a frame are linked to the opposite
//! changes before them that lie in the same place, or where the object that
//! shows them has moved to since.
//!
//! Each pixel's own count misses a flash on an object that moves, because no
//! pixel stays under the object for long enough. This count reads the same
//! transitions, but asks how much of the frame changes at once and how often
//! that happens in a row. The rule is decided in
//! `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md`.
//!
//! The frame is split into square cells of [`CELL`] pixels a side, and each cell
//! holds how many of its pixels brighten and how many darken, so an area is
//! an exact number of pixels. A window is measured on the whole cells inside
//! it, which never finds more than it holds. Pixels in one cell are in the
//! same place.

use std::collections::VecDeque;

use super::clock::FrameNumber;
use super::counting::Bounds;
use super::detection::{Direction, pack_flags_64};
use crate::rule_set::AreaLimit;

/// The side of a cell in pixels on a frame of [`CELLS_ACROSS`] of them or more
/// each way.
const CELL: usize = 8;

/// The fewest cells across the shorter side of a frame, down to cells of one
/// pixel, so that a cell stays a small part of a small frame.
const CELLS_ACROSS: usize = 8;

/// The side of a cell of a frame of `width` by `height` pixels: a power of 2,
/// at most [`CELL`].
pub(crate) fn cell_side(width: usize, height: usize) -> usize {
    let mut side = CELL;
    while side > 1 && width.min(height) < side * CELLS_ACROSS {
        side /= 2;
    }
    side
}

/// The parts of a cell in which the centre of a change is measured.
const CENTRE_UNITS: i64 = 256;

/// The most earlier changes that one is linked to, the newest ones, and how
/// many changes back they can lie. Both are far more than a row needs at the
/// frame rates of video. They keep the memory of a file with thousands of
/// frames a second in proportion to its frame rate, and not to the square of it.
const MOST_LINKS: usize = 64;
const LONGEST_LINK: usize = 1024;

/// How many pixels of each cell brighten and darken at one frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CellCounts {
    /// The side of a cell in pixels.
    side: usize,
    columns: usize,
    /// Rows of cells, each `columns` long. A cell has at most 64 pixels.
    rising: Vec<u8>,
    falling: Vec<u8>,
}

impl CellCounts {
    /// No change in `rows` rows of a frame `width` pixels wide whose cells
    /// have the side `side`.
    pub(crate) fn empty(width: usize, rows: usize, side: usize) -> Self {
        let columns = width.div_ceil(side);
        let cells = columns * rows.div_ceil(side);
        Self {
            side,
            columns,
            rising: vec![0; cells],
            falling: vec![0; cells],
        }
    }

    /// The changes of a frame from those of its bands of `band_rows` rows, a
    /// whole number of cells. `None` when what changes one way asks for no
    /// look in either direction, as `matters` says for a number of pixels.
    pub(crate) fn of_bands(
        width: usize,
        height: usize,
        band_rows: usize,
        bands: &[Option<Self>],
        matters: impl Fn(u64) -> bool,
    ) -> Option<Self> {
        let bands = || {
            (0..)
                .zip(bands)
                .filter_map(|(band, cells)| Some((band, cells.as_ref()?)))
        };
        let rising = bands().map(|(_, cells)| pixels_of(&cells.rising)).sum();
        let falling = bands().map(|(_, cells)| pixels_of(&cells.falling)).sum();
        if !matters(rising) && !matters(falling) {
            return None;
        }
        let side = cell_side(width, height);
        let mut all = Self::empty(width, height, side);
        for (band, cells) in bands() {
            let from = band * (band_rows / side) * all.columns;
            all.rising[from..][..cells.rising.len()].copy_from_slice(&cells.rising);
            all.falling[from..][..cells.falling.len()].copy_from_slice(&cells.falling);
        }
        Some(all)
    }

    /// Adds the transitions of `rows`, given as one bit for each pixel in row
    /// order, without a gap between two rows.
    pub(crate) fn add_bits(
        &mut self,
        width: usize,
        rows: core::ops::Range<usize>,
        rising: &[u64],
        falling: &[u64],
    ) {
        // Whole words fill whole cells, which is so for most sizes of video.
        let whole_words = self.side == CELL && width.is_multiple_of(64);
        for (bits, counts) in [(rising, &mut self.rising), (falling, &mut self.falling)] {
            for (line, row) in rows.clone().enumerate() {
                let cells = &mut counts[row / self.side * self.columns..][..self.columns];
                if whole_words {
                    let words = &bits[line * width / 64..][..width / 64];
                    for (cells, &word) in cells.as_chunks_mut::<8>().0.iter_mut().zip(words) {
                        // A cell holds at most 64, so no byte carries into the next.
                        let sum = u64::from_le_bytes(*cells) + ones_of_each_byte(word);
                        *cells = sum.to_le_bytes();
                    }
                    continue;
                }
                let mut pixel = 0;
                while pixel < width {
                    let at = line * width + pixel;
                    let (word, shift) = (at / 64, at % 64);
                    let mut seen = bits[word] >> shift;
                    if shift > 0 && word + 1 < bits.len() {
                        seen |= bits[word + 1] << (64 - shift);
                    }
                    let taken = (width - pixel).min(64);
                    if taken < 64 {
                        seen &= (1 << taken) - 1;
                    }
                    if seen != 0 && self.side == CELL {
                        let in_bytes = ones_of_each_byte(seen).to_le_bytes();
                        for (cell, ones) in cells[pixel / CELL..].iter_mut().zip(in_bytes) {
                            *cell += ones;
                        }
                    } else {
                        while seen != 0 {
                            cells[(pixel + seen.trailing_zeros() as usize) / self.side] += 1;
                            seen &= seen - 1;
                        }
                    }
                    pixel += taken;
                }
            }
        }
    }

    /// Adds the transitions of the first rows, in blocks of 64 pixels in row
    /// order. A block whose number in `changed` is 0 has none.
    pub(crate) fn add_changed(
        &mut self,
        width: usize,
        transitions: &[Option<Direction>],
        changed: &[u64],
    ) {
        let mut bits = [vec![0_u64; changed.len()], vec![0_u64; changed.len()]];
        for (index, block) in transitions.chunks(64).enumerate() {
            if changed[index] == 0 {
                continue;
            }
            for (bits, direction) in bits.iter_mut().zip([Direction::Rising, Direction::Falling]) {
                let mut flags = [0_u8; 64];
                for (flag, &transition) in flags.iter_mut().zip(block) {
                    *flag = u8::from(transition == Some(direction));
                }
                bits[index] = pack_flags_64(&flags, block.len());
            }
        }
        let [rising, falling] = bits;
        self.add_bits(width, 0..transitions.len() / width, &rising, &falling);
    }

    /// Adds the transitions of the rows from `first_row` on.
    pub(crate) fn add(
        &mut self,
        width: usize,
        first_row: usize,
        transitions: &[Option<Direction>],
    ) {
        for (row, line) in transitions.chunks(width).enumerate() {
            let cells = (first_row + row) / self.side * self.columns;
            let rising = &mut self.rising[cells..][..self.columns];
            let falling = &mut self.falling[cells..][..self.columns];
            let counts = rising.iter_mut().zip(falling);
            if self.side == CELL {
                // A length that the compiler knows makes this several times faster.
                let (whole, rest) = line.as_chunks::<CELL>();
                for ((rising, falling), pixels) in counts.zip(whole) {
                    add_pixels(pixels, rising, falling);
                }
                if !rest.is_empty() {
                    let last = cells + self.columns - 1;
                    add_pixels(rest, &mut self.rising[last], &mut self.falling[last]);
                }
            } else {
                for ((rising, falling), pixels) in counts.zip(line.chunks(self.side)) {
                    add_pixels(pixels, rising, falling);
                }
            }
        }
    }
}

/// Adds how many of `pixels` brighten and darken.
#[inline]
fn add_pixels(pixels: &[Option<Direction>], rising: &mut u8, falling: &mut u8) {
    for &transition in pixels {
        *rising += u8::from(transition == Some(Direction::Rising));
        *falling += u8::from(transition == Some(Direction::Falling));
    }
}

/// The part of a change that breaks an area limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MovingArea {
    pub(crate) pixels: u64,
    /// The rectangle around the whole change.
    pub(crate) bounds: Bounds,
    /// The window that holds `pixels`, when the limit is one of a window.
    pub(crate) window: Option<Bounds>,
}

/// Where the flashes that move and break the limit were, in whole cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Reach {
    /// The rectangle around every change of their rows.
    pub(crate) around: Bounds,
    /// The side of a cell in pixels.
    pub(crate) side: u32,
}

impl Reach {
    /// The reach of both, in one video.
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            around: self.around.union(other.around),
            side: self.side,
        }
    }

    /// Whether it lies in the cells that hold `pixels`.
    pub(crate) fn stays_in(self, pixels: Bounds) -> bool {
        let first = |pixel: u32| pixel / self.side * self.side;
        first(pixels.left) <= self.around.left
            && first(pixels.top) <= self.around.top
            && self.around.right <= pixels.right.next_multiple_of(self.side)
            && self.around.bottom <= pixels.bottom.next_multiple_of(self.side)
    }
}

/// How far an object went, in [`CENTRE_UNITS`] of a cell across and down, and
/// in what time.
type Path = ([i64; 2], i64);

/// A change that another one continues.
#[derive(Clone, Copy, Debug)]
struct Link {
    /// The number of the earlier change in the order they came.
    to: u64,
    /// The oldest frame the link was read from. The link holds only while the
    /// counting window reaches it, so that a count depends on nothing older
    /// than its window, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
    reads: FrameNumber,
    /// The way the object went while it was shown, when the earlier change
    /// showed it and this one hid it.
    path: Option<Path>,
}

/// The pixels that change in one direction at one frame and break the area
/// limit.
#[derive(Clone, Debug)]
pub(crate) struct Part {
    direction: Direction,
    patch: Patch,
    pixels: u64,
    /// Column and row in [`CENTRE_UNITS`] of a cell.
    centre: [i64; 2],
    area: MovingArea,
}

/// A part of a frame and what it follows.
#[derive(Clone, Debug)]
struct Change {
    part: Part,
    number: FrameNumber,
    /// The frame of the first change it goes on from: a light that gets
    /// brighter over several frames changes once, when it starts to.
    starts: FrameNumber,
    /// The oldest frame within the merge interval before `starts`.
    merge_from: FrameNumber,
    /// The oldest frame inside the counting window that ends with it.
    window_from: FrameNumber,
    pts: i64,
    /// The time of the frame before the change.
    before: i64,
    /// Whether it is the edge of something that moves, see
    /// [`MovingFlashes::is_an_edge`]. No row goes through an edge. Nothing
    /// else asks, or a count would depend on more than two windows.
    edge: bool,
    /// Oldest first, at most [`MOST_LINKS`].
    links: Vec<Link>,
}

/// The cells of a change.
#[derive(Clone, Debug)]
struct Patch {
    /// The first column and row of the rectangle around them.
    corner: [usize; 2],
    /// How many cells the rectangle is wide.
    wide: usize,
    /// The pixels of the change in each cell of the rectangle, row by row.
    cells: Vec<u8>,
}

/// What a rule set asks of a flash that moves.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MovingRule {
    /// More changes in a row than this within the counting window break it.
    pub(crate) transition_limit: usize,
    pub(crate) area: AreaLimit,
    /// The pixels the area limit is a share of.
    pub(crate) region_pixels: u64,
    /// The width and height of the window, or `None` for the whole frame.
    pub(crate) window: Option<(usize, usize)>,
}

/// Finds the parts of a frame that a rule set counts. A frame's parts depend
/// on that frame alone.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Finder {
    rule: MovingRule,
    width: usize,
    height: usize,
    /// The side of a cell in pixels.
    side: usize,
}

impl Finder {
    fn columns(self) -> usize {
        self.width.div_ceil(self.side)
    }

    /// Whether `other` finds the same parts in every frame.
    pub(crate) fn finds_as(self, other: Self) -> bool {
        let area = |finder: Self| {
            (
                finder.rule.area,
                finder.rule.region_pixels,
                finder.rule.window,
            )
        };
        area(self) == area(other)
    }

    /// Whether `pixels` can break the area limit.
    pub(crate) fn can_break(self, pixels: u64) -> bool {
        self.rule.area.is_exceeded(pixels, self.rule.region_pixels)
    }

    /// The parts of a frame from the changes of its bands of `band_rows` rows.
    pub(crate) fn find_in_bands(self, band_rows: usize, bands: &[Option<CellCounts>]) -> Vec<Part> {
        let matters = |pixels| self.can_break(pixels);
        CellCounts::of_bands(self.width, self.height, band_rows, bands, matters)
            .map_or_else(Vec::new, |cells| self.find(&cells))
    }

    /// The parts of a frame whose changes are `cells`.
    pub(crate) fn find(self, cells: &CellCounts) -> Vec<Part> {
        let mut found = Vec::new();
        let (rising, falling) = (&cells.rising, &cells.falling);
        self.find_one_way(Direction::Rising, rising, falling, &mut found);
        self.find_one_way(Direction::Falling, falling, rising, &mut found);
        found
    }

    /// Adds the parts in `direction` that break the area limit: all of them
    /// together, and each piece of cells that touch. A change counts only
    /// when what changes the other way at the same time is at most half of
    /// it, for a piece within the rectangle around it. A picture that slides
    /// brightens as much as it darkens, and a flash does not.
    fn find_one_way(self, direction: Direction, own: &[u8], other: &[u8], found: &mut Vec<Part>) {
        let pixels = pixels_of(own);
        if !self.can_break(pixels) {
            return;
        }
        let columns = self.columns();
        let together = pixels_of(other) * 2 <= pixels;
        if together {
            let whole = Patch::around(own, columns);
            // A window holds no more of a piece than of all of them.
            let Some(area) = self.area(&whole, pixels) else {
                return;
            };
            found.push(Part::new(direction, whole, area));
        }
        let pieces = Pieces::of(own, columns);
        for piece in &pieces.found {
            if (together && piece.pixels == pixels) || !self.can_break(piece.pixels) {
                continue;
            }
            let ([left, top], [right, bottom]) = (piece.from, piece.to);
            let against: u64 = other[top * columns..bottom * columns]
                .chunks_exact(columns)
                .map(|row| pixels_of(&row[left..right]))
                .sum();
            if against * 2 > piece.pixels {
                continue;
            }
            let patch = pieces.patch(piece, own, columns);
            if let Some(area) = self.area(&patch, piece.pixels) {
                found.push(Part::new(direction, patch, area));
            }
        }
    }

    /// The area of the `pixels` of `patch`, when it breaks the area limit.
    fn area(self, patch: &Patch, pixels: u64) -> Option<MovingArea> {
        let [left, top] = patch.corner;
        let area = MovingArea {
            pixels,
            bounds: self.rectangle(patch.corner, [left + patch.wide, top + patch.tall()]),
            window: None,
        };
        let Some(window) = self.rule.window else {
            return Some(area);
        };
        let (pixels, window) = self.densest(patch, window)?;
        Some(MovingArea {
            pixels,
            window: Some(window),
            ..area
        })
    }

    /// The pixels of the frame in the cells from `from` up to `to`.
    fn rectangle(self, from: [usize; 2], to: [usize; 2]) -> Bounds {
        let pixel = |cell: usize, end: usize| {
            u32::try_from((cell * self.side).min(end)).expect("a frame side fits 32 bits")
        };
        Bounds {
            left: pixel(from[0], self.width),
            top: pixel(from[1], self.height),
            right: pixel(to[0], self.width),
            bottom: pixel(to[1], self.height),
        }
    }

    /// The window with the most pixels of `patch` and how many it holds, when
    /// they break the area limit.
    fn densest(self, patch: &Patch, window: (usize, usize)) -> Option<(u64, Bounds)> {
        let frame = [self.columns(), self.height.div_ceil(self.side)];
        let ends = [self.width, self.height];
        let patch_size = [patch.wide, patch.tall()];
        // A window as large as the frame holds the cells at its edges too.
        let window = [window.0, window.1];
        let size = [0, 1].map(|axis| {
            if window[axis] >= ends[axis] {
                frame[axis]
            } else {
                window[axis] / self.side
            }
        });
        if size.contains(&0) {
            return None;
        }
        // How much of the patch a window holds each way, and in how many
        // places it can hold that much.
        let held = [0, 1].map(|axis| size[axis].min(patch_size[axis]));
        let places = [0, 1].map(|axis| patch_size[axis] - held[axis] + 1);
        let stride = patch.wide + 1;
        let mut sums = vec![0_u32; stride * (patch_size[1] + 1)];
        for (row, cells) in patch.cells.chunks_exact(patch.wide).enumerate() {
            let (above, below) = sums[row * stride..].split_at_mut(stride);
            let mut line = 0;
            for ((sum, above), &count) in below[1..].iter_mut().zip(&above[1..]).zip(cells) {
                line += u32::from(count);
                *sum = line + above;
            }
        }
        let mut best = (0_u32, [0, 0]);
        for row in 0..places[1] {
            let above = &sums[row * stride..][..stride];
            let below = &sums[(row + held[1]) * stride..][..stride];
            for column in 0..places[0] {
                let right = column + held[0];
                let pixels = below[right] + above[column] - below[column] - above[right];
                if pixels > best.0 {
                    best = (pixels, [column, row]);
                }
            }
        }
        let (pixels, place) = best;
        self.can_break(u64::from(pixels)).then(|| {
            let from =
                [0, 1].map(|axis| (patch.corner[axis] + place[axis]).min(frame[axis] - size[axis]));
            // The whole window, of which the cells are a part.
            let [across, down] = [0, 1].map(|axis| {
                let long = window[axis].min(ends[axis]);
                let start = (from[axis] * self.side).min(ends[axis] - long);
                [start, start + long]
                    .map(|end| u32::try_from(end).expect("a frame side fits 32 bits"))
            });
            let bounds = Bounds {
                left: across[0],
                top: down[0],
                right: across[1],
                bottom: down[1],
            };
            (u64::from(pixels), bounds)
        })
    }
}

/// The earlier changes that some row to a change goes through, up to
/// [`LONGEST_LINK`] changes back: one bit for each, the one before it first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Through([u64; LONGEST_LINK / 64]);

impl Through {
    /// Whether a row goes through the change that lies `back` changes back.
    fn has(&self, back: usize) -> bool {
        self.0[(back - 1) / 64] >> ((back - 1) % 64) & 1 == 1
    }

    /// Adds the change that lies `back` changes back and `its` own ones.
    fn add(&mut self, back: usize, its: &Self) {
        self.0[(back - 1) / 64] |= 1 << ((back - 1) % 64);
        let (words, bits) = (back / 64, back % 64);
        for (to, &word) in (words..self.0.len()).zip(&its.0) {
            self.0[to] |= word << bits;
            if bits > 0 && to + 1 < self.0.len() {
                self.0[to + 1] |= word >> (64 - bits);
            }
        }
    }
}

/// The rows of changes of one video under one rule.
#[derive(Clone, Debug)]
pub(crate) struct MovingFlashes {
    finder: Finder,
    /// Whether the newest frame was over the limit.
    was_over: bool,
    /// Of all rows over the limit at the newest frame, not only of the one
    /// with the largest area. `None` when the frame is not over it.
    reach: Option<Reach>,
    /// The changes inside the counting window, and those before it that lie in
    /// the window of one of them, oldest first. A change inside the counting
    /// window may go on from one of those, see [`Self::started`].
    changes: VecDeque<Change>,
    /// The number of the first of `changes`, counted from the start.
    first: u64,
    /// How many of `changes` are linked to those before them.
    linked: usize,
    /// The time of the frame before.
    last: i64,
}

/// The times and frame numbers a frame is judged by.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    pub(crate) number: FrameNumber,
    pub(crate) pts: i64,
    /// The oldest frame inside the counting window.
    pub(crate) window_from: FrameNumber,
    /// The oldest frame within the merge interval, or `number` when the rule
    /// has none.
    pub(crate) merge_from: FrameNumber,
}

impl MovingFlashes {
    pub(crate) fn new(rule: MovingRule, width: usize, height: usize) -> Self {
        Self {
            finder: Finder {
                rule,
                width,
                height,
                side: cell_side(width, height),
            },
            was_over: false,
            reach: None,
            changes: VecDeque::new(),
            first: 0,
            linked: 0,
            last: 0,
        }
    }

    /// What finds the parts of a frame that [`Self::record`] takes.
    pub(crate) const fn finder(&self) -> Finder {
        self.finder
    }

    fn transition_limit(&self) -> usize {
        self.finder.rule.transition_limit
    }

    /// The fewest changes in a row that break the rule.
    pub(crate) fn transitions_that_break_it(&self) -> u32 {
        u32::try_from(self.transition_limit() + 1).expect("a limit of a few flashes")
    }

    /// Takes the parts of the newest frame that change and returns the
    /// largest area that every change of a row over the limit has. A row stays
    /// over the limit for as long as enough of its changes lie in the window.
    pub(crate) fn record(&mut self, parts: Vec<Part>, now: Moment) -> Option<MovingArea> {
        let before = core::mem::replace(&mut self.last, now.pts);
        if parts.is_empty() && !self.was_over {
            return None;
        }
        self.changes.extend(parts.into_iter().map(|part| Change {
            part,
            number: now.number,
            starts: now.number,
            merge_from: now.merge_from,
            window_from: now.window_from,
            pts: now.pts,
            before,
            edge: false,
            links: Vec::new(),
        }));
        self.forget(now);
        self.was_over = false;
        self.reach = None;
        if !self.can_be_over(now) {
            return None;
        }
        self.link();
        let over = self.over(now);
        self.was_over = over.is_some();
        over
    }

    /// Where all flashes that break the limit at the newest frame were, while
    /// [`Self::record`] returns the largest area alone.
    pub(crate) const fn reach(&self) -> Option<Reach> {
        self.reach
    }

    /// Lets go of the changes that no count from now on can reach.
    fn forget(&mut self, now: Moment) {
        let kept_from = self
            .changes
            .iter()
            .find(|change| change.number >= now.window_from)
            .map_or(now.window_from, |change| change.window_from);
        while self
            .changes
            .front()
            .is_some_and(|change| change.number < kept_from)
        {
            self.changes.pop_front();
            self.first += 1;
            self.linked = self.linked.saturating_sub(1);
        }
    }

    /// Links the changes that are not linked yet.
    fn link(&mut self) {
        for index in self.linked..self.changes.len() {
            let edge = self.is_an_edge(index);
            let links = self.links(index);
            let started = self.started(index).map(|first| {
                let first = &self.changes[first];
                (first.starts, first.merge_from)
            });
            let change = &mut self.changes[index];
            change.edge = edge;
            change.links = links;
            if let Some((starts, merge_from)) = started {
                change.starts = starts;
                change.merge_from = merge_from;
            }
        }
        self.linked = self.changes.len();
    }

    /// Whether enough changes in turn lie in the window, wherever they are.
    fn can_be_over(&self, now: Moment) -> bool {
        // The most changes in turn that end with one that darkens and with
        // one that brightens. The changes of one frame don't follow each other.
        let mut in_turn = [0_usize; 2];
        let mut before = (0, in_turn);
        let inside = |change: &&Change| change.number >= now.window_from;
        for change in self.changes.iter().filter(inside) {
            if before.0 != change.number {
                before = (change.number, in_turn);
            }
            let way = usize::from(change.part.direction == Direction::Rising);
            in_turn[way] = in_turn[way].max(before.1[1 - way] + 1);
        }
        in_turn[0].max(in_turn[1]) > self.transition_limit()
    }

    /// The largest area of a row over the limit. The area of a row is the
    /// smallest of its changes.
    fn over(&mut self, now: Moment) -> Option<MovingArea> {
        /// The longest row that ends with a change.
        #[derive(Clone)]
        struct Row {
            length: usize,
            area: MovingArea,
            /// The rectangle around it and every change that leads to it,
            /// also those that another one took the place of.
            around: Bounds,
            /// The frame of the change before the last one.
            before: Option<FrameNumber>,
            through: Through,
        }
        let mut rows: Vec<Option<Row>> = Vec::with_capacity(self.changes.len());
        for (at, change) in self.changes.iter().enumerate() {
            if change.edge || change.starts < now.window_from {
                // What it goes on from has left the window, as a pixel's run does.
                rows.push(None);
                continue;
            }
            let mut best = Row {
                length: 1,
                area: change.part.area,
                around: change.part.area.bounds,
                before: None,
                through: Through::default(),
            };
            let mut through = Through::default();
            for link in change.links.iter().rev() {
                if link.reads < now.window_from || link.to < self.first {
                    continue;
                }
                let index = usize::try_from(link.to - self.first).expect("a change in the window");
                let Some(row) = &rows[index] else {
                    continue;
                };
                // A row leaves out no change it could go through, or fast
                // flashes would not merge.
                if through.has(at - index) {
                    continue;
                }
                through.add(at - index, &row.through);
                best.around = best.around.union(row.around);
                // A change that follows the last one in its direction within
                // the merge interval takes its place, see
                // `docs/adr/0047-fast-flashes-merge-under-iso-and-the-trace-proposal.md`.
                let merges = row
                    .before
                    .is_some_and(|before| before >= change.merge_from && before < change.starts);
                let length = row.length + usize::from(!merges);
                let area = if row.area.pixels < change.part.area.pixels {
                    row.area
                } else {
                    change.part.area
                };
                if (length, area.pixels) > (best.length, best.area.pixels) || best.before.is_none()
                {
                    best.length = length;
                    best.area = area;
                    best.before = Some(self.changes[index].starts);
                }
            }
            best.through = through;
            rows.push(Some(best));
        }
        let limit = self.transition_limit();
        let over = || rows.iter().flatten().filter(|row| row.length > limit);
        let side = u32::try_from(self.finder.side).expect("a cell is a few pixels");
        self.reach = over()
            .map(|row| row.around)
            .reduce(Bounds::union)
            .map(|around| Reach { around, side });
        over().map(|row| row.area).max_by_key(|area| area.pixels)
    }

    /// The change that the one at `index` goes on from: the newest in the same
    /// direction and place within its counting window, when nothing changed
    /// back between them. A pixel's run goes on in the same way, see
    /// `docs/adr/0157-a-pixels-last-direction-expires-after-the-counting-window.md`.
    fn started(&self, index: usize) -> Option<usize> {
        let new = &self.changes[index];
        let earlier = (0..index).rev().find(|&earlier| {
            let old = &self.changes[earlier];
            old.part.direction == new.part.direction
                && (new.window_from..new.number).contains(&old.number)
                && old.part.shares(&new.part, [0, 0])
        })?;
        let to = self.first + u64::try_from(earlier).expect("an index fits 64 bits");
        let back = |link: &Link| link.to == to && link.reads >= new.window_from;
        let changed_back = self
            .changes
            .range(earlier..index)
            .any(|between| between.links.iter().any(back));
        (!changed_back).then_some(earlier)
    }

    /// Whether the change at `index` is the edge of something that moves
    /// under steady light. Such an edge changes a strip on each frame, right
    /// beside the strip before and of the same shape. The strips of two edges
    /// that follow each other would otherwise look like an object that
    /// flashes while it moves. An object that flashes as a whole changes back
    /// before it changes beside its last place.
    fn is_an_edge(&self, index: usize) -> bool {
        let new = &self.changes[index];
        let same_way = |old: &&Change| old.part.direction == new.part.direction;
        let earlier = || self.changes.range(..index).rev();
        let Some(last) = earlier()
            .filter(same_way)
            .map(|old| old.number)
            .find(|&number| number < new.number)
        else {
            return false;
        };
        if last < new.window_from {
            return false;
        }
        let changed_back = |old: &Change| {
            let since = self.changes.iter().rev();
            since
                .skip_while(|change| change.number > new.number)
                .take_while(|change| change.number > last)
                .any(|change| {
                    change.part.direction != new.part.direction
                        && change.part.patch.shared(&old.part.patch, [0, 0]) > 0
                })
        };
        earlier()
            .skip_while(|old| old.number > last)
            .take_while(|old| old.number == last)
            .filter(same_way)
            .any(|old| {
                let moved = [0, 1].map(|axis| {
                    rounded(new.part.centre[axis] - old.part.centre[axis], CENTRE_UNITS)
                });
                old.part.patch.touches(&new.part.patch)
                    && !old.part.shares(&new.part, [0, 0])
                    && old.part.shares(&new.part, moved)
                    && !changed_back(old)
            })
    }

    /// The changes that the one at `index` continues.
    fn links(&self, index: usize) -> Vec<Link> {
        let new = &self.changes[index];
        let mut links = Vec::new();
        for at in (index.saturating_sub(LONGEST_LINK)..index).rev() {
            let old = &self.changes[at];
            if old.number < new.window_from || links.len() == MOST_LINKS {
                break;
            }
            if old.part.direction == new.part.direction || old.number == new.number {
                continue;
            }
            let reads = if old.part.shares(&new.part, [0, 0]) {
                Some(old.number)
            } else {
                self.shifts(old, new)
                    .into_iter()
                    .find(|&(_, shift)| old.part.shares(&new.part, shift))
                    .map(|(reads, _)| reads)
            };
            links.extend(reads.map(|reads| Link {
                to: self.first + u64::try_from(at).expect("an index fits 64 bits"),
                reads,
                path: old.path_to(new),
            }));
        }
        links.reverse();
        links
    }

    /// How many cells the object of `old` can have moved until `new`, each
    /// with the oldest frame that says so, newest first. The object moves on
    /// the way it went while it was last shown: up to `old`, which hid it, or
    /// up to the change before `old`, which showed it again.
    fn shifts(&self, old: &Change, new: &Change) -> Vec<(FrameNumber, [i64; 2])> {
        let earlier = |link: &Link| {
            let index = usize::try_from(link.to.checked_sub(self.first)?).ok()?;
            Some((&self.changes[index], link.reads))
        };
        let mut shifts: Vec<(FrameNumber, [i64; 2])> = Vec::new();
        let mut add = |reads: FrameNumber, path: Option<Path>, time: i64| {
            let Some((way, took)) = path else {
                return;
            };
            let shift = way.map(|way| rounded(way * time, took * CENTRE_UNITS));
            if shift == [0, 0] {
                return;
            }
            match shifts.iter_mut().find(|(_, known)| *known == shift) {
                Some((known, _)) => *known = reads.max(*known),
                None => shifts.push((reads, shift)),
            }
        };
        for link in &old.links {
            let Some((shown, reads)) = earlier(link) else {
                continue;
            };
            add(reads, link.path, new.pts - old.before);
            for link in &shown.links {
                if let Some((_, before)) = earlier(link) {
                    add(reads.min(before), link.path, new.before - old.pts);
                }
            }
        }
        shifts.sort_by_key(|&(reads, shift)| (core::cmp::Reverse(reads), shift));
        shifts
    }
}

impl Change {
    /// The way from this change to `new`, where the object moved between them.
    /// Noise and what changes beside the object move the centres too. So a
    /// way counts only when the two fit better along it than in one place.
    fn path_to(&self, new: &Self) -> Option<Path> {
        let took = new.before - self.pts;
        let way = [0, 1].map(|axis| new.part.centre[axis] - self.part.centre[axis]);
        let shift = way.map(|way| rounded(way, CENTRE_UNITS));
        let shared = |shift| self.part.patch.shared(&new.part.patch, shift);
        (took > 0 && shift != [0, 0] && shared(shift) > shared([0, 0])).then_some((way, took))
    }
}

impl Part {
    fn new(direction: Direction, patch: Patch, area: MovingArea) -> Self {
        let pixels = pixels_of(&patch.cells);
        Self {
            direction,
            centre: patch.centre(pixels),
            patch,
            pixels,
            area,
        }
    }

    /// Whether more than half of each part lies in the other once this one
    /// moves by `shift` cells across and down.
    fn shares(&self, new: &Self, shift: [i64; 2]) -> bool {
        let larger = self.pixels.max(new.pixels);
        // Spares the comparison where one is twice as large as the other.
        self.pixels.min(new.pixels) * 2 > larger
            && self.patch.shared(&new.patch, shift) * 2 > larger
    }
}

impl Patch {
    /// The cells of a frame of `columns` cells across that are not 0. At
    /// least one is not.
    fn around(frame: &[u8], columns: usize) -> Self {
        let mut across = vec![0_u8; columns];
        let (mut top, mut bottom) = (usize::MAX, 0);
        for (row, cells) in frame.chunks_exact(columns).enumerate() {
            if cells.iter().fold(0, |all, count| all | count) == 0 {
                continue;
            }
            top = top.min(row);
            bottom = row;
            for (all, count) in across.iter_mut().zip(cells) {
                *all |= count;
            }
        }
        let used = |count: &u8| *count > 0;
        let left = across.iter().position(used).expect("a cell with a pixel");
        let right = across.iter().rposition(used).expect("a cell with a pixel");
        let cells = frame[top * columns..(bottom + 1) * columns]
            .chunks_exact(columns)
            .flat_map(|row| &row[left..=right])
            .copied()
            .collect();
        Self {
            corner: [left, top],
            wide: right + 1 - left,
            cells,
        }
    }

    /// Whether the rectangles around the two overlap or lie side by side.
    fn touches(&self, other: &Self) -> bool {
        let (size, others) = ([self.wide, self.tall()], [other.wide, other.tall()]);
        (0..2).all(|axis| {
            self.corner[axis] <= other.corner[axis] + others[axis]
                && other.corner[axis] <= self.corner[axis] + size[axis]
        })
    }

    fn tall(&self) -> usize {
        self.cells.len() / self.wide
    }

    /// The column and row of the centre of its `pixels`, in [`CENTRE_UNITS`]
    /// of a cell.
    fn centre(&self, pixels: u64) -> [i64; 2] {
        let mut sums = [0_u64; 2];
        for (row, cells) in (self.corner[1] as u64..).zip(self.cells.chunks_exact(self.wide)) {
            let mut in_row = 0;
            for (column, &count) in (self.corner[0] as u64..).zip(cells) {
                in_row += u64::from(count);
                sums[0] += u64::from(count) * column;
            }
            sums[1] += in_row * row;
        }
        let units = CENTRE_UNITS.unsigned_abs();
        sums.map(|sum| i64::try_from(sum * units / pixels).expect("a frame side fits 63 bits"))
    }

    /// The pixels that both patches have in the same cells once this one
    /// moves by `shift` cells across and down.
    fn shared(&self, new: &Self, shift: [i64; 2]) -> u64 {
        let signed = |cells: usize| i64::try_from(cells).expect("a frame side fits 63 bits");
        // Where the two overlap, from the corner of each.
        let (old_size, new_size) = ([self.wide, self.tall()], [new.wide, new.tall()]);
        let mut starts = [[0_usize; 2]; 2];
        let mut size = [0_usize; 2];
        for axis in 0..2 {
            let ahead = signed(self.corner[axis]) + shift[axis] - signed(new.corner[axis]);
            let offset = usize::try_from(ahead.unsigned_abs()).expect("a shift fits a frame side");
            let (in_old, in_new) = if ahead < 0 { (offset, 0) } else { (0, offset) };
            let Some(old_left) = old_size[axis].checked_sub(in_old) else {
                return 0;
            };
            let Some(new_left) = new_size[axis].checked_sub(in_new) else {
                return 0;
            };
            starts[axis] = [in_old, in_new];
            size[axis] = old_left.min(new_left);
        }
        let [[old_column, new_column], [old_row, new_row]] = starts;
        (0..size[1])
            .map(|row| {
                let old = &self.cells[(old_row + row) * self.wide + old_column..][..size[0]];
                let new = &new.cells[(new_row + row) * new.wide + new_column..][..size[0]];
                let both = old.iter().zip(new);
                both.map(|(&old, &new)| u32::from(old.min(new)))
                    .sum::<u32>()
            })
            .map(u64::from)
            .sum()
    }
}

/// Cells next to each other in one row of a frame.
struct Run {
    row: usize,
    /// The first column, and the one after the last.
    from: usize,
    to: usize,
    pixels: u64,
    /// An earlier run that it touches or that touches the same cells, or
    /// itself.
    of: usize,
}

/// Cells of a frame that touch each other, at a side or a corner.
struct Piece {
    /// Its first run.
    first: usize,
    pixels: u64,
    /// The first column and row, and those after the last.
    from: [usize; 2],
    to: [usize; 2],
}

/// The pieces of a frame.
struct Pieces {
    runs: Vec<Run>,
    /// In the order of their first cells.
    found: Vec<Piece>,
}

impl Pieces {
    /// The pieces of the cells that are not 0.
    fn of(frame: &[u8], columns: usize) -> Self {
        let mut runs: Vec<Run> = Vec::new();
        // The runs of the row above.
        let mut above = 0..0;
        for (row, cells) in frame.chunks_exact(columns).enumerate() {
            let first = runs.len();
            let mut touching = above.start;
            let mut from = 0;
            while let Some(gap) = cells[from..].iter().position(|&count| count > 0) {
                from += gap;
                let rest = &cells[from..];
                let long = rest.iter().position(|&count| count == 0);
                let to = from + long.unwrap_or(rest.len());
                let index = runs.len();
                runs.push(Run {
                    row,
                    from,
                    to,
                    pixels: pixels_of(&cells[from..to]),
                    of: index,
                });
                while touching < above.end && runs[touching].to < from {
                    touching += 1;
                }
                let mut next = touching;
                while next < above.end && runs[next].from <= to {
                    let (one, other) = (first_of(&mut runs, next), first_of(&mut runs, index));
                    runs[one.max(other)].of = one.min(other);
                    next += 1;
                }
                from = to;
            }
            above = first..runs.len();
        }
        let mut found: Vec<Piece> = Vec::new();
        // The place in `found` of each run's piece.
        let mut places = vec![0; runs.len()];
        for index in 0..runs.len() {
            let first = first_of(&mut runs, index);
            let run = &mut runs[index];
            run.of = first;
            if first == index {
                places[index] = found.len();
                found.push(Piece {
                    first,
                    pixels: 0,
                    from: [run.from, run.row],
                    to: [run.to, run.row + 1],
                });
            }
            let piece = &mut found[places[first]];
            piece.pixels += run.pixels;
            piece.from[0] = piece.from[0].min(run.from);
            piece.to = [piece.to[0].max(run.to), run.row + 1];
        }
        Self { runs, found }
    }

    /// The cells of `piece` in the frame they were read from.
    fn patch(&self, piece: &Piece, frame: &[u8], columns: usize) -> Patch {
        let ([left, top], [right, bottom]) = (piece.from, piece.to);
        let wide = right - left;
        let mut cells = vec![0; wide * (bottom - top)];
        for run in &self.runs[piece.first..] {
            if run.of == piece.first {
                cells[(run.row - top) * wide..][run.from - left..run.to - left]
                    .copy_from_slice(&frame[run.row * columns..][run.from..run.to]);
            }
        }
        Patch {
            corner: piece.from,
            wide,
            cells,
        }
    }
}

/// The first run of the piece that the run at `index` is of, as far as known.
fn first_of(runs: &mut [Run], mut index: usize) -> usize {
    while runs[index].of != index {
        let of = runs[index].of;
        runs[index].of = runs[of].of;
        index = of;
    }
    index
}

/// The pixels in all of `cells`.
fn pixels_of(cells: &[u8]) -> u64 {
    // A sum of 32 bits is several times faster than one of 64. A cell has at
    // most 64 pixels, so it holds the cells of 67 million.
    cells
        .iter()
        .map(|&count| u32::from(count))
        .sum::<u32>()
        .into()
}

/// The number of ones in each byte of `word`.
const fn ones_of_each_byte(word: u64) -> u64 {
    let pairs = word - ((word >> 1) & 0x5555_5555_5555_5555);
    let fours = (pairs & 0x3333_3333_3333_3333) + ((pairs >> 2) & 0x3333_3333_3333_3333);
    (fours + (fours >> 4)) & 0x0f0f_0f0f_0f0f_0f0f
}

/// `value / by`, rounded to the nearest whole number. `by` is above 0.
fn rounded(value: i64, by: i64) -> i64 {
    (2 * value + by).div_euclid(2 * by)
}

#[cfg(test)]
mod tests {
    use super::{
        CellCounts, LONGEST_LINK, Moment, MovingArea, MovingFlashes, MovingRule, Pieces, Reach,
        Through, cell_side,
    };
    use crate::flash::counting::Bounds;
    use crate::flash::detection::Direction;
    use crate::rule_set::ITU_R_BT1702_3;

    const WIDTH: usize = 320;
    const HEIGHT: usize = 160;

    #[test]
    fn a_reach_stays_in_the_cells_that_hold_the_pixels() {
        let bounds = |[left, top, right, bottom]: [u32; 4]| Bounds {
            left,
            top,
            right,
            bottom,
        };
        let stays = |side, cells, pixels| {
            Reach {
                around: bounds(cells),
                side,
            }
            .stays_in(bounds(pixels))
        };
        // In cells of 8 pixels, pixels 9 to 30 lie in the cells from 8 to 32.
        let pixels = [9, 9, 30, 30];
        assert!(stays(8, [8, 8, 32, 32], pixels));
        for beside in [
            [0, 8, 32, 32],
            [8, 0, 32, 32],
            [8, 8, 40, 32],
            [8, 8, 32, 40],
        ] {
            assert!(!stays(8, beside, pixels), "{beside:?}");
        }
        assert!(stays(1, pixels, pixels));
        assert!(!stays(1, [8, 9, 30, 30], pixels));
    }

    /// The largest area over a limit of six changes and a quarter of the
    /// frame, at 30 frames a second, given what each pixel of each frame does.
    fn largest(
        frames: u32,
        change: impl Fn(u32, usize, usize) -> Option<Direction>,
    ) -> Option<MovingArea> {
        over_the_limit(frames, change)
            .into_iter()
            .map(|(area, _)| area)
            .max_by_key(|area| area.pixels)
    }

    /// The largest area and the reach at each frame over the limit of [`largest`].
    fn over_the_limit(
        frames: u32,
        change: impl Fn(u32, usize, usize) -> Option<Direction>,
    ) -> Vec<(MovingArea, Reach)> {
        let rule = MovingRule {
            transition_limit: 6,
            area: ITU_R_BT1702_3.luminance_flash.area,
            region_pixels: (WIDTH * HEIGHT) as u64,
            window: None,
        };
        let mut flashes = MovingFlashes::new(rule, WIDTH, HEIGHT);
        (1..=frames)
            .filter_map(|number| {
                let transitions: Vec<_> = (0..WIDTH * HEIGHT)
                    .map(|pixel| change(number, pixel % WIDTH, pixel / WIDTH))
                    .collect();
                let mut cells = CellCounts::empty(WIDTH, HEIGHT, cell_side(WIDTH, HEIGHT));
                cells.add(WIDTH, 0, &transitions);
                let now = Moment {
                    number,
                    pts: i64::from(number),
                    window_from: number.saturating_sub(29).max(1),
                    merge_from: number,
                };
                let area = flashes.record(flashes.finder().find(&cells), now)?;
                Some((area, flashes.reach().expect("over the limit")))
            })
            .collect()
    }

    /// Brighter at every even one of the changes, darker at every odd one.
    fn in_turn(change: u32) -> Direction {
        if change.is_multiple_of(2) {
            Direction::Rising
        } else {
            Direction::Falling
        }
    }

    #[test]
    fn two_halves_that_flash_in_opposite_step_are_each_a_flash() {
        // The upper half of a patch of 180 columns brightens while its lower half darkens. The
        // patch moves 5 columns a frame. Each half covers 28.1% of the frame.
        let found = largest(21, |number, column, row| {
            let left = 5 * number as usize;
            let inside = (left..left + 180).contains(&column);
            let upper = u32::from(row < HEIGHT / 2);
            (number.is_multiple_of(3) && inside).then(|| in_turn(number / 3 + upper))
        });
        assert_eq!(found.map(|area| area.pixels), Some(180 * 80));
    }

    #[test]
    fn the_changes_a_row_goes_through_move_back_with_each_change() {
        // Changes 1 and 64 back from one that lies 70 back, and one too far back to matter.
        let mut its = Through::default();
        its.add(1, &Through::default());
        its.add(64, &Through::default());
        its.add(1_000, &Through::default());
        let mut all = Through::default();
        all.add(70, &its);
        let back: Vec<usize> = (1..=LONGEST_LINK).filter(|&back| all.has(back)).collect();
        assert_eq!(back, [70, 71, 134]);
        // A whole number of words back.
        let mut all = Through::default();
        all.add(128, &its);
        let back: Vec<usize> = (1..=LONGEST_LINK).filter(|&back| all.has(back)).collect();
        assert_eq!(back, [128, 129, 192]);
    }

    #[test]
    fn cells_that_touch_are_one_piece() {
        // Two arms, of cells that touch at their corners too, that meet in the
        // last row only, and a column apart from them.
        let picture = ["1..1...2", "1.3.4..2", "1....1..", "111111.."];
        let frame: Vec<u8> = picture
            .iter()
            .flat_map(|row| row.bytes())
            .map(|cell| if cell == b'.' { 0 } else { cell - b'0' })
            .collect();
        let pieces = Pieces::of(&frame, 8);
        let found: Vec<_> = pieces
            .found
            .iter()
            .map(|piece| (piece.pixels, piece.from, piece.to))
            .collect();
        assert_eq!(found, [(18, [0, 0], [6, 4]), (4, [7, 0], [8, 2])]);
        let patch = pieces.patch(&pieces.found[0], &frame, 8);
        assert_eq!(patch.cells[..12], [1, 0, 0, 1, 0, 0, 1, 0, 3, 0, 4, 0]);
        assert_eq!(patch.centre(18)[1], 256 * (8 + 2 * 2 + 6 * 3) / 18);
    }

    /// The area over the limit at each of `frames` from the frame numbered
    /// `first` on, when the count starts there. The counting window and the
    /// merge interval hold the given numbers of frames.
    fn counted_from(
        first: u32,
        frames: &[CellCounts],
        rule: MovingRule,
        (width, height): (usize, usize),
        [window, merge]: [u32; 2],
    ) -> Vec<Option<MovingArea>> {
        let mut flashes = MovingFlashes::new(rule, width, height);
        (1_u32..)
            .zip(frames)
            .skip(first as usize - 1)
            .map(|(number, cells)| {
                let since = |frames: u32| (number + 1).saturating_sub(frames).max(first);
                let now = Moment {
                    number,
                    pts: i64::from(number),
                    window_from: since(window),
                    merge_from: since(merge),
                };
                let parts = flashes.finder().find(cells);
                // A first frame has none before it to change from.
                flashes.record(if number == first { Vec::new() } else { parts }, now)
            })
            .collect()
    }

    /// Frames of 18 by 8 cells in which whole columns of cells, from the
    /// first given one up to the second, change at the given frames.
    fn columns_that_change(
        frames: usize,
        changes: &[(usize, Direction, core::ops::Range<usize>)],
    ) -> Vec<CellCounts> {
        let mut all = vec![CellCounts::empty(144, 64, 8); frames];
        for (number, direction, columns) in changes {
            let cells = &mut all[number - 1];
            let one_way = match direction {
                Direction::Rising => &mut cells.rising,
                Direction::Falling => &mut cells.falling,
            };
            for row in one_way.as_chunks_mut::<18>().0 {
                row[columns.clone()].fill(64);
            }
        }
        all
    }

    /// More than six changes over more than 3 of the 18 columns of
    /// [`columns_that_change`].
    const THREE_COLUMNS: MovingRule = MovingRule {
        transition_limit: 6,
        area: ITU_R_BT1702_3.luminance_flash.area,
        region_pixels: 12 * 8 * 64,
        window: None,
    };

    #[test]
    fn a_change_more_than_two_seconds_ago_decides_nothing() {
        use Direction::{Falling, Rising};
        let frames = columns_that_change(
            104,
            &[
                (34, Falling, 11..18),
                (52, Falling, 3..12),
                (55, Rising, 5..14),
                (59, Falling, 13..18),
                (60, Rising, 0..4),
                (61, Falling, 0..4),
                (62, Rising, 0..4),
                (63, Falling, 0..4),
                (74, Rising, 9..18),
                (83, Falling, 13..18),
                (92, Rising, 13..18),
                (94, Falling, 13..18),
                (96, Rising, 13..18),
                (98, Falling, 13..18),
                (100, Rising, 13..18),
            ],
        );
        let areas = |first| counted_from(first, &frames, THREE_COLUMNS, (144, 64), [30, 1]);
        let whole = areas(1);
        for from in 98..=104 {
            let first = from - 60;
            assert_eq!(areas(first)[60..], whole[from as usize - 1..], "{from}");
        }
    }

    #[test]
    fn a_change_counts_when_at_most_half_as_many_pixels_change_the_other_way() {
        // 8 columns brighten, and 4 columns between them and beside them darken, or a pixel more.
        let rising = Direction::Rising;
        let found = |darker: u8| {
            let mut frames = columns_that_change(
                1,
                &[
                    (1, rising, 0..6),
                    (1, rising, 7..9),
                    (1, Direction::Falling, 14..18),
                ],
            );
            frames[0].falling[6] += darker;
            MovingFlashes::new(THREE_COLUMNS, 144, 64)
                .finder()
                .find(&frames[0])
                .iter()
                .map(|part| (part.direction, part.pixels))
                .collect::<Vec<_>>()
        };
        // The pieces of 6 and of 4 columns count on their own, whatever the whole does. The piece
        // of 2 columns is within the area limit.
        let pieces = [(rising, 6 * 512), (Direction::Falling, 4 * 512)];
        assert_eq!(found(0), [&[(rising, 8 * 512)][..], &pieces].concat());
        assert_eq!(found(1), pieces);
    }

    #[test]
    fn a_change_beside_the_last_is_an_edge_when_the_last_could_have_moved_there() {
        use Direction::{Falling, Rising};
        // 4 columns change seven times in place. Before the fourth change, `beside` columns next
        // to them change the same way. More than half of 7 columns can lie in 4, but not of 8.
        let found = |beside: usize| {
            let frames = columns_that_change(
                25,
                &[
                    (2, Rising, 6..10),
                    (5, Falling, 6..10),
                    (8, Rising, 6..10),
                    (10, Falling, 10..10 + beside),
                    (11, Falling, 6..10),
                    (14, Rising, 6..10),
                    (17, Falling, 6..10),
                    (20, Rising, 6..10),
                ],
            );
            counted_from(1, &frames, THREE_COLUMNS, (144, 64), [30, 1])
                .iter()
                .any(Option::is_some)
        };
        assert!(!found(7));
        assert!(found(8));
    }

    #[test]
    fn a_flash_counts_at_thousands_of_frames_a_second() {
        use Direction::{Falling, Rising};
        // 4 of 18 columns change back and forth, on every frame or on every 1,000th, with 7,000
        // frames in the counting window.
        for every in [1, 1_000] {
            let changes: Vec<_> = (1..=7)
                .chain(8..=if every == 1 { 1_200 } else { 7 })
                .map(|change| {
                    let way = if change % 2 == 0 { Falling } else { Rising };
                    (1 + change * every, way, 2..6)
                })
                .collect();
            let last = changes.last().expect("seven changes").0;
            let frames = columns_that_change(last, &changes);
            let found = counted_from(1, &frames, THREE_COLUMNS, (144, 64), [7_000, 1]);
            let first = found.iter().position(Option::is_some);
            assert_eq!(first, Some(7 * every), "a change every {every} frames");
        }
    }

    #[test]
    fn a_count_that_starts_two_seconds_before_a_frame_says_the_same_of_it() {
        // Rectangles that light up, go dark, stay and move at random. A time range starts to read
        // two counting windows before its first frame.
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 33) as usize % below
        };
        let rule = MovingRule {
            transition_limit: 4,
            area: ITU_R_BT1702_3.luminance_flash.area,
            region_pixels: 128 * 128 / 4,
            window: None,
        };
        let mut over = 0;
        for _ in 0..400 {
            let quiet = 1 + random(5);
            let mut at = [random(12), random(12), 4 + random(8), 4 + random(8)];
            let mut way = [random(5), random(5)];
            let frames: Vec<CellCounts> = (0..120)
                .map(|_| {
                    let mut cells = CellCounts::empty(128, 128, 8);
                    if random(8) == 0 {
                        at = [random(12), random(12), 4 + random(8), 4 + random(8)];
                        way = [random(5), random(5)];
                    }
                    for axis in 0..2 {
                        at[axis] = (at[axis] + way[axis] + 14) % 16;
                    }
                    if random(quiet) == 0 {
                        let cell = |index: usize| {
                            let inside = |axis: usize, place: usize| {
                                (at[axis]..at[axis] + at[axis + 2]).contains(&place)
                            };
                            if inside(0, index % 16) && inside(1, index / 16) {
                                64
                            } else {
                                0
                            }
                        };
                        let changed: Vec<u8> = (0..256).map(cell).collect();
                        if random(2) == 0 {
                            cells.rising = changed;
                        } else {
                            cells.falling = changed;
                        }
                    }
                    cells
                })
                .collect();
            let areas = |first| counted_from(first, &frames, rule, (128, 128), [30, 3]);
            let whole = areas(1);
            over += whole.iter().flatten().count();
            for first in [20, 41] {
                let from = first as usize + 60;
                assert_eq!(areas(first)[60..], whole[from - 1..], "from frame {first}");
            }
        }
        assert!(over > 1_000, "{over} frames over the limit");
    }

    #[test]
    fn a_change_over_two_frames_counts_from_the_first() {
        // A still patch over half of the frame. Its seventh change comes 30 frames after the
        // first began, exactly one second, and 29 after the first went on.
        let changes = [2, 3, 8, 13, 18, 23, 28, 32];
        let found = |changes: &[u32]| {
            largest(32, |number, column, _| {
                let at = changes.iter().position(|&frame| frame == number)?;
                let order = u32::try_from(at.saturating_sub(1)).expect("a few changes");
                (column < WIDTH / 2).then(|| in_turn(order))
            })
        };
        assert_eq!(found(&changes), None);
        // One frame earlier, the first change lies inside the second.
        let earlier = [2, 3, 8, 13, 18, 23, 28, 31];
        assert_eq!(found(&earlier).map(|area| area.pixels), Some(160 * 160));
    }

    #[test]
    fn the_reach_holds_each_frame_of_a_change_over_two_frames() {
        // Seven changes of a patch over 40% of the frame, the first over two frames. In the
        // first of them the patch lies 32 rows higher.
        let changes = [2, 3, 8, 13, 18, 23, 28, 31];
        let found = over_the_limit(31, |number, column, row| {
            let at = changes.iter().position(|&frame| frame == number)?;
            let order = u32::try_from(at.saturating_sub(1)).expect("a few changes");
            let top = if number == 2 { 0 } else { 32 };
            (column < 160 && (top..top + 128).contains(&row)).then(|| in_turn(order))
        });
        let around = Bounds {
            left: 0,
            top: 0,
            right: 160,
            bottom: 160,
        };
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.pixels, 160 * 128);
        assert_eq!(found[0].1, Reach { around, side: 8 });
    }
}
