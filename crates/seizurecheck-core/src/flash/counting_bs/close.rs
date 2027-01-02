//! The leading edges of four neighbouring blocks at a time.

use core::cell::Cell;

use super::{BS_RING_W, BandAtFrame, BitSlicedBand, CloseWindowSlots, cnt_ge_mask};
use crate::flash::clock::FrameNumber;

/// The blocks that are looked at together.
const LANES: usize = 4;

/// The runs of four neighbouring blocks that began in the frames of a window, in the ring of a
/// band.
struct RunsOfFour<'a> {
    slots: &'a CloseWindowSlots,
    /// The ring from the word of the first block on, and how far the slots are from each other.
    starts: &'a [u64],
    blocks_of_slot: usize,
    /// The bitmaps from the word of the blocks on, how far the slots are from each other, and the
    /// bit of the first block.
    marks: &'a [u64],
    words_of_slot: usize,
    bit: usize,
}

/// The pixels of `need` that have two runs of the same direction as the one before the newest
/// that began less than `edge_frames` frames from each other.
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "compiled once for every processor and once for those with AVX2"
)]
fn find_close_runs(runs: &RunsOfFour<'_>, need: [u64; LANES], edge_frames: usize) -> [u64; LANES] {
    let mut close = [0; LANES];
    // Whether the next run back has the direction of the newest one or the other one.
    let mut other = [0; LANES];
    // The steps back at which runs of the other direction began, and the first that is near.
    let mut steps = [0; BS_RING_W];
    let mut found = [[0; LANES]; BS_RING_W];
    let (mut first, mut len) = (0, 0);
    let window = &runs.slots;
    for step in 0..window.span {
        if !window.has_slot[step] {
            continue;
        }
        let slot = usize::from(window.slot[step]);
        let marks = runs.marks[slot * runs.words_of_slot] >> runs.bit;
        if marks & ((1 << LANES) - 1) == 0 {
            continue;
        }
        let words = &runs.starts[slot * runs.blocks_of_slot..][..LANES];
        let mut begun = [0; LANES];
        let mut any = 0;
        for lane in 0..LANES {
            // The word of a block without a mark is from an older frame.
            let marked = 0_u64.wrapping_sub(marks >> lane & 1);
            let starts = words[lane] & marked & need[lane];
            begun[lane] = starts & other[lane];
            other[lane] ^= starts;
            any |= begun[lane];
        }
        if any == 0 {
            continue;
        }
        while first < len && steps[first] + edge_frames <= step {
            first += 1;
        }
        let mut near = [0; LANES];
        for before in &found[first..len] {
            for (near, before) in near.iter_mut().zip(before) {
                *near |= before;
            }
        }
        let mut left = 0;
        for lane in 0..LANES {
            close[lane] |= begun[lane] & near[lane];
            left |= need[lane] & !close[lane];
        }
        if left == 0 {
            break;
        }
        (steps[len], found[len]) = (step, begun);
        len += 1;
    }
    close
}

#[cfg(target_arch = "x86_64")]
fearless_simd::kernel! {
    /// As [`find_close_runs`], with the instructions of a processor that has AVX2.
    fn find_close_runs_avx2(
        _avx2: Avx2,
        runs: &RunsOfFour<'_>,
        need: [u64; LANES],
        edge_frames: usize,
    ) -> [u64; LANES] {
        find_close_runs(runs, need, edge_frames)
    }
}

/// What the last four blocks gave.
#[derive(Clone, Copy, Debug, Default)]
struct Four {
    /// The first block plus 1, or 0 where there are none yet.
    after_first: usize,
    need: [u64; LANES],
    close: [u64; LANES],
}

/// The blocks that were worked out together with one before them.
#[derive(Debug, Default)]
pub(super) struct BlocksAhead(Cell<Four>);

impl BitSlicedBand {
    /// The close runs of the blocks from `first` on, whose place in their tile is `of_tile`.
    fn close_runs_of_four(
        &self,
        [first, tile, of_tile]: [usize; 3],
        need: [u64; LANES],
        edge_frames: usize,
        slots: &CloseWindowSlots,
    ) -> [u64; LANES] {
        debug_assert!(first < self.num_blocks && of_tile % LANES == 0);
        let runs = RunsOfFour {
            slots,
            starts: &self.start_ring[tile * BS_RING_W * self.tile_blocks + of_tile..],
            blocks_of_slot: self.tile_blocks,
            marks: &self.tile_has_start[tile * BS_RING_W * self.tile_bmp_words + of_tile / 64..],
            words_of_slot: self.tile_bmp_words,
            bit: of_tile % 64,
        };
        #[cfg(target_arch = "x86_64")]
        if let Some(avx2) = crate::simd::avx2() {
            return find_close_runs_avx2(avx2, &runs, need, edge_frames);
        }
        find_close_runs(&runs, need, edge_frames)
    }
}

/// The pixels that have so many runs in the window that two of each direction are close to each
/// other, where three times the distance of close runs is the length of the window or more.
/// `paused` has the pixels whose oldest run followed a pause.
fn surely_close(cnt: &[u64; 6], paused: u64) -> u64 {
    cnt_ge_mask(cnt, 8) & !paused | cnt_ge_mask(cnt, 9)
}

impl BandAtFrame<'_> {
    /// As [`BitSlicedBand::close_edges_masks_with_slots_cur`] with the pixels `over` of block
    /// `blk`, those of them that count without the pauses, and the paused ones. `thresh` is the
    /// count from which a pixel of any block is over the limit.
    #[expect(
        clippy::too_many_arguments,
        reason = "the arguments of the form for one block, and the limit"
    )]
    pub(super) fn close_edges(
        &self,
        blk: usize,
        cnt: &[u64; 6],
        [over, without, paused]: [u64; 3],
        frame: FrameNumber,
        window_from: FrameNumber,
        edge_frames: u32,
        thresh: usize,
    ) -> (u64, u64) {
        // Four runs of the direction of the newest one lie in the window, which is shorter than
        // three times the distance of close runs, so only the other direction is looked at.
        if 3 * edge_frames > frame.saturating_sub(window_from) {
            let sure = surely_close(cnt, paused);
            let need = over & !sure;
            if need == 0 {
                return (over, without);
            }
            if need & paused == 0
                && let Some(close) = self.close_among_four(blk, need, edge_frames, |blk| {
                    let Some((cnt, over)) = self.over(blk, thresh) else {
                        return 0;
                    };
                    let (band, cur) = (self.band, self.pause_cur);
                    let paused = band.paused_in_win_mask_with_cur(blk, frame, window_from, cur);
                    let need = over & !surely_close(&cnt, paused);
                    if need & paused == 0 { need } else { 0 }
                })
            {
                return (over & (sure | close), without & (sure | close));
            }
        }
        self.band.close_edges_masks_with_slots_cur(
            blk,
            cnt,
            over,
            without,
            paused,
            frame,
            window_from,
            edge_frames,
            self.close_slots(),
            self.pause_cur,
        )
    }

    /// The pixels of `need` in block `blk` with close runs, or nothing at the end of a tile with
    /// fewer blocks. `need_of` gives the pixels that the blocks after it are going to ask for.
    fn close_among_four(
        &self,
        blk: usize,
        need: u64,
        edge_frames: u32,
        need_of: impl Fn(usize) -> u64,
    ) -> Option<u64> {
        let band = self.band;
        let (tile, of_tile) = band.tile_pos(blk);
        let lane = of_tile % LANES;
        if of_tile - lane + LANES > band.tile_blocks {
            return None;
        }
        let first = blk - lane;
        let mut four = self.ahead.0.get();
        if four.after_first != first + 1 || four.need[lane] != need {
            four.after_first = first + 1;
            four.need = core::array::from_fn(|other| match other.cmp(&lane) {
                core::cmp::Ordering::Equal => need,
                core::cmp::Ordering::Greater if first + other < band.num_blocks => {
                    need_of(first + other)
                }
                _ => 0,
            });
            let at = [first, tile, of_tile - lane];
            let slots = self.close_slots();
            four.close = band.close_runs_of_four(at, four.need, edge_frames as usize, slots);
            self.ahead.0.set(four);
        }
        Some(four.close[lane])
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BandCntWalker, BsDeltaAcc};
    use super::*;

    /// A band after 60 frames in which most pixels change every few frames, and some after a pause.
    fn flashing_band(
        blocks: usize,
        tile_blocks: usize,
        window: u32,
        pauses: bool,
    ) -> BitSlicedBand {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64 ^ blocks as u64;
        let mut random = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let mut band = BitSlicedBand::new_tiled(blocks * 64, tile_blocks);
        let mut rising = vec![0_u64; blocks];
        for frame in 1..=60_u32 {
            let from = (frame + 1).saturating_sub(window).max(1);
            let old_from = frame.saturating_sub(window).max(1);
            if frame % 20 == 1 {
                band.begin_batch_frames(frame, frame + 19, from);
            }
            let mut acc = BsDeltaAcc::ZERO;
            for (blk, rising) in rising.iter_mut().enumerate() {
                // Every block has a pace of its own, and a tenth of them rest. A run that follows a
                // pause needs a whole window without a change, and then the direction from before.
                let pause = pauses && blk % 4 == 1 && (6..8 + window).contains(&frame);
                let changed = match (blk % 10, blk % 3) {
                    _ if pause => 0,
                    (7, _) => 0,
                    (_, 0) => random() & random(),
                    (_, 1) => random() | random(),
                    _ => random(),
                };
                // Without pauses each change goes the other way than the one before.
                let ways = if pauses { random() | random() } else { !0 };
                let up = changed & !*rising;
                let down = changed & *rising;
                *rising ^= changed & ways;
                band.record_block_acc(blk, up, down, frame, old_from, from, 7, &mut acc);
            }
            acc.flush();
            band.cur_wf = from;
            band.last_now = frame;
        }
        band
    }

    #[test]
    fn four_blocks_at_a_time_have_the_same_close_edges_as_one() {
        let (mut close, mut apart, mut paused_blocks) = (0, 0, 0);
        for (blocks, tile_blocks) in [(120, 60), (76, 38), (9, 9), (3, 3), (130, 130)] {
            for (window, edge_frames) in [(24, 8), (24, 9), (25, 4), (30, 11), (50, 17), (13, 2)] {
                for pauses in [false, true] {
                    let band = flashing_band(blocks, tile_blocks, window, pauses);
                    let mut walker = BandCntWalker::new(&band);
                    for frame in (42..=60).rev() {
                        let from = (frame + 1_u32).saturating_sub(window).max(1);
                        walker.step_to(frame, from);
                        for walker in [Some(&walker), None] {
                            let at = BandAtFrame::new(&band, walker, true, frame, from);
                            for blk in 0..blocks {
                                let Some((cnt, over)) = at.over(blk, 7) else {
                                    continue;
                                };
                                let cur = at.pause_cur;
                                let paused =
                                    band.paused_in_win_mask_with_cur(blk, frame, from, cur);
                                let without = over & !(paused & super::super::cnt_eq_mask(&cnt, 7));
                                let expected = band.close_edges_masks_with_slots_cur(
                                    blk,
                                    &cnt,
                                    over,
                                    without,
                                    paused,
                                    frame,
                                    from,
                                    edge_frames,
                                    at.close_slots(),
                                    cur,
                                );
                                let masks = [over, without, paused];
                                let found =
                                    at.close_edges(blk, &cnt, masks, frame, from, edge_frames, 7);
                                assert_eq!(
                                    found, expected,
                                    "{blocks} blocks, window {window}, {edge_frames} frames, \
                                     pauses {pauses}, frame {frame}, block {blk}"
                                );
                                close += expected.0.count_ones();
                                apart += (over & !expected.0).count_ones();
                                paused_blocks += u32::from(paused & over != 0);
                            }
                        }
                    }
                }
            }
        }
        assert!(
            close > 1_000 && apart > 1_000 && paused_blocks > 1_000,
            "{close} close, {apart} apart, {paused_blocks} with pauses"
        );
    }

    /// The processor decides which form runs, so the plain one is compared on its own.
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn the_plain_form_finds_the_same_close_runs() {
        let Some(avx2) = crate::simd::avx2() else {
            return;
        };
        let band = flashing_band(60, 60, 24, false);
        let slots = band.build_close_window_slots(60, 37);
        for of_tile in (0..60).step_by(LANES) {
            for edge_frames in 1..=24 {
                let runs = RunsOfFour {
                    slots: &slots,
                    starts: &band.start_ring[of_tile..],
                    blocks_of_slot: band.tile_blocks,
                    marks: &band.tile_has_start,
                    words_of_slot: band.tile_bmp_words,
                    bit: of_tile,
                };
                let need = [!0, 0x0F0F_0F0F_F0F0_F0F0, 0, 1 << 63 | 1];
                assert_eq!(
                    find_close_runs(&runs, need, edge_frames),
                    find_close_runs_avx2(avx2, &runs, need, edge_frames)
                );
            }
        }
    }
}
