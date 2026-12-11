//! The stages before counting: the photometry stage of a photometric model, and the detection
//! stages of luminance transitions and of red transitions. Each stands here with what it keeps
//! of the newest frames, how the analysis sets it up, and how the analysis fills it for a frame.

use crate::bands::Bands;
use crate::conversion::{CodeValues, rgb_row_into};
use crate::flash::clock::{Clock, FrameNumber};
use crate::flash::concurrent::SmallBursts;
use crate::flash::counting::Bounds;
use crate::flash::detection::{
    Direction, Extrema, detect, detect_extrema_band, detect_with_origins,
};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes, RedShares};
use crate::frame::{BitDepth, Frame, Pixels};
use crate::photometry::{Photometer, PhotometricModel, RedTest, reads_the_red_share_in_bt709};
use crate::rule_set::{ChromaticityDistance, CriticalDifference, Interval, LuminanceTransition};

use super::{Analyzer, oldest_frame_compared};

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
            stage.luminance.repeat_frame(number, keep_from);
            stage.saturated_red.repeat_frame(number, keep_from);
            if let Some(history) = &mut stage.saturated_red_in_bt709 {
                history.repeat_frame(number, keep_from);
            }
            stage.same_luminance_as_before = true;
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
        let same = matches!(frame.pixels(), Pixels::PlanarYCbCr { .. })
            && previous.is_some_and(|prev| &prev[first..][..band.len()] == band);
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
struct CutoffTracker {
    /// The cutoff in units of 1/65,536 cd/m2.
    cutoff: u32,
    /// Minimum pixel luminance `>= cutoff` seen across all frames so far.
    min_at_or_above: Option<u32>,
    /// Minimum pixel luminance `>= cutoff` in the newest frame.
    frame_min_at_or_above: Option<u32>,
}

/// The luminance and the saturated-red flag of the newest frames under one
/// photometric model.
#[derive(Debug)]
pub(super) struct PhotometryStage {
    model: PhotometricModel,
    pub(super) photometer: Photometer,
    pub(super) luminance: History<u32>,
    saturated_red: History<bool>,
    /// The same flag in BT.709 primaries, for content with that red test.
    saturated_red_in_bt709: Option<History<bool>>,
    /// The levels of light a rule set asks about: whether some pixel went
    /// above them.
    levels: Vec<Level>,
    /// Darker-state cutoffs watched for stand-in detection and pattern stages.
    cutoffs: Vec<CutoffTracker>,
    /// Maximum pixel luminance seen across all frames so far.
    pub(super) video_max_luminance: u32,
    /// Minimum and maximum pixel luminance of the newest frame.
    pub(super) frame_min_luminance: u32,
    pub(super) frame_max_luminance: u32,
    /// Whether the newest frame has the exact same luminance plane as the frame
    /// immediately before it.
    pub(super) same_luminance_as_before: bool,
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
    }

    /// Measures the luminance and the saturated-red flag of the newest
    /// frame from its R'G'B' `code_values`, one band at a time.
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
        let stats = bands.map_two(now_lum, now_red, |first, luminance, saturated_red| {
            let codes = &code_values[first..][..luminance.len()];
            let (minimum, maximum) = if let Some(table) = grey_table {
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
                (minimum, maximum)
            } else if let Some(codes8) = C::as_bytes(codes)
                && let Some(bounds) =
                    photometer.measure_band_own_8(codes8, luminance, saturated_red)
            {
                bounds
            } else {
                let mut minimum = u32::MAX;
                let mut maximum = 0_u32;
                for ((&code, lum), red) in codes.iter().zip(luminance.iter_mut()).zip(saturated_red)
                {
                    let (l, r) = photometer.luminance_and_own_red(code.rgb());
                    *lum = l;
                    *red = r;
                    minimum = minimum.min(l);
                    maximum = maximum.max(l);
                }
                (minimum, maximum)
            };
            let same = prev_lum.is_some_and(|prev| &prev[first..][..luminance.len()] == luminance);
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
            (minimum, maximum, same, minima)
        });
        let mut frame_min = u32::MAX;
        let mut frame_max = 0;
        let mut same_lum = prev_lum.is_some();
        let mut frame_min_ge = vec![u32::MAX; self.cutoffs.len()];
        for (min_lum, max_lum, band_same, minima) in stats {
            frame_min = frame_min.min(min_lum);
            frame_max = frame_max.max(max_lum);
            same_lum &= band_same;
            for (acc, minimum) in frame_min_ge.iter_mut().zip(minima) {
                *acc = (*acc).min(minimum);
            }
        }
        for (tracker, minimum) in self.cutoffs.iter_mut().zip(frame_min_ge) {
            tracker.frame_min_at_or_above = (minimum != u32::MAX).then_some(minimum);
            update_cutoff_min(tracker, minimum);
        }
        self.frame_min_luminance = frame_min;
        self.frame_max_luminance = frame_max;
        self.video_max_luminance = self.video_max_luminance.max(frame_max);
        self.same_luminance_as_before = same_lum;
        if let Some(in_bt709) = &mut self.saturated_red_in_bt709 {
            bands.map(in_bt709.now_mut(), |first, in_bt709| {
                let code_values = &code_values[first..][..in_bt709.len()];
                for (&rgb, in_bt709) in code_values.iter().zip(in_bt709) {
                    *in_bt709 = photometer.is_red_in_bt709(rgb.rgb());
                }
            });
        }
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
    fn note_levels(&mut self) {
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
    /// Another detection stage standing in for this one while their critical
    /// differences agree on all luminances seen so far.
    pub(super) stand_in: Option<CriticalStandIn>,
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
    test: RedTest,
    /// The reading the stage applies in place of the sampled comparison.
    pub(super) gradual: Option<GradualRed>,
    /// Per-band active-leg bitset for [`GradualRed::SingleChannel`].
    single_channel_active: Vec<Vec<u64>>,
    /// The index of the photometry stage it reads.
    photometry: usize,
    distance: ChromaticityDistance,
    pub(super) lookback: Interval,
    pub(super) transitions: Vec<Option<Direction>>,
    /// Whether any pixel has a transition at the newest frame.
    pub(super) any_transition: bool,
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
}

impl DetectionStage {
    /// Detects qualifying extrema with constant state per pixel, from
    /// `before`, the luminance of the frame before, `None` at the first
    /// frame, to `now`.
    fn detect_extrema(&mut self, before: Option<&[u32]>, now: &[u32], bands: &Bands) {
        self.extrema.resize(now.len(), Extrema::default());
        self.transitions.resize(now.len(), None);
        let critical = self.critical_difference;
        let any = if self.measures_origins {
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
                detect_extrema_band(
                    extrema,
                    transitions,
                    Some(origins),
                    before.map(|b| &b[first..][..len]),
                    &now[first..][..len],
                    critical,
                )
            })
        } else {
            bands.map_two(
                &mut self.extrema,
                &mut self.transitions,
                |first, extrema, transitions| {
                    let len = extrema.len();
                    detect_extrema_band(
                        extrema,
                        transitions,
                        None,
                        before.map(|b| &b[first..][..len]),
                        &now[first..][..len],
                        critical,
                    )
                },
            )
        };
        self.any_transition = any.contains(&true);
    }

    pub(super) fn frame_transitions(&self) -> FrameTransitions<'_> {
        FrameTransitions {
            of_pixels: &self.transitions,
            any: self.any_transition,
        }
    }

    /// Clears transitions when the previous frame had any, so a repeated frame
    /// leaves `transitions` all `None` and `any_transition` false.
    fn clear_transitions(&mut self) {
        if self.any_transition {
            self.transitions.fill(None);
            self.any_transition = false;
        }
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
            video_max_luminance: 0,
            frame_min_luminance: u32::MAX,
            frame_max_luminance: 0,
            same_luminance_as_before: false,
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
            stand_in: None,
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
            against_black: false,
        });
        self.red_detections.len() - 1
    }

    /// Adds frame `number` as the newest to the code values and to every
    /// photometry stage, dropping the frames older than `keep_from`. Then
    /// converts each row of `frame` to R'G'B' once, keeps the code values,
    /// and measures luminance and the saturated-red flag under every
    /// photometric model.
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

    /// Finds the luminance and the red transitions of the newest frame.
    pub(super) fn detect_transitions(&mut self, number: FrameNumber) {
        self.part_from_detection_stand_ins();
        for stage in &mut self.detections {
            if stage.stand_in.is_some() {
                continue;
            }
            let photometry = &self.photometries[stage.photometry];
            if photometry.same_luminance_as_before {
                stage.clear_transitions();
                continue;
            }
            let from = oldest_frame_compared(&self.clock, stage.lookback);
            let luminance = &photometry.luminance;
            let now = luminance.now();
            if stage.luminance_transition == LuminanceTransition::AdjacentExtrema {
                // Every lookback reaches the frame before, so the history keeps it.
                let before = luminance.since(number - 1).next();
                stage.detect_extrema(before, now, &self.bands);
                continue;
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
                        detect_with_origins(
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
/// `index`: its stand-in while it has one, else `index`.
pub(super) fn detection_for(detections: &[DetectionStage], index: usize) -> usize {
    detections[index]
        .stand_in
        .map_or(index, |stand_in| stand_in.index)
}

/// Finds the red transitions of the newest frame for every stage of `red_detections`.
#[expect(
    clippy::too_many_arguments,
    reason = "stages, histories, clock, threads and frame-level shortcut flags"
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
                stage.any_transition = detect_gradual_red(
                    number,
                    gradual,
                    &mut stage.single_channel_active,
                    *before,
                    now,
                    shares,
                    distance,
                    &mut stage.transitions,
                    bands,
                );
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
                    shares.photometer,
                    classes_8.as_ref(),
                    distance,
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
        red::ShareStates::EightOwn { hot, cold } => {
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
                .zip(bands.of_mut(cold))
                .zip(bands.of_mut(transitions))
                .enumerate()
                .collect();
            bands.run(jobs, |(band, ((hot, cold), transitions))| {
                let first = band * band_pixels;
                let pixels = hot.len();
                red::detect_share_extrema_8_own(
                    number,
                    hot,
                    cold,
                    before_planes.band(first, pixels),
                    now_planes.band(first, pixels),
                    table,
                    shares.photometer,
                    distance,
                    transitions,
                )
            })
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
    use crate::frame::{BitDepth, FieldOrder, FrameFormat};
    use crate::rule_set::RULE_SETS;
    use crate::viewing_condition::ViewingCondition;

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
