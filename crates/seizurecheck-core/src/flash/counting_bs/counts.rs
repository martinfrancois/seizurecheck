//! The counts of a band, kept apart from its counter to go from frame to frame.

use super::{BS_RING_MASK, BS_RING_W, BitSlicedBand};
use crate::flash::clock::FrameNumber;

/// The blocks whose counts lie side by side in one group.
const LANES: usize = 4;

/// The counts of four neighbouring blocks: a word for each block in each of the six digits.
type Group = [[u64; LANES]; 6];

/// The groups that the blocks of one word of a tile's bitmap fill.
const GROUPS: usize = 64 / LANES;

/// Adds 1 to the counts of the pixels in `starts`, or takes 1 off, in the blocks whose bit is set
/// in `marks`. No count passes its ends. At most [`GROUPS`] groups have a bit there.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "compiled once for every processor and once for those with AVX2"
)]
fn step_counts<const JOINS: bool>(groups: &mut [Group], starts: &[[u64; LANES]], marks: u64) {
    let mut marks = marks;
    for (group, starts) in groups.iter_mut().zip(starts).take(GROUPS) {
        // A branch on a group without a mark costs more than the work for it.
        let mut carry: [u64; LANES] =
            core::array::from_fn(|lane| starts[lane] & 0_u64.wrapping_sub(marks >> lane & 1));
        marks >>= LANES;
        for digit in group {
            for (digit, carry) in digit.iter_mut().zip(&mut carry) {
                let next = if JOINS { *digit } else { !*digit } & *carry;
                *digit ^= *carry;
                *carry = next;
            }
        }
    }
}

#[cfg(target_arch = "x86_64")]
fearless_simd::kernel! {
    /// As [`step_counts`], with the instructions of a processor that has AVX2.
    fn step_counts_avx2<const JOINS: bool>(
        _avx2: Avx2,
        groups: &mut [Group],
        starts: &[[u64; LANES]],
        marks: u64,
    ) {
        step_counts::<JOINS>(groups, starts, marks);
    }
}

/// [`step_counts`] in the form for this processor.
fn step<const JOINS: bool>(groups: &mut [Group], starts: &[[u64; LANES]], marks: u64) {
    #[cfg(target_arch = "x86_64")]
    if let Some(avx2) = crate::simd::avx2() {
        return step_counts_avx2::<JOINS>(avx2, groups, starts, marks);
    }
    step_counts::<JOINS>(groups, starts, marks);
}

/// How many runs each pixel of a band has, for a walk through the frames of a batch.
#[derive(Clone, Debug, Default)]
pub(crate) struct BandCounts(Vec<Group>);

impl BandCounts {
    /// The counts of the blocks of a band, block after block.
    pub(crate) fn new(blocks: impl ExactSizeIterator<Item = [u64; 6]>) -> Self {
        let mut groups = vec![[[0; LANES]; 6]; blocks.len().div_ceil(LANES)];
        for (block, counts) in blocks.enumerate() {
            for (digit, word) in groups[block / LANES].iter_mut().zip(counts) {
                digit[block % LANES] = word;
            }
        }
        Self(groups)
    }

    /// The counts of block `block`.
    #[inline]
    pub(crate) fn of(&self, block: usize) -> [u64; 6] {
        self.0[block / LANES].map(|digit| digit[block % LANES])
    }

    /// Adds the runs that began in `frame` to the counts, or takes them off: those that `band` has
    /// of the blocks which `wanted` names. It gets the first of 64 blocks and gives a bit for each.
    /// Returns whether there were any.
    pub(crate) fn step<const JOINS: bool>(
        &mut self,
        band: &BitSlicedBand,
        frame: FrameNumber,
        wanted: impl Fn(usize) -> u64,
    ) -> bool {
        let slot = (frame as usize) & BS_RING_MASK;
        if band.slot_frame[slot] != frame {
            return false;
        }
        let (tile_blocks, words) = (band.tile_blocks, band.tile_bmp_words);
        let mut changed = false;
        for tile in 0..band.num_tiles {
            let of_slot = tile * BS_RING_W + slot;
            for word in 0..words {
                let first = tile * tile_blocks + word * 64;
                let mut blocks = band.tile_has_start[of_slot * words + word];
                if blocks != 0 {
                    blocks &= wanted(first);
                }
                if blocks == 0 {
                    continue;
                }
                changed = true;
                let row = &band.start_ring[of_slot * tile_blocks + word * 64..];
                let groups = &mut self.0[first / LANES..];
                if tile_blocks.is_multiple_of(LANES) {
                    step::<JOINS>(groups, row.as_chunks().0, blocks);
                    continue;
                }
                // The blocks of the word may begin inside a group.
                let mut starts = [[0; LANES]; GROUPS + 1];
                while blocks != 0 {
                    let block = blocks.trailing_zeros() as usize;
                    blocks &= blocks - 1;
                    let at = first % LANES + block;
                    starts[at / LANES][at % LANES] = row[block];
                }
                step::<JOINS>(groups, &starts[..GROUPS], !0);
                if let Some(last) = groups.get_mut(GROUPS..) {
                    step::<JOINS>(last, &starts[GROUPS..], !0);
                }
            }
        }
        changed
    }

    /// A bit for each of the first 1,024 blocks that has a pixel with 4 runs or more.
    pub(crate) fn blocks_with_four(&self) -> [u64; 16] {
        let mut blocks = [0; 16];
        for (word, groups) in blocks.iter_mut().zip(self.0.chunks(64 / LANES)) {
            for (at, [_, _, four, eight, sixteen, thirty_two]) in groups.iter().enumerate() {
                for lane in 0..LANES {
                    let any = four[lane] | eight[lane] | sixteen[lane] | thirty_two[lane];
                    *word |= u64::from(any != 0) << (at * LANES + lane);
                }
            }
        }
        blocks
    }
}

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::*;

    /// The processor decides which form runs, so both are compared with counts in integers.
    #[test]
    fn both_forms_add_one_and_take_one_off() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for groups in [1, 3, 15, GROUPS] {
            let mut plain = vec![[[0; LANES]; 6]; groups];
            let mut expected = vec![[0_u8; 64]; groups * LANES];
            for step in 0..400 {
                // Up to 63 and back to 0, with pixels that stay where they are.
                let joins = step % 126 < 63;
                let marks = if step % 4 < 3 { !0 } else { random() };
                let mut starts = [[0; LANES]; GROUPS];
                let blocks = starts.iter_mut().flatten().zip(&mut expected);
                for (block, (word, counts)) in blocks.enumerate() {
                    if marks >> block & 1 == 0 {
                        // The word of a block without a mark is from an older frame.
                        *word = random();
                        continue;
                    }
                    let wanted = if step % 2 == 0 { !0 } else { random() };
                    for (bit, count) in counts.iter_mut().enumerate() {
                        let can = if joins { *count < 63 } else { *count > 0 };
                        if can && wanted >> bit & 1 != 0 {
                            *word |= 1 << bit;
                            *count = if joins { *count + 1 } else { *count - 1 };
                        }
                    }
                }
                let mut wide = plain.clone();
                if joins {
                    step_counts::<true>(&mut plain, &starts, marks);
                    step_counts_avx2::<true>(avx2, &mut wide, &starts, marks);
                } else {
                    step_counts::<false>(&mut plain, &starts, marks);
                    step_counts_avx2::<false>(avx2, &mut wide, &starts, marks);
                }
                assert_eq!(plain, wide, "step {step}");
                let counts = BandCounts(wide);
                for (block, expected) in expected.iter().enumerate() {
                    let words = counts.of(block);
                    for (bit, &count) in expected.iter().enumerate() {
                        let digits = (0..6).map(|digit| (words[digit] >> bit & 1) << digit);
                        assert_eq!(digits.sum::<u64>(), u64::from(count), "step {step}");
                    }
                }
            }
        }
    }
}
