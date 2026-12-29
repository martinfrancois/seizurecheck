//! Rule set results of each shape the tests need: a fail with failures across the whole frame,
//! one of them resting on an interpretation alone, a fail inside a WCAG window, and a pass with a
//! warning.

use std::num::{NonZeroU32, NonZeroU64};

use seizurecheck_report::{
    Area, BalancedTransitions, CodeValueRange, ColourDescription, Comparison, CountEffect,
    CountLimit, CountScope, CountStretch, Curve, DarkerStateShare, DroppedPictures,
    EmptyFrameSlots, EvidenceNote, Failure, FailureKind, FlashMap, FrameRate, InputFile,
    Interpretation, LenientReading, Limit, Measurement, NotCovered, NotCoveredId, Number,
    PatternFound, PhotometricModel, Quantity, Report, RuleSetKind, RuleSetResult, Scan, Sha3Digest,
    Still, StillImage, StripePeriod, Time, TimeRange, UncountedPixels, Verdict, Video,
    ViewingCondition, Warning, WarningKind, Window, WindowSize,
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
        frames: 300,
        duration: Some(time(300, 30)),
        loop_duration: None,
        frame_rate: Some(FrameRate::new(30, NonZeroU64::MIN)),
        scan: Scan::Progressive,
        codec: "h264".to_owned(),
        container: "mov,mp4,m4a,3gp,3g2,mj2".to_owned(),
        stream: 0,
        timecode: None,
        colour: ColourDescription {
            primaries: "bt709".to_owned(),
            transfer: "bt709".to_owned(),
            matrix: "bt709".to_owned(),
            range: CodeValueRange::Limited,
        },
        empty_frame_slots: None,
        unstated_length: None,
        start_left_out: None,
        dropped_pictures: None,
    }
}

/// What the command says a pass does not cover in a video without interlaced fields and with
/// nothing left out, which the example reports stand for. The command's test
/// `the_example_reports_name_what_the_command_does_not_check_in_a_video_without_fields` compares
/// the examples written from it with the reports the command writes.
pub fn not_covered() -> Vec<NotCovered> {
    vec![NotCovered::new(
        NotCoveredId::MovingFlashes,
        "some flashes on an object that moves across the picture",
    )]
}

/// Pictures dropped at 0.36 s, and up to 0.72 s where there are more places than one.
pub fn dropped_pictures(count: u64, places: u64) -> DroppedPictures {
    let at = |frame| Time::new(frame, NonZeroU64::new(25).expect("above 0"));
    DroppedPictures {
        count,
        places,
        first: at(9),
        last: at(if places == 1 { 9 } else { 18 }),
    }
}

/// Nine slots of 25 frames per second without a frame, from 0.36 s to 0.68 s.
pub fn nine_empty_slots() -> EmptyFrameSlots {
    EmptyFrameSlots {
        count: 9,
        frame_rate: FrameRate::new(25, NonZeroU64::MIN),
        first: time(36, 100),
        last: time(68, 100),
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
        ends_at_the_file_end: false,
    }
}

pub fn default_viewing_condition() -> ViewingCondition {
    ViewingCondition::Default {
        display_width_css_px: 1920,
        display_height_css_px: 1080,
        pattern_nearest_viewing_distance_picture_heights: Number::from(3),
        pattern_farthest_viewing_distance_picture_heights: Number::from(9),
    }
}

pub fn limits(kinds: &[(FailureKind, u32)]) -> Vec<CountLimit> {
    kinds
        .iter()
        .map(|&(kind, limit)| CountLimit {
            kind,
            limit,
            effect: CountEffect::Fails,
        })
        .collect()
}

/// The whole frame of 1920 by 1080 pixels, every pixel of it over a limit of more than 25%.
pub fn whole_frame_over_a_quarter() -> Area {
    Area::whole_frame(
        1920 * 1080,
        frame_pixels(),
        number(0.25),
        Comparison::MoreThan,
    )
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

pub fn frame_pixels() -> NonZeroU32 {
    NonZeroU32::new(1920 * 1080).expect("a frame has pixels")
}

/// The title of the interpretation a failure names when at least an eighth of its transitions are
/// balanced, as the analysis words it.
pub const MOTION_COUNTS_AS_FLASHING: &str = "Transitions are balanced where about as many pixels turned brighter as darker in the same frame. Motion makes such transitions: a pan, scrolling text or a moving object. So do areas that flash in opposite directions, such as words that turn from black to white while their background turns from white to black, or lights that are lit in turn, and so does noise. seizurecheck cannot tell them apart and counts all of them as flashing, so the verdict is a fail either way. Where motion alone made them, the failure may be a false alarm. Where an area lights up and goes dark in place, the flashing is real. The still frames of the HTML report show which it is.";

/// `balanced` of `transitions` transitions of a failure.
fn balanced(transitions: u64, balanced: u64) -> Option<BalancedTransitions> {
    BalancedTransitions::new(
        NonZeroU64::new(transitions).expect("a failure with transitions"),
        balanced,
    )
}

fn interpretation(id: &str, title: &str, applied_reading: &str, record: &str) -> Interpretation {
    let lenient_reading = match id {
        "red-flash-by-the-iso-definition" => LenientReading::Evaluated,
        "flash-area-per-pixel" => LenientReading::NotEvaluated,
        _ => LenientReading::None,
    };
    Interpretation {
        id: id.to_owned(),
        title: title.to_owned(),
        applied_reading: applied_reading.to_owned(),
        record: record.to_owned(),
        lenient_reading,
        stricter_side: false,
    }
}

/// The interpretations the ITU-R result of `itu` relies on, in the order of their ids.
fn itu_interpretations() -> Vec<Interpretation> {
    vec![
        interpretation(
            "flash-area-per-pixel",
            "Flash area is the pixels that each exceed the limit",
            "the pixels that each saw too many transitions within one second",
            "docs/adr/0045-flash-area-is-the-pixels-that-each-exceed-the-limit.md",
        ),
        interpretation(
            "motion-counts-as-flashing",
            MOTION_COUNTS_AS_FLASHING,
            "motion counts as flashing",
            "docs/adr/0140-motion-stays-in-the-flash-count.md",
        ),
        interpretation(
            "red-flash-by-the-iso-definition",
            "A transition to or from a saturated red is measured as ISO 9241-391 defines it: a red \
             share of at least 0.8 against a colour more than 0.2 away on the CIE 1976 u'v' \
             diagram, within the count and area limits of luminance flashes.",
            "ISO's red flash definition, within the limits of luminance flashes",
            "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md",
        ),
    ]
}

fn itu_transition_counts() -> Vec<CountStretch> {
    vec![
        CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(37, 30),
            until: time(106, 30),
            count: 8,
            lower_bound: false,
        },
        CountStretch {
            kind: FailureKind::RedFlash,
            start: time(150, 30),
            until: time(181, 30),
            count: 7,
            lower_bound: false,
        },
    ]
}

pub fn itu() -> RuleSetResult {
    RuleSetResult {
        id: "itu-r-bt1702-3".to_owned(),
        name: "ITU-R BT.1702-3".to_owned(),
        short_name: "ITU-R BT.1702-3".to_owned(),
        edition: "11/2023".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 3,
        verdict: Verdict::Fail,
        verdict_under_lenient_readings: Verdict::Fail,
        failures: vec![
            Failure {
                focus: None,
                kind: FailureKind::LuminanceFlash,
                clause: "Annex 1, Guideline 1".to_owned(),
                recommendation: false,
                limit: Limit::FlashLimit,
                start: time(67, 30),
                end: time(105, 30),
                measurements: vec![transitions(8)],
                area: Area::whole_frame(
                    522_340,
                    frame_pixels(),
                    number(0.25),
                    Comparison::MoreThan,
                ),
                interpretations: vec!["motion-counts-as-flashing".to_owned()],
                rests_on_interpretation: false,
                rests_on: vec![],
                removed_under_lenient_readings: false,
                lenient_readings_evaluated: vec![],
                lenient_readings_not_evaluated: vec!["flash-area-per-pixel".to_owned()],
                pattern: None,
                red_transition: None,
                balanced_transitions: balanced(2_400_000, 1_464_000),
                found_in: None,
                measured_with: None,
            },
            Failure {
                focus: None,
                kind: FailureKind::RedFlash,
                clause: "Annex 1, Guideline 1".to_owned(),
                recommendation: false,
                limit: Limit::FlashLimit,
                start: time(150, 30),
                end: time(180, 30),
                measurements: vec![transitions_at_least(7)],
                area: Area::whole_frame(
                    1_036_800,
                    frame_pixels(),
                    number(0.25),
                    Comparison::MoreThan,
                ),
                interpretations: vec![],
                rests_on_interpretation: true,
                rests_on: vec!["red-flash-by-the-iso-definition".to_owned()],
                removed_under_lenient_readings: true,
                lenient_readings_evaluated: vec!["red-flash-by-the-iso-definition".to_owned()],
                lenient_readings_not_evaluated: vec![],
                pattern: None,
                red_transition: Some(seizurecheck_report::RedTransition::Measured {
                    red_cd_m2: number(0.000_549_316_406_25),
                    other_cd_m2: number(0.000_015_258_789_062_5),
                }),
                balanced_transitions: None,
                found_in: None,
                measured_with: None,
            },
        ],
        warnings: vec![],
        interpretations: itu_interpretations(),
        largest_flash_areas: Some(Vec::new()),
        transition_counts: itu_transition_counts(),
        count_limits: broadcast_limits(),
        transition_counts_scope: CountScope::WholeVideo,
        window: None,
        also_measured_with: Vec::new(),
        moving_flashes_elsewhere: false,
        flash_map: Some(flash_map(8, true)),
        other_windows: Vec::new(),
        photometric_model: PhotometricModel {
            curve: Curve::Bt1886,
            peak_cd_m2: 200,
            stated_gamma: None,
        },
        evidence_notes: vec![red_distance_note()],
        pattern_rule: true,
    }
}

pub fn wcag() -> RuleSetResult {
    RuleSetResult {
        id: "wcag-2-2-sc-2-3-1".to_owned(),
        name: "WCAG 2.2 Success Criterion 2.3.1".to_owned(),
        short_name: "WCAG 2.2 SC 2.3.1".to_owned(),
        edition: "text and red flash definition of WCAG 2.2, not the WCAG 2.0 red formula"
            .to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 1,
        verdict: Verdict::Fail,
        verdict_under_lenient_readings: Verdict::Fail,
        failures: vec![Failure {
            focus: None,
            kind: FailureKind::LuminanceFlash,
            clause: "Success Criterion 2.3.1, general flash threshold".to_owned(),
            recommendation: false,
            limit: Limit::FlashLimit,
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
            rests_on: vec![],
            removed_under_lenient_readings: false,
            lenient_readings_evaluated: vec![],
            lenient_readings_not_evaluated: vec![],
            pattern: None,
            red_transition: None,
            // Under an eighth, so the failure names no interpretation.
            balanced_transitions: balanced(390_000, 7_800),
            found_in: None,
            measured_with: None,
        }],
        warnings: vec![],
        interpretations: vec![],
        largest_flash_areas: None,
        transition_counts: vec![CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(37, 30),
            until: time(106, 30),
            count: 8,
            lower_bound: false,
        }],
        count_limits: broadcast_limits(),
        transition_counts_scope: CountScope::FailuresOnly,
        window: Some(WindowSize {
            width: NonZeroU32::new(341).expect("non-zero"),
            height: NonZeroU32::new(256).expect("non-zero"),
            field_pixels: NonZeroU64::new(87_296).expect("non-zero"),
        }),
        also_measured_with: Vec::new(),
        moving_flashes_elsewhere: false,
        flash_map: Some(flash_map(9, false)),
        other_windows: Vec::new(),
        photometric_model: PhotometricModel {
            curve: Curve::Srgb,
            peak_cd_m2: 200,
            stated_gamma: None,
        },
        evidence_notes: vec![red_distance_note()],
        pattern_rule: false,
    }
}

pub fn nhk() -> RuleSetResult {
    RuleSetResult {
        id: "nhk-jba-2020".to_owned(),
        name: "NHK/JBA guideline, revision of 1 April 2020".to_owned(),
        short_name: "NHK/JBA 2020".to_owned(),
        edition: "revision of 1 April 2020".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 1,
        verdict: Verdict::Pass,
        verdict_under_lenient_readings: Verdict::Pass,
        failures: vec![],
        warnings: vec![Warning {
            kind: WarningKind::RelaxedTier,
            clause: "rule 1 (3)".to_owned(),
            start: time(67, 30),
            end: time(105, 30),
            area: whole_frame_over_a_quarter(),
            interpretations: vec![],
            uncounted: None,
            solid_angle: None,
            found_in: None,
            measured_with: None,
        }],
        interpretations: vec![],
        largest_flash_areas: Some(Vec::new()),
        transition_counts: vec![CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(37, 30),
            until: time(106, 30),
            count: 8,
            lower_bound: false,
        }],
        count_limits: nhk_limits(),
        transition_counts_scope: CountScope::WholeVideo,
        window: None,
        also_measured_with: Vec::new(),
        moving_flashes_elsewhere: false,
        flash_map: None,
        other_windows: Vec::new(),
        photometric_model: PhotometricModel {
            curve: Curve::Pq,
            peak_cd_m2: 10_000,
            stated_gamma: None,
        },
        evidence_notes: vec![],
        pattern_rule: true,
    }
}

/// The count limits of the NHK/JBA guideline: the relaxed tier above 6 luminance transitions,
/// and the fails.
pub fn nhk_limits() -> Vec<CountLimit> {
    let mut limits = limits(&[
        (FailureKind::LuminanceFlash, 10),
        (FailureKind::RedFlash, 6),
        (FailureKind::SceneChange, 3),
    ]);
    limits.insert(
        0,
        CountLimit {
            kind: FailureKind::LuminanceFlash,
            limit: 6,
            effect: CountEffect::RelaxedTier,
        },
    );
    limits
}

/// A failure of the NHK/JBA guideline for luminance flashes over the whole frame.
fn nhk_failure(limit: Limit, start: u64, end: u64, measurements: Vec<Measurement>) -> Failure {
    Failure {
        focus: None,
        kind: FailureKind::LuminanceFlash,
        clause: "rule 1 (3)".to_owned(),
        recommendation: false,
        limit,
        start: time(start, 4),
        end: time(end, 4),
        measurements,
        area: whole_frame_over_a_quarter(),
        interpretations: vec![],
        rests_on_interpretation: false,
        rests_on: vec![],
        removed_under_lenient_readings: false,
        lenient_readings_evaluated: vec![],
        lenient_readings_not_evaluated: vec![],
        pattern: None,
        red_transition: None,
        balanced_transitions: None,
        found_in: None,
        measured_with: None,
    }
}

/// The NHK/JBA guideline failing each limit of its relaxed tier and its limit on scene changes,
/// on HDR content.
pub fn nhk_failing() -> RuleSetResult {
    let duration = Measurement {
        quantity: Quantity::DurationSeconds,
        measured: number(2.25),
        lower_bound: false,
        limit: Number::from(2),
        comparison: Comparison::MoreThan,
    };
    let scene_change = Failure {
        focus: None,
        kind: FailureKind::SceneChange,
        clause: "rule 2".to_owned(),
        limit: Limit::SceneChanges,
        measurements: vec![Measurement {
            quantity: Quantity::SceneChangesInOneSecond,
            measured: Number::from(4),
            lower_bound: true,
            limit: Number::from(3),
            comparison: Comparison::MoreThan,
        }],
        area: Area::whole_frame(
            1920 * 1080,
            frame_pixels(),
            number(0.8),
            Comparison::AtLeast,
        ),
        ..nhk_failure(Limit::FlashLimit, 4, 6, vec![])
    };
    RuleSetResult {
        verdict: Verdict::Fail,
        verdict_under_lenient_readings: Verdict::Fail,
        failures: vec![
            nhk_failure(
                Limit::RelaxedStrength {
                    change_cd_m2: 40,
                    comparison: Comparison::MoreThan,
                    darker_state_share: Some(DarkerStateShare {
                        from_cd_m2: 160,
                        numerator: 1,
                        denominator: 4,
                    }),
                },
                4,
                12,
                vec![transitions_at_least(7)],
            ),
            nhk_failure(
                Limit::RelaxedFlashes,
                6,
                8,
                vec![Measurement {
                    limit: Number::from(10),
                    ..transitions_at_least(11)
                }],
            ),
            nhk_failure(
                Limit::RelaxedDuration {
                    first_transition: time(2, 4),
                    last_transition: time(11, 4),
                },
                10,
                11,
                vec![transitions_at_least(7), duration],
            ),
            scene_change,
        ],
        warnings: vec![],
        largest_flash_areas: Some(Vec::new()),
        transition_counts: vec![],
        transition_counts_scope: CountScope::FailuresOnly,
        ..nhk()
    }
}

/// The ISO rule set; here a pass with an extended-flashing warning.
pub fn iso() -> RuleSetResult {
    RuleSetResult {
        id: "iso-9241-391-2016".to_owned(),
        name: "ISO 9241-391:2016".to_owned(),
        short_name: "ISO 9241-391:2016".to_owned(),
        edition: "first edition of 1 February 2016".to_owned(),
        kind: RuleSetKind::Standard,
        analysis_version: 1,
        verdict: Verdict::Pass,
        verdict_under_lenient_readings: Verdict::Pass,
        failures: vec![],
        warnings: vec![Warning {
            kind: WarningKind::ExtendedFlashing,
            clause: "5.2.4".to_owned(),
            start: time(0, 1),
            end: time(6, 1),
            area: whole_frame_over_a_quarter(),
            interpretations: vec![],
            uncounted: None,
            solid_angle: None,
            found_in: None,
            measured_with: None,
        }],
        interpretations: vec![],
        largest_flash_areas: Some(Vec::new()),
        transition_counts: vec![CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(0, 1),
            until: time(6, 1),
            count: 4,
            lower_bound: false,
        }],
        count_limits: broadcast_limits(),
        transition_counts_scope: CountScope::WholeVideo,
        window: None,
        also_measured_with: Vec::new(),
        moving_flashes_elsewhere: false,
        flash_map: None,
        other_windows: Vec::new(),
        photometric_model: PhotometricModel {
            curve: Curve::OfcomTable,
            peak_cd_m2: 200,
            stated_gamma: None,
        },
        evidence_notes: vec![red_distance_note()],
        pattern_rule: true,
    }
}

/// The map of the example's flashes on 32 by 18 cells of 60 pixels: `transitions` for each pixel
/// of a disc left of the centre, fewer in a ring around it and nothing elsewhere. The red
/// transitions lie in the right half of the disc.
pub fn flash_map(transitions: u64, red: bool) -> FlashMap {
    let cell_pixels = NonZeroU32::new(60).expect("non-zero");
    let cells = |has: fn(i32) -> bool, most: u64| -> Vec<u64> {
        (0..18_i32)
            .flat_map(|row| (0..32_i32).map(move |column| (column, row)))
            .map(|(column, row)| {
                let distance = (column - 12).pow(2) + (row - 7).pow(2);
                let part = match distance {
                    0..=16 => 4,
                    17..=25 => 3,
                    26..=36 => 1,
                    _ => 0,
                };
                if has(column) { most * part * 900 } else { 0 }
            })
            .collect()
    };
    FlashMap {
        cell_pixels,
        columns: NonZeroU32::new(32).expect("non-zero"),
        rows: NonZeroU32::new(18).expect("non-zero"),
        luminance_transitions: Some(cells(|_| true, transitions)),
        red_transitions: red.then(|| cells(|column| column >= 12, 7)),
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
        area: Area::whole_frame(622_080, frame_pixels(), number(0.25), Comparison::MoreThan),
        interpretations: vec![],
        uncounted: (kind == WarningKind::UncountedPattern).then_some(UncountedPixels {
            incoherent_pixels: 518_400,
            checkerboard_pixels: 207_360,
        }),
        solid_angle: None,
        found_in: None,
        measured_with: None,
    };
    RuleSetResult {
        failures: vec![Failure {
            focus: None,
            kind: FailureKind::StationaryPattern,
            clause: clause.to_owned(),
            recommendation: false,
            limit: Limit::PatternArea,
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
            rests_on: vec![],
            removed_under_lenient_readings: false,
            lenient_readings_evaluated: vec![],
            lenient_readings_not_evaluated: vec![],
            pattern: Some(PatternFound {
                onset: time(0, 30),
                shortest_period: StripePeriod {
                    pixels: number(9.9375),
                    cycles_per_degree: number(5.69),
                    cycles_per_degree_at_coarse_end: Some(number(17.071)),
                },
                longest_period: StripePeriod {
                    pixels: Number::from(20),
                    cycles_per_degree: number(2.827),
                    cycles_per_degree_at_coarse_end: Some(number(8.482)),
                },
                even_pixels: 687_360,
            }),
            red_transition: None,
            balanced_transitions: None,
            found_in: None,
            measured_with: None,
        }],
        warnings: vec![
            warning(WarningKind::PatternsAddUp, 63, 75),
            warning(WarningKind::UncountedPattern, 78, 96),
            warning(WarningKind::FlowingPattern, 99, 111),
            warning(WarningKind::ShortPattern, 114, 123),
        ],
        largest_flash_areas: Some(Vec::new()),
        transition_counts: vec![],
        ..itu()
    }
}

/// [`itu`] with the first pattern warning of [`itu_pattern`], so that the example reports show a
/// result of the pattern check.
pub fn itu_with_a_pattern_warning() -> RuleSetResult {
    RuleSetResult {
        warnings: vec![itu_pattern().warnings[0].clone()],
        ..itu()
    }
}

/// A report whose WCAG result relies on one interpretation of the three of ITU-R and on one of its
/// own: 4 in all.
pub fn sharing_an_interpretation() -> Report {
    let itu = itu();
    let own = Interpretation {
        id: "an-interpretation-of-wcag-alone".to_owned(),
        ..itu.interpretations[1].clone()
    };
    let mut shared = wcag();
    shared.interpretations = vec![itu.interpretations[0].clone(), own];
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![shared, itu],
    )
    .expect("consistent")
}
