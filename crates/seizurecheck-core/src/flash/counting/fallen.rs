//! The starts inside the counting window that unpacked rings have no place for any more.
//!
//! A packed counter names every start of its window. An unpacked ring has one place more than the
//! limit, and a run that starts at a pixel with a full ring drops the oldest one. The counter
//! writes that start down here. So a tally that begins later counts it, and gives the same number
//! whether the counter was packed or not. Only pixels over the limit drop such a start. See
//! `docs/adr/0532-a-failure-reports-its-highest-count.md`.

use std::collections::BTreeMap;

use super::{Counter, FrameNumber, RING_BLOCK};
use crate::flash::counting_bs::BitSlicedBand;

/// The starts of one band: for each frame, the pixels of each block that started a run there.
#[derive(Clone, Debug, Default)]
pub(super) struct FallenInBand(BTreeMap<FrameNumber, Vec<u64>>);

impl FallenInBand {
    fn mark(&mut self, blocks: usize, block: usize, date: FrameNumber, pixels: u64) {
        if pixels != 0 {
            self.0.entry(date).or_insert_with(|| vec![0; blocks])[block] |= pixels;
        }
    }

    /// Adds the starts of pixels of `block`, one of `blocks`, each with its place in the block
    /// and its frame.
    pub(super) fn add(
        &mut self,
        blocks: usize,
        block: usize,
        starts: impl Iterator<Item = (usize, FrameNumber)>,
    ) {
        // Neighbours mostly start together.
        let (mut date, mut pixels) = (0, 0);
        for (pixel, start) in starts {
            if start != date {
                self.mark(blocks, block, date, pixels);
                (date, pixels) = (start, 0);
            }
            pixels |= 1 << pixel;
        }
        self.mark(blocks, block, date, pixels);
    }

    /// The pixels of each block that started a run at each frame of `first..=last`.
    pub(super) fn between(
        &self,
        first: FrameNumber,
        last: FrameNumber,
    ) -> impl Iterator<Item = (FrameNumber, &[u64])> {
        let dates = self.0.range(first..=last);
        dates.map(|(&date, blocks)| (date, blocks.as_slice()))
    }
}

/// The starts of each band. Empty until the first one, and while the counter is packed.
#[derive(Clone, Debug, Default)]
pub(super) struct FallenStarts(Vec<FallenInBand>);

impl FallenStarts {
    pub(super) fn bands_mut(&mut self, bands: usize) -> impl Iterator<Item = &mut FallenInBand> {
        self.0.resize_with(bands, FallenInBand::default);
        self.0.iter_mut()
    }

    pub(super) fn band(&self, band: usize) -> Option<&FallenInBand> {
        self.0.get(band)
    }

    /// Forgets the starts before `window_from`.
    pub(super) fn expire(&mut self, window_from: FrameNumber) {
        for band in &mut self.0 {
            while band
                .0
                .first_key_value()
                .is_some_and(|(&date, _)| date < window_from)
            {
                band.0.pop_first();
            }
        }
    }

    /// The starts that rings of `ring` places won't hold when they take over from `bands`.
    pub(super) fn of_bit_slices(bands: &[BitSlicedBand], ring: usize) -> Self {
        let fallen = bands.iter().map(|band| {
            let mut fallen = FallenInBand::default();
            for block in 0..band.num_blocks {
                // The pixels with more than each number of starts, from the newest start back.
                let mut more_than = vec![0_u64; ring];
                for date in (band.cur_wf..=band.last_now).rev() {
                    let starts = band.starts_at(date, block);
                    if starts == 0 {
                        continue;
                    }
                    fallen.mark(band.num_blocks, block, date, starts & more_than[ring - 1]);
                    for place in (1..ring).rev() {
                        more_than[place] |= starts & more_than[place - 1];
                    }
                    more_than[0] |= starts;
                }
            }
            fallen
        });
        Self(fallen.collect())
    }
}

impl Counter {
    /// The starts from `from` on that the rings won't hold once this packed counter is unpacked.
    pub(super) fn fallen_from_packed(&self, from: FrameNumber) -> FallenStarts {
        let mut all = FallenStarts::default();
        if self.heads.is_empty() {
            return all;
        }
        let last = self.ring - 1;
        let band_pixels =
            usize::try_from(self.width).expect("a width fits") * crate::bands::BAND_ROWS;
        // The pixels of one block that started a run at each frame from `from` on. The map of a band
        // takes them for the whole block, because one look into it for each pixel costs more than
        // the count itself.
        let mut masks: Vec<u64> = Vec::new();
        for (band, fallen) in all.bands_mut(self.uniform.len()).enumerate() {
            if self.band_newest[band][last] < from {
                continue;
            }
            let uniform = &self.uniform[band];
            let newest = &self.block_newest[band][last * uniform.len()..];
            let first = band * band_pixels;
            let pixels = band_pixels.min(self.pixels - first);
            for (block, &uniform_block) in uniform.iter().enumerate() {
                if newest[block] < from {
                    continue;
                }
                let base = first + block * RING_BLOCK;
                let len = RING_BLOCK.min(pixels - block * RING_BLOCK);
                // The pixels of a uniform block share the runs of its first.
                let every = u64::MAX >> (RING_BLOCK - len);
                for pixel in 0..if uniform_block { 1 } else { len } {
                    let same = if uniform_block { every } else { 1 << pixel };
                    let mut place = 0;
                    self.for_each_start(base + pixel, from, FrameNumber::MAX, |date| {
                        if place > last {
                            let at = (date - from) as usize;
                            if at >= masks.len() {
                                masks.resize(at + 1, 0);
                            }
                            masks[at] |= same;
                        }
                        place += 1;
                    });
                }
                for (date, mask) in (from..).zip(&mut masks) {
                    fallen.mark(uniform.len(), block, date, core::mem::take(mask));
                }
            }
        }
        all
    }
}
