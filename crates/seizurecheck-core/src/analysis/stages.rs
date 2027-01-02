//! The stages before counting: the photometry stage of a photometric model, and the detection
//! stages of luminance transitions and of red transitions. Each stands here with what it keeps
//! of the newest frames, how the analysis sets it up, and how the analysis fills it for a frame.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, OnceLock};

use crate::bands::{BAND_ROWS, Bands, same};
use crate::conversion::{CodeValues, rgb_row_into_grey_hint};
use crate::flash::clock::{Clock, Edge, FrameNumber};
use crate::flash::concurrent::{SmallBursts, changed_bounds};
use crate::flash::counting::{
    BandRecordPlan, BandRing, Bounds, DirectionWords, Recorded, TwinBandBits,
};
use crate::flash::detection::{
    Direction, ExtremaSliceMut, ExtremaVec, TurningBand, count_directions, detect,
    detect_extrema_band_sparse, detect_extrema_band_sparse_counted, detect_turns,
    detect_with_sparse_origins, restore_turns,
};
use crate::flash::history::History;
use crate::flash::moving_count::{CellCounts, Finder, Part, cell_side};
use crate::flash::red::{self, Broken, ExcursionSource as _, RedPlanes, RedShares, UnbrokenFrame};
use crate::flash::scene::SceneChanges;
use crate::flash::tier::{RunStrengths, StrengthBand};
use crate::frame::{BitDepth, Frame, Pixels};
use crate::photometry::{Photometer, PhotometricModel, RedTest, reads_the_red_share_in_bt709};
use crate::rule_set::{
    AreaLimit, COUNTING_WINDOW, ChromaticityDistance, CriticalDifference, Interval,
    LuminanceTransition, StrengthLimit,
};
use crate::viewing_condition::Window;

use super::red_cohorts::{
    Part as CountedBy, SparseRedEvent, add_differences, pixel_number, unbroken,
};
use super::rule_state::frame_pixels;
use super::{Analyzer, oldest_frame_compared};

/// One band's luminance, saturated-red flags and per-block luminance ranges.
type PhotometryBand<'a> = (&'a mut [u32], &'a mut [bool], &'a mut [(u32, u32)]);
/// One band's extrema, transitions and origins of a luminance detection, each when kept.
type DetectionBand<'a> = (
    Option<ExtremaSliceMut<'a>>,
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
pub(super) fn shared_lookback(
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
    let mut trace_origin = traced.2.as_deref_mut();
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
            if let Some(to) = trace_origin.as_deref_mut() {
                to[pixel] = origin;
            }
        }
    }
    (counts, any_cut, any_all)
}

/// The R'G'B' code values of the newest frames. Video of 8 bits keeps them in a byte per
/// component, see `docs/adr/0323-the-code-values-of-8-bit-video-are-kept-in-8-bits.md`.
#[derive(Debug)]
pub(super) enum CodeValueHistory {
    Eight(History<[u8; 3]>),
    /// As [`Self::Eight`], but the red, green and blue of a frame lie one after the other as
    /// [`planes_of`] gives them. The batch of all rule sets reads and keeps its frames like this.
    /// [`Self::split_into_planes`] and [`Self::join_planes`] change between the two.
    Planes(History<[u8; 3]>),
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

    /// The history of 8-bit video, however the code values of a frame lie.
    pub(super) fn of_bytes(&self) -> Option<&History<[u8; 3]>> {
        match self {
            Self::Eight(history) | Self::Planes(history) => Some(history),
            Self::Wide(_) => None,
        }
    }

    /// Lays the red, green and blue of every kept frame of 8-bit video into planes.
    pub(super) fn split_into_planes(&mut self, bands: &Bands) {
        let Self::Eight(history) = self else {
            return;
        };
        let mut history = core::mem::replace(history, History::new(0));
        history.rewrite(|joined, planes| {
            let [reds, greens, blues] = planes_of_mut(planes);
            let jobs: Vec<_> = bands
                .of(joined)
                .zip(bands.of_mut(reds))
                .zip(bands.of_mut(greens))
                .zip(bands.of_mut(blues))
                .collect();
            bands.run(jobs, |(((joined, reds), greens), blues)| {
                for (((&[r, g, b], red), green), blue) in
                    joined.iter().zip(reds).zip(greens).zip(blues)
                {
                    (*red, *green, *blue) = (r, g, b);
                }
            });
        });
        *self = Self::Planes(history);
    }

    /// Takes [`Self::split_into_planes`] back.
    pub(super) fn join_planes(&mut self, bands: &Bands) {
        let Self::Planes(history) = self else {
            return;
        };
        let mut history = core::mem::replace(history, History::new(0));
        history.rewrite(|planes, joined| {
            let [reds, greens, blues] = planes_of(planes);
            let jobs: Vec<_> = bands
                .of_mut(joined)
                .zip(bands.of(reds))
                .zip(bands.of(greens))
                .zip(bands.of(blues))
                .collect();
            bands.run(jobs, |(((joined, reds), greens), blues)| {
                for (((joined, &r), &g), &b) in joined.iter_mut().zip(reds).zip(greens).zip(blues) {
                    *joined = [r, g, b];
                }
            });
        });
        *self = Self::Eight(history);
    }

    /// Releases all kept code-value frames and spares once Pass 1 has ended.
    pub(super) fn clear(&mut self) {
        match self {
            Self::Eight(history) | Self::Planes(history) => history.clear(),
            Self::Wide(history) => history.clear(),
        }
    }

    /// Whether the history holds a frame from `number` on besides the newest.
    pub(super) fn holds_frame_since(&self, number: FrameNumber) -> bool {
        match self {
            Self::Eight(history) | Self::Planes(history) => history.since(number).next().is_some(),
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
            Self::Planes(_) => unreachable!("{JOINED_FIRST}"),
            Self::Wide(history) => {
                let before = history.since(number - 1).next()?;
                bursts.picture_changes(bands, before, history.now(), light)
            }
        }
    }
}

/// Why no reader of joined code values meets [`CodeValueHistory::Planes`].
const JOINED_FIRST: &str = "measuring a frame alone joins the planes first";

/// The red, green and blue of a frame in [`CodeValueHistory::Planes`].
pub(super) fn planes_of(frame: &[[u8; 3]]) -> [&[u8]; 3] {
    let (reds, others) = frame.as_flattened().split_at(frame.len());
    let (greens, blues) = others.split_at(frame.len());
    [reds, greens, blues]
}

/// As [`planes_of`], to set the values.
pub(super) fn planes_of_mut(frame: &mut [[u8; 3]]) -> [&mut [u8]; 3] {
    let pixels = frame.len();
    let (reds, others) = frame.as_flattened_mut().split_at_mut(pixels);
    let (greens, blues) = others.split_at_mut(pixels);
    [reds, greens, blues]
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
    let packed_repeat = keep_from < number && is_packed_repeat(code_values, frame, bands);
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

fn is_packed_repeat<C: CodeValues>(history: &History<C>, frame: &Frame, bands: &Bands) -> bool {
    let Pixels::PackedRgb(samples) = frame.pixels() else {
        return false;
    };
    let prev = history.now();
    if prev.len() * 3 != samples.len() {
        return false;
    }
    let head = prev.len().min(64);
    if !C::matches_packed(&prev[..head], &samples[..head * 3]) {
        return false;
    }
    if bands.is_single_threaded() || prev.len() <= head {
        return C::matches_packed(&prev[head..], &samples[head * 3..]);
    }
    let band_samples = bands.width() * crate::bands::BAND_ROWS * 3;
    let jobs: Vec<_> = bands.of(prev).zip(samples.chunks(band_samples)).collect();
    bands
        .run(jobs, |(p, s)| C::matches_packed(p, s))
        .into_iter()
        .all(|eq| eq)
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
        let mut all_grey = true;
        for (row, code_values) in (first / width..).zip(band.chunks_exact_mut(width)) {
            all_grey &= rgb_row_into_grey_hint(frame, row, code_values);
        }
        // Packed input already compared unequal before conversion. Two different
        // chroma inputs can still convert to the same code values.
        let same = matches!(
            frame.pixels(),
            Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. }
        ) && previous.is_some_and(|prev| &prev[first..][..band.len()] == band);
        let non_grey = check_non_grey
            && !all_grey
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
    pub(super) cutoff: u32,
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

/// Recycles a quantized `i16` luminance plane into `pool` when no other stage holds a reference
/// and `pool` has room below [`PhotometryStage::MAX_LUM_Q_SPARES`].
pub(super) fn recycle_lum_q_into(pool: &Mutex<Vec<Vec<i16>>>, pixels: usize, plane: Arc<Vec<i16>>) {
    let Ok(buffer) = Arc::try_unwrap(plane) else {
        return;
    };
    if buffer.len() != pixels {
        return;
    }
    let mut spares = pool
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if spares.len() < PhotometryStage::MAX_LUM_Q_SPARES {
        spares.push(buffer);
    }
}

/// Whether every saturated red under the photometric model `of` is one under the model `within`
/// too. The answer holds for the whole check, so it is worked out once and not for every batch.
pub(super) fn red_is_within(photometries: &[PhotometryStage], of: usize, within: usize) -> bool {
    let compare = || {
        photometries[of]
            .photometer
            .red_is_subset_of(&photometries[within].photometer)
    };
    match photometries[of].red_is_within.get(within) {
        Some(known) => *known.get_or_init(compare),
        None => compare(),
    }
}

/// The most buffers of [`PhotometryStage::block_ranges_in_use`]: enough for the 80 frames that wait
/// for the pattern check at most, unless its limits are raised, and the 32 it looks back on.
const MOST_BLOCK_RANGES_IN_USE: usize = 128;

/// The luminance and the saturated-red flag of the newest frames under one
/// photometric model.
#[derive(Debug)]
pub(super) struct PhotometryStage {
    pub(super) model: PhotometricModel,
    pub(super) photometer: Arc<Photometer>,
    /// Whether every saturated red under `photometer` is one under that of each of the first two
    /// stages, once [`red_is_within`] has worked it out.
    red_is_within: [OnceLock<bool>; 2],
    /// Cached [`GreyCodes`] table derived solely from `photometer` (shared across rule sets).
    pub(super) grey_codes: OnceLock<Arc<crate::pattern::GreyCodes>>,
    /// Reusable pool for precomputed [`GreyCodePlane`] buffers produced in replay Phase 1.
    pub(super) grey_code_pool: Arc<crate::pattern::GreyCodePool>,
    /// Shared precomputed grey-code plane (`u8` for SDR, `u16` for HDR) for the newest replay frame.
    pub(super) replay_grey_codes: Option<Arc<crate::pattern::GreyCodePlane>>,
    pub(super) luminance: History<u32>,
    /// Reusable pre-quantized `i16` (`lum >> 8`) plane buffers for the All-6 SDR fast path,
    /// shared with async pattern workers so a worker can return the planes of a frame after its scan.
    pub(super) lum_q_spares: Arc<Mutex<Vec<Vec<i16>>>>,
    /// The per-16×16 block `(min, max)` luminance buffers of earlier frames in the All-6 SDR fast
    /// path, oldest first. A new frame takes the first of them that nobody reads any more.
    block_ranges_in_use: VecDeque<Arc<Vec<(u32, u32)>>>,
    /// How many buffers were new because none was free.
    #[cfg(test)]
    pub(super) new_block_range_buffers: usize,
    /// Reusable pre-quantized `i16` (`lum >> 8`) plane for the newest frame during replay.
    pub(super) replay_lum_q: Vec<i16>,
    /// Whether `replay_lum_q` holds the exact quantized luminance of `luminance.now()`.
    pub(super) replay_lum_q_valid: bool,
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
    pub(super) fn grey_codes(&self) -> Arc<crate::pattern::GreyCodes> {
        Arc::clone(self.grey_codes.get_or_init(|| {
            Arc::new(crate::pattern::GreyCodes::new(
                self.photometer.grey_levels(),
            ))
        }))
    }

    /// Releases dead Pass-1 frame planes and spares while preserving `photometer`, `levels`,
    /// `cutoffs`, and `model` needed by replay and `finish()`.
    pub(super) fn release_pass1_buffers(&mut self) {
        self.luminance.clear();
        self.replay_grey_codes = None;
        self.grey_code_pool.trim(0);
        *self
            .lum_q_spares
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Vec::new();
        self.block_ranges_in_use = VecDeque::new();
        self.replay_lum_q = Vec::new();
        self.replay_lum_q_valid = false;
        self.saturated_red.clear();
        if let Some(sr) = &mut self.saturated_red_in_bt709 {
            sr.clear();
        }
        self.summaries = Vec::new();
        self.block_ranges = Arc::new(Vec::new());
        trim_serial_block_ranges(0);
    }

    /// Caps replay spare luminance (`u32`), grey-code, and quantized (`i16`) buffers to `max_spares`.
    pub(super) fn trim_replay_spares(&mut self, max_spares: usize) {
        self.luminance.trim_spares(max_spares);
        self.grey_code_pool.trim(max_spares);
        {
            let mut spares = self
                .lum_q_spares
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if spares.len() > max_spares {
                spares.truncate(max_spares);
                spares.shrink_to_fit();
            }
        }
        if self.block_ranges_in_use.len() > max_spares {
            self.block_ranges_in_use.truncate(max_spares);
            self.block_ranges_in_use.shrink_to_fit();
        }
        trim_serial_block_ranges(max_spares);
    }

    /// Takes a reusable 16×16 block `(min, max)` luminance buffer, or a new one when none of this
    /// length is free. Callers must initialize elements before merging.
    pub(super) fn take_block_range_buffer(&mut self, len: usize) -> Vec<(u32, u32)> {
        // Mostly the oldest is free first. In a still picture the pattern check keeps the buffer of
        // its first frame for all of them, while those behind it come free.
        while let Some(free) = self
            .block_ranges_in_use
            .iter()
            .position(|ranges| Arc::strong_count(ranges) == 1)
        {
            let ranges = self.block_ranges_in_use.remove(free);
            if let Some(Ok(buffer)) = ranges.map(Arc::try_unwrap)
                && buffer.len() == len
            {
                return buffer;
            }
        }
        #[cfg(test)]
        {
            self.new_block_range_buffers += 1;
        }
        vec![(u32::MAX, 0_u32); len]
    }

    /// Takes back the 16×16 block `(min, max)` luminance buffer of a frame that a newer one
    /// replaced. The pattern check mostly still reads it, for the frames it looks back on, so it
    /// waits until the last reader is done. Hand in each buffer once: a second reference to it here
    /// would count as a reader for ever.
    pub(super) fn recycle_block_ranges(&mut self, ranges: Arc<Vec<(u32, u32)>>) {
        if ranges.is_empty() {
            return;
        }
        if self.block_ranges_in_use.len() == MOST_BLOCK_RANGES_IN_USE {
            self.block_ranges_in_use.pop_front();
        }
        self.block_ranges_in_use.push_back(ranges);
    }

    /// How many buffers wait for their last reader.
    #[cfg(test)]
    pub(super) fn block_ranges_in_use(&self) -> usize {
        self.block_ranges_in_use.len()
    }

    /// Takes a reusable `i16` quantized luminance plane buffer (allocating only when no spare exists).
    pub(super) fn take_lum_q_buffer(&mut self) -> Vec<i16> {
        let pixels = self.luminance.pixels();
        self.lum_q_spares
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .pop()
            .unwrap_or_else(|| vec![0_i16; pixels])
    }

    /// Maximum number of idle quantized `i16` luminance planes retained per photometry stage:
    /// one full All-6 batch (`ALL6_MAX_BATCH_FRAMES`), since the async pattern workers return the
    /// planes of each frame after its scan instead of waiting for ordered apply.
    pub(super) const MAX_LUM_Q_SPARES: usize = super::batch_all6::ALL6_MAX_BATCH_FRAMES;

    /// Recycles a quantized `i16` luminance plane when no other stage holds a reference.
    pub(super) fn recycle_lum_q(&mut self, plane: Arc<Vec<i16>>) {
        recycle_lum_q_into(&self.lum_q_spares, self.luminance.pixels(), plane);
    }

    /// Recycles either an exact `u32` plane or a quantized `i16` plane back into its pool.
    pub(super) fn recycle_bound_plane(&mut self, plane: crate::pattern::BoundPlane) {
        match plane {
            crate::pattern::BoundPlane::Exact(p) => self.luminance.recycle(p),
            crate::pattern::BoundPlane::Quantized { q, .. } => self.recycle_lum_q(q),
            crate::pattern::BoundPlane::OracleOnly { .. } => {}
        }
    }

    /// Returns the newest frame's pre-quantized `i16` luminance plane when valid.
    pub(super) fn replay_lum_q(&self) -> Option<&[i16]> {
        (self.replay_lum_q_valid && self.replay_lum_q.len() == self.luminance.now().len())
            .then_some(self.replay_lum_q.as_slice())
    }

    /// Returns per-16×16 block `(min, max)` luminance for the newest frame when populated.
    pub(super) fn valid_block_ranges(&self, width: usize, height: usize) -> Option<&[(u32, u32)]> {
        let expected =
            height.div_ceil(crate::bands::BAND_ROWS) * width.div_ceil(crate::bands::BAND_ROWS);
        (self.block_ranges.len() == expected).then_some(self.block_ranges.as_slice())
    }

    /// Updates watched cutoff minima from per-cutoff frame minima (`u32::MAX` when none).
    pub(super) fn update_cutoffs(&mut self, minima: &[u32]) {
        for (tracker, &minimum) in self.cutoffs.iter_mut().zip(minima) {
            tracker.frame_min_at_or_above = (minimum != u32::MAX).then_some(minimum);
            update_cutoff_min(tracker, minimum);
        }
    }

    /// Returns the watched cutoff thresholds for this photometry stage.
    pub(super) fn cutoff_values(&self) -> Vec<u32> {
        self.cutoffs.iter().map(|c| c.cutoff).collect()
    }

    /// Installs a precomputed pattern-replay luminance plane, optional shared grey-code plane,
    /// and metadata, preserving exact `same_luminance_as_before` and recycling buffers on
    /// luminance-identical frames.
    #[expect(
        clippy::too_many_arguments,
        reason = "installs precomputed luminance, shared grey codes, extrema, cutoffs, and block ranges"
    )]
    pub(super) fn install_precomputed_replay(
        &mut self,
        number: FrameNumber,
        lum_u32: Arc<Vec<u32>>,
        grey_codes: Option<Arc<crate::pattern::GreyCodePlane>>,
        frame_min: u32,
        frame_max: u32,
        cutoff_mins: &[(u32, Option<u32>)],
        block_ranges: Vec<(u32, u32)>,
    ) {
        let same_lum = number > 1
            && self
                .luminance
                .frame_slice(number - 1)
                .is_some_and(|prev| same(prev, &lum_u32));
        let keep_from = number.saturating_sub(1);
        if same_lum {
            self.luminance.repeat_frame(number, keep_from);
            self.luminance.recycle(lum_u32);
            if self.replay_grey_codes.is_none() {
                self.replay_grey_codes = grey_codes;
            }
        } else {
            self.luminance.push_plane(number, keep_from, lum_u32);
            self.replay_grey_codes = grey_codes;
        }
        for (tracker, &(_, min_ge)) in self.cutoffs.iter_mut().zip(cutoff_mins) {
            tracker.frame_min_at_or_above = min_ge;
            if let Some(m) = min_ge {
                update_cutoff_min(tracker, m);
            }
        }
        self.frame_min_luminance = frame_min;
        self.frame_max_luminance = frame_max;
        self.video_max_luminance = self.video_max_luminance.max(frame_max);
        self.same_luminance_as_before = same_lum;
        let prev_ranges = core::mem::replace(&mut self.block_ranges, Arc::new(block_ranges));
        if let Ok(old_vec) = Arc::try_unwrap(prev_ranges) {
            put_serial_block_ranges(old_vec);
        }
        self.replay_lum_q_valid = false;
        self.note_levels();
    }

    /// Advances pattern-replay photometry state for an exact raw-pixel repeat of the prior frame.
    pub(super) fn repeat_pattern_replay(&mut self, number: FrameNumber) {
        self.luminance
            .repeat_frame(number, number.saturating_sub(1));
        self.same_luminance_as_before = true;
        self.note_levels();
    }

    /// Adds frame `number` as the newest, before its rows arrive, and drops
    /// the frames older than `keep_from`.
    fn start_frame(&mut self, number: FrameNumber, keep_from: FrameNumber) {
        self.replay_lum_q_valid = false;
        self.replay_grey_codes = None;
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
                if let Some(&first_code) = codes.first()
                    && codes.iter().all(|&c| c.rgb()[0] == first_code.rgb()[0])
                {
                    let l = table[usize::from(first_code.rgb()[0])];
                    luminance.fill(l);
                    saturated_red.fill(false);
                    (l, l, false)
                } else {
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
                }
            } else if let Some(&first_code) = codes.first()
                && codes.iter().all(|&c| c.rgb() == first_code.rgb())
            {
                let (l, r) = photometer.luminance_and_own_red(first_code.rgb());
                luminance.fill(l);
                saturated_red.fill(r);
                (l, l, r)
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
                    if let Some(&first_code) = code_values.first()
                        && code_values.iter().all(|&c| c.rgb() == first_code.rgb())
                    {
                        let is_red = photometer.is_red_in_bt709(first_code.rgb());
                        in_bt709.fill(is_red);
                        return is_red;
                    }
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

impl VideoWide {
    /// Advances a detached copy of video-wide photometry state by one frame's summary.
    pub(super) fn advance(&mut self, max_lum: u32, cutoff_min: &[u32]) {
        for (tracker, &minimum) in self.cutoffs.iter_mut().zip(cutoff_min) {
            tracker.frame_min_at_or_above = (minimum != u32::MAX).then_some(minimum);
            update_cutoff_min(tracker, minimum);
        }
        self.video_max_luminance = self.video_max_luminance.max(max_lum);
        for level in self.levels.iter_mut().filter(|level| !level.exceeded) {
            level.exceeded = max_lum > level.luminance;
        }
    }

    pub(super) fn video_max_luminance(&self) -> u32 {
        self.video_max_luminance
    }

    pub(super) fn min_at_or_above(&self, cutoff: u32) -> Option<u32> {
        self.cutoffs
            .iter()
            .find(|tracker| tracker.cutoff == cutoff)
            .and_then(|tracker| tracker.min_at_or_above)
    }

    pub(super) fn frame_min_at_or_above(&self, cutoff: u32) -> Option<u32> {
        self.cutoffs
            .iter()
            .find(|tracker| tracker.cutoff == cutoff)
            .and_then(|tracker| tracker.frame_min_at_or_above)
    }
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
    pub(super) extrema: ExtremaVec,
    pub(super) transitions: Vec<Option<Direction>>,
    /// Whether a rule set directly attached to this stage asks how strong its transitions are.
    pub(super) own_measures_origins: bool,
    /// Whether this stage or an active stand-in child asks how strong its transitions are.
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
    pub(super) peer: Option<CriticalStandIn>,
    /// One bit for each pixel that needs a separate pair of turning points.
    pub(super) different: Vec<u64>,
    /// Per-frame active peer for stateless [`LuminanceTransition::WithinLookback`] stages.
    frame_peer: Option<usize>,
    /// The transitions of a frame in cells, with the number of the frame,
    /// once a rule set asked for them.
    pub(super) in_cells: Option<(FrameNumber, CellCounts)>,
}

impl DetectionStage {
    /// A batch measures every stage by itself, so none takes the transitions
    /// that a frame before the batch shared with another one.
    pub(super) fn reads_its_own_transitions(&mut self) {
        self.frame_peer = None;
    }

    /// The transitions of the newest frame in cells, or `None` when it has
    /// none.
    pub(super) fn cells(
        &mut self,
        number: FrameNumber,
        width: usize,
        height: usize,
        bands: &Bands,
    ) -> Option<&CellCounts> {
        if !self.any_transition {
            return None;
        }
        let transitions = (self.transitions.as_slice(), self.band_any.as_slice());
        let size = [width, height];
        Some(cells_once(
            &mut self.in_cells,
            number,
            size,
            transitions,
            bands,
        ))
    }

    /// The parts of the newest frame, of `width` by `height` pixels, that
    /// `finder` takes, before it marks the strong ones.
    pub(super) fn moving_parts(
        &mut self,
        finder: Finder,
        number: FrameNumber,
        [width, height]: [usize; 2],
        bands: &Bands,
    ) -> Vec<Part> {
        let too_few = |[rising, falling]: [usize; 2]| {
            !finder.can_break(rising as u64) && !finder.can_break(falling as u64)
        };
        if self.dir_counts.is_some_and(too_few) {
            return Vec::new();
        }
        self.cells(number, width, height, bands)
            .map_or_else(Vec::new, |cells| finder.find(cells))
    }

    /// The transitions of the newest frame that exceed `limit` in cells, when
    /// the stage measures its origins. `light` holds the luminance of the
    /// frame.
    pub(super) fn strong_cells(
        &self,
        light: &[u32],
        width: usize,
        height: usize,
        limit: StrengthLimit,
    ) -> CellCounts {
        let mut cells = CellCounts::empty(width, height, cell_side(width, height));
        let band_pixels = width * BAND_ROWS;
        let bands = self.transitions.chunks(band_pixels);
        let light = self
            .origins
            .chunks(band_pixels)
            .zip(light.chunks(band_pixels));
        for (band, (rows, (origins, now))) in bands.zip(light).enumerate() {
            if self.band_any.get(band).copied().unwrap_or(true) {
                cells.add_strong(width, band * BAND_ROWS, rows, [origins, now], limit);
            }
        }
        cells
    }
}

/// The `transitions` of frame `number` in cells, which `in_cells` keeps for the
/// next rule set that asks. The bands of which `band_any` says that they have
/// no transition are not read.
fn cells_once<'a>(
    in_cells: &'a mut Option<(FrameNumber, CellCounts)>,
    number: FrameNumber,
    [width, height]: [usize; 2],
    (transitions, band_any): (&[Option<Direction>], &[bool]),
    bands: &Bands,
) -> &'a CellCounts {
    let kept = in_cells.take().filter(|&(of, _)| of == number);
    let (_, cells) = in_cells.insert(kept.unwrap_or_else(|| {
        let cells = CellCounts::from_transitions(width, height, transitions, band_any, bands);
        (number, cells)
    }));
    cells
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
        /// The pixels of each band where the unbroken reading can differ. Empty until the first
        /// frame that `states` takes.
        unbroken: Vec<red::Unbroken>,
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
    /// Earlier single-channel stage whose per-band state this stage mirrors until red appears.
    pub(super) single_channel_stand_in: Option<usize>,
    /// Per-band flag indicating whether this stage has copied state from `single_channel_stand_in`.
    pub(super) single_channel_detached: Vec<bool>,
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
    /// One entry per frame on which all sampled transitions agreed.
    pub(super) pairs: Vec<(FrameNumber, red::Colours)>,
    /// The transitions of a frame in cells, with the number of the frame,
    /// once a rule set asked for them.
    in_cells: Option<(FrameNumber, CellCounts)>,
}

impl RedDetectionStage {
    /// The pixels where the two readings of the red share differ at frame `number`, by their place
    /// in the band of each list.
    pub(super) fn differences(
        &self,
        number: FrameNumber,
    ) -> impl Iterator<Item = &[red::Difference]> {
        let bands = match &self.gradual {
            Some(GradualRed::RedShare { unbroken, .. }) => unbroken.as_slice(),
            Some(GradualRed::SingleChannel(_)) | None => &[],
        };
        bands.iter().map(move |band| band.differences(number))
    }

    pub(super) fn differs_at(&self, number: FrameNumber) -> bool {
        self.differences(number).any(|band| !band.is_empty())
    }

    /// The transitions of the newest frame, `number`, under the unbroken reading of the red share,
    /// for each band.
    pub(super) fn unbroken_events(
        &self,
        number: FrameNumber,
        width: usize,
    ) -> Vec<Vec<SparseRedEvent>> {
        let Some(GradualRed::RedShare { states, .. }) = &self.gradual else {
            return Vec::new();
        };
        let size = width * crate::bands::BAND_ROWS;
        self.differences(number)
            .enumerate()
            .map(|(band, differences)| {
                let first = band * size;
                let mut events = Vec::new();
                if self.any_transition && self.band_any_slice().is_none_or(|any| any[band]) {
                    let end = self.transitions.len().min(first + size);
                    let transitions = self.transitions[first..end].iter().enumerate();
                    events.extend(transitions.filter_map(|(place, direction)| {
                        let pixel = first + place;
                        Some(SparseRedEvent {
                            pixel: pixel_number(pixel),
                            direction: (*direction)?,
                            origin_frame: states.origin_frame(pixel),
                            continuous_from: states.continuous_from(pixel),
                            part: CountedBy::Broken,
                        })
                    }));
                }
                add_differences(&mut events, first, differences);
                unbroken(&events).into_owned()
            })
            .collect()
    }

    pub(super) fn record_summary(&mut self, number: FrameNumber, summary: red::Detected) {
        self.against_black |= summary.against_black;
        if let Some(pair) = summary.pair {
            self.pairs.push((number, pair));
        }
    }

    /// The parts of the newest frame, of `width` by `height` pixels, that
    /// `finder` takes.
    pub(super) fn moving_parts(
        &mut self,
        finder: Finder,
        number: FrameNumber,
        size: [usize; 2],
        bands: &Bands,
    ) -> Vec<Part> {
        if !self.any_transition {
            return Vec::new();
        }
        let transitions = (self.transitions.as_slice(), self.band_any.as_slice());
        let cells = cells_once(&mut self.in_cells, number, size, transitions, bands);
        finder.find(cells)
    }

    /// Releases heavy Pass-1 per-pixel buffers while preserving `against_black` for `finish()`.
    pub(super) fn release_pass1_buffers(&mut self, clear_transitions: bool) {
        self.gradual = None;
        self.single_channel_active = Vec::new();
        self.single_channel_detached = Vec::new();
        self.in_cells = None;
        if clear_transitions {
            self.transitions = Vec::new();
        }
    }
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
    /// Releases heavy Pass-1 per-pixel buffers once Pass 1 has ended.
    pub(super) fn release_pass1_buffers(&mut self, clear_transitions: bool) {
        self.extrema = ExtremaVec::default();
        self.origins = Vec::new();
        self.different = Vec::new();
        self.in_cells = None;
        if clear_transitions {
            self.transitions = Vec::new();
        }
    }

    /// Detects qualifying extrema with constant state per pixel, from
    /// `before`, the luminance of the frame before, `None` at the first
    /// frame, to `now`.
    fn detect_extrema(&mut self, before: Option<&[u32]>, now: &[u32], bands: &Bands) {
        self.extrema.resize(now.len());
        self.transitions.resize(now.len(), None);
        let critical = self.critical_difference;
        let prev_band_any = &self.band_any;
        let res = if self.measures_origins {
            self.origins.resize(now.len(), 0);
            let jobs: Vec<_> = self
                .extrema
                .bands_mut(bands)
                .zip(bands.of_mut(&mut self.transitions))
                .zip(bands.of_mut(&mut self.origins))
                .enumerate()
                .collect();
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            bands.run(jobs, |(band, ((extrema, transitions), origins))| {
                let first = band * band_pixels;
                let len = extrema.len();
                let had_prev = prev_band_any.get(band).copied().unwrap_or(true);
                detect_extrema_band_sparse_counted(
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
            let jobs: Vec<_> = self
                .extrema
                .bands_mut(bands)
                .zip(bands.of_mut(&mut self.transitions))
                .enumerate()
                .collect();
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            bands.run(jobs, |(band, (extrema, transitions))| {
                let first = band * band_pixels;
                let len = extrema.len();
                let had_prev = prev_band_any.get(band).copied().unwrap_or(true);
                detect_extrema_band_sparse_counted(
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
        let mut total_dirs = [0_usize; 2];
        for (a, g, dirs) in res {
            any |= a;
            gradual |= g;
            total_dirs[0] += dirs[0];
            total_dirs[1] += dirs[1];
            band_any.push(a);
            band_gradual.push(g);
        }
        self.any_transition = any;
        self.band_any = band_any;
        self.any_gradual = Some(gradual);
        self.band_gradual = band_gradual;
        self.dir_counts = Some(total_dirs);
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
    sc_detached: [bool; 16],
    count_recorded: Vec<Option<Recorded>>,
    scene_counts: Vec<(u64, u64)>,
}

struct FusedPlan {
    window_from: FrameNumber,
    counting_for: Arc<[usize]>,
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
    red_summary: Vec<red::Detected>,
    sc_band_detached: Vec<Vec<bool>>,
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
        let red_summary = vec![red::Detected::default(); num_reds];
        let sc_band_detached: Vec<Vec<bool>> =
            (0..num_reds).map(|_| vec![false; num_bands]).collect();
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
            red_summary,
            sc_band_detached,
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
            self.red_summary[ri].include(found);
            if ri < 16 {
                self.sc_band_detached[ri][band_idx] = out.sc_detached[ri];
            }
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

/// Single-threaded photometry statistics produced by [`measure_photo_plane_serial`].
pub(super) struct SerialPhotoReplay {
    pub(super) frame_min: u32,
    pub(super) frame_max: u32,
    pub(super) cutoff_mins: Vec<(u32, Option<u32>)>,
    pub(super) block_ranges: Vec<(u32, u32)>,
    pub(super) lum_q_ok: bool,
}

const REPLAY_FRACTION_BITS: u32 = 16;
const REPLAY_HALF: u64 = 1 << (REPLAY_FRACTION_BITS - 1);
const MAX_SERIAL_BLOCK_RANGE_SPARES: usize = 32;

/// Process-local pool of `16×16` block `(min, max)` luminance vectors reused across
/// [`measure_photo_plane_serial`], [`measure_dual_photo_plane_serial`], and
/// [`PhotometryStage::install_precomputed_replay`].
static SERIAL_BLOCK_RANGE_POOL: std::sync::Mutex<Vec<Vec<(u32, u32)>>> =
    std::sync::Mutex::new(Vec::new());

fn take_serial_block_ranges(len: usize) -> Vec<(u32, u32)> {
    if len == 0 {
        return Vec::new();
    }
    let mut guard = SERIAL_BLOCK_RANGE_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(pos) = guard.iter().rposition(|v| v.len() == len) {
        return guard.swap_remove(pos);
    }
    if let Some(mut buf) = guard.pop() {
        drop(guard);
        buf.resize(len, (u32::MAX, 0_u32));
        return buf;
    }
    drop(guard);
    vec![(u32::MAX, 0_u32); len]
}

fn put_serial_block_ranges(buf: Vec<(u32, u32)>) {
    if buf.is_empty() {
        return;
    }
    let mut guard = SERIAL_BLOCK_RANGE_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if guard.len() < MAX_SERIAL_BLOCK_RANGE_SPARES {
        guard.push(buf);
    }
}

fn trim_serial_block_ranges(max_spares: usize) {
    let mut guard = SERIAL_BLOCK_RANGE_POOL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let cap = max_spares.min(MAX_SERIAL_BLOCK_RANGE_SPARES);
    if guard.len() > cap {
        guard.truncate(cap);
        guard.shrink_to_fit();
    }
}

/// 16-byte-aligned `[photometer_a, photometer_b]` pre-weighted luminance pair so both
/// photometers share one L1 cache line per 8-bit channel gather.
#[repr(align(16))]
#[derive(Clone, Copy)]
struct DualReplayWeight([u64; 2]);

struct SerialSoaScratch {
    r: Vec<u8>,
    g: Vec<u8>,
    b: Vec<u8>,
    dual_wr: [DualReplayWeight; 256],
    dual_wg: [DualReplayWeight; 256],
    dual_wb: [DualReplayWeight; 256],
    single_w: [[u64; 256]; 3],
}

impl SerialSoaScratch {
    fn new() -> Self {
        Self {
            r: Vec::new(),
            g: Vec::new(),
            b: Vec::new(),
            dual_wr: [DualReplayWeight([0, 0]); 256],
            dual_wg: [DualReplayWeight([0, 0]); 256],
            dual_wb: [DualReplayWeight([0, 0]); 256],
            single_w: [[0_u64; 256]; 3],
        }
    }
}

thread_local! {
    static SERIAL_SOA_SCRATCH: core::cell::RefCell<SerialSoaScratch> =
        core::cell::RefCell::new(SerialSoaScratch::new());
}

/// Exact Q16 luminance weights matching `crate::photometry::Photometer::replay_row`.
const fn primaries_luma_weights(primaries: crate::colour::Primaries) -> [u64; 3] {
    match primaries {
        crate::colour::Primaries::Bt709 => [13_933, 46_871, 4_732],
        crate::colour::Primaries::Bt601Line525 => [13_918, 45_945, 5_673],
        crate::colour::Primaries::Bt601Line625 => [14_549, 46_312, 4_675],
        crate::colour::Primaries::Bt2020 => [17_216, 44_434, 3_886],
        crate::colour::Primaries::P3D65 => [15_006, 45_334, 5_196],
        crate::colour::Primaries::P3Cinema => [13_729, 47_291, 4_516],
    }
}

fn fill_single_replay_tables(
    photometer: &Photometer,
    scratch: &mut SerialSoaScratch,
) -> Option<u32> {
    if photometer.system_gamma_table().is_some() {
        return None;
    }
    let table: &[u32; 256] = photometer.table().try_into().ok()?;
    let w = primaries_luma_weights(photometer.primaries());
    let mut max_entry = 0_u32;
    for (i, &entry) in table.iter().enumerate() {
        max_entry = max_entry.max(entry);
        let light = u64::from(entry);
        scratch.single_w[0][i] = w[0] * light + REPLAY_HALF;
        scratch.single_w[1][i] = w[1] * light;
        scratch.single_w[2][i] = w[2] * light;
    }
    #[cfg(debug_assertions)]
    {
        for [r, g, b] in [
            [0, 0, 0],
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [128, 64, 200],
        ] {
            let got = u32::try_from(
                (scratch.single_w[0][usize::from(r)]
                    + scratch.single_w[1][usize::from(g)]
                    + scratch.single_w[2][usize::from(b)])
                    >> REPLAY_FRACTION_BITS,
            )
            .expect("luminance fits in u32");
            debug_assert_eq!(got, photometer.luminance_u8([r, g, b]));
        }
    }
    Some(max_entry)
}

fn fill_dual_replay_tables(
    a: &Photometer,
    b: &Photometer,
    scratch: &mut SerialSoaScratch,
) -> Option<(u32, u32)> {
    if a.system_gamma_table().is_some() || b.system_gamma_table().is_some() {
        return None;
    }
    let ta: &[u32; 256] = a.table().try_into().ok()?;
    let tb: &[u32; 256] = b.table().try_into().ok()?;
    let wa = primaries_luma_weights(a.primaries());
    let wb = primaries_luma_weights(b.primaries());
    let mut max_a = 0_u32;
    let mut max_b = 0_u32;
    for i in 0..256 {
        let ea = ta[i];
        let eb = tb[i];
        max_a = max_a.max(ea);
        max_b = max_b.max(eb);
        let la = u64::from(ea);
        let lb = u64::from(eb);
        scratch.dual_wr[i] = DualReplayWeight([wa[0] * la + REPLAY_HALF, wb[0] * lb + REPLAY_HALF]);
        scratch.dual_wg[i] = DualReplayWeight([wa[1] * la, wb[1] * lb]);
        scratch.dual_wb[i] = DualReplayWeight([wa[2] * la, wb[2] * lb]);
    }
    #[cfg(debug_assertions)]
    {
        for [r, g, bl] in [
            [0, 0, 0],
            [255, 0, 0],
            [0, 255, 0],
            [0, 0, 255],
            [128, 64, 200],
        ] {
            let pr = scratch.dual_wr[usize::from(r)].0;
            let pg = scratch.dual_wg[usize::from(g)].0;
            let pb = scratch.dual_wb[usize::from(bl)].0;
            let ga = u32::try_from((pr[0] + pg[0] + pb[0]) >> REPLAY_FRACTION_BITS)
                .expect("luminance fits in u32");
            let gb = u32::try_from((pr[1] + pg[1] + pb[1]) >> REPLAY_FRACTION_BITS)
                .expect("luminance fits in u32");
            debug_assert_eq!(ga, a.luminance_u8([r, g, bl]));
            debug_assert_eq!(gb, b.luminance_u8([r, g, bl]));
        }
    }
    Some((max_a, max_b))
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel fused quantization")]
#[expect(
    clippy::cast_possible_truncation,
    reason = "matches crate::pattern::scan_q::to_q bit-for-bit"
)]
const fn serial_to_q(v: u32) -> i16 {
    ((v >> 8).cast_signed().wrapping_sub(32767)) as i16
}

/// Updates a 16-pixel block `(min, max)` luminance envelope using 4-wide signed `i32`
/// SSE2 min/max reductions (caller guarantees every value `<= i32::MAX as u32`).
#[inline(always)]
#[expect(clippy::inline_always, reason = "hot 16-pixel block min/max reduction")]
fn serial_block_minmax_16(vals: &[u32; 16], slot: &mut (u32, u32)) -> (u32, u32) {
    let mut lo4 = [i32::MAX; 4];
    let mut hi4 = [0_i32; 4];
    for g in 0..4 {
        let base = g * 4;
        for k in 0..4 {
            let v = vals[base + k].cast_signed();
            lo4[k] = lo4[k].min(v);
            hi4[k] = hi4[k].max(v);
        }
    }
    let clo = lo4[0].min(lo4[1]).min(lo4[2].min(lo4[3])).cast_unsigned();
    let chi = hi4[0].max(hi4[1]).max(hi4[2].max(hi4[3])).cast_unsigned();
    slot.0 = slot.0.min(clo);
    slot.1 = slot.1.max(chi);
    (clo, chi)
}

/// Updates a 16-pixel block `(min, max)` luminance envelope and writes quantized `i16` values
/// into `dst_q` in one register-resident pass (caller guarantees every value `< 255 << 16`).
#[inline(always)]
#[expect(
    clippy::inline_always,
    reason = "hot fused 16-pixel block min/max and quantization"
)]
fn serial_block_minmax_and_quantize_16(
    vals: &[u32; 16],
    dst_q: &mut [i16],
    slot: &mut (u32, u32),
) -> (u32, u32) {
    let dq: &mut [i16; 16] = (&mut dst_q[..16]).try_into().expect("16-pixel sub-block");
    let mut lo4 = [i32::MAX; 4];
    let mut hi4 = [0_i32; 4];
    for half in 0..2 {
        let h = half * 8;
        let mut q8 = [0_i16; 8];
        for g in 0..2 {
            let base = h + g * 4;
            for k in 0..4 {
                let v = vals[base + k];
                q8[g * 4 + k] = serial_to_q(v);
                let vi = v.cast_signed();
                lo4[k] = lo4[k].min(vi);
                hi4[k] = hi4[k].max(vi);
            }
        }
        dq[h..h + 8].copy_from_slice(&q8);
    }
    let clo = lo4[0].min(lo4[1]).min(lo4[2].min(lo4[3])).cast_unsigned();
    let chi = hi4[0].max(hi4[1]).max(hi4[2].max(hi4[3])).cast_unsigned();
    slot.0 = slot.0.min(clo);
    slot.1 = slot.1.max(chi);
    (clo, chi)
}

#[cold]
#[inline(never)]
fn serial_update_cutoff_16_slow(vals: &[u32; 16], cutoff: u32, best: u32, min_slot: &mut u32) {
    let c_i = cutoff.cast_signed();
    let mut acc = [
        best.min(i32::MAX as u32).cast_signed(),
        i32::MAX,
        i32::MAX,
        i32::MAX,
    ];
    for g in 0..4 {
        let base = g * 4;
        for k in 0..4 {
            let v = vals[base + k].cast_signed();
            let cand = if v >= c_i { v } else { i32::MAX };
            acc[k] = acc[k].min(cand);
        }
    }
    let res = acc[0].min(acc[1]).min(acc[2].min(acc[3])).cast_unsigned();
    if res < best {
        *min_slot = res;
    }
}

#[inline(always)]
#[expect(clippy::inline_always, reason = "L1-hot 16-pixel cutoff_min filter")]
fn serial_update_cutoffs_16(
    vals: &[u32; 16],
    clo: u32,
    chi: u32,
    cutoffs: &[u32],
    mins: &mut [u32],
    need_cut: &mut bool,
) {
    let mut still_need = false;
    for (ci, &cutoff) in cutoffs.iter().enumerate() {
        let mut best = mins[ci];
        if chi >= cutoff && best > cutoff {
            if clo >= cutoff {
                if clo < best {
                    best = clo;
                    mins[ci] = best;
                }
            } else {
                serial_update_cutoff_16_slow(vals, cutoff, best, &mut mins[ci]);
                best = mins[ci];
            }
        }
        still_need |= best > cutoff;
    }
    *need_cut = still_need;
}

/// Processes one row of `SoA` 8-bit RGB through a single photometer in one L1-hot pass,
/// writing `luma`, optional `lum_q`, 16-pixel `block_row`, and envelope-gated `cutoff_acc`.
#[expect(
    clippy::too_many_arguments,
    clippy::cast_possible_truncation,
    reason = "const-specialized hot L1-local single-photometer SoA row kernel"
)]
fn measure_single_row_soa<const Q: bool>(
    wr: &[u64; 256],
    wg: &[u64; 256],
    wb: &[u64; 256],
    rr: &[u8],
    rg: &[u8],
    rb: &[u8],
    luma_row: &mut [u32],
    mut q_row: &mut [i16],
    block_row: &mut [(u32, u32)],
    cutoffs: &[u32],
    cutoff_acc: &mut [u32],
    need_cut: &mut bool,
) {
    let width = luma_row.len();
    let full_blocks = width >> 4;
    for (bx, block_slot) in block_row.iter_mut().enumerate().take(full_blocks) {
        let x = bx << 4;
        let r16: &[u8; 16] = rr[x..x + 16].try_into().expect("16 r");
        let g16: &[u8; 16] = rg[x..x + 16].try_into().expect("16 g");
        let b16: &[u8; 16] = rb[x..x + 16].try_into().expect("16 b");
        let mut l16 = [0_u32; 16];
        for k in 0..16 {
            l16[k] = ((wr[usize::from(r16[k])] + wg[usize::from(g16[k])] + wb[usize::from(b16[k])])
                >> REPLAY_FRACTION_BITS) as u32;
        }
        luma_row[x..x + 16].copy_from_slice(&l16);
        let (clo, chi) = if Q {
            serial_block_minmax_and_quantize_16(&l16, &mut q_row[x..x + 16], block_slot)
        } else {
            serial_block_minmax_16(&l16, block_slot)
        };
        if *need_cut {
            serial_update_cutoffs_16(&l16, clo, chi, cutoffs, cutoff_acc, need_cut);
        }
    }
    let tail_start = full_blocks << 4;
    if tail_start < width {
        let slot = &mut block_row[full_blocks];
        let mut b_lo = slot.0;
        let mut b_hi = slot.1;
        for x in tail_start..width {
            let v = ((wr[usize::from(rr[x])] + wg[usize::from(rg[x])] + wb[usize::from(rb[x])])
                >> REPLAY_FRACTION_BITS) as u32;
            luma_row[x] = v;
            b_lo = b_lo.min(v);
            b_hi = b_hi.max(v);
            if Q {
                q_row[x] = serial_to_q(v);
            }
            if *need_cut {
                let mut still_need = false;
                for (acc, &cutoff) in cutoff_acc.iter_mut().zip(cutoffs) {
                    if v >= cutoff && v < *acc {
                        *acc = v;
                    }
                    still_need |= *acc > cutoff;
                }
                *need_cut = still_need;
            }
        }
        *slot = (b_lo, b_hi);
    }
    let _ = &mut q_row;
}

/// Processes one row of `SoA` 8-bit RGB through two photometers simultaneously in one L1-hot pass
/// using 16-byte-aligned `[u64; 2]` `DualReplayWeight` tables, eliminating redundant reads of
/// `luma_a`/`luma_b` for block extrema, `i16` quantization, and cutoff minima.
#[expect(
    clippy::too_many_arguments,
    clippy::similar_names,
    clippy::cast_possible_truncation,
    reason = "const-specialized hot L1-local dual-photometer SoA row kernel"
)]
fn measure_dual_row_soa<const QA: bool, const QB: bool>(
    wr: &[DualReplayWeight; 256],
    wg: &[DualReplayWeight; 256],
    wb: &[DualReplayWeight; 256],
    rr: &[u8],
    rg: &[u8],
    rb: &[u8],
    luma_a_row: &mut [u32],
    mut q_a_row: &mut [i16],
    block_row_a: &mut [(u32, u32)],
    cutoffs_a: &[u32],
    cutoff_acc_a: &mut [u32],
    need_cut_a: &mut bool,
    luma_b_row: &mut [u32],
    mut q_b_row: &mut [i16],
    block_row_b: &mut [(u32, u32)],
    cutoffs_b: &[u32],
    cutoff_acc_b: &mut [u32],
    need_cut_b: &mut bool,
) {
    let width = luma_a_row.len();
    let full_blocks = width >> 4;
    for bx in 0..full_blocks {
        let x = bx << 4;
        let r16: &[u8; 16] = rr[x..x + 16].try_into().expect("16 r");
        let g16: &[u8; 16] = rg[x..x + 16].try_into().expect("16 g");
        let b16: &[u8; 16] = rb[x..x + 16].try_into().expect("16 b");
        let mut la16 = [0_u32; 16];
        let mut lb16 = [0_u32; 16];
        for k in 0..16 {
            let pr = wr[usize::from(r16[k])].0;
            let pg = wg[usize::from(g16[k])].0;
            let pb = wb[usize::from(b16[k])].0;
            la16[k] = ((pr[0] + pg[0] + pb[0]) >> REPLAY_FRACTION_BITS) as u32;
            lb16[k] = ((pr[1] + pg[1] + pb[1]) >> REPLAY_FRACTION_BITS) as u32;
        }
        luma_a_row[x..x + 16].copy_from_slice(&la16);
        let (clo_a, chi_a) = if QA {
            serial_block_minmax_and_quantize_16(
                &la16,
                &mut q_a_row[x..x + 16],
                &mut block_row_a[bx],
            )
        } else {
            serial_block_minmax_16(&la16, &mut block_row_a[bx])
        };
        if *need_cut_a {
            serial_update_cutoffs_16(&la16, clo_a, chi_a, cutoffs_a, cutoff_acc_a, need_cut_a);
        }
        luma_b_row[x..x + 16].copy_from_slice(&lb16);
        let (clo_b, chi_b) = if QB {
            serial_block_minmax_and_quantize_16(
                &lb16,
                &mut q_b_row[x..x + 16],
                &mut block_row_b[bx],
            )
        } else {
            serial_block_minmax_16(&lb16, &mut block_row_b[bx])
        };
        if *need_cut_b {
            serial_update_cutoffs_16(&lb16, clo_b, chi_b, cutoffs_b, cutoff_acc_b, need_cut_b);
        }
    }
    let tail_start = full_blocks << 4;
    if tail_start < width {
        let slot_a = &mut block_row_a[full_blocks];
        let slot_b = &mut block_row_b[full_blocks];
        let mut a_lo = slot_a.0;
        let mut a_hi = slot_a.1;
        let mut b_lo = slot_b.0;
        let mut b_hi = slot_b.1;
        for x in tail_start..width {
            let pr = wr[usize::from(rr[x])].0;
            let pg = wg[usize::from(rg[x])].0;
            let pb = wb[usize::from(rb[x])].0;
            let va = ((pr[0] + pg[0] + pb[0]) >> REPLAY_FRACTION_BITS) as u32;
            let vb = ((pr[1] + pg[1] + pb[1]) >> REPLAY_FRACTION_BITS) as u32;
            luma_a_row[x] = va;
            luma_b_row[x] = vb;
            a_lo = a_lo.min(va);
            a_hi = a_hi.max(va);
            b_lo = b_lo.min(vb);
            b_hi = b_hi.max(vb);
            if QA {
                q_a_row[x] = serial_to_q(va);
            }
            if QB {
                q_b_row[x] = serial_to_q(vb);
            }
            if *need_cut_a {
                let mut still_need = false;
                for (acc, &cutoff) in cutoff_acc_a.iter_mut().zip(cutoffs_a) {
                    if va >= cutoff && va < *acc {
                        *acc = va;
                    }
                    still_need |= *acc > cutoff;
                }
                *need_cut_a = still_need;
            }
            if *need_cut_b {
                let mut still_need = false;
                for (acc, &cutoff) in cutoff_acc_b.iter_mut().zip(cutoffs_b) {
                    if vb >= cutoff && vb < *acc {
                        *acc = vb;
                    }
                    still_need |= *acc > cutoff;
                }
                *need_cut_b = still_need;
            }
        }
        *slot_a = (a_lo, a_hi);
        *slot_b = (b_lo, b_hi);
    }
    let _ = (&mut q_a_row, &mut q_b_row);
}

/// Converts `frame` to exact `u32` luminance, 16×16 `block_ranges`, cutoff minima, and optional
/// quantized `i16` luminance in one single-threaded L1D-local `SoA` pass for batch-parallel replay.
#[expect(
    clippy::too_many_lines,
    reason = "L1-hot single-pass SoA photometry with optional shared grey-code emission and exact fallback"
)]
pub(super) fn measure_photo_plane_serial(
    frame: &Frame,
    photometer: &Photometer,
    cutoffs: &[u32],
    codes_buf: &mut Vec<[u8; 3]>,
    lum_out: &mut [u32],
    mut lum_q_out: Option<&mut [i16]>,
    mut grey_out: Option<(&crate::pattern::GreyCodes, &mut crate::pattern::GreyCodeBuf)>,
) -> SerialPhotoReplay {
    let width = frame.width();
    let height = frame.height();
    let band_rows = crate::bands::BAND_ROWS;
    let block_cols = width.div_ceil(band_rows);
    let block_rows = height.div_ceil(band_rows);
    let mut block_ranges = take_serial_block_ranges(block_rows * block_cols);
    let mut frame_min = u32::MAX;
    let mut frame_max = 0_u32;
    let mut cutoff_acc_inline = [u32::MAX; 8];
    let mut cutoff_acc_heap = Vec::new();
    let cutoff_acc: &mut [u32] = if cutoffs.len() <= cutoff_acc_inline.len() {
        &mut cutoff_acc_inline[..cutoffs.len()]
    } else {
        cutoff_acc_heap.resize(cutoffs.len(), u32::MAX);
        cutoff_acc_heap.as_mut_slice()
    };
    let mut lum_q_ok = lum_q_out.is_some();
    let band_pixels = width * band_rows;
    let mut q_chunks = lum_q_out.as_mut().map(|q| q.chunks_mut(band_pixels));

    let used_soa = width > 0
        && height > 0
        && SERIAL_SOA_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let Some(max_entry) = fill_single_replay_tables(photometer, &mut scratch) else {
                return false;
            };
            if max_entry > i32::MAX as u32 {
                return false;
            }
            let safe_q = max_entry < (255_u32 << 16);
            let fused_q = safe_q && q_chunks.is_some();
            let strip_rows = if matches!(frame.pixels(), Pixels::PlanarYCbCr8 { .. }) {
                2
            } else {
                band_rows
            };
            let mut need_cut = !cutoffs.is_empty();
            let SerialSoaScratch {
                r, g, b, single_w, ..
            } = &mut *scratch;
            let [wr, wg, wb] = single_w;
            for (band_idx, (luma, block_row)) in lum_out
                .chunks_mut(band_pixels)
                .zip(block_ranges.chunks_mut(block_cols))
                .enumerate()
            {
                block_row.fill((u32::MAX, 0_u32));
                let band_first_row = crate::bands::Bands::first_row(band_idx);
                let rows_in_band = luma.len() / width;
                let mut dst_q_band = q_chunks.as_mut().and_then(Iterator::next);
                let mut r_off = 0_usize;
                while r_off < rows_in_band {
                    let cur_rows = (rows_in_band - r_off).min(strip_rows);
                    let cur_px = cur_rows * width;
                    r.resize(cur_px, 0);
                    g.resize(cur_px, 0);
                    b.resize(cur_px, 0);
                    crate::conversion::rgb_band_into_8_soa(
                        frame,
                        band_first_row + r_off,
                        &mut r[..cur_px],
                        &mut g[..cur_px],
                        &mut b[..cur_px],
                    );
                    for s_row in 0..cur_rows {
                        let s_px = s_row * width;
                        let b_px = (r_off + s_row) * width;
                        let rr = &r[s_px..s_px + width];
                        let rg = &g[s_px..s_px + width];
                        let rb = &b[s_px..s_px + width];
                        let luma_row = &mut luma[b_px..b_px + width];
                        if fused_q {
                            let q_band = dst_q_band.as_deref_mut().expect("fused_q has dst_q");
                            measure_single_row_soa::<true>(
                                wr,
                                wg,
                                wb,
                                rr,
                                rg,
                                rb,
                                luma_row,
                                &mut q_band[b_px..b_px + width],
                                block_row,
                                cutoffs,
                                cutoff_acc,
                                &mut need_cut,
                            );
                        } else {
                            measure_single_row_soa::<false>(
                                wr,
                                wg,
                                wb,
                                rr,
                                rg,
                                rb,
                                luma_row,
                                &mut [],
                                block_row,
                                cutoffs,
                                cutoff_acc,
                                &mut need_cut,
                            );
                        }
                    }
                    r_off += cur_rows;
                }
                let (lo, hi) = block_row
                    .iter()
                    .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                        (lo.min(b_lo), hi.max(b_hi))
                    });
                frame_min = frame_min.min(lo);
                frame_max = frame_max.max(hi);
                if let Some((gc, gbuf)) = grey_out.as_mut() {
                    let start = band_idx * band_pixels;
                    gc.convert_band(luma, lo, hi, gbuf, start..start + luma.len());
                }
                if !fused_q && let Some(dst_q) = dst_q_band {
                    if hi < (255_u32 << 16) {
                        crate::pattern::quantize_row(luma, dst_q);
                    } else {
                        lum_q_ok = false;
                    }
                }
            }
            true
        });

    if !used_soa {
        for (band_idx, (luma, block_row)) in lum_out
            .chunks_mut(band_pixels)
            .zip(block_ranges.chunks_mut(block_cols))
            .enumerate()
        {
            block_row.fill((u32::MAX, 0_u32));
            let first_row = crate::bands::Bands::first_row(band_idx);
            codes_buf.resize(luma.len(), [0_u8; 3]);
            crate::conversion::rgb_band_into_8(frame, first_row, codes_buf);
            photometer.replay_row(codes_buf, luma);
            for row in luma.chunks_exact(width) {
                for (slot, chunk) in block_row.iter_mut().zip(row.chunks(band_rows)) {
                    let mut b_lo = slot.0;
                    let mut b_hi = slot.1;
                    for &v in chunk {
                        b_lo = b_lo.min(v);
                        b_hi = b_hi.max(v);
                    }
                    *slot = (b_lo, b_hi);
                }
            }
            let (lo, hi) = block_row
                .iter()
                .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                    (lo.min(b_lo), hi.max(b_hi))
                });
            frame_min = frame_min.min(lo);
            frame_max = frame_max.max(hi);
            if let Some((gc, gbuf)) = grey_out.as_mut() {
                let start = band_idx * band_pixels;
                gc.convert_band(luma, lo, hi, gbuf, start..start + luma.len());
            }
            if let Some(dst_q) = q_chunks.as_mut().and_then(Iterator::next) {
                if hi < (255_u32 << 16) {
                    crate::pattern::quantize_row(luma, dst_q);
                } else {
                    lum_q_ok = false;
                }
            }
            for (acc, &cutoff) in cutoff_acc.iter_mut().zip(cutoffs) {
                if hi < cutoff {
                    continue;
                }
                if lo >= cutoff {
                    *acc = (*acc).min(lo);
                } else {
                    let m = luma
                        .iter()
                        .map(|&v| if v >= cutoff { v } else { u32::MAX })
                        .min()
                        .unwrap_or(u32::MAX);
                    *acc = (*acc).min(m);
                }
            }
        }
    }

    let cutoff_mins = cutoffs
        .iter()
        .copied()
        .zip(cutoff_acc.iter().map(|&m| (m != u32::MAX).then_some(m)))
        .collect();
    SerialPhotoReplay {
        frame_min,
        frame_max,
        cutoff_mins,
        block_ranges,
        lum_q_ok,
    }
}

/// Single-threaded fused YCbCr->RGB + dual-photometry luminance + block ranges + `i16` quantization
/// when two 8-bit photometries (e.g. `OfcomTable` and `BT.1886`) share the same `Frame`.
/// Converts YCbCr->RGB in L1D-local 2-row `SoA` strips and computes both luminance planes, 16×16
/// block ranges, `i16` quantized planes, and cutoff minima in one pass with pooled `block_ranges`.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "frame, two photometers with cutoffs, shared scratch, and dual output planes"
)]
pub(super) fn measure_dual_photo_plane_serial(
    frame: &Frame,
    photometer_a: &Photometer,
    cutoffs_a: &[u32],
    photometer_b: &Photometer,
    cutoffs_b: &[u32],
    codes_buf: &mut Vec<[u8; 3]>,
    lum_out_a: &mut [u32],
    mut lum_q_out_a: Option<&mut [i16]>,
    mut grey_out_a: Option<(&crate::pattern::GreyCodes, &mut crate::pattern::GreyCodeBuf)>,
    lum_out_b: &mut [u32],
    mut lum_q_out_b: Option<&mut [i16]>,
    mut grey_out_b: Option<(&crate::pattern::GreyCodes, &mut crate::pattern::GreyCodeBuf)>,
) -> (SerialPhotoReplay, SerialPhotoReplay) {
    let width = frame.width();
    let height = frame.height();
    let band_rows = crate::bands::BAND_ROWS;
    let block_cols = width.div_ceil(band_rows);
    let block_rows = height.div_ceil(band_rows);
    let mut block_ranges_a = take_serial_block_ranges(block_rows * block_cols);
    let mut block_ranges_b = take_serial_block_ranges(block_rows * block_cols);
    let mut frame_min_a = u32::MAX;
    let mut frame_max_a = 0_u32;
    let mut frame_min_b = u32::MAX;
    let mut frame_max_b = 0_u32;
    let mut cutoff_acc_a_inline = [u32::MAX; 8];
    let mut cutoff_acc_a_heap = Vec::new();
    let cutoff_acc_a: &mut [u32] = if cutoffs_a.len() <= cutoff_acc_a_inline.len() {
        &mut cutoff_acc_a_inline[..cutoffs_a.len()]
    } else {
        cutoff_acc_a_heap.resize(cutoffs_a.len(), u32::MAX);
        cutoff_acc_a_heap.as_mut_slice()
    };
    let mut cutoff_acc_b_inline = [u32::MAX; 8];
    let mut cutoff_acc_b_heap = Vec::new();
    let cutoff_acc_b: &mut [u32] = if cutoffs_b.len() <= cutoff_acc_b_inline.len() {
        &mut cutoff_acc_b_inline[..cutoffs_b.len()]
    } else {
        cutoff_acc_b_heap.resize(cutoffs_b.len(), u32::MAX);
        cutoff_acc_b_heap.as_mut_slice()
    };
    let mut lum_q_ok_a = lum_q_out_a.is_some();
    let mut lum_q_ok_b = lum_q_out_b.is_some();
    let band_pixels = width * band_rows;
    let mut q_chunks_a = lum_q_out_a.as_mut().map(|q| q.chunks_mut(band_pixels));
    let mut q_chunks_b = lum_q_out_b.as_mut().map(|q| q.chunks_mut(band_pixels));

    let used_soa = width > 0
        && height > 0
        && SERIAL_SOA_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let Some((max_a, max_b)) =
                fill_dual_replay_tables(photometer_a, photometer_b, &mut scratch)
            else {
                return false;
            };
            if max_a > i32::MAX as u32 || max_b > i32::MAX as u32 {
                return false;
            }
            let fused_qa = max_a < (255_u32 << 16) && q_chunks_a.is_some();
            let fused_qb = max_b < (255_u32 << 16) && q_chunks_b.is_some();
            let strip_rows = if matches!(frame.pixels(), Pixels::PlanarYCbCr8 { .. }) {
                2
            } else {
                band_rows
            };
            let mut need_cut_a = !cutoffs_a.is_empty();
            let mut need_cut_b = !cutoffs_b.is_empty();
            let SerialSoaScratch {
                r,
                g,
                b,
                dual_wr,
                dual_wg,
                dual_wb,
                ..
            } = &mut *scratch;
            for (band_idx, ((luma_a, block_row_a), (luma_b, block_row_b))) in lum_out_a
                .chunks_mut(band_pixels)
                .zip(block_ranges_a.chunks_mut(block_cols))
                .zip(
                    lum_out_b
                        .chunks_mut(band_pixels)
                        .zip(block_ranges_b.chunks_mut(block_cols)),
                )
                .enumerate()
            {
                block_row_a.fill((u32::MAX, 0_u32));
                block_row_b.fill((u32::MAX, 0_u32));
                let band_first_row = crate::bands::Bands::first_row(band_idx);
                let rows_in_band = luma_a.len() / width;
                let mut dst_q_a_band = q_chunks_a.as_mut().and_then(Iterator::next);
                let mut dst_q_b_band = q_chunks_b.as_mut().and_then(Iterator::next);
                let mut r_off = 0_usize;
                while r_off < rows_in_band {
                    let cur_rows = (rows_in_band - r_off).min(strip_rows);
                    let cur_px = cur_rows * width;
                    r.resize(cur_px, 0);
                    g.resize(cur_px, 0);
                    b.resize(cur_px, 0);
                    crate::conversion::rgb_band_into_8_soa(
                        frame,
                        band_first_row + r_off,
                        &mut r[..cur_px],
                        &mut g[..cur_px],
                        &mut b[..cur_px],
                    );
                    for s_row in 0..cur_rows {
                        let s_px = s_row * width;
                        let b_px = (r_off + s_row) * width;
                        let rr = &r[s_px..s_px + width];
                        let rg = &g[s_px..s_px + width];
                        let rb = &b[s_px..s_px + width];
                        let la_row = &mut luma_a[b_px..b_px + width];
                        let lb_row = &mut luma_b[b_px..b_px + width];
                        match (fused_qa, fused_qb) {
                            (true, true) => {
                                let qa_band =
                                    dst_q_a_band.as_deref_mut().expect("fused_qa has dst_q_a");
                                let qb_band =
                                    dst_q_b_band.as_deref_mut().expect("fused_qb has dst_q_b");
                                measure_dual_row_soa::<true, true>(
                                    dual_wr,
                                    dual_wg,
                                    dual_wb,
                                    rr,
                                    rg,
                                    rb,
                                    la_row,
                                    &mut qa_band[b_px..b_px + width],
                                    block_row_a,
                                    cutoffs_a,
                                    cutoff_acc_a,
                                    &mut need_cut_a,
                                    lb_row,
                                    &mut qb_band[b_px..b_px + width],
                                    block_row_b,
                                    cutoffs_b,
                                    cutoff_acc_b,
                                    &mut need_cut_b,
                                );
                            }
                            (true, false) => {
                                let qa_band =
                                    dst_q_a_band.as_deref_mut().expect("fused_qa has dst_q_a");
                                measure_dual_row_soa::<true, false>(
                                    dual_wr,
                                    dual_wg,
                                    dual_wb,
                                    rr,
                                    rg,
                                    rb,
                                    la_row,
                                    &mut qa_band[b_px..b_px + width],
                                    block_row_a,
                                    cutoffs_a,
                                    cutoff_acc_a,
                                    &mut need_cut_a,
                                    lb_row,
                                    &mut [],
                                    block_row_b,
                                    cutoffs_b,
                                    cutoff_acc_b,
                                    &mut need_cut_b,
                                );
                            }
                            (false, true) => {
                                let qb_band =
                                    dst_q_b_band.as_deref_mut().expect("fused_qb has dst_q_b");
                                measure_dual_row_soa::<false, true>(
                                    dual_wr,
                                    dual_wg,
                                    dual_wb,
                                    rr,
                                    rg,
                                    rb,
                                    la_row,
                                    &mut [],
                                    block_row_a,
                                    cutoffs_a,
                                    cutoff_acc_a,
                                    &mut need_cut_a,
                                    lb_row,
                                    &mut qb_band[b_px..b_px + width],
                                    block_row_b,
                                    cutoffs_b,
                                    cutoff_acc_b,
                                    &mut need_cut_b,
                                );
                            }
                            (false, false) => {
                                measure_dual_row_soa::<false, false>(
                                    dual_wr,
                                    dual_wg,
                                    dual_wb,
                                    rr,
                                    rg,
                                    rb,
                                    la_row,
                                    &mut [],
                                    block_row_a,
                                    cutoffs_a,
                                    cutoff_acc_a,
                                    &mut need_cut_a,
                                    lb_row,
                                    &mut [],
                                    block_row_b,
                                    cutoffs_b,
                                    cutoff_acc_b,
                                    &mut need_cut_b,
                                );
                            }
                        }
                    }
                    r_off += cur_rows;
                }
                let (lo_a, hi_a) = block_row_a
                    .iter()
                    .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                        (lo.min(b_lo), hi.max(b_hi))
                    });
                frame_min_a = frame_min_a.min(lo_a);
                frame_max_a = frame_max_a.max(hi_a);
                if let Some((gc, gbuf)) = grey_out_a.as_mut() {
                    let start = band_idx * band_pixels;
                    gc.convert_band(luma_a, lo_a, hi_a, gbuf, start..start + luma_a.len());
                }
                if !fused_qa && let Some(dst_q) = dst_q_a_band {
                    if hi_a < (255_u32 << 16) {
                        crate::pattern::quantize_row(luma_a, dst_q);
                    } else {
                        lum_q_ok_a = false;
                    }
                }
                let (lo_b, hi_b) = block_row_b
                    .iter()
                    .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                        (lo.min(b_lo), hi.max(b_hi))
                    });
                frame_min_b = frame_min_b.min(lo_b);
                frame_max_b = frame_max_b.max(hi_b);
                if let Some((gc, gbuf)) = grey_out_b.as_mut() {
                    let start = band_idx * band_pixels;
                    gc.convert_band(luma_b, lo_b, hi_b, gbuf, start..start + luma_b.len());
                }
                if !fused_qb && let Some(dst_q) = dst_q_b_band {
                    if hi_b < (255_u32 << 16) {
                        crate::pattern::quantize_row(luma_b, dst_q);
                    } else {
                        lum_q_ok_b = false;
                    }
                }
            }
            true
        });

    if !used_soa {
        let finish_band = |luma: &[u32],
                           block_row: &mut [(u32, u32)],
                           frame_min: &mut u32,
                           frame_max: &mut u32,
                           dst_q: Option<&mut [i16]>,
                           lum_q_ok: &mut bool,
                           cutoffs: &[u32],
                           cutoff_acc: &mut [u32],
                           grey_out: Option<&mut (
            &crate::pattern::GreyCodes,
            &mut crate::pattern::GreyCodeBuf,
        )>,
                           band_start: usize| {
            block_row.fill((u32::MAX, 0_u32));
            for row in luma.chunks_exact(width) {
                for (slot, chunk) in block_row.iter_mut().zip(row.chunks(band_rows)) {
                    let mut b_lo = slot.0;
                    let mut b_hi = slot.1;
                    for &v in chunk {
                        b_lo = b_lo.min(v);
                        b_hi = b_hi.max(v);
                    }
                    *slot = (b_lo, b_hi);
                }
            }
            let (lo, hi) = block_row
                .iter()
                .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                    (lo.min(b_lo), hi.max(b_hi))
                });
            *frame_min = (*frame_min).min(lo);
            *frame_max = (*frame_max).max(hi);
            if let Some((gc, gbuf)) = grey_out {
                gc.convert_band(luma, lo, hi, gbuf, band_start..band_start + luma.len());
            }
            if let Some(dst_q) = dst_q {
                if hi < (255_u32 << 16) {
                    crate::pattern::quantize_row(luma, dst_q);
                } else {
                    *lum_q_ok = false;
                }
            }
            for (acc, &cutoff) in cutoff_acc.iter_mut().zip(cutoffs) {
                if hi < cutoff {
                    continue;
                }
                if lo >= cutoff {
                    *acc = (*acc).min(lo);
                } else {
                    let m = luma
                        .iter()
                        .map(|&v| if v >= cutoff { v } else { u32::MAX })
                        .min()
                        .unwrap_or(u32::MAX);
                    *acc = (*acc).min(m);
                }
            }
        };

        for (band_idx, ((luma_a, block_row_a), (luma_b, block_row_b))) in lum_out_a
            .chunks_mut(band_pixels)
            .zip(block_ranges_a.chunks_mut(block_cols))
            .zip(
                lum_out_b
                    .chunks_mut(band_pixels)
                    .zip(block_ranges_b.chunks_mut(block_cols)),
            )
            .enumerate()
        {
            let first_row = crate::bands::Bands::first_row(band_idx);
            codes_buf.resize(luma_a.len(), [0_u8; 3]);
            crate::conversion::rgb_band_into_8(frame, first_row, codes_buf);
            let band_start = band_idx * band_pixels;
            photometer_a.replay_row(codes_buf, luma_a);
            finish_band(
                luma_a,
                block_row_a,
                &mut frame_min_a,
                &mut frame_max_a,
                q_chunks_a.as_mut().and_then(Iterator::next),
                &mut lum_q_ok_a,
                cutoffs_a,
                cutoff_acc_a,
                grey_out_a.as_mut(),
                band_start,
            );
            photometer_b.replay_row(codes_buf, luma_b);
            finish_band(
                luma_b,
                block_row_b,
                &mut frame_min_b,
                &mut frame_max_b,
                q_chunks_b.as_mut().and_then(Iterator::next),
                &mut lum_q_ok_b,
                cutoffs_b,
                cutoff_acc_b,
                grey_out_b.as_mut(),
                band_start,
            );
        }
    }

    let cutoff_mins_a = cutoffs_a
        .iter()
        .copied()
        .zip(cutoff_acc_a.iter().map(|&m| (m != u32::MAX).then_some(m)))
        .collect();
    let cutoff_mins_b = cutoffs_b
        .iter()
        .copied()
        .zip(cutoff_acc_b.iter().map(|&m| (m != u32::MAX).then_some(m)))
        .collect();
    (
        SerialPhotoReplay {
            frame_min: frame_min_a,
            frame_max: frame_max_a,
            cutoff_mins: cutoff_mins_a,
            block_ranges: block_ranges_a,
            lum_q_ok: lum_q_ok_a,
        },
        SerialPhotoReplay {
            frame_min: frame_min_b,
            frame_max: frame_max_b,
            cutoff_mins: cutoff_mins_b,
            block_ranges: block_ranges_b,
            lum_q_ok: lum_q_ok_b,
        },
    )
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
        let photometer = Arc::new(Photometer::new(
            model,
            self.format.bit_depth,
            colour.range,
            colour.primaries,
        ));
        self.photometries.push(PhotometryStage {
            model,
            saturated_red_in_bt709: reads_the_red_share_in_bt709(colour.primaries)
                .then(|| History::new(pixels)),
            photometer,
            red_is_within: [const { OnceLock::new() }; 2],
            grey_codes: OnceLock::new(),
            grey_code_pool: Arc::new(crate::pattern::GreyCodePool::default()),
            replay_grey_codes: None,
            luminance: History::new(pixels),
            lum_q_spares: Arc::new(Mutex::new(Vec::new())),
            block_ranges_in_use: VecDeque::new(),
            #[cfg(test)]
            new_block_range_buffers: 0,
            replay_lum_q: Vec::new(),
            replay_lum_q_valid: false,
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
            extrema: ExtremaVec::default(),
            transitions: Vec::new(),
            own_measures_origins: false,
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
            in_cells: None,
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
                self.photometries[photometry].watch_cutoff(stand_in.cutoff);
                // Keep `peer` for `detect_turns` split-masking, but skip `stand_in` when
                // this detection feeds a twin-child OR twin-parent counter in multi-standard
                // mode so startup frames don't materialize and break the twin pairing permanently.
                let feeds_twin_member = self.countings.len() > 4
                    && self.countings.iter().enumerate().any(|(ci, c)| {
                        c.detection == Detection::Luminance(index)
                            && (c.twin_parent.is_some()
                                || self.countings.iter().any(|o| o.twin_parent == Some(ci)))
                    });
                if !feeds_twin_member {
                    self.detections[stand_in.index].measures_origins |=
                        self.detections[index].measures_origins;
                    self.detections[index].stand_in = Some(stand_in);
                }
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
        self.refresh_measures_origins();
    }

    /// Materializes every active luminance detection stand-in so band-persistent
    /// batch execution can run immediately without waiting for the first bright frame.
    pub(super) fn materialize_detection_stand_ins(&mut self) {
        let mut any = false;
        for index in 0..self.detections.len() {
            let Some(stand_in) = self.detections[index].stand_in.take() else {
                continue;
            };
            any = true;
            if self.detections[index].luminance_transition == LuminanceTransition::AdjacentExtrema {
                let extrema = self.detections[stand_in.index].extrema.clone();
                self.detections[index].extrema = extrema;
            }
        }
        if any {
            self.refresh_measures_origins();
        }
    }

    fn refresh_measures_origins(&mut self) {
        for det in &mut self.detections {
            det.measures_origins = det.own_measures_origins;
        }
        for i in 0..self.detections.len() {
            if let Some(si) = self.detections[i].stand_in {
                self.detections[si.index].measures_origins |=
                    self.detections[i].own_measures_origins;
            }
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
            single_channel_stand_in: None,
            single_channel_detached: Vec::new(),
            distance,
            lookback,
            transitions: Vec::new(),
            any_transition: false,
            band_any: Vec::new(),
            transition_count: 0,
            dir_counts: None,
            against_black: false,
            pairs: Vec::new(),
            in_cells: None,
        });
        self.red_detections.len() - 1
    }

    /// Adds frame `number` as the newest to the code values and to every
    /// photometry stage, dropping the frames older than `keep_from`. Then
    /// converts each row of `frame` to R'G'B' once, keeps the code values,
    /// and measures luminance and the saturated-red flag under every
    /// photometric model.
    #[expect(
        clippy::too_many_lines,
        reason = "dual- and single-photometry band loops compute luminance, block extrema, and lum_q in one L1D pass"
    )]
    pub(super) fn measure_pattern_replay(&mut self, frame: &Frame, number: FrameNumber) -> bool {
        if frame.format().bit_depth.bits() != 8
            || !matches!(
                frame.pixels(),
                Pixels::PlanarYCbCr { .. } | Pixels::PlanarYCbCr8 { .. } | Pixels::PackedRgb(_)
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
        let height = frame.height();
        let block_cols = width.div_ceil(crate::bands::BAND_ROWS);
        let block_rows = height.div_ceil(crate::bands::BAND_ROWS);
        let active_photos: Vec<usize> = (0..self.photometries.len())
            .filter(|&pi| self.patterns.iter().any(|k| k.key.photometry == pi))
            .collect();
        let compute_band_stats = |photo: &Photometer,
                                  codes: &[[u8; 3]],
                                  luma: &mut [u32],
                                  prev: Option<&[u32]>,
                                  first: usize,
                                  cuts: &[CutoffTracker],
                                  block_row: &mut [(u32, u32)],
                                  lum_q: Option<&mut [i16]>,
                                  prev_q_valid: bool| {
            photo.replay_row(codes, luma);
            block_row.fill((u32::MAX, 0));
            for row in luma.chunks_exact(width) {
                for (slot, chunk) in block_row
                    .iter_mut()
                    .zip(row.chunks(crate::bands::BAND_ROWS))
                {
                    let mut b_lo = slot.0;
                    let mut b_hi = slot.1;
                    for &v in chunk {
                        b_lo = b_lo.min(v);
                        b_hi = b_hi.max(v);
                    }
                    *slot = (b_lo, b_hi);
                }
            }
            let (lo, hi) = block_row
                .iter()
                .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                    (lo.min(b_lo), hi.max(b_hi))
                });
            let same_lum = prev.is_some_and(|p| same(&p[first..][..luma.len()], luma));
            let q_ok = if let Some(dst_q) = lum_q
                && hi < (255_u32 << 16)
            {
                if !same_lum || !prev_q_valid {
                    crate::pattern::quantize_row(luma, dst_q);
                }
                true
            } else {
                false
            };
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
            (lo, hi, same_lum, mins, q_ok)
        };
        if active_photos.len() == 2 {
            let [p0, p1] = [active_photos[0], active_photos[1]];
            let (left, right) = self.photometries.split_at_mut(p1);
            let m0 = &mut left[p0];
            let m1 = &mut right[0];
            let can_q0 = m0.photometer.table().iter().all(|&v| v < (255_u32 << 16));
            let can_q1 = m1.photometer.table().iter().all(|&v| v < (255_u32 << 16));
            let prev_q0 = m0.replay_lum_q_valid;
            let prev_q1 = m1.replay_lum_q_valid;
            m0.luminance.start_frame(number, number - 1);
            m1.luminance.start_frame(number, number - 1);
            let (prev0, now0) = m0.luminance.previous_and_now_mut(number - 1);
            let (prev1, now1) = m1.luminance.previous_and_now_mut(number - 1);
            let blocks0 = Arc::make_mut(&mut m0.block_ranges);
            blocks0.resize(block_rows * block_cols, (u32::MAX, 0));
            let blocks1 = Arc::make_mut(&mut m1.block_ranges);
            blocks1.resize(block_rows * block_cols, (u32::MAX, 0));
            if can_q0 {
                m0.replay_lum_q.resize(now0.len(), 0);
            }
            if can_q1 {
                m1.replay_lum_q.resize(now1.len(), 0);
            }
            let photo0 = &m0.photometer;
            let photo1 = &m1.photometer;
            let cuts0 = &m0.cutoffs;
            let cuts1 = &m1.cutoffs;
            let band_pixels = width * crate::bands::BAND_ROWS;
            let mut q0_chunks = if can_q0 {
                Some(m0.replay_lum_q.chunks_mut(band_pixels))
            } else {
                None
            };
            let mut q1_chunks = if can_q1 {
                Some(m1.replay_lum_q.chunks_mut(band_pixels))
            } else {
                None
            };
            let jobs: Vec<_> = self
                .bands
                .of_mut(now0)
                .zip(self.bands.of_mut(now1))
                .zip(blocks0.chunks_mut(block_cols))
                .zip(blocks1.chunks_mut(block_cols))
                .enumerate()
                .map(|(band_idx, (((luma0, luma1), br0), br1))| {
                    let q0 = q0_chunks.as_mut().and_then(Iterator::next);
                    let q1 = q1_chunks.as_mut().and_then(Iterator::next);
                    (band_idx, luma0, luma1, br0, br1, q0, q1)
                })
                .collect();
            let bands = self.bands.run_scratch(
                jobs,
                Vec::<[u8; 3]>::new,
                |codes, (band_idx, luma0, luma1, br0, br1, q0, q1)| {
                    let first_row = crate::bands::Bands::first_row(band_idx);
                    let first = first_row * width;
                    codes.resize(luma0.len(), [0_u8; 3]);
                    crate::conversion::rgb_band_into_8(frame, first_row, codes);
                    (
                        compute_band_stats(
                            photo0, codes, luma0, prev0, first, cuts0, br0, q0, prev_q0,
                        ),
                        compute_band_stats(
                            photo1, codes, luma1, prev1, first, cuts1, br1, q1, prev_q1,
                        ),
                    )
                },
            );
            for (i, tracker) in m0.cutoffs.iter_mut().enumerate() {
                let m = bands.iter().map(|x| x.0.3[i]).min().unwrap_or(u32::MAX);
                tracker.frame_min_at_or_above = (m != u32::MAX).then_some(m);
                update_cutoff_min(tracker, m);
            }
            m0.frame_min_luminance = bands.iter().map(|x| x.0.0).min().unwrap_or(u32::MAX);
            m0.frame_max_luminance = bands.iter().map(|x| x.0.1).max().unwrap_or(0);
            m0.video_max_luminance = m0.video_max_luminance.max(m0.frame_max_luminance);
            m0.same_luminance_as_before = bands.iter().all(|x| x.0.2);
            m0.replay_lum_q_valid = can_q0 && bands.iter().all(|x| x.0.4);
            m0.note_levels();
            for (i, tracker) in m1.cutoffs.iter_mut().enumerate() {
                let m = bands.iter().map(|x| x.1.3[i]).min().unwrap_or(u32::MAX);
                tracker.frame_min_at_or_above = (m != u32::MAX).then_some(m);
                update_cutoff_min(tracker, m);
            }
            m1.frame_min_luminance = bands.iter().map(|x| x.1.0).min().unwrap_or(u32::MAX);
            m1.frame_max_luminance = bands.iter().map(|x| x.1.1).max().unwrap_or(0);
            m1.video_max_luminance = m1.video_max_luminance.max(m1.frame_max_luminance);
            m1.same_luminance_as_before = bands.iter().all(|x| x.1.2);
            m1.replay_lum_q_valid = can_q1 && bands.iter().all(|x| x.1.4);
            m1.note_levels();
            return true;
        }
        for pi in active_photos {
            let model = &mut self.photometries[pi];
            let can_q = model
                .photometer
                .table()
                .iter()
                .all(|&v| v < (255_u32 << 16));
            let prev_q = model.replay_lum_q_valid;
            model.luminance.start_frame(number, number - 1);
            let (prev, now) = model.luminance.previous_and_now_mut(number - 1);
            let blocks = Arc::make_mut(&mut model.block_ranges);
            blocks.resize(block_rows * block_cols, (u32::MAX, 0));
            if can_q {
                model.replay_lum_q.resize(now.len(), 0);
            }
            let photo = &model.photometer;
            let cuts = &model.cutoffs;
            let band_pixels = width * crate::bands::BAND_ROWS;
            let mut q_chunks = if can_q {
                Some(model.replay_lum_q.chunks_mut(band_pixels))
            } else {
                None
            };
            let jobs: Vec<_> = self
                .bands
                .of_mut(now)
                .zip(blocks.chunks_mut(block_cols))
                .enumerate()
                .map(|(band_idx, (luma, br))| {
                    let q = q_chunks.as_mut().and_then(Iterator::next);
                    (band_idx, luma, br, q)
                })
                .collect();
            let bands = self.bands.run_scratch(
                jobs,
                Vec::<[u8; 3]>::new,
                |codes, (band_idx, luma, br, q)| {
                    let first_row = crate::bands::Bands::first_row(band_idx);
                    let first = first_row * width;
                    codes.resize(luma.len(), [0_u8; 3]);
                    crate::conversion::rgb_band_into_8(frame, first_row, codes);
                    compute_band_stats(photo, codes, luma, prev, first, cuts, br, q, prev_q)
                },
            );
            for (i, tracker) in model.cutoffs.iter_mut().enumerate() {
                let m = bands.iter().map(|x| x.3[i]).min().unwrap_or(u32::MAX);
                tracker.frame_min_at_or_above = (m != u32::MAX).then_some(m);
                update_cutoff_min(tracker, m);
            }
            model.frame_min_luminance = bands.iter().map(|x| x.0).min().unwrap_or(u32::MAX);
            model.frame_max_luminance = bands.iter().map(|x| x.1).max().unwrap_or(0);
            model.video_max_luminance = model.video_max_luminance.max(model.frame_max_luminance);
            model.same_luminance_as_before = bands.iter().all(|x| x.2);
            model.replay_lum_q_valid = can_q && bands.iter().all(|x| x.4);
            model.note_levels();
        }
        true
    }

    pub(super) fn measure(&mut self, frame: &Frame, number: FrameNumber, keep_from: FrameNumber) {
        self.code_values.join_planes(&self.bands);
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
            CodeValueHistory::Planes(_) => unreachable!("{JOINED_FIRST}"),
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
            && self.code_values.of_bytes().is_some()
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
        self.refresh_measures_origins();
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
                    .map_or_else(|| frame_pixels(self.frame), Window::field_pixels);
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
            sc_stand_in: Option<usize>,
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
                unbroken: core::slice::IterMut<'a, red::Unbroken>,
            },
            Deferred,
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
                unbroken: &'a mut red::Unbroken,
            },
            Deferred,
        }
        struct FusedCountMeta {
            counting_idx: usize,
            detection: Detection,
            plan: BandRecordPlan,
            twin_parent_fused_pos: Option<usize>,
        }
        struct FusedTierMeta {
            rule_idx: usize,
            fused_count_pos: usize,
            twin_parent_fused_pos: Option<usize>,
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
            twin_detached: Vec<Option<&'a mut [u64]>>,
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

        if self.countings.iter().any(|s| s.counter.is_bitsliced()) {
            self.materialize_all_twins();
        }
        let twin_span = usize::try_from(number.saturating_sub(window_from))
            .unwrap_or(usize::MAX)
            .saturating_add(1);
        for ci in 0..self.countings.len() {
            let Some(pi) = self.countings[ci].twin_parent else {
                continue;
            };
            let child_det_ready = match self.countings[ci].detection {
                Detection::Luminance(di) => !was_standing_in[di],
                Detection::Red(_) => true,
            };
            let parent_det_ready = match self.countings[pi].detection {
                Detection::Luminance(di) => !was_standing_in[di],
                Detection::Red(_) => true,
            };
            let can_twin = (1..=26).contains(&twin_span)
                && self.countings[ci].stand_in.is_none()
                && self.countings[pi].stand_in.is_none()
                && count_merge_froms[ci].is_none()
                && count_merge_froms[pi].is_none()
                && [ci, pi].into_iter().all(|index| {
                    let counter = &self.countings[index].counter;
                    counter.stays_packed(number, window_from)
                })
                && child_det_ready
                && parent_det_ready;
            if !can_twin {
                if self.countings[ci].counter.is_initialized()
                    || self.countings[pi].counter.is_initialized()
                {
                    self.materialize_twin(ci);
                }
            } else if number >= 2 {
                self.countings[pi].counter.ensure_allocated(&self.bands);
                self.countings[ci].counter.ensure_allocated(&self.bands);
            }
        }

        self.code_values.join_planes(&self.bands);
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
                    d.extrema.resize(pixels);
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
        let deferred_ri_init = self.lazy_red_share.as_ref().map(|l| l.red_detection);
        for ri in 0..self.red_detections.len() {
            self.red_detections[ri].transitions.resize(pixels, None);
            let is_fresh_sc = matches!(
                self.red_detections[ri].gradual,
                Some(GradualRed::SingleChannel(ref legs)) if legs.is_empty()
            );
            if is_fresh_sc && self.red_detections[ri].test == RedTest::Own {
                let p_idx = self.red_detections[ri].photometry;
                let own_photo = &self.photometries[p_idx].photometer;
                let own_classes = red::light_classes_8(own_photo.table());
                let stand_in = (0..ri).find(|&peer| {
                    let pr = &self.red_detections[peer];
                    if pr.test != RedTest::Own
                        || !matches!(pr.gradual, Some(GradualRed::SingleChannel(_)))
                        || pr.single_channel_stand_in.is_some()
                    {
                        return false;
                    }
                    let peer_photo = &self.photometries[pr.photometry].photometer;
                    own_classes.is_some()
                        && own_classes == red::light_classes_8(peer_photo.table())
                        && own_photo.red_is_subset_of(peer_photo)
                });
                if let Some(peer) = stand_in {
                    self.red_detections[ri].single_channel_stand_in = Some(peer);
                    self.red_detections[ri].single_channel_detached = vec![false; num_bands];
                }
            }
            if let Some(gradual) = &mut self.red_detections[ri].gradual {
                match gradual {
                    GradualRed::SingleChannel(legs) => {
                        if legs.is_empty() {
                            legs.resize(pixels, red::ChannelLeg::default());
                            self.red_detections[ri].single_channel_active = (0..num_bands)
                                .map(|b| {
                                    let rows = crate::bands::BAND_ROWS
                                        .min(height - b * crate::bands::BAND_ROWS);
                                    vec![0_u64; (rows * width).div_ceil(64)]
                                })
                                .collect();
                        }
                    }
                    GradualRed::RedShare {
                        states,
                        last_dark,
                        unbroken,
                    } => {
                        if deferred_ri_init != Some(ri) && states.is_empty() {
                            states.init_eight_own(pixels, last_dark);
                            *last_dark = Vec::new();
                        }
                        unbroken.resize_with(num_bands, red::Unbroken::default);
                    }
                }
            }
        }
        let dual_photo_b_subset_of_a = num_photos == 2 && red_is_within(&self.photometries, 1, 0);
        let dual_photo_tables = (num_photos == 2)
            .then(|| {
                crate::photometry::DualPhotoTables::new(
                    &self.photometries[0].photometer,
                    &self.photometries[1].photometer,
                )
            })
            .flatten();
        let dual_photo_tables_ref = dual_photo_tables.as_ref();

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
                        .then(|| d.extrema.bands_mut(&self.bands)),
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
        let deferred_ri = self.lazy_red_share.as_ref().map(|l| l.red_detection);
        let mut red_state_iters = Vec::with_capacity(num_reds);
        let mut red_sc_detached_init: Vec<Vec<bool>> = Vec::with_capacity(num_reds);
        for (ri, r) in self.red_detections.iter_mut().enumerate() {
            red_metas.push(RedMeta {
                photometry: r.photometry,
                distance: r.distance,
                from: red_froms[ri],
                needs_count: red_needs_count[ri],
                sc_stand_in: r.single_channel_stand_in,
            });
            red_sc_detached_init.push(r.single_channel_detached.clone());
            red_tr_iters.push(self.bands.of_mut(&mut r.transitions));
            let state_iter = if deferred_ri == Some(ri) {
                RedBandIter::Deferred
            } else {
                match &mut r.gradual {
                    None => RedBandIter::Sampled,
                    Some(GradualRed::SingleChannel(legs)) => RedBandIter::SingleChannel {
                        legs: self.bands.of_mut(legs),
                        active: r.single_channel_active.iter_mut(),
                    },
                    Some(GradualRed::RedShare {
                        states, unbroken, ..
                    }) => match states {
                        red::ShareStates::EightOwn {
                            hot,
                            origins,
                            cold,
                            min_ratio,
                            block_max_ratio,
                            ..
                        } => {
                            block_max_ratio.fill(red::SHARE_BMR_UNINIT);
                            RedBandIter::RedShare8 {
                                hot: self.bands.of_mut(hot),
                                origins: self.bands.of_mut(origins),
                                cold: self.bands.of_mut(cold),
                                min_ratio: self.bands.of_mut(min_ratio),
                                unbroken: unbroken.iter_mut(),
                            }
                        }
                        _ => unreachable!("8-bit own-primaries red share uses EightOwn"),
                    },
                }
            };
            red_state_iters.push(state_iter);
        }

        // Split fusible `Admitter::All` counting stages, relaxed-tier run strengths, and
        // scene-change accumulators into per-band handles so they run while transitions,
        // origins and luminance remain hot in L1/L2 cache.
        let mut fused_count_metas: Vec<FusedCountMeta> = Vec::new();
        let mut fused_count_iters: Vec<std::vec::IntoIter<BandRing<'_>>> = Vec::new();
        let mut fused_twin_detached_iters: Vec<Option<core::slice::IterMut<'_, Vec<u64>>>> =
            Vec::new();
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
            let is_packed_direct =
                stage.counter.is_packed_direct_only() && !stage.counter.is_bitsliced();
            if let Some((plan, rings)) = stage.counter.prepare_fused_record(
                number,
                window_from,
                count_merge_froms[ci],
                &self.bands,
            ) {
                let twin_parent_fused_pos = stage
                    .twin_parent
                    .and_then(|pi| counting_to_fused[pi])
                    .filter(|_| {
                        (1..=26).contains(&twin_span)
                            && is_packed_direct
                            && plan.tracks_hist()
                            && rings.first().is_some_and(BandRing::is_packed_direct)
                    });
                assert_eq!(
                    stage.twin_parent.is_some(),
                    twin_parent_fused_pos.is_some(),
                    "a counter that shares runs takes the frame together with its parent"
                );
                counting_to_fused[ci] = Some(fused_count_metas.len());
                fused_count_metas.push(FusedCountMeta {
                    counting_idx: ci,
                    detection: stage.detection,
                    plan,
                    twin_parent_fused_pos,
                });
                fused_count_iters.push(rings.into_iter());
                fused_twin_detached_iters
                    .push(twin_parent_fused_pos.map(|_| stage.twin_detached.iter_mut()));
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
                        twin_parent_fused_pos: fused_count_metas[fused_count_pos]
                            .twin_parent_fused_pos,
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
                        unbroken,
                    } => RedBandSlice::RedShare8 {
                        unbroken: unbroken.next().expect("band exists"),
                        hot: hot.next().expect("band exists"),
                        origins: origins.next().expect("band exists"),
                        cold: cold.next().expect("band exists"),
                        min_ratio: min_ratio.next().expect("band exists"),
                    },
                    RedBandIter::Deferred => RedBandSlice::Deferred,
                };
                reds.push((tr, state));
            }
            let mut counts = Vec::with_capacity(num_fused_counts);
            for it in &mut fused_count_iters {
                counts.push(it.next().expect("band exists"));
            }
            let mut twin_detached = Vec::with_capacity(num_fused_counts);
            for it in &mut fused_twin_detached_iters {
                twin_detached.push(
                    it.as_mut()
                        .map(|iter| iter.next().expect("band exists").as_mut_slice()),
                );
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
                twin_detached,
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
        let red_sc_detached_init_ref = &red_sc_detached_init;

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
            let mut sc_detached = [true; 16];
            for (ri, init) in red_sc_detached_init_ref.iter().enumerate() {
                if ri < 16 && !init.is_empty() {
                    sc_detached[ri] = init[band];
                }
            }
            let mut earlier_scratch: Vec<&[u32]> = Vec::new();
            let mut red_earlier_scratch: Vec<RedPlanes<'_, [u8; 3]>> = Vec::new();
            let mut changed_mask_inline = [0_u64; 512];
            let mut changed_mask_heap = Vec::new();
            let band_blocks = len.div_ceil(64);
            let can_inline_tr_masks = plain.is_some() && band_blocks <= 512;
            let mut plain_tr_masks = [[0_u64; 512]; 2];
            let mut plain_tr_mask_ids: Option<[usize; 2]> = None;
            let can_inline_turns_masks = turns.is_some() && band_blocks <= 512;
            let mut turns_tr_masks = [[0_u64; 512]; 4];
            let mut turns_tr_mask_ids: [Option<usize>; 4] = [None; 4];
            let mut inline_scene_counts: Vec<(u64, u64)> = vec![(0, 0); fused_scene_metas_ref.len()];
            let mut inline_scene_done: Vec<bool> = vec![false; fused_scene_metas_ref.len()];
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
                if job.photos.len() == 2 && !s_same_code {
                    let [p0, p1] = &mut job.photos[..2] else {
                        unreachable!()
                    };
                    let m0 = &photo_metas_ref[0];
                    let m1 = &photo_metas_ref[1];
                    let res = m0
                        .photometer
                        .measure_strip_dual_own_8_with_blocks(
                            m1.photometer,
                            dual_photo_tables_ref.expect("has_fast_own_8 guarantees dual tables"),
                            dual_photo_b_subset_of_a,
                            s_now_code,
                            width,
                            changed_mask_opt,
                            &mut p0.0[off..off + slen],
                            &mut p0.1[off..off + slen],
                            p0.2,
                            m0.prev_lum.map(|pl| &pl[sfirst..][..slen]),
                            m0.prev_red.map(|pr| &pr[sfirst..][..slen]),
                            prev_band_any_red_ref[0][band],
                            &mut p1.0[off..off + slen],
                            &mut p1.1[off..off + slen],
                            p1.2,
                            m1.prev_lum.map(|pl| &pl[sfirst..][..slen]),
                            m1.prev_red.map(|pr| &pr[sfirst..][..slen]),
                            prev_band_any_red_ref[1][band],
                            &[],
                            &mut [],
                            &[],
                            &mut [],
                        )
                        .expect("has_fast_own_8 guarantees fast path");
                    for (pi, (s_max, s_any_red, s_same_lum)) in res.into_iter().enumerate() {
                        strip_photo_max[pi] = s_max;
                        strip_photo_red[pi] = s_any_red;
                        strip_photo_same_lum[pi] = s_same_lum;
                        photo_any_red[pi] |= s_any_red;
                        photo_same_lum[pi] &= s_same_lum;
                        if !photo_changed_exceeded[pi]
                            && let Some((limit, region_pixels)) = photo_burst_limit_ref[pi]
                            && let Some(prev_c) = s_prev_code
                            && let Some(b) = changed_bounds(
                                width,
                                first_row + row_off,
                                prev_c,
                                s_now_code,
                                photo_metas_ref[pi].table_256,
                                |cand| {
                                    let merged =
                                        photo_changed[pi].map_or(cand, |p| p.union(cand));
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
                } else {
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
                            let sred = prev_band_any_red_ref[pi][band]
                                && now_red.iter().any(|&flag| flag);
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
                                    let merged =
                                        photo_changed[pi].map_or(cand, |p| p.union(cand));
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
                                    unbroken,
                                } = stage
                                else {
                                    return None;
                                };
                                let meta = &red_metas_ref[ri];
                                let p_idx = meta.photometry;
                                let photo = &photo_metas_ref[p_idx];
                                let prev_red = photo.prev_red?;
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
                                        block_max_ratio: None,
                                        block_dark_mask: None,
                                        block_uv_mask: None,
                                        table: photo.table_256,
                                        flags: &job.photos[p_idx].1[off..off + slen],
                                        prev_flags: &prev_red[first + off..first + off + slen],
                                        flags_bits: None,
                                        prev_flags_bits: None,
                                        no_red_now: !s_any_red,
                                        no_red_prev: !prev_band_any_red_ref[p_idx][band],
                                        photometer: photo.photometer,
                                        distance: meta.distance,
                                        transitions: tr,
                                        rise: None,
                                        fall: None,
                                        restarts: unbroken.restarts_from(off),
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
                // Detach any single-channel red stand-in on this band before its peer updates
                // the current sub-strip if the peer photometry has any saturated red now or
                // on the preceding frame in this band.
                for ri in 0..num_reds {
                    if ri < 16
                        && !sc_detached[ri]
                        && let Some(peer) = red_metas_ref[ri].sc_stand_in
                    {
                        let peer_p = red_metas_ref[peer].photometry;
                        let peer_red_now = if peer_p < 4 {
                            strip_photo_red[peer_p]
                        } else {
                            photo_any_red[peer_p]
                        };
                        if peer_red_now || prev_band_any_red_ref[peer_p][band] {
                            let [peer_slot, child_slot] = job
                                .reds
                                .get_disjoint_mut([peer, ri])
                                .expect("distinct red stages");
                            if let (
                                RedBandSlice::SingleChannel {
                                    legs: p_legs,
                                    active: p_act,
                                },
                                RedBandSlice::SingleChannel {
                                    legs: c_legs,
                                    active: c_act,
                                },
                            ) = (&peer_slot.1, &mut child_slot.1)
                            {
                                c_legs.copy_from_slice(p_legs);
                                c_act.copy_from_slice(p_act);
                            }
                            sc_detached[ri] = true;
                        }
                    }
                }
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
                        RedBandSlice::Deferred => red::Detected::default(),
                        RedBandSlice::SingleChannel { legs, active } => {
                            if prev_red_band_any_ref[ri][band] {
                                tr.fill(None);
                            }
                            let any = if ri < 16
                                && rmeta.sc_stand_in.is_some()
                                && !sc_detached[ri]
                            {
                                false
                            } else if let (Some(prev_c), Some(prev_r)) = (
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
                                ..red::Detected::default()
                            }
                        }
                        RedBandSlice::RedShare8 {
                            hot,
                            origins,
                            cold,
                            min_ratio,
                            unbroken,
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
                                    unbroken.restarts_from(off),
                                )
                            } else {
                                false
                            };
                            if let Some(before) = s_prev_code {
                                unbroken.advance_planes(
                                    UnbrokenFrame {
                                        number,
                                        window_from,
                                        shares: RedShares {
                                            photometer: pmeta.photometer,
                                            test: RedTest::Own,
                                        },
                                        distance: rmeta.distance,
                                    },
                                    off..off + slen,
                                    before,
                                    now_planes,
                                    |i| Broken::of_8(hot[i], origins[i], cold[i]),
                                    |i| tr[i - off],
                                );
                            }
                            red::Detected {
                                any,
                                ..red::Detected::default()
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
                    red_detected[ri].include(found);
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
                    det_counted_inline[lim] = true;
                    let res = if let Some((look @ [trace, cut, wide], older)) = older {
                        grouped = Some(look);
                        det_counted_inline[trace] = true;
                        let [left, right, traced, limited, unlimited] = job
                            .dets
                            .get_disjoint_mut([lim, all, trace, cut, wide])
                            .expect("distinct detectors");
                        let buffers = [(lim, left), (all, right)].map(|(id, det)| TurningBand {
                            extrema: det
                                .0
                                .as_mut()
                                .expect("turning points")
                                .sub(off, off + slen),
                            transitions: &mut det.1.as_deref_mut().expect("transitions")
                                [off..off + slen],
                            origins: det.2.as_deref_mut().map(|o| &mut o[off..off + slen]),
                            clear: prev_det_band_any_ref[id][band],
                        });

                        let tr = &mut traced.1.as_deref_mut().expect("trace")[off..off + slen];
                        let ct = &mut limited.1.as_deref_mut().expect("cut")[off..off + slen];
                        let wt = &mut unlimited.1.as_deref_mut().expect("wide")[off..off + slen];
                        let mut to = traced.2.as_deref_mut().map(|o| &mut o[off..off + slen]);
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
                        let [lm, am, cm, wm] = &mut turns_tr_masks;
                        let (turns_masks_opt, mut cut_masks, mut wide_masks) =
                            if can_inline_turns_masks {
                                turns_tr_mask_ids =
                                    [Some(lim), Some(all), Some(cut), Some(wide)];
                                cm[blk_off..blk_off + sblocks].fill(0);
                                wm[blk_off..blk_off + sblocks].fill(0);
                                (
                                    Some([
                                        &mut lm[blk_off..blk_off + sblocks],
                                        &mut am[blk_off..blk_off + sblocks],
                                    ]),
                                    Some(&mut cm[blk_off..blk_off + sblocks]),
                                    Some(&mut wm[blk_off..blk_off + sblocks]),
                                )
                            } else {
                                (None, None, None)
                            };
                        let inline_scene_idx = fused_scene_metas_ref
                            .iter()
                            .position(|s| s.det_idx == wide);
                        let inline_scene_strength =
                            inline_scene_idx.map(|idx| fused_scene_metas_ref[idx].strength);
                        if let Some(idx) = inline_scene_idx {
                            inline_scene_done[idx] = true;
                        }
                        let mut lim_counts = det_counts[lim];
                        let out = detect_turns(
                            buffers,
                            s_split,
                            init_turns,
                            before,
                            s_now_lum,
                            changed_mask_opt,
                            turns_masks_opt,
                            &mut lim_counts,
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
                                if let Some(wm_s) = wide_masks.as_deref_mut() {
                                    wm_s[pixel >> 6] |= 1_u64 << (pixel & 63);
                                }
                                det_any[wide] = true;
                                if wide < 16 {
                                    strip_det_any[wide] = true;
                                }
                                if let (Some(s_idx), Some(strength)) =
                                    (inline_scene_idx, inline_scene_strength)
                                {
                                    match dir {
                                        Direction::Rising if strength.is_exceeded(origin, v) => {
                                            inline_scene_counts[s_idx].0 += 1;
                                        }
                                        Direction::Falling if strength.is_exceeded(v, origin) => {
                                            inline_scene_counts[s_idx].1 += 1;
                                        }
                                        _ => {}
                                    }
                                }
                                let dark = v.min(origin);
                                if dark < CUTOFF {
                                    ct[pixel] = Some(dir);
                                    if let Some(cm_s) = cut_masks.as_deref_mut() {
                                        cm_s[pixel >> 6] |= 1_u64 << (pixel & 63);
                                    }
                                    det_any[cut] = true;
                                    if cut < 16 {
                                        strip_det_any[cut] = true;
                                    }
                                } else if delta < dark.div_ceil(8) {
                                    return;
                                }
                                tr[pixel] = Some(dir);
                                if let Some(to_s) = to.as_deref_mut() {
                                    to_s[pixel] = origin;
                                }
                                det_any[trace] = true;
                                if trace < 16 {
                                    strip_det_any[trace] = true;
                                }
                                det_counts[trace][dir.index()] += 1;
                            },
                        );
                        det_counts[lim] = lim_counts;
                        out
                    } else {
                        let [left, right] =
                            job.dets.get_disjoint_mut(ids).expect("two detectors");
                        let buffers = [(lim, left), (all, right)].map(|(id, det)| TurningBand {
                            extrema: det
                                .0
                                .as_mut()
                                .expect("turning points")
                                .sub(off, off + slen),
                            transitions: &mut det.1.as_deref_mut().expect("transitions")
                                [off..off + slen],
                            origins: det.2.as_deref_mut().map(|o| &mut o[off..off + slen]),
                            clear: prev_det_band_any_ref[id][band],
                        });
                        let [lm, am, ..] = &mut turns_tr_masks;
                        let turns_masks_opt = if can_inline_turns_masks {
                            turns_tr_mask_ids[0] = Some(lim);
                            turns_tr_mask_ids[1] = Some(all);
                            Some([
                                &mut lm[blk_off..blk_off + sblocks],
                                &mut am[blk_off..blk_off + sblocks],
                            ])
                        } else {
                            None
                        };
                        detect_turns(
                            buffers,
                            s_split,
                            init_turns,
                            before,
                            s_now_lum,
                            changed_mask_opt,
                            turns_masks_opt,
                            &mut det_counts[lim],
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
                                    a.0.as_mut().expect("extrema").sub(off, off + slen),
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
                            ext.as_mut().expect("extrema present").sub(off, off + slen),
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
                                    d.0.as_mut().map(|s| s.sub(off, off + slen)),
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
                        && (!dmeta.measures_origins || det_metas_ref[peer_idx].measures_origins)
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

            let det_masks_of = |di: usize| -> Option<&[u64]> {
                plain_tr_mask_ids
                    .and_then(|[long_id, short_id]| {
                        if di == long_id {
                            Some(&plain_tr_masks[0][..band_blocks])
                        } else if di == short_id {
                            Some(&plain_tr_masks[1][..band_blocks])
                        } else {
                            None
                        }
                    })
                    .or_else(|| {
                        turns_tr_mask_ids
                            .iter()
                            .position(|&id| id == Some(di))
                            .map(|idx| &turns_tr_masks[idx][..band_blocks])
                    })
            };
            // Counters with twins and the tiers read the transitions as words of 64 pixels.
            let mut words: Vec<(Detection, DirectionWords)> = Vec::new();
            let of_twins = fused_count_metas_ref.iter().filter_map(|twin| {
                let parent = &fused_count_metas_ref[twin.twin_parent_fused_pos?];
                Some([parent.detection, twin.detection])
            });
            let of_tiers = fused_tier_metas_ref
                .iter()
                .map(|tier| Detection::Luminance(tier.det_idx));
            for detection in of_twins.flatten().chain(of_tiers) {
                if words.iter().any(|(known, _)| *known == detection) {
                    continue;
                }
                let (any, transitions, masks) = match detection {
                    Detection::Luminance(di) => (
                        det_any[di],
                        job.dets[di].1.as_deref().expect("active det transitions"),
                        det_masks_of(di),
                    ),
                    Detection::Red(ri) => (red_out[ri].0.any, &*job.reds[ri].0, None),
                };
                if any {
                    words.push((detection, DirectionWords::of(transitions, masks)));
                }
            }
            let words_of = |detection: Detection| {
                words
                    .iter()
                    .find(|(known, _)| *known == detection)
                    .map(|(_, words)| (words.rise.as_slice(), words.fall.as_slice()))
            };
            let no_words = vec![0_u64; band_blocks];
            let mut count_recorded: Vec<Option<Recorded>> =
                (0..fused_count_metas_ref.len()).map(|_| None).collect();
            for fc_idx in 0..fused_count_metas_ref.len() {
                let cmeta = &fused_count_metas_ref[fc_idx];
                if cmeta.twin_parent_fused_pos.is_some() {
                    continue;
                }
                let mut children = [0_usize; 4];
                let mut n_children = 0_usize;
                for (other, om) in fused_count_metas_ref.iter().enumerate() {
                    if om.twin_parent_fused_pos == Some(fc_idx) {
                        children[n_children] = other;
                        n_children += 1;
                    }
                }
                if n_children == 0 {
                    let (has_tr, tr_slice, tr_masks): (
                        bool,
                        &[Option<Direction>],
                        Option<&[u64]>,
                    ) = match cmeta.detection {
                        Detection::Luminance(di) => (
                            det_any[di],
                            job.dets[di].1.as_deref().expect("active det transitions"),
                            det_masks_of(di),
                        ),
                        Detection::Red(ri) => (red_out[ri].0.any, job.reds[ri].0, None),
                    };
                    if has_tr {
                        count_recorded[fc_idx] =
                            Some(job.counts[fc_idx].record(tr_slice, tr_masks, cmeta.plan));
                    }
                } else {
                    let of_parent = words_of(cmeta.detection);
                    let (left_c, right_c) = job.counts.split_at_mut(fc_idx + 1);
                    let parent_ring = &mut left_c[fc_idx];
                    let mut child_rings: Vec<&mut BandRing<'_>> = Vec::with_capacity(n_children);
                    let mut child_detached: Vec<&mut [u64]> = Vec::with_capacity(n_children);
                    let mut rem_c = right_c;
                    let mut rem_d = &mut job.twin_detached[fc_idx + 1..];
                    let mut base = fc_idx + 1;
                    for &child_idx in &children[..n_children] {
                        let rel = child_idx - base;
                        let (_, tail_c) = rem_c.split_at_mut(rel);
                        let (head_c, rest_c) =
                            tail_c.split_first_mut().expect("child count exists");
                        child_rings.push(head_c);
                        rem_c = rest_c;
                        let (_, tail_d) = rem_d.split_at_mut(rel);
                        let (head_d, rest_d) =
                            tail_d.split_first_mut().expect("child detached exists");
                        child_detached.push(head_d.as_deref_mut().expect("twin detached slice"));
                        rem_d = rest_d;
                        base = child_idx + 1;
                    }
                    let mut twin_bands: Vec<TwinBandBits<'_, '_, '_>> =
                        Vec::with_capacity(n_children);
                    for (&child, (ring, detached)) in
                        children.iter().zip(child_rings.into_iter().zip(child_detached))
                    {
                        let of_child = words_of(fused_count_metas_ref[child].detection);
                        let (rise, fall) = of_child.unwrap_or((&no_words, &no_words));
                        twin_bands.push(TwinBandBits {
                            ring,
                            rise,
                            fall,
                            any: of_child.is_some(),
                            nz_blocks: None,
                            known_same_inputs: false,
                            detached,
                        });
                    }
                    let (rise, fall) = of_parent.unwrap_or((&no_words, &no_words));
                    let mut dep_scratch = crate::flash::counting::TwinDepScratch::default();
                    parent_ring.record_twin_group_bits_into(
                        rise,
                        fall,
                        of_parent.is_some(),
                        0,
                        &mut twin_bands,
                        cmeta.plan,
                        &mut count_recorded,
                        fc_idx,
                        &children[..n_children],
                        &mut dep_scratch,
                    );
                }
            }

            for (ft_idx, t_slots) in job.tiers.iter_mut().enumerate() {
                let tmeta = &fused_tier_metas_ref[ft_idx];
                let Some((rise, fall)) = words_of(Detection::Luminance(tmeta.det_idx)) else {
                    continue;
                };
                let org_slice = job.dets[tmeta.det_idx].2.as_deref().expect("det org");
                let lum_slice: &[u32] = job.photos[tmeta.photometry_idx].0;
                let (place0, uniform) = job.counts[tmeta.fused_count_pos].place0_and_uniform();
                let parent_place0 = tmeta.twin_parent_fused_pos.map(|parent_pos| {
                    let (p_heads, p_uni) = job.counts[parent_pos].place0_and_uniform();
                    let detached = job.twin_detached[tmeta.fused_count_pos]
                        .as_deref()
                        .expect("twin detached slice");
                    (p_heads, p_uni, detached, 0)
                });
                t_slots.2.fill(0);
                RunStrengths::record_band_bits(
                    tmeta.limit,
                    t_slots.0,
                    t_slots.1,
                    rise,
                    fall,
                    None,
                    org_slice,
                    lum_slice,
                    place0,
                    uniform,
                    parent_place0,
                    number,
                    None,
                );
            }

            let mut scene_counts = Vec::with_capacity(fused_scene_metas_ref.len());
            for (s_idx, smeta) in fused_scene_metas_ref.iter().enumerate() {
                if inline_scene_done[s_idx] {
                    scene_counts.push(inline_scene_counts[s_idx]);
                } else if det_any[smeta.det_idx] {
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
                sc_detached,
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
            red_summary,
            sc_band_detached,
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
            stage.record_summary(number, red_summary[ri]);
            if ri < 16 && stage.single_channel_stand_in.is_some() {
                stage
                    .single_channel_detached
                    .clone_from(&sc_band_detached[ri]);
            }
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
            && (!self.detections[index].measures_origins
                || self.detections[peer.index].measures_origins)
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
                for ((a, b), mask) in dst
                    .extrema
                    .bands_mut(&self.bands)
                    .zip(left[peer.index].extrema.bands(&self.bands))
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

    pub(super) fn materialize_single_channel_stand_ins(&mut self) {
        let width = self.bands.width();
        let band_pixels = width * crate::bands::BAND_ROWS;
        for ri in 0..self.red_detections.len() {
            let Some(peer) = self.red_detections[ri].single_channel_stand_in else {
                continue;
            };
            let detached = core::mem::take(&mut self.red_detections[ri].single_channel_detached);
            let [peer_stage, child_stage] = self
                .red_detections
                .get_disjoint_mut([peer, ri])
                .expect("distinct red stages");
            if let (
                Some(GradualRed::SingleChannel(p_legs)),
                Some(GradualRed::SingleChannel(c_legs)),
            ) = (&peer_stage.gradual, &mut child_stage.gradual)
            {
                for (band, &was_detached) in detached.iter().enumerate() {
                    if was_detached {
                        continue;
                    }
                    let first = band * band_pixels;
                    let end = (first + band_pixels).min(c_legs.len());
                    c_legs[first..end].copy_from_slice(&p_legs[first..end]);
                    child_stage.single_channel_active[band]
                        .copy_from_slice(&peer_stage.single_channel_active[band]);
                }
            }
            child_stage.single_channel_stand_in = None;
        }
    }

    fn detect_red_transitions(&mut self, number: FrameNumber) {
        self.materialize_single_channel_stand_ins();
        let deferred_ri = self.lazy_red_share.as_ref().map(|l| l.red_detection);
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
                    deferred_ri,
                );
            }
            CodeValueHistory::Planes(_) => unreachable!("{JOINED_FIRST}"),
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
                    deferred_ri,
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
    deferred_ri: Option<usize>,
) {
    for (ri, stage) in red_detections.iter_mut().enumerate() {
        stage.band_any.clear();
        stage.transition_count = 0;
        stage.dir_counts = None;
        if deferred_ri == Some(ri) {
            stage.any_transition = false;
            continue;
        }
        if same_code_values {
            if stage.any_transition {
                stage.transitions.fill(None);
                stage.any_transition = false;
            }
            continue;
        }
        let from = oldest_frame_compared(clock, stage.lookback);
        let window_from = clock.oldest_within(COUNTING_WINDOW, Edge::Outside);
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
                    [number, window_from],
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
                    let counts = bands.run(bands.of(&stage.transitions).collect(), |band| {
                        count_directions(band)
                    });
                    let mut dirs = [0_usize; 2];
                    for d in counts {
                        dirs[0] += d[0];
                        dirs[1] += d[1];
                    }
                    stage.transition_count = dirs[0] + dirs[1];
                    stage.dir_counts = Some(dirs);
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
            let counts = bands.run(bands.of(&stage.transitions).collect(), |band| {
                count_directions(band)
            });
            let mut dirs = [0_usize; 2];
            for d in counts {
                dirs[0] += d[0];
                dirs[1] += d[1];
            }
            stage.transition_count = dirs[0] + dirs[1];
            stage.dir_counts = Some(dirs);
        }
        let mut summary = red::Detected::default();
        for band in detected {
            summary.include(band);
        }
        stage.record_summary(number, summary);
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
    [number, window_from]: [FrameNumber; 2],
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
        GradualRed::RedShare {
            states,
            last_dark,
            unbroken,
        } => detect_red_share(
            [number, window_from],
            states,
            last_dark,
            unbroken,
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
    clippy::too_many_lines,
    reason = "frame number, share state, darkness history, before/now planes, shares, distance, output and bands, for both widths of state"
)]
fn detect_red_share<C: CodeValues>(
    [number, window_from]: [FrameNumber; 2],
    states: &mut red::ShareStates,
    last_dark: &mut Vec<FrameNumber>,
    unbroken: &mut Vec<red::Unbroken>,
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
    unbroken.resize_with(bands.of(now.code_values).count(), red::Unbroken::default);
    let frame = UnbrokenFrame {
        number,
        window_from,
        shares,
        distance,
    };
    match states {
        red::ShareStates::Empty => Vec::new(),
        red::ShareStates::EightOwn {
            hot,
            origins,
            cold,
            min_ratio,
            block_max_ratio,
            ..
        } => {
            block_max_ratio.fill(red::SHARE_BMR_UNINIT);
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
                .zip(bands.of_mut(transitions).zip(unbroken))
                .enumerate()
                .collect();
            bands.run(
                jobs,
                |(band, ((((hot, origins), cold), min_ratio), (transitions, unbroken)))| {
                    let first = band * band_pixels;
                    let pixels = hot.len();
                    let before = before_planes.band(first, pixels);
                    let now = now_planes.band(first, pixels);
                    let found = red::detect_share_extrema_8_own(
                        number,
                        hot,
                        origins,
                        cold,
                        min_ratio,
                        before,
                        now,
                        table,
                        no_red_now,
                        shares.photometer,
                        distance,
                        None,
                        transitions,
                        unbroken.restarts_from(0),
                    );
                    unbroken.advance_planes(
                        frame,
                        0..pixels,
                        before.code_values,
                        now,
                        |i| Broken::of_8(hot[i], origins[i], cold[i]),
                        |i| transitions[i],
                    );
                    found
                },
            )
        }
        red::ShareStates::General(states) => {
            let band_pixels = bands.width() * crate::bands::BAND_ROWS;
            let jobs = bands
                .of_mut(states)
                .zip(bands.of_mut(transitions).zip(unbroken))
                .enumerate()
                .collect();
            bands.run(jobs, |(band, (states, (transitions, unbroken)))| {
                let pixels = states.len();
                let before = before.band(band * band_pixels, pixels);
                let now = now.band(band * band_pixels, pixels);
                let found = red::detect_share_extrema(
                    number,
                    states,
                    before,
                    now,
                    shares,
                    distance,
                    transitions,
                    unbroken.restarts_from(0),
                );
                unbroken.advance_planes(
                    frame,
                    0..pixels,
                    before.code_values,
                    now,
                    |i| Broken::of(&states[i]),
                    |i| transitions[i],
                );
                found
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use super::{CodeValueHistory, planes_of};
    use crate::analysis::Analyzer;
    use crate::bands::Bands;
    use crate::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use crate::conversion::CodeValues;
    use crate::flash::detection::Direction;
    use crate::flash::history::History;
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
    fn joined_planes_are_the_code_values_that_were_split() {
        let (width, height) = (24, 40);
        let threads = NonZeroUsize::new(3).expect("3 threads");
        let bands = Bands::with_threads(width, threads).expect("3 threads start");
        let value = |number: usize, pixel: usize, channel: usize| {
            u8::try_from((number * 89 + pixel * 7 + channel * 101) % 251).expect("a byte")
        };
        let frame = |number: usize| -> Vec<[u8; 3]> {
            (0..width * height)
                .map(|pixel| [0, 1, 2].map(|channel| value(number, pixel, channel)))
                .collect()
        };
        let mut history = History::new(width * height);
        for number in 1..=2_usize {
            history.push_plane(u32::try_from(number).unwrap(), 1, Arc::new(frame(number)));
        }
        history.repeat_frame(3, 1);
        let mut codes = CodeValueHistory::Eight(history);
        for _ in 0..2 {
            codes.split_into_planes(&bands);
            let CodeValueHistory::Planes(history) = &codes else {
                panic!("not split");
            };
            for (number, shown) in [(1, 1), (2, 2), (3, 2)] {
                let planes = planes_of(history.frame_slice(number).expect("kept"));
                for (channel, plane) in planes.iter().enumerate() {
                    assert_eq!(plane.len(), width * height);
                    assert!(
                        (0..plane.len()).all(|pixel| plane[pixel] == value(shown, pixel, channel)),
                        "frame {number}, channel {channel}"
                    );
                }
            }
            codes.join_planes(&bands);
            let CodeValueHistory::Eight(history) = &codes else {
                panic!("not joined");
            };
            for (number, shown) in [(1, 1), (2, 2), (3, 2)] {
                assert_eq!(history.frame_slice(number), Some(&frame(shown)[..]));
            }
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

    fn reference_serial_photo(
        frame: &Frame,
        photometer: &crate::photometry::Photometer,
        cutoffs: &[u32],
        want_q: bool,
    ) -> (Vec<u32>, Vec<i16>, super::SerialPhotoReplay) {
        let width = frame.width();
        let height = frame.height();
        let band_rows = crate::bands::BAND_ROWS;
        let block_cols = width.div_ceil(band_rows);
        let block_rows = height.div_ceil(band_rows);
        let pixels = width * height;
        let mut lum_out = vec![0_u32; pixels];
        let mut lum_q_out = vec![0_i16; if want_q { pixels } else { 0 }];
        let mut block_ranges = vec![(u32::MAX, 0_u32); block_rows * block_cols];
        let mut frame_min = u32::MAX;
        let mut frame_max = 0_u32;
        let mut cutoff_acc = vec![u32::MAX; cutoffs.len()];
        let mut lum_q_ok = want_q;
        let mut codes_buf = Vec::new();
        let band_pixels = width * band_rows;
        let mut q_chunks = want_q.then(|| lum_q_out.chunks_mut(band_pixels));

        for (band_idx, (luma, block_row)) in lum_out
            .chunks_mut(band_pixels)
            .zip(block_ranges.chunks_mut(block_cols))
            .enumerate()
        {
            let first_row = crate::bands::Bands::first_row(band_idx);
            codes_buf.resize(luma.len(), [0_u8; 3]);
            crate::conversion::rgb_band_into_8(frame, first_row, &mut codes_buf);
            photometer.replay_row(&codes_buf, luma);
            for row in luma.chunks_exact(width) {
                for (slot, chunk) in block_row.iter_mut().zip(row.chunks(band_rows)) {
                    let mut b_lo = slot.0;
                    let mut b_hi = slot.1;
                    for &v in chunk {
                        b_lo = b_lo.min(v);
                        b_hi = b_hi.max(v);
                    }
                    *slot = (b_lo, b_hi);
                }
            }
            let (lo, hi) = block_row
                .iter()
                .fold((u32::MAX, 0_u32), |(lo, hi), &(b_lo, b_hi)| {
                    (lo.min(b_lo), hi.max(b_hi))
                });
            frame_min = frame_min.min(lo);
            frame_max = frame_max.max(hi);
            if let Some(dst_q) = q_chunks.as_mut().and_then(Iterator::next) {
                if hi < (255_u32 << 16) {
                    crate::pattern::quantize_row(luma, dst_q);
                } else {
                    lum_q_ok = false;
                }
            }
            for (acc, &cutoff) in cutoff_acc.iter_mut().zip(cutoffs) {
                if hi < cutoff {
                    continue;
                }
                if lo >= cutoff {
                    *acc = (*acc).min(lo);
                } else {
                    let m = luma
                        .iter()
                        .map(|&v| if v >= cutoff { v } else { u32::MAX })
                        .min()
                        .unwrap_or(u32::MAX);
                    *acc = (*acc).min(m);
                }
            }
        }
        let cutoff_mins = cutoffs
            .iter()
            .copied()
            .zip(cutoff_acc.into_iter().map(|m| (m != u32::MAX).then_some(m)))
            .collect();
        (
            lum_out,
            lum_q_out,
            super::SerialPhotoReplay {
                frame_min,
                frame_max,
                cutoff_mins,
                block_ranges,
                lum_q_ok,
            },
        )
    }

    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "differential test covering all primaries, formats, dimensions, cutoffs, and q modes"
    )]
    fn fused_serial_photo_and_dual_replay_match_reference_bit_exact() {
        use crate::photometry::{LUMINANCE_UNITS_PER_CD_M2, Photometer, PhotometricModel};

        let unit = LUMINANCE_UNITS_PER_CD_M2;
        let time_base = TimeBase::new(1, 30).expect("30 fps");
        let all_primaries = [
            Primaries::Bt709,
            Primaries::Bt601Line525,
            Primaries::Bt601Line625,
            Primaries::Bt2020,
            Primaries::P3D65,
            Primaries::P3Cinema,
        ];
        let cutoffs_many: Vec<u32> = [0, 5, 20, 40, 80, 120, 160, 180, 199, 250]
            .into_iter()
            .map(|c| c * unit)
            .collect();
        let cutoffs_short: Vec<u32> = [20 * unit, 160 * unit].to_vec();

        // 1. All 6 Primaries x PlanarYCbCr8 4:2:0 and PackedRgb8, aligned and unaligned sizes.
        for (idx, primaries) in all_primaries.into_iter().enumerate() {
            let (width, height, is_ycbcr) = match idx % 3 {
                0 => (64_usize, 48_usize, true),
                1 => (38_usize, 34_usize, true),
                _ => (37_usize, 35_usize, false),
            };
            let format = FrameFormat {
                width: u32::try_from(width).expect("width"),
                height: u32::try_from(height).expect("height"),
                bit_depth: BitDepth::new(8).expect("8 bits"),
                colour: ColourDescription {
                    primaries,
                    transfer: Transfer::SdrVideo,
                    matrix: if is_ycbcr {
                        Matrix::Bt709
                    } else {
                        Matrix::Identity
                    },
                    range: Range::Narrow,
                },
                field_order: FieldOrder::Progressive,
            };
            let pixels = if is_ycbcr {
                let mut y = vec![0_u8; width * height];
                for (i, slot) in y.iter_mut().enumerate() {
                    *slot = u8::try_from(16 + ((i * 37 + idx * 13) % 220)).expect("luma in u8");
                }
                let cw = width.div_ceil(2);
                let ch = height.div_ceil(2);
                let mut cb = vec![0_u8; cw * ch];
                let mut cr = vec![0_u8; cw * ch];
                for i in 0..(cw * ch) {
                    cb[i] = u8::try_from(48 + ((i * 29 + idx * 7) % 160)).expect("cb in u8");
                    cr[i] = u8::try_from(48 + ((i * 53 + idx * 11) % 160)).expect("cr in u8");
                }
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y,
                    cb,
                    cr,
                }
            } else {
                let mut rgb = vec![0_u16; width * height * 3];
                for (i, slot) in rgb.iter_mut().enumerate() {
                    *slot = u16::try_from((i * 41 + idx * 19) & 0xFF).expect("rgb in u16");
                }
                Pixels::PackedRgb(rgb)
            };
            let frame = Frame::new(format, Timestamp { pts: 0, time_base }, pixels).expect("frame");
            let photo_a = Photometer::new(
                PhotometricModel::OfcomTable,
                BitDepth::new(8).expect("8 bits"),
                Range::Narrow,
                primaries,
            );
            let photo_b = Photometer::new(
                PhotometricModel::Bt1886,
                BitDepth::new(8).expect("8 bits"),
                Range::Narrow,
                primaries,
            );
            let ca = if idx % 2 == 0 {
                &cutoffs_many
            } else {
                &cutoffs_short
            };
            let cb: &[u32] = if idx % 2 == 0 { &cutoffs_short } else { &[] };

            for (want_qa, want_qb) in [(true, true), (true, false), (false, true), (false, false)] {
                let (ref_lum_a, ref_q_a, ref_rep_a) =
                    reference_serial_photo(&frame, &photo_a, ca, want_qa);
                let (ref_lum_b, ref_q_b, ref_rep_b) =
                    reference_serial_photo(&frame, &photo_b, cb, want_qb);

                let mut codes = Vec::new();
                let mut lum_a = vec![0_u32; width * height];
                let mut lum_b = vec![0_u32; width * height];
                let mut q_a = vec![0_i16; width * height];
                let mut q_b = vec![0_i16; width * height];
                let grey_a = crate::pattern::GreyCodes::new(photo_a.grey_levels());
                let grey_b = crate::pattern::GreyCodes::new(photo_b.grey_levels());
                let mut gbuf_a = crate::pattern::GreyCodeBuf::U8(vec![0; width * height]);
                let mut gbuf_b = crate::pattern::GreyCodeBuf::U8(vec![0; width * height]);
                let (got_a, got_b) = super::measure_dual_photo_plane_serial(
                    &frame,
                    &photo_a,
                    ca,
                    &photo_b,
                    cb,
                    &mut codes,
                    &mut lum_a,
                    want_qa.then_some(q_a.as_mut_slice()),
                    Some((&grey_a, &mut gbuf_a)),
                    &mut lum_b,
                    want_qb.then_some(q_b.as_mut_slice()),
                    Some((&grey_b, &mut gbuf_b)),
                );
                let crate::pattern::GreyCodeBuf::U8(actual_first_grey) = gbuf_a else {
                    panic!("expected u8 grey buffer");
                };
                let crate::pattern::GreyCodeBuf::U8(actual_second_grey) = gbuf_b else {
                    panic!("expected u8 grey buffer");
                };
                let expected_first_grey: Vec<u8> = ref_lum_a
                    .iter()
                    .map(|&v| u8::try_from(grey_a.code(v)).expect("u8 code"))
                    .collect();
                let expected_second_grey: Vec<u8> = ref_lum_b
                    .iter()
                    .map(|&v| u8::try_from(grey_b.code(v)).expect("u8 code"))
                    .collect();
                assert_eq!(
                    actual_first_grey, expected_first_grey,
                    "{primaries:?} dual grey_a"
                );
                assert_eq!(
                    actual_second_grey, expected_second_grey,
                    "{primaries:?} dual grey_b"
                );
                assert_eq!(lum_a, ref_lum_a, "{primaries:?} dual lum_a");
                assert_eq!(lum_b, ref_lum_b, "{primaries:?} dual lum_b");
                assert_eq!(got_a.frame_min, ref_rep_a.frame_min);
                assert_eq!(got_a.frame_max, ref_rep_a.frame_max);
                assert_eq!(got_a.cutoff_mins, ref_rep_a.cutoff_mins);
                assert_eq!(got_a.block_ranges, ref_rep_a.block_ranges);
                assert_eq!(got_a.lum_q_ok, ref_rep_a.lum_q_ok);
                assert_eq!(got_b.frame_min, ref_rep_b.frame_min);
                assert_eq!(got_b.frame_max, ref_rep_b.frame_max);
                assert_eq!(got_b.cutoff_mins, ref_rep_b.cutoff_mins);
                assert_eq!(got_b.block_ranges, ref_rep_b.block_ranges);
                assert_eq!(got_b.lum_q_ok, ref_rep_b.lum_q_ok);
                if want_qa && got_a.lum_q_ok {
                    assert_eq!(q_a, ref_q_a, "{primaries:?} dual q_a");
                }
                if want_qb && got_b.lum_q_ok {
                    assert_eq!(q_b, ref_q_b, "{primaries:?} dual q_b");
                }

                // Also verify single-photometry serial path matches reference bit-for-bit.
                let mut lum_s = vec![0_u32; width * height];
                let mut q_s = vec![0_i16; width * height];
                let mut gbuf_s = crate::pattern::GreyCodeBuf::U8(vec![0; width * height]);
                let got_s = super::measure_photo_plane_serial(
                    &frame,
                    &photo_a,
                    ca,
                    &mut codes,
                    &mut lum_s,
                    want_qa.then_some(q_s.as_mut_slice()),
                    Some((&grey_a, &mut gbuf_s)),
                );
                let crate::pattern::GreyCodeBuf::U8(single_grey_vec) = gbuf_s else {
                    panic!("expected u8 grey buffer");
                };
                assert_eq!(
                    single_grey_vec, expected_first_grey,
                    "{primaries:?} single grey"
                );
                assert_eq!(lum_s, ref_lum_a, "{primaries:?} single lum");
                assert_eq!(got_s.frame_min, ref_rep_a.frame_min);
                assert_eq!(got_s.frame_max, ref_rep_a.frame_max);
                assert_eq!(got_s.cutoff_mins, ref_rep_a.cutoff_mins);
                assert_eq!(got_s.block_ranges, ref_rep_a.block_ranges);
                assert_eq!(got_s.lum_q_ok, ref_rep_a.lum_q_ok);
                if want_qa && got_s.lum_q_ok {
                    assert_eq!(q_s, ref_q_a, "{primaries:?} single q");
                }
            }
        }

        // 2. HDR PQ 8-bit where max luminance >= 255 cd/m^2 sets lum_q_ok = false.
        let pq_format = FrameFormat {
            width: 34,
            height: 20,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt2020,
                transfer: Transfer::Pq,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut pq_rgb = vec![10_u16; 34 * 20 * 3];
        // Bright pixel exceeding 255 cd/m^2 under PQ in the second band.
        let hot = (18 * 34 + 5) * 3;
        pq_rgb[hot] = 220;
        pq_rgb[hot + 1] = 220;
        pq_rgb[hot + 2] = 220;
        let pq_frame = Frame::new(
            pq_format,
            Timestamp { pts: 0, time_base },
            Pixels::PackedRgb(pq_rgb),
        )
        .expect("pq frame");
        let pq_photo = Photometer::new(
            PhotometricModel::Pq,
            BitDepth::new(8).expect("8 bits"),
            Range::Full,
            Primaries::Bt2020,
        );
        let sdr_photo = Photometer::new(
            PhotometricModel::Bt1886,
            BitDepth::new(8).expect("8 bits"),
            Range::Full,
            Primaries::Bt2020,
        );
        let (ref_pq_lum, _, ref_pq) =
            reference_serial_photo(&pq_frame, &pq_photo, &[160 * unit], true);
        let (ref_sdr_lum, ref_sdr_q, ref_sdr) =
            reference_serial_photo(&pq_frame, &sdr_photo, &[160 * unit], true);
        assert!(!ref_pq.lum_q_ok, "PQ peak must disable i16 quantization");
        let mut codes = Vec::new();
        let mut lum_a = vec![0_u32; 34 * 20];
        let mut lum_b = vec![0_u32; 34 * 20];
        let mut q_a = vec![0_i16; 34 * 20];
        let mut q_b = vec![0_i16; 34 * 20];
        let (got_pq, got_sdr) = super::measure_dual_photo_plane_serial(
            &pq_frame,
            &pq_photo,
            &[160 * unit],
            &sdr_photo,
            &[160 * unit],
            &mut codes,
            &mut lum_a,
            Some(&mut q_a),
            None,
            &mut lum_b,
            Some(&mut q_b),
            None,
        );
        assert_eq!(lum_a, ref_pq_lum);
        assert_eq!(got_pq.frame_min, ref_pq.frame_min);
        assert_eq!(got_pq.frame_max, ref_pq.frame_max);
        assert_eq!(got_pq.cutoff_mins, ref_pq.cutoff_mins);
        assert_eq!(got_pq.block_ranges, ref_pq.block_ranges);
        assert!(!got_pq.lum_q_ok);
        assert_eq!(lum_b, ref_sdr_lum);
        assert_eq!(q_b, ref_sdr_q);
        assert_eq!(got_sdr.frame_min, ref_sdr.frame_min);
        assert_eq!(got_sdr.frame_max, ref_sdr.frame_max);
        assert_eq!(got_sdr.cutoff_mins, ref_sdr.cutoff_mins);
        assert_eq!(got_sdr.block_ranges, ref_sdr.block_ranges);
        assert!(got_sdr.lum_q_ok);
    }

    #[test]
    fn serial_block_range_pool_recycles_cleanly_across_install_precomputed_replay() {
        use std::sync::Arc;

        let width = 32_usize;
        let height = 32_usize;
        let format = FrameFormat {
            width: u32::try_from(width).expect("width"),
            height: u32::try_from(height).expect("height"),
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let time_base = TimeBase::new(1, 30).expect("30 fps");
        let mut analyzer =
            Analyzer::new(&[ITU_R_BT1702_3], ViewingCondition::Default, format).expect("analyzer");
        let photo = Arc::clone(&analyzer.photometries[0].photometer);
        let mut codes = Vec::new();

        // Seed a dirty sentinel buffer into the pool so reuse must overwrite every slot cleanly.
        let expected_blocks = height.div_ceil(16) * width.div_ceil(16);
        super::put_serial_block_ranges(vec![(123, 999_999_999); expected_blocks]);

        for pts in 0..3_i64 {
            let y_val = u8::try_from(32 + pts * 60).expect("luma fits in u8");
            let frame = Frame::new(
                format,
                Timestamp { pts, time_base },
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y: vec![y_val; width * height],
                    cb: vec![128; (width / 2) * (height / 2)],
                    cr: vec![128; (width / 2) * (height / 2)],
                },
            )
            .expect("frame");
            let mut lum = vec![0_u32; width * height];
            let mut lum_q = vec![0_i16; width * height];
            let serial = super::measure_photo_plane_serial(
                &frame,
                &photo,
                &[],
                &mut codes,
                &mut lum,
                Some(&mut lum_q),
                None,
            );
            let expected_lum = lum[0];
            assert!(
                serial
                    .block_ranges
                    .iter()
                    .all(|&(lo, hi)| lo == expected_lum && hi == expected_lum),
                "pooled block_ranges must overwrite all stale sentinel values on frame {pts}"
            );
            analyzer.photometries[0].install_precomputed_replay(
                u32::try_from(pts + 1).expect("frame number fits in u32"),
                Arc::new(lum),
                None,
                serial.frame_min,
                serial.frame_max,
                &serial.cutoff_mins,
                serial.block_ranges,
            );
        }
        analyzer.photometries[0].trim_replay_spares(0);
    }

    #[test]
    fn a_block_range_buffer_comes_back_once_its_last_reader_is_done() {
        use std::sync::Arc;

        let format = FrameFormat {
            width: 64,
            height: 64,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut analyzer =
            Analyzer::new(&[ITU_R_BT1702_3], ViewingCondition::Default, format).expect("analyzer");
        let stage = &mut analyzer.photometries[0];
        let marked = |mark: u32| Arc::new(vec![(mark, mark); 16]);
        let first = marked(1);
        let reader = Arc::clone(&first);
        stage.recycle_block_ranges(first);
        assert_eq!(stage.take_block_range_buffer(16), [(u32::MAX, 0); 16]);
        assert_eq!(stage.new_block_range_buffers, 1, "the reader is not done");
        stage.recycle_block_ranges(marked(2));
        stage.recycle_block_ranges(marked(3));
        for mark in [2, 3] {
            // The first one is still read, those behind it are free.
            assert_eq!(stage.take_block_range_buffer(16), [(mark, mark); 16]);
        }
        assert_eq!(reader[..], [(1, 1); 16]);
        drop(reader);
        assert_eq!(stage.take_block_range_buffer(16), [(1, 1); 16]);
        assert_eq!(stage.new_block_range_buffers, 1);
        stage.recycle_block_ranges(marked(4));
        assert_eq!(stage.take_block_range_buffer(32).len(), 32, "another size");
        assert_eq!(stage.new_block_range_buffers, 2);
        let readers: Vec<_> = (0..200).map(|_| Arc::new(vec![(0, 0); 16])).collect();
        for buffer in &readers {
            stage.recycle_block_ranges(Arc::clone(buffer));
        }
        assert_eq!(stage.block_ranges_in_use(), super::MOST_BLOCK_RANGES_IN_USE);
    }

    #[test]
    fn the_kept_answer_whether_red_is_within_is_the_comparison() {
        let format = FrameFormat {
            width: 64,
            height: 64,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::SdrVideo,
                matrix: Matrix::Bt709,
                range: Range::Narrow,
            },
            field_order: FieldOrder::Progressive,
        };
        let analyzer = Analyzer::new(
            &crate::rule_set::RULE_SETS,
            ViewingCondition::Default,
            format,
        )
        .expect("analyzer");
        let stages = &analyzer.photometries;
        let compare = |of: usize, within: usize| {
            stages[of]
                .photometer
                .red_is_subset_of(&stages[within].photometer)
        };
        assert_ne!(compare(0, 1), compare(1, 0), "the order matters");
        for _ in 0..2 {
            for (of, within) in [(0, 1), (1, 0)] {
                let kept = super::red_is_within(stages, of, within);
                assert_eq!(kept, compare(of, within), "{of} within {within}");
            }
        }
    }

    #[test]
    fn lum_q_spares_are_capped_at_one_all6_batch() {
        use std::sync::{Arc, Mutex};

        let pixels = 64_usize;
        let pool: Mutex<Vec<Vec<i16>>> = Mutex::new(Vec::new());
        let cap = super::super::batch_all6::ALL6_MAX_BATCH_FRAMES;
        assert_eq!(super::PhotometryStage::MAX_LUM_Q_SPARES, cap);
        for _ in 0..(cap + 8) {
            super::recycle_lum_q_into(&pool, pixels, Arc::new(vec![0_i16; pixels]));
        }
        assert_eq!(pool.lock().unwrap().len(), cap);
    }
}
