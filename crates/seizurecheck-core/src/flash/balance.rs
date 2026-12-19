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
use super::history::History;
use crate::bands::Bands;
use crate::flash::clock::FrameNumber;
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

/// A whole-pixel shift `(dx, dy)` mapping `previous` onto `current`:
/// `current(x, y)` is compared with `previous(x + dx, y + dy)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shift {
    dx: isize,
    dy: isize,
}

/// One rectangular tile `[x0..x1) x [y0..y1)` of pixels in a frame.
#[derive(Clone, Copy, Debug)]
struct Tile {
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

/// Flat row-major grid of per-tile `(min, max)` luminance bounds for one frame.
#[derive(Debug)]
pub(crate) struct TileBounds {
    cols: usize,
    data: Vec<(u32, u32)>,
}

impl TileBounds {
    pub(crate) fn empty(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            data: vec![(u32::MAX, 0_u32); cols * rows],
        }
    }

    #[inline]
    pub(crate) fn row(&self, ty: usize) -> &[(u32, u32)] {
        let start = ty * self.cols;
        &self.data[start..start + self.cols]
    }

    #[inline]
    pub(crate) fn row_mut(&mut self, ty: usize) -> &mut [(u32, u32)] {
        let start = ty * self.cols;
        &mut self.data[start..start + self.cols]
    }

    /// Computes per-tile `(min, max)` bounds for a single luminance plane.
    pub(crate) fn from_plane(
        plane: &[u32],
        width: usize,
        height: usize,
        tile_side: usize,
        bands: &Bands,
    ) -> Self {
        let tile_cols = width.div_ceil(tile_side);
        let tile_rows = height.div_ceil(tile_side);
        let jobs: Vec<usize> = (0..tile_rows).collect();
        let rows: Vec<Vec<(u32, u32)>> = bands.run(jobs, |ty| {
            let y0 = ty * tile_side;
            let y1 = (y0 + tile_side).min(height);
            let mut out = vec![(u32::MAX, 0_u32); tile_cols];
            for y in y0..y1 {
                let row_slice = &plane[y * width..(y + 1) * width];
                fold_row_into_tile_bounds(row_slice, tile_side, &mut out);
            }
            out
        });
        let mut data = Vec::with_capacity(tile_cols * tile_rows);
        for row in rows {
            data.extend_from_slice(&row);
        }
        Self {
            cols: tile_cols,
            data,
        }
    }
}

/// Folds one horizontal row of luminance samples into per-tile `(min, max)` bounds.
#[inline]
pub(crate) fn fold_row_into_tile_bounds(
    row_lum: &[u32],
    tile_side: usize,
    row_bounds: &mut [(u32, u32)],
) {
    for (chunk, dst) in row_lum.chunks(tile_side).zip(row_bounds.iter_mut()) {
        let mut lo = dst.0;
        let mut hi = dst.1;
        for &v in chunk {
            lo = lo.min(v);
            hi = hi.max(v);
        }
        *dst = (lo, hi);
    }
}

type TileBoundsGrid = TileBounds;
type MotionCacheEntry = (
    (super::clock::FrameNumber, u32),
    std::sync::Arc<FrameShiftCache>,
);

/// Shared per-frame cache of tile min/max bounds and verified non-repeating
/// motion shifts for one `(photometry, frame, residual)` triple, so multiple
/// rule sets evaluating the same failing frame reuse work lock-free.
#[derive(Debug)]
pub(crate) struct FrameShiftCache {
    global_disjoint: std::sync::OnceLock<bool>,
    bounds: std::sync::OnceLock<(TileBoundsGrid, TileBoundsGrid)>,
    shifts: Vec<std::sync::OnceLock<Option<Shift>>>,
}

impl FrameShiftCache {
    pub(crate) fn new(tile_cols: usize, tile_rows: usize) -> Self {
        let total = tile_cols * tile_rows;
        let mut shifts = Vec::with_capacity(total);
        for _ in 0..total {
            shifts.push(std::sync::OnceLock::new());
        }
        Self {
            global_disjoint: std::sync::OnceLock::new(),
            bounds: std::sync::OnceLock::new(),
            shifts,
        }
    }
}

/// Small bounded cache of recent [`FrameShiftCache`] entries per photometry.
#[derive(Debug, Default)]
pub(crate) struct MotionCache {
    entries: std::sync::Mutex<Vec<MotionCacheEntry>>,
}

impl MotionCache {
    pub(crate) fn get_or_init(
        &self,
        frame: super::clock::FrameNumber,
        residual: u32,
        boxes: Boxes,
    ) -> std::sync::Arc<FrameShiftCache> {
        let key = (frame, residual);
        let mut guard = self.entries.lock().expect("motion cache lock");
        if let Some((_, entry)) = guard.iter().find(|(k, _)| *k == key) {
            return std::sync::Arc::clone(entry);
        }
        let tile_side = boxes.tile_side();
        let entry = std::sync::Arc::new(FrameShiftCache::new(
            boxes.width.div_ceil(tile_side),
            boxes.height.div_ceil(tile_side),
        ));
        if guard.len() >= 16 {
            guard.remove(0);
        }
        guard.push((key, std::sync::Arc::clone(&entry)));
        entry
    }
}

/// The three consecutive luminance planes (`N`, `N - 1`, `N - 2`) and residual
/// tolerance needed to measure how many transitions of a failing frame look
/// like motion over non-repeating content.
#[derive(Clone, Copy)]
pub(crate) struct MotionContext<'a> {
    pub(crate) current: &'a [u32],
    pub(crate) previous: &'a [u32],
    pub(crate) before_previous: &'a [u32],
    pub(crate) residual: u32,
    pub(crate) shift_cache: Option<&'a FrameShiftCache>,
    pub(crate) cur_bounds: Option<&'a TileBounds>,
    pub(crate) prev_bounds: Option<&'a TileBounds>,
}

/// A quarter of the critical luminance difference, in photometry units
/// (`1 / 65,536 cd/m2`), floored at `1`.
pub(crate) fn motion_residual(least_change_cd_m2: u32) -> u32 {
    let units =
        u64::from(least_change_cd_m2) * u64::from(crate::photometry::LUMINANCE_UNITS_PER_CD_M2);
    u32::try_from((units / 4).max(1)).unwrap_or(u32::MAX)
}

/// Builds a [`MotionContext`] for `number` from `luminance` when frames
/// `number`, `number - 1`, and `number - 2` are all retained.
pub(crate) fn motion_context_from_history(
    luminance: &History<u32>,
    number: FrameNumber,
    residual: u32,
) -> Option<MotionContext<'_>> {
    let prev_num = number.checked_sub(1)?;
    let before_num = number.checked_sub(2)?;
    let current = luminance.frame_slice(number)?;
    let previous = luminance.frame_slice(prev_num)?;
    let before_previous = luminance.frame_slice(before_num)?;
    Some(MotionContext {
        current,
        previous,
        before_previous,
        residual,
        shift_cache: None,
        cur_bounds: None,
        prev_bounds: None,
    })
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
    /// Those of them whose change a shift of the frame before explains, over
    /// content that does not repeat within five steps along the shift. This
    /// is the sixth attempt of issue 37, measured without deciding anything.
    pub motion: u64,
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
            motion: self.motion + other.motion,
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
    /// The height of the frames, in pixels.
    height: usize,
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
            height,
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
            motion: 0,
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

    /// Side of a block-matching tile in pixels: a quarter of a box, floored at 16
    /// so small frames still hold enough structure per tile to reject false matches.
    pub(crate) fn tile_side_for(self) -> usize {
        self.tile_side()
    }

    fn tile_side(self) -> usize {
        (self.side / 4).max(16)
    }

    /// Maximum whole-pixel displacement searched in each axis.
    fn motion_reach(self) -> isize {
        isize::try_from((self.side / 8).max(8)).expect("motion reach fits in isize")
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
        motion: Option<MotionContext<'_>>,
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
        let mut found = self.finalize(&boxes)?;
        if let Some(motion) = motion {
            found.motion = self.measure_motion_dense(over, transitions, motion, bands);
        }
        Some(found)
    }

    /// Like [`Self::measure`], reading compact 2-bit per-band transition bitsets directly
    /// so callers never need to unpack a dense `Option<Direction>` plane.
    pub(crate) fn measure_packed(
        self,
        over: WithRuns<'_>,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        bands: &Bands,
        motion: Option<MotionContext<'_>>,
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
        let mut found = self.finalize(&boxes)?;
        if let Some(motion) = motion {
            found.motion = self.measure_motion_packed(over, packed, filtered, motion, bands);
        }
        Some(found)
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

    /// Counts how many active transitions at historical frame `target_frame <= now`
    /// look like motion over non-repeating content, running in parallel on `bands`.
    #[expect(
        clippy::too_many_arguments,
        clippy::too_many_lines,
        reason = "historical counter snapshot, packed transitions, luminance context, and thread pool"
    )]
    pub(crate) fn measure_motion_packed_at_frame(
        self,
        counter: &super::counting::Counter,
        parent: Option<(&super::counting::Counter, &[Vec<u64>])>,
        place: usize,
        target_frame: super::clock::FrameNumber,
        target_wf: super::clock::FrameNumber,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        if let Some(cache) = motion.shift_cache
            && cache.global_disjoint.get() == Some(&true)
        {
            return 0;
        }
        let words_per_row = self.width.div_ceil(64);
        let width_aligned = self.width.is_multiple_of(64);
        let blocks_per_row = self.width / 64;
        let band_rows = crate::bands::BAND_ROWS;
        let num_bands = packed.len();
        let active_bands: Vec<bool> = (0..num_bands)
            .map(|band| {
                let src = filtered
                    .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                    .or_else(|| packed.get(band).and_then(Option::as_ref));
                src.is_some()
                    && (counter.band_newest_at(band, place) >= target_wf
                        || parent.is_some_and(|(p, _)| p.band_newest_at(band, place) >= target_wf))
            })
            .collect();
        let mut band_plans = Vec::with_capacity(num_bands);
        for _ in 0..num_bands {
            band_plans.push(std::sync::OnceLock::new());
        }

        let first_active_band = active_bands.iter().position(|&a| a);
        let Some(first_b) = first_active_band else {
            return 0;
        };
        let last_b = active_bands.iter().rposition(|&a| a).unwrap_or(first_b);
        let active_y0 = first_b * band_rows;
        let active_y1 = ((last_b + 1) * band_rows).min(self.height);
        self.measure_motion_in_rows(motion, bands, active_y0..active_y1, |tile, visit| {
            let first_band = tile.y0 / band_rows;
            let last_band = (tile.y1 - 1) / band_rows;
            for (band, plan_slot) in band_plans
                .iter()
                .enumerate()
                .take(last_band + 1)
                .skip(first_band)
            {
                if !active_bands.get(band).copied().unwrap_or(false) {
                    continue;
                }
                let src = filtered
                    .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                    .or_else(|| packed.get(band).and_then(Option::as_ref));
                let Some((rise_b, fall_b)) = src else {
                    continue;
                };
                let band_y0 = Bands::first_row(band);
                let y_start = tile.y0.max(band_y0);
                let y_end = tile.y1.min(band_y0 + rise_b.len() / words_per_row);
                let w0 = tile.x0 / 64;
                let w1 = (tile.x1 - 1) / 64;
                if width_aligned {
                    let delta_plans = plan_slot.get_or_init(|| {
                        counter.build_band_delta_plans(parent, band, target_frame, target_wf)
                    });
                    for y in y_start..y_end {
                        let local_row = y - band_y0;
                        let w_base = local_row * words_per_row;
                        let row_block_base = local_row * blocks_per_row;
                        for wi in w0..=w1 {
                            let cand = rise_b[w_base + wi] | fall_b[w_base + wi];
                            if cand == 0 {
                                continue;
                            }
                            let mut active = counter.block_active_mask_at_frame_64_with_plan(
                                parent,
                                band,
                                row_block_base + wi,
                                place,
                                target_frame,
                                target_wf,
                                cand,
                                delta_plans,
                            );
                            let base_col = wi << 6;
                            while active != 0 {
                                let b = active.trailing_zeros() as usize;
                                active &= active - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 && !visit(col, y) {
                                    return;
                                }
                            }
                        }
                    }
                } else {
                    let has = counter.has_runs_at_frame(
                        place + 1,
                        target_frame,
                        target_wf,
                        super::counting::RunReadings::default(),
                    );
                    for y in y_start..y_end {
                        let local_row = y - band_y0;
                        let w_base = local_row * words_per_row;
                        for wi in w0..=w1 {
                            let mut cand = rise_b[w_base + wi] | fall_b[w_base + wi];
                            let base_col = wi << 6;
                            while cand != 0 {
                                let b = cand.trailing_zeros() as usize;
                                cand &= cand - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 && has(col, y) && !visit(col, y)
                                {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        })
    }

    fn measure_motion_dense(
        self,
        over: WithRuns<'_>,
        transitions: &[Option<Direction>],
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        let over_bands: Vec<WithRuns<'_>> = over.bands(bands).collect();
        let band_rows = crate::bands::BAND_ROWS;
        self.measure_motion(motion, bands, |tile, visit| {
            let first_band = tile.y0 / band_rows;
            let last_band = (tile.y1 - 1) / band_rows;
            for (band, &over_b) in over_bands
                .iter()
                .enumerate()
                .take(last_band + 1)
                .skip(first_band)
            {
                if over_b.band_inactive() {
                    continue;
                }
                let band_y0 = Bands::first_row(band);
                let y_start = tile.y0.max(band_y0);
                let y_end = tile.y1.min((band_y0 + band_rows).min(self.height));
                for y in y_start..y_end {
                    let local_row = y - band_y0;
                    let p_base = local_row * self.width;
                    let tr_row = &transitions[y * self.width..][..self.width];
                    for (x, tr) in tr_row.iter().enumerate().take(tile.x1).skip(tile.x0) {
                        if tr.is_some() && over_b.has(p_base + x) && !visit(x, y) {
                            return;
                        }
                    }
                }
            }
        })
    }

    fn measure_motion_packed(
        self,
        over: WithRuns<'_>,
        packed: &[Option<super::admission::PackedBandBits>],
        filtered: Option<&[Option<super::admission::PackedBandBits>]>,
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        let over_bands: Vec<WithRuns<'_>> = over.bands(bands).collect();
        let words_per_row = self.width.div_ceil(64);
        let width_aligned = self.width.is_multiple_of(64);
        let blocks_per_row = self.width / 64;
        let band_rows = crate::bands::BAND_ROWS;
        self.measure_motion(motion, bands, |tile, visit| {
            let first_band = tile.y0 / band_rows;
            let last_band = (tile.y1 - 1) / band_rows;
            for (band, &over_b) in over_bands
                .iter()
                .enumerate()
                .take(last_band + 1)
                .skip(first_band)
            {
                if over_b.band_inactive() {
                    continue;
                }
                let src = filtered
                    .and_then(|fb| fb.get(band).and_then(Option::as_ref))
                    .or_else(|| packed.get(band).and_then(Option::as_ref));
                let Some((rise_b, fall_b)) = src else {
                    continue;
                };
                let band_y0 = Bands::first_row(band);
                let y_start = tile.y0.max(band_y0);
                let y_end = tile.y1.min(band_y0 + rise_b.len() / words_per_row);
                let w0 = tile.x0 / 64;
                let w1 = (tile.x1 - 1) / 64;
                for y in y_start..y_end {
                    let local_row = y - band_y0;
                    let w_base = local_row * words_per_row;
                    let p_base = local_row * self.width;
                    let row_block_base = local_row * blocks_per_row;
                    for wi in w0..=w1 {
                        let cand = rise_b[w_base + wi] | fall_b[w_base + wi];
                        if cand == 0 {
                            continue;
                        }
                        let base_col = wi << 6;
                        if width_aligned {
                            let mut active =
                                cand & over_b.block_active_mask_64(row_block_base + wi);
                            while active != 0 {
                                let b = active.trailing_zeros() as usize;
                                active &= active - 1;
                                let col = base_col + b;
                                if col >= tile.x0 && col < tile.x1 && !visit(col, y) {
                                    return;
                                }
                            }
                        } else {
                            let mut bits = cand;
                            while bits != 0 {
                                let b = bits.trailing_zeros() as usize;
                                bits &= bits - 1;
                                let col = base_col + b;
                                if col >= tile.x0
                                    && col < tile.x1
                                    && over_b.has(p_base + col)
                                    && !visit(col, y)
                                {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        })
    }

    /// Runs whole-pixel block matching, the backward check against `N - 2`,
    /// and the 5-step repeat test across tile rows in parallel on `bands`.
    /// Measures motion-explained transitions using pre-captured per-band active
    /// admitted-transition bitmasks (`(first_row, words)`), avoiding any access
    /// to counter rings so next-batch Phase-1 overlap can proceed freely.
    pub(crate) fn measure_motion_from_bands(
        self,
        motion_bands: &[(usize, std::sync::Arc<Vec<u64>>)],
        motion: MotionContext<'_>,
        bands: &Bands,
    ) -> u64 {
        if motion_bands.is_empty() || self.width == 0 || self.height == 0 {
            return 0;
        }
        let width = self.width;
        let height = self.height;
        let words_per_row = width.div_ceil(64);
        let mut row_lookup: Vec<Option<(&[u64], usize)>> = vec![None; height];
        let mut active_y0 = height;
        let mut active_y1 = 0_usize;
        for (first_row, words) in motion_bands {
            if words.is_empty() {
                continue;
            }
            let rows = words.len() / words_per_row;
            for r in 0..rows {
                let y = *first_row + r;
                if y < height {
                    row_lookup[y] = Some((words.as_slice(), r * words_per_row));
                    active_y0 = active_y0.min(y);
                    active_y1 = active_y1.max(y + 1);
                }
            }
        }
        if active_y0 >= active_y1 {
            return 0;
        }
        self.measure_motion_in_rows(motion, bands, active_y0..active_y1, |tile, visit| {
            let w0 = tile.x0 >> 6;
            let w1 = (tile.x1 - 1) >> 6;
            for (row_off, entry) in row_lookup[tile.y0..tile.y1].iter().enumerate() {
                let Some((words, row_base)) = *entry else {
                    continue;
                };
                let y = tile.y0 + row_off;
                for w in w0..=w1 {
                    let mut mask = words[row_base + w];
                    if mask == 0 {
                        continue;
                    }
                    let word_x0 = w << 6;
                    if word_x0 < tile.x0 {
                        mask &= !0_u64 << (tile.x0 - word_x0);
                    }
                    let word_x1 = word_x0 + 64;
                    if word_x1 > tile.x1 {
                        mask &= (1_u64 << (tile.x1 - word_x0)) - 1;
                    }
                    while mask != 0 {
                        let bit = mask.trailing_zeros() as usize;
                        mask &= mask - 1;
                        if !visit(word_x0 + bit, y) {
                            return;
                        }
                    }
                }
            }
        })
    }

    fn measure_motion(
        self,
        motion: MotionContext<'_>,
        bands: &Bands,
        visit_active: impl Fn(Tile, &mut dyn FnMut(usize, usize) -> bool) + Sync,
    ) -> u64 {
        self.measure_motion_in_rows(motion, bands, 0..self.height, visit_active)
    }

    fn measure_motion_in_rows(
        self,
        motion: MotionContext<'_>,
        bands: &Bands,
        active_rows: std::ops::Range<usize>,
        visit_active: impl Fn(Tile, &mut dyn FnMut(usize, usize) -> bool) + Sync,
    ) -> u64 {
        let width = self.width;
        let height = self.height;
        let pixels = width * height;
        if motion.current.len() < pixels
            || motion.previous.len() < pixels
            || motion.before_previous.len() < pixels
            || active_rows.is_empty()
        {
            return 0;
        }
        if let Some(cache) = motion.shift_cache
            && cache.global_disjoint.get() == Some(&true)
        {
            return 0;
        }
        let tile_side = self.tile_side();
        let reach = self.motion_reach();
        let residual = u64::from(motion.residual);
        let tile_cols = width.div_ceil(tile_side);
        let tile_rows = height.div_ceil(tile_side);
        let first_ty = (active_rows.start / tile_side).min(tile_rows);
        let last_ty = active_rows.end.div_ceil(tile_side).min(tile_rows);
        let row_jobs: Vec<usize> = (first_ty..last_ty).collect();

        // Build or reuse per-tile (min, max) bounds for `current` and `previous`,
        // and short-circuit immediately when the whole frame is disjoint by > residual.
        let owned_bounds;
        let (cur_bounds, prev_bounds) =
            if let (Some(cb), Some(pb)) = (motion.cur_bounds, motion.prev_bounds) {
                (cb, pb)
            } else if let Some(cache) = motion.shift_cache {
                let pair = if let Some(existing) = cache.bounds.get() {
                    existing
                } else {
                    let computed = build_tile_bounds(
                        motion.current,
                        motion.previous,
                        width,
                        height,
                        tile_side,
                        bands,
                    );
                    cache.bounds.get_or_init(|| computed)
                };
                (&pair.0, &pair.1)
            } else {
                owned_bounds = build_tile_bounds(
                    motion.current,
                    motion.previous,
                    width,
                    height,
                    tile_side,
                    bands,
                );
                (&owned_bounds.0, &owned_bounds.1)
            };

        let disjoint = if let Some(cache) = motion.shift_cache {
            *cache
                .global_disjoint
                .get_or_init(|| frames_globally_disjoint(cur_bounds, prev_bounds, residual))
        } else {
            frames_globally_disjoint(cur_bounds, prev_bounds, residual)
        };
        if disjoint {
            return 0;
        }

        let per_row = bands.run(row_jobs, |ty| {
            self.measure_motion_tile_row(
                &motion,
                ty,
                tile_side,
                tile_cols,
                reach,
                cur_bounds.row(ty),
                prev_bounds,
                &visit_active,
            )
        });
        per_row.into_iter().sum()
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "tile row coordinates, precomputed bounds, and active-pixel visitor"
    )]
    fn measure_motion_tile_row(
        self,
        motion: &MotionContext<'_>,
        ty: usize,
        tile_side: usize,
        tile_cols: usize,
        reach: isize,
        cur_row: &[(u32, u32)],
        prev_bounds: &TileBoundsGrid,
        visit_active: &impl Fn(Tile, &mut dyn FnMut(usize, usize) -> bool),
    ) -> u64 {
        let width = self.width;
        let height = self.height;
        let reach_u = reach.unsigned_abs();
        let residual = u64::from(motion.residual);
        let y0 = ty * tile_side;
        let y1 = (y0 + tile_side).min(height);
        let mut scratch = LocalIntegralScratch::default();
        let mut explained = 0_u64;
        for (tx, &(cur_min, cur_max)) in cur_row.iter().enumerate() {
            let x0 = tx * tile_side;
            let x1 = (x0 + tile_side).min(width);
            let tile = Tile { x0, x1, y0, y1 };
            let (prev_min, prev_max) =
                region_min_max(prev_bounds, tile_side, width, height, tile, reach_u);
            if (cur_min > prev_max && u64::from(cur_min - prev_max) > residual)
                || (prev_min > cur_max && u64::from(prev_min - cur_max) > residual)
            {
                continue;
            }
            let mut has_active = false;
            visit_active(tile, &mut |_, _| {
                has_active = true;
                false
            });
            if !has_active {
                continue;
            }
            let mut compute = || {
                resolve_tile_shift(
                    motion,
                    width,
                    height,
                    tile,
                    reach,
                    (cur_min, cur_max),
                    (prev_min, prev_max),
                    &mut scratch,
                )
            };
            let verified = if let Some(slot) = motion
                .shift_cache
                .and_then(|cache| cache.shifts.get(ty * tile_cols + tx))
            {
                *slot.get_or_init(compute)
            } else {
                compute()
            };
            if let Some(shift) = verified {
                explained +=
                    count_explained_for_tile(motion, width, height, tile, shift, visit_active);
            }
        }
        explained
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

/// Whether `tile` in `current` repeats within five steps along or against `shift`.
fn repeats_along_shift(
    current: &[u32],
    width: usize,
    height: usize,
    tile: Tile,
    shift: Shift,
    residual: u64,
) -> bool {
    (1..=5_isize).any(|step| {
        let forward = Shift {
            dx: shift.dx * step,
            dy: shift.dy * step,
        };
        let backward = Shift {
            dx: -shift.dx * step,
            dy: -shift.dy * step,
        };
        mean_difference_bounded(current, current, width, height, tile, forward, residual).is_some()
            || mean_difference_bounded(current, current, width, height, tile, backward, residual)
                .is_some()
    })
}

/// Mean absolute difference between `a(x, y)` and `b(x + shift.dx, y + shift.dy)` over
/// `tile`, returning `None` when fewer than half of `tile`'s pixels stay inside the frame
/// or when the mean would exceed `max_mean`.
fn mean_difference_bounded(
    a: &[u32],
    b: &[u32],
    width: usize,
    height: usize,
    tile: Tile,
    shift: Shift,
    max_mean: u64,
) -> Option<u64> {
    let tile_w = tile.x1 - tile.x0;
    let tile_h = tile.y1 - tile.y0;
    let ox0 = if shift.dx < 0 {
        tile.x0.max(shift.dx.unsigned_abs())
    } else {
        tile.x0
    };
    let ox1 = if shift.dx > 0 {
        tile.x1.min(width.saturating_sub(shift.dx.unsigned_abs()))
    } else {
        tile.x1
    };
    let oy0 = if shift.dy < 0 {
        tile.y0.max(shift.dy.unsigned_abs())
    } else {
        tile.y0
    };
    let oy1 = if shift.dy > 0 {
        tile.y1.min(height.saturating_sub(shift.dy.unsigned_abs()))
    } else {
        tile.y1
    };
    if ox0 >= ox1 || oy0 >= oy1 {
        return None;
    }
    let span_w = ox1 - ox0;
    let count = span_w * (oy1 - oy0);
    if count * 2 < tile_w * tile_h {
        return None;
    }
    let count_u64 = u64::try_from(count).expect("tile pixel count fits in u64");
    let max_sum = max_mean
        .saturating_mul(count_u64)
        .saturating_add(count_u64 - 1);
    let bx0 = ox0.checked_add_signed(shift.dx)?;
    let mut sum = 0_u64;
    for y in oy0..oy1 {
        let by = y.checked_add_signed(shift.dy)?;
        let a_row = &a[y * width + ox0..y * width + ox1];
        let b_row = &b[by * width + bx0..by * width + bx0 + span_w];
        for (&pa, &pb) in a_row.iter().zip(b_row) {
            sum += u64::from(pa.abs_diff(pb));
        }
        if sum > max_sum {
            return None;
        }
    }
    Some(sum / count_u64)
}

/// Reusable L1-cache buffers for tile-local 2D summed-area tables (`<= 42 KB` at 1080p).
#[derive(Default)]
struct LocalIntegralScratch {
    cur: Vec<u64>,
    prev: Vec<u64>,
}

/// 2D summed-area table over a sub-rectangle `[origin_x..origin_x+w) x [origin_y..origin_y+h)`.
struct LocalIntegral<'a> {
    origin_x: usize,
    origin_y: usize,
    stride: usize,
    sums: &'a [u64],
}

impl<'a> LocalIntegral<'a> {
    fn build_into(
        buf: &'a mut Vec<u64>,
        plane: &[u32],
        width: usize,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
    ) -> Self {
        let w = x1 - x0;
        let h = y1 - y0;
        let stride = w + 1;
        let needed = stride * (h + 1);
        buf.clear();
        buf.resize(needed, 0);
        for ly in 0..h {
            let src_row = &plane[(y0 + ly) * width + x0..(y0 + ly) * width + x1];
            let prev_start = ly * stride;
            let cur_start = (ly + 1) * stride;
            let mut row_acc = 0_u64;
            for lx in 0..w {
                row_acc += u64::from(src_row[lx]);
                buf[cur_start + lx + 1] = buf[prev_start + lx + 1] + row_acc;
            }
        }
        Self {
            origin_x: x0,
            origin_y: y0,
            stride,
            sums: buf.as_slice(),
        }
    }

    #[inline]
    fn rect_sum(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> u64 {
        let lx0 = x0 - self.origin_x;
        let ly0 = y0 - self.origin_y;
        let lx1 = x1 - self.origin_x;
        let ly1 = y1 - self.origin_y;
        let top = ly0 * self.stride;
        let bot = ly1 * self.stride;
        self.sums[bot + lx1] + self.sums[top + lx0] - self.sums[top + lx1] - self.sums[bot + lx0]
    }
}

#[cfg(test)]
fn tile_min_max(plane: &[u32], width: usize, tile: Tile) -> (u32, u32) {
    let mut lo = u32::MAX;
    let mut hi = 0_u32;
    for y in tile.y0..tile.y1 {
        let row = &plane[y * width + tile.x0..y * width + tile.x1];
        for &v in row {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    (lo, hi)
}

fn build_tile_bounds(
    current: &[u32],
    previous: &[u32],
    width: usize,
    height: usize,
    tile_side: usize,
    bands: &Bands,
) -> (TileBoundsGrid, TileBoundsGrid) {
    let tile_cols = width.div_ceil(tile_side);
    let tile_rows = height.div_ceil(tile_side);
    let jobs: Vec<usize> = (0..tile_rows).collect();
    let pairs = bands.run(jobs, |ty| {
        let y0 = ty * tile_side;
        let y1 = (y0 + tile_side).min(height);
        let mut c_row = vec![(u32::MAX, 0_u32); tile_cols];
        let mut p_row = vec![(u32::MAX, 0_u32); tile_cols];
        for y in y0..y1 {
            let row_start = y * width;
            let row_end = row_start + width;
            fold_row_into_tile_bounds(&current[row_start..row_end], tile_side, &mut c_row);
            fold_row_into_tile_bounds(&previous[row_start..row_end], tile_side, &mut p_row);
        }
        (c_row, p_row)
    });
    let mut cur_data = Vec::with_capacity(tile_cols * tile_rows);
    let mut prev_data = Vec::with_capacity(tile_cols * tile_rows);
    for (c, p) in pairs {
        cur_data.extend_from_slice(&c);
        prev_data.extend_from_slice(&p);
    }
    (
        TileBounds {
            cols: tile_cols,
            data: cur_data,
        },
        TileBounds {
            cols: tile_cols,
            data: prev_data,
        },
    )
}

fn frames_globally_disjoint(
    cur_bounds: &TileBoundsGrid,
    prev_bounds: &TileBoundsGrid,
    residual: u64,
) -> bool {
    let mut cur_lo = u32::MAX;
    let mut cur_hi = 0_u32;
    for &(lo, hi) in &cur_bounds.data {
        cur_lo = cur_lo.min(lo);
        cur_hi = cur_hi.max(hi);
    }
    let mut prev_lo = u32::MAX;
    let mut prev_hi = 0_u32;
    for &(lo, hi) in &prev_bounds.data {
        prev_lo = prev_lo.min(lo);
        prev_hi = prev_hi.max(hi);
    }
    (cur_lo > prev_hi && u64::from(cur_lo - prev_hi) > residual)
        || (prev_lo > cur_hi && u64::from(prev_lo - cur_hi) > residual)
}

fn region_min_max(
    bounds: &TileBoundsGrid,
    tile_side: usize,
    width: usize,
    height: usize,
    tile: Tile,
    reach: usize,
) -> (u32, u32) {
    let rx0 = tile.x0.saturating_sub(reach) / tile_side;
    let rx1 = ((tile.x1 + reach).min(width).saturating_sub(1)) / tile_side;
    let ry0 = tile.y0.saturating_sub(reach) / tile_side;
    let ry1 = ((tile.y1 + reach).min(height).saturating_sub(1)) / tile_side;
    let mut lo = u32::MAX;
    let mut hi = 0_u32;
    for ty in ry0..=ry1 {
        for &(bmin, bmax) in &bounds.row(ty)[rx0..=rx1] {
            lo = lo.min(bmin);
            hi = hi.max(bmax);
        }
    }
    (lo, hi)
}

fn count_explained_for_tile(
    motion: &MotionContext<'_>,
    width: usize,
    height: usize,
    tile: Tile,
    shift: Shift,
    visit_active: &impl Fn(Tile, &mut dyn FnMut(usize, usize) -> bool),
) -> u64 {
    let mut explained = 0_u64;
    visit_active(tile, &mut |x, y| {
        if let Some(other_x) = x.checked_add_signed(shift.dx)
            && let Some(other_y) = y.checked_add_signed(shift.dy)
            && other_x < width
            && other_y < height
            && motion.current[y * width + x].abs_diff(motion.previous[other_y * width + other_x])
                <= motion.residual
        {
            explained += 1;
        }
        true
    });
    explained
}

struct LocalMotionPlanes<'a> {
    current: &'a [u32],
    previous: &'a [u32],
    cur_integral: Option<LocalIntegral<'a>>,
    prev_integral: Option<LocalIntegral<'a>>,
    width: usize,
    height: usize,
}

#[expect(
    clippy::too_many_arguments,
    reason = "tile bounds, reach, precomputed min/max, and reusable L1 scratch buffers"
)]
fn resolve_tile_shift(
    motion: &MotionContext<'_>,
    width: usize,
    height: usize,
    tile: Tile,
    reach: isize,
    cur_range: (u32, u32),
    prev_range: (u32, u32),
    scratch: &mut LocalIntegralScratch,
) -> Option<Shift> {
    let residual = u64::from(motion.residual);
    let zero = Shift { dx: 0, dy: 0 };
    let zero_mean = mean_difference_bounded(
        motion.current,
        motion.previous,
        width,
        height,
        tile,
        zero,
        residual,
    );
    if zero_mean == Some(0) {
        return None;
    }
    let limit = zero_mean.map_or(residual, |m| m - 1);
    if (cur_range.0 > prev_range.1 && u64::from(cur_range.0 - prev_range.1) > limit)
        || (prev_range.0 > cur_range.1 && u64::from(prev_range.0 - cur_range.1) > limit)
    {
        return None;
    }
    let reach_u = reach.unsigned_abs();
    let px0 = tile.x0.saturating_sub(reach_u);
    let py0 = tile.y0.saturating_sub(reach_u);
    let px1 = (tile.x1 + reach_u).min(width);
    let py1 = (tile.y1 + reach_u).min(height);
    let cur_int = LocalIntegral::build_into(
        &mut scratch.cur,
        motion.current,
        width,
        tile.x0,
        tile.y0,
        tile.x1,
        tile.y1,
    );
    let prev_int = LocalIntegral::build_into(
        &mut scratch.prev,
        motion.previous,
        width,
        px0,
        py0,
        px1,
        py1,
    );
    let planes = LocalMotionPlanes {
        current: motion.current,
        previous: motion.previous,
        cur_integral: Some(cur_int),
        prev_integral: Some(prev_int),
        width,
        height,
    };
    let (shift, _mean) = best_shift_local(&planes, tile, reach, zero_mean, limit)?;
    if shift.dx == 0 && shift.dy == 0 {
        return None;
    }
    mean_difference_bounded(
        motion.previous,
        motion.before_previous,
        width,
        height,
        tile,
        shift,
        residual,
    )?;
    if repeats_along_shift(motion.current, width, height, tile, shift, residual) {
        return None;
    }
    Some(shift)
}

#[inline]
fn mean_difference_with_local_integrals(
    planes: &LocalMotionPlanes<'_>,
    tile: Tile,
    shift: Shift,
    max_mean: u64,
) -> Option<u64> {
    let tile_w = tile.x1 - tile.x0;
    let tile_h = tile.y1 - tile.y0;
    let ox0 = if shift.dx < 0 {
        tile.x0.max(shift.dx.unsigned_abs())
    } else {
        tile.x0
    };
    let ox1 = if shift.dx > 0 {
        tile.x1
            .min(planes.width.saturating_sub(shift.dx.unsigned_abs()))
    } else {
        tile.x1
    };
    let oy0 = if shift.dy < 0 {
        tile.y0.max(shift.dy.unsigned_abs())
    } else {
        tile.y0
    };
    let oy1 = if shift.dy > 0 {
        tile.y1
            .min(planes.height.saturating_sub(shift.dy.unsigned_abs()))
    } else {
        tile.y1
    };
    if ox0 >= ox1 || oy0 >= oy1 {
        return None;
    }
    let span_w = ox1 - ox0;
    let span_h = oy1 - oy0;
    let count = span_w * span_h;
    if count * 2 < tile_w * tile_h {
        return None;
    }
    let count_u64 = u64::try_from(count).expect("tile pixel count fits in u64");
    let max_sum = max_mean
        .saturating_mul(count_u64)
        .saturating_add(count_u64 - 1);
    let bx0 = ox0.checked_add_signed(shift.dx)?;
    let by0 = oy0.checked_add_signed(shift.dy)?;
    if let (Some(ic), Some(ip)) = (&planes.cur_integral, &planes.prev_integral) {
        let oxm = ox0 + span_w / 2;
        let oym = oy0 + span_h / 2;
        let bx1 = bx0 + span_w;
        let by1 = by0 + span_h;
        let bxm = bx0 + span_w / 2;
        let bym = by0 + span_h / 2;
        let lower_bound = ic
            .rect_sum(ox0, oy0, oxm, oym)
            .abs_diff(ip.rect_sum(bx0, by0, bxm, bym))
            + ic.rect_sum(oxm, oy0, ox1, oym)
                .abs_diff(ip.rect_sum(bxm, by0, bx1, bym))
            + ic.rect_sum(ox0, oym, oxm, oy1)
                .abs_diff(ip.rect_sum(bx0, bym, bxm, by1))
            + ic.rect_sum(oxm, oym, ox1, oy1)
                .abs_diff(ip.rect_sum(bxm, bym, bx1, by1));
        if lower_bound > max_sum {
            return None;
        }
    }
    let width = planes.width;
    let mut sum = 0_u64;
    for y in oy0..oy1 {
        let by = y.checked_add_signed(shift.dy)?;
        let a_row = &planes.current[y * width + ox0..y * width + ox1];
        let b_row = &planes.previous[by * width + bx0..by * width + bx0 + span_w];
        for (&pa, &pb) in a_row.iter().zip(b_row) {
            sum += u64::from(pa.abs_diff(pb));
        }
        if sum > max_sum {
            return None;
        }
    }
    Some(sum / count_u64)
}

/// The whole-pixel shift, at most `reach` pixels each way, that best maps `previous` onto
/// `current` over `tile` within `residual`, given the already-tested `(0, 0)` result and
/// expanding outward by Chebyshev radius so ties pick the smallest shift.
fn best_shift_local(
    planes: &LocalMotionPlanes<'_>,
    tile: Tile,
    reach: isize,
    zero_best: Option<u64>,
    mut limit: u64,
) -> Option<(Shift, u64)> {
    let mut best: Option<(Shift, u64)> = zero_best.map(|m| (Shift { dx: 0, dy: 0 }, m));
    for radius in 1..=reach {
        for dx in -radius..=radius {
            for dy in [-radius, radius] {
                let shift = Shift { dx, dy };
                if let Some(mean) = mean_difference_with_local_integrals(planes, tile, shift, limit)
                {
                    best = Some((shift, mean));
                    if mean == 0 {
                        return best;
                    }
                    limit = mean - 1;
                }
            }
        }
        for dy in (-(radius - 1))..radius {
            for dx in [-radius, radius] {
                let shift = Shift { dx, dy };
                if let Some(mean) = mean_difference_with_local_integrals(planes, tile, shift, limit)
                {
                    best = Some((shift, mean));
                    if mean == 0 {
                        return best;
                    }
                    limit = mean - 1;
                }
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integral_and_min_max_pruning_match_brute_force_best_shift() {
        let width = 32;
        let height = 24;
        let mut rng = 0x1234_5678_9abc_def0_u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            u32::try_from(rng % 40_000).expect("fits")
        };
        let prev: Vec<u32> = (0..width * height).map(|_| next()).collect();
        let mut cur = vec![0_u32; width * height];
        for y in 0..height {
            for x in 0..width {
                let px = x.saturating_add(3).min(width - 1);
                let py = y.saturating_sub(2);
                cur[y * width + x] = prev[py * width + px].saturating_add(next() % 15);
            }
        }
        let tile = Tile {
            x0: 8,
            x1: 24,
            y0: 4,
            y1: 20,
        };
        let reach = 8_isize;
        let reach_u = reach.unsigned_abs();
        let residual = 500_u64;

        let zero = Shift { dx: 0, dy: 0 };
        let zero_mean = mean_difference_bounded(&cur, &prev, width, height, tile, zero, residual);
        let limit = zero_mean.map_or(residual, |m| m - 1);

        let expected = best_shift_local(
            &LocalMotionPlanes {
                current: &cur,
                previous: &prev,
                cur_integral: None,
                prev_integral: None,
                width,
                height,
            },
            tile,
            reach,
            zero_mean,
            limit,
        );
        let mut scratch = LocalIntegralScratch::default();
        let cur_int = LocalIntegral::build_into(
            &mut scratch.cur,
            &cur,
            width,
            tile.x0,
            tile.y0,
            tile.x1,
            tile.y1,
        );
        let prev_int = LocalIntegral::build_into(
            &mut scratch.prev,
            &prev,
            width,
            tile.x0.saturating_sub(reach_u),
            tile.y0.saturating_sub(reach_u),
            (tile.x1 + reach_u).min(width),
            (tile.y1 + reach_u).min(height),
        );
        let actual = best_shift_local(
            &LocalMotionPlanes {
                current: &cur,
                previous: &prev,
                cur_integral: Some(cur_int),
                prev_integral: Some(prev_int),
                width,
                height,
            },
            tile,
            reach,
            zero_mean,
            limit,
        );
        assert_eq!(actual, expected);
        assert_eq!(actual.map(|(s, _)| s), Some(Shift { dx: 3, dy: -2 }));

        // High-contrast uniform flash: exact min/max reject skips all shifts.
        let dark = vec![100_u32; width * height];
        let bright = vec![50_000_u32; width * height];
        let (cur_min, cur_max) = tile_min_max(&bright, width, tile);
        let (prev_min, prev_max) = tile_min_max(&dark, width, tile);
        assert!(cur_min > prev_max && u64::from(cur_min - prev_max) > residual);
        assert!(prev_min <= prev_max && cur_min <= cur_max);
    }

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
                motion: 0,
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
                motion: 0,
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
            motion: 1,
        };
        assert_eq!(BalancedTransitions::sum(None, None), None);
        assert_eq!(BalancedTransitions::sum(Some(some), None), Some(some));
        assert_eq!(BalancedTransitions::sum(None, Some(some)), Some(some));
        assert_eq!(
            BalancedTransitions::sum(Some(some), Some(some)),
            Some(BalancedTransitions {
                transitions: 10,
                balanced: 4,
                motion: 2,
            })
        );
    }
}
