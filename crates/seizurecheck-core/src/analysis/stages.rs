//! The stages before counting: the photometry stage of a photometric model, and the detection
//! stages of luminance transitions and of red transitions. Each stands here with what it keeps
//! of the newest frames, how the analysis sets it up, and how the analysis fills it for a frame.

use crate::bands::Bands;
use crate::conversion::{CodeValues, rgb_row_into};
use crate::flash::clock::{Clock, FrameNumber};
use crate::flash::concurrent::SmallBursts;
use crate::flash::counting::Bounds;
use crate::flash::detection::{Direction, Extrema, detect, detect_with_origins};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes, RedShares};
use crate::frame::{BitDepth, Frame};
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
fn measure<C: CodeValues>(
    code_values: &mut History<C>,
    photometries: &mut [PhotometryStage],
    bands: &Bands,
    frame: &Frame,
    number: FrameNumber,
    keep_from: FrameNumber,
) {
    code_values.start_frame(number, keep_from);
    let width = frame.width();
    // A band is whole rows.
    bands.map(code_values.now_mut(), |first, band| {
        for (row, code_values) in (first / width..).zip(band.chunks_exact_mut(width)) {
            rgb_row_into(frame, row, code_values);
        }
    });
    let code_values = code_values.now();
    for stage in photometries {
        stage.measure(code_values, bands);
        stage.note_levels();
    }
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
    fn measure<C: CodeValues>(&mut self, code_values: &[C], bands: &Bands) {
        let photometer = &self.photometer;
        bands.map_two(
            self.luminance.now_mut(),
            self.saturated_red.now_mut(),
            |first, luminance, saturated_red| {
                let code_values = &code_values[first..][..luminance.len()];
                for ((&rgb, luminance), saturated_red) in
                    code_values.iter().zip(luminance).zip(saturated_red)
                {
                    (*luminance, *saturated_red) = photometer.luminance_and_own_red(rgb.rgb());
                }
            },
        );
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

    /// Notes the levels that a pixel of the newest frame goes above. A level
    /// once exceeded needs no more looking at.
    fn note_levels(&mut self) {
        let now = self.luminance.now();
        for level in self.levels.iter_mut().filter(|level| !level.exceeded) {
            level.exceeded = now.iter().any(|&luminance| luminance > level.luminance);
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

/// The luminance transitions of the newest frame for one critical
/// difference.
#[derive(Debug)]
pub(super) struct DetectionStage {
    /// The index of the photometry stage it reads.
    pub(super) photometry: usize,
    critical_difference: CriticalDifference,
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
}

/// A reading that follows gradual red changes, with its state per pixel.
#[derive(Debug)]
pub(super) enum GradualRed {
    SingleChannel(Vec<red::ChannelLeg>),
    RedShare(Vec<red::ShareExtrema>),
}

/// The red transitions of the newest frame for one chromaticity distance.
#[derive(Debug)]
pub(super) struct RedDetectionStage {
    /// The red test the stage goes by.
    test: RedTest,
    /// The reading the stage applies in place of the sampled comparison.
    pub(super) gradual: Option<GradualRed>,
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
    /// frame, to `now`. The origins, when a rule set asks for them, are taken on the same bands,
    /// since each pixel's origin reads only that pixel's state and transition.
    fn detect_extrema(&mut self, before: Option<&[u32]>, now: &[u32], bands: &Bands) {
        self.extrema.resize(now.len(), Extrema::default());
        self.transitions.resize(now.len(), None);
        if self.measures_origins {
            self.origins.resize(now.len(), 0);
        }
        let critical = self.critical_difference;
        let width = bands.width();
        // Without origins to measure, every band gets `None` in their place.
        let mut origins = self
            .measures_origins
            .then(|| bands.of_mut(&mut self.origins))
            .into_iter()
            .flatten();
        let jobs = bands
            .of_mut(&mut self.extrema)
            .zip(bands.of_mut(&mut self.transitions))
            .enumerate()
            .map(|(band, (extrema, transitions))| (band, extrema, transitions, origins.next()))
            .collect();
        let any = bands.run(jobs, |(band, extrema, transitions, origins)| {
            let first = Bands::first_row(band) * width;
            let mut any = false;
            let now = &now[first..][..extrema.len()];
            if let Some(before) = before {
                let before = &before[first..][..extrema.len()];
                for (((state, transition), &value), &before) in extrema
                    .iter_mut()
                    .zip(transitions.iter_mut())
                    .zip(now)
                    .zip(before)
                {
                    *transition = state.advance(Some(before), value, critical);
                    any |= transition.is_some();
                }
            } else {
                for ((state, transition), &value) in
                    extrema.iter_mut().zip(transitions.iter_mut()).zip(now)
                {
                    *transition = state.advance(None, value, critical);
                    any |= transition.is_some();
                }
            }
            if let Some(origins) = origins {
                for (((origin, state), transition), &value) in origins
                    .iter_mut()
                    .zip(&*extrema)
                    .zip(&*transitions)
                    .zip(now)
                {
                    *origin = if transition.is_some() {
                        state.origin()
                    } else {
                        value
                    };
                }
            }
            any
        });
        self.any_transition = any.contains(&true);
    }

    pub(super) fn frame_transitions(&self) -> FrameTransitions<'_> {
        FrameTransitions {
            of_pixels: &self.transitions,
            any: self.any_transition,
        }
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
        });
        self.detections.len() - 1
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
        for stage in &mut self.photometries {
            stage.start_frame(number, keep_from);
        }
        let (photometries, bands) = (&mut self.photometries, &self.bands);
        match &mut self.code_values {
            CodeValueHistory::Eight(history) => {
                measure(history, photometries, bands, frame, number, keep_from);
            }
            CodeValueHistory::Wide(history) => {
                measure(history, photometries, bands, frame, number, keep_from);
            }
        }
    }

    /// Finds the luminance and the red transitions of the newest frame.
    pub(super) fn detect_transitions(&mut self, number: FrameNumber) {
        for stage in &mut self.detections {
            let from = oldest_frame_compared(&self.clock, stage.lookback);
            let luminance = &self.photometries[stage.photometry].luminance;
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
        match &self.code_values {
            CodeValueHistory::Eight(history) => {
                detect_red(
                    red_detections,
                    photometries,
                    history,
                    &self.clock,
                    &self.bands,
                    number,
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
                );
            }
        }
    }
}

/// Finds the red transitions of the newest frame for every stage of `red_detections`.
fn detect_red<C: CodeValues>(
    red_detections: &mut [RedDetectionStage],
    photometries: &[PhotometryStage],
    code_values: &History<C>,
    clock: &Clock,
    bands: &Bands,
    number: FrameNumber,
) {
    for stage in red_detections.iter_mut() {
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
        stage.transitions.resize(now.saturated_red.len(), None);
        if let Some(gradual) = &mut stage.gradual {
            let shares = RedShares { photometer, test };
            stage.any_transition = false;
            bands.fill(&mut stage.transitions, None);
            if let Some(before) = earlier.first() {
                let found = match gradual {
                    GradualRed::SingleChannel(legs) => {
                        legs.resize(now.code_values.len(), red::ChannelLeg::default());
                        bands.map_two(legs, &mut stage.transitions, |first, legs, transitions| {
                            let pixels = legs.len();
                            red::detect_single_channel(
                                number,
                                legs,
                                before.band(first, pixels),
                                now.band(first, pixels),
                                photometer,
                                distance,
                                transitions,
                            )
                        })
                    }
                    GradualRed::RedShare(states) => {
                        states.resize(now.code_values.len(), red::ShareExtrema::default());
                        bands.map_two(
                            states,
                            &mut stage.transitions,
                            |first, states, transitions| {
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
                            },
                        )
                    }
                };
                stage.any_transition = found.contains(&true);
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
