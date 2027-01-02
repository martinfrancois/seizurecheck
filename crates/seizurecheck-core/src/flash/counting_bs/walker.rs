//! The counts of a band at earlier frames of a batch.

use super::{BandCounts, BitSlicedBand, for_changed_frames};
use crate::flash::clock::FrameNumber;

/// The counts of a band at one frame of a batch after another, each worked out from the one
/// before. Going from one frame to the next costs the runs that began in the frames which only one
/// of the two windows has.
///
/// It also goes back over the pauses, where the band has any, so that a block needs no search for
/// the pause it had at a frame.
pub(crate) struct BandCntWalker<'a> {
    bs: &'a BitSlicedBand,
    cnt: BandCounts,
    pause_cur: Vec<([u64; 6], FrameNumber)>,
    pause_undo_order: Vec<usize>,
    pause_undo_pos: usize,
    pause_cur_tf: FrameNumber,
    cur_tf: FrameNumber,
    cur_wf: FrameNumber,
}

impl<'a> BandCntWalker<'a> {
    pub(crate) fn new(bs: &'a BitSlicedBand) -> Self {
        let (pause_cur, pause_undo_order, pause_undo_pos, pause_cur_tf) =
            if !bs.pause_undo.is_empty() && !bs.pause_blocks.is_empty() {
                let cur = bs
                    .pause_blocks
                    .iter()
                    .map(|&pb| (pb, bs.band_epoch))
                    .collect();
                let mut order: Vec<usize> = (0..bs.pause_undo.len()).collect();
                order.sort_unstable_by_key(|&i| (bs.pause_undo[i].write_frame, i));
                let pos = order.len();
                (cur, order, pos, bs.last_now)
            } else {
                (Vec::new(), Vec::new(), 0, bs.last_now)
            };
        Self {
            bs,
            cnt: BandCounts::new(bs.core.iter().map(|block| block.cnt)),
            pause_cur,
            pause_undo_order,
            pause_undo_pos,
            pause_cur_tf,
            cur_tf: bs.last_now,
            cur_wf: bs.cur_wf,
        }
    }

    /// Steps the cached `[cur_wf, cur_tf]` counts and optional `pause_cur` state
    /// to exact `[target_wf, target_frame]`.
    pub(crate) fn step_to(&mut self, target_frame: FrameNumber, target_wf: FrameNumber) {
        if target_frame == self.cur_tf && target_wf == self.cur_wf {
            return;
        }
        let from = (self.cur_tf, self.cur_wf);
        for_changed_frames(from, (target_frame, target_wf), |frame, entering| {
            if entering {
                self.cnt.step::<true>(self.bs, frame, |_| !0);
            } else {
                self.cnt.step::<false>(self.bs, frame, |_| !0);
            }
        });
        // Increment frames entering on the right (rare non-monotonic target_frame > cur_tf).
        if target_frame > self.cur_tf {
            let inc_lo = (self.cur_tf + 1).max(target_wf);
            for t in inc_lo..=target_frame {
                self.cnt.step::<true>(self.bs, t, |_| !0);
            }
        }
        if !self.pause_cur.is_empty() && target_frame != self.pause_cur_tf {
            if target_frame > self.pause_cur_tf {
                for (dst, &pb) in self.pause_cur.iter_mut().zip(&self.bs.pause_blocks) {
                    *dst = (pb, self.bs.band_epoch);
                }
                self.pause_undo_pos = self.pause_undo_order.len();
            }
            while self.pause_undo_pos > 0 {
                let idx = self.pause_undo_order[self.pause_undo_pos - 1];
                let u = &self.bs.pause_undo[idx];
                if u.write_frame <= target_frame {
                    break;
                }
                self.pause_cur[usize::from(u.blk)] = (u.old, u.old_epoch);
                self.pause_undo_pos -= 1;
            }
            self.pause_cur_tf = target_frame;
        }
        self.cur_tf = target_frame;
        self.cur_wf = target_wf;
    }

    #[inline]
    pub(crate) fn cnt(&self) -> &BandCounts {
        &self.cnt
    }

    /// A bit for each block that has a pixel with 4 runs or more, in a band of up to 1,024 blocks.
    pub(crate) fn blk_ge4(&self) -> Option<[u64; 16]> {
        (self.bs.num_blocks <= 1024).then(|| self.cnt.blocks_with_four())
    }

    #[inline]
    pub(crate) fn pause_cur(&self) -> Option<&[([u64; 6], FrameNumber)]> {
        (!self.pause_cur.is_empty()).then_some(self.pause_cur.as_slice())
    }
}
