//! The two measurements of an interlaced file combine into one result per rule set, and the
//! field measurement's metadata is checked against the failures found in the fields.

mod schema_check;
#[expect(dead_code, reason = "shared fixtures serve other report tests")]
mod support;

use std::num::NonZeroU32;

use seizurecheck_report::{
    Area, Comparison, CountStretch, Curve, EvidenceNote, FailureKind, FieldOrderOrigin,
    FieldsStopped, FlashMap, FoundIn, LargestFlashArea, NotCovered, NotCoveredId, Number,
    PhotometricModel, PresentationFailure, PresentationField, PresentationIntervalOrigin,
    PresentationModel, PresentationOrder, PresentationReport, Report, ReportError, RuleSetResult,
    SourceSample, Verdict, Warning, WarningKind, Window,
};

/// `result` as a pass: no failure, no warning and no count.
fn passing(mut result: RuleSetResult) -> RuleSetResult {
    result.verdict = Verdict::Pass;
    result.verdict_under_lenient_readings = Verdict::Pass;
    result.failures.clear();
    result.warnings.clear();
    result.transition_counts.clear();
    result
}

/// WCAG passing on the frames and failing on the fields.
fn fields_fail() -> RuleSetResult {
    RuleSetResult::measured_both_ways(passing(support::wcag()), support::wcag()).unwrap()
}

/// The report of a file measured both ways, with `rule_sets` and the field measurement
/// `presentation`.
fn both_ways(
    rule_sets: Vec<RuleSetResult>,
    presentation: PresentationReport,
) -> Result<Report, ReportError> {
    let between_fields = presentation
        .stopped
        .as_ref()
        .map(|stopped| between_fields().because(format!("The model stopped: {}.", stopped.reason)));
    with_entries(
        between_fields.into_iter().collect(),
        rule_sets,
        presentation,
    )
}

fn between_fields() -> NotCovered {
    NotCovered::new(
        NotCoveredId::FlashesBetweenFields,
        "flashes between the two fields of an interlaced frame",
    )
}

fn with_entries(
    entries: Vec<NotCovered>,
    rule_sets: Vec<RuleSetResult>,
    presentation: PresentationReport,
) -> Result<Report, ReportError> {
    Report::measured_both_ways(
        "test",
        support::input(),
        support::video(),
        support::default_viewing_condition(),
        entries,
        rule_sets,
        presentation,
    )
}

/// The report of WCAG passing on the frames and failing on the fields, with `presentation`.
fn report(presentation: PresentationReport) -> Result<Report, ReportError> {
    both_ways(vec![fields_fail()], presentation)
}

#[track_caller]
fn assert_presentation_error<T: std::fmt::Debug>(
    result: Result<T, ReportError>,
    reason: &'static str,
) {
    assert_eq!(result.unwrap_err(), ReportError::Presentation { reason });
}

const DIFFERENT_RULE_SETS: &str = "the frames and the fields must be measured against one rule set";
const WRONG_MODEL: &str = "an interlaced source, counts, full-height raster and progressive output must agree with the model";
const UNKNOWN_FIELD_FAILURE: &str = "source identities must name failures found in the fields";
const WRONG_ENDPOINTS: &str = "failure endpoints must name emitted samples at the reported times";
const TWO_TIMES: &str = "one presentation sample must have one exact time";
const WRONG_STILL_OR_FOCUS: &str =
    "the still and spatial focus must identify the first failing sample";
const WRONG_HTML_TIME: &str = "the HTML still must have its reported presentation time";

fn stretch(start: (u64, u64), end: (u64, u64), count: u32, lower_bound: bool) -> CountStretch {
    CountStretch {
        kind: FailureKind::LuminanceFlash,
        start: support::time(start.0, start.1),
        until: support::time(end.0, end.1),
        count,
        lower_bound,
    }
}

fn with_counts(stretches: Vec<CountStretch>) -> RuleSetResult {
    let mut result = passing(support::wcag());
    result.transition_counts = stretches;
    result
}

#[test]
fn a_rule_set_fails_when_either_measurement_fails_and_each_failure_names_its_measurement() {
    let wcag = support::wcag;
    let cases = [
        (passing(wcag()), passing(wcag()), Verdict::Pass, vec![]),
        (
            passing(wcag()),
            wcag(),
            Verdict::Fail,
            vec![FoundIn::Fields],
        ),
        (
            wcag(),
            passing(wcag()),
            Verdict::Fail,
            vec![FoundIn::Frames],
        ),
        (
            wcag(),
            wcag(),
            Verdict::Fail,
            vec![FoundIn::Frames, FoundIn::Fields],
        ),
    ];
    for (frames, fields, verdict, found_in) in cases {
        let combined = RuleSetResult::measured_both_ways(frames, fields).unwrap();
        assert_eq!(combined.verdict, verdict);
        assert_eq!(combined.verdict_under_lenient_readings, verdict);
        assert_eq!(
            combined
                .failures
                .iter()
                .map(|failure| failure.found_in)
                .collect::<Vec<_>>(),
            found_in.into_iter().map(Some).collect::<Vec<_>>()
        );
    }
}

#[test]
fn the_verdict_under_lenient_readings_combines_on_its_own() {
    // Each measurement fails as applied and passes under the lenient readings.
    let lenient_pass = || {
        let mut result = support::wcag();
        result.verdict_under_lenient_readings = Verdict::Pass;
        result
    };
    for (frames, fields) in [
        (lenient_pass(), passing(support::wcag())),
        (passing(support::wcag()), lenient_pass()),
    ] {
        let combined = RuleSetResult::measured_both_ways(frames, fields).unwrap();
        assert_eq!(combined.verdict, Verdict::Fail);
        assert_eq!(combined.verdict_under_lenient_readings, Verdict::Pass);
    }
}

#[test]
fn a_result_measured_both_ways_keeps_each_interpretation_and_evidence_note_once() {
    let note = |id: &str| EvidenceNote {
        id: id.to_owned(),
        summary: "A note only one measurement gives.".to_owned(),
        record: "docs/adr/0364-an-interlaced-file-is-measured-as-frames-and-as-fields.md"
            .to_owned(),
    };
    let mut frames = support::itu();
    frames.interpretations.pop();
    frames.evidence_notes.push(note("frames-only-note"));
    let mut fields = support::itu();
    fields.interpretations.remove(0);
    fields.evidence_notes.push(note("fields-only-note"));
    let combined = RuleSetResult::measured_both_ways(frames, fields).unwrap();
    let ids: Vec<&str> = combined
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id.as_str())
        .collect();
    assert_eq!(
        ids,
        [
            "flash-area-per-pixel",
            "motion-counts-as-flashing",
            "red-flash-by-the-iso-definition"
        ]
    );
    let notes: Vec<&str> = combined
        .evidence_notes
        .iter()
        .map(|note| note.id.as_str())
        .collect();
    assert_eq!(
        notes,
        [
            support::red_distance_note().id.as_str(),
            "frames-only-note",
            "fields-only-note"
        ]
    );
    assert_eq!(combined.failures.len(), 4);
}

#[test]
fn each_warning_names_the_measurement_that_gave_it() {
    let warnings = support::nhk().warnings.len();
    let mut fields = support::nhk();
    fields.warnings.clear();
    let combined = RuleSetResult::measured_both_ways(support::nhk(), fields).unwrap();
    assert_eq!(combined.warnings.len(), warnings);
    assert!(
        combined
            .warnings
            .iter()
            .all(|warning| warning.found_in == Some(FoundIn::Frames))
    );
    let combined = RuleSetResult::measured_both_ways(support::nhk(), support::nhk()).unwrap();
    let found_in: Vec<_> = combined
        .warnings
        .iter()
        .map(|warning| warning.found_in)
        .collect();
    assert_eq!(
        found_in,
        [
            vec![Some(FoundIn::Frames); warnings],
            vec![Some(FoundIn::Fields); warnings]
        ]
        .concat()
    );
}

/// A result with no other display to combine with stays measured on one display, so the
/// report accepts it.
#[test]
fn a_result_measured_on_its_stated_display_alone_names_no_display() {
    let combined = RuleSetResult::measured_on_displays(support::wcag(), vec![]).unwrap();

    assert_eq!(combined, support::wcag());
}

/// The first part of a video passes in its own colours and the second fails in its own, or the other way
/// round.
#[test]
fn a_rule_set_fails_when_it_fails_in_one_of_two_colour_descriptions() {
    let quiet = passing(support::itu());
    for (first, second) in [
        (quiet.clone(), support::itu()),
        (support::itu(), quiet.clone()),
    ] {
        let joined = first.measured_in_other_colours(second).unwrap();
        assert_eq!(joined.verdict, Verdict::Fail);
        assert_eq!(joined.failures, support::itu().failures);
        assert_eq!(joined.transition_counts, support::itu().transition_counts);
        assert_eq!(
            joined.interpretations.len(),
            support::itu().interpretations.len()
        );
    }
    let both = support::itu()
        .measured_in_other_colours(support::itu())
        .unwrap();
    let twice = [support::itu().failures, support::itu().failures].concat();
    assert_eq!(both.failures, twice);
    let neither = quiet.clone().measured_in_other_colours(quiet).unwrap();
    assert_eq!(neither.verdict, Verdict::Pass);
}

/// The flash maps and the flash areas of the two runs join as those of two displays do, and no area stands
/// beside a failure of its kind.
#[test]
fn the_larger_numbers_of_two_colour_descriptions_stand() {
    let area = |pixels| LargestFlashArea {
        kind: FailureKind::LuminanceFlash,
        at: support::time(1, 1),
        area: Area::whole_frame(
            pixels,
            NonZeroU32::new(1_000).unwrap(),
            Number::new(0.25).unwrap(),
            Comparison::MoreThan,
        ),
    };
    let with = |pixels, transitions| {
        let mut result = passing(support::wcag());
        result.largest_flash_areas = Some(vec![area(pixels)]);
        result.flash_map = Some(support::flash_map(transitions, false));
        result
    };
    let joined = with(200, 8)
        .measured_in_other_colours(with(240, 5))
        .unwrap();
    assert_eq!(joined.largest_flash_areas, Some(vec![area(240)]));
    assert_eq!(joined.flash_map, Some(support::flash_map(8, false)));

    let failing = RuleSetResult {
        largest_flash_areas: Some(vec![]),
        ..support::wcag()
    };
    assert_eq!(failing.failures[0].kind, FailureKind::LuminanceFlash);
    let joined = with(200, 8).measured_in_other_colours(failing).unwrap();
    assert_eq!(joined.largest_flash_areas, Some(vec![]));
}

#[test]
fn results_measured_in_two_ways_are_not_joined_over_two_colour_descriptions() {
    let mut other_display = support::wcag();
    other_display.photometric_model.curve = Curve::Gamma28;
    for other in [support::itu(), other_display] {
        let error = support::wcag()
            .measured_in_other_colours(other)
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "rule set wcag-2-2-sc-2-3-1 was measured in two ways in two colour descriptions of the video"
        );
    }
}

/// A caller can supply a single field measurement on one of the displays used for the frames.
#[test]
fn fields_measured_on_another_display_of_the_frames_name_it() {
    let bt1886 = support::wcag().photometric_model;
    let gamma28 = PhotometricModel {
        curve: Curve::Gamma28,
        ..bt1886
    };
    let stated = RuleSetResult {
        photometric_model: gamma28,
        ..passing(support::wcag())
    };
    let frames =
        RuleSetResult::measured_on_displays(stated, vec![passing(support::wcag())]).unwrap();

    let combined = RuleSetResult::measured_both_ways(frames, support::wcag()).unwrap();

    assert_eq!(combined.verdict, Verdict::Fail);
    assert_eq!(combined.photometric_model, gamma28);
    assert!(
        combined
            .failures
            .iter()
            .all(|failure| failure.found_in == Some(FoundIn::Fields)
                && failure.measured_with == Some(bt1886))
    );
}

#[test]
fn fields_on_both_displays_keep_each_failure_on_its_own_display() {
    let mut stated = support::wcag();
    stated.photometric_model.curve = Curve::Gamma28;
    let expected = [stated.photometric_model, support::wcag().photometric_model];
    let frames = RuleSetResult::measured_on_displays(
        passing(stated.clone()),
        vec![passing(support::wcag())],
    )
    .unwrap();
    let fields = RuleSetResult::measured_on_displays(stated, vec![support::wcag()]).unwrap();
    let result = RuleSetResult::measured_both_ways(frames.clone(), fields.clone()).unwrap();
    for (failure, model) in result.failures.iter().zip(expected) {
        assert_eq!(failure.found_in, Some(FoundIn::Fields));
        assert_eq!(failure.measured_with, Some(model));
    }
    assert_eq!(result.failures.len(), 2);
    let mut wrong = fields.clone();
    wrong.also_measured_with[0].curve = Curve::Gamma22;
    wrong.failures.last_mut().unwrap().measured_with = Some(wrong.also_measured_with[0]);
    assert_presentation_error(
        RuleSetResult::measured_both_ways(frames.clone(), wrong),
        DIFFERENT_RULE_SETS,
    );
    let mut unnamed = fields;
    unnamed.failures[0].measured_with = None;
    assert_eq!(
        RuleSetResult::measured_both_ways(frames, unnamed).unwrap_err(),
        wrong_display()
    );
}

fn wrong_display() -> ReportError {
    ReportError::Displays {
        rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
        reason: "a failure or warning names its display exactly when the file was measured on \
                 several, and only a display the result lists",
    }
}

#[test]
fn a_report_refuses_a_failure_without_its_display_or_on_one_the_entry_does_not_list() {
    let mut stated = passing(support::wcag());
    stated.photometric_model.curve = Curve::Gamma28;
    let entry = RuleSetResult::measured_on_displays(stated, vec![support::wcag()]).unwrap();
    let named = entry.failures[0].measured_with;
    assert_eq!(named, Some(support::wcag().photometric_model));
    let unlisted = PhotometricModel {
        curve: Curve::Gamma22,
        ..support::wcag().photometric_model
    };

    for (display, consistent) in [(named, true), (None, false), (Some(unlisted), false)] {
        let mut entry = entry.clone();
        entry.failures[0].measured_with = display;
        let report = Report::new(
            "0.1.0",
            support::input(),
            support::video(),
            support::default_viewing_condition(),
            Vec::new(),
            vec![entry],
        );
        match report {
            Ok(_) => assert!(consistent, "{display:?}"),
            Err(error) => {
                assert!(!consistent, "{display:?}: {error}");
                assert_eq!(error, wrong_display());
            }
        }
    }
}

/// Fields measured on a display the frames were not measured on do not combine with them.
#[test]
fn fields_measured_on_a_display_the_frames_do_not_list_do_not_combine() {
    let frames = RuleSetResult {
        photometric_model: PhotometricModel {
            curve: Curve::Gamma28,
            ..support::wcag().photometric_model
        },
        ..passing(support::wcag())
    };

    assert_presentation_error(
        RuleSetResult::measured_both_ways(frames, support::wcag()),
        DIFFERENT_RULE_SETS,
    );
}

/// The larger flash area of two measurements stands, at the earlier time where they are equal, and
/// none stands beside a failure of its kind.
#[test]
fn the_larger_flash_area_of_both_measurements_stands_without_a_failure() {
    let frame = NonZeroU32::new(1_000).unwrap();
    let area = |pixels, seconds| LargestFlashArea {
        kind: FailureKind::LuminanceFlash,
        at: support::time(seconds, 1),
        area: Area::whole_frame(
            pixels,
            frame,
            Number::new(0.25).unwrap(),
            Comparison::MoreThan,
        ),
    };
    let with = |areas: Option<Vec<LargestFlashArea>>| RuleSetResult {
        largest_flash_areas: areas,
        ..passing(support::iso())
    };
    for (frames, fields, expected) in [
        (vec![area(200, 1)], vec![area(240, 3)], vec![area(240, 3)]),
        (vec![area(200, 3)], vec![area(200, 1)], vec![area(200, 1)]),
        (vec![], vec![area(200, 1)], vec![area(200, 1)]),
        (vec![area(200, 1)], vec![], vec![area(200, 1)]),
    ] {
        let combined =
            RuleSetResult::measured_both_ways(with(Some(frames)), with(Some(fields))).unwrap();
        assert_eq!(combined.largest_flash_areas, Some(expected));
    }
    let combined = RuleSetResult::measured_both_ways(with(None), with(None)).unwrap();
    assert_eq!(combined.largest_flash_areas, None);

    let fields = RuleSetResult {
        largest_flash_areas: Some(vec![]),
        ..support::wcag()
    };
    assert_eq!(fields.failures[0].kind, FailureKind::LuminanceFlash);
    let frames = RuleSetResult {
        largest_flash_areas: Some(vec![area(200, 1)]),
        ..passing(support::wcag())
    };
    let combined = RuleSetResult::measured_both_ways(frames, fields).unwrap();
    assert_eq!(combined.largest_flash_areas, Some(vec![]));
}

/// A flash that is within the area limit in one measurement and over it in the other is reported by
/// the failure or by the warning of the relaxed tier alone.
#[test]
fn a_large_flash_in_the_view_goes_beside_a_failure_of_the_other_measurement() {
    let warning = |kind, start, end| Warning {
        kind,
        start: support::time(start, 30),
        end: support::time(end, 30),
        ..support::iso().warnings[0].clone()
    };
    let large = |start, end| warning(WarningKind::LargeInView, start, end);
    let with = |warnings| RuleSetResult {
        warnings,
        ..passing(support::itu())
    };
    let kept = |combined: RuleSetResult| {
        combined
            .warnings
            .iter()
            .filter(|warning| warning.kind == WarningKind::LargeInView)
            .map(|warning| warning.start)
            .collect::<Vec<_>>()
    };
    // The luminance failure of the fixture lasts from 67/30 to 105/30 s.
    let mut failing = support::itu();
    failing.failures.truncate(1);
    let first = with(vec![large(0, 66), large(60, 67), large(106, 120)]);
    let expected = [support::time(0, 30), support::time(106, 30)];
    let both = RuleSetResult::measured_both_ways(first.clone(), failing.clone()).unwrap();
    assert_eq!(kept(both), expected);
    let mut other_display = failing.clone();
    other_display.photometric_model.curve = Curve::Gamma28;
    let displays = RuleSetResult::measured_on_displays(first.clone(), vec![other_display]).unwrap();
    assert_eq!(kept(displays), expected);

    let tier = with(vec![warning(WarningKind::RelaxedTier, 67, 105)]);
    let both = RuleSetResult::measured_both_ways(first.clone(), tier).unwrap();
    assert_eq!(kept(both), expected);

    // A scene change says nothing about the flash.
    failing.failures[0].kind = FailureKind::SceneChange;
    let both = RuleSetResult::measured_both_ways(first, failing).unwrap();
    assert_eq!(kept(both).len(), 3);
}

#[test]
fn two_results_of_different_rule_sets_do_not_combine() {
    // The display is the same, so only the rule set is refused.
    let mut other = support::wcag();
    other.id = "itu-r-bt1702-3".to_owned();
    assert_presentation_error(
        RuleSetResult::measured_both_ways(support::wcag(), other),
        DIFFERENT_RULE_SETS,
    );
}

#[test]
fn the_transition_count_of_both_measurements_is_the_higher_one_at_each_time() {
    let cases = [
        (
            vec![stretch((0, 1), (1, 1), 3, false)],
            vec![
                stretch((1, 2), (3, 2), 5, false),
                stretch((3, 2), (2, 1), 2, false),
            ],
            vec![
                stretch((0, 1), (1, 2), 3, false),
                stretch((1, 2), (3, 2), 5, false),
                stretch((3, 2), (2, 1), 2, false),
            ],
        ),
        (
            vec![stretch((0, 1), (2, 1), 5, false)],
            vec![stretch((1, 2), (1, 1), 3, false)],
            vec![stretch((0, 1), (2, 1), 5, false)],
        ),
        (
            vec![stretch((0, 1), (1, 1), 5, true)],
            vec![stretch((0, 1), (1, 1), 5, false)],
            vec![stretch((0, 1), (1, 1), 5, true)],
        ),
        (
            vec![stretch((0, 1), (1, 1), 4, false)],
            vec![stretch((2, 1), (3, 1), 4, false)],
            vec![
                stretch((0, 1), (1, 1), 4, false),
                stretch((2, 1), (3, 1), 4, false),
            ],
        ),
    ];
    for (frames, fields, expected) in cases {
        let combined =
            RuleSetResult::measured_both_ways(with_counts(frames), with_counts(fields)).unwrap();
        assert_eq!(combined.transition_counts, expected);
    }
}

#[test]
fn a_count_without_length_stays_where_no_count_of_the_other_measurement_holds_its_time() {
    let cases = [
        // Outside every stretch with length, the instant stays.
        (
            vec![stretch((0, 1), (1, 1), 3, false)],
            vec![stretch((2, 1), (2, 1), 4, false)],
            vec![
                stretch((0, 1), (1, 1), 3, false),
                stretch((2, 1), (2, 1), 4, false),
            ],
        ),
        // Two instants at one time keep the higher reading, a lower bound before an exact count.
        (
            vec![stretch((2, 1), (2, 1), 4, false)],
            vec![stretch((2, 1), (2, 1), 4, true)],
            vec![stretch((2, 1), (2, 1), 4, true)],
        ),
        // Inside an equal or higher count, the instant adds nothing.
        (
            vec![stretch((0, 1), (1, 1), 5, false)],
            vec![stretch((1, 2), (1, 2), 5, false)],
            vec![stretch((0, 1), (1, 1), 5, false)],
        ),
        (
            vec![stretch((0, 1), (1, 1), 5, true)],
            vec![stretch((1, 2), (1, 2), 5, true)],
            vec![stretch((0, 1), (1, 1), 5, true)],
        ),
    ];
    for (frames, fields, expected) in cases {
        let combined =
            RuleSetResult::measured_both_ways(with_counts(frames), with_counts(fields)).unwrap();
        assert_eq!(combined.transition_counts, expected);
    }
}

#[test]
fn a_count_without_length_inside_a_lower_count_of_the_other_measurement_is_refused() {
    for instant in [
        stretch((1, 2), (1, 2), 6, false),
        stretch((1, 2), (1, 2), 5, true),
    ] {
        let combined = RuleSetResult::measured_both_ways(
            with_counts(vec![stretch((0, 1), (1, 1), 5, false)]),
            with_counts(vec![instant]),
        );
        assert_presentation_error(
            combined,
            "a count without length lies inside a lower count of the other measurement",
        );
    }
}

#[test]
fn a_report_with_both_measurements_names_the_measurement_of_each_failure() {
    let combined = RuleSetResult::measured_both_ways(support::wcag(), support::wcag()).unwrap();
    let mut metadata = presentation();
    metadata.failures[0].failure = 1;
    let json: serde_json::Value = serde_json::from_str(
        &both_ways(vec![combined.clone()], metadata.clone())
            .unwrap()
            .to_json(),
    )
    .unwrap();
    assert_eq!(json["rule_sets"][0]["failures"][0]["found_in"], "frames");
    assert_eq!(json["rule_sets"][0]["failures"][1]["found_in"], "fields");
    // A failure found in the frames has no field to name.
    metadata.failures[0].failure = 0;
    assert_presentation_error(both_ways(vec![combined], metadata), UNKNOWN_FIELD_FAILURE);
}

#[test]
fn a_failure_or_warning_without_its_measurement_contradicts_a_field_measurement() {
    // Keep an identity for each failure found in the fields.
    let mut fields = presentation();
    fields.failures.clear();
    let reason = "every failure and warning must name the measurement that found it";
    assert_presentation_error(both_ways(vec![support::wcag()], fields.clone()), reason);
    assert_presentation_error(both_ways(vec![support::nhk()], fields), reason);
    assert_presentation_error(
        both_ways(vec![fields_fail(), support::itu()], presentation()),
        reason,
    );
}

#[test]
fn a_report_that_names_a_measurement_without_the_field_measurement_is_refused() {
    for rule_sets in [vec![fields_fail()], vec![fields_fail(), support::itu()]] {
        let report = Report::new(
            "test",
            support::input(),
            support::video(),
            support::default_viewing_condition(),
            vec![],
            rule_sets,
        );
        assert_presentation_error(
            report,
            "a failure or warning that names its measurement needs the field measurement",
        );
    }
}

#[test]
fn a_report_measured_one_way_names_no_measurement() {
    let json = Report::new(
        "test",
        support::input(),
        support::video(),
        support::default_viewing_condition(),
        vec![],
        vec![support::wcag()],
    )
    .unwrap()
    .to_json();
    assert!(json.contains("\"found_in\": null"));
    assert!(!json.contains("\"found_in\": \""));
    assert!(json.contains("\"presentation\": null"));
}

#[test]
fn fields_measured_up_to_a_time_hold_no_failure_after_it() {
    let mut stopped = presentation();
    stopped.stopped = Some(FieldsStopped {
        at: support::time(4, 1),
        reason: "picture times must be exact".to_owned(),
    });
    let json: serde_json::Value =
        serde_json::from_str(&report(stopped.clone()).unwrap().to_json()).unwrap();
    assert_eq!(json["presentation"]["stopped"]["at"]["numerator"], 4);
    assert_eq!(
        json["presentation"]["stopped"]["reason"],
        "picture times must be exact"
    );
    // The failure ends at 105/30 s, after 3 s.
    stopped.stopped = Some(FieldsStopped {
        at: support::time(3, 1),
        reason: "picture times must be exact".to_owned(),
    });
    assert_presentation_error(
        report(stopped),
        "a failure found in the fields must end before the model stopped",
    );
}

fn presentation() -> PresentationReport {
    let first = SourceSample {
        sample: 67,
        picture: 33,
        field: PresentationField::Bottom,
        time: support::time(67, 30),
    };
    PresentationReport {
        model: PresentationModel::SpatialBobRepeat,
        assumption: "same-field row repetition".to_owned(),
        source_video: support::video(),
        source_field_order: PresentationOrder::TopFieldFirst,
        analysis_field_order: PresentationOrder::Progressive,
        field_order_origin: FieldOrderOrigin::DecoderOutput,
        samples: 200,
        source_pictures: 100,
        interval_origin: PresentationIntervalOrigin::AviStreamHeader,
        stopped: None,
        failures: vec![PresentationFailure {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned(),
            failure: 0,
            first: first.clone(),
            last: SourceSample {
                sample: 105,
                picture: 52,
                field: PresentationField::Bottom,
                time: support::time(105, 30),
            },
            focus: None,
            still: first,
        }],
    }
}

#[test]
fn presentation_rejects_missing_and_unknown_failure_identities() {
    assert!(report(presentation()).is_ok());
    let mut missing = presentation();
    missing.failures.clear();
    assert_presentation_error(
        report(missing),
        "every failure found in the fields needs exactly one source identity",
    );
    let mut unknown_rule = presentation();
    unknown_rule.failures[0].rule_set = "unknown".to_owned();
    assert_presentation_error(report(unknown_rule), UNKNOWN_FIELD_FAILURE);
    let mut unknown_failure = presentation();
    unknown_failure.failures[0].failure = 1;
    assert_presentation_error(report(unknown_failure), UNKNOWN_FIELD_FAILURE);
}

#[test]
fn presentation_rejects_two_identities_for_the_same_failure() {
    let (rule, mut metadata) = two_field_failures();
    metadata.failures[1] = metadata.failures[0].clone();
    assert_presentation_error(
        both_ways(vec![rule], metadata),
        "a failure identity must appear only once",
    );
}

#[test]
fn the_list_names_flashes_between_fields_exactly_where_the_fields_were_not_measured_to_the_end() {
    let mut stopped = presentation();
    stopped.stopped = Some(FieldsStopped {
        at: support::time(4, 1),
        reason: "no clock".to_owned(),
    });
    for (presentation, entries, reason) in [
        (stopped, vec![], "the fields were not measured to the end"),
        (
            presentation(),
            vec![between_fields()],
            "the fields were measured to the end",
        ),
    ] {
        let refused = with_entries(entries, vec![fields_fail()], presentation);
        assert_eq!(
            refused.unwrap_err(),
            ReportError::NotCovered {
                id: NotCoveredId::FlashesBetweenFields,
                reason,
            }
        );
    }
}

#[test]
fn presentation_needs_a_sample_even_when_there_are_no_failures() {
    let mut empty = presentation();
    empty.failures.clear();
    empty.samples = 0;
    empty.source_pictures = 0;
    assert_presentation_error(
        both_ways(vec![passing(support::wcag())], empty),
        WRONG_MODEL,
    );
}

#[test]
fn presentation_checks_the_picture_count_and_analysis_order() {
    let mut wrong_count = presentation();
    wrong_count.source_pictures = 99;
    assert_presentation_error(report(wrong_count), WRONG_MODEL);

    let mut interlaced = presentation();
    interlaced.analysis_field_order = PresentationOrder::TopFieldFirst;
    assert_presentation_error(report(interlaced), WRONG_MODEL);
}

#[test]
fn the_source_and_analysis_pictures_must_have_the_same_size() {
    let mut wider = presentation();
    wider.source_video.width += 1;
    assert_presentation_error(report(wider), WRONG_MODEL);

    let mut taller = presentation();
    taller.source_video.height += 1;
    assert_presentation_error(report(taller), WRONG_MODEL);
}

#[test]
fn presentation_rejects_a_sample_past_the_end_even_in_the_last_picture() {
    // Both counts give 53 pictures. Only 106 samples include the bottom field of picture 52.
    let mut metadata = presentation();
    metadata.source_pictures = 53;
    metadata.samples = 106;
    assert!(report(metadata.clone()).is_ok());
    metadata.samples = 105;
    assert_presentation_error(report(metadata), WRONG_ENDPOINTS);
}

#[test]
fn presentation_checks_the_picture_of_a_sample() {
    let mut metadata = presentation();
    let last = &mut metadata.failures[0].last;
    last.sample = 199;
    last.picture = 99;
    assert!(report(metadata.clone()).is_ok());
    // Picture 100 is outside the source. Picture 98 exists but belongs to other samples.
    for picture in [100, 98] {
        metadata.failures[0].last.picture = picture;
        assert_presentation_error(report(metadata.clone()), WRONG_ENDPOINTS);
    }
}

#[test]
fn presentation_checks_the_field_of_each_endpoint() {
    let mut wrong_first = presentation();
    let failure = &mut wrong_first.failures[0];
    failure.first.field = PresentationField::Top;
    failure.still = failure.first.clone();
    assert_presentation_error(report(wrong_first), WRONG_ENDPOINTS);

    let mut wrong_last = presentation();
    wrong_last.failures[0].last.field = PresentationField::Top;
    assert_presentation_error(report(wrong_last), WRONG_ENDPOINTS);
}

#[test]
fn the_first_sample_must_not_follow_the_last() {
    let mut metadata = presentation();
    // Keep the failure times and put the last sample before sample 67.
    metadata.failures[0].last.sample = 65;
    metadata.failures[0].last.picture = 32;
    assert_presentation_error(report(metadata), WRONG_ENDPOINTS);
}

#[test]
fn presentation_times_must_match_both_ends_of_the_failure() {
    let mut wrong_start = presentation();
    let failure = &mut wrong_start.failures[0];
    failure.first.time = support::time(68, 30);
    failure.still = failure.first.clone();
    assert_presentation_error(report(wrong_start), WRONG_ENDPOINTS);

    let mut wrong_end = presentation();
    wrong_end.failures[0].last.time = support::time(104, 30);
    assert_presentation_error(report(wrong_end), WRONG_ENDPOINTS);
}

#[test]
fn the_still_must_match_the_first_sample_in_every_field() {
    let mut wrong_sample = presentation();
    wrong_sample.failures[0].still.sample = 68;
    assert_presentation_error(report(wrong_sample), WRONG_STILL_OR_FOCUS);
    let mut wrong_picture = presentation();
    wrong_picture.failures[0].still.picture = 34;
    assert_presentation_error(report(wrong_picture), WRONG_STILL_OR_FOCUS);
    let mut wrong_field = presentation();
    wrong_field.failures[0].still.field = PresentationField::Top;
    assert_presentation_error(report(wrong_field), WRONG_STILL_OR_FOCUS);
    let mut wrong_time = presentation();
    wrong_time.failures[0].still.time = support::time(68, 30);
    assert_presentation_error(report(wrong_time), WRONG_STILL_OR_FOCUS);
}

#[test]
fn only_a_failure_with_a_focus_needs_a_focus_on_the_first_sample() {
    let mut metadata = presentation();
    metadata.failures[0].focus = Some(metadata.failures[0].first.clone());
    assert_presentation_error(report(metadata.clone()), WRONG_STILL_OR_FOCUS);

    let mut rule = fields_fail();
    rule.failures[0].focus = Some(Window {
        x: 0,
        y: 0,
        width: NonZeroU32::MIN,
        height: NonZeroU32::MIN,
    });
    assert!(both_ways(vec![rule.clone()], metadata.clone()).is_ok());
    metadata.failures[0].focus = Some(metadata.failures[0].last.clone());
    assert_presentation_error(
        both_ways(vec![rule.clone()], metadata),
        WRONG_STILL_OR_FOCUS,
    );
    assert_presentation_error(both_ways(vec![rule], presentation()), WRONG_STILL_OR_FOCUS);
}

#[test]
fn presentation_of_a_progressive_source_is_refused() {
    // Counts and identities agree with a progressive source, so only its order is refused.
    let mut progressive = presentation();
    progressive.source_field_order = PresentationOrder::Progressive;
    progressive.source_pictures = progressive.samples;
    for failure in &mut progressive.failures {
        for sample in [&mut failure.first, &mut failure.last, &mut failure.still] {
            sample.picture = sample.sample;
            sample.field = PresentationField::WholePicture;
        }
    }
    assert_presentation_error(report(progressive), WRONG_MODEL);
}

#[test]
fn presentation_compares_times_as_exact_fractions() {
    let mut metadata = presentation();
    metadata.failures[0].first.time = support::time(134, 60);
    metadata.failures[0].still.time = support::time(201, 90);
    assert!(report(metadata).is_ok());
}

#[test]
fn presentation_html_rejects_a_still_from_another_time() {
    let report = report(presentation()).unwrap();
    let mut still = support::still("wcag-2-2-sc-2-3-1", 0);
    assert_presentation_error(report.to_html(&[still.clone()]), WRONG_HTML_TIME);
    still.time = support::time(67, 30);
    assert!(report.to_html(&[still]).is_ok());
}

#[test]
fn presentation_html_names_the_source_of_the_first_and_the_last_still() {
    let report = report(presentation()).unwrap();
    let still_at = |numerator| {
        let mut still = support::still("wcag-2-2-sc-2-3-1", 0);
        still.time = support::time(numerator, 30);
        still
    };
    let html = report.to_html(&[still_at(67), still_at(105)]).unwrap();
    assert!(html.contains(
        "First frame at 0:02.23, flash area outlined; source picture 33, bottom field, \
         presentation sample 67"
    ));
    assert!(html.contains(
        "Last frame at 0:03.50, flash area outlined; source picture 52, bottom field, \
         presentation sample 105"
    ));
    // A still between the first and the last failing sample has no source the report names.
    assert_presentation_error(
        report.to_html(&[still_at(67), still_at(104)]),
        WRONG_HTML_TIME,
    );
}

#[test]
fn the_field_measurement_satisfies_the_schema_and_fixed_names_reject_typos() {
    let schema: serde_json::Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).unwrap();
    let mut stopped = presentation();
    stopped.stopped = Some(FieldsStopped {
        at: support::time(4, 1),
        reason: "picture times must be exact".to_owned(),
    });
    let mut json: serde_json::Value =
        serde_json::from_str(&report(stopped).unwrap().to_json()).unwrap();
    let mut errors = vec![];
    schema_check::check(&schema, &schema, &json, "", &mut errors);
    assert_eq!(errors, [] as [String; 0]);
    json["presentation"]["model"] = serde_json::json!("spatial_bob_repeet");
    schema_check::check(&schema, &schema, &json, "", &mut errors);
    assert_ne!(errors, [] as [String; 0]);
    errors.clear();
    json["presentation"]["model"] = serde_json::json!("spatial_bob_repeat");
    json["rule_sets"][0]["failures"][0]["found_in"] = serde_json::json!("field");
    schema_check::check(&schema, &schema, &json, "", &mut errors);
    assert_ne!(errors, [] as [String; 0]);
}

#[test]
fn presentation_rejects_two_times_for_one_sample() {
    let mut metadata = presentation();
    metadata.failures[0].last.sample = 67;
    metadata.failures[0].last.picture = 33;
    assert_presentation_error(report(metadata), TWO_TIMES);
}

#[test]
fn presentation_html_names_counts_and_duration_provenance() {
    let report = report(presentation()).unwrap();
    let mut still = support::still("wcag-2-2-sc-2-3-1", 0);
    still.time = support::time(67, 30);
    let html = report.to_html(&[still]).unwrap();
    assert!(html.contains("100 source pictures; 200 presentation samples"));
    assert!(html.contains("Duration provenance: AVI stream header"));
}

/// Two failures start one sample apart and end on the same sample.
fn two_field_failures() -> (RuleSetResult, PresentationReport) {
    let mut fields = support::wcag();
    let mut later = fields.failures[0].clone();
    later.start = support::time(68, 30);
    fields.failures.push(later);
    let rule = RuleSetResult::measured_both_ways(passing(support::wcag()), fields).unwrap();
    let mut metadata = presentation();
    let mut later = metadata.failures[0].clone();
    later.failure = 1;
    later.first.time = support::time(68, 30);
    later.first.sample = 68;
    later.first.picture = 34;
    later.first.field = PresentationField::Top;
    later.still = later.first.clone();
    metadata.failures.push(later);
    (rule, metadata)
}

#[test]
fn presentation_checks_sample_times_across_failures() {
    let (rule, mut metadata) = two_field_failures();
    assert!(both_ways(vec![rule.clone()], metadata.clone()).is_ok());
    let later = &mut metadata.failures[1];
    later.first.sample = 67;
    later.first.picture = 33;
    later.first.field = PresentationField::Bottom;
    later.still = later.first.clone();
    assert_presentation_error(both_ways(vec![rule], metadata), TWO_TIMES);
}

#[test]
fn presentation_times_must_increase_with_sample_numbers_across_failures() {
    // Sample 68 must come strictly after sample 67 at 67/30 s.
    for time in [support::time(67, 30), support::time(66, 30)] {
        let (mut rule, mut metadata) = two_field_failures();
        rule.failures[1].start = time;
        metadata.failures[1].first.time = time;
        metadata.failures[1].still.time = time;
        assert_presentation_error(
            both_ways(vec![rule], metadata),
            "presentation times must increase with sample indices",
        );
    }
}

#[test]
fn the_flash_map_of_both_measurements_holds_the_larger_number_of_each_part() {
    let with_map = |change: fn(&mut FlashMap)| {
        let mut map = support::flash_map(9, false);
        change(&mut map);
        let mut result = support::wcag();
        result.flash_map = Some(map);
        result
    };
    let luminance = |map: &mut FlashMap, cell: usize, count: u64| {
        map.luminance_transitions.as_mut().unwrap()[cell] = count;
    };
    let mut frames = with_map(|_| {});
    let mut fields = frames.clone();
    luminance(frames.flash_map.as_mut().unwrap(), 0, 5);
    luminance(frames.flash_map.as_mut().unwrap(), 1, 2);
    luminance(fields.flash_map.as_mut().unwrap(), 0, 3);
    luminance(fields.flash_map.as_mut().unwrap(), 1, 4);
    fields.flash_map.as_mut().unwrap().red_transitions = Some(vec![1; 576]);

    let map = RuleSetResult::measured_both_ways(frames.clone(), fields)
        .unwrap()
        .flash_map
        .unwrap();
    assert_eq!(map.luminance_transitions.as_ref().unwrap()[..3], [5, 4, 0]);
    assert_eq!(map.red_transitions, Some(vec![1; 576]));

    let mut without = support::wcag();
    without.flash_map = None;
    let combined = RuleSetResult::measured_both_ways(without, frames.clone()).unwrap();
    assert_eq!(combined.flash_map, frames.flash_map);

    let other_grid = with_map(|map| map.cell_pixels = NonZeroU32::new(61).unwrap());
    assert_presentation_error(
        RuleSetResult::measured_both_ways(frames, other_grid),
        "the flash maps of the frames and the fields must divide the picture the same way",
    );
}
