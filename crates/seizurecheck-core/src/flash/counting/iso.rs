//! ISO 9241-391 uses the plain count as well as the count after merging.
//! The packed counters already remember every start. Before unpacking them
//! into seven dates per pixel, save those starts for the upper bound. See ADR 0456.

use std::collections::VecDeque;

use super::{Counter, FlashArea, FrameNumber, RunReadings, STARTS};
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

    fn start(&mut self, pixel: usize, first: FrameNumber, date: FrameNumber, paused: bool) {
        let offset = (date - first) as usize;
        while self.starts.len() <= offset {
            let frame = first + u32::try_from(self.starts.len()).expect("a frame number");
            self.starts.push_back((frame, Vec::new()));
        }
        let mask = &mut self.starts[offset].1;
        if mask.is_empty() {
            mask.resize(self.counts.len().div_ceil(64), 0);
        }
        mask[pixel / 64] |= 1 << (pixel % 64);
        self.counts[pixel] += 1;
        if paused {
            self.pause[pixel] = date;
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
        for i in 0..self.pixels {
            let slot = self.heads[self.representative(i)];
            if slot.head.frame() < from || slot.last.0 & 1 == 0 {
                continue;
            }
            let mut starts = slot.last.0 & STARTS;
            while starts != 0 {
                let date = slot.head.frame() - starts.trailing_zeros();
                if date < from {
                    break;
                }
                let paused = starts.is_power_of_two() && slot.last.0 & super::PAUSE != 0;
                plain.start(i, from, date, paused);
                starts &= starts - 1;
            }
        }
        self.iso = Some(Box::new(plain));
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
                    let mut bits = band.starts_at(date, block);
                    while bits != 0 {
                        let bit = bits.trailing_zeros() as usize;
                        plain.start(
                            offset + block * 64 + bit,
                            first,
                            date,
                            paused & (1 << bit) != 0,
                        );
                        bits &= bits - 1;
                    }
                    paused &= !band.starts_at(date, block);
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
                for (block, slots) in rows.chunks(super::RING_BLOCK).enumerate() {
                    if self
                        .block_newest
                        .get(band)
                        .is_some_and(|dates| dates[block] < now)
                    {
                        continue;
                    }
                    let base = band * band_pixels + block * super::RING_BLOCK;
                    let uniform = self.uniform.get(band).is_some_and(|flags| flags[block]);
                    for (index, slot) in slots.iter().enumerate() {
                        let run = if uniform { slots[0].head } else { slot.head };
                        if run.frame() == now {
                            updated = true;
                            plain.start(base + index, first, now, run.started_after_a_pause());
                        }
                    }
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
