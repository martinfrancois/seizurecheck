//! ISO 9241-391 uses the plain count as well as the count after merging.
//! The packed counters already remember every start. Before unpacking them
//! into seven dates per pixel, save those starts for the upper bound. See ADR 0456.

use std::collections::VecDeque;
use std::ops::Range;

use super::{Counter, FlashArea, FrameNumber, HeadSlot, PAUSE, RING_BLOCK, RunReadings, STARTS};
use crate::rule_set::ISO_UNCOUNTED_RUNS;

#[derive(Clone, Debug, Default)]
pub(super) struct Plain {
    starts: VecDeque<(FrameNumber, Vec<u64>)>,
    pub(super) counts: Vec<u32>,
    /// At most one run in a second can have started after a gap of a second.
    pause: Vec<FrameNumber>,
    areas: Vec<FlashArea>,
    paused: Vec<u64>,
    /// Expiry alone can bring a pixel back below the upper bound.
    reentered: bool,
}

/// The word whose lowest `pixels` bits are set, for a block of 1 to 64 pixels.
const fn whole(pixels: usize) -> u64 {
    !0 >> (64 - pixels)
}

/// The places of the bits set in `bits`.
fn places(mut bits: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let place = (bits != 0).then(|| bits.trailing_zeros() as usize);
        bits &= bits.wrapping_sub(1);
        place
    })
}

impl Plain {
    fn new(pixels: usize, ring: usize) -> Self {
        Self {
            counts: vec![0; pixels],
            areas: vec![FlashArea::default(); ring],
            paused: vec![0; ring],
            pause: vec![0; pixels],
            ..Self::default()
        }
    }

    /// Notes a start at `date` for the pixels `bits` of the block of up to 64 that begins at pixel
    /// `base`. The dates begin at `first`.
    fn mark(&mut self, base: usize, first: FrameNumber, date: FrameNumber, bits: u64) {
        let offset = (date - first) as usize;
        while self.starts.len() <= offset {
            let frame = first + u32::try_from(self.starts.len()).expect("a frame number");
            self.starts.push_back((frame, Vec::new()));
        }
        let mask = &mut self.starts[offset].1;
        if mask.is_empty() {
            mask.resize(self.counts.len().div_ceil(64), 0);
        }
        // A block begins inside a word when 16 rows are not a multiple of 64 pixels.
        let (word, inside) = (base / 64, base % 64);
        mask[word] |= bits << inside;
        let next = (bits >> 1) >> (63 - inside);
        if next != 0 {
            mask[word + 1] |= next;
        }
    }

    /// Counts the same starts, of which those of `paused` came after a pause.
    fn start(
        &mut self,
        base: usize,
        first: FrameNumber,
        date: FrameNumber,
        bits: u64,
        paused: u64,
    ) {
        if bits == 0 {
            return;
        }
        self.mark(base, first, date, bits);
        if bits == !0 {
            for count in &mut self.counts[base..base + 64] {
                *count += 1;
            }
        } else {
            for place in places(bits) {
                self.counts[base + place] += 1;
            }
        }
        for place in places(paused) {
            self.pause[base + place] = date;
        }
    }

    /// Counts the packed starts of `slot` from `from` on for each of `pixels`, which are `bits` of
    /// their block, and adds them to `dates`, one word for each date from `from` on.
    fn take_packed(
        &mut self,
        slot: HeadSlot,
        pixels: Range<usize>,
        bits: u64,
        from: FrameNumber,
        dates: &mut [u64],
    ) {
        let newest = slot.head.frame();
        if newest < from || slot.last.0 & 1 == 0 {
            return;
        }
        let back = newest - from;
        let all = slot.last.0 & STARTS;
        let mut starts = all & (u32::MAX >> (31 - back.min(31)));
        self.counts[pixels.clone()].fill(starts.count_ones());
        // The pause lies before the oldest start, which can have left the window.
        if slot.last.0 & PAUSE != 0 && starts == all {
            self.pause[pixels].fill(newest - all.ilog2());
        }
        while starts != 0 {
            dates[(back - starts.trailing_zeros()) as usize] |= bits;
            starts &= starts - 1;
        }
    }

    fn expire(&mut self, from: FrameNumber, replaced: impl Fn(usize) -> bool) -> bool {
        let mut expired = false;
        self.reentered = false;
        while self.starts.front().is_some_and(|(n, _)| *n < from) {
            let (_, mask) = self.starts.pop_front().expect("a dated mask");
            expired |= !mask.is_empty();
            for (block, mut bits) in mask.into_iter().enumerate() {
                while bits != 0 {
                    let pixel = block * 64 + bits.trailing_zeros() as usize;
                    let count = &mut self.counts[pixel];
                    if !self.reentered && *count == ISO_UNCOUNTED_RUNS {
                        // A new start can replace only one expired start.
                        // A gap can expire several on the same pixel.
                        self.reentered = !replaced(pixel)
                            || self.starts.iter().take_while(|(date, _)| *date < from).any(
                                |(_, later)| {
                                    later
                                        .get(block)
                                        .is_some_and(|word| word & (1 << (pixel % 64)) != 0)
                                },
                            );
                    }
                    *count -= 1;
                    bits &= bits - 1;
                }
            }
        }
        expired
    }

    fn measure(&mut self, width: usize, from: FrameNumber) {
        let required = self.areas.len();
        self.areas.fill(FlashArea::default());
        self.paused.fill(0);
        // Discounting the first run after a pause can move a count below
        // the upper bound as well as below the lower one.
        let mut back_under = 0;
        for (i, &count) in self.counts.iter().enumerate() {
            if count == ISO_UNCOUNTED_RUNS && self.pause[i] >= from {
                back_under += 1;
            }
            if count == 0 || count >= ISO_UNCOUNTED_RUNS {
                continue;
            }
            let level = (count as usize).min(required) - 1;
            self.areas[level].include(
                u32::try_from(i % width).expect("a column"),
                u32::try_from(i / width).expect("a row"),
            );
            if self.pause[i] >= from && count as usize <= required {
                self.paused[level] += 1;
            }
        }
        let mut total = FlashArea::default();
        for level in (0..required).rev() {
            total = total.join(self.areas[level]);
            let mut kept = total.pixels - self.paused[level];
            if level + 1 < ISO_UNCOUNTED_RUNS as usize {
                kept += back_under;
            }
            total.under = [total.pixels, kept, total.pixels, kept];
            self.areas[level] = total;
        }
    }
}

impl Counter {
    /// Also preserve plain starts when this counter stands in for ISO.
    pub(crate) fn retain_iso_starts(&mut self) {
        // A counter that never packs its starts has none to save later.
        self.iso = Some(Box::new(if self.direct == 0 {
            Plain::new(self.pixels, self.ring)
        } else {
            Plain::default()
        }));
    }

    /// Move the plain window to ISO when it starts counting for itself.
    /// No other stage needs a copy of these masks.
    pub(crate) fn separate_for_merging(&mut self, iso: bool) -> Self {
        let plain = self.iso.take();
        let mut counter = self.clone().without_leading_edges();
        if iso {
            counter.iso = plain;
        } else {
            self.iso = plain;
        }
        counter
    }

    pub(super) fn winning_plain_counts(&self, runs: usize, merged_pixels: u64) -> Option<&[u32]> {
        let plain = self.iso.as_ref()?;
        (self.has_merged() && plain.areas[runs - 1].pixels > merged_pixels).then_some(&plain.counts)
    }

    pub(super) fn save_packed_starts(&mut self, from: FrameNumber) {
        if self.iso.is_none() {
            return;
        }
        let mut plain = Plain::new(self.pixels, self.ring);
        // The starts of one block, a word for each date.
        let mut dates = Vec::new();
        for (base, slots, uniform) in self.head_blocks() {
            let heads = if uniform { &slots[..1] } else { slots };
            let newest = heads.iter().map(|slot| slot.head.frame()).max();
            let Some(back) = newest.and_then(|newest| newest.checked_sub(from)) else {
                continue;
            };
            dates.clear();
            dates.resize(back as usize + 1, 0);
            if uniform {
                let pixels = base..base + slots.len();
                plain.take_packed(slots[0], pixels, whole(slots.len()), from, &mut dates);
            } else {
                for (place, &slot) in slots.iter().enumerate() {
                    let pixel = base + place;
                    plain.take_packed(slot, pixel..pixel + 1, 1 << place, from, &mut dates);
                }
            }
            for (date, &bits) in (from..).zip(&dates).filter(|&(_, &bits)| bits != 0) {
                plain.mark(base, from, date, bits);
            }
        }
        self.iso = Some(Box::new(plain));
    }

    /// The heads in blocks of up to 64 pixels: the first pixel of each, its slots, and whether
    /// all its pixels share the first slot.
    fn head_blocks(&self) -> impl Iterator<Item = (usize, &[HeadSlot], bool)> {
        let band_pixels = self.width as usize * crate::bands::BAND_ROWS;
        let bands = self.heads.chunks(band_pixels).enumerate();
        bands.flat_map(move |(band, heads)| {
            let uniform = self.uniform.get(band);
            let blocks = heads.chunks(RING_BLOCK).enumerate();
            blocks.map(move |(block, slots)| {
                let base = band * band_pixels + block * RING_BLOCK;
                (base, slots, uniform.is_some_and(|flags| flags[block]))
            })
        })
    }

    pub(super) fn save_bit_sliced_starts(&mut self) {
        if self.iso.is_none() {
            return;
        }
        let mut plain = Plain::new(self.pixels, self.ring);
        let first = self.bs.iter().map(|b| b.cur_wf).min().expect("a band");
        let mut offset = 0;
        for band in &self.bs {
            for block in 0..band.num_blocks {
                let mut paused = band.paused_in_win_mask(block, band.last_now, band.cur_wf);
                for date in band.cur_wf..=band.last_now {
                    let bits = band.starts_at(date, block);
                    plain.start(offset + block * 64, first, date, bits, bits & paused);
                    paused &= !bits;
                }
            }
            offset += band.num_blocks * 64;
        }
        self.iso = Some(Box::new(plain));
    }

    /// A new run always has today's date at the head, even when it
    /// refreshed an earlier run. Continuing a run leaves its date alone.
    pub(crate) fn count_iso_starts(&mut self, now: FrameNumber, from: FrameNumber, changed: bool) {
        if self.direct != 0 || self.heads.is_empty() {
            return;
        }
        let Some(mut plain) = self.iso.take() else {
            return;
        };
        // The ring already includes this frame. A new start on the same
        // pixel can replace an expired one without falling below 130.
        let mut updated = plain.expire(from, |i| {
            changed && self.heads[self.representative(i)].head.frame() == now
        });
        if changed {
            let first = plain.starts.front().map_or(now, |(n, _)| *n);
            let band_pixels = self.width as usize * crate::bands::BAND_ROWS;
            for (band, rows) in self.heads.chunks(band_pixels).enumerate() {
                if self
                    .band_newest
                    .get(band)
                    .is_some_and(|dates| dates[0] < now)
                {
                    continue;
                }
                for (block, slots) in rows.chunks(RING_BLOCK).enumerate() {
                    if self
                        .block_newest
                        .get(band)
                        .is_some_and(|dates| dates[block] < now)
                    {
                        continue;
                    }
                    let base = band * band_pixels + block * RING_BLOCK;
                    let uniform = self.uniform.get(band).is_some_and(|flags| flags[block]);
                    let heads = if uniform { &slots[..1] } else { slots };
                    let (mut bits, mut paused) = (0, 0);
                    for (place, slot) in heads.iter().enumerate() {
                        let starts = slot.head.frame() == now;
                        bits |= u64::from(starts) << place;
                        paused |= u64::from(starts & slot.head.started_after_a_pause()) << place;
                    }
                    if uniform {
                        // The first pixel stands for all of them.
                        bits *= whole(slots.len());
                        paused *= whole(slots.len());
                    }
                    updated |= bits != 0;
                    plain.start(base, first, now, bits, paused);
                }
            }
        }
        if updated && self.has_merged() {
            plain.measure(self.width as usize, from);
        }
        self.iso = Some(plain);
    }

    /// A sampled red failure can start with no change in its own area.
    pub(crate) fn iso_reentered(&self) -> bool {
        self.has_merged() && self.iso.as_ref().is_some_and(|plain| plain.reentered)
    }

    /// Select one complete area per reading. Adding areas or taking
    /// their union would count pixels under inconsistent rules.
    pub(crate) fn with_iso_area(&self, runs: usize, merged: FlashArea) -> FlashArea {
        let Some(plain) = self.iso.as_ref().filter(|_| self.has_merged()) else {
            return merged;
        };
        let area = plain.areas[runs - 1];
        let mut larger = if area.pixels > merged.pixels {
            area
        } else {
            merged
        };
        for reading in RunReadings::ALL {
            larger.under[reading.index()] =
                merged.pixels_under(reading).max(area.pixels_under(reading));
        }
        larger
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::Bands;
    use crate::flash::detection::Direction;

    const FRAMES: FrameNumber = 60;
    const WINDOW: FrameNumber = 25;

    /// A start of a pixel: its date, the pixel, and whether it came after a pause.
    type Start = (FrameNumber, usize, bool);

    /// The starts that a packed counter holds from `from` on, read one pixel after the other.
    fn packed_one_by_one(counter: &Counter, from: FrameNumber) -> Vec<Start> {
        let mut found = Vec::new();
        for pixel in 0..counter.pixels {
            let slot = counter.heads[counter.representative(pixel)];
            if slot.head.frame() < from || slot.last.0 & 1 == 0 {
                continue;
            }
            let mut starts = slot.last.0 & STARTS;
            while starts != 0 {
                let date = slot.head.frame() - starts.trailing_zeros();
                if date < from {
                    break;
                }
                let paused = starts.is_power_of_two() && slot.last.0 & PAUSE != 0;
                found.push((date, pixel, paused));
                starts &= starts - 1;
            }
        }
        found
    }

    /// The starts of frame `now`, read one pixel after the other.
    fn started_one_by_one(counter: &Counter, now: FrameNumber) -> impl Iterator<Item = Start> {
        (0..counter.pixels).filter_map(move |pixel| {
            let run = counter.heads[counter.representative(pixel)].head;
            (run.frame() == now).then(|| (now, pixel, run.started_after_a_pause()))
        })
    }

    /// `found` has those of the `starts`, which are in the order of their dates for each pixel,
    /// that lie in the window from `from` on, and the last pause of all of them.
    fn assert_same(found: &Plain, starts: &[Start], from: FrameNumber, at: &str) {
        let mut dated = Vec::new();
        for (date, mask) in &found.starts {
            let pixels =
                (0..mask.len() * 64).filter(|&pixel| mask[pixel / 64] >> (pixel % 64) & 1 == 1);
            let before = dated.len();
            dated.extend(pixels.map(|pixel| (*date, pixel)));
            assert!(
                mask.is_empty() || dated.len() > before,
                "a mask without a start at {at}"
            );
        }
        let (mut expected, mut counts) = (Vec::new(), vec![0; found.counts.len()]);
        let mut pauses = vec![0; found.pause.len()];
        for &(date, pixel, paused) in starts {
            if date >= from {
                expected.push((date, pixel));
                counts[pixel] += 1;
            }
            if paused {
                pauses[pixel] = date.max(pauses[pixel]);
            }
        }
        expected.sort_unstable();
        assert!(dated == expected, "the dates at {at}");
        assert!(found.counts == counts, "the counts at {at}");
        assert!(found.pause == pauses, "the pauses at {at}");
    }

    /// Transitions of frame `now` where the blocks of 64 pixels differ: some turn as one, in
    /// some each pixel turns on its own, and some turn as one until frame 20. A
    /// quarter of the blocks rests for 30 frames, long enough for a pause.
    fn transitions(pixels: usize, now: FrameNumber) -> Vec<Option<Direction>> {
        let turn = |seed: usize| {
            let mixed = (seed ^ (now as usize * 0x9e37)).wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40;
            match mixed % 5 {
                0 | 1 => Some(Direction::Rising),
                2 | 3 => Some(Direction::Falling),
                _ => None,
            }
        };
        let pixel = |pixel: usize| {
            let block = pixel / 64;
            if block % 4 == 3 && (5..35).contains(&now) {
                return None;
            }
            match block % 3 {
                0 => turn(block),
                1 => turn(pixel * 31),
                _ if now > 20 && pixel % 64 == 7 => turn(pixel),
                _ => turn(block + 1000),
            }
        };
        (0..pixels).map(pixel).collect()
    }

    /// Widths whose bands hold whole blocks, end with a short one, and begin inside a word.
    const WIDTHS: [u32; 3] = [128, 100, 101];

    fn counter(width: u32, packed: bool) -> (Counter, Bands) {
        let pixels = width as usize * 37;
        let mut counter = Counter::new(width, pixels, &[6], None);
        if packed {
            counter = counter.compact(&[6], false);
        }
        counter.retain_iso_starts();
        (counter, Bands::new(width as usize))
    }

    #[test]
    fn the_starts_saved_by_blocks_are_those_of_each_pixel() {
        let (mut uniform, mut mixed, mut paused) = (0, 0, 0);
        for width in WIDTHS {
            let (mut counter, bands) = counter(width, true);
            for now in 1..=FRAMES {
                let from = now.saturating_sub(WINDOW - 1).max(1);
                let arrived = transitions(counter.pixels, now);
                counter.record(&arrived, None, now, from, None, &bands);
                assert!(counter.is_packed(), "frame {now}");
                // The next window can begin at a later frame.
                for from in [from, from + 1, from + 9] {
                    let mut saved = counter.clone();
                    saved.save_packed_starts(from);
                    let found = saved.iso.as_ref().expect("the starts");
                    let expected = packed_one_by_one(&counter, from);
                    assert_same(
                        found,
                        &expected,
                        from,
                        &format!("{now} from {from}, {width}"),
                    );
                    paused += found.pause.iter().filter(|&&date| date > 0).count();
                }
                for (_, _, shared) in counter.head_blocks() {
                    uniform += usize::from(shared);
                    mixed += usize::from(!shared);
                }
            }
        }
        assert!(uniform > 100 && mixed > 100 && paused > 100);
    }

    #[test]
    fn the_starts_of_a_frame_counted_by_blocks_are_those_of_each_pixel() {
        for width in WIDTHS {
            let (mut counter, bands) = counter(width, false);
            let mut expected = Vec::new();
            let mut started = 0;
            for now in 1..=FRAMES {
                let from = now.saturating_sub(WINDOW - 1).max(1);
                let arrived = transitions(counter.pixels, now);
                counter.record(&arrived, None, now, from, None, &bands);
                counter.count_iso_starts(now, from, true);
                expected.extend(started_one_by_one(&counter, now));
                let found = counter.iso.as_ref().expect("the starts");
                assert_same(found, &expected, from, &format!("{now}, {width}"));
                started += found.pause.iter().filter(|&&date| date == now).count();
            }
            assert!(started > 0);
        }
    }

    #[test]
    fn the_starts_saved_from_bit_slices_are_those_of_each_pixel() {
        let (mut counter, bands) = counter(128, true);
        let mut paused = 0;
        for now in 1..=FRAMES {
            let from = now.saturating_sub(WINDOW - 1).max(1);
            let arrived = transitions(counter.pixels, now);
            counter.record(&arrived, None, now, from, None, &bands);
            let mut sliced = counter.clone();
            sliced.enable_or_convert_bitsliced(&bands, from);
            assert!(!sliced.bs.is_empty(), "frame {now}");
            sliced.save_bit_sliced_starts();
            let found = sliced.iso.as_ref().expect("the starts");
            let expected = packed_one_by_one(&counter, from);
            assert_same(found, &expected, from, &format!("{now}"));
            paused += found.pause.iter().filter(|&&date| date > 0).count();
        }
        assert!(paused > 0);
    }

    #[test]
    fn ignoring_the_start_after_a_pause_can_bring_a_pixel_back_under_the_upper_bound() {
        let mut plain = Plain::new(4, 7);
        plain.counts.copy_from_slice(&[7, 129, 130, 131]);
        plain.pause.fill(1);
        plain.measure(4, 1);
        assert_eq!(plain.areas[6].under, [2, 2, 2, 2]);
        plain.pause[0] = 0;
        plain.measure(4, 1);
        assert_eq!(plain.areas[6].under, [2, 3, 2, 3]);
        plain.pause.fill(0);
        plain.measure(4, 1);
        assert_eq!(plain.areas[6].under, [2, 2, 2, 2]);
    }
}
