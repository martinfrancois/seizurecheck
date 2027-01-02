//! Which pixels start a run at the frame recorded last.
//!
//! The count of a pixel goes up where a run starts, so every form in which a [`super::Counter`]
//! keeps its runs names those pixels: the bit slices have a mask for each frame, and the other
//! forms date the newest run of a pixel. A run that merges with one before it is dated too,
//! because the ring then drops the earlier one. The map of the flashes adds these pixels up.

use core::ops::Range;

use super::{BandRing, FrameNumber, RING_BLOCK};
use crate::flash::counting_bs::{BS_RING_MASK, BS_RING_W, BitSlicedBand};

impl BitSlicedBand {
    /// Calls `each` with each of the `blocks` in which a run starts at frame `now`, and with the
    /// pixels that start one.
    fn for_each_started(
        &self,
        now: FrameNumber,
        blocks: Range<usize>,
        mut each: impl FnMut(usize, u64),
    ) {
        let slot = now as usize & BS_RING_MASK;
        if self.slot_frame[slot] != now || blocks.is_empty() {
            return;
        }
        for tile in self.tile_of(blocks.start)..=self.tile_of(blocks.end - 1) {
            let first = tile * self.tile_blocks;
            let at = tile * BS_RING_W + slot;
            let marks = &self.tile_has_start[at * self.tile_bmp_words..][..self.tile_bmp_words];
            for (word, &marks) in marks.iter().enumerate() {
                let mut left = marks;
                while left != 0 {
                    let of_tile = word * 64 + left.trailing_zeros() as usize;
                    left &= left - 1;
                    if blocks.contains(&(first + of_tile)) {
                        let pixels = self.start_ring[at * self.tile_blocks + of_tile];
                        each(first + of_tile, pixels);
                    }
                }
            }
        }
    }
}

impl BandRing<'_> {
    /// The blocks that this band, or this tile of a band, has in bit slices.
    pub(crate) fn block_count(&self) -> usize {
        self.bs_blk1 - self.bs_blk0
    }

    /// How many blocks a tile of the bit slices has. Neighbouring blocks have neighbouring words
    /// in the ring up to the end of their tile.
    pub(crate) fn blocks_of_a_tile(&self) -> usize {
        self.bs
            .as_deref()
            .map_or(usize::MAX, |band| band.tile_blocks)
    }

    /// The pixels that start a run at `frame`, one of the last 64 frames, in each of the up to 64
    /// `blocks` from `first` on, which lie in one tile. A word counts only where the bit of its
    /// block is set in the second value. Nothing where no run starts, or without bit slices.
    pub(crate) fn started_words(
        &self,
        frame: FrameNumber,
        first: usize,
        blocks: usize,
    ) -> Option<(&[u64], u64)> {
        let band = self.bs.as_deref()?;
        let slot = frame as usize & BS_RING_MASK;
        if band.slot_frame[slot] != frame {
            return None;
        }
        let (tile, of_tile) = band.tile_pos(self.bs_blk0 + first);
        let marks = band.tile_local_bitmap_u64(tile, slot, of_tile, blocks);
        let words = (tile * BS_RING_W + slot) * band.tile_blocks + of_tile;
        (marks != 0).then(|| (&band.start_ring[words..][..blocks], marks))
    }

    /// Whether a run starts anywhere in this band at frame `now`, the frame recorded last.
    pub(crate) fn has_started(&self, now: FrameNumber) -> bool {
        self.bs.as_deref().map_or_else(
            || self.block_newest[..self.uniform.len()].contains(&now),
            |band| band.has_tile_starts_at(self.bs_blk0, self.bs_blk1, now),
        )
    }

    /// Calls `each` with each block of this band, or of this tile of a band, in which a run starts
    /// at frame `now`, and with the pixels that start one. Blocks count from the first of the band
    /// or the tile. `now` is the frame recorded last.
    pub(crate) fn for_each_started(&self, now: FrameNumber, mut each: impl FnMut(usize, u64)) {
        if let Some(band) = self.bs.as_deref() {
            let blocks = self.bs_blk0..self.bs_blk1;
            band.for_each_started(now, blocks, |block, pixels| {
                each(block - self.bs_blk0, pixels);
            });
            return;
        }
        let newest = self.block_newest.iter().zip(self.uniform.iter());
        for (block, (&newest, &uniform)) in newest.enumerate() {
            if newest != now {
                continue;
            }
            let first = block * RING_BLOCK;
            let slots = &self.heads[first..self.heads.len().min(first + RING_BLOCK)];
            // The pixels of a uniform block share the runs of its first.
            let pixels = if uniform {
                u64::MAX >> (RING_BLOCK - slots.len())
            } else {
                slots.iter().rev().fold(0, |pixels, slot| {
                    pixels << 1 | u64::from(slot.head.frame() == now)
                })
            };
            each(block, pixels);
        }
    }

    /// The same for a twin, whose blocks follow `parent` until their bit in `detached` is set.
    /// `first` is the place in the band of the first block of both rings.
    pub(crate) fn for_each_started_of_twin(
        &self,
        (parent, detached, first): (&BandRing<'_>, &[u64], usize),
        now: FrameNumber,
        mut each: impl FnMut(usize, u64),
    ) {
        for (ring, own) in [(parent, false), (self, true)] {
            ring.for_each_started(now, |block, pixels| {
                let bit = first + block;
                if (detached[bit / 64] >> (bit % 64) & 1 != 0) == own {
                    each(block, pixels);
                }
            });
        }
    }
}
