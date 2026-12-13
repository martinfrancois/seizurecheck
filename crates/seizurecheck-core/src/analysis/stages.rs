//! The stages before counting: the photometry stage of a photometric model, and the detection
//! stages of luminance transitions and of red transitions. Each stands here with what it keeps
//! of the newest frames, how the analysis sets it up, and how the analysis fills it for a frame.

use std::sync::Arc;

use crate::bands::{Bands, same};
use crate::conversion::{CodeValues, rgb_row_into};
use crate::flash::clock::{Clock, Edge, FrameNumber};
use crate::flash::concurrent::{SmallBursts, changed_bounds};
use crate::flash::counting::{BandRecordPlan, BandRing, Bounds, Recorded};
use crate::flash::detection::{
    Direction, Extrema, TurningBand, count_directions, detect, detect_extrema_band_sparse,
    detect_turns, detect_with_sparse_origins, restore_turns,
};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes, RedShares};
use crate::flash::scene::SceneChanges;
use crate::flash::tier::{RunStrengths, StrengthBand};
use crate::frame::{BitDepth, Frame, Pixels};
use crate::photometry::{Photometer, PhotometricModel, RedTest, reads_the_red_share_in_bt709};
use crate::rule_set::{
    AreaLimit, COUNTING_WINDOW, ChromaticityDistance, CriticalDifference, Interval,
    LuminanceTransition, StrengthLimit,
};
use crate::viewing_condition::Window;

use super::rule_state::frame_pixels;
use super::{Analyzer, oldest_frame_compared};

/// One band's luminance, saturated-red flags and per-block luminance ranges.
type PhotometryBand<'a> = (&'a mut [u32], &'a mut [bool], &'a mut [(u32, u32)]);
/// One band's extrema, transitions and origins of a luminance detection, each when kept.
type DetectionBand<'a> = (
    Option<&'a mut [Extrema]>,
    Option<&'a mut [Option<Direction>]>,
    Option<&'a mut [u32]>,
);
/// What one band's photometry found: its lowest and highest luminance, whether a pixel is
/// saturated red, whether the luminance repeats the previous frame's, the lowest luminance at
/// or above each cutoff, and the bounds of the changed pixels when they matter.
type PhotometryBandStats = (u32, u32, bool, bool, Vec<u32>, Option<Bounds>);

/// In a monotone two-step rise reaching an absolute threshold,
/// either the old high was reached again, or the starting low already
/// forced a reversal. The same argument applies to a fall. Thus every
/// short transition is among the absolute turning-point events.
/// Use one exact mask for the three tests. Only changes with both
/// endpoints above the cutoff need more than the absolute test.
fn shared_lookback(
    now: &[u32],
    before: &[u32],
    older: &[u32],
    stages: [&mut DetectionBand<'_>; 4],
    prev: [bool; 3],
) -> ([usize; 2], bool, bool) {
    const CHANGE: u32 = 20 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    const CUTOFF: u32 = 160 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
    let [traced, limited, unlimited, ext] = stages;
    let events = ext.1.as_deref().expect("source");
    let trace = traced.1.as_deref_mut().expect("trace");
    let cut = limited.1.as_deref_mut().expect("cut");
    let all = unlimited.1.as_deref_mut().expect("all");
    let trace_origin = traced.2.as_deref_mut().expect("trace origins");
    let all_origin = unlimited.2.as_deref_mut().expect("all origins");
    if prev[0] {
        trace.fill(None);
    }
    if prev[1] {
        cut.fill(None);
    }
    if prev[2] {
        all.fill(None);
    }
    let mut counts = [0; 2];
    let mut any_cut = false;
    let mut any_all = false;
    for (block, chunk) in events.chunks(64).enumerate() {
        let mut mask = crate::flash::detection::transitions_mask(chunk);
        while mask != 0 {
            let offset = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let pixel = block * 64 + offset;
            let v = now[pixel];
            let p = before[pixel];
            let q = older[pixel];
            let (direction, origin) = if p < v {
                (Direction::Rising, p.min(q))
            } else {
                (Direction::Falling, p.max(q))
            };
            if v.abs_diff(origin) < CHANGE {
                continue;
            }
            any_all = true;
            let dark = v.min(origin);
            all[pixel] = Some(direction);
            all_origin[pixel] = origin;
            if dark < CUTOFF {
                any_cut = true;
                cut[pixel] = Some(direction);
            } else if v.abs_diff(origin) < dark.div_ceil(8) {
                continue;
            }
            counts[direction.index()] += 1;
            trace[pixel] = Some(direction);
            trace_origin[pixel] = origin;
        }
    }
    (counts, any_cut, any_all)
}

/// The R'G'B' code values of the newest frames. Video of 8 bits keeps them in a byte per
/// component, see `docs/adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md`.
#[derive(Debug)]
pub(super) enum CodeValueHistory {
    Eight(History<[u8; 3]>),
    Wide(History<[u16; 3]>),
}

impl CodeValueHistory {
    /// The history of frames of `pixels` pixels in `bit_depth`.
    pub(super) fn new(bit_depth: BitDepth, pixels: usize) -> Self {
        if u8::try_from(bit_depth.max_code()).is_ok() {
            Self::Eight(History::new(pixels))
        } else {
            Self::Wide(History::new(pixels))
        }
    }

    /// Whether the history holds a frame from `number` on besides the newest.
    pub(super) fn holds_frame_since(&self, number: FrameNumber) -> bool {
        match self {
            Self::Eight(history) => history.since(number).next().is_some(),
            Self::Wide(history) => history.since(number).next().is_some(),
        }
    }

    /// The bounds of what changed in the picture from the frame before frame `number` to the
    /// newest, by [`SmallBursts::picture_changes`], with the light of each code value in `light`.
    /// `None` also while the history holds no frame before.
    pub(super) fn picture_changes(
        &self,
        bursts: &SmallBursts,
        bands: &Bands,
        number: FrameNumber,
        light: &[u32],
    ) -> Option<Bounds> {
        match self {
            Self::Eight(history) => {
                let before = history.since(number - 1).next()?;
                bursts.picture_changes(bands, before, history.now(), light)
            }
            Self::Wide(history) => {
                let before = history.since(number - 1).next()?;
                bursts.picture_changes(bands, before, history.now(), light)
            }
        }
    }
}

/// Adds frame `number` as the newest to `code_values`, dropping the frames older than
/// `keep_from`, converts each row of `frame` to R'G'B' into it, and measures luminance and the
/// saturated-red flag under every photometric model of `photometries`.
///
/// Returns `(same_code_values_as_before, any_non_grey)`.
fn measure<C: CodeValues>(
    code_values: &mut History<C>,
    photometries: &mut [PhotometryStage],
    bands: &Bands,
    frame: &Frame,
    number: FrameNumber,
    keep_from: FrameNumber,
    check_non_grey: bool,
) -> (bool, bool) {
    let packed_repeat = keep_from < number && is_packed_repeat(code_values, frame);
    let (same_code_values, any_non_grey) = if packed_repeat {
        code_values.repeat_frame(number, keep_from);
        (true, false)
    } else {
        convert(code_values, frame, bands, number, keep_from, check_non_grey)
    };
    let code_values = code_values.now();
    for stage in photometries {
        if same_code_values {
            stage.repeat_frame(number, keep_from);
        } else {
            stage.start_frame(number, keep_from);
            stage.measure(code_values, number, check_non_grey && !any_non_grey, bands);
        }
        stage.note_levels();
    }
    (same_code_values, any_non_grey)
}

fn is_packed_repeat<C: CodeValues>(history: &History<C>, frame: &Frame) -> bool {
    matches!(frame.pixels(), Pixels::PackedRgb(samples) if C::matches_packed(history.now(), samples))
}

fn convert<C: CodeValues>(
    code_values: &mut History<C>,
    frame: &Frame,
    bands: &Bands,
    number: FrameNumber,
    keep_from: FrameNumber,
    check_non_grey: bool,
) -> (bool, bool) {
    code_values.start_frame(number, keep_from);
    let width = frame.width();
    let (previous, now_mut) = code_values.previous_and_now_mut(number - 1);
    // A band is whole rows.
    let band_flags = bands.map(now_mut, |first, band| {
        for (row, code_values) in (first / width..).zip(band.chunks_exact_mut(width)) {
            rgb_row_into(frame, row, code_values);
        }
        // Packed input already compared unequal before conversion. Two different
        // chroma inputs can still convert to the same code values.
        let same = matches!(
            frame.pixels(),
            Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. }
        ) && previous.is_some_and(|prev| &prev[first..][..band.len()] == band);
        let non_grey = check_non_grey
            && band.chunks(64).any(|pixels| {
                pixels.iter().fold(0, |differences, &pixel| {
                    let [r, g, b] = pixel.rgb();
                    differences | (r ^ g) | (g ^ b)
                }) != 0
            });
        (same, non_grey)
    });
    let same_code_values = previous.is_some() && band_flags.iter().all(|&(same, _)| same);
    let any_non_grey = check_non_grey && band_flags.iter().any(|&(_, non_grey)| non_grey);
    (same_code_values, any_non_grey)
}

/// The minimum luminance at or above a darker-state cutoff seen so far.
#[derive(Clone, Copy, Debug)]
pub(super) struct CutoffTracker {
    /// The cutoff in units of 1/65,536 cd/m2.
    cutoff: u32,
    /// Minimum pixel luminance `>= cutoff` seen across all frames so far.
    min_at_or_above: Option<u32>,
    /// Minimum pixel luminance `>= cutoff` in the newest frame.
    frame_min_at_or_above: Option<u32>,
}

/// Per-frame summary retained alongside `History` for O(1) lookback shortcuts.
#[derive(Clone, Debug)]
pub(super) struct FrameSummary {
    pub(super) number: FrameNumber,
    pub(super) max_luminance: u32,
    pub(super) any_red_own: bool,
    pub(super) any_red_bt709: bool,
    /// Per watched cutoff, the frame's minimum luminance `>= cutoff` (`u32::MAX` if none).
    pub(super) cutoff_min: Vec<u32>,
    /// Per-band maximum luminance for band-level peer agreement.
    pub(super) band_max: Vec<u32>,
    /// Per-band own-primaries saturated-red flag for band-level red skips.
    pub(super) band_any_red_own: Vec<bool>,
}

/// The luminance and the saturated-red flag of the newest frames under one
/// photometric model.
#[derive(Debug)]
pub(super) struct PhotometryStage {
    model: PhotometricModel,
    pub(super) photometer: Photometer,
    pub(super) luminance: History<u32>,
    pub(super) saturated_red: History<bool>,
    /// The same flag in BT.709 primaries, for content with that red test.
    pub(super) saturated_red_in_bt709: Option<History<bool>>,
    /// The levels of light a rule set asks about: whether some pixel went
    /// above them.
    levels: Vec<Level>,
    /// Darker-state cutoffs watched for stand-in detection and pattern stages.
    pub(super) cutoffs: Vec<CutoffTracker>,
    /// Per-frame summaries for frames currently kept in `luminance` / `saturated_red`.
    pub(super) summaries: Vec<FrameSummary>,
    /// Maximum pixel luminance seen across all frames so far.
    pub(super) video_max_luminance: u32,
    /// Minimum and maximum pixel luminance of the newest frame.
    pub(super) frame_min_luminance: u32,
    pub(super) frame_max_luminance: u32,
    /// Per 16×16 block `(min, max)` luminance of the newest frame, row-major
    /// over `height.div_ceil(16) × width.div_ceil(16)` blocks.
    pub(super) block_ranges: Arc<Vec<(u32, u32)>>,
    /// Whether the newest frame has the exact same luminance plane as the frame
    /// immediately before it.
    pub(super) same_luminance_as_before: bool,
    /// Pre-computed RGB change bounding box for `SmallBursts` from `measure_and_detect_fused`.
    pub(super) fused_changed_bounds: Option<(FrameNumber, AreaLimit, u64, Option<Bounds>)>,
}

/// Whether some pixel of the frames measured so far went above a luminance.
#[derive(Clone, Copy, Debug)]
struct Level {
    /// The luminance, in units of 1/65,536 cd/m2.
    luminance: u32,
    exceeded: bool,
}

impl PhotometryStage {
    /// Adds frame `number` as the newest, before its rows arrive, and drops
    /// the frames older than `keep_from`.
    fn start_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.luminance.start_frame(number, keep_from);
        self.saturated_red.start_frame(number, keep_from);
        if let Some(in_bt709) = &mut self.saturated_red_in_bt709 {
            in_bt709.start_frame(number, keep_from);
        }
        self.summaries.retain(|entry| entry.number >= keep_from);
    }

    /// Repeats the previous frame at `number`, keeping its per-frame summary.
    fn repeat_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.luminance.repeat_frame(number, keep_from);
        self.saturated_red.repeat_frame(number, keep_from);
        if let Some(history) = &mut self.saturated_red_in_bt709 {
            history.repeat_frame(number, keep_from);
        }
        self.summaries.retain(|entry| entry.number >= keep_from);
        if let Some(mut last) = self.summaries.last().cloned() {
            last.number = number;
            self.summaries.push(last);
        }
        self.same_luminance_as_before = true;
    }

    /// Whether the newest frame has any saturated-red pixel under `test`.
    fn now_any_red(&self, test: RedTest) -> bool {
        self.summaries.last().is_none_or(|entry| match test {
            RedTest::Own => entry.any_red_own,
            RedTest::Bt709 => entry.any_red_bt709,
        })
    }

    /// Whether any kept frame from `from` through the newest has a saturated-red pixel under `test`.
    fn any_red_since(&self, test: RedTest, from: FrameNumber) -> bool {
        self.summaries.iter().any(|entry| {
            entry.number >= from
                && match test {
                    RedTest::Own => entry.any_red_own,
                    RedTest::Bt709 => entry.any_red_bt709,
                }
        })
    }

    /// Returns `(min_at_or_above_cutoff, max_luminance)` across all kept frames from `from`
    /// through the newest frame.
    fn lookback_bounds(&self, cutoff: u32, from: FrameNumber) -> (Option<u32>, u32) {
        let cutoff_idx = self
            .cutoffs
            .iter()
            .position(|tracker| tracker.cutoff == cutoff);
        let mut min_ge = u32::MAX;
        let mut max_lum = 0_u32;
        for entry in &self.summaries {
            if entry.number < from {
                continue;
            }
            max_lum = max_lum.max(entry.max_luminance);
            if let Some(idx) = cutoff_idx
                && let Some(&m) = entry.cutoff_min.get(idx)
            {
                min_ge = min_ge.min(m);
            }
        }
        ((min_ge != u32::MAX).then_some(min_ge), max_lum)
    }

    /// Measures the luminance and the saturated-red flag of the newest
    /// frame from its R'G'B' `code_values`, one band at a time.
    #[expect(
        clippy::too_many_lines,
        reason = "the per-band conversion and measurement and the fold of the band statistics into frame summaries share the band views and the cutoffs"
    )]
    fn measure<C: CodeValues>(
        &mut self,
        code_values: &[C],
        number: FrameNumber,
        all_grey: bool,
        bands: &Bands,
    ) {
        let (prev_lum, now_lum) = self.luminance.previous_and_now_mut(number - 1);
        let now_red = self.saturated_red.now_mut();
        let photometer = &self.photometer;
        let grey_table =
            (all_grey && photometer.system_gamma_table().is_none()).then(|| photometer.table());
        let cutoffs = &self.cutoffs;
        let width = bands.width();
        let block_cols = width.div_ceil(crate::bands::BAND_ROWS);
        let height = now_lum.len() / width;
        let block_rows = height.div_ceil(crate::bands::BAND_ROWS);
        let block_ranges = Arc::make_mut(&mut self.block_ranges);
        block_ranges.resize(block_rows * block_cols, (u32::MAX, 0));
        let band_pixels = width * crate::bands::BAND_ROWS;
        let jobs = bands
            .of_mut(now_lum)
            .zip(bands.of_mut(now_red))
            .zip(block_ranges.chunks_mut(block_cols))
            .enumerate()
            .collect();
        let stats = bands.run(jobs, |(band, ((luminance, saturated_red), block_row))| {
            let first = band * band_pixels;
            let codes = &code_values[first..][..luminance.len()];
            let (minimum, maximum, any_red_own) = if let Some(table) = grey_table {
                // The luminance weights sum to one. Equal components give the
                // table entry itself, except in HLG which applies system gamma.
                let mut minimum = u32::MAX;
                let mut maximum = 0_u32;
                for (&code, lum) in codes.iter().zip(luminance.iter_mut()) {
                    let l = table[usize::from(code.rgb()[0])];
                    *lum = l;
                    minimum = minimum.min(l);
                    maximum = maximum.max(l);
                }
                saturated_red.fill(false);
                (minimum, maximum, false)
            } else if let Some(codes8) = C::as_bytes(codes)
                && let Some(bounds) =
                    photometer.measure_band_own_8(codes8, luminance, saturated_red)
            {
                bounds
            } else {
                let mut minimum = u32::MAX;
                let mut maximum = 0_u32;
                let mut any_red = false;
                for ((&code, lum), red) in codes.iter().zip(luminance.iter_mut()).zip(saturated_red)
                {
                    let (l, r) = photometer.luminance_and_own_red(code.rgb());
                    *lum = l;
                    *red = r;
                    minimum = minimum.min(l);
                    maximum = maximum.max(l);
                    any_red |= r;
                }
                (minimum, maximum, any_red)
            };
            if minimum == maximum {
                block_row.fill((minimum, maximum));
            } else {
                block_row.fill((u32::MAX, 0));
                for row in luminance.chunks_exact(width) {
                    for ((bmin, bmax), chunk) in block_row
                        .iter_mut()
                        .zip(row.chunks(crate::bands::BAND_ROWS))
                    {
                        let mut lo = *bmin;
                        let mut hi = *bmax;
                        for &l in chunk {
                            lo = lo.min(l);
                            hi = hi.max(l);
                        }
                        *bmin = lo;
                        *bmax = hi;
                    }
                }
            }
            let same =
                prev_lum.is_some_and(|prev| same(&prev[first..][..luminance.len()], luminance));
            let minima: Vec<_> = cutoffs
                .iter()
                .map(|tracker| {
                    if minimum >= tracker.cutoff {
                        minimum
                    } else if maximum < tracker.cutoff {
                        u32::MAX
                    } else {
                        luminance
                            .iter()
                            .copied()
                            .map(|lum| if lum >= tracker.cutoff { lum } else { u32::MAX })
                            .min()
                            .unwrap_or(u32::MAX)
                    }
                })
                .collect();
            (minimum, maximum, any_red_own, same, minima)
        });
        let mut frame_min = u32::MAX;
        let mut frame_max = 0;
        let mut any_red_own = false;
        let mut same_lum = prev_lum.is_some();
        let mut frame_min_ge = vec![u32::MAX; self.cutoffs.len()];
        let mut band_max = Vec::with_capacity(stats.len());
        let mut band_any_red_own = Vec::with_capacity(stats.len());
        for (min_lum, max_lum, band_red, band_same, minima) in stats {
            frame_min = frame_min.min(min_lum);
            frame_max = frame_max.max(max_lum);
            any_red_own |= band_red;
            same_lum &= band_same;
            band_max.push(max_lum);
            band_any_red_own.push(band_red);
            for (acc, minimum) in frame_min_ge.iter_mut().zip(minima) {
                *acc = (*acc).min(minimum);
            }
        }
        for (tracker, &minimum) in self.cutoffs.iter_mut().zip(&frame_min_ge) {
            tracker.frame_min_at_or_above = (minimum != u32::MAX).then_some(minimum);
            update_cutoff_min(tracker, minimum);
        }
        self.frame_min_luminance = frame_min;
        self.frame_max_luminance = frame_max;
        self.video_max_luminance = self.video_max_luminance.max(frame_max);
        self.same_luminance_as_before = same_lum;
        let any_red_bt709 = if let Some(in_bt709) = &mut self.saturated_red_in_bt709 {
            bands
                .map(in_bt709.now_mut(), |first, in_bt709| {
                    let code_values = &code_values[first..][..in_bt709.len()];
                    let mut band_any = false;
                    for (&rgb, in_bt709) in code_values.iter().zip(in_bt709) {
                        let is_red = photometer.is_red_in_bt709(rgb.rgb());
                        *in_bt709 = is_red;
                        band_any |= is_red;
                    }
                    band_any
                })
                .contains(&true)
        } else {
            false
        };
        self.summaries.push(FrameSummary {
            number,
            max_luminance: frame_max,
            any_red_own,
            any_red_bt709,
            cutoff_min: frame_min_ge,
            band_max,
            band_any_red_own,
        });
    }

    /// Asks whether some pixel goes above `luminance`.
    pub(super) fn watch(&mut self, luminance: u32) {
        if !self.levels.iter().any(|level| level.luminance == luminance) {
            self.levels.push(Level {
                luminance,
                exceeded: false,
            });
        }
    }

    /// Tracks the minimum luminance at or above `cutoff` across all frames.
    pub(super) fn watch_cutoff(&mut self, cutoff: u32) {
        if !self.cutoffs.iter().any(|tracker| tracker.cutoff == cutoff) {
            self.cutoffs.push(CutoffTracker {
                cutoff,
                min_at_or_above: None,
                frame_min_at_or_above: None,
            });
        }
    }

    /// The minimum luminance at or above `cutoff` seen across all frames so far.
    pub(super) fn min_at_or_above(&self, cutoff: u32) -> Option<u32> {
        self.cutoffs
            .iter()
            .find(|tracker| tracker.cutoff == cutoff)
            .and_then(|tracker| tracker.min_at_or_above)
    }

    /// The minimum luminance at or above `cutoff` in the newest frame.
    pub(super) fn frame_min_at_or_above(&self, cutoff: u32) -> Option<u32> {
        self.cutoffs
            .iter()
            .find(|tracker| tracker.cutoff == cutoff)
            .and_then(|tracker| tracker.frame_min_at_or_above)
    }

    /// Notes the levels that a pixel of the newest frame goes above. A level
    /// once exceeded needs no more looking at.
    pub(super) fn note_levels(&mut self) {
        for level in self.levels.iter_mut().filter(|level| !level.exceeded) {
            level.exceeded = self.frame_max_luminance > level.luminance;
        }
    }

    /// Whether some pixel went above `luminance`, which [`Self::watch`] asked
    /// about.
    pub(super) fn exceeded(&self, luminance: u32) -> bool {
        self.levels
            .iter()
            .any(|level| level.luminance == luminance && level.exceeded)
    }

    /// What the frames so far left in this stage beyond the newest frames it keeps.
    pub(super) fn video_wide(&self) -> VideoWide {
        VideoWide {
            levels: self.levels.clone(),
            cutoffs: self.cutoffs.clone(),
            video_max_luminance: self.video_max_luminance,
        }
    }

    /// Continues from `seen`, which [`Self::video_wide`] took from a stage with the same model,
    /// levels and cutoffs.
    pub(super) fn continue_from(&mut self, seen: &VideoWide) {
        self.levels.clone_from(&seen.levels);
        self.cutoffs.clone_from(&seen.cutoffs);
        self.video_max_luminance = seen.video_max_luminance;
    }
}

/// The extremes and levels a photometry stage keeps over the whole video.
#[derive(Clone, Debug)]
pub(super) struct VideoWide {
    levels: Vec<Level>,
    cutoffs: Vec<CutoffTracker>,
    video_max_luminance: u32,
}

fn update_cutoff_min(tracker: &mut CutoffTracker, min_ge: u32) {
    if min_ge != u32::MAX {
        tracker.min_at_or_above = Some(
            tracker
                .min_at_or_above
                .map_or(min_ge, |cur| cur.min(min_ge)),
        );
    }
}

/// A stage that stands in for another while their critical differences agree on
/// every luminance pair seen so far.
#[derive(Clone, Copy, Debug)]
pub(super) struct CriticalStandIn {
    /// The index of the stage that stands in.
    pub(super) index: usize,
    /// The lower darker-state cutoff in 1/65,536 cd/m2 where the two critical
    /// differences can first diverge.
    pub(super) cutoff: u32,
}

/// The luminance transitions of the newest frame for one critical
/// difference.
#[derive(Debug)]
pub(super) struct DetectionStage {
    /// The index of the photometry stage it reads.
    pub(super) photometry: usize,
    pub(super) critical_difference: CriticalDifference,
    pub(super) lookback: Interval,
    pub(super) luminance_transition: LuminanceTransition,
    pub(super) extrema: Vec<Extrema>,
    pub(super) transitions: Vec<Option<Direction>>,
    /// Whether a rule set asks how strong the transitions are.
    pub(super) measures_origins: bool,
    /// The luminance each transition of the newest frame is measured from,
    /// when a rule set asks.
    pub(super) origins: Vec<u32>,
    /// Whether any pixel has a transition at the newest frame.
    pub(super) any_transition: bool,
    /// Per-band flag indicating whether any pixel in that band has a transition.
    pub(super) band_any: Vec<bool>,
    /// Whether any emitted `AdjacentExtrema` transition on this frame had `origin != prev_lum`.
    pub(super) any_gradual: Option<bool>,
    /// Per-band flag indicating whether any emitted `AdjacentExtrema` transition was gradual.
    pub(super) band_gradual: Vec<bool>,
    /// Optional exact `[rising, falling]` transition counts for the newest frame.
    pub(super) dir_counts: Option<[usize; 2]>,
    /// Another detection stage standing in for this one while their critical
    /// differences agree on all luminances seen so far.
    pub(super) stand_in: Option<CriticalStandIn>,
    /// Retained stand-in peer so agreeing bands/frames can reuse the peer's results.
    peer: Option<CriticalStandIn>,
    /// One bit for each pixel that needs a separate pair of turning points.
    different: Vec<u64>,
    /// Per-frame active peer for stateless [`LuminanceTransition::WithinLookback`] stages.
    frame_peer: Option<usize>,
}

/// A reading that follows gradual red changes, with its state per pixel.
#[derive(Debug)]
pub(super) enum GradualRed {
    SingleChannel(Vec<red::ChannelLeg>),
    RedShare {
        states: red::ShareStates,
        /// While `!ever_non_grey`, records the latest frame where a changed
        /// greyscale pixel had zero light, so `ShareExtrema::continuous_from`
        /// is exact when `states` materializes on the first non-grey frame.
        last_dark: Vec<FrameNumber>,
    },
}

/// The red transitions of the newest frame for one chromaticity distance.
#[derive(Debug)]
pub(super) struct RedDetectionStage {
    /// The red test the stage goes by.
    pub(super) test: RedTest,
    /// The reading the stage applies in place of the sampled comparison.
    pub(super) gradual: Option<GradualRed>,
    /// Per-band active-leg bitset for [`GradualRed::SingleChannel`].
    pub(super) single_channel_active: Vec<Vec<u64>>,
    /// The index of the photometry stage it reads.
    pub(super) photometry: usize,
    pub(super) distance: ChromaticityDistance,
    pub(super) lookback: Interval,
    pub(super) transitions: Vec<Option<Direction>>,
    /// Whether any pixel has a transition at the newest frame.
    pub(super) any_transition: bool,
    /// Per-band flag indicating whether any pixel in that band has a transition.
    pub(super) band_any: Vec<bool>,
    /// Exact total number of pixels with a red transition in the newest frame.
    pub(super) transition_count: usize,
    /// Red transitions by direction for the fine-pattern and synchrony tests.
    pub(super) dir_counts: Option<[usize; 2]>,
    /// Whether any pixel changed between a saturated red and black.
    pub(super) against_black: bool,
}

/// The detection stage a counting stage reads its transitions from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Detection {
    /// The index of a stage for luminance transitions.
    Luminance(usize),
    /// The index of a stage for red transitions.
    Red(usize),
}

/// The transitions a detection stage found at the newest frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct FrameTransitions<'a> {
    pub(super) of_pixels: &'a [Option<Direction>],
    /// Whether any pixel has a transition.
    pub(super) any: bool,
    /// Optional per-band non-empty flags.
    pub(super) band_any: Option<&'a [bool]>,
    /// Optional exact `[rising, falling]` pixel counts.
    pub(super) dir_counts: Option<[usize; 2]>,
}

impl DetectionStage {
    /// Detects qualifying extrema with constant state per pixel, from
    /// `before`, the luminance of the frame before, `None` at the first
    /// frame, to `now`.
    fn detect_extrema(&mut self, before: Option<&[u32]>, now: &[u32], bands: &Bands) {
        self.extrema.resize(now.len(), Extrema::default());
        self.transitions.resize(now.len(), None);
        let critical = self.critical_difference;
        let prev_band_any = &self.band_any;
        let res = if self.measures_origins {
            self.origins.resize(now.len(), 0);
            let jobs = bands
                .of_mut(&mut self.extrema)
                .zip(bands.of_mut(&mut self.transitions))
                .zip(bands.of_mut(&mut self.origins))
                .enumerate()
                .collect();
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            bands.run(jobs, |(band, ((extrema, transitions), origins))| {
                let first = band * band_pixels;
                let len = extrema.len();
                let had_prev = prev_band_any.get(band).copied().unwrap_or(true);
                detect_extrema_band_sparse(
                    extrema,
                    transitions,
                    Some(origins),
                    before.map(|b| &b[first..][..len]),
                    &now[first..][..len],
                    critical,
                    had_prev,
                )
            })
        } else {
            let jobs = bands
                .of_mut(&mut self.extrema)
                .zip(bands.of_mut(&mut self.transitions))
                .enumerate()
                .collect();
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            bands.run(jobs, |(band, (extrema, transitions))| {
                let first = band * band_pixels;
                let len = extrema.len();
                let had_prev = prev_band_any.get(band).copied().unwrap_or(true);
                detect_extrema_band_sparse(
                    extrema,
                    transitions,
                    None,
                    before.map(|b| &b[first..][..len]),
                    &now[first..][..len],
                    critical,
                    had_prev,
                )
            })
        };
        let mut band_any = Vec::with_capacity(res.len());
        let mut band_gradual = Vec::with_capacity(res.len());
        let mut any = false;
        let mut gradual = false;
        for (a, g) in res {
            any |= a;
            gradual |= g;
            band_any.push(a);
            band_gradual.push(g);
        }
        self.any_transition = any;
        self.band_any = band_any;
        self.any_gradual = Some(gradual);
        self.band_gradual = band_gradual;
        self.dir_counts = None;
    }

    pub(super) fn frame_transitions(&self) -> FrameTransitions<'_> {
        FrameTransitions {
            of_pixels: &self.transitions,
            any: self.any_transition,
            band_any: self.band_any_slice(),
            dir_counts: self.dir_counts,
        }
    }

    pub(super) fn band_any_slice(&self) -> Option<&[bool]> {
        (!self.band_any.is_empty()).then_some(self.band_any.as_slice())
    }

    /// Clears transitions when the previous frame had any, so a repeated frame
    /// leaves `transitions` all `None` and `any_transition` false.
    fn clear_transitions(&mut self) {
        if self.any_transition {
            self.transitions.fill(None);
            self.any_transition = false;
            self.band_any.fill(false);
        }
        self.any_gradual = Some(false);
        self.band_gradual.fill(false);
        self.dir_counts = Some([0, 0]);
    }

    /// Whether this stage can stand in for `other` while their critical
    /// differences agree, returning the cutoff to watch.
    fn can_stand_in_for(&self, other: &Self) -> Option<u32> {
        (self.stand_in.is_none()
            && self.photometry == other.photometry
            && self.lookback == other.lookback
            && self.luminance_transition == other.luminance_transition)
            .then(|| {
                self.critical_difference
                    .disagreement_cutoff(other.critical_difference)
            })
            .flatten()
    }
}

impl RedDetectionStage {
    pub(super) fn frame_transitions(&self) -> FrameTransitions<'_> {
        FrameTransitions {
            of_pixels: &self.transitions,
            any: self.any_transition,
            band_any: self.band_any_slice(),
            dir_counts: self.dir_counts,
        }
    }

    pub(super) fn band_any_slice(&self) -> Option<&[bool]> {
        (!self.band_any.is_empty()).then_some(self.band_any.as_slice())
    }
}

struct PhotoMeta<'a> {
    photometer: &'a Photometer,
    table_256: &'a [u32; 256],
    classes_8: [u8; 256],
    cutoffs: Vec<u32>,
    earlier_lum: &'a [(FrameNumber, Arc<Vec<u32>>)],
    earlier_red: &'a [(FrameNumber, Arc<Vec<bool>>)],
    prev_lum: Option<&'a [u32]>,
    prev_red: Option<&'a [bool]>,
}

struct FusedBandOut {
    band: usize,
    same_code: bool,
    photo_stats: Vec<PhotometryBandStats>,
    det_any: Vec<bool>,
    det_gradual: Vec<bool>,
    det_counts: Vec<[usize; 2]>,
    red_out: Vec<(red::Detected, [usize; 2])>,
    count_recorded: Vec<Option<Recorded>>,
    scene_counts: Vec<(u64, u64)>,
}

struct FusedPlan {
    window_from: FrameNumber,
    counting_for: Vec<usize>,
    count_merge_froms: Vec<Option<FrameNumber>>,
    photo_burst_limit: Vec<Option<(AreaLimit, u64)>>,
    was_standing_in: Vec<bool>,
    det_froms: Vec<FrameNumber>,
    red_froms: Vec<FrameNumber>,
    det_needs_counts: Vec<bool>,
    red_needs_count: Vec<bool>,
}

struct FrameTotals {
    all_same_code: bool,
    photo_min: Vec<u32>,
    photo_max: Vec<u32>,
    photo_any_red: Vec<bool>,
    photo_same_lum: Vec<bool>,
    photo_min_ge: Vec<Vec<u32>>,
    photo_band_max: Vec<Vec<u32>>,
    photo_band_red: Vec<Vec<bool>>,
    photo_changed_bounds: Vec<Option<Bounds>>,
    det_band_any: Vec<Vec<bool>>,
    det_band_gradual: Vec<Vec<bool>>,
    det_total_counts: Vec<[usize; 2]>,
    red_band_any: Vec<Vec<bool>>,
    red_total_counts: Vec<[usize; 2]>,
    red_against_black: Vec<bool>,
    fused_count_records: Vec<Vec<(usize, Recorded)>>,
    fused_scene_totals: Vec<(u64, u64)>,
}

impl FrameTotals {
    /// Reduce in picture order so each stage sees its bands in the same order
    /// regardless of which worker completed first.
    fn collect(
        results: Vec<FusedBandOut>,
        photo_metas: &[PhotoMeta<'_>],
        has_previous: bool,
        num_dets: usize,
        num_reds: usize,
        num_fused_counts: usize,
        scenes: usize,
    ) -> Self {
        let num_bands = results.len();
        let num_photos = photo_metas.len();
        let all_same_code = has_previous;
        let photo_min = vec![u32::MAX; num_photos];
        let photo_max = vec![0_u32; num_photos];
        let photo_any_red = vec![false; num_photos];
        let photo_same_lum: Vec<bool> = photo_metas.iter().map(|m| m.prev_lum.is_some()).collect();
        let photo_min_ge: Vec<Vec<u32>> = photo_metas
            .iter()
            .map(|m| vec![u32::MAX; m.cutoffs.len()])
            .collect();
        let photo_band_max: Vec<Vec<u32>> = (0..num_photos)
            .map(|_| Vec::with_capacity(num_bands))
            .collect();
        let photo_band_red: Vec<Vec<bool>> = (0..num_photos)
            .map(|_| Vec::with_capacity(num_bands))
            .collect();
        let photo_changed_bounds: Vec<Option<Bounds>> = vec![None; num_photos];
        let det_band_any: Vec<Vec<bool>> = (0..num_dets)
            .map(|_| Vec::with_capacity(num_bands))
            .collect();
        let det_band_gradual: Vec<Vec<bool>> = (0..num_dets)
            .map(|_| Vec::with_capacity(num_bands))
            .collect();
        let det_total_counts: Vec<[usize; 2]> = vec![[0; 2]; num_dets];
        let red_band_any: Vec<Vec<bool>> = (0..num_reds)
            .map(|_| Vec::with_capacity(num_bands))
            .collect();
        let red_total_counts = vec![[0_usize; 2]; num_reds];
        let red_against_black = vec![false; num_reds];
        let fused_count_records: Vec<Vec<(usize, Recorded)>> =
            (0..num_fused_counts).map(|_| Vec::new()).collect();
        let fused_scene_totals: Vec<(u64, u64)> = vec![(0, 0); scenes];

        let mut totals = Self {
            all_same_code,
            photo_min,
            photo_max,
            photo_any_red,
            photo_same_lum,
            photo_min_ge,
            photo_band_max,
            photo_band_red,
            photo_changed_bounds,
            det_band_any,
            det_band_gradual,
            det_total_counts,
            red_band_any,
            red_total_counts,
            red_against_black,
            fused_count_records,
            fused_scene_totals,
        };
        for out in results {
            totals.include(out);
        }
        totals
    }

    fn include(&mut self, out: FusedBandOut) {
        let band_idx = out.band;
        self.all_same_code &= out.same_code;
        for (pi, (mn, mx, band_red, band_same, minima, band_changed)) in
            out.photo_stats.into_iter().enumerate()
        {
            self.photo_min[pi] = self.photo_min[pi].min(mn);
            self.photo_max[pi] = self.photo_max[pi].max(mx);
            self.photo_any_red[pi] |= band_red;
            self.photo_same_lum[pi] &= band_same;
            self.photo_band_max[pi].push(mx);
            self.photo_band_red[pi].push(band_red);
            if let Some(b) = band_changed {
                self.photo_changed_bounds[pi] =
                    Some(self.photo_changed_bounds[pi].map_or(b, |prev| prev.union(b)));
            }
            for (acc, m) in self.photo_min_ge[pi].iter_mut().zip(minima) {
                *acc = (*acc).min(m);
            }
        }
        for (di, ((flag, grad), [r, f])) in out
            .det_any
            .into_iter()
            .zip(out.det_gradual)
            .zip(out.det_counts)
            .enumerate()
        {
            self.det_band_any[di].push(flag);
            self.det_band_gradual[di].push(grad);
            self.det_total_counts[di][0] += r;
            self.det_total_counts[di][1] += f;
        }
        for (ri, (found, count)) in out.red_out.into_iter().enumerate() {
            self.red_band_any[ri].push(found.any);
            self.red_total_counts[ri][0] += count[0];
            self.red_total_counts[ri][1] += count[1];
            self.red_against_black[ri] |= found.against_black;
        }
        for (fc_idx, rec) in out.count_recorded.into_iter().enumerate() {
            if let Some(rec) = rec {
                self.fused_count_records[fc_idx].push((band_idx, rec));
            }
        }
        for (fs_idx, (br, bf)) in out.scene_counts.into_iter().enumerate() {
            self.fused_scene_totals[fs_idx].0 += br;
            self.fused_scene_totals[fs_idx].1 += bf;
        }
    }
}

impl Analyzer {
    /// The index of the photometry stage for `model`, added when no rule set
    /// before asked for it.
    pub(super) fn photometry_stage(&mut self, model: PhotometricModel, pixels: usize) -> usize {
        if let Some(index) = self
            .photometries
            .iter()
            .position(|stage| stage.model == model)
        {
            return index;
        }
        let colour = &self.format.colour;
        let photometer =
            Photometer::new(model, self.format.bit_depth, colour.range, colour.primaries);
        self.photometries.push(PhotometryStage {
            model,
            saturated_red_in_bt709: reads_the_red_share_in_bt709(colour.primaries)
                .then(|| History::new(pixels)),
            photometer,
            luminance: History::new(pixels),
            saturated_red: History::new(pixels),
            levels: Vec::new(),
            cutoffs: Vec::new(),
            summaries: Vec::new(),
            video_max_luminance: 0,
            frame_min_luminance: u32::MAX,
            frame_max_luminance: 0,
            block_ranges: Arc::new(Vec::new()),
            same_luminance_as_before: false,
            fused_changed_bounds: None,
        });
        self.photometries.len() - 1
    }

    /// The index of the detection stage for luminance transitions with these
    /// parameters, added when no rule set before asked for it.
    pub(super) fn detection_stage(
        &mut self,
        photometry: usize,
        critical_difference: CriticalDifference,
        lookback: Interval,
        luminance_transition: LuminanceTransition,
    ) -> usize {
        if let Some(index) = self.detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.critical_difference == critical_difference
                && stage.lookback == lookback
                && stage.luminance_transition == luminance_transition
        }) {
            return index;
        }
        self.detections.push(DetectionStage {
            photometry,
            critical_difference,
            lookback,
            luminance_transition,
            extrema: Vec::new(),
            transitions: Vec::new(),
            measures_origins: false,
            origins: Vec::new(),
            any_transition: false,
            band_any: Vec::new(),
            any_gradual: None,
            band_gradual: Vec::new(),
            dir_counts: None,
            stand_in: None,
            peer: None,
            different: Vec::new(),
            frame_peer: None,
        });
        self.detections.len() - 1
    }

    /// Lets a detection stage stand in for another that differs only in its
    /// bright-state critical difference, until the video shows luminances
    /// where the two can disagree.
    pub(super) fn stand_in_for_detection_stages(&mut self) {
        for index in 0..self.detections.len() {
            let candidate = (0..index).find_map(|cand| {
                self.detections[cand]
                    .can_stand_in_for(&self.detections[index])
                    .map(|cutoff| CriticalStandIn {
                        index: cand,
                        cutoff,
                    })
            });
            if let Some(stand_in) = candidate {
                let photometry = self.detections[index].photometry;
                self.detections[stand_in.index].measures_origins |=
                    self.detections[index].measures_origins;
                self.photometries[photometry].watch_cutoff(stand_in.cutoff);
                self.detections[index].stand_in = Some(stand_in);
                self.detections[index].peer = Some(stand_in);
            }
        }
    }

    /// Detaches any detection stage whose stand-in can now disagree with it on
    /// the luminances seen up through the newest frame.
    fn part_from_detection_stand_ins(&mut self) {
        for index in 0..self.detections.len() {
            let Some(stand_in) = self.detections[index].stand_in else {
                continue;
            };
            let stage_critical = self.detections[index].critical_difference;
            let stand_in_critical = self.detections[stand_in.index].critical_difference;
            let photometry = &self.photometries[self.detections[index].photometry];
            if !stand_in_critical.can_disagree_within(
                stage_critical,
                photometry.min_at_or_above(stand_in.cutoff),
                photometry.video_max_luminance,
            ) {
                continue;
            }
            if self.detections[index].luminance_transition == LuminanceTransition::AdjacentExtrema {
                let extrema = self.detections[stand_in.index].extrema.clone();
                self.detections[index].extrema = extrema;
            }
            self.detections[index].stand_in = None;
        }
    }

    /// The index of the detection stage for red transitions with these
    /// parameters, added when no rule set before asked for it.
    pub(super) fn red_detection_stage(
        &mut self,
        photometry: usize,
        distance: ChromaticityDistance,
        lookback: Interval,
        test: RedTest,
        gradual: Option<GradualRed>,
    ) -> usize {
        let reading = gradual.as_ref().map(core::mem::discriminant);
        if let Some(index) = self.red_detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.distance == distance
                && stage.lookback == lookback
                && stage.test == test
                && stage.gradual.as_ref().map(core::mem::discriminant) == reading
        }) {
            return index;
        }
        self.red_detections.push(RedDetectionStage {
            photometry,
            test,
            gradual,
            single_channel_active: Vec::new(),
            distance,
            lookback,
            transitions: Vec::new(),
            any_transition: false,
            band_any: Vec::new(),
            transition_count: 0,
            dir_counts: None,
            against_black: false,
        });
        self.red_detections.len() - 1
    }

    /// Adds frame `number` as the newest to the code values and to every
    /// photometry stage, dropping the frames older than `keep_from`. Then
    /// converts each row of `frame` to R'G'B' once, keeps the code values,
    /// and measures luminance and the saturated-red flag under every
    /// photometric model.
    pub(super) fn measure_pattern_replay(&mut self, frame: &Frame, number: FrameNumber) -> bool {
        if frame.format().bit_depth.bits() != 8
            || !matches!(
                frame.pixels(),
                Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. }
            )
            || self.patterns.iter().any(|k| {
                !self.photometries[k.key.photometry]
                    .photometer
                    .has_fast_own_8()
            })
        {
            return false;
        }
        let width = frame.width();
        for (pi, model) in self.photometries.iter_mut().enumerate() {
            if !self.patterns.iter().any(|k| k.key.photometry == pi) {
                continue;
            }
            model.luminance.start_frame(number, number - 1);
            let (prev, now) = model.luminance.previous_and_now_mut(number - 1);
            let photo = &model.photometer;
            let cuts = &model.cutoffs;
            let jobs: Vec<_> = self.bands.of_mut(now).enumerate().collect();
            let bands =
                self.bands
                    .run_scratch(jobs, Vec::<[u8; 3]>::new, |codes, (band_idx, luma)| {
                        let first_row = crate::bands::Bands::first_row(band_idx);
                        let first = first_row * width;
                        codes.resize(luma.len(), [0_u8; 3]);
                        crate::conversion::rgb_band_into_8(frame, first_row, codes);
                        photo.replay_row(codes, luma);
                        let (lo, hi) = luma
                            .iter()
                            .fold((u32::MAX, 0), |(lo, hi), &v| (lo.min(v), hi.max(v)));
                        let same_lum = prev.is_some_and(|p| same(&p[first..][..luma.len()], luma));
                        let mins: Vec<_> = cuts
                            .iter()
                            .map(|cut| {
                                if hi < cut.cutoff {
                                    u32::MAX
                                } else if lo >= cut.cutoff {
                                    lo
                                } else {
                                    luma.iter()
                                        .map(|&v| if v >= cut.cutoff { v } else { u32::MAX })
                                        .min()
                                        .unwrap_or(u32::MAX)
                                }
                            })
                            .collect();
                        (lo, hi, same_lum, mins)
                    });
            for (i, tracker) in model.cutoffs.iter_mut().enumerate() {
                let m = bands.iter().map(|x| x.3[i]).min().unwrap_or(u32::MAX);
                tracker.frame_min_at_or_above = (m != u32::MAX).then_some(m);
                update_cutoff_min(tracker, m);
            }
            model.frame_min_luminance = bands.iter().map(|x| x.0).min().unwrap_or(u32::MAX);
            model.frame_max_luminance = bands.iter().map(|x| x.1).max().unwrap_or(0);
            model.video_max_luminance = model.video_max_luminance.max(model.frame_max_luminance);
            model.same_luminance_as_before = bands.iter().all(|x| x.2);
            model.note_levels();
        }
        true
    }

    pub(super) fn measure(&mut self, frame: &Frame, number: FrameNumber, keep_from: FrameNumber) {
        let (photometries, bands) = (&mut self.photometries, &self.bands);
        let check_non_grey = !self.ever_non_grey;
        let (same_code_values, any_non_grey) = match &mut self.code_values {
            CodeValueHistory::Eight(history) => measure(
                history,
                photometries,
                bands,
                frame,
                number,
                keep_from,
                check_non_grey,
            ),
            CodeValueHistory::Wide(history) => measure(
                history,
                photometries,
                bands,
                frame,
                number,
                keep_from,
                check_non_grey,
            ),
        };
        self.same_code_values_as_before = same_code_values;
        self.ever_non_grey |= any_non_grey;
    }

    pub(super) fn supports_fused_pass(&self, frame: &Frame) -> bool {
        self.ever_non_grey
            && self.before_sdr_numbers.is_none()
            && matches!(
                frame.pixels(),
                Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. }
            )
            && !self.photometries.is_empty()
            && frame.height() > 0
            && self
                .photometries
                .iter()
                .all(|p| p.saturated_red_in_bt709.is_none() && p.photometer.has_fast_own_8())
            && self.red_detections.iter().all(|r| r.test == RedTest::Own)
            && matches!(self.code_values, CodeValueHistory::Eight(_))
    }

    fn plan_fused_pass(&mut self, number: FrameNumber) -> FusedPlan {
        let num_photos = self.photometries.len();
        let num_dets = self.detections.len();
        let num_reds = self.red_detections.len();
        // The fused pass advances the stand-in before the new luminance bounds
        // are known. Copy the previous turning points while they still agree.
        // detect_turns shares only pixels whose actual extrema match.
        for index in 0..self.detections.len() {
            if self.detections[index].luminance_transition == LuminanceTransition::AdjacentExtrema
                && let Some(peer) = self.detections[index].stand_in.take()
            {
                self.detections[index].extrema = self.detections[peer.index].extrema.clone();
            }
        }
        // Detach any merging counting stages whose merge window opens on this frame
        // before splitting counters into per-band rings.
        self.part_from_stand_ins(number);
        let window_from = self.clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
        let counting_for = self.countings_for();
        let count_merge_froms: Vec<Option<FrameNumber>> = self
            .countings
            .iter()
            .map(|c| {
                c.merge_interval()
                    .map(|iv| self.clock.oldest_within(iv, Edge::Inside))
            })
            .collect();
        let mut photo_burst_limit: Vec<Option<(AreaLimit, u64)>> = vec![None; num_photos];
        for rule in &self.rules {
            if rule.small_bursts.is_some() {
                let det = &self.detections[detection_for(&self.detections, rule.detection)];
                let region_pixels = rule
                    .window
                    .map_or_else(|| frame_pixels(self.frame), Window::pixels);
                photo_burst_limit[det.photometry]
                    .get_or_insert((rule.rule_set.luminance_flash.area, region_pixels));
            }
        }

        let was_standing_in: Vec<bool> = self
            .detections
            .iter()
            .map(|d| d.stand_in.is_some())
            .collect();
        let det_froms: Vec<FrameNumber> = self
            .detections
            .iter()
            .map(|d| oldest_frame_compared(&self.clock, d.lookback))
            .collect();
        let red_froms: Vec<FrameNumber> = self
            .red_detections
            .iter()
            .map(|r| oldest_frame_compared(&self.clock, r.lookback))
            .collect();

        // Determine which detection/red stages actually have consumers needing exact
        // direction/transition counts (FinePattern, SynchronyGate, RedCohorts).
        let mut det_needs_counts = vec![false; num_dets];
        for stage in &self.countings {
            if !stage.is_admit_all()
                && let Detection::Luminance(di) = stage.detection
            {
                det_needs_counts[di] = true;
                if let Some(peer) = self.detections[di].peer {
                    det_needs_counts[peer.index] = true;
                }
            }
        }
        let mut red_needs_count = vec![false; num_reds];
        for stage in &self.countings {
            if !stage.is_admit_all()
                && let Detection::Red(ri) = stage.detection
            {
                red_needs_count[ri] = true;
            }
        }
        for cohort in &self.red_cohorts {
            red_needs_count[cohort.settings.detection] = true;
        }

        FusedPlan {
            window_from,
            counting_for,
            count_merge_froms,
            photo_burst_limit,
            was_standing_in,
            det_froms,
            red_froms,
            det_needs_counts,
            red_needs_count,
        }
    }

    /// Fuses Y'CbCr-to-R'G'B' conversion, all 8-bit own-primaries photometry
    /// stages (including 16×16 block envelopes), all active luminance detections
    /// (with per-band peer reuse), and all red detections into a single 68-band
    /// Rayon dispatch so band slices stay hot in L2 cache. Returns `false` when
    /// the frame requires the general multi-pass path (greyscale warmup, wide/HDR
    /// content, BT.709 secondary red test, or packed RGB).
    #[expect(
        clippy::too_many_lines,
        reason = "the band jobs borrow the same frame planes for conversion, photometry and detection until the dispatch joins, as described in ADR 0394"
    )]
    pub(super) fn measure_and_detect_fused(
        &mut self,
        frame: &Frame,
        number: FrameNumber,
        keep_from: FrameNumber,
    ) -> bool {
        struct DetMeta {
            photometry: usize,
            critical: CriticalDifference,
            transition_kind: LuminanceTransition,
            from: FrameNumber,
            peer: Option<(usize, u32, CriticalDifference)>,
            active: bool,
            measures_origins: bool,
            needs_counts: bool,
        }
        struct RedMeta {
            photometry: usize,
            distance: ChromaticityDistance,
            from: FrameNumber,
            needs_count: bool,
        }
        enum RedBandIter<'a> {
            Sampled,
            SingleChannel {
                legs: core::slice::ChunksMut<'a, red::ChannelLeg>,
                active: core::slice::IterMut<'a, Vec<u64>>,
            },
            RedShare8 {
                hot: core::slice::ChunksMut<'a, red::HotShare8>,
                origins: core::slice::ChunksMut<'a, FrameNumber>,
                cold: core::slice::ChunksMut<'a, red::ColdShare8>,
                min_ratio: core::slice::ChunksMut<'a, u16>,
            },
        }
        enum RedBandSlice<'a> {
            Sampled,
            SingleChannel {
                legs: &'a mut [red::ChannelLeg],
                active: &'a mut [u64],
            },
            RedShare8 {
                hot: &'a mut [red::HotShare8],
                origins: &'a mut [FrameNumber],
                cold: &'a mut [red::ColdShare8],
                min_ratio: &'a mut [u16],
            },
        }
        struct FusedCountMeta {
            counting_idx: usize,
            detection: Detection,
            plan: BandRecordPlan,
        }
        struct FusedTierMeta {
            rule_idx: usize,
            fused_count_pos: usize,
            det_idx: usize,
            photometry_idx: usize,
            limit: StrengthLimit,
        }
        struct FusedSceneMeta {
            rule_idx: usize,
            det_idx: usize,
            photometry_idx: usize,
            strength: StrengthLimit,
        }
        struct FusedBandJob<'a> {
            band: usize,
            now_code: &'a mut [[u8; 3]],
            photos: Vec<PhotometryBand<'a>>,
            dets: Vec<DetectionBand<'a>>,
            split: Option<&'a mut [u64]>,
            reds: Vec<(&'a mut [Option<Direction>], RedBandSlice<'a>)>,
            counts: Vec<BandRing<'a>>,
            tiers: Vec<StrengthBand<'a>>,
        }
        if !self.supports_fused_pass(frame) {
            return false;
        }
        let FusedPlan {
            window_from,
            counting_for,
            count_merge_froms,
            photo_burst_limit,
            was_standing_in,
            det_froms,
            red_froms,
            det_needs_counts,
            red_needs_count,
        } = self.plan_fused_pass(number);
        let width = frame.width();
        let height = frame.height();
        let pixels = width * height;
        let block_cols = width.div_ceil(crate::bands::BAND_ROWS);
        let block_rows = height.div_ceil(crate::bands::BAND_ROWS);
        let num_bands = block_rows;
        let band_pixels = width * crate::bands::BAND_ROWS;
        let num_photos = self.photometries.len();
        let num_dets = self.detections.len();
        let num_reds = self.red_detections.len();

        let CodeValueHistory::Eight(code_history) = &mut self.code_values else {
            unreachable!("checked Eight above");
        };

        // Snapshot per-band summaries from earlier frames before advancing `summaries`.
        let have_prior_blocks: Vec<bool> = self
            .photometries
            .iter()
            .map(|p| {
                p.block_ranges.len() == block_rows * block_cols
                    && p.summaries.last().is_some_and(|s| {
                        s.number == number - 1 && s.band_any_red_own.len() == num_bands
                    })
            })
            .collect();
        let prev_band_any_red: Vec<Vec<bool>> = self
            .photometries
            .iter()
            .map(|p| {
                p.summaries
                    .last()
                    .filter(|s| s.number == number - 1 && s.band_any_red_own.len() == num_bands)
                    .map_or_else(|| vec![true; num_bands], |s| s.band_any_red_own.clone())
            })
            .collect();
        let det_earlier_band_max: Vec<Vec<u32>> = self
            .detections
            .iter()
            .enumerate()
            .map(|(di, d)| {
                let mut max_per_band = vec![0_u32; num_bands];
                if d.luminance_transition == LuminanceTransition::WithinLookback && d.peer.is_some()
                {
                    let from = det_froms[di];
                    for entry in &self.photometries[d.photometry].summaries {
                        if entry.number < from {
                            continue;
                        }
                        if entry.band_max.len() == num_bands {
                            for (acc, &m) in max_per_band.iter_mut().zip(&entry.band_max) {
                                *acc = (*acc).max(m);
                            }
                        } else {
                            for acc in &mut max_per_band {
                                *acc = (*acc).max(entry.max_luminance);
                            }
                        }
                    }
                }
                max_per_band
            })
            .collect();
        let red_earlier_band_any_red: Vec<Vec<bool>> = self
            .red_detections
            .iter()
            .enumerate()
            .map(|(ri, r)| {
                let mut any_per_band = vec![false; num_bands];
                if r.gradual.is_none() {
                    let from = red_froms[ri];
                    for entry in &self.photometries[r.photometry].summaries {
                        if entry.number < from {
                            continue;
                        }
                        if entry.band_any_red_own.len() == num_bands {
                            for (acc, &flag) in any_per_band.iter_mut().zip(&entry.band_any_red_own)
                            {
                                *acc |= flag;
                            }
                        } else if entry.any_red_own {
                            any_per_band.fill(true);
                        }
                    }
                }
                any_per_band
            })
            .collect();

        // Advance histories and ensure all stage buffers are initialized before splitting into bands.
        code_history.start_frame(number, keep_from);
        let (code_earlier_frames, now_code_mut) = code_history.earlier_and_now_mut();
        let prev_code_all: Option<&[[u8; 3]]> = code_earlier_frames
            .last()
            .filter(|(f, _)| *f == number - 1)
            .map(|(_, p)| p.as_slice());

        for p in &mut self.photometries {
            p.start_frame(number, keep_from);
            Arc::make_mut(&mut p.block_ranges).resize(block_rows * block_cols, (u32::MAX, 0));
        }

        let prev_det_band_any: Vec<Vec<bool>> = self
            .detections
            .iter()
            .map(|d| {
                if d.band_any.len() == num_bands {
                    d.band_any.clone()
                } else {
                    vec![d.any_transition; num_bands]
                }
            })
            .collect();
        for d in &mut self.detections {
            if d.stand_in.is_none() {
                d.frame_peer = None;
                if d.luminance_transition == LuminanceTransition::AdjacentExtrema {
                    d.extrema.resize(pixels, Extrema::default());
                }
                d.transitions.resize(pixels, None);
                if d.measures_origins {
                    d.origins.resize(pixels, 0);
                }
            }
        }

        let prev_red_band_any: Vec<Vec<bool>> = self
            .red_detections
            .iter()
            .map(|r| {
                if r.band_any.len() == num_bands {
                    r.band_any.clone()
                } else {
                    vec![r.any_transition; num_bands]
                }
            })
            .collect();
        for r in &mut self.red_detections {
            r.transitions.resize(pixels, None);
            if let Some(gradual) = &mut r.gradual {
                match gradual {
                    GradualRed::SingleChannel(legs) => {
                        if legs.is_empty() {
                            legs.resize(pixels, red::ChannelLeg::default());
                            r.single_channel_active = (0..num_bands)
                                .map(|b| {
                                    let rows = crate::bands::BAND_ROWS
                                        .min(height - b * crate::bands::BAND_ROWS);
                                    vec![0_u64; (rows * width).div_ceil(64)]
                                })
                                .collect();
                        }
                    }
                    GradualRed::RedShare { states, last_dark } => {
                        if states.is_empty() {
                            states.init_eight_own(pixels, last_dark);
                            *last_dark = Vec::new();
                        }
                    }
                }
            }
        }

        // Split photometry histories into immutable earlier frames + mutable current-frame band iterators.
        let mut photo_metas = Vec::with_capacity(num_photos);
        let mut photo_lum_iters = Vec::with_capacity(num_photos);
        let mut photo_red_iters = Vec::with_capacity(num_photos);
        let mut photo_blk_iters = Vec::with_capacity(num_photos);
        for p in &mut self.photometries {
            let (earlier_lum, now_lum) = p.luminance.earlier_and_now_mut();
            let (earlier_red, now_red) = p.saturated_red.earlier_and_now_mut();
            let prev_lum = earlier_lum
                .last()
                .filter(|(f, _)| *f == number - 1)
                .map(|(_, pl)| pl.as_slice());
            let prev_red = earlier_red
                .last()
                .filter(|(f, _)| *f == number - 1)
                .map(|(_, pr)| pr.as_slice());
            let table_256: &[u32; 256] = p
                .photometer
                .table()
                .try_into()
                .expect("has_fast_own_8 guarantees 256-entry table");
            let classes_8 = red::light_classes_8(p.photometer.table())
                .expect("has_fast_own_8 guarantees sorted 256-entry table");
            photo_metas.push(PhotoMeta {
                photometer: &p.photometer,
                table_256,
                classes_8,
                cutoffs: p.cutoffs.iter().map(|c| c.cutoff).collect(),
                earlier_lum,
                earlier_red,
                prev_lum,
                prev_red,
            });
            photo_lum_iters.push(self.bands.of_mut(now_lum));
            photo_red_iters.push(self.bands.of_mut(now_red));
            photo_blk_iters.push(Arc::make_mut(&mut p.block_ranges).chunks_mut(block_cols));
        }

        // Split detection stages into per-band mutable slice iterators.
        let det_metas: Vec<DetMeta> = self
            .detections
            .iter()
            .enumerate()
            .map(|(di, d)| DetMeta {
                photometry: d.photometry,
                critical: d.critical_difference,
                transition_kind: d.luminance_transition,
                from: det_froms[di],
                peer: d.peer.map(|p| {
                    (
                        p.index,
                        p.cutoff,
                        self.detections[p.index].critical_difference,
                    )
                }),
                active: d.stand_in.is_none(),
                measures_origins: d.measures_origins,
                needs_counts: det_needs_counts[di],
            })
            .collect();
        // Locate three lookback rules that use one measurement of the
        // change but differ in what they count above 160 cd/m².
        let joint = det_metas.iter().enumerate().find_map(|(trace, meta)| {
            if !meta.active
                || !meta.measures_origins
                || meta.transition_kind != LuminanceTransition::WithinLookback
                || meta.critical
                    != (CriticalDifference {
                        least_change_cd_m2: 20,
                        darker_state_below_cd_m2: Some(160),
                        bright_state_contrast: Some(crate::rule_set::MichelsonContrast {
                            numerator: 1,
                            denominator: 17,
                            comparison: crate::rule_set::Comparison::OrMore,
                        }),
                    })
            {
                return None;
            }
            let peer = |cutoff, origins| {
                det_metas.iter().position(|d| {
                    d.active
                        && d.photometry == meta.photometry
                        && d.from == meta.from
                        && d.transition_kind == meta.transition_kind
                        && d.measures_origins == origins
                        && !d.needs_counts
                        && d.critical
                            == (CriticalDifference {
                                least_change_cd_m2: 20,
                                darker_state_below_cd_m2: cutoff,
                                bright_state_contrast: None,
                            })
                })
            };
            let unlimited = peer(None, true)?;
            let source = det_metas.iter().position(|d| {
                d.active
                    && d.transition_kind == LuminanceTransition::AdjacentExtrema
                    && d.photometry == meta.photometry
                    && d.critical == det_metas[unlimited].critical
            })?;
            Some(([trace, peer(Some(160), false)?, unlimited], source))
        });
        let absolute_sources: Vec<Option<usize>> = det_metas
            .iter()
            .map(|meta| {
                (meta.active
                    && meta.transition_kind == LuminanceTransition::WithinLookback
                    && !meta.needs_counts
                    && !meta.measures_origins
                    && meta.critical.bright_state_contrast.is_none()
                    && meta.critical.least_change_cd_m2 > 0)
                    .then(|| {
                        det_metas.iter().position(|d| {
                            d.active
                                && d.transition_kind == LuminanceTransition::AdjacentExtrema
                                && d.photometry == meta.photometry
                                && d.critical == meta.critical
                        })
                    })
                    .flatten()
            })
            .collect();
        let detection_order: Vec<usize> = [
            LuminanceTransition::AdjacentExtrema,
            LuminanceTransition::WithinLookback,
        ]
        .into_iter()
        .flat_map(|kind| {
            det_metas.iter().enumerate().filter_map(move |(di, meta)| {
                (meta.active && meta.transition_kind == kind).then_some(di)
            })
        })
        .collect();

        let turns = det_metas.iter().enumerate().find_map(|(all, d)| {
            let (lim, _, crit) = d.peer?;
            let base = CriticalDifference {
                least_change_cd_m2: 20,
                darker_state_below_cd_m2: None,
                bright_state_contrast: None,
            };
            (d.active
                && det_metas[lim].active
                && d.measures_origins
                && det_metas[lim].measures_origins
                && d.transition_kind == LuminanceTransition::AdjacentExtrema
                && d.critical == base
                && crit
                    == (CriticalDifference {
                        darker_state_below_cd_m2: Some(160),
                        ..base
                    })
                && photo_metas[d.photometry].prev_lum.is_some())
            .then_some([lim, all])
        });
        let plain = absolute_sources
            .iter()
            .enumerate()
            .find_map(|(short, &source)| {
                let adjacent = source?;
                let meta = &det_metas[adjacent];
                if meta.needs_counts
                    || meta.measures_origins
                    || meta.peer.is_some()
                    || meta.critical
                        != (CriticalDifference {
                            least_change_cd_m2: 20,
                            darker_state_below_cd_m2: Some(160),
                            bright_state_contrast: None,
                        })
                {
                    return None;
                }
                let all = &photo_metas[meta.photometry].earlier_lum;
                let start = all.partition_point(|(frame, _)| *frame < det_metas[short].from);
                let prior = &all[start..];
                ((1..=2).contains(&prior.len())
                    && prior.last().is_some_and(|(f, _)| *f == number - 1))
                .then(|| ([adjacent, short], prior[0].1.as_slice()))
            });
        let mut init_turns = false;
        let mut split_iter = None;
        let mut det_ext_iters = Vec::with_capacity(num_dets);
        let mut det_tr_iters = Vec::with_capacity(num_dets);
        let mut det_org_iters = Vec::with_capacity(num_dets);

        for (di, d) in self.detections.iter_mut().enumerate() {
            if turns.is_some_and(|[_, all]| all == di) {
                init_turns = d.different.is_empty();
                let stride = band_pixels.div_ceil(64);
                d.different.resize(num_bands * stride, 0);
                split_iter = Some(d.different.chunks_mut(stride));
            }
            if d.stand_in.is_none() {
                det_ext_iters.push(
                    (d.luminance_transition == LuminanceTransition::AdjacentExtrema)
                        .then(|| self.bands.of_mut(&mut d.extrema)),
                );
                det_tr_iters.push(Some(self.bands.of_mut(&mut d.transitions)));
                det_org_iters.push(
                    d.measures_origins
                        .then(|| self.bands.of_mut(&mut d.origins)),
                );
            } else {
                det_ext_iters.push(None);
                det_tr_iters.push(None);
                det_org_iters.push(None);
            }
        }

        // Split red detection stages into per-band mutable slice iterators.
        let mut red_metas = Vec::with_capacity(num_reds);
        let mut red_tr_iters = Vec::with_capacity(num_reds);
        let mut red_state_iters = Vec::with_capacity(num_reds);
        for (ri, r) in self.red_detections.iter_mut().enumerate() {
            red_metas.push(RedMeta {
                photometry: r.photometry,
                distance: r.distance,
                from: red_froms[ri],
                needs_count: red_needs_count[ri],
            });
            red_tr_iters.push(self.bands.of_mut(&mut r.transitions));
            let state_iter = match &mut r.gradual {
                None => RedBandIter::Sampled,
                Some(GradualRed::SingleChannel(legs)) => RedBandIter::SingleChannel {
                    legs: self.bands.of_mut(legs),
                    active: r.single_channel_active.iter_mut(),
                },
                Some(GradualRed::RedShare { states, .. }) => match states {
                    red::ShareStates::EightOwn {
                        hot,
                        origins,
                        cold,
                        min_ratio,
                    } => RedBandIter::RedShare8 {
                        hot: self.bands.of_mut(hot),
                        origins: self.bands.of_mut(origins),
                        cold: self.bands.of_mut(cold),
                        min_ratio: self.bands.of_mut(min_ratio),
                    },
                    _ => unreachable!("8-bit own-primaries red share uses EightOwn"),
                },
            };
            red_state_iters.push(state_iter);
        }

        // Split fusible `Admitter::All` counting stages, relaxed-tier run strengths, and
        // scene-change accumulators into per-band handles so they run while transitions,
        // origins and luminance remain hot in L1/L2 cache.
        let mut fused_count_metas: Vec<FusedCountMeta> = Vec::new();
        let mut fused_count_iters: Vec<std::vec::IntoIter<BandRing<'_>>> = Vec::new();
        let mut counting_to_fused: Vec<Option<usize>> = vec![None; self.countings.len()];
        for (ci, stage) in self.countings.iter_mut().enumerate() {
            let det_ready = match stage.detection {
                Detection::Luminance(di) => !was_standing_in[di],
                Detection::Red(_) => true,
            };
            if stage.stand_in.is_some()
                || !stage.is_admit_all()
                || !det_ready
                || !stage.counter.is_initialized()
            {
                continue;
            }
            if let Some((plan, rings)) = stage.counter.prepare_fused_record(
                number,
                window_from,
                count_merge_froms[ci],
                &self.bands,
            ) {
                counting_to_fused[ci] = Some(fused_count_metas.len());
                fused_count_metas.push(FusedCountMeta {
                    counting_idx: ci,
                    detection: stage.detection,
                    plan,
                });
                fused_count_iters.push(rings.into_iter());
            }
        }

        let mut fused_tier_metas: Vec<FusedTierMeta> = Vec::new();
        let mut fused_tier_iters: Vec<std::vec::IntoIter<StrengthBand<'_>>> = Vec::new();
        let mut fused_scene_metas: Vec<FusedSceneMeta> = Vec::new();
        for (ri, rule) in self.rules.iter_mut().enumerate() {
            if let Some(tier) = rule.tier.as_mut() {
                let lum_ci = counting_for[rule.kinds[0].counting];
                let det_idx = rule.detection;
                if let Some(fused_count_pos) = counting_to_fused[lum_ci]
                    && !was_standing_in[det_idx]
                    && det_metas[det_idx].measures_origins
                {
                    let (limit, slices) = tier.strengths.split_bands_mut(&self.bands);
                    fused_tier_metas.push(FusedTierMeta {
                        rule_idx: ri,
                        fused_count_pos,
                        det_idx,
                        photometry_idx: det_metas[det_idx].photometry,
                        limit,
                    });
                    fused_tier_iters.push(slices.into_iter());
                }
            }
            if let Some(scene) = rule.scene.as_ref()
                && !was_standing_in[scene.detection]
                && det_metas[scene.detection].measures_origins
            {
                fused_scene_metas.push(FusedSceneMeta {
                    rule_idx: ri,
                    det_idx: scene.detection,
                    photometry_idx: det_metas[scene.detection].photometry,
                    strength: scene.changes.strength(),
                });
            }
        }

        let num_fused_counts = fused_count_metas.len();
        let num_fused_tiers = fused_tier_metas.len();

        let mut jobs = Vec::with_capacity(num_bands);
        for (band, now_code) in self.bands.of_mut(now_code_mut).enumerate() {
            let mut photos = Vec::with_capacity(num_photos);
            for p in 0..num_photos {
                photos.push((
                    photo_lum_iters[p].next().expect("band exists"),
                    photo_red_iters[p].next().expect("band exists"),
                    photo_blk_iters[p].next().expect("block row exists"),
                ));
            }
            let mut dets = Vec::with_capacity(num_dets);
            for d in 0..num_dets {
                dets.push((
                    det_ext_iters[d]
                        .as_mut()
                        .map(|it| it.next().expect("band exists")),
                    det_tr_iters[d]
                        .as_mut()
                        .map(|it| it.next().expect("band exists")),
                    det_org_iters[d]
                        .as_mut()
                        .map(|it| it.next().expect("band exists")),
                ));
            }
            let mut reds = Vec::with_capacity(num_reds);
            for r in 0..num_reds {
                let tr = red_tr_iters[r].next().expect("band exists");
                let state = match &mut red_state_iters[r] {
                    RedBandIter::Sampled => RedBandSlice::Sampled,
                    RedBandIter::SingleChannel { legs, active } => RedBandSlice::SingleChannel {
                        legs: legs.next().expect("band exists"),
                        active: active.next().expect("band exists"),
                    },
                    RedBandIter::RedShare8 {
                        hot,
                        origins,
                        cold,
                        min_ratio,
                    } => RedBandSlice::RedShare8 {
                        hot: hot.next().expect("band exists"),
                        origins: origins.next().expect("band exists"),
                        cold: cold.next().expect("band exists"),
                        min_ratio: min_ratio.next().expect("band exists"),
                    },
                };
                reds.push((tr, state));
            }
            let mut counts = Vec::with_capacity(num_fused_counts);
            for it in &mut fused_count_iters {
                counts.push(it.next().expect("band exists"));
            }
            let mut tiers = Vec::with_capacity(num_fused_tiers);
            for it in &mut fused_tier_iters {
                tiers.push(it.next().expect("band exists"));
            }
            jobs.push(FusedBandJob {
                split: split_iter.as_mut().and_then(Iterator::next),
                band,
                now_code,
                photos,
                dets,
                reds,
                counts,
                tiers,
            });
        }

        let photo_metas_ref = &photo_metas;
        let photo_burst_limit_ref = &photo_burst_limit;
        let det_metas_ref = &det_metas;
        let red_metas_ref = &red_metas;
        let fused_count_metas_ref = &fused_count_metas;
        let fused_tier_metas_ref = &fused_tier_metas;
        let fused_scene_metas_ref = &fused_scene_metas;
        let have_prior_blocks_ref = &have_prior_blocks;
        let prev_band_any_red_ref = &prev_band_any_red;
        let det_earlier_band_max_ref = &det_earlier_band_max;
        let red_earlier_band_any_red_ref = &red_earlier_band_any_red;
        let prev_det_band_any_ref = &prev_det_band_any;
        let prev_red_band_any_ref = &prev_red_band_any;

        let results = self.bands.run(jobs, |mut job| {
            let band = job.band;
            let first = band * band_pixels;
            let len = job.now_code.len();
            let first_row = band * crate::bands::BAND_ROWS;
            let rows = len / width;
            let sub_rows = if width.is_multiple_of(64) && crate::bands::BAND_ROWS == 16 {
                4
            } else {
                rows
            };
            let prev_code_band = prev_code_all.map(|prev| &prev[first..][..len]);
            let mut band_same_code = prev_code_band.is_some();
            let mut photo_any_red = [false; 8];
            let mut photo_same_lum = [false; 8];
            for (pi, m) in photo_metas_ref.iter().enumerate() {
                photo_same_lum[pi] = m.prev_lum.is_some();
            }
            let mut photo_changed: [Option<Bounds>; 8] = [None; 8];
            let mut photo_changed_exceeded = [false; 8];
            for (_, _, block_row) in &mut job.photos {
                block_row.fill((u32::MAX, 0));
            }
            let mut det_any = vec![false; num_dets];
            let mut det_gradual = vec![false; num_dets];
            let mut det_counts = vec![[0_usize; 2]; num_dets];
            let mut det_counted_inline = [false; 32];
            let mut red_detected = [red::Detected::default(); 16];
            let mut earlier_scratch: Vec<&[u32]> = Vec::new();
            let mut red_earlier_scratch: Vec<RedPlanes<'_, [u8; 3]>> = Vec::new();
            let mut changed_mask_inline = [0_u64; 512];
            let mut changed_mask_heap = Vec::new();
            let band_blocks = len.div_ceil(64);
            let can_inline_tr_masks = plain.is_some() && band_blocks <= 512;
            let mut plain_tr_masks = [[0_u64; 512]; 2];
            let mut plain_tr_mask_ids: Option<[usize; 2]> = None;
            let _ = have_prior_blocks_ref;

            let mut row_off = 0_usize;
            while row_off < rows {
                let strip_rows = sub_rows.min(rows - row_off);
                let off = row_off * width;
                let slen = strip_rows * width;
                let sfirst = first + off;
                let blk_off = off / 64;
                let sblocks = slen.div_ceil(64);
                let s_now_code = &mut job.now_code[off..off + slen];
                let s_prev_code = prev_code_band.map(|prev| &prev[off..off + slen]);

                crate::conversion::rgb_band_into_8(frame, first_row + row_off, s_now_code);

                let mut has_changed_mask = false;
                let s_same_code = if let Some(prev_c) = s_prev_code {
                    if !job.reds.is_empty() || width.is_multiple_of(64) {
                        let masks: &mut [u64] = if sblocks <= changed_mask_inline.len() {
                            &mut changed_mask_inline[..sblocks]
                        } else {
                            changed_mask_heap.resize(sblocks, 0);
                            &mut changed_mask_heap
                        };
                        let mut any_diff = 0_u64;
                        for ((dst, shown), seen) in masks
                            .iter_mut()
                            .zip(prev_c.chunks(64))
                            .zip(s_now_code.chunks(64))
                        {
                            let mut flags = [0_u8; 64];
                            for ((flag, x), y) in flags.iter_mut().zip(shown).zip(seen) {
                                #[expect(
                                    clippy::needless_bitwise_bool,
                                    reason = "branch-free channel comparison enables auto-vectorization"
                                )]
                                let diff = (x[0] != y[0]) | (x[1] != y[1]) | (x[2] != y[2]);
                                *flag = u8::from(diff);
                            }
                            let mask = crate::flash::detection::pack_flags_64(&flags, seen.len());
                            any_diff |= mask;
                            *dst = mask;
                        }
                        has_changed_mask = true;
                        any_diff == 0
                    } else {
                        same(prev_c.as_flattened(), s_now_code.as_flattened())
                    }
                } else {
                    false
                };
                band_same_code &= s_same_code;
                let changed_mask_opt: Option<&[u64]> = if has_changed_mask {
                    Some(if sblocks <= changed_mask_inline.len() {
                        &changed_mask_inline[..sblocks]
                    } else {
                        changed_mask_heap.as_slice()
                    })
                } else {
                    None
                };

                let mut strip_photo_max = [0_u32; 4];
                let mut strip_photo_red = [false; 4];
                let mut strip_photo_same_lum = [false; 4];
                for (pi, (now_lum_full, now_red_full, block_row)) in
                    job.photos.iter_mut().enumerate()
                {
                    let meta = &photo_metas_ref[pi];
                    let now_lum = &mut now_lum_full[off..off + slen];
                    let now_red = &mut now_red_full[off..off + slen];
                    let prev_lum_strip = meta.prev_lum.map(|pl| &pl[sfirst..][..slen]);
                    let prev_red_strip = meta.prev_red.map(|pr| &pr[sfirst..][..slen]);
                    let (s_max, s_any_red, s_same_lum) = if s_same_code
                        && let (Some(pl), Some(pr)) = (prev_lum_strip, prev_red_strip)
                    {
                        now_red.copy_from_slice(pr);
                        let mut smax = 0_u32;
                        for (lum_row, pl_row) in
                            now_lum.chunks_exact_mut(width).zip(pl.chunks_exact(width))
                        {
                            for ((slot, lum_chunk), pl_chunk) in block_row
                                .iter_mut()
                                .zip(lum_row.chunks_mut(crate::bands::BAND_ROWS))
                                .zip(pl_row.chunks(crate::bands::BAND_ROWS))
                            {
                                let mut blo = slot.0;
                                let mut bhi = slot.1;
                                for (dst, &l) in lum_chunk.iter_mut().zip(pl_chunk) {
                                    *dst = l;
                                    blo = blo.min(l);
                                    bhi = bhi.max(l);
                                }
                                smax = smax.max(bhi);
                                *slot = (blo, bhi);
                            }
                        }
                        let sred =
                            prev_band_any_red_ref[pi][band] && now_red.iter().any(|&flag| flag);
                        (smax, sred, true)
                    } else {
                        meta.photometer
                            .measure_strip_own_8_with_blocks(
                                s_now_code,
                                now_lum,
                                now_red,
                                width,
                                block_row,
                                prev_lum_strip,
                                prev_red_strip,
                                changed_mask_opt,
                            )
                            .expect("has_fast_own_8 guarantees fast path")
                    };
                    if pi < 4 {
                        strip_photo_max[pi] = s_max;
                        strip_photo_red[pi] = s_any_red;
                        strip_photo_same_lum[pi] = s_same_lum;
                    }
                    photo_any_red[pi] |= s_any_red;
                    photo_same_lum[pi] &= s_same_lum;
                    if !s_same_code
                        && !photo_changed_exceeded[pi]
                        && let Some((limit, region_pixels)) = photo_burst_limit_ref[pi]
                        && let Some(prev_c) = s_prev_code
                        && let Some(b) = changed_bounds(
                            width,
                            first_row + row_off,
                            prev_c,
                            s_now_code,
                            meta.table_256,
                            |cand| {
                                let merged = photo_changed[pi].map_or(cand, |p| p.union(cand));
                                let area = u64::from(merged.right - merged.left)
                                    * u64::from(merged.bottom - merged.top);
                                limit.is_exceeded(area, region_pixels)
                            },
                        )
                    {
                        let merged = photo_changed[pi].map_or(b, |p| p.union(b));
                        let area = u64::from(merged.right - merged.left)
                            * u64::from(merged.bottom - merged.top);
                        photo_changed[pi] = Some(merged);
                        if limit.is_exceeded(area, region_pixels) {
                            photo_changed_exceeded[pi] = true;
                        }
                    }
                }

                // Run red detectors immediately while `s_prev_code`, `s_now_code` and `s_now_red`
                // are still hot in L1/L2 cache (before luminance detectors evict them).
                let paired = if !s_same_code && let Some(prev_c) = s_prev_code {
                    let mut candidates =
                        job.reds
                            .iter_mut()
                            .enumerate()
                            .filter_map(|(ri, (tr_full, stage))| {
                                let RedBandSlice::RedShare8 {
                                    hot,
                                    origins,
                                    cold,
                                    min_ratio,
                                } = stage
                                else {
                                    return None;
                                };
                                let meta = &red_metas_ref[ri];
                                let p_idx = meta.photometry;
                                let photo = &photo_metas_ref[p_idx];
                                photo.prev_red?;
                                let tr = &mut tr_full[off..off + slen];
                                if prev_red_band_any_ref[ri][band] {
                                    tr.fill(None);
                                }
                                let s_any_red = if p_idx < 4 {
                                    strip_photo_red[p_idx]
                                } else {
                                    photo_any_red[p_idx]
                                };
                                Some((
                                    ri,
                                    red::ShareBand {
                                        hot: &mut hot[off..off + slen],
                                        origins: &mut origins[off..off + slen],
                                        cold: &mut cold[off..off + slen],
                                        min_ratio: &mut min_ratio[off..off + slen],
                                        table: photo.table_256,
                                        flags: &job.photos[p_idx].1[off..off + slen],
                                        no_red_now: !s_any_red,
                                        photometer: photo.photometer,
                                        distance: meta.distance,
                                        transitions: tr,
                                    },
                                ))
                            });
                    if let (Some((a, mut first_band)), Some((b, mut second_band))) =
                        (candidates.next(), candidates.next())
                    {
                        let (any_a, any_b) = red::share_pair(
                            number,
                            prev_c,
                            s_now_code,
                            changed_mask_opt,
                            &mut first_band,
                            &mut second_band,
                        );
                        Some([(a, any_a), (b, any_b)])
                    } else {
                        None
                    }
                } else {
                    None
                };
                for (ri, (tr_full, state)) in job.reds.iter_mut().enumerate() {
                    let tr = &mut tr_full[off..off + slen];
                    if s_same_code {
                        if prev_red_band_any_ref[ri][band] {
                            tr.fill(None);
                        }
                        continue;
                    }
                    let rmeta = &red_metas_ref[ri];
                    let p_idx = rmeta.photometry;
                    let pmeta = &photo_metas_ref[p_idx];
                    let now_red_strip: &[bool] = &job.photos[p_idx].1[off..off + slen];
                    let strip_any_red_now = if p_idx < 4 {
                        strip_photo_red[p_idx]
                    } else {
                        photo_any_red[p_idx]
                    };
                    let now_planes = RedPlanes {
                        saturated_red: now_red_strip,
                        code_values: &*s_now_code,
                    };
                    let found = match state {
                        RedBandSlice::SingleChannel { legs, active } => {
                            if prev_red_band_any_ref[ri][band] {
                                tr.fill(None);
                            }
                            let any = if let (Some(prev_c), Some(prev_r)) = (
                                s_prev_code,
                                pmeta.prev_red.map(|pr| &pr[sfirst..][..slen]),
                            ) {
                                let no_red_either =
                                    !strip_any_red_now && !prev_band_any_red_ref[p_idx][band];
                                red::detect_single_channel(
                                    number,
                                    &mut legs[off..off + slen],
                                    &mut active[blk_off..blk_off + sblocks],
                                    RedPlanes {
                                        saturated_red: prev_r,
                                        code_values: prev_c,
                                    },
                                    now_planes,
                                    RedShares {
                                        photometer: pmeta.photometer,
                                        test: RedTest::Own,
                                    },
                                    Some(&pmeta.classes_8),
                                    no_red_either,
                                    rmeta.distance,
                                    changed_mask_opt,
                                    tr,
                                )
                            } else {
                                false
                            };
                            red::Detected {
                                any,
                                against_black: false,
                            }
                        }
                        RedBandSlice::RedShare8 {
                            hot,
                            origins,
                            cold,
                            min_ratio,
                        } => {
                            let already =
                                paired.and_then(|pair| pair.into_iter().find(|(id, _)| *id == ri));
                            if already.is_none() && prev_red_band_any_ref[ri][band] {
                                tr.fill(None);
                            }
                            let any = if let Some((_, any)) = already {
                                any
                            } else if let (Some(prev_c), Some(prev_r)) = (
                                s_prev_code,
                                pmeta.prev_red.map(|pr| &pr[sfirst..][..slen]),
                            ) {
                                red::detect_share_extrema_8_own(
                                    number,
                                    &mut hot[off..off + slen],
                                    &mut origins[off..off + slen],
                                    &mut cold[off..off + slen],
                                    &mut min_ratio[off..off + slen],
                                    RedPlanes {
                                        saturated_red: prev_r,
                                        code_values: prev_c,
                                    },
                                    now_planes,
                                    pmeta.table_256,
                                    !strip_any_red_now,
                                    pmeta.photometer,
                                    rmeta.distance,
                                    changed_mask_opt,
                                    tr,
                                )
                            } else {
                                false
                            };
                            red::Detected {
                                any,
                                against_black: false,
                            }
                        }
                        RedBandSlice::Sampled => {
                            if !strip_any_red_now && !red_earlier_band_any_red_ref[ri][band] {
                                if prev_red_band_any_ref[ri][band] {
                                    tr.fill(None);
                                }
                                red::Detected::default()
                            } else {
                                red_earlier_scratch.clear();
                                for ((f, red_plane), (_, code_plane)) in pmeta
                                    .earlier_red
                                    .iter()
                                    .rev()
                                    .zip(code_earlier_frames.iter().rev())
                                {
                                    if *f < rmeta.from {
                                        break;
                                    }
                                    red_earlier_scratch.push(RedPlanes {
                                        saturated_red: &red_plane[sfirst..][..slen],
                                        code_values: &code_plane[sfirst..][..slen],
                                    });
                                }
                                red::detect(
                                    now_planes,
                                    &red_earlier_scratch,
                                    pmeta.photometer,
                                    rmeta.distance,
                                    tr,
                                )
                            }
                        }
                    };
                    red_detected[ri].any |= found.any;
                    red_detected[ri].against_black |= found.against_black;
                }

                // Luminance detectors on this sub-strip while `now_lum` is still hot in L1/L2.
                let mut grouped = None;
                let mut strip_det_any = [false; 16];
                if let Some(ids @ [lim, all]) = turns {
                    let pi = det_metas_ref[lim].photometry;
                    let before =
                        &photo_metas_ref[pi].prev_lum.expect("paired history")[sfirst..][..slen];
                    let s_now_lum = &job.photos[pi].0[off..off + slen];
                    let older = joint.and_then(|(look, source)| {
                        let history = &photo_metas_ref[pi].earlier_lum;
                        let from = det_metas_ref[look[0]].from;
                        let start = history.partition_point(|(frame, _)| *frame < from);
                        let prior = &history[start..];
                        (source == all
                            && (1..=2).contains(&prior.len())
                            && prior.last().is_some_and(|(f, _)| *f == number - 1))
                        .then(|| (look, &prior[0].1[sfirst..][..slen]))
                    });
                    let s_split = &mut job.split.as_deref_mut().expect("split flags")
                        [blk_off..blk_off + sblocks];
                    let res = if let Some((look @ [trace, cut, wide], older)) = older {
                        grouped = Some(look);
                        det_counted_inline[trace] = true;
                        let [left, right, traced, limited, unlimited] = job
                            .dets
                            .get_disjoint_mut([lim, all, trace, cut, wide])
                            .expect("distinct detectors");
                        let buffers = [(lim, left), (all, right)].map(|(id, det)| TurningBand {
                            extrema: &mut det.0.as_deref_mut().expect("turning points")
                                [off..off + slen],
                            transitions: &mut det.1.as_deref_mut().expect("transitions")
                                [off..off + slen],
                            origins: &mut det.2.as_deref_mut().expect("origins")[off..off + slen],
                            clear: prev_det_band_any_ref[id][band],
                        });

                        let tr = &mut traced.1.as_deref_mut().expect("trace")[off..off + slen];
                        let ct = &mut limited.1.as_deref_mut().expect("cut")[off..off + slen];
                        let wt = &mut unlimited.1.as_deref_mut().expect("wide")[off..off + slen];
                        let to =
                            &mut traced.2.as_deref_mut().expect("trace origins")[off..off + slen];
                        let wo = &mut unlimited.2.as_deref_mut().expect("wide origins")
                            [off..off + slen];
                        if prev_det_band_any_ref[trace][band] {
                            tr.fill(None);
                        }
                        if prev_det_band_any_ref[cut][band] {
                            ct.fill(None);
                        }
                        if prev_det_band_any_ref[wide][band] {
                            wt.fill(None);
                        }
                        detect_turns(
                            buffers,
                            s_split,
                            init_turns,
                            before,
                            s_now_lum,
                            |pixel, prev, v, dir| {
                                const CHANGE: u32 =
                                    20 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
                                const CUTOFF: u32 =
                                    160 * crate::photometry::LUMINANCE_UNITS_PER_CD_M2;
                                let q = older[pixel];
                                let origin = if prev < v { prev.min(q) } else { prev.max(q) };
                                let delta = v.abs_diff(origin);
                                if delta < CHANGE {
                                    return;
                                }
                                wt[pixel] = Some(dir);
                                wo[pixel] = origin;
                                det_any[wide] = true;
                                if wide < 16 {
                                    strip_det_any[wide] = true;
                                }
                                let dark = v.min(origin);
                                if dark < CUTOFF {
                                    ct[pixel] = Some(dir);
                                    det_any[cut] = true;
                                    if cut < 16 {
                                        strip_det_any[cut] = true;
                                    }
                                } else if delta < dark.div_ceil(8) {
                                    return;
                                }
                                tr[pixel] = Some(dir);
                                to[pixel] = origin;
                                det_any[trace] = true;
                                if trace < 16 {
                                    strip_det_any[trace] = true;
                                }
                                det_counts[trace][dir.index()] += 1;
                            },
                        )
                    } else {
                        let [left, right] =
                            job.dets.get_disjoint_mut(ids).expect("two detectors");
                        let buffers = [(lim, left), (all, right)].map(|(id, det)| TurningBand {
                            extrema: &mut det.0.as_deref_mut().expect("turning points")
                                [off..off + slen],
                            transitions: &mut det.1.as_deref_mut().expect("transitions")
                                [off..off + slen],
                            origins: &mut det.2.as_deref_mut().expect("origins")[off..off + slen],
                            clear: prev_det_band_any_ref[id][band],
                        });
                        detect_turns(
                            buffers,
                            s_split,
                            init_turns,
                            before,
                            s_now_lum,
                            |_, _, _, _| {},
                        )
                    };
                    for (id, (any, gradual)) in ids.into_iter().zip(res) {
                        det_any[id] |= any;
                        det_gradual[id] |= gradual;
                        if id < 16 {
                            strip_det_any[id] = any;
                        }
                    }
                }
                for &di in &detection_order {
                    let dmeta = &det_metas_ref[di];
                    if let Some((ids @ [long, short], older)) = plain
                        && ids.contains(&di)
                    {
                        if di == long {
                            let pi = dmeta.photometry;
                            let before = &photo_metas_ref[pi].prev_lum.expect("prior luminance")
                                [sfirst..][..slen];
                            let [a, b] = job.dets.get_disjoint_mut(ids).expect("two detectors");
                            let tr_masks_opt = if can_inline_tr_masks {
                                plain_tr_mask_ids = Some(ids);
                                let [lm, sm] = &mut plain_tr_masks;
                                Some([
                                    &mut lm[blk_off..blk_off + sblocks],
                                    &mut sm[blk_off..blk_off + sblocks],
                                ])
                            } else {
                                None
                            };
                            let (event, gradual, recent) =
                                crate::flash::detection::detect_short_turns(
                                    &mut a.0.as_deref_mut().expect("extrema")[off..off + slen],
                                    [
                                        &mut a.1.as_deref_mut().expect("long")[off..off + slen],
                                        &mut b.1.as_deref_mut().expect("short")[off..off + slen],
                                    ],
                                    ids.map(|id| prev_det_band_any_ref[id][band]),
                                    &older[sfirst..][..slen],
                                    before,
                                    &job.photos[pi].0[off..off + slen],
                                    changed_mask_opt,
                                    tr_masks_opt,
                                );
                            det_any[long] |= event;
                            det_gradual[long] |= gradual;
                            det_any[short] |= recent;
                            if long < 16 {
                                strip_det_any[long] = event;
                            }
                            if short < 16 {
                                strip_det_any[short] = recent;
                            }
                        }
                        continue;
                    }
                    if turns.is_some_and(|ids| ids.contains(&di))
                        || grouped.is_some_and(|ids: [usize; 3]| ids.contains(&di))
                    {
                        continue;
                    }
                    let p_idx = dmeta.photometry;
                    let s_same_lum = if p_idx < 4 {
                        strip_photo_same_lum[p_idx]
                    } else {
                        photo_same_lum[p_idx]
                    };
                    let s_max_now = if p_idx < 4 {
                        strip_photo_max[p_idx]
                    } else {
                        u32::MAX
                    };
                    if s_same_lum {
                        if prev_det_band_any_ref[di][band]
                            && let Some(tr) = job.dets[di].1.as_deref_mut()
                        {
                            tr[off..off + slen].fill(None);
                        }
                        continue;
                    }
                    let now_lum: &[u32] = &job.photos[p_idx].0[off..off + slen];
                    if dmeta.transition_kind == LuminanceTransition::AdjacentExtrema {
                        let prev_lum_strip = photo_metas_ref[p_idx]
                            .prev_lum
                            .map(|pl| &pl[sfirst..][..slen]);
                        let (ext, tr, org) = &mut job.dets[di];
                        let tr_slice = &mut tr.as_deref_mut().expect("transitions present")
                            [off..off + slen];
                        let (any, any_gradual) = detect_extrema_band_sparse(
                            &mut ext.as_deref_mut().expect("extrema present")[off..off + slen],
                            tr_slice,
                            org.as_deref_mut().map(|o| &mut o[off..off + slen]),
                            prev_lum_strip,
                            now_lum,
                            dmeta.critical,
                            prev_det_band_any_ref[di][band],
                        );
                        det_any[di] |= any;
                        det_gradual[di] |= any_gradual;
                        if di < 16 {
                            strip_det_any[di] = any;
                        }
                        continue;
                    }
                    let earlier = &photo_metas_ref[p_idx].earlier_lum;
                    let start = earlier.partition_point(|(frame, _)| *frame < dmeta.from);
                    let history = &earlier[start..];
                    if (1..=2).contains(&history.len())
                        && history.last().is_some_and(|(f, _)| *f == number - 1)
                    {
                        let before = &history[history.len() - 1].1[sfirst..][..slen];
                        let older = &history[0].1[sfirst..][..slen];
                        if let Some((ids @ [trace, cut, all], source)) = joint
                            && ids.contains(&di)
                        {
                            fn sub_slice<'b>(
                                d: &'b mut DetectionBand<'_>,
                                off: usize,
                                slen: usize,
                            ) -> DetectionBand<'b> {
                                (
                                    d.0.as_deref_mut().map(|s| &mut s[off..off + slen]),
                                    d.1.as_deref_mut().map(|s| &mut s[off..off + slen]),
                                    d.2.as_deref_mut().map(|s| &mut s[off..off + slen]),
                                )
                            }
                            grouped = Some(ids);
                            det_counted_inline[trace] = true;
                            let [tr_d, cut_d, all_d, src_d] = job
                                .dets
                                .get_disjoint_mut([trace, cut, all, source])
                                .expect("distinct detectors");
                            let mut s0 = sub_slice(tr_d, off, slen);
                            let mut s1 = sub_slice(cut_d, off, slen);
                            let mut s2 = sub_slice(all_d, off, slen);
                            let mut s3 = sub_slice(src_d, off, slen);
                            let prev = ids.map(|id| prev_det_band_any_ref[id][band]);
                            let (counts, any_cut, any_all) = shared_lookback(
                                now_lum,
                                before,
                                older,
                                [&mut s0, &mut s1, &mut s2, &mut s3],
                                prev,
                            );
                            let any_trace = counts != [0, 0];
                            det_any[trace] |= any_trace;
                            det_counts[trace][0] += counts[0];
                            det_counts[trace][1] += counts[1];
                            det_any[cut] |= any_cut;
                            det_any[all] |= any_all;
                            if trace < 16 {
                                strip_det_any[trace] = any_trace;
                            }
                            if cut < 16 {
                                strip_det_any[cut] = any_cut;
                            }
                            if all < 16 {
                                strip_det_any[all] = any_all;
                            }
                            continue;
                        }
                        if let Some(source) = absolute_sources[di]
                            && let Some((change, max_dark)) =
                                crate::flash::detection::FastCritical::new(dmeta.critical)
                                    .absolute_only()
                        {
                            let [ext, dest] = job
                                .dets
                                .get_disjoint_mut([source, di])
                                .expect("distinct detectors");
                            let tr =
                                &mut dest.1.as_deref_mut().expect("transitions")[off..off + slen];
                            if prev_det_band_any_ref[di][band] {
                                tr.fill(None);
                            }
                            let events = &ext.1.as_deref().expect("source")[off..off + slen];
                            let mut any = false;
                            for (block, chunk) in events.chunks(64).enumerate() {
                                let mut mask = crate::flash::detection::transitions_mask(chunk);
                                while mask != 0 {
                                    let k = mask.trailing_zeros() as usize;
                                    mask &= mask - 1;
                                    let pixel = block * 64 + k;
                                    let v = now_lum[pixel];
                                    let p = before[pixel];
                                    let q = older[pixel];
                                    let origin = if p < v { p.min(q) } else { p.max(q) };
                                    if v.abs_diff(origin) >= change && v.min(origin) <= max_dark {
                                        any = true;
                                        tr[pixel] = chunk[k];
                                    }
                                }
                            }
                            det_any[di] |= any;
                            if di < 16 {
                                strip_det_any[di] = any;
                            }
                            continue;
                        }
                    }
                    // WithinLookback: reuse peer band in L1 if strip max stays in agreement range.
                    if let Some((peer_idx, cutoff, peer_crit)) = dmeta.peer
                        && det_metas_ref[peer_idx].active
                    {
                        let lookback_band_max = s_max_now.max(det_earlier_band_max_ref[di][band]);
                        if !peer_crit.can_disagree_within(
                            dmeta.critical,
                            Some(cutoff),
                            lookback_band_max,
                        ) {
                            let peer_any = if peer_idx < 16 {
                                strip_det_any[peer_idx]
                            } else {
                                det_any[peer_idx]
                            };
                            let (left, right) = job.dets.split_at_mut(di);
                            let dst_tr = &mut right[0]
                                .1
                                .as_deref_mut()
                                .expect("dst tr present")[off..off + slen];
                            if peer_any {
                                let peer_tr = &left[peer_idx]
                                    .1
                                    .as_deref()
                                    .expect("peer tr present")[off..off + slen];
                                dst_tr.copy_from_slice(peer_tr);
                                if let Some(dst_org_full) = right[0].2.as_deref_mut() {
                                    let dst_org = &mut dst_org_full[off..off + slen];
                                    let peer_org = &left[peer_idx]
                                        .2
                                        .as_deref()
                                        .expect("peer org present")[off..off + slen];
                                    for ((tr, dst), &src) in
                                        peer_tr.iter().zip(dst_org.iter_mut()).zip(peer_org)
                                    {
                                        if tr.is_some() {
                                            *dst = src;
                                        }
                                    }
                                }
                            } else if prev_det_band_any_ref[di][band] {
                                dst_tr.fill(None);
                            }
                            det_any[di] |= peer_any;
                            if di < 16 {
                                strip_det_any[di] = peer_any;
                            }
                            continue;
                        }
                    }
                    earlier_scratch.clear();
                    for (f, plane) in photo_metas_ref[p_idx].earlier_lum.iter().rev() {
                        if *f < dmeta.from {
                            break;
                        }
                        earlier_scratch.push(&plane[sfirst..][..slen]);
                    }
                    let (_, tr, org) = &mut job.dets[di];
                    let tr_slice =
                        &mut tr.as_deref_mut().expect("transitions present")[off..off + slen];
                    let any = if let Some(org_full) = org.as_deref_mut() {
                        detect_with_sparse_origins(
                            now_lum,
                            &earlier_scratch,
                            dmeta.critical,
                            tr_slice,
                            &mut org_full[off..off + slen],
                        )
                    } else {
                        detect(now_lum, &earlier_scratch, dmeta.critical, tr_slice)
                    };
                    det_any[di] |= any;
                    if di < 16 {
                        strip_det_any[di] = any;
                    }
                }

                row_off += strip_rows;
            }

            let same_code = band_same_code;
            let mut photo_stats = Vec::with_capacity(num_photos);
            for (pi, (now_lum, _, block_row)) in job.photos.iter().enumerate() {
                let meta = &photo_metas_ref[pi];
                let mut minimum = u32::MAX;
                let mut maximum = 0_u32;
                for &(blo, bhi) in block_row.iter() {
                    minimum = minimum.min(blo);
                    maximum = maximum.max(bhi);
                }
                let minima: Vec<u32> = meta
                    .cutoffs
                    .iter()
                    .map(|&cutoff| {
                        if minimum >= cutoff {
                            minimum
                        } else if maximum < cutoff {
                            u32::MAX
                        } else {
                            let mut best = u32::MAX;
                            for (bx, &(blo, bhi)) in block_row.iter().enumerate() {
                                if bhi < cutoff {
                                    continue;
                                }
                                if blo >= cutoff {
                                    best = best.min(blo);
                                    continue;
                                }
                                let c0 = bx * crate::bands::BAND_ROWS;
                                let c1 = (c0 + crate::bands::BAND_ROWS).min(width);
                                for row in now_lum.chunks_exact(width) {
                                    for &l in &row[c0..c1] {
                                        if l >= cutoff {
                                            best = best.min(l);
                                        }
                                    }
                                }
                            }
                            best
                        }
                    })
                    .collect();
                photo_stats.push((
                    minimum,
                    maximum,
                    photo_any_red[pi],
                    photo_same_lum[pi],
                    minima,
                    photo_changed[pi],
                ));
            }
            for (di, dmeta) in det_metas_ref.iter().enumerate() {
                if det_any[di] && dmeta.needs_counts && !det_counted_inline[di] {
                    det_counts[di] =
                        count_directions(job.dets[di].1.as_deref().expect("transitions"));
                }
            }
            let mut red_out = Vec::with_capacity(num_reds);
            for (ri, (tr, _)) in job.reds.iter().enumerate() {
                let found = red_detected[ri];
                let red_count = if found.any && red_metas_ref[ri].needs_count {
                    count_directions(tr)
                } else {
                    [0; 2]
                };
                red_out.push((found, red_count));
            }

            let mut count_recorded = Vec::with_capacity(fused_count_metas_ref.len());
            for (fc_idx, ring) in job.counts.iter_mut().enumerate() {
                let cmeta = &fused_count_metas_ref[fc_idx];
                let (has_tr, tr_slice, tr_masks): (bool, &[Option<Direction>], Option<&[u64]>) =
                    match cmeta.detection {
                        Detection::Luminance(di) => {
                            let masks = plain_tr_mask_ids.and_then(|[long_id, short_id]| {
                                if di == long_id {
                                    Some(&plain_tr_masks[0][..band_blocks])
                                } else if di == short_id {
                                    Some(&plain_tr_masks[1][..band_blocks])
                                } else {
                                    None
                                }
                            });
                            (
                                det_any[di],
                                job.dets[di].1.as_deref().expect("active det transitions"),
                                masks,
                            )
                        }
                        Detection::Red(ri) => (red_out[ri].0.any, job.reds[ri].0, None),
                    };
                if has_tr {
                    count_recorded.push(Some(ring.record(tr_slice, tr_masks, cmeta.plan)));
                } else {
                    count_recorded.push(None);
                }
            }

            for (ft_idx, (t_before, t_strong, t_after)) in job.tiers.iter_mut().enumerate() {
                let tmeta = &fused_tier_metas_ref[ft_idx];
                if !det_any[tmeta.det_idx] {
                    continue;
                }
                let tr_slice = job.dets[tmeta.det_idx].1.as_deref().expect("det tr");
                let org_slice = job.dets[tmeta.det_idx].2.as_deref().expect("det org");
                let lum_slice: &[u32] = job.photos[tmeta.photometry_idx].0;
                let (place0, uniform) = job.counts[tmeta.fused_count_pos].place0_and_uniform();
                RunStrengths::record_band(
                    tmeta.limit,
                    t_before,
                    t_strong,
                    t_after,
                    tr_slice,
                    org_slice,
                    lum_slice,
                    place0,
                    uniform,
                    number,
                );
            }

            let mut scene_counts = Vec::with_capacity(fused_scene_metas_ref.len());
            for smeta in fused_scene_metas_ref {
                if det_any[smeta.det_idx] {
                    let tr_slice = job.dets[smeta.det_idx].1.as_deref().expect("det tr");
                    let org_slice = job.dets[smeta.det_idx].2.as_deref().expect("det org");
                    let lum_slice: &[u32] = job.photos[smeta.photometry_idx].0;
                    scene_counts.push(SceneChanges::count_band(
                        smeta.strength,
                        tr_slice,
                        org_slice,
                        lum_slice,
                    ));
                } else {
                    scene_counts.push((0, 0));
                }
            }

            FusedBandOut {
                band,
                same_code,
                photo_stats,
                det_any,
                det_gradual,
                det_counts,
                red_out,
                count_recorded,
                scene_counts,
            }
        });

        let FrameTotals {
            all_same_code,
            photo_min,
            photo_max,
            photo_any_red,
            photo_same_lum,
            mut photo_min_ge,
            mut photo_band_max,
            mut photo_band_red,
            photo_changed_bounds,
            mut det_band_any,
            mut det_band_gradual,
            det_total_counts,
            mut red_band_any,
            red_total_counts,
            red_against_black,
            fused_count_records,
            fused_scene_totals,
        } = FrameTotals::collect(
            results,
            &photo_metas,
            prev_code_all.is_some(),
            num_dets,
            num_reds,
            num_fused_counts,
            fused_scene_metas.len(),
        );
        drop(photo_metas);

        self.same_code_values_as_before = all_same_code;
        for (pi, stage) in self.photometries.iter_mut().enumerate() {
            for (tracker, &minimum) in stage.cutoffs.iter_mut().zip(&photo_min_ge[pi]) {
                tracker.frame_min_at_or_above = (minimum != u32::MAX).then_some(minimum);
                update_cutoff_min(tracker, minimum);
            }
            stage.frame_min_luminance = photo_min[pi];
            stage.frame_max_luminance = photo_max[pi];
            stage.video_max_luminance = stage.video_max_luminance.max(photo_max[pi]);
            stage.same_luminance_as_before = photo_same_lum[pi];
            stage.fused_changed_bounds = photo_burst_limit[pi].map(|(limit, region_pixels)| {
                (number, limit, region_pixels, photo_changed_bounds[pi])
            });
            stage.summaries.push(FrameSummary {
                number,
                max_luminance: photo_max[pi],
                any_red_own: photo_any_red[pi],
                any_red_bt709: false,
                cutoff_min: core::mem::take(&mut photo_min_ge[pi]),
                band_max: core::mem::take(&mut photo_band_max[pi]),
                band_any_red_own: core::mem::take(&mut photo_band_red[pi]),
            });
            stage.note_levels();
        }
        for (di, stage) in self.detections.iter_mut().enumerate() {
            if !was_standing_in[di] {
                stage.any_transition = det_band_any[di].contains(&true);
                stage.band_any = core::mem::take(&mut det_band_any[di]);
                if stage.luminance_transition == LuminanceTransition::AdjacentExtrema {
                    stage.any_gradual = Some(det_band_gradual[di].contains(&true));
                    stage.band_gradual = core::mem::take(&mut det_band_gradual[di]);
                } else {
                    stage.any_gradual = None;
                    stage.band_gradual.clear();
                }
                stage.dir_counts = det_needs_counts[di].then_some(det_total_counts[di]);
            }
        }
        for (ri, stage) in self.red_detections.iter_mut().enumerate() {
            stage.any_transition = red_band_any[ri].contains(&true);
            stage.band_any = core::mem::take(&mut red_band_any[ri]);
            stage.transition_count = red_total_counts[ri].iter().sum();
            stage.dir_counts = red_needs_count[ri].then_some(red_total_counts[ri]);
            stage.against_black |= red_against_black[ri];
        }
        for (cmeta, records) in fused_count_metas.into_iter().zip(fused_count_records) {
            let stage = &mut self.countings[cmeta.counting_idx];
            if !records.is_empty() {
                stage.counter.finish_fused_record(cmeta.plan, records);
            }
            stage.fused_recorded_frame = Some(number);
        }
        for tmeta in fused_tier_metas {
            if let Some(tier) = self.rules[tmeta.rule_idx].tier.as_mut() {
                tier.fused_strength_frame = Some(number);
            }
        }
        for (smeta, (rising, falling)) in fused_scene_metas.into_iter().zip(fused_scene_totals) {
            if let Some(scene) = self.rules[smeta.rule_idx].scene.as_mut() {
                scene.fused_counts = Some((number, rising, falling));
            }
        }

        // If any detection stage just detached its stand-in on this frame's luminances
        // (happens at most once per video), evaluate that newly detached stage now.
        self.part_from_detection_stand_ins();
        for (index, &stood_in) in was_standing_in.iter().enumerate() {
            if stood_in && self.detections[index].stand_in.is_none() {
                self.detect_single_luminance_stage(index, number);
            }
        }
        true
    }

    fn detect_single_luminance_stage(&mut self, index: usize, number: FrameNumber) {
        let photometry_idx = self.detections[index].photometry;
        let photometry = &self.photometries[photometry_idx];
        if photometry.same_luminance_as_before {
            self.detections[index].frame_peer = None;
            self.detections[index].clear_transitions();
            return;
        }
        let from = oldest_frame_compared(&self.clock, self.detections[index].lookback);
        if self.detections[index].luminance_transition == LuminanceTransition::WithinLookback
            && let Some(peer) = self.detections[index].peer
        {
            let peer_critical = self.detections[peer.index].critical_difference;
            let (min_ge, max_lum) = photometry.lookback_bounds(peer.cutoff, from);
            if !peer_critical.can_disagree_within(
                self.detections[index].critical_difference,
                min_ge,
                max_lum,
            ) {
                self.detections[index].frame_peer = Some(peer.index);
                return;
            }
        }
        let stage = &mut self.detections[index];
        stage.frame_peer = None;
        let luminance = &photometry.luminance;
        let now = luminance.now();
        if stage.luminance_transition == LuminanceTransition::AdjacentExtrema {
            let before = luminance.since(number - 1).next();
            stage.detect_extrema(before, now, &self.bands);
            return;
        }
        let earlier: Vec<&[u32]> = luminance.since(from).collect();
        let earlier_band = |first: usize, pixels: usize| -> Vec<&[u32]> {
            earlier
                .iter()
                .map(|plane| &plane[first..][..pixels])
                .collect()
        };
        let critical = stage.critical_difference;
        stage.transitions.resize(now.len(), None);
        let any_of_band = if stage.measures_origins {
            stage.origins.resize(now.len(), 0);
            self.bands.map_two(
                &mut stage.transitions,
                &mut stage.origins,
                |first, transitions, origins| {
                    let pixels = transitions.len();
                    detect_with_sparse_origins(
                        &now[first..][..pixels],
                        &earlier_band(first, pixels),
                        critical,
                        transitions,
                        origins,
                    )
                },
            )
        } else {
            self.bands
                .map(&mut stage.transitions, |first, transitions| {
                    let pixels = transitions.len();
                    detect(
                        &now[first..][..pixels],
                        &earlier_band(first, pixels),
                        critical,
                        transitions,
                    )
                })
        };
        stage.any_transition = any_of_band.contains(&true);
        stage.band_any = any_of_band;
        stage.dir_counts = None;
    }

    /// Finds the luminance and the red transitions of the newest frame.
    pub(super) fn detect_transitions(&mut self, number: FrameNumber) {
        self.part_from_detection_stand_ins();
        // The fused pass keeps a single copy of pixels whose turning points still agree.
        for index in 0..self.detections.len() {
            if !self.detections[index].different.is_empty()
                && let Some(peer) = self.detections[index].peer
            {
                let (left, right) = self.detections.split_at_mut(index);
                let dst = &mut right[0];
                let stride = (self.bands.width() * crate::bands::BAND_ROWS).div_ceil(64);
                for ((a, b), mask) in self
                    .bands
                    .of_mut(&mut dst.extrema)
                    .zip(self.bands.of(&left[peer.index].extrema))
                    .zip(dst.different.chunks(stride))
                {
                    restore_turns(a, b, mask);
                }
                dst.different.clear();
            }
        }
        for index in 0..self.detections.len() {
            if self.detections[index].stand_in.is_none() {
                self.detect_single_luminance_stage(index, number);
            }
        }
        self.detect_red_transitions(number);
    }

    fn detect_red_transitions(&mut self, number: FrameNumber) {
        let (red_detections, photometries) = (&mut self.red_detections, &self.photometries);
        let same_code_values = self.same_code_values_as_before;
        let ever_non_grey = self.ever_non_grey;
        match &self.code_values {
            CodeValueHistory::Eight(history) => {
                detect_red(
                    red_detections,
                    photometries,
                    history,
                    &self.clock,
                    &self.bands,
                    number,
                    same_code_values,
                    ever_non_grey,
                );
            }
            CodeValueHistory::Wide(history) => {
                detect_red(
                    red_detections,
                    photometries,
                    history,
                    &self.clock,
                    &self.bands,
                    number,
                    same_code_values,
                    ever_non_grey,
                );
            }
        }
    }
}

/// The index of the detection stage currently producing transitions for
/// `index`: its stand-in or per-frame peer while it has one, else `index`.
pub(super) fn detection_for(detections: &[DetectionStage], index: usize) -> usize {
    let stage = &detections[index];
    stage
        .stand_in
        .map(|stand_in| stand_in.index)
        .or(stage.frame_peer)
        .unwrap_or(index)
}

/// Finds the red transitions of the newest frame for every stage of `red_detections`.
#[expect(
    clippy::too_many_arguments,
    reason = "stages, histories, clock, threads and frame-level shortcut flags"
)]
#[expect(
    clippy::too_many_lines,
    reason = "per red stage, the shortcuts for repeated, grey and red-free frames precede the band pass and share its earlier planes and lookback"
)]
fn detect_red<C: CodeValues>(
    red_detections: &mut [RedDetectionStage],
    photometries: &[PhotometryStage],
    code_values: &History<C>,
    clock: &Clock,
    bands: &Bands,
    number: FrameNumber,
    same_code_values: bool,
    ever_non_grey: bool,
) {
    for stage in red_detections.iter_mut() {
        stage.band_any.clear();
        stage.transition_count = 0;
        stage.dir_counts = None;
        if same_code_values {
            if stage.any_transition {
                stage.transitions.fill(None);
                stage.any_transition = false;
            }
            continue;
        }
        let from = oldest_frame_compared(clock, stage.lookback);
        let photometry = &photometries[stage.photometry];
        let test = stage.test;
        let flags = match test {
            RedTest::Own => &photometry.saturated_red,
            RedTest::Bt709 => photometry
                .saturated_red_in_bt709
                .as_ref()
                .expect("a stage that goes by BT.709 primaries has that flag"),
        };
        let earlier: Vec<RedPlanes<'_, C>> = flags
            .since(from)
            .zip(code_values.since(from))
            .map(|(saturated_red, code_values)| RedPlanes {
                saturated_red,
                code_values,
            })
            .collect();
        let now = RedPlanes {
            saturated_red: flags.now(),
            code_values: code_values.now(),
        };
        let (photometer, distance) = (&photometry.photometer, stage.distance);
        if !ever_non_grey {
            if stage.any_transition {
                stage.transitions.fill(None);
                stage.any_transition = false;
            }
            if let Some(GradualRed::RedShare { last_dark, .. }) = &mut stage.gradual
                && let Some(before) = earlier.first()
                && photometry.frame_min_luminance == 0
                && photometer.table()[0] == 0
            {
                record_grey_red_share(
                    number,
                    before.code_values,
                    now.code_values,
                    photometer.table(),
                    last_dark,
                    bands,
                );
            }
            continue;
        }
        stage.transitions.resize(now.saturated_red.len(), None);
        if let Some(gradual) = &mut stage.gradual {
            let shares = RedShares { photometer, test };
            if stage.any_transition {
                stage.transitions.fill(None);
                stage.any_transition = false;
            }
            if let Some(before) = earlier.first() {
                let no_red_now = !photometry.now_any_red(test);
                let no_red_either = !photometry.any_red_since(test, number - 1);
                stage.any_transition = detect_gradual_red(
                    number,
                    gradual,
                    &mut stage.single_channel_active,
                    *before,
                    now,
                    shares,
                    no_red_now,
                    no_red_either,
                    distance,
                    &mut stage.transitions,
                    bands,
                );
                if stage.any_transition {
                    stage.transition_count = bands
                        .run(bands.of(&stage.transitions).collect(), |band| {
                            band.iter().filter(|t| t.is_some()).count()
                        })
                        .into_iter()
                        .sum();
                }
            }
            continue;
        }
        if !photometry.any_red_since(test, from) {
            if stage.any_transition {
                stage.transitions.fill(None);
                stage.any_transition = false;
            }
            continue;
        }
        let detected = bands.map(&mut stage.transitions, |first, transitions| {
            let pixels = transitions.len();
            let earlier: Vec<RedPlanes<'_, C>> = earlier
                .iter()
                .map(|planes| planes.band(first, pixels))
                .collect();
            red::detect(
                now.band(first, pixels),
                &earlier,
                photometer,
                distance,
                transitions,
            )
        });
        stage.any_transition = detected.iter().any(|of_band| of_band.any);
        if stage.any_transition {
            stage.transition_count = bands
                .run(bands.of(&stage.transitions).collect(), |band| {
                    band.iter().filter(|t| t.is_some()).count()
                })
                .into_iter()
                .sum();
        }
        stage.against_black |= detected.iter().any(|of_band| of_band.against_black);
    }
}

/// Records darkness breaks on a greyscale frame for lazy `ShareExtrema` state.
fn record_grey_red_share<C: CodeValues>(
    number: FrameNumber,
    before: &[C],
    now: &[C],
    table: &[u32],
    last_dark: &mut Vec<FrameNumber>,
    bands: &Bands,
) {
    let need_record = if last_dark.is_empty() {
        let jobs = bands.of(before).zip(bands.of(now)).collect();
        let found_dark = bands
            .run(jobs, |(b, n)| red::any_changed_to_dark(b, n, table))
            .contains(&true);
        if found_dark {
            last_dark.resize(now.len(), 0);
        }
        found_dark
    } else {
        true
    };
    if need_record {
        bands.map(last_dark, |first, dark_band| {
            let pixels = dark_band.len();
            red::record_grey_darkness(
                number,
                &before[first..][..pixels],
                &now[first..][..pixels],
                table,
                dark_band,
            );
        });
    }
}

/// Advances one gradual red stage across bands on a frame after non-grey pixels appeared.
#[expect(
    clippy::too_many_arguments,
    reason = "frame number, gradual state, before/now planes, red shares, distance, output and bands"
)]
fn detect_gradual_red<C: CodeValues>(
    number: FrameNumber,
    gradual: &mut GradualRed,
    single_channel_active: &mut Vec<Vec<u64>>,
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    shares: RedShares<'_>,
    no_red_now: bool,
    no_red_either: bool,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
    bands: &Bands,
) -> bool {
    let found = match gradual {
        GradualRed::SingleChannel(legs) => {
            if legs.is_empty() {
                legs.resize(now.code_values.len(), red::ChannelLeg::default());
                *single_channel_active = bands
                    .of(now.code_values)
                    .map(|band| vec![0_u64; band.len().div_ceil(64)])
                    .collect();
            }
            let classes_8 = red::light_classes_8(shares.photometer.table());
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            let jobs = bands
                .of_mut(legs)
                .zip(single_channel_active.iter_mut())
                .zip(bands.of_mut(transitions))
                .enumerate()
                .collect();
            bands.run(jobs, |(band, ((legs, active), transitions))| {
                let first = band * band_pixels;
                let pixels = legs.len();
                red::detect_single_channel(
                    number,
                    legs,
                    active,
                    before.band(first, pixels),
                    now.band(first, pixels),
                    shares,
                    classes_8.as_ref(),
                    no_red_either,
                    distance,
                    None,
                    transitions,
                )
            })
        }
        GradualRed::RedShare { states, last_dark } => detect_red_share(
            number,
            states,
            last_dark,
            before,
            now,
            shares,
            no_red_now,
            distance,
            transitions,
            bands,
        ),
    };
    found.contains(&true)
}

#[expect(
    clippy::too_many_arguments,
    reason = "frame number, share state, darkness history, before/now planes, shares, distance, output and bands"
)]
fn detect_red_share<C: CodeValues>(
    number: FrameNumber,
    states: &mut red::ShareStates,
    last_dark: &mut Vec<FrameNumber>,
    before: RedPlanes<'_, C>,
    now: RedPlanes<'_, C>,
    shares: RedShares<'_>,
    no_red_now: bool,
    distance: ChromaticityDistance,
    transitions: &mut [Option<Direction>],
    bands: &Bands,
) -> Vec<bool> {
    if states.is_empty() {
        let use_eight_own = shares.test == RedTest::Own
            && C::as_bytes(now.code_values).is_some()
            && shares.photometer.table().len() == 256;
        if use_eight_own {
            states.init_eight_own(now.code_values.len(), last_dark);
        } else {
            states.init_general(now.code_values.len(), last_dark);
        }
        *last_dark = Vec::new();
    }
    match states {
        red::ShareStates::Empty => Vec::new(),
        red::ShareStates::EightOwn {
            hot,
            origins,
            cold,
            min_ratio,
        } => {
            let before_8 =
                C::as_bytes(before.code_values).expect("8-bit state matches 8-bit code values");
            let now_8 =
                C::as_bytes(now.code_values).expect("8-bit state matches 8-bit code values");
            let table: &[u32; 256] = shares
                .photometer
                .table()
                .try_into()
                .expect("8-bit table has 256 entries");
            let before_planes = RedPlanes {
                saturated_red: before.saturated_red,
                code_values: before_8,
            };
            let now_planes = RedPlanes {
                saturated_red: now.saturated_red,
                code_values: now_8,
            };
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            let jobs = bands
                .of_mut(hot)
                .zip(bands.of_mut(origins))
                .zip(bands.of_mut(cold))
                .zip(bands.of_mut(min_ratio))
                .zip(bands.of_mut(transitions))
                .enumerate()
                .collect();
            bands.run(
                jobs,
                |(band, ((((hot, origins), cold), min_ratio), transitions))| {
                    let first = band * band_pixels;
                    let pixels = hot.len();
                    red::detect_share_extrema_8_own(
                        number,
                        hot,
                        origins,
                        cold,
                        min_ratio,
                        before_planes.band(first, pixels),
                        now_planes.band(first, pixels),
                        table,
                        no_red_now,
                        shares.photometer,
                        distance,
                        None,
                        transitions,
                    )
                },
            )
        }
        red::ShareStates::General(states) => {
            bands.map_two(states, transitions, |first, states, transitions| {
                let pixels = states.len();
                red::detect_share_extrema(
                    number,
                    states,
                    before.band(first, pixels),
                    now.band(first, pixels),
                    shares,
                    distance,
                    transitions,
                )
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CodeValueHistory;
    use crate::analysis::Analyzer;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::conversion::CodeValues;
    use crate::flash::detection::Direction;
    use crate::frame::{
        BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use crate::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RULE_SETS};
    use crate::viewing_condition::ViewingCondition;

    #[test]
    fn detached_detectors_keep_their_turning_points() {
        for matrix in [Matrix::Identity, Matrix::Bt709] {
            for nhk in [0, 1] {
                check_detached_turns(matrix, nhk);
            }
        }
    }

    fn check_detached_turns(matrix: Matrix, nhk: usize) {
        let format = FrameFormat {
            width: 8,
            height: 17,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let count = 8 * 17;
        let mut rules = [ITU_R_BT1702_3, NHK_JBA_2020];
        rules.swap(1, nhk);
        let mut both = Analyzer::new(&rules, ViewingCondition::Default, format).expect("both");
        let mut separate = rules.map(|rule| {
            Analyzer::new(&[rule], ViewingCondition::Default, format).expect("independent")
        });
        let time_base = TimeBase::new(1, 10).expect("10 fps");
        // The fall from white to about 166 cd/m² counts only for NHK/JBA. The
        // next two steps together exceed 20 cd/m². Each one alone falls short.
        for (pts, level) in (0..).zip([0, 255, 235, 241, 249, 255]) {
            let pixels = if matrix == Matrix::Identity {
                Pixels::PackedRgb(vec![level; count * 3])
            } else {
                let mut cb = vec![128; count];
                // A coloured pixel enables the fused pass on subsequent frames.
                cb[0] = 132;
                Pixels::PlanarYCbCr {
                    subsampling: ChromaSubsampling::Cs444,
                    y: vec![level; count],
                    cb,
                    cr: vec![128; count],
                }
            };
            let frame = Frame::new(format, Timestamp { pts, time_base }, pixels).expect("frame");
            both.push(&frame).expect("combined");
            for (index, alone) in separate.iter_mut().enumerate() {
                alone.push(&frame).expect("independent");
                let expected = &alone.detections[alone.rules[0].detection];
                let rule = both
                    .rules
                    .iter()
                    .find(|r| r.selection == index)
                    .expect("selected rule");
                let combined = super::detection_for(&both.detections, rule.detection);
                let got = &both.detections[combined];
                if pts == 4 && index == nhk {
                    assert_eq!(expected.transitions[count - 1], Some(Direction::Rising));
                }
                assert_eq!(
                    got.transitions[count - 1],
                    expected.transitions[count - 1],
                    "{matrix:?}, {index}, {pts}"
                );
            }
        }
    }

    #[test]
    fn only_an_analysis_of_8_bit_video_keeps_its_code_values_in_a_byte() {
        for (bits, in_a_byte) in [(8, true), (9, false), (10, false), (12, false), (16, false)] {
            let format = FrameFormat {
                width: 4,
                height: 2,
                bit_depth: BitDepth::new(bits).expect("a bit depth"),
                colour: ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::Srgb,
                    matrix: Matrix::Identity,
                    range: Range::Full,
                },
                field_order: FieldOrder::Progressive,
            };
            let analyzer = Analyzer::new(&RULE_SETS, ViewingCondition::Default, format)
                .expect("an analysis of every rule set");
            let kept_in_a_byte = matches!(analyzer.code_values, CodeValueHistory::Eight(_));
            assert_eq!(kept_in_a_byte, in_a_byte, "{bits} bits");
        }
    }

    #[test]
    fn a_byte_gives_back_the_code_values_it_keeps() {
        for rgb in [[0, 128, 255], [255, 1, 254]] {
            let kept = <[u8; 3]>::of(rgb);
            assert_eq!(kept.rgb(), rgb);
        }
        assert_eq!(<[u8; 3]>::of([7, 200, 99]), [7, 200, 99]);
    }
}
