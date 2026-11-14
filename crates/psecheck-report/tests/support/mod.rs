//! Rule set results of each shape the tests need: a fail with failures across the whole frame,
//! one of them resting on an interpretation alone, a fail inside a WCAG window, a pass with a
//! warning, and a provisional pass.

use std::num::{NonZeroU32, NonZeroU64};

use psecheck_report::{
    Area, ColourDescription, Comparison, CountLimit, CountScope, CountStretch, Curve, EvidenceNote,
    Failure, FailureKind, InputFile, Interpretation, Measurement, Number, PhotometricModel,
    Quantity, RuleSetKind, RuleSetResult, Sha3Digest, Still, StillImage, Time, TimeRange, Verdict,
    Video, ViewingCondition, Warning, WarningKind, Window, WindowSize,
};

pub fn time(numerator: u64, denominator: u64) -> Time {
    Time::new(
        numerator,
        NonZeroU64::new(denominator).expect("a test time has a denominator"),
    )
}

pub fn number(value: f64) -> Number {
    Number::new(value).expect("a test number is finite")
}

pub fn input() -> InputFile {
    let mut digest = [0_u8; 32];
    for (byte, value) in digest.iter_mut().zip(0_u8..) {
        *byte = value;
    }
    InputFile {
        name: "clip.mp4".to_owned(),
        size_bytes: 1_048_576,
        sha3_256: Sha3Digest(digest),
    }
}

pub fn video() -> Video {
    Video {
        width: 1920,
        height: 1080,
        duration: Some(time(300, 30)),
        colour: ColourDescription {
            primaries: "bt709".to_owned(),
            transfer: "bt709".to_owned(),
            matrix: "bt709".to_owned(),
            range: "limited".to_owned(),
        },
    }
}

/// The time range from 1 s to 7 s, which holds every failure, warning and stretch of the
/// fixtures, read with ITU-R's margins.
pub fn one_to_seven_seconds() -> TimeRange {
    TimeRange {
        from: time(1, 1),
        to: time(7, 1),
        margin_before: time(1_066, 1_000),
        margin_after: time(0, 1),
    }
}

pub fn default_viewing_condition() -> ViewingCondition {
    ViewingCondition::Default {
        display_width_css_px: 1920,
        display_height_css_px: 1080,
        pattern_viewing_distance_picture_heights: number(3.2),
    }
}

pub fn limits(kinds: &[(FailureKind, u32)]) -> Vec<CountLimit> {
    kinds
        .iter()
        .map(|&(kind, limit)| CountLimit { kind, limit })
        .collect()
}

fn broadcast_limits() -> Vec<CountLimit> {
    limits(&[(FailureKind::LuminanceFlash, 6), (FailureKind::RedFlash, 6)])
}

fn transitions(measured: u32) -> Measurement {
    Measurement {
        quantity: Quantity::TransitionsInOneSecond,
        measured: Number::from(measured),
        lower_bound: false,
        limit: Number::from(6),
        comparison: Comparison::MoreThan,
    }
}

/// A count where the analysis stopped counting, one above the limit of 6.
fn transitions_at_least(measured: u32) -> Measurement {
    Measurement {
        lower_bound: true,
        ..transitions(measured)
    }
}

pub fn red_distance_note() -> EvidenceNote {
    EvidenceNote {
        id: "red-distance-has-thin-evidence".to_owned(),
        summary: "The distance of 0.2 on the CIE 1976 u'v' diagram rests on thin evidence."
            .to_owned(),
        record: "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md".to_owned(),
    }
}

fn frame_pixels() -> NonZeroU32 {
    NonZeroU32::new(1920 * 1080).expect("a frame has pixels")
}

fn interpretation(id: &str, title: &str, record: &str) -> Interpretation {
    Interpretation {
        id: id.to_owned(),
        title: title.to_owned(),
        record: record.to_owned(),
    }
}

pub fn itu() -> RuleSetResult {
    RuleSetResult {
        id: "itu-r-bt1702-3".to_owned(),
        name: "ITU-R BT.1702-3".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 3,
        verdict: Verdict::Fail,
        provisional: false,
        failures: vec![
            Failure {
                kind: FailureKind::LuminanceFlash,
                clause: "Annex 1, Guideline 1".to_owned(),
                start: time(67, 30),
                end: time(105, 30),
                measurements: vec![transitions(8)],
                area: Area::whole_frame(
                    522_340,
                    frame_pixels(),
                    number(0.25),
                    Comparison::MoreThan,
                ),
                interpretations: vec!["flash-area-per-pixel".to_owned()],
                rests_on_interpretation: false,
            },
            Failure {
                kind: FailureKind::RedFlash,
                clause: "Annex 1, Guideline 1".to_owned(),
                start: time(150, 30),
                end: time(180, 30),
                measurements: vec![transitions_at_least(7)],
                area: Area::whole_frame(
                    1_036_800,
                    frame_pixels(),
                    number(0.25),
                    Comparison::MoreThan,
                ),
                interpretations: vec!["saturated-red".to_owned()],
                rests_on_interpretation: true,
            },
        ],
        warnings: vec![],
        interpretations: vec![
            interpretation(
                "flash-area-per-pixel",
                "Flash area is the pixels that each exceed the limit",
                "docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md",
            ),
            interpretation(
                "saturated-red",
                "Saturated red has a red share of at least 0.8",
                "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md",
            ),
        ],
        transition_counts: vec![
            CountStretch {
                kind: FailureKind::LuminanceFlash,
                start: time(37, 30),
                end: time(105, 30),
                count: 8,
            },
            CountStretch {
                kind: FailureKind::RedFlash,
                start: time(150, 30),
                end: time(180, 30),
                count: 7,
            },
        ],
        count_limits: broadcast_limits(),
        transition_counts_scope: CountScope::WholeVideo,
        window: None,
        photometric_model: PhotometricModel {
            curve: Curve::Bt1886,
            peak_cd_m2: 200,
        },
        evidence_notes: vec![red_distance_note()],
        pattern_rule: true,
    }
}

pub fn wcag() -> RuleSetResult {
    RuleSetResult {
        id: "wcag-2-3-1".to_owned(),
        name: "WCAG 2.2 Success Criterion 2.3.1".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 1,
        verdict: Verdict::Fail,
        provisional: false,
        failures: vec![Failure {
            kind: FailureKind::LuminanceFlash,
            clause: "Success Criterion 2.3.1, general flash threshold".to_owned(),
            start: time(67, 30),
            end: time(105, 30),
            measurements: vec![transitions(8)],
            area: Area::window(
                22_400,
                Window {
                    x: 800,
                    y: 400,
                    width: NonZeroU32::new(341).expect("non-zero"),
                    height: NonZeroU32::new(256).expect("non-zero"),
                },
                number(0.25),
                Comparison::MoreThan,
            ),
            interpretations: vec![],
            rests_on_interpretation: false,
        }],
        warnings: vec![],
        interpretations: vec![],
        transition_counts: vec![CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(37, 30),
            end: time(105, 30),
            count: 8,
        }],
        count_limits: broadcast_limits(),
        transition_counts_scope: CountScope::FailuresOnly,
        window: Some(WindowSize {
            width: NonZeroU32::new(341).expect("non-zero"),
            height: NonZeroU32::new(256).expect("non-zero"),
        }),
        photometric_model: PhotometricModel {
            curve: Curve::Srgb,
            peak_cd_m2: 200,
        },
        evidence_notes: vec![red_distance_note()],
        pattern_rule: false,
    }
}

pub fn nhk() -> RuleSetResult {
    RuleSetResult {
        id: "nhk-jba-2020".to_owned(),
        name: "NHK/JBA guideline, revision of 1 April 2020".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 1,
        verdict: Verdict::Pass,
        provisional: false,
        failures: vec![],
        warnings: vec![Warning {
            kind: WarningKind::RelaxedTier,
            clause: "rule 1 (3)".to_owned(),
            start: time(67, 30),
            end: time(105, 30),
            interpretations: vec![],
        }],
        interpretations: vec![],
        transition_counts: vec![CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(37, 30),
            end: time(105, 30),
            count: 8,
        }],
        count_limits: limits(&[
            (FailureKind::LuminanceFlash, 6),
            (FailureKind::RedFlash, 6),
            (FailureKind::SceneChange, 3),
        ]),
        transition_counts_scope: CountScope::WholeVideo,
        window: None,
        photometric_model: PhotometricModel {
            curve: Curve::Pq,
            peak_cd_m2: 10_000,
        },
        evidence_notes: vec![],
        pattern_rule: true,
    }
}

/// The ISO rule set gives a provisional verdict; here a pass with an extended-flashing warning.
pub fn iso() -> RuleSetResult {
    RuleSetResult {
        id: "iso-9241-391".to_owned(),
        name: "ISO 9241-391".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 1,
        verdict: Verdict::Pass,
        provisional: true,
        failures: vec![],
        warnings: vec![Warning {
            kind: WarningKind::ExtendedFlashing,
            clause: "5.2.4".to_owned(),
            start: time(0, 1),
            end: time(6, 1),
            interpretations: vec![],
        }],
        interpretations: vec![],
        transition_counts: vec![CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(0, 1),
            end: time(6, 1),
            count: 4,
        }],
        count_limits: broadcast_limits(),
        transition_counts_scope: CountScope::WholeVideo,
        window: None,
        photometric_model: PhotometricModel {
            curve: Curve::OfcomTable,
            peak_cd_m2: 200,
        },
        evidence_notes: vec![red_distance_note()],
        pattern_rule: true,
    }
}

/// A still frame of vertical black and white stripes, 64 x 36 pixels, made in code so that no
/// image file enters the repository.
pub fn still(rule_set: &str, failure: usize) -> Still {
    let width = 64_u32;
    let height = 36_u32;
    let mut rgb = Vec::new();
    for _row in 0..height {
        for column in 0..width {
            let value = if (column / 4) % 2 == 0 { 0 } else { 255 };
            rgb.extend([value, value, value]);
        }
    }
    Still {
        rule_set: rule_set.to_owned(),
        failure,
        time: time(70, 30),
        image: StillImage {
            width: NonZeroU32::new(width).expect("non-zero"),
            height: NonZeroU32::new(height).expect("non-zero"),
            rgb,
        },
        outline: Some(Window {
            x: 8,
            y: 4,
            width: NonZeroU32::new(32).expect("non-zero"),
            height: NonZeroU32::new(20).expect("non-zero"),
        }),
    }
}

/// ITU-R failing on a stationary pattern over 44.2% of the frame, with each pattern warning.
pub fn itu_pattern() -> RuleSetResult {
    let clause = "Annex 1, Guideline 2, with the numbers of Attachment 1 to Annex 1";
    let warning = |kind, start, end| Warning {
        kind,
        clause: clause.to_owned(),
        start: time(start, 30),
        end: time(end, 30),
        interpretations: vec![],
    };
    RuleSetResult {
        failures: vec![Failure {
            kind: FailureKind::StationaryPattern,
            clause: clause.to_owned(),
            start: time(15, 30),
            end: time(60, 30),
            measurements: vec![Measurement {
                quantity: Quantity::StripePairs,
                measured: Number::from(42),
                lower_bound: false,
                limit: Number::from(6),
                comparison: Comparison::AtLeast,
            }],
            area: Area::whole_frame(916_480, frame_pixels(), number(0.4), Comparison::MoreThan),
            interpretations: vec![],
            rests_on_interpretation: false,
        }],
        warnings: vec![
            warning(WarningKind::PatternsAddUp, 63, 75),
            warning(WarningKind::UncountedPattern, 78, 96),
            warning(WarningKind::FlowingPattern, 99, 111),
            warning(WarningKind::ShortPattern, 114, 123),
        ],
        transition_counts: vec![],
        ..itu()
    }
}
