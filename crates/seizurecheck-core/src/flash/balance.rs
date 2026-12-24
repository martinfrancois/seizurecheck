//! Balanced transitions: how many of the transitions of a flash area lie
//! where about as many pixels turned brighter as darker in the same frame.
//!
//! seizurecheck counts the transitions of every pixel, so an edge that moves
//! across pixels counts like a flash, see
//! `docs/adr/0140-motion-stays-in-the-flash-count.md`. A flash of an area
//! turns its pixels one way at a time. Motion turns some brighter and others
//! next to them darker, and so do areas that flash in opposite directions,
//! lights that are lit in turn and noise. The
//! numbers here say how much of a luminance flash failure is of that second
//! kind. A report states them. They change no verdict, failure, area or
//! count, see
//! `docs/adr/0158-a-luminance-flash-failure-says-how-many-of-its-transitions-balance.md`.

use super::counting::WithRuns;
use super::detection::Direction;
use crate::bands::Bands;
use crate::rule_set::BalanceLimit;
use crate::viewing_condition::ViewingCondition;

/// The side of a box in pixels of a 1920 by 1080 frame, the box the two
/// readings that were to take motion out of the count compared rising with
/// falling transitions in, see `docs/adr/0140-motion-stays-in-the-flash-count.md`
/// and `docs/adr/0156-a-shift-test-with-a-return-test-is-not-adopted-either.md`.
/// Changing it changes every share that ADR 0158 lists.
const BOX_SIDE_AT_1920_BY_1080: u32 = 128;

/// A box balances when its rising and falling transitions differ by a
/// quarter of their number or less, the balance limit of the same two
/// readings.
const BALANCE: BalanceLimit = BalanceLimit::share(1, 4);

/// The share of a failure's transitions that must be balanced for the
/// failure to name the interpretation that motion counts as flashing: one
/// eighth. It lies in the gap that ADR 0158 measured between flashes on a
/// picture that does not move and every failure on a moving picture, and it
/// is low on purpose: a note on a flash in a moving picture is true and
/// changes nothing, while no note on a pan is the miss that matters.
/// Changing it changes which failures name the interpretation, and no
/// verdict.
const NAMED_FROM: Share = Share {
    numerator: 1,
    denominator: 8,
};

/// A share of whole numbers, `numerator / denominator`.
#[derive(Clone, Copy, Debug)]
struct Share {
    numerator: u64,
    denominator: u64,
}

/// How many of a failure's transitions are balanced.
///
/// At each frame of the failure, the transitions counted are those of the
/// pixels of its flash area: the pixels with more runs within one second than
/// the flash limit allows, on the whole frame, that have an admitted
/// transition at that frame. The frame is cut into boxes on a fixed grid from
/// its top left corner, 128 pixels a side at 1920 by 1080 and scaled with the
/// frame. A box balances when the rising and the falling ones among these
/// transitions differ by a quarter of their number or less, and the
/// transitions of such a box are balanced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BalancedTransitions {
    /// The transitions of the pixels of the flash area, added up over the
    /// frames of the failure. At least the pixels of one box.
    pub transitions: u64,
    /// Those of them in boxes that balance.
    pub balanced: u64,
}

impl BalancedTransitions {
    /// Whether at least an eighth of the transitions are balanced. A failure
    /// then names the interpretation that motion counts as flashing. An
    /// eighth is no line between motion and flashing: flashes in a moving
    /// picture lie above it too (ADR 0158).
    #[must_use]
    pub fn name_the_interpretation(self) -> bool {
        // In 128 bits no product can overflow.
        u128::from(self.balanced) * u128::from(NAMED_FROM.denominator)
            >= u128::from(self.transitions) * u128::from(NAMED_FROM.numerator)
    }

    /// The transitions of both, for two frames of one failure.
    fn plus(self, other: Self) -> Self {
        Self {
            transitions: self.transitions + other.transitions,
            balanced: self.balanced + other.balanced,
        }
    }

    /// The transitions of a failure made one frame longer, where either the
    /// frames so far or the new frame can be without one.
    pub(crate) fn sum(so_far: Option<Self>, newest: Option<Self>) -> Option<Self> {
        match (so_far, newest) {
            (Some(so_far), Some(newest)) => Some(so_far.plus(newest)),
            (so_far, newest) => so_far.or(newest),
        }
    }
}

/// The rising and the falling transitions of one box, at the places
/// [`Direction::index`] gives.
type OfBox = [u32; 2];

/// The boxes of frames of one size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Boxes {
    /// The width of the frames, in pixels.
    width: usize,
    /// The side of a box, in pixels.
    side: usize,
    /// The boxes side by side in a frame, the last of them cut off by the
    /// frame's edge where the width is no multiple of the side.
    columns: usize,
    /// The rows of boxes in a frame, the last cut off the same way.
    rows: usize,
}

impl Boxes {
    /// The boxes of frames of `width` by `height` pixels.
    pub(crate) fn new(width: u32, height: u32) -> Self {
        // A box scales with the frame like a window of the default viewing
        // condition and is rounded down the same way, see
        // docs/adr/0049-flash-area-windows-scale-with-the-frame.md. It is no
        // part of the viewer's vision, so a stated screen does not change it.
        let side = ViewingCondition::default_window(
            BOX_SIDE_AT_1920_BY_1080,
            BOX_SIDE_AT_1920_BY_1080,
            width,
            height,
        )
        .width;
        let in_pixels = |number: u32| usize::try_from(number).expect("a frame fits in usize");
        let (width, height, side) = (in_pixels(width), in_pixels(height), in_pixels(side));
        Self {
            width,
            side,
            columns: width.div_ceil(side),
            rows: height.div_ceil(side),
        }
    }

    /// The balanced transitions of a failure whose frames added up to
    /// `summed`, or `None` when they hold fewer transitions than the pixels
    /// of one box. A share says
    /// how the transitions lie in boxes, and of fewer transitions than a box
    /// holds it says nothing: 3 balanced of 4 would name the interpretation
    /// on four pixels.
    pub(crate) fn at_least_a_box(
        self,
        summed: Option<BalancedTransitions>,
    ) -> Option<BalancedTransitions> {
        let pixels_of_a_box = u64::try_from(self.side * self.side).expect("a box fits in u64");
        summed.filter(|summed| summed.transitions >= pixels_of_a_box)
    }

    pub(crate) fn side(self) -> usize {
        self.side
    }

    pub(crate) fn columns(self) -> usize {
        self.columns
    }

    pub(crate) fn rows(self) -> usize {
        self.rows
    }

    #[expect(
        clippy::unused_self,
        reason = "method on Boxes matching the measure API"
    )]
    pub(crate) fn finalize(self, boxes: &[[u32; 2]]) -> Option<BalancedTransitions> {
        let mut found = BalancedTransitions {
            transitions: 0,
            balanced: 0,
        };
        for &[rising, falling] in boxes {
            let of_box = u64::from(rising) + u64::from(falling);
            found.transitions += of_box;
            if BALANCE.is_balanced(rising, falling) {
                found.balanced += of_box;
            }
        }
        (found.transitions > 0).then_some(found)
    }

    /// How many of the transitions of one frame are balanced: `transitions`
    /// holds the admitted transitions of the frame and `over` says which
    /// pixels are in the flash area. `None` when no pixel of the flash area
    /// has a transition.
    pub(crate) fn measure(
        self,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        bands: &Bands,
    ) -> Option<BalancedTransitions> {
        assert_eq!(
            bands.width(),
            self.width,
            "bands of frames as wide as the boxes"
        );
        let jobs = over
            .bands(bands)
            .zip(bands.of(transitions))
            .enumerate()
            .collect();
        let of_bands = bands.run(jobs, |(band, (over, transitions))| {
            self.count(Bands::first_row(band), over, transitions)
        });
        // A box can lie in several bands, so the boxes of all bands are added
        // up before any is held against the limit. Counts add up the same
        // way in any order; the bands are combined in theirs.
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        for (first_box, of_band) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
        }
        self.finalize(&boxes)
    }

    /// Like [`Self::measure`], reading compact 2-bit per-band transition bitsets directly
    /// so callers never need to unpack a dense `Option<Direction>` plane.
    pub(crate) fn measure_packed(
        self,
        over: WithRuns<'_>,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        bands: &Bands,
    ) -> Option<BalancedTransitions> {
        assert_eq!(
            bands.width(),
            self.width,
            "bands of frames as wide as the boxes"
        );
        let words_per_row = self.width.div_ceil(64);
        let aligned = self.width.is_multiple_of(64) && self.side.is_multiple_of(64);
        let jobs: Vec<_> = over.bands(bands).enumerate().collect();
        let of_bands = bands.run(jobs, |(band, over)| {
            let first_row = Bands::first_row(band);
            let first_box_row = first_row / self.side;
            let src = filtered
                .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                .or_else(|| packed.get(band).and_then(Option::as_ref));
            let Some((rise_b, fall_b)) = src else {
                return (first_box_row * self.columns, Vec::new());
            };
            if over.band_inactive() {
                return (first_box_row * self.columns, Vec::new());
            }
            let rows = rise_b.len() / words_per_row;
            let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
            let mut boxes = vec![OfBox::default(); self.columns * box_rows];
            if aligned {
                let blocks_per_row = self.width / 64;
                let blocks_per_box = self.side / 64;
                for row in 0..rows {
                    let box_row = (first_row + row) / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let row_block_base = row * blocks_per_row;
                    for bx in 0..blocks_per_row {
                        let r_mask = rise_b[w_base + bx];
                        let f_mask = fall_b[w_base + bx];
                        if (r_mask | f_mask) == 0 {
                            continue;
                        }
                        let active = over.block_active_mask_64(row_block_base + bx);
                        if active == 0 {
                            continue;
                        }
                        let of_box = &mut of_row[bx / blocks_per_box];
                        of_box[0] += (r_mask & active).count_ones();
                        of_box[1] += (f_mask & active).count_ones();
                    }
                }
            } else {
                for row in 0..rows {
                    let box_row = (first_row + row) / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let p_base = row * self.width;
                    for wi in 0..words_per_row {
                        let mut rb = rise_b[w_base + wi];
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && over.has(p_base + col) {
                                of_row[col / self.side][0] += 1;
                            }
                        }
                        let mut fb = fall_b[w_base + wi];
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && over.has(p_base + col) {
                                of_row[col / self.side][1] += 1;
                            }
                        }
                    }
                }
            }
            (first_box_row * self.columns, boxes)
        });
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        for (first_box, of_band) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
        }
        self.finalize(&boxes)
    }

    /// Like [`Self::measure_packed`], evaluating active pixels at historical frame
    /// `target_frame <= now` directly from `counter`'s 41-frame `(heads, spill)` arrays.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "box geometry, historical counter snapshot, packed bitsets, and thread pool"
    )]
    pub(crate) fn measure_packed_at_frame(
        self,
        counter: &super::counting::Counter,
        parent: Option<(&super::counting::Counter, &[Vec<u64>])>,
        place: usize,
        target_frame: super::clock::FrameNumber,
        target_wf: super::clock::FrameNumber,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        bands: &Bands,
    ) -> Option<BalancedTransitions> {
        let words_per_row = self.width.div_ceil(64);
        let aligned = self.width.is_multiple_of(64) && self.side.is_multiple_of(64);
        let num_bands = packed.len();
        let jobs: Vec<usize> = (0..num_bands).collect();
        let of_bands = bands.run(jobs, |band| {
            let first_row = Bands::first_row(band);
            let first_box_row = first_row / self.side;
            let src = filtered
                .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                .or_else(|| packed.get(band).and_then(Option::as_ref));
            let Some((rise_b, fall_b)) = src else {
                return (first_box_row * self.columns, Vec::new());
            };
            let self_ok = counter.band_newest_at(band, place) >= target_wf;
            let parent_ok = parent.is_some_and(|(p, _)| p.band_newest_at(band, place) >= target_wf);
            if !self_ok && !parent_ok {
                return (first_box_row * self.columns, Vec::new());
            }
            let rows = rise_b.len() / words_per_row;
            let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
            let mut boxes = vec![OfBox::default(); self.columns * box_rows];
            let delta_plans = counter.build_band_delta_plans(parent, band, target_frame, target_wf);
            if aligned {
                let blocks_per_row = self.width / 64;
                let blocks_per_box = self.side / 64;
                for row in 0..rows {
                    let box_row = (first_row + row) / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let row_block_base = row * blocks_per_row;
                    for bx in 0..blocks_per_row {
                        let r_mask = rise_b[w_base + bx];
                        let f_mask = fall_b[w_base + bx];
                        let cand = r_mask | f_mask;
                        if cand == 0 {
                            continue;
                        }
                        let active = counter.block_active_mask_at_frame_64_with_plan(
                            parent,
                            band,
                            row_block_base + bx,
                            place,
                            target_frame,
                            target_wf,
                            cand,
                            &delta_plans,
                        );
                        if active == 0 {
                            continue;
                        }
                        let of_box = &mut of_row[bx / blocks_per_box];
                        of_box[0] += (r_mask & active).count_ones();
                        of_box[1] += (f_mask & active).count_ones();
                    }
                }
            } else if self.width.is_multiple_of(64) {
                let blocks_per_row = self.width / 64;
                for row in 0..rows {
                    let y = first_row + row;
                    let box_row = y / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    let row_block_base = row * blocks_per_row;
                    for wi in 0..words_per_row {
                        let r_mask = rise_b[w_base + wi];
                        let f_mask = fall_b[w_base + wi];
                        let cand = r_mask | f_mask;
                        if cand == 0 {
                            continue;
                        }
                        let active = counter.block_active_mask_at_frame_64_with_plan(
                            parent,
                            band,
                            row_block_base + wi,
                            place,
                            target_frame,
                            target_wf,
                            cand,
                            &delta_plans,
                        );
                        if active == 0 {
                            continue;
                        }
                        let mut rb = r_mask & active;
                        let base_col = wi << 6;
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            of_row[(base_col + b) / self.side][0] += 1;
                        }
                        let mut fb = f_mask & active;
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            of_row[(base_col + b) / self.side][1] += 1;
                        }
                    }
                }
            } else {
                let has = counter.has_runs_at_frame(
                    parent,
                    place + 1,
                    target_frame,
                    target_wf,
                    super::counting::RunReadings::default(),
                );
                for row in 0..rows {
                    let y = first_row + row;
                    let box_row = y / self.side - first_box_row;
                    let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                    let w_base = row * words_per_row;
                    for wi in 0..words_per_row {
                        let mut rb = rise_b[w_base + wi];
                        while rb != 0 {
                            let b = rb.trailing_zeros() as usize;
                            rb &= rb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && has(col, y) {
                                of_row[col / self.side][0] += 1;
                            }
                        }
                        let mut fb = fall_b[w_base + wi];
                        while fb != 0 {
                            let b = fb.trailing_zeros() as usize;
                            fb &= fb - 1;
                            let col = (wi << 6) + b;
                            if col < self.width && has(col, y) {
                                of_row[col / self.side][1] += 1;
                            }
                        }
                    }
                }
            }
            (first_box_row * self.columns, boxes)
        });
        let mut boxes = vec![OfBox::default(); self.columns * self.rows];
        for (first_box, of_band) in of_bands {
            for (of_box, of_band) in boxes[first_box..].iter_mut().zip(of_band) {
                of_box[0] += of_band[0];
                of_box[1] += of_band[1];
            }
        }
        self.finalize(&boxes)
    }

    /// The transitions of the flash area in each box that the rows of one
    /// band reach into, with the place of the first of these boxes among
    /// the boxes of the frame in row order. The band starts at row
    /// `first_row` of the frame.
    fn count(
        self,
        first_row: usize,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
    ) -> (usize, Vec<OfBox>) {
        let first_box_row = first_row / self.side;
        if over.band_inactive() {
            return (first_box_row * self.columns, Vec::new());
        }
        let rows = transitions.len() / self.width;
        let box_rows = (first_row + rows).div_ceil(self.side) - first_box_row;
        let mut boxes = vec![OfBox::default(); self.columns * box_rows];
        if self.width.is_multiple_of(64) && self.side.is_multiple_of(64) {
            let blocks_per_row = self.width / 64;
            let blocks_per_box = self.side / 64;
            for (row, tr_row) in transitions.chunks_exact(self.width).enumerate() {
                let box_row = (first_row + row) / self.side - first_box_row;
                let of_row = &mut boxes[box_row * self.columns..][..self.columns];
                let row_block_base = row * blocks_per_row;
                for (bx, tr64) in tr_row.as_chunks::<64>().0.iter().enumerate() {
                    let mut r_flags = [0_u8; 64];
                    let mut f_flags = [0_u8; 64];
                    let mut any = 0_u8;
                    for k in 0..64 {
                        let r = u8::from(tr64[k] == Some(Direction::Rising));
                        let f = u8::from(tr64[k] == Some(Direction::Falling));
                        r_flags[k] = r;
                        f_flags[k] = f;
                        any |= r | f;
                    }
                    if any == 0 {
                        continue;
                    }
                    let active = over.block_active_mask_64(row_block_base + bx);
                    if active == 0 {
                        continue;
                    }
                    let r_mask = super::detection::pack_flags_64(&r_flags, 64);
                    let f_mask = super::detection::pack_flags_64(&f_flags, 64);
                    let of_box = &mut of_row[bx / blocks_per_box];
                    of_box[0] += (r_mask & active).count_ones();
                    of_box[1] += (f_mask & active).count_ones();
                }
            }
            return (first_box_row * self.columns, boxes);
        }
        let rows = over
            .every(self.width)
            .zip(transitions.chunks_exact(self.width));
        for (row, (over, transitions)) in rows.enumerate() {
            let box_row = (first_row + row) / self.side - first_box_row;
            let of_row = &mut boxes[box_row * self.columns..][..self.columns];
            let parts = over.every(self.side).zip(transitions.chunks(self.side));
            for (of_box, (over, transitions)) in of_row.iter_mut().zip(parts) {
                for (pixel, transition) in transitions.iter().enumerate() {
                    // Most pixels of most frames have no transition, and
                    // only the others read their run.
                    if let Some(direction) = transition
                        && over.has(pixel)
                    {
                        of_box[direction.index()] += 1;
                    }
                }
            }
        }
        (first_box_row * self.columns, boxes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_128_pixels_at_1920_by_1080_and_follows_the_larger_scale() {
        let side = |width, height| Boxes::new(width, height).side;
        assert_eq!(side(1920, 1080), 128);
        assert_eq!(side(3840, 2160), 256);
        assert_eq!(side(1280, 720), 85);
        // 480 / 1920 is a quarter and 480 / 1080 is 0.444: 128 x 0.444 = 56.9.
        assert_eq!(side(480, 480), 56);
        assert_eq!(side(8, 8), 1);
    }

    #[test]
    fn the_last_boxes_are_cut_off_by_the_edge_of_the_frame() {
        let boxes = Boxes::new(1920, 1080);
        assert_eq!((boxes.columns, boxes.rows), (15, 9));
    }

    #[test]
    fn an_eighth_of_the_transitions_names_the_interpretation() {
        let of = |transitions, balanced| {
            BalancedTransitions {
                transitions,
                balanced,
            }
            .name_the_interpretation()
        };
        assert!(of(8, 1));
        assert!(of(800, 100));
        assert!(!of(801, 100));
        assert!(of(2, 1));
        assert!(!of(9, 1));
        assert!(!of(1, 0));
        assert!(of(u64::MAX, u64::MAX));
        // u64::MAX is 8 x (u64::MAX / 8) + 7.
        assert!(of(u64::MAX, u64::MAX / 8 + 1));
        assert!(!of(u64::MAX, u64::MAX / 8));
    }

    #[test]
    fn a_failure_with_fewer_transitions_than_a_box_holds_has_no_sign() {
        let boxes = Boxes::new(1920, 1080);
        let of = |transitions| {
            Some(BalancedTransitions {
                transitions,
                balanced: transitions,
            })
        };
        assert_eq!(boxes.at_least_a_box(of(128 * 128)), of(128 * 128));
        assert_eq!(boxes.at_least_a_box(of(128 * 128 - 1)), None);
        assert_eq!(boxes.at_least_a_box(None), None);
        // At 1280 by 720 a box is 85 pixels a side.
        let boxes = Boxes::new(1280, 720);
        assert_eq!(boxes.at_least_a_box(of(85 * 85)), of(85 * 85));
        assert_eq!(boxes.at_least_a_box(of(85 * 85 - 1)), None);
    }

    #[test]
    fn frames_without_a_transition_add_nothing() {
        let some = BalancedTransitions {
            transitions: 5,
            balanced: 2,
        };
        assert_eq!(BalancedTransitions::sum(None, None), None);
        assert_eq!(BalancedTransitions::sum(Some(some), None), Some(some));
        assert_eq!(BalancedTransitions::sum(None, Some(some)), Some(some));
        assert_eq!(
            BalancedTransitions::sum(Some(some), Some(some)),
            Some(BalancedTransitions {
                transitions: 10,
                balanced: 4,
            })
        );
    }
}
