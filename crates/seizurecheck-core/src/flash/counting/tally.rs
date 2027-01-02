//! How many runs each pixel really has inside the counting window.
//!
//! A ring keeps no more runs than a verdict needs, so its count stops at one
//! more than the limit. While a rule set's count is at the limit or over it,
//! a tally adds the runs that start and drops the ones that leave the
//! window, and so counts on. It reads the starts the counter keeps, so its
//! number does not depend on the frame at which it begins.
//! A band of rows is tallied only while one of its pixels is near the limit.
//! Bit slices hold the whole count already, so a tally of them takes it over and
//! begins only over the limit.
//! See `docs/adr/0532-a-failure-reports-its-highest-count.md`.

use std::collections::VecDeque;

use super::{Counter, FrameNumber, RING_BLOCK, SPILL_BASE, SPILL_STARTS, STARTS};
use crate::bands::{BAND_ROWS, Bands};
use crate::flash::counting::Bounds;
use crate::flash::counting_bs::{BS_RING_W, BandCounts, bits_from, for_changed_frames, ge_u6};
use crate::flash::window::{COARSE_TILE, CoarseTiles, Integral};
use crate::rule_set::{AreaLimit, ISO_UNCOUNTED_RUNS};
use crate::viewing_condition::Window;

/// The bits of a pixel's count.
const PLANES: usize = 8;

/// The most runs a pixel can be tallied with.
const MOST: usize = (1 << PLANES) - 1;

/// The largest number of transitions that enough pixels have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CountFound {
    pub(crate) count: u32,
    /// Whether the real number can be higher.
    pub(crate) lower_bound: bool,
}

impl CountFound {
    /// This count, or `count` of a second reading when that is larger. The
    /// second one stops at `cap`, so from there on the real count can be
    /// higher than both.
    pub(crate) fn or_reading(self, count: u32, cap: u32) -> Self {
        Self {
            count: self.count.max(count),
            lower_bound: self.lower_bound || count >= cap,
        }
    }
}

/// The counter that holds the starts of attached blocks, with the bits of
/// the blocks that are detached from it, for each band.
pub(crate) type Parent<'a> = Option<(&'a Counter, &'a [Vec<u64>])>;

/// How many pixels have at least 1, 2, and so on runs. Below the number of runs a tally begins at,
/// only the pixels that have that many are in it.
#[derive(Clone, Debug, Default)]
pub(crate) struct PixelsPerCount {
    at_least: Vec<u64>,
    /// The pixels that can have more runs than they are counted with.
    unsure: u64,
    /// How many of those are counted with at least 1, 2, and so on runs.
    unsure_at_least: Vec<u64>,
}

impl PixelsPerCount {
    /// The largest count for which `supported` accepts the pixels that have
    /// at least that many runs.
    pub(crate) fn largest(&self, supported: impl Fn(u64) -> bool) -> CountFound {
        let count = self.at_least.partition_point(|&pixels| supported(pixels));
        let above = self.at_least.get(count).copied().unwrap_or(0);
        let known = self.unsure_at_least.get(count).copied().unwrap_or(0);
        CountFound {
            count: u32::try_from(count).expect("a count fits in 32 bits"),
            lower_bound: self.unsure > 0 && supported(above + self.unsure - known),
        }
    }
}

/// The tally of one band of rows.
#[derive(Clone, Debug, Default)]
struct BandTally {
    /// The newest frame taken in, or 0 while the band is not tallied.
    newest: FrameNumber,
    /// The counts of a counter in bit slices, which then are not in `counts`.
    taken: Option<Taken>,
    counts: Counts,
    /// The frames of the window with a start, oldest first, and the pixels
    /// that started one.
    starts: VecDeque<(FrameNumber, Vec<u64>)>,
    /// The pixels that had more than [`MOST`] runs since the tally began.
    /// Empty when there are none.
    unsure: Vec<u64>,
    /// The blocks with a pixel at the number of runs the tally begins at.
    near: Vec<usize>,
    /// The pixels of each block with that many.
    found: Vec<u64>,
    /// Masks of frames that have left the window, to be filled again.
    spare: Vec<Vec<u64>>,
    /// The pixels with at least 1, 2, and so on runs.
    at_least: Vec<u32>,
    unsure_pixels: u32,
    /// The unsure pixels with at least 1, 2, and so on runs.
    unsure_at_least: Vec<u32>,
}

/// How many runs each pixel of a band has, stored as bit planes: bit 0 of every count, then bit 1,
/// and so on. So each step does the same to every block of 64 pixels.
#[derive(Clone, Debug, Default)]
struct Counts {
    blocks: usize,
    /// Bit `b` of the counts of block `i` at `b * blocks + i`.
    planes: Vec<u64>,
    /// The planes from this one on are all zero. It never falls while the band is tallied.
    used: usize,
    /// What `add` and `subtract` carry from one plane to the next. After an `add` that returned
    /// true, the pixels that had [`MOST`] runs already.
    carry: Vec<u64>,
}

impl Counts {
    fn new(blocks: usize) -> Self {
        Self {
            blocks,
            planes: vec![0; PLANES * blocks],
            used: 0,
            carry: vec![0; blocks],
        }
    }

    /// Adds a run to the pixels in `mask`. Returns whether some had [`MOST`] runs already. Those
    /// keep that many and are in `carry`.
    fn add(&mut self, mask: &[u64]) -> bool {
        self.carry.copy_from_slice(mask);
        for (bit, plane) in self.planes.chunks_exact_mut(self.blocks).enumerate() {
            let mut left = 0;
            for (plane, carry) in plane.iter_mut().zip(&mut self.carry) {
                let next = *plane & *carry;
                *plane ^= *carry;
                *carry = next;
                left |= next;
            }
            self.used = self.used.max(bit + 1);
            if left == 0 {
                return false;
            }
        }
        for plane in self.planes.chunks_exact_mut(self.blocks) {
            for (plane, full) in plane.iter_mut().zip(&self.carry) {
                *plane |= full;
            }
        }
        true
    }

    /// Takes a run from the pixels in `mask`.
    fn subtract(&mut self, mask: &[u64]) {
        self.carry.copy_from_slice(mask);
        for plane in self.planes.chunks_exact_mut(self.blocks) {
            let mut left = 0;
            for (plane, borrow) in plane.iter_mut().zip(&mut self.carry) {
                let next = !*plane & *borrow;
                *plane ^= *borrow;
                *borrow = next;
                left |= next;
            }
            if left == 0 {
                return;
            }
        }
        debug_assert!(false, "every run taken away was added");
    }

    /// Takes a run from the pixels in `mask` of block `index`.
    fn subtract_in(&mut self, index: usize, mask: u64) {
        let mut borrow = mask;
        for plane in self.planes.chunks_exact_mut(self.blocks) {
            let next = !plane[index] & borrow;
            plane[index] ^= borrow;
            borrow = next;
            if borrow == 0 {
                return;
            }
        }
        debug_assert_eq!(borrow, 0, "every run taken away was added");
    }

    /// The pixels of block `index` with at least `runs` runs.
    fn at_least_in(&self, index: usize, runs: usize) -> u64 {
        if runs >> self.used != 0 {
            return 0;
        }
        (0..self.used).fold(u64::MAX, |found, bit| {
            let plane = self.planes[bit * self.blocks + index];
            if runs >> bit & 1 == 0 {
                plane | found
            } else {
                plane & found
            }
        })
    }

    /// Fills `found` with the pixels of each block with at least `runs` runs.
    fn at_least(&self, runs: usize, found: &mut Vec<u64>) {
        found.clear();
        if runs >> self.used != 0 {
            found.resize(self.blocks, 0);
            return;
        }
        found.resize(self.blocks, u64::MAX);
        let planes = self.planes.chunks_exact(self.blocks);
        for (bit, plane) in planes.take(self.used).enumerate() {
            if runs >> bit & 1 == 0 {
                for (found, plane) in found.iter_mut().zip(plane) {
                    *found |= plane;
                }
            } else {
                for (found, plane) in found.iter_mut().zip(plane) {
                    *found &= plane;
                }
            }
        }
    }

    /// Adds how many of the pixels in `mask` of block `index` have each count to `exactly`.
    fn split_by_count(&self, index: usize, mask: u64, exactly: &mut [u32; MOST + 1]) {
        let mut block = [0; PLANES];
        let block = &mut block[..self.used];
        for (bit, plane) in block.iter_mut().enumerate() {
            *plane = self.planes[bit * self.blocks + index];
        }
        split_by_count(block, mask, exactly);
    }
}

/// Adds how many of the pixels in `mask` have each count to `exactly`. Bit `b` of the counts of the
/// block is in `planes[b]`.
fn split_by_count(planes: &[u64], mask: u64, exactly: &mut [u32; MOST + 1]) {
    let mut left = mask;
    while left != 0 {
        // The pixels that have as many runs as the first one left.
        let first = left.trailing_zeros();
        let mut same = left;
        let mut count = 0;
        for (bit, plane) in planes.iter().enumerate() {
            let set = plane >> first & 1;
            count |= (set as usize) << bit;
            same &= plane ^ set.wrapping_sub(1);
        }
        exactly[count] += same.count_ones();
        left &= !same;
    }
}

/// The counts of a band whose counter keeps them in bit slices, as they stand at the newest frame
/// of the tally. The slices stand at the last frame of their batch, so the counts are taken over
/// once when it begins and then stepped from frame to frame with the starts the slices name. A
/// block that leaves the parent takes every start of the ring along, and it only comes back when
/// all of them are the same in both, so its counts go on as they are.
#[derive(Clone, Debug, Default)]
struct Taken {
    counts: BandCounts,
    /// The first frame of the window.
    from: FrameNumber,
}

/// Fills `at_least` with the pixels that have at least 1, 2, and so on runs,
/// from those that have `exactly` 0, 1, 2 and so on.
fn fill_at_least(at_least: &mut Vec<u32>, exactly: &[u32; MOST + 1]) {
    let highest = exactly.iter().rposition(|&pixels| pixels > 0);
    at_least.clear();
    at_least.extend_from_slice(&exactly[1..=highest.unwrap_or(0)]);
    let mut above = 0;
    for pixels in at_least.iter_mut().rev() {
        above += *pixels;
        *pixels = above;
    }
}

/// The pixels of a block with at least `runs` runs.
fn at_least_u6(counts: &[u64; 6], runs: usize) -> u64 {
    match u32::try_from(runs) {
        Ok(0) => u64::MAX,
        Ok(runs @ 1..=63) => ge_u6(counts, runs),
        _ => 0,
    }
}

impl BandTally {
    fn stop(&mut self) -> bool {
        let was_tallied = self.newest != 0;
        *self = Self::default();
        was_tallied
    }

    /// Takes in the frames after the newest one up to `frame`, whose window
    /// starts at `from`, and counts the pixels with at least `runs` runs.
    /// Returns whether any count can have changed.
    fn advance(
        &mut self,
        source: &BandStarts<'_>,
        frame: FrameNumber,
        from: FrameNumber,
        merge_from: Option<FrameNumber>,
        runs: usize,
    ) -> bool {
        if self.newest == frame {
            return false;
        }
        if merge_from.is_none() && source.slices_hold_the_window(frame, from) {
            return self.advance_taken(source, frame, from, runs);
        }
        if self.taken.is_some() {
            self.stop();
        }
        let next = self.newest + 1;
        let goes_on = self.newest != 0
            && self.newest < frame
            && (next == frame || merge_from.is_none() && source.holds_every_start_from(next));
        let mut changed = !goes_on;
        let first = if goes_on {
            next.max(from)
        } else {
            self.stop();
            self.counts = Counts::new(source.blocks);
            from
        };
        debug_assert!(
            source.holds_every_start_from(first),
            "a tally begins with every start of its window"
        );
        changed |= self.expire(from);
        let mut masks = vec![Vec::new(); (frame + 1 - first) as usize];
        source.collect(first, frame, &mut masks, &mut self.spare);
        for (number, mask) in (first..).zip(masks) {
            if !mask.is_empty() {
                changed = true;
                self.start(number, mask, merge_from.filter(|_| goes_on));
            }
        }
        self.newest = frame;
        if changed {
            self.count_pixels(runs);
        }
        changed
    }

    /// [`Self::advance`] for a counter whose bit slices hold every start of the window.
    fn advance_taken(
        &mut self,
        source: &BandStarts<'_>,
        frame: FrameNumber,
        from: FrameNumber,
        runs: usize,
    ) -> bool {
        let goes_on = self.taken.take().filter(|taken| {
            self.newest < frame
                && taken.from <= from
                && source.slices_hold_the_window(frame, taken.from)
        });
        let (taken, changed) = if let Some(mut taken) = goes_on {
            let mut changed = false;
            // A frame that is in neither window is left out of both steps.
            for joins in (self.newest + 1).max(from)..=frame {
                changed |= source.step_every(&mut taken.counts, joins, true);
            }
            for leaves in taken.from..from.min(self.newest + 1) {
                changed |= source.step_every(&mut taken.counts, leaves, false);
            }
            taken.from = from;
            (taken, changed)
        } else {
            self.stop();
            (source.take_counts(frame, from), true)
        };
        self.newest = frame;
        if changed {
            let mut exactly = [0; MOST + 1];
            self.near.clear();
            for index in 0..source.blocks {
                let counts = taken.counts.of(index);
                let near = at_least_u6(&counts, runs);
                if near != 0 {
                    self.near.push(index);
                    split_by_count(&counts, near, &mut exactly);
                }
            }
            fill_at_least(&mut self.at_least, &exactly);
        }
        self.taken = Some(taken);
        changed
    }

    /// Drops the runs that started before `from`.
    fn expire(&mut self, from: FrameNumber) -> bool {
        let mut changed = false;
        while self.starts.front().is_some_and(|&(date, _)| date < from) {
            let (_, mut mask) = self.starts.pop_front().expect("a dated mask");
            self.counts.subtract(&mask);
            mask.fill(0);
            self.spare.push(mask);
            changed = true;
        }
        changed
    }

    /// The pixels in `mask` start a run at `frame`. Where a run merges into
    /// the newest one in its direction not older than `merge_from`, that
    /// earlier one is dropped, as the ring does.
    fn start(&mut self, frame: FrameNumber, mut mask: Vec<u64>, merge_from: Option<FrameNumber>) {
        if let Some(merge_from) = merge_from {
            self.drop_merged(&mask, merge_from);
        }
        if self.counts.add(&mask) {
            self.unsure.resize(mask.len(), 0);
            let full = &self.counts.carry;
            for ((mask, unsure), full) in mask.iter_mut().zip(&mut self.unsure).zip(full) {
                *mask &= !full;
                *unsure |= full;
            }
        }
        self.starts.push_back((frame, mask));
    }

    /// Runs alternate in direction, so the newest run in the direction of a
    /// new one is the second newest of all.
    fn drop_merged(&mut self, mask: &[u64], merge_from: FrameNumber) {
        for (index, &starting) in mask.iter().enumerate() {
            let mut one_newer = 0;
            let mut left = starting;
            for (date, starts) in self.starts.iter_mut().rev() {
                if *date < merge_from || left == 0 {
                    break;
                }
                let here = starts[index] & left;
                let merged = here & one_newer;
                if merged != 0 {
                    starts[index] &= !merged;
                    self.counts.subtract_in(index, merged);
                    left &= !merged;
                }
                one_newer |= here;
            }
        }
    }

    /// Counts the pixels with `runs` runs or more. No result asks for fewer.
    fn count_pixels(&mut self, runs: usize) {
        let mut exactly = [0; MOST + 1];
        self.near.clear();
        self.counts.at_least(runs, &mut self.found);
        for (index, &near) in self.found.iter().enumerate() {
            if near != 0 {
                self.near.push(index);
                self.counts.split_by_count(index, near, &mut exactly);
            }
        }
        fill_at_least(&mut self.at_least, &exactly);
        if self.unsure.is_empty() {
            return;
        }
        exactly.fill(0);
        for (index, &unsure) in self.unsure.iter().enumerate() {
            self.counts.split_by_count(index, unsure, &mut exactly);
        }
        fill_at_least(&mut self.unsure_at_least, &exactly);
        self.unsure_pixels = self.unsure.iter().map(|word| word.count_ones()).sum();
    }

    /// The pixels of block `index` with at least `runs` runs, and with
    /// `unsure` also those that can have that many.
    fn members(&self, index: usize, runs: usize, unsure: bool) -> u64 {
        let counted = if let Some(taken) = &self.taken {
            at_least_u6(&taken.counts.of(index), runs)
        } else if index < self.counts.blocks {
            self.counts.at_least_in(index, runs)
        } else {
            0
        };
        let more = if unsure {
            self.unsure.get(index).copied().unwrap_or(0)
        } else {
            0
        };
        counted | more
    }
}

/// The starts one band of a counter holds.
struct BandStarts<'a> {
    counter: &'a Counter,
    parent: Option<(&'a Counter, &'a [u64])>,
    band: usize,
    first_pixel: usize,
    pixels: usize,
    blocks: usize,
}

impl<'a> BandStarts<'a> {
    /// The parent, where it holds the starts of `block`.
    fn parent_of(&self, block: usize) -> Option<&'a Counter> {
        self.parent
            .filter(|(_, detached)| detached[block / 64] >> (block % 64) & 1 == 0)
            .map(|(parent, _)| parent)
    }

    /// The counter, and the one that holds the starts of the blocks attached to it. The second
    /// value says which of the two it is.
    fn counters(&self) -> impl Iterator<Item = (&'a Counter, bool)> {
        let parent = self.parent.map(|(parent, _)| (parent, true));
        core::iter::once((self.counter, false)).chain(parent)
    }

    /// Whether bit slices name every start of the window from `from` to `frame`, which can then
    /// be counted in 6 bits. Nothing is in [`super::fallen`] then, since only a counter that is
    /// still packed goes over to slices.
    fn slices_hold_the_window(&self, frame: FrameNumber, from: FrameNumber) -> bool {
        debug_assert!(
            self.counter.bs.is_empty() || self.counter.fallen.band(self.band).is_none(),
            "a counter with slices dropped no start"
        );
        frame - from < 63
            && self
                .counters()
                .all(|(counter, _)| counter.bs.get(self.band).is_some())
            && self.holds_every_start_from(from)
    }

    /// Adds the runs that start at `frame` to `counts`, or takes them away: those of the blocks
    /// whose starts `counter` holds, the parent or not. Gives whether there were any.
    fn step(
        &self,
        counts: &mut BandCounts,
        (counter, is_parent): (&Counter, bool),
        frame: FrameNumber,
        adds: bool,
    ) -> bool {
        // The blocks that left the parent have their starts in the counter itself.
        let wanted = |first: usize| match self.parent {
            Some((_, detached)) => {
                let detached = bits_from(detached, first);
                if is_parent { !detached } else { detached }
            }
            None => !0,
        };
        let band = &counter.bs[self.band];
        if adds {
            counts.step::<true>(band, frame, wanted)
        } else {
            counts.step::<false>(band, frame, wanted)
        }
    }

    /// [`Self::step`] with the starts of every block.
    fn step_every(&self, counts: &mut BandCounts, frame: FrameNumber, adds: bool) -> bool {
        self.counters().fold(false, |changed, counter| {
            self.step(counts, counter, frame, adds) | changed
        })
    }

    /// The counts of the window from `from` to `frame`.
    fn take_counts(&self, frame: FrameNumber, from: FrameNumber) -> Taken {
        let mut counts = BandCounts::new((0..self.blocks).map(|block| {
            let source = self.parent_of(block).unwrap_or(self.counter);
            source.bs[self.band].core[block].cnt
        }));
        for counter in self.counters() {
            let band = &counter.0.bs[self.band];
            let stands_at = (band.last_now, band.cur_wf);
            for_changed_frames(stands_at, (frame, from), |changed, joins| {
                self.step(&mut counts, counter, changed, joins);
            });
        }
        Taken { counts, from }
    }

    /// Whether the counter can name every start from frame `from` on. An
    /// unpacked one can: what its rings dropped inside the window is in
    /// [`super::fallen`].
    fn holds_every_start_from(&self, from: FrameNumber) -> bool {
        let one = |counter: &Counter| {
            let last = match counter.bs.get(self.band) {
                Some(band) => band.last_now,
                None => counter.last_recorded_frame,
            };
            let back = last.saturating_sub(from) as usize;
            let kept = if counter.is_bitsliced() {
                BS_RING_W
            } else if counter.direct == 1 && counter.spill_valid {
                super::SPILL_LIMIT as usize
            } else if counter.direct == 1 {
                STARTS.count_ones() as usize
            } else {
                usize::MAX
            };
            back < kept
        };
        one(self.counter) && self.parent.is_none_or(|(parent, _)| one(parent))
    }

    /// Marks in `masks` the pixels that start a run at each of the frames
    /// `first..=last`. The mask of a frame without one stays empty.
    /// The others are taken from `spare`, whose masks are all zero.
    fn collect(
        &self,
        first: FrameNumber,
        last: FrameNumber,
        masks: &mut [Vec<u64>],
        spare: &mut Vec<Vec<u64>>,
    ) {
        let mut mark = |block: usize, date: FrameNumber, bits: u64| {
            let mask = &mut masks[(date - first) as usize];
            if mask.is_empty() {
                *mask = spare.pop().unwrap_or_default();
                mask.resize(self.blocks, 0);
            }
            mask[block] |= bits;
        };
        if let Some(fallen) = self.counter.fallen.band(self.band) {
            for (date, blocks) in fallen.between(first, last) {
                for (block, &bits) in blocks.iter().enumerate().filter(|&(_, &bits)| bits != 0) {
                    mark(block, date, bits);
                }
            }
        }
        let parent = self.parent.map(|(parent, _)| parent);
        let mut all_sliced = true;
        for (counter, is_parent) in [(Some(self.counter), false), (parent, true)] {
            let Some(counter) = counter else { continue };
            let Some(band) = counter.bs.get(self.band) else {
                all_sliced = false;
                continue;
            };
            for date in first..=last {
                band.for_each_block_with_starts(date, |block, bits| {
                    if self.parent_of(block).is_some() == is_parent {
                        mark(block, date, bits);
                    }
                });
            }
        }
        // Every start was marked above.
        if all_sliced {
            return;
        }
        for block in 0..self.blocks {
            let source = self.parent_of(block).unwrap_or(self.counter);
            if source.bs.get(self.band).is_some() {
                continue;
            }
            if source.heads.is_empty() || source.block_newest[self.band][block] < first {
                continue;
            }
            let base = self.first_pixel + block * RING_BLOCK;
            let len = (self.pixels - block * RING_BLOCK).min(RING_BLOCK);
            let every = u64::MAX >> (RING_BLOCK - len);
            let uniform = source.uniform[self.band][block];
            for bit in 0..if uniform { 1 } else { len } {
                let bits = if uniform { every } else { 1 << bit };
                source.for_each_start(base + bit, first, last, |date| mark(block, date, bits));
            }
        }
    }
}

impl Counter {
    /// Calls `each` with the frames from `first` to `last` at which `pixel`
    /// started a run the ring still names.
    pub(super) fn for_each_start(
        &self,
        pixel: usize,
        first: FrameNumber,
        last: FrameNumber,
        mut each: impl FnMut(FrameNumber),
    ) {
        let slot = self.heads[pixel];
        let newest = slot.head.frame();
        if newest < first {
            return;
        }
        if self.direct == 0 {
            if newest <= last {
                each(newest);
            }
            for place in &self.places[1..] {
                let date = place[pixel].frame();
                if date < first {
                    break;
                }
                if date <= last {
                    each(date);
                }
            }
            return;
        }
        let spill = self.spill.get(pixel).copied().unwrap_or(0) & SPILL_STARTS;
        // Without its lowest bit the word holds the last transition instead
        // of the starts, and the spill word starts at the newest run.
        let mut starts = if slot.last.0 & 1 == 0 {
            u64::from(spill) | 1
        } else {
            u64::from(spill) << SPILL_BASE | u64::from(slot.last.0 & STARTS)
        };
        while starts != 0 {
            let date = newest.saturating_sub(starts.trailing_zeros());
            if date < first {
                break;
            }
            if date <= last {
                each(date);
            }
            starts &= starts - 1;
        }
    }

    /// How many pixels have at least 1, 2, and so on runs before merging,
    /// where ISO 9241-391 counts those too and merging changed any.
    pub(crate) fn pixels_per_plain_count(&self) -> Option<PixelsPerCount> {
        let plain = self.iso.as_ref().filter(|_| self.has_merged())?;
        let mut at_least = vec![0; ISO_UNCOUNTED_RUNS as usize];
        for &count in &plain.counts {
            if count < ISO_UNCOUNTED_RUNS {
                at_least[count as usize] += 1;
            }
        }
        at_least.remove(0);
        let mut above = 0;
        for pixels in at_least.iter_mut().rev() {
            above += *pixels;
            *pixels = above;
        }
        Some(PixelsPerCount {
            at_least,
            ..PixelsPerCount::default()
        })
    }
}

/// The largest count in a window of one size.
#[derive(Clone, Copy, Debug)]
struct InWindow {
    window: Window,
    area: AreaLimit,
    found: CountFound,
    /// Whether the tally still is the one it was found in.
    holds: bool,
}

/// The tallies of the bands of a frame.
#[derive(Clone, Debug, Default)]
pub(crate) struct RunTally {
    /// The newest frame counted.
    frame: FrameNumber,
    bands: Vec<BandTally>,
    /// The last count that each window and area limit gave.
    in_windows: Vec<InWindow>,
    integral: Integral,
    /// How often a window of some count was looked for.
    #[cfg(test)]
    tries: usize,
    /// The blocks of 64 pixels read for that.
    #[cfg(test)]
    blocks_read: usize,
}

impl RunTally {
    /// Lets go of a tally that did not go on up to the frame before
    /// `frame`. It would begin anew there.
    pub(crate) fn drop_before(&mut self, frame: FrameNumber) {
        if self.frame != 0 && self.frame + 1 < frame {
            *self = Self::default();
        }
    }

    /// Counts the runs of `counter` up to `frame`, whose window starts at
    /// `from`. Only the bands with a pixel of at least `runs` runs are
    /// tallied, the others hold no pixel over the limit.
    #[expect(
        clippy::too_many_arguments,
        reason = "the frame's counting and merging windows and the counters that hold its starts"
    )]
    pub(crate) fn advance(
        &mut self,
        counter: &Counter,
        parent: Parent<'_>,
        frame: FrameNumber,
        from: FrameNumber,
        merge_from: Option<FrameNumber>,
        runs: usize,
        bands: &Bands,
    ) {
        self.frame = frame;
        let band_pixels = bands.width() * BAND_ROWS;
        self.bands
            .resize_with(counter.pixels.div_ceil(band_pixels), BandTally::default);
        let mut changed = false;
        let mut jobs = Vec::new();
        for (band, tally) in self.bands.iter_mut().enumerate() {
            if !counter.band_active_at(band, runs - 1, from) {
                changed |= tally.stop();
                continue;
            }
            let first_pixel = band * band_pixels;
            let pixels = (counter.pixels - first_pixel).min(band_pixels);
            let source = BandStarts {
                counter,
                parent: parent.map(|(parent, detached)| (parent, &detached[band][..])),
                band,
                first_pixel,
                pixels,
                blocks: pixels.div_ceil(RING_BLOCK),
            };
            jobs.push((tally, source));
        }
        changed |= bands
            .run(jobs, |(tally, source)| {
                tally.advance(&source, frame, from, merge_from, runs)
            })
            .contains(&true);
        if changed {
            for in_window in &mut self.in_windows {
                in_window.holds = false;
            }
        }
    }

    /// The pixels of the frame with at least 1, 2, and so on runs.
    pub(crate) fn pixels_per_count(&self) -> PixelsPerCount {
        let highest = self.bands.iter().map(|band| band.at_least.len()).max();
        let mut whole = PixelsPerCount {
            at_least: vec![0; highest.unwrap_or(0)],
            unsure: 0,
            unsure_at_least: vec![0; highest.unwrap_or(0)],
        };
        for band in &self.bands {
            for (sum, &pixels) in whole.at_least.iter_mut().zip(&band.at_least) {
                *sum += u64::from(pixels);
            }
            for (sum, &pixels) in whole.unsure_at_least.iter_mut().zip(&band.unsure_at_least) {
                *sum += u64::from(pixels);
            }
            whole.unsure += u64::from(band.unsure_pixels);
        }
        whole
    }

    /// The largest count that some window holds on enough pixels to exceed
    /// `area`, a share of that window.
    pub(crate) fn largest_in_window(
        &mut self,
        window: Window,
        area: AreaLimit,
        frame_height: usize,
        bands: &Bands,
    ) -> CountFound {
        let known = self
            .in_windows
            .iter()
            .position(|known| known.window == window && known.area == area);
        let last = known.map(|at| self.in_windows[at]);
        if let Some(last) = last.filter(|last| last.holds) {
            return last.found;
        }
        let exceeds = |pixels: u32| area.is_exceeded(u64::from(pixels), window.field_pixels());
        let whole = self.pixels_per_count();
        let mut holds =
            |runs, unsure| self.any_window(window, runs, unsure, &exceeds, frame_height, bands);
        // No window holds more pixels than the frame.
        let most = whole.largest(|pixels| area.is_exceeded(pixels, window.field_pixels()));
        let mut low = 0;
        let mut high = most.count;
        // The count of the frame before is nearly always right, and the next one is not. A first
        // frame begins with the highest, as most flashes cover their area with one count.
        let mut probe = last.map_or(high, |last| last.found.count.clamp(1, high.max(1)));
        let mut beside = last.is_some();
        while low < high {
            if holds(probe, false) {
                low = probe;
            } else {
                high = probe - 1;
            }
            probe = if !beside {
                low + (high - low).div_ceil(2)
            } else if low == probe {
                low + 1
            } else {
                high
            };
            beside = false;
        }
        let found = CountFound {
            count: low,
            lower_bound: whole.unsure > 0 && holds(low + 1, true),
        };
        let in_window = InWindow {
            window,
            area,
            found,
            holds: true,
        };
        match known {
            Some(at) => self.in_windows[at] = in_window,
            None => self.in_windows.push(in_window),
        }
        found
    }

    /// Whether some window holds enough pixels with at least `runs` runs for
    /// `exceeds`, with `unsure` counting also those that can have that many.
    fn any_window(
        &mut self,
        window: Window,
        runs: u32,
        unsure: bool,
        exceeds: &(impl Fn(u32) -> bool + Sync),
        frame_height: usize,
        bands: &Bands,
    ) -> bool {
        let frame_width = bands.width();
        let runs = runs as usize;
        let Window { width, height, .. } = window;
        #[cfg(test)]
        {
            self.tries += 1;
            self.blocks_read += self
                .bands
                .iter()
                .filter(|tally| unsure || tally.at_least.len() >= runs)
                .map(|tally| {
                    if unsure {
                        tally.counts.blocks
                    } else {
                        tally.near.len()
                    }
                })
                .sum::<usize>();
        }
        let tile_columns = frame_width.div_ceil(COARSE_TILE);
        let mut tiles = vec![0; self.bands.len() * tile_columns];
        let jobs = self
            .bands
            .iter()
            .zip(tiles.chunks_exact_mut(tile_columns))
            .filter(|(tally, _)| unsure || tally.at_least.len() >= runs)
            .collect();
        bands.run(jobs, |(tally, tiles): (&BandTally, &mut [u32])| {
            tally.add_tiles(frame_width, runs, unsure, tiles);
        });
        let tiles = CoarseTiles::from_flat_counts(frame_width, frame_height, &tiles);
        if let Some(decided) = tiles.any_window_exceeds(width, height, exceeds) {
            return decided;
        }
        let Some(crop) = tiles.candidate_pixels_any_exceeds(width, height, exceeds) else {
            return false;
        };
        let Bounds {
            left,
            top,
            right,
            bottom,
        } = crop;
        let tallies = &self.bands;
        self.integral.fill_coords(
            (right - left) as usize,
            (bottom - top) as usize,
            bands,
            |x, y| {
                let row = y + top as usize;
                let pixel = row % BAND_ROWS * frame_width + x + left as usize;
                let block = tallies[row / BAND_ROWS].members(pixel / RING_BLOCK, runs, unsure);
                block >> (pixel % RING_BLOCK) & 1 != 0
            },
        );
        self.integral
            .any_window_exceeds(width, height, None, bands, exceeds)
    }
}

impl BandTally {
    /// Adds to `tiles` how many pixels of each tile of the band have at least `runs` runs.
    fn add_tiles(&self, width: usize, runs: usize, unsure: bool, tiles: &mut [u32]) {
        let mut add = |index: usize| {
            let members = self.members(index, runs, unsure);
            let first = index * RING_BLOCK;
            if width.is_multiple_of(RING_BLOCK) {
                let tile = first % width / COARSE_TILE;
                for (part, count) in tiles[tile..tile + RING_BLOCK / COARSE_TILE]
                    .iter_mut()
                    .enumerate()
                {
                    *count += (members >> (part * COARSE_TILE) & 0xffff).count_ones();
                }
                return;
            }
            let mut left = members;
            while left != 0 {
                let pixel = first + left.trailing_zeros() as usize;
                tiles[pixel % width / COARSE_TILE] += 1;
                left &= left - 1;
            }
        };
        if unsure {
            for index in 0..self.counts.blocks {
                add(index);
            }
        } else {
            for &index in &self.near {
                add(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::counting::{BandRecordPlan, TwinBandBits, TwinDepScratch};
    use crate::flash::detection::Direction;

    /// The most runs the deep rings below hold.
    const DEEP: u32 = 40;

    #[test]
    fn a_reading_that_stopped_at_its_cap_makes_the_count_a_lower_bound() {
        let sampled = |count| CountFound {
            count,
            lower_bound: false,
        };
        let either = |found: CountFound, count| {
            let found = found.or_reading(count, 7);
            (found.count, found.lower_bound)
        };
        assert_eq!(either(sampled(8), 6), (8, false));
        assert_eq!(either(sampled(5), 6), (6, false));
        assert_eq!(either(sampled(5), 7), (7, true));
        assert_eq!(either(sampled(8), 7), (8, true));
        let stopped = CountFound {
            count: 4,
            lower_bound: true,
        };
        assert_eq!(either(stopped, 6), (6, true));
    }

    /// Pseudorandom transitions of `pixels` pixels at each of `frames`
    /// frames: some pixels change nearly every frame, some seldom, and the
    /// first ones not at all in the first half. All pixels of every fifth
    /// block of a band change together, and so do those of the short block
    /// at the end of a band of 131 columns.
    fn random_transitions(
        width: usize,
        pixels: usize,
        frames: usize,
    ) -> Vec<Vec<Option<Direction>>> {
        let mut seed = 0x2545_f491_4f6c_dd1d_u64;
        (0..frames)
            .map(|frame| {
                let mut transitions: Vec<_> = (0..pixels)
                    .map(|pixel| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        let still = pixel < pixels / 3 && frame < frames / 2;
                        if still || seed % 8 < (pixel / 64 % 8) as u64 {
                            None
                        } else if seed >> 32 & 1 == 0 {
                            Some(Direction::Rising)
                        } else {
                            Some(Direction::Falling)
                        }
                    })
                    .collect();
                for band in transitions.chunks_mut(width * BAND_ROWS) {
                    for block in band.chunks_mut(RING_BLOCK).skip(2).step_by(5) {
                        block.fill(block[0]);
                    }
                }
                transitions
            })
            .collect()
    }

    #[test]
    fn counts_in_planes_add_and_take_away_like_a_number_for_each_pixel() {
        let blocks = 5;
        let mut counts = Counts::new(blocks);
        let mut numbers = vec![0_usize; blocks * 64];
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut fullest = 0;
        // Up past the most a pixel can be counted with, down again, and the same once more.
        for step in 0..1300 {
            let up = !(400..550).contains(&step) && step < 900;
            let mask: Vec<u64> = (0..blocks)
                .map(|block| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    // The first block changes at every step, the last one never.
                    [u64::MAX, seed | seed >> 9, seed, seed & seed >> 9, 0][block]
                })
                .collect();
            let bit = |pixel: usize| mask[pixel / 64] >> (pixel % 64) & 1 != 0;
            if up {
                let full: Vec<_> = (0..numbers.len())
                    .map(|pixel| bit(pixel) && numbers[pixel] == MOST)
                    .collect();
                assert_eq!(counts.add(&mask), full.contains(&true), "step {step}");
                if full.contains(&true) {
                    fullest += 1;
                    for (pixel, &full) in full.iter().enumerate() {
                        let carried = counts.carry[pixel / 64] >> (pixel % 64) & 1 != 0;
                        assert_eq!(carried, full, "pixel {pixel} at step {step}");
                    }
                }
                for (pixel, number) in numbers.iter_mut().enumerate() {
                    *number = MOST.min(*number + usize::from(bit(pixel)));
                }
            } else {
                let mut held = vec![0; blocks];
                for (pixel, number) in numbers.iter_mut().enumerate() {
                    if bit(pixel) && *number > 0 {
                        *number -= 1;
                        held[pixel / 64] |= 1 << (pixel % 64);
                    }
                }
                if step % 2 == 0 {
                    counts.subtract(&held);
                } else {
                    for (index, &mask) in held.iter().enumerate() {
                        counts.subtract_in(index, mask);
                    }
                }
            }
            let mut found = Vec::new();
            for runs in [1, 6, 7, 31, 32, 200, MOST, MOST + 1] {
                counts.at_least(runs, &mut found);
                for (index, &found) in found.iter().enumerate() {
                    let expected = (0..64)
                        .filter(|bit| numbers[index * 64 + bit] >= runs)
                        .fold(0, |all, bit| all | 1 << bit);
                    assert_eq!(found, expected, "{runs} runs in block {index} at {step}");
                    assert_eq!(counts.at_least_in(index, runs), expected);
                }
            }
            let mut exactly = [0; MOST + 1];
            let mut expected = [0; MOST + 1];
            for index in 0..blocks {
                counts.split_by_count(index, seed, &mut exactly);
            }
            for (pixel, &number) in numbers.iter().enumerate() {
                expected[number] += u32::from(seed >> (pixel % 64) & 1 != 0);
            }
            assert_eq!(exactly, expected, "step {step}");
        }
        assert!(fullest > 50, "{fullest}");
    }

    #[test]
    fn a_pixel_with_too_many_runs_leaves_nothing_behind_when_they_leave_the_window() {
        let mut band = BandTally {
            counts: Counts::new(2),
            ..BandTally::default()
        };
        // In the second block one pixel starts a run at each of 300 frames and one at every
        // second frame.
        for frame in 1..=300 {
            band.start(
                frame,
                vec![0, if frame % 2 == 0 { 0b11 } else { 0b01 }],
                None,
            );
        }
        band.count_pixels(6);
        assert_eq!(band.unsure, [0, 0b01]);
        assert_eq!(band.unsure_pixels, 1);
        assert_eq!(band.at_least.len(), 255);
        assert_eq!((band.at_least[149], band.at_least[150]), (2, 1));

        // The runs past the most were not counted, so none of them is taken away.
        band.expire(101);
        band.count_pixels(6);
        assert_eq!(band.at_least.len(), 155);
        assert_eq!((band.at_least[99], band.at_least[100]), (2, 1));
        assert_eq!(band.unsure_at_least.len(), 155);
        band.expire(301);
        band.count_pixels(6);
        assert_eq!(band.at_least, [0; 0]);
        assert_eq!(band.counts.planes, [0; 2 * PLANES]);
        assert_eq!(band.unsure_pixels, 1);
    }

    #[test]
    fn a_block_that_is_not_detached_is_counted_with_the_starts_of_the_parent() {
        // A row of the wider picture has more than 64 blocks.
        for (width, sliced) in [(128, false), (128, true), (4160, true)] {
            let pixels = width * 18;
            let bands = Bands::new(width);
            let columns = u32::try_from(width).expect("a width");
            let counters = || {
                let rings = Counter::new(columns, pixels, &[6], None).compact(&[6], false);
                (rings, Counter::new(columns, pixels, &[DEEP], None))
            };
            let mut twins = [counters(), counters()];
            let mut frames = random_transitions(width, pixels, 60);
            let of_parent = frames.split_off(30);
            for ((rings, deep), transitions) in twins.iter_mut().zip([frames, of_parent]) {
                for (number, transitions) in (1..).zip(transitions) {
                    let from = FrameNumber::saturating_sub(number, 24).max(1);
                    rings.record(&transitions, None, number, from, None, &bands);
                    rings.settle_the_last_place(&bands);
                    deep.record(&transitions, None, number, from, None, &bands);
                }
                // Not earlier: a counter gives up its bit slices to record a single frame.
                if sliced {
                    rings.enable_or_convert_bitsliced(&bands, 6);
                }
                assert_eq!(rings.bs.is_empty(), !sliced);
            }
            let [(rings, deep), (parent, parent_deep)] = &twins;
            // Two of three blocks are detached.
            let detached: Vec<Vec<u64>> = (0..pixels.div_ceil(width * BAND_ROWS))
                .map(|_| vec![0x6db6_db6d_b6db_6db6; (width * BAND_ROWS / 64).div_ceil(64)])
                .collect();
            let mut tally = RunTally::default();
            tally.advance(rings, Some((parent, &detached)), 30, 6, None, 6, &bands);

            let own = runs_of_pixels(deep, 6, width);
            let of_the_parent = runs_of_pixels(parent_deep, 6, width);
            let mut expected = vec![0; DEEP as usize];
            for pixel in 0..pixels {
                let block = pixel % (width * BAND_ROWS) / 64;
                let is_detached = detached[0][block / 64] >> (block % 64) & 1 != 0;
                let runs = if is_detached {
                    own[pixel]
                } else {
                    of_the_parent[pixel]
                };
                for expected in &mut expected[..runs as usize] {
                    *expected += 1;
                }
            }
            let found = tally.pixels_per_count();
            assert!(expected[7] > 0, "{width}, {sliced}");
            for (above, &pixels) in expected.iter().enumerate().skip(6) {
                assert_eq!(
                    found.at_least.get(above).copied().unwrap_or(0),
                    pixels,
                    "more than {above} runs, {width}, {sliced}"
                );
            }
        }
    }

    fn deep_counts(deep: &Counter, from: FrameNumber, bands: &Bands) -> Vec<u64> {
        (1..=DEEP as usize)
            .map(|runs| deep.flash_area_as_applied(runs, from, bands).pixels)
            .collect()
    }

    #[test]
    fn a_tally_counts_what_rings_with_enough_places_hold() {
        for width in [128, 131] {
            for (window, merge, packed) in [
                (25, None, true),
                (25, None, false),
                (38, None, false),
                (25, Some(2), false),
                (25, Some(4), false),
            ] {
                let pixels = width * 35;
                let bands = Bands::new(width);
                let columns = u32::try_from(width).expect("a width");
                let mut rings = Counter::new(columns, pixels, &[6], None);
                if packed {
                    rings = rings.compact(&[6], false);
                }
                let mut deep = Counter::new(columns, pixels, &[DEEP], None);
                let mut tally = RunTally::default();
                let mut highest = 0;
                for (number, transitions) in (1..).zip(random_transitions(width, pixels, 90)) {
                    let from = FrameNumber::saturating_sub(number, window - 1).max(1);
                    let merge_from =
                        merge.map(|frames| FrameNumber::saturating_sub(number, frames).max(1));
                    rings.record(&transitions, None, number, from, merge_from, &bands);
                    rings.settle_the_last_place(&bands);
                    deep.record(&transitions, None, number, from, merge_from, &bands);
                    tally.advance(&rings, None, number, from, merge_from, 6, &bands);

                    let expected = deep_counts(&deep, from, &bands);
                    let found = tally.pixels_per_count();
                    for (above, &pixels) in expected.iter().enumerate().skip(6) {
                        assert_eq!(
                            found.at_least.get(above).copied().unwrap_or(0),
                            pixels,
                            "more than {above} runs at frame {number}, {window}, {merge:?}"
                        );
                    }
                    let count = found.largest(|pixels| pixels > 100);
                    let most = expected.partition_point(|&pixels| pixels > 100);
                    if most > 6 {
                        assert_eq!((count.count as usize, count.lower_bound), (most, false));
                    }
                    highest = highest.max(most);
                }
                assert!(highest > 7, "{highest}, {window}, {merge:?}");
            }
        }
    }

    #[test]
    fn a_tally_counts_the_same_whenever_it_begins_and_however_the_starts_are_kept() {
        // The rings are unpacked from the first frame on, or when the window grows past the
        // packed starts, or from bit slices at frame 27.
        for (width, packed, sliced, grows) in [
            (128, false, false, false),
            (131, false, false, false),
            (128, true, false, true),
            (131, true, false, true),
            (128, true, true, false),
        ] {
            let pixels = width * 35;
            let bands = Bands::new(width);
            let columns = u32::try_from(width).expect("a width");
            let mut rings = Counter::new(columns, pixels, &[6], None);
            if packed {
                rings = rings.compact(&[6], false);
            }
            if sliced {
                rings.enable_or_convert_bitsliced(&bands, 1);
            }
            let mut deep = Counter::new(columns, pixels, &[DEEP], None);
            let mut highest = 0;
            for (number, transitions) in (1..).zip(random_transitions(width, pixels, 70)) {
                let window = if grows && number > 25 { 38 } else { 25 };
                let from = FrameNumber::saturating_sub(number, window - 1).max(1);
                rings.record(&transitions, None, number, from, None, &bands);
                rings.settle_the_last_place(&bands);
                deep.record(&transitions, None, number, from, None, &bands);
                let mut tally = RunTally::default();
                tally.advance(&rings, None, number, from, None, 6, &bands);

                let expected = deep_counts(&deep, from, &bands);
                let found = tally.pixels_per_count();
                for (above, &pixels) in expected.iter().enumerate().skip(6) {
                    assert_eq!(
                        found.at_least.get(above).copied().unwrap_or(0),
                        pixels,
                        "more than {above} runs at frame {number}, {width}, {packed}, {sliced}"
                    );
                }
                let count = found.largest(|pixels| pixels > 100);
                assert!(!count.lower_bound, "frame {number}");
                highest = highest.max(count.count);
            }
            assert!(highest > 7, "{highest}, {width}, {packed}, {sliced}");
        }
    }

    /// How many pixels have at least 1, 2 and so on runs in the window from `from` to the last of
    /// `frames`, found pixel by pixel. A run ends where the other direction begins, or when
    /// its last transition has left the window.
    fn at_least_one_by_one(
        frames: &[Vec<Option<Direction>>],
        window_from: &[FrameNumber],
    ) -> Vec<u64> {
        let newest = FrameNumber::try_from(frames.len()).expect("a frame number");
        let from = |number: FrameNumber| window_from[number as usize - 1];
        let mut at_least = vec![0; 64];
        for pixel in 0..frames[0].len() {
            let mut last: Option<(FrameNumber, Direction)> = None;
            let mut runs = 0;
            for (number, transitions) in (1..).zip(frames) {
                let Some(direction) = transitions[pixel] else {
                    continue;
                };
                let goes_on =
                    last.is_some_and(|(at, before)| before == direction && at >= from(number));
                runs += usize::from(!goes_on && number >= from(newest));
                last = Some((number, direction));
            }
            for pixels in &mut at_least[..runs] {
                *pixels += 1;
            }
        }
        at_least
    }

    /// Records the band of a count and of its twin in one batch. Gives how many blocks of the twin
    /// went back to the parent before.
    fn record_twins(
        [parents, twins]: [&mut Counter; 2],
        detached: &mut [u64],
        [of_parent, of_twin]: [&[Vec<Option<Direction>>]; 2],
        first: FrameNumber,
        window_from: &[FrameNumber],
        bands: &Bands,
    ) -> usize {
        let last = first + FrameNumber::try_from(of_parent.len()).expect("a batch") - 1;
        let from = |number: FrameNumber| window_from[number as usize - 1];
        let bits = |transitions: &[Option<Direction>], way: Direction| -> Vec<u64> {
            let blocks = transitions.chunks(RING_BLOCK);
            let word = |pixels: &[Option<Direction>]| {
                let found = pixels.iter().map(|&found| u64::from(found == Some(way)));
                found
                    .enumerate()
                    .fold(0, |word, (bit, found)| word | found << bit)
            };
            blocks.map(word).collect()
        };
        let mut scratch = TwinDepScratch::default();
        let mut plans = Vec::new();
        let (mut parent_rings, mut twin_rings) =
            (parents.band_rings_raw(bands), twins.band_rings_raw(bands));
        let (parent, twin) = (&mut parent_rings[0], &mut twin_rings[0]);
        parent.begin_batch_frames(first, last, from(first));
        twin.begin_batch_frames(first, last, from(first));
        let back = parent.try_reattach_detached_blocks_bs(twin, detached, from(first));
        for (number, (of_parent, of_twin)) in (first..).zip(of_parent.iter().zip(of_twin)) {
            let ways = [Direction::Rising, Direction::Falling];
            let [rise, fall] = ways.map(|way| bits(of_parent, way));
            let [twin_rise, twin_fall] = ways.map(|way| bits(of_twin, way));
            let length = (number - from(number)) as usize + 1;
            let plan = BandRecordPlan::for_packed(number, from(number), length);
            let mut recorded = [None, None];
            parent.record_twin_group_bits_into(
                &rise,
                &fall,
                true,
                0,
                &mut [TwinBandBits {
                    ring: &mut *twin,
                    rise: &twin_rise,
                    fall: &twin_fall,
                    any: true,
                    nz_blocks: None,
                    known_same_inputs: false,
                    detached: &mut *detached,
                }],
                plan,
                &mut recorded,
                0,
                &[1],
                &mut scratch,
            );
            plans.push((plan, recorded));
        }
        parent.finish_batch_frames(last, from(last));
        twin.finish_batch_frames(last, from(last));
        drop((parent_rings, twin_rings));
        for (plan, [of_parent, of_twin]) in plans {
            for (counter, recorded) in [(&mut *parents, of_parent), (&mut *twins, of_twin)] {
                counter.apply_batch_frame_record(plan, recorded.map(|found| (0, found)));
            }
        }
        back
    }

    /// The transitions of a twin of `of_parent`. Its blocks leave the parent at different frames,
    /// also in the middle of a batch, and can go back when 64 frames were the same.
    fn with_blocks_apart(of_parent: &[Vec<Option<Direction>>]) -> Vec<Vec<Option<Direction>>> {
        of_parent
            .iter()
            .enumerate()
            .map(|(index, transitions)| {
                let kept = |(pixel, &found): (usize, &Option<Direction>)| {
                    let block = pixel / RING_BLOCK;
                    let differs = block % 5 == 1 && (13 + block..20 + block).contains(&index);
                    found.filter(|_| !(differs && pixel % 3 == 0))
                };
                transitions.iter().enumerate().map(kept).collect()
            })
            .collect()
    }

    /// The first frame of a window of up to `longest` frames at each of `frames` frames. It stands
    /// still at some frames and goes on by several at others.
    fn uneven_window(longest: FrameNumber, frames: usize, seed: &mut u32) -> Vec<FrameNumber> {
        let mut window_from: Vec<FrameNumber> = Vec::new();
        for number in 1..=FrameNumber::try_from(frames).expect("a frame number") {
            *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let from = (number + 1).saturating_sub(longest - (*seed >> 24) % 6);
            let before = window_from.last().copied().unwrap_or(1);
            window_from.push(from.max(before));
        }
        window_from
    }

    #[test]
    fn a_tally_takes_its_counts_from_bit_slices_at_every_frame_of_a_batch() {
        let (width, frames) = (192, 180);
        let bands = Bands::new(width);
        let of_parent = random_transitions(width, width * BAND_ROWS, frames);
        let of_twin = with_blocks_apart(&of_parent);
        let mut unpacked = 0;
        let mut seed = 0x9e37_79b9_u32;
        for (longest, batches) in [(25, [16, 1, 7]), (9, [5, 16, 3]), (44, [16, 20, 16])] {
            let window_from = uneven_window(longest, frames, &mut seed);
            let mut counters = [10, 6].map(|limit| {
                let columns = u32::try_from(width).expect("a width");
                let mut counter = Counter::new(columns, width * BAND_ROWS, &[limit], None)
                    .compact(&[limit], false);
                counter.ensure_allocated(&bands);
                counter.enable_or_convert_bitsliced(&bands, 1);
                counter
            });
            let mut detached = vec![vec![0]];
            let mut tallies = [(); 2].map(|()| RunTally::default());
            let (mut highest, mut back, mut taken_apart) = (0, 0, 0);
            let mut check = |tally: &RunTally, frames: &[Vec<_>], what: &str| {
                let expected = at_least_one_by_one(frames, &window_from);
                let found = tally.pixels_per_count();
                for (above, &pixels) in expected.iter().enumerate().skip(6) {
                    assert_eq!(
                        found.at_least.get(above).copied().unwrap_or(0),
                        pixels,
                        "{what}: more than {above} runs, frame {}, window {longest}",
                        frames.len()
                    );
                    highest = highest.max(if pixels > 0 { above + 1 } else { 0 });
                }
            };
            let number = |index| FrameNumber::try_from(index + 1).expect("a frame number");
            let in_batches = frames - 12;
            let mut done = 0;
            for batch in batches.into_iter().cycle() {
                let batch = done..(done + batch).min(in_batches);
                if batch.is_empty() {
                    break;
                }
                let [parent, twin] = &mut counters;
                back += record_twins(
                    [parent, twin],
                    &mut detached[0],
                    [&of_parent[batch.clone()], &of_twin[batch.clone()]],
                    number(batch.start),
                    &window_from,
                    &bands,
                );
                let [parent, twin] = &counters;
                let shared = Some((parent, detached.as_slice()));
                for index in batch.clone() {
                    let (now, from) = (number(index), window_from[index]);
                    // One that begins at this frame. With a frame to merge from, it reads the
                    // starts one by one.
                    for merge_from in [None, Some(from)] {
                        let mut begins = RunTally::default();
                        begins.advance(twin, shared, now, from, merge_from, 7, &bands);
                        let taken = begins.bands[0].taken.is_some();
                        assert_eq!(taken, merge_from.is_none() && begins.bands[0].newest != 0);
                        taken_apart +=
                            u32::from(taken && detached[0] != [0] && index + 1 < batch.end);
                        check(&begins, &of_twin[..=index], "begins");
                    }
                    // Some frames are left out, so that a tally goes on over a gap. For one window
                    // the gap is longer than the ring, and the tally has to begin again. The others
                    // go on while blocks go back to the parent.
                    let long_gap = 60..130;
                    if index % 11 == 4 || longest == 25 && long_gap.contains(&index) {
                        continue;
                    }
                    let [of_itself, of_both] = &mut tallies;
                    of_itself.advance(parent, None, now, from, None, 7, &bands);
                    of_both.advance(twin, shared, now, from, None, 7, &bands);
                    check(of_itself, &of_parent[..=index], "of itself");
                    check(of_both, &of_twin[..=index], "of both");
                    // The tallies hold counts on both sides of the long gap. Frame 59 is left out
                    // anyway.
                    if longest == 25 && [58, 130].contains(&index) {
                        for tally in [&*of_itself, &*of_both] {
                            assert!(tally.bands[0].taken.is_some(), "frame {index}");
                        }
                    }
                }
                done = batch.end;
            }
            // Frames on their own unpack the counter while the tally runs.
            let ([parent, _], [tally, _]) = (&mut counters, &mut tallies);
            assert!(tally.bands[0].taken.is_some());
            for index in in_batches..frames {
                let (now, from) = (number(index), window_from[index]);
                parent.record(&of_parent[index], None, now, from, None, &bands);
                parent.settle_the_last_place(&bands);
                tally.advance(parent, None, now, from, None, 7, &bands);
                check(tally, &of_parent[..=index], "single frames");
            }
            assert!(tally.bands[0].taken.is_none());
            unpacked += u32::from(tally.bands[0].newest != 0);
            assert!(
                highest > 7 && back > 0 && taken_apart > 5,
                "{highest} runs, {back} blocks went back, {taken_apart} begun with blocks apart"
            );
        }
        assert!(unpacked > 0, "no tally went on without slices");
    }

    #[test]
    fn a_pixel_counted_that_high_is_no_reason_for_a_higher_count() {
        // A count of 2 that 30 pixels have, of which 20 can have more than
        // their 3 runs.
        let pixels = PixelsPerCount {
            at_least: vec![30, 30, 20],
            unsure: 20,
            unsure_at_least: vec![20, 20, 20],
        };
        let found = |count, lower_bound| CountFound { count, lower_bound };
        assert_eq!(pixels.largest(|pixels| pixels > 25), found(2, false));
        assert_eq!(pixels.largest(|pixels| pixels > 15), found(3, true));
    }

    #[test]
    fn a_window_has_the_largest_count_that_covers_enough_of_it() {
        let (width, height) = (200, 60);
        let bands = Bands::new(width);
        let mut rings = Counter::new(200, width * height, &[6], None);
        let mut tally = RunTally::default();
        // A box of 20 by 20 pixels changes at every frame, one of 40 by 20
        // next to it at every second one.
        for number in 1..=20 {
            let transitions: Vec<_> = (0..width * height)
                .map(|pixel| {
                    let (column, row) = (pixel % width, pixel / width);
                    let fast = (100..120).contains(&column);
                    let slow = (120..160).contains(&column) && number % 2 == 0;
                    let up = if fast { number % 2 } else { number / 2 % 2 } == 0;
                    ((20..40).contains(&row) && (fast || slow)).then_some(if up {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    })
                })
                .collect();
            rings.record(&transitions, None, number, 1, None, &bands);
            tally.advance(&rings, None, number, 1, None, 6, &bands);
        }
        let quarter = AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 4,
            comparison: crate::rule_set::Comparison::MoreThan,
        };
        let mut largest = |width, height| {
            tally.largest_in_window(Window::whole(width, height), quarter, 60, &bands)
        };
        let found = |count| CountFound {
            count,
            lower_bound: false,
        };
        assert_eq!(largest(39, 40), found(20));
        assert_eq!(largest(40, 40), found(10));
        assert_eq!(largest(60, 60), found(10));
        assert_eq!(largest(80, 60), found(0));
    }

    #[test]
    fn a_window_keeps_its_count_with_few_tries_that_read_only_pixels_near_the_limit() {
        // A box as large as the window changes at every second frame. Below it, every second
        // column changes at every frame, which is never more than half of a window. All other
        // pixels are far from the limit.
        let (width, height) = (256, 64);
        let bands = Bands::new(width);
        let mut rings = Counter::new(256, width * height, &[6], None);
        let mut tally = RunTally::default();
        let window = Window::whole(128, 16);
        let half = AreaLimit {
            region: crate::rule_set::Region::WholeFrame,
            numerator: 1,
            denominator: 2,
            comparison: crate::rule_set::Comparison::MoreThan,
        };
        for number in 1..=40 {
            let from = FrameNumber::saturating_sub(number, 19).max(1);
            let transitions: Vec<_> = (0..width * height)
                .map(|pixel| {
                    let (column, row) = (pixel % width, pixel / width);
                    let every = match row {
                        16..32 if (64..192).contains(&column) => 2,
                        32.. if column % 2 == 0 => 1,
                        _ => 5,
                    };
                    (number % every == 0).then_some(if number / every % 2 == 0 {
                        Direction::Rising
                    } else {
                        Direction::Falling
                    })
                })
                .collect();
            rings.record(&transitions, None, number, from, None, &bands);
            tally.advance(&rings, None, number, from, None, 6, &bands);
            (tally.tries, tally.blocks_read) = (0, 0);
            let found = tally.largest_in_window(window, half, height, &bands);
            if number > 20 {
                assert_eq!(found.count, 10, "frame {number}");
                assert!(tally.tries <= 2, "{} tries", tally.tries);
                assert!(tally.blocks_read <= 2 * 160, "{} blocks", tally.blocks_read);
            }
        }
    }

    #[test]
    fn the_count_in_a_window_does_not_depend_on_the_count_of_the_frame_before() {
        let (width, height) = (128, 35);
        let bands = Bands::new(width);
        let mut rings = Counter::new(128, width * height, &[6], None);
        let mut deep = Counter::new(128, width * height, &[DEEP], None);
        let mut tally = RunTally::default();
        let mut found_counts = std::collections::BTreeSet::new();
        for (number, transitions) in (1..).zip(random_transitions(width, width * height, 90)) {
            // The window of time grows and shrinks, so that counts jump.
            let from = FrameNumber::saturating_sub(number, 9 + number % 16).max(1);
            rings.record(&transitions, None, number, from, None, &bands);
            rings.settle_the_last_place(&bands);
            deep.record(&transitions, None, number, from, None, &bands);
            tally.advance(&rings, None, number, from, None, 6, &bands);
            for (columns, rows, numerator) in [(40, 20, 1), (64, 35, 2), (128, 16, 3)] {
                let window = Window::whole(columns, rows);
                let share = AreaLimit {
                    region: crate::rule_set::Region::WholeFrame,
                    numerator,
                    denominator: 8,
                    comparison: crate::rule_set::Comparison::MoreThan,
                };
                let mut anew = RunTally::default();
                anew.advance(&rings, None, number, from, None, 6, &bands);
                let first = anew.largest_in_window(window, share, height, &bands);
                let most = most_runs_in_a_window(&deep, from, window, share, (width, height));
                if most > 6 {
                    let found = tally.largest_in_window(window, share, height, &bands);
                    assert_eq!(found, first, "frame {number}, {window:?}");
                    assert_eq!((found.count, found.lower_bound), (most, false));
                    found_counts.insert(found.count);
                }
            }
        }
        assert!(found_counts.len() > 5, "{found_counts:?}");
    }

    /// The runs of each pixel from frame `from` on.
    fn runs_of_pixels(deep: &Counter, from: FrameNumber, width: usize) -> Vec<u32> {
        let mut runs = vec![0_u32; deep.pixels];
        for (pixel, runs) in runs.iter_mut().enumerate() {
            let in_band = pixel % (width * BAND_ROWS);
            // Pixels of a block that change alike are kept in its first one.
            let alike = deep.uniform[pixel / (width * BAND_ROWS)][in_band / RING_BLOCK];
            let kept = pixel - if alike { in_band % RING_BLOCK } else { 0 };
            deep.for_each_start(kept, from, FrameNumber::MAX, |_| *runs += 1);
        }
        runs
    }

    /// The most runs that enough pixels of some window have, counted pixel by pixel.
    fn most_runs_in_a_window(
        deep: &Counter,
        from: FrameNumber,
        window: Window,
        share: AreaLimit,
        (width, height): (usize, usize),
    ) -> u32 {
        let runs = runs_of_pixels(deep, from, width);
        let (columns, rows) = (window.width as usize, window.height as usize);
        let mut most = 0;
        for top in 0..=height - rows {
            for left in 0..=width - columns {
                let mut exactly = [0_u64; DEEP as usize + 1];
                for row in top..top + rows {
                    for &runs in &runs[row * width + left..][..columns] {
                        exactly[runs as usize] += 1;
                    }
                }
                let mut pixels = 0;
                for runs in (1..=DEEP).rev() {
                    pixels += exactly[runs as usize];
                    if share.is_exceeded(pixels, window.field_pixels()) {
                        most = most.max(runs);
                    }
                }
            }
        }
        most
    }
}
