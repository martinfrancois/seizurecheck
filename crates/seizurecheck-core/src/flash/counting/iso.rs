//! ISO 9241-391 uses the plain count as well as the count after merging.
//! The packed counters already remember every start. Before unpacking them
//! into seven dates per pixel, save those starts for the upper bound. See ADR 0456.

use std::collections::VecDeque;

use super::{Counter, FlashArea, FrameNumber, RunReadings, STARTS};
use crate::rule_set::{ISO_9241_391, ISO_UNCOUNTED_RUNS};

const REQUIRED: usize = ISO_9241_391.luminance_flash.transition_limit() as usize + 1;

#[derive(Clone, Debug, Default)]
pub(super) struct Plain {
    starts: VecDeque<(FrameNumber, Vec<u64>)>,
    counts: Vec<u32>,
    /// At most one run in a second can have started after a gap of a second.
    pause: Vec<FrameNumber>,
    areas: [FlashArea; REQUIRED],
}

impl Plain {
    fn new(pixels: usize) -> Self {
        Self {
            counts: vec![0; pixels],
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

    fn expire(&mut self, from: FrameNumber) -> bool {
        let mut expired = false;
        while self.starts.front().is_some_and(|(n, _)| *n < from) {
            let (_, mask) = self.starts.pop_front().expect("a dated mask");
            expired |= !mask.is_empty();
            for (block, mut bits) in mask.into_iter().enumerate() {
                while bits != 0 {
                    self.counts[block * 64 + bits.trailing_zeros() as usize] -= 1;
                    bits &= bits - 1;
                }
            }
        }
        expired
    }

    fn measure(&mut self, width: usize, from: FrameNumber) {
        let mut exact = [FlashArea::default(); REQUIRED];
        let mut paused = [0_u64; REQUIRED];
        for (i, &count) in self.counts.iter().enumerate() {
            if count == 0 || count >= ISO_UNCOUNTED_RUNS {
                continue;
            }
            let level = (count as usize).min(REQUIRED) - 1;
            exact[level].include(
                u32::try_from(i % width).expect("a column"),
                u32::try_from(i / width).expect("a row"),
            );
            if self.pause[i] >= from && count as usize <= REQUIRED {
                paused[level] += 1;
            }
        }
        let mut total = FlashArea::default();
        for level in (0..REQUIRED).rev() {
            total = total.join(exact[level]);
            let kept = total.pixels - paused[level];
            total.under = [total.pixels, kept, total.pixels, kept];
            self.areas[level] = total;
        }
    }
}

impl Counter {
    /// Also preserve plain starts when this counter stands in for ISO.
    pub(crate) fn retain_iso_starts(&mut self) {
        self.iso = Some(Box::default());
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
        let mut plain = Plain::new(self.pixels);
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
        let mut plain = Plain::new(self.pixels);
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
        let mut updated = plain.expire(from);
        if changed {
            let first = plain.starts.front().map_or(now, |(n, _)| *n);
            for i in 0..self.pixels {
                let run = self.heads[self.representative(i)].head;
                if run.frame() == now {
                    updated = true;
                    plain.start(i, first, now, run.started_after_a_pause());
                }
            }
        }
        if updated && self.has_merged() {
            plain.measure(self.width as usize, from);
        }
        self.iso = Some(plain);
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
