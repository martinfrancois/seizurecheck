//! The stages before counting: the photometry stage of a photometric model, and the detection
//! stages of luminance transitions and of red transitions. Each stands here with what it keeps
//! of the newest frames, how the analysis sets it up, and how the analysis fills it for a frame.

use crate::bands::Bands;
use crate::conversion::rgb_row_into;
use crate::flash::clock::FrameNumber;
use crate::flash::detection::{Direction, Extrema, detect, detect_with_origins};
use crate::flash::history::History;
use crate::flash::red::{self, RedPlanes};
use crate::frame::Frame;
use crate::photometry::{Photometer, PhotometricModel};
use crate::rule_set::{ChromaticityDistance, CriticalDifference, Interval, LuminanceTransition};

use super::{Analyzer, oldest_frame_compared};

/// The luminance and the saturated-red flag of the newest frames under one
/// photometric model.
#[derive(Debug)]
pub(super) struct PhotometryStage {
    model: PhotometricModel,
    pub(super) photometer: Photometer,
    pub(super) luminance: History<u32>,
    saturated_red: History<bool>,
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
    }

    /// Measures the luminance and the saturated-red flag of the newest
    /// frame from its R'G'B' `code_values`, one band at a time.
    fn measure(&mut self, code_values: &[[u16; 3]], bands: &Bands) {
        let photometer = &self.photometer;
        bands.map_two(
            self.luminance.now_mut(),
            self.saturated_red.now_mut(),
            |first, luminance, saturated_red| {
                let code_values = &code_values[first..][..luminance.len()];
                for ((&rgb, luminance), saturated_red) in
                    code_values.iter().zip(luminance).zip(saturated_red)
                {
                    (*luminance, *saturated_red) = photometer.luminance_and_saturated_red(rgb);
                }
            },
        );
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
    /// frame, to `now`.
    fn detect_extrema(&mut self, before: Option<&[u32]>, now: &[u32], bands: &Bands) {
        self.extrema.resize(now.len(), Extrema::default());
        self.transitions.resize(now.len(), None);
        let critical = self.critical_difference;
        let any = bands.map_two(
            &mut self.extrema,
            &mut self.transitions,
            |first, extrema, transitions| {
                let mut any = false;
                let now = &now[first..][..extrema.len()];
                if let Some(before) = before {
                    let before = &before[first..][..extrema.len()];
                    for (((state, transition), &value), &before) in
                        extrema.iter_mut().zip(transitions).zip(now).zip(before)
                    {
                        *transition = state.advance(Some(before), value, critical);
                        any |= transition.is_some();
                    }
                } else {
                    for ((state, transition), &value) in
                        extrema.iter_mut().zip(transitions).zip(now)
                    {
                        *transition = state.advance(None, value, critical);
                        any |= transition.is_some();
                    }
                }
                any
            },
        );
        self.any_transition = any.contains(&true);
        if self.measures_origins {
            self.origins.clear();
            self.origins
                .extend(self.extrema.iter().zip(&self.transitions).zip(now).map(
                    |((state, transition), &value)| {
                        if transition.is_some() {
                            state.origin()
                        } else {
                            value
                        }
                    },
                ));
        }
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
        self.photometries.push(PhotometryStage {
            model,
            photometer: Photometer::new(
                model,
                self.format.bit_depth,
                colour.range,
                colour.primaries,
            ),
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
        gradual: Option<GradualRed>,
    ) -> usize {
        let reading = gradual.as_ref().map(core::mem::discriminant);
        if let Some(index) = self.red_detections.iter().position(|stage| {
            stage.photometry == photometry
                && stage.distance == distance
                && stage.lookback == lookback
                && stage.gradual.as_ref().map(core::mem::discriminant) == reading
        }) {
            return index;
        }
        self.red_detections.push(RedDetectionStage {
            photometry,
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
        self.code_values.start_frame(number, keep_from);
        for stage in &mut self.photometries {
            stage.start_frame(number, keep_from);
        }
        let width = frame.width();
        // A band is whole rows.
        self.bands.map(self.code_values.now_mut(), |first, band| {
            for (row, code_values) in (first / width..).zip(band.chunks_exact_mut(width)) {
                rgb_row_into(frame, row, code_values);
            }
        });
        let code_values = self.code_values.now();
        for stage in &mut self.photometries {
            stage.measure(code_values, &self.bands);
            stage.note_levels();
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
        for stage in &mut self.red_detections {
            let from = oldest_frame_compared(&self.clock, stage.lookback);
            let photometry = &self.photometries[stage.photometry];
            let earlier: Vec<RedPlanes<'_>> = photometry
                .saturated_red
                .since(from)
                .zip(self.code_values.since(from))
                .map(|(saturated_red, code_values)| RedPlanes {
                    saturated_red,
                    code_values,
                })
                .collect();
            let now = RedPlanes {
                saturated_red: photometry.saturated_red.now(),
                code_values: self.code_values.now(),
            };
            let (photometer, distance) = (&photometry.photometer, stage.distance);
            stage.transitions.resize(now.saturated_red.len(), None);
            if let Some(gradual) = &mut stage.gradual {
                stage.any_transition = false;
                stage.transitions.fill(None);
                if let Some(before) = earlier.first() {
                    let found = match gradual {
                        GradualRed::SingleChannel(legs) => {
                            legs.resize(now.code_values.len(), red::ChannelLeg::default());
                            self.bands.map_two(
                                legs,
                                &mut stage.transitions,
                                |first, legs, transitions| {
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
                                },
                            )
                        }
                        GradualRed::RedShare(states) => {
                            states.resize(now.code_values.len(), red::ShareExtrema::default());
                            self.bands.map_two(
                                states,
                                &mut stage.transitions,
                                |first, states, transitions| {
                                    let pixels = states.len();
                                    red::detect_share_extrema(
                                        number,
                                        states,
                                        before.band(first, pixels),
                                        now.band(first, pixels),
                                        photometer,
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
            let detected = self
                .bands
                .map(&mut stage.transitions, |first, transitions| {
                    let pixels = transitions.len();
                    let earlier: Vec<RedPlanes<'_>> = earlier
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
}
