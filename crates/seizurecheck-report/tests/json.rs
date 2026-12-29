//! The JSON report, tested through the crate's public interface.

mod support;

use std::num::{NonZeroU32, NonZeroU64};

use seizurecheck_report::{
    Area, BalancedTransitions, Comparison, CountEffect, CountLimit, CountStretch, FailureKind,
    LargestFlashArea, Limit, Number, Report, ReportError, RuleSetKind, SolidAngle, StartLeftOut,
    Time, UnstatedLength, Verdict, ViewingCondition, Warning, WarningKind, WindowSize,
};
use support::{
    default_viewing_condition, dropped_pictures, input, iso, itu, itu_pattern,
    itu_with_a_pattern_warning, nhk, nhk_failing, nine_empty_slots, not_covered, number,
    one_to_seven_seconds, sharing_an_interpretation, time, video, wcag, whole_frame_over_a_quarter,
};

fn example() -> Report {
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        not_covered(),
        vec![wcag(), itu_with_a_pattern_warning(), nhk()],
    )
    .expect("the example report is consistent")
}

fn json_value(report: &Report) -> serde_json::Value {
    serde_json::from_str(&report.to_json()).expect("the report is JSON")
}

/// Set this variable to rewrite the checked-in example from the fixtures.
const WRITE_VARIABLE: &str = "SEIZURECHECK_WRITE_EXAMPLE_JSON";

#[test]
fn writes_the_documented_json_byte_for_byte() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/example-report.json");
    let generated = example().to_json();
    if std::env::var_os(WRITE_VARIABLE).is_some() {
        std::fs::write(&path, &generated).expect("the example file is writable");
    }
    let checked_in = std::fs::read_to_string(&path).unwrap_or_default();

    assert!(
        checked_in == generated,
        "{} differs from the JSON the fixtures give. If the change is intended, run \
         `{WRITE_VARIABLE}=1 cargo test -p seizurecheck-report --test json` and commit the file.",
        path.display()
    );
}

#[test]
fn equal_input_gives_identical_bytes() {
    assert_eq!(example().to_json(), example().to_json());
}

#[test]
fn has_no_overall_verdict() {
    let value = json_value(&example());
    let keys: Vec<&String> = value
        .as_object()
        .expect("the report is an object")
        .keys()
        .collect();

    assert_eq!(
        keys,
        [
            "input",
            "interpretation_count",
            "not_covered",
            "presentation",
            "rule_sets",
            "schema_version",
            "time_range",
            "tool_version",
            "video",
            "viewing_condition",
            "what_a_pass_does_not_cover"
        ]
    );
}

#[test]
fn reports_the_iso_verdict_with_its_name_and_warning() {
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![iso()],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(value["rule_sets"][0]["name"], "ISO 9241-391:2016");
    assert_eq!(value["rule_sets"][0]["verdict"], "pass");
    assert_eq!(
        value["rule_sets"][0]["warnings"][0]["kind"],
        "extended_flashing"
    );
}

#[test]
fn names_a_proposal_as_a_proposal() {
    let mut trace = nhk();
    trace.id = "trace-2024".to_owned();
    trace.name = "Trace Center 2024 proposal".to_owned();
    trace.kind = RuleSetKind::Proposal;
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![trace],
    )
    .expect("consistent");

    assert_eq!(json_value(&report)["rule_sets"][0]["kind"], "proposal");
}

#[test]
fn records_a_stated_viewing_condition() {
    let stated = ViewingCondition::Stated {
        screen: "121x68cm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 1210.into(),
        screen_height_mm: 680.into(),
        distance: "2.5m".to_owned(),
        viewing_distance_mm: 2500.into(),
        farthest_viewing_distance_mm: None,
    };
    let report = Report::new("0.1.0", input(), video(), stated, Vec::new(), vec![itu()])
        .expect("consistent");

    assert_eq!(
        json_value(&report)["viewing_condition"],
        serde_json::json!({
            "source": "stated",
            "screen": "121x68cm",
            "screen_diagonal_mm": null,
            "screen_width_mm": 1210,
            "screen_height_mm": 680,
            "distance": "2.5m",
            "viewing_distance_mm": 2500,
            "farthest_viewing_distance_mm": null
        })
    );
}

#[test]
fn gives_the_count_limits_of_a_passing_rule_set() {
    let mut rule_set = itu();
    rule_set.verdict = Verdict::Pass;
    rule_set.verdict_under_lenient_readings = Verdict::Pass;
    rule_set.failures.clear();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect("consistent");

    assert_eq!(
        json_value(&report)["rule_sets"][0]["count_limits"],
        serde_json::json!([
            { "kind": "luminance_flash", "limit": 6, "effect": "fails" },
            { "kind": "red_flash", "limit": 6, "effect": "fails" }
        ])
    );
}

#[test]
fn refuses_a_fail_without_a_failure() {
    let mut rule_set = itu();
    rule_set.failures.clear();

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("a fail needs a failure");

    assert_eq!(
        error,
        ReportError::VerdictContradictsFailures {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
}

#[test]
fn refuses_a_pass_with_a_failure() {
    let mut rule_set = nhk();
    rule_set.failures = itu().failures;

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("a pass has no failure");

    assert_eq!(
        error,
        ReportError::VerdictContradictsFailures {
            rule_set: "nhk-jba-2020".to_owned()
        }
    );
}

#[test]
fn refuses_a_failure_that_ends_before_it_starts() {
    let mut rule_set = wcag();
    rule_set.failures[0].start = time(3, 1);
    rule_set.failures[0].end = time(2, 1);

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("end before start");

    assert_eq!(
        error,
        ReportError::EndBeforeStart {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned()
        }
    );
}

#[test]
fn refuses_a_warning_or_a_stretch_that_ends_before_it_starts() {
    let mut warning = nhk();
    warning.warnings[0].end = time(0, 1);
    let mut stretch = nhk();
    stretch.transition_counts[0].until = time(1, 1);

    for rule_set in [warning, stretch] {
        let error = Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![rule_set],
        )
        .expect_err("end before start");

        assert_eq!(
            error,
            ReportError::EndBeforeStart {
                rule_set: "nhk-jba-2020".to_owned()
            }
        );
    }
}

#[test]
fn accepts_a_failure_of_a_single_instant() {
    let mut rule_set = wcag();
    // 2/1 and 60/30 are the same instant written two ways.
    rule_set.failures[0].start = time(2, 1);
    rule_set.failures[0].end = time(60, 30);

    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    );

    assert!(report.is_ok());
}

#[test]
fn refuses_a_failure_with_an_unlisted_interpretation() {
    let mut rule_set = itu();
    rule_set
        .interpretations
        .retain(|interpretation| interpretation.id != "red-flash-by-the-iso-definition");

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("the interpretation must be listed");

    assert_eq!(
        error,
        ReportError::UnlistedInterpretation {
            rule_set: "itu-r-bt1702-3".to_owned(),
            interpretation: "red-flash-by-the-iso-definition".to_owned()
        }
    );
}

#[test]
fn refuses_a_warning_with_an_unlisted_interpretation() {
    let mut rule_set = nhk();
    rule_set.warnings[0].interpretations = vec!["relaxed-tier-in-candela".to_owned()];

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("the interpretation must be listed");

    assert_eq!(
        error,
        ReportError::UnlistedInterpretation {
            rule_set: "nhk-jba-2020".to_owned(),
            interpretation: "relaxed-tier-in-candela".to_owned()
        }
    );
}

#[test]
fn refuses_a_failure_that_rests_on_no_interpretation() {
    let mut rule_set = wcag();
    rule_set.failures[0].rests_on_interpretation = true;

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("an interpretation must be named");

    assert_eq!(
        error,
        ReportError::RestsOnNoInterpretation {
            rule_set: "wcag-2-2-sc-2-3-1".to_owned()
        }
    );
}

/// The error of a report with `rule_set` alone.
fn refused(rule_set: seizurecheck_report::RuleSetResult) -> ReportError {
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect_err("a report that contradicts itself")
}

#[test]
fn refuses_a_failure_that_names_an_interpretation_it_rests_on_without_saying_so() {
    let mut rule_set = itu();
    rule_set.failures[1].rests_on_interpretation = false;
    assert_eq!(
        refused(rule_set),
        ReportError::RestsOnNoInterpretation {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
}

#[test]
fn refuses_a_failure_that_rests_on_a_reading_seizurecheck_does_not_evaluate() {
    let mut rule_set = itu();
    rule_set.failures[1].rests_on = vec!["flash-area-per-pixel".to_owned()];
    assert_eq!(
        refused(rule_set),
        ReportError::LenientReadingContradictsClass {
            rule_set: "itu-r-bt1702-3".to_owned(),
            interpretation: "flash-area-per-pixel".to_owned()
        }
    );
    // Nor may a failure list it as evaluated.
    let mut rule_set = itu();
    rule_set.failures[0].lenient_readings_evaluated = vec!["flash-area-per-pixel".to_owned()];
    assert_eq!(
        refused(rule_set),
        ReportError::LenientReadingContradictsClass {
            rule_set: "itu-r-bt1702-3".to_owned(),
            interpretation: "flash-area-per-pixel".to_owned()
        }
    );
}

#[test]
fn refuses_a_verdict_under_the_lenient_readings_that_contradicts_the_failures() {
    // The luminance flash failure remains under them.
    let mut rule_set = itu();
    rule_set.verdict_under_lenient_readings = Verdict::Pass;
    assert_eq!(
        refused(rule_set),
        ReportError::LenientVerdictContradictsFailures {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
    let mut rule_set = itu();
    rule_set.failures[0].removed_under_lenient_readings = true;
    assert_eq!(
        refused(rule_set),
        ReportError::LenientVerdictContradictsFailures {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
}

#[test]
fn a_failure_says_what_the_lenient_readings_do_to_it() {
    let value = json_value(&example());
    let rule_set = &value["rule_sets"][1];
    assert_eq!(rule_set["verdict_under_lenient_readings"], "fail");
    let red = &rule_set["failures"][1];
    assert_eq!(red["rests_on_interpretation"], true);
    assert_eq!(
        red["rests_on"],
        serde_json::json!(["red-flash-by-the-iso-definition"])
    );
    assert_eq!(red["removed_under_lenient_readings"], true);
    assert_eq!(
        red["lenient_readings_evaluated"],
        serde_json::json!(["red-flash-by-the-iso-definition"])
    );
    assert_eq!(
        rule_set["failures"][0]["lenient_readings_not_evaluated"],
        serde_json::json!(["flash-area-per-pixel"])
    );
    assert_eq!(
        rule_set["interpretations"][2]["lenient_reading"],
        "evaluated"
    );
    assert_eq!(
        rule_set["interpretations"][0]["lenient_reading"],
        "not_evaluated"
    );
}

#[test]
fn gives_each_rule_set_its_own_verdict_when_they_disagree() {
    let mut itu_passes = itu();
    itu_passes.verdict = Verdict::Pass;
    itu_passes.verdict_under_lenient_readings = Verdict::Pass;
    itu_passes.failures.clear();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![wcag(), itu_passes],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(value["rule_sets"][0]["id"], "wcag-2-2-sc-2-3-1");
    assert_eq!(value["rule_sets"][0]["verdict"], "fail");
    assert_eq!(value["rule_sets"][1]["id"], "itu-r-bt1702-3");
    assert_eq!(value["rule_sets"][1]["verdict"], "pass");
}

#[test]
fn reports_extended_flashing_as_a_warning_beside_a_pass() {
    let mut rule_set = itu();
    rule_set.verdict = Verdict::Pass;
    rule_set.verdict_under_lenient_readings = Verdict::Pass;
    rule_set.failures.clear();
    rule_set.warnings = vec![Warning {
        kind: WarningKind::ExtendedFlashing,
        clause: "Annex 1, Guideline 1".to_owned(),
        start: time(0, 1),
        end: time(6, 1),
        area: whole_frame_over_a_quarter(),
        interpretations: vec![],
        uncounted: None,
        solid_angle: None,
        found_in: None,
        measured_with: None,
    }];
    rule_set.transition_counts = vec![CountStretch {
        kind: FailureKind::LuminanceFlash,
        start: time(1, 1),
        until: time(2, 1),
        count: 4,
        lower_bound: false,
    }];
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(value["rule_sets"][0]["verdict"], "pass");
    assert_eq!(
        value["rule_sets"][0]["warnings"],
        serde_json::json!([{
            "kind": "extended_flashing",
            "clause": "Annex 1, Guideline 1",
            "start": {
                "seconds": 0, "numerator": 0, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
            "end": {
                "seconds": 6, "numerator": 6, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
            "area": {
                "pixels": 2_073_600,
                "region": { "type": "whole_frame" },
                "region_pixels": 2_073_600,
                "share": 1,
                "limit": 0.25,
                "comparison": "more_than"
            },
            "interpretations": [],
            "uncounted": null,
            "solid_angle": null,
            "found_in": null,
            "measured_with": null
        }])
    );
    assert_eq!(
        value["rule_sets"][0]["transition_counts"],
        serde_json::json!([{
            "kind": "luminance_flash",
            "start": {
                "seconds": 1, "numerator": 1, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
            "until": {
                "seconds": 2, "numerator": 2, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
            "count": 4,
            "lower_bound": false
        }])
    );
}

#[test]
fn reports_a_pattern_failure_and_the_pattern_warnings() {
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![itu_pattern(), wcag()],
    )
    .expect("consistent");

    let value = json_value(&report);
    let failure = &value["rule_sets"][0]["failures"][0];

    assert_eq!(failure["kind"], "stationary_pattern");
    assert_eq!(
        failure["measurements"][0],
        serde_json::json!({
            "quantity": "stripe_pairs",
            "measured": 42,
            "lower_bound": false,
            "limit": 6,
            "comparison": "at_least"
        })
    );
    let kinds: Vec<&serde_json::Value> = value["rule_sets"][0]["warnings"]
        .as_array()
        .expect("a list of warnings")
        .iter()
        .map(|warning| &warning["kind"])
        .collect();
    assert_eq!(
        kinds,
        [
            "patterns_add_up",
            "uncounted_pattern",
            "flowing_pattern",
            "short_pattern"
        ]
    );
    assert_eq!(value["rule_sets"][0]["pattern_rule"], true);
    assert_eq!(value["rule_sets"][1]["pattern_rule"], false);
}

#[test]
fn refuses_a_rule_set_given_twice() {
    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![itu(), wcag(), itu()],
    )
    .expect_err("one entry per rule set");

    assert_eq!(
        error,
        ReportError::DuplicateRuleSet {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
}

#[test]
fn refuses_overlapping_stretches_of_one_kind() {
    let mut overlapping = itu();
    overlapping.transition_counts = vec![
        CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(2, 1),
            until: time(4, 1),
            count: 7,
            lower_bound: false,
        },
        CountStretch {
            kind: FailureKind::RedFlash,
            start: time(2, 1),
            until: time(4, 1),
            count: 3,
            lower_bound: false,
        },
        CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(1, 1),
            until: time(5, 2),
            count: 4,
            lower_bound: false,
        },
    ];

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![overlapping],
    )
    .expect_err("one count per kind at a time");

    assert_eq!(
        error,
        ReportError::OverlappingStretches {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
}

#[test]
fn refuses_two_count_limits_for_one_kind() {
    let mut contradictory = itu();
    contradictory.count_limits.push(CountLimit {
        kind: FailureKind::LuminanceFlash,
        limit: 3,
        effect: CountEffect::Fails,
    });

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![contradictory],
    )
    .expect_err("one limit per kind");

    assert_eq!(
        error,
        ReportError::DuplicateCountLimit {
            rule_set: "itu-r-bt1702-3".to_owned()
        }
    );
}

#[test]
fn refuses_a_file_name_that_holds_a_directory() {
    for name in ["/home/user/clip.mp4", "videos\\clip.mp4", "videos/clip.mp4"] {
        let mut file = input();
        file.name = name.to_owned();

        let error = Report::new(
            "0.1.0",
            file,
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![itu()],
        )
        .expect_err("a name without directories");

        assert_eq!(
            error,
            ReportError::NameHoldsDirectory {
                name: name.to_owned()
            }
        );
    }
}

#[test]
fn errors_say_what_is_wrong() {
    let error = ReportError::UnlistedInterpretation {
        rule_set: "itu-r-bt1702-3".to_owned(),
        interpretation: "red-flash-by-the-iso-definition".to_owned(),
    };

    assert_eq!(
        error.to_string(),
        "rule set itu-r-bt1702-3 relies on interpretation red-flash-by-the-iso-definition, which \
         it does not list"
    );
}

#[test]
fn a_number_is_finite() {
    assert!(seizurecheck_report::Number::new(f64::NAN).is_none());
    assert!(seizurecheck_report::Number::new(f64::INFINITY).is_none());
    assert_eq!(
        serde_json::to_string(&number(3.2)).expect("serialises"),
        "3.2"
    );
    assert_eq!(
        serde_json::to_string(&number(6.0)).expect("serialises"),
        "6"
    );
}

#[test]
fn never_calls_a_video_safe() {
    let mut passing = itu();
    passing.verdict = Verdict::Pass;
    passing.verdict_under_lenient_readings = Verdict::Pass;
    passing.failures.clear();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![passing, nhk(), iso()],
    )
    .expect("consistent");

    for text in [report.to_json(), seizurecheck_report::json_schema()] {
        let lower = text.to_lowercase();
        assert!(!lower.contains("safe"), "found the word safe in {text}");
    }
}

#[test]
fn lists_what_a_pass_does_not_cover_with_an_id_and_a_text() {
    assert_eq!(
        json_value(&example())["not_covered"],
        serde_json::json!([{
            "id": "moving-flashes",
            "text": "some flashes on an object that moves across the picture"
        }])
    );
}

#[test]
fn names_the_page_of_what_a_pass_does_not_cover() {
    assert_eq!(
        json_value(&example())["what_a_pass_does_not_cover"],
        "docs/what-a-pass-does-not-cover.md"
    );
    let page = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(seizurecheck_report::WHAT_A_PASS_DOES_NOT_COVER);
    assert!(page.is_file(), "{} is no file", page.display());
}

#[test]
fn states_whether_the_file_states_no_length_and_what_a_hole_leaves_out() {
    assert!(json_value(&example())["video"]["unstated_length"].is_null());
    for (missing_at_the_end, expected) in [
        (None, serde_json::Value::Null),
        (Some(2), serde_json::json!(2)),
    ] {
        let mut video = video();
        video.unstated_length = Some(UnstatedLength { missing_at_the_end });
        let entries = video.not_covered(false);
        let report = Report::new(
            "0.1.0",
            input(),
            video,
            default_viewing_condition(),
            entries,
            vec![itu()],
        )
        .expect("consistent");
        assert_eq!(
            json_value(&report)["video"]["unstated_length"],
            serde_json::json!({ "missing_at_the_end": expected })
        );
    }
}

#[test]
fn states_the_pictures_dropped_inside_the_video() {
    assert!(json_value(&example())["video"]["dropped_pictures"].is_null());
    let mut video = video();
    video.dropped_pictures = Some(dropped_pictures(3, 1));
    let entries = video.not_covered(false);
    let report = Report::new(
        "0.1.0",
        input(),
        video,
        default_viewing_condition(),
        entries,
        vec![itu()],
    )
    .expect("consistent");
    let dropped = &json_value(&report)["video"]["dropped_pictures"];
    assert_eq!(dropped["count"], 3);
    assert_eq!(dropped["places"], 1);
    assert_eq!(dropped["first"]["seconds"], 0.36);
    assert_eq!(dropped["last"], dropped["first"]);
}

#[test]
fn states_the_start_of_the_video_that_was_left_out() {
    assert!(json_value(&example())["video"]["start_left_out"].is_null());
    let given = |certain, length| {
        let mut video = video();
        video.start_left_out = Some(StartLeftOut { certain, length });
        let entries = video.not_covered(false);
        let report = Report::new(
            "0.1.0",
            input(),
            video,
            default_viewing_condition(),
            entries,
            vec![itu()],
        )
        .expect("consistent");
        json_value(&report)["video"]["start_left_out"].clone()
    };
    for certain in [true, false] {
        assert_eq!(
            given(certain, None),
            serde_json::json!({ "certain": certain, "length": null })
        );
    }
    let length = Time::new(11, NonZeroU64::new(25).expect("above 0"));
    assert_eq!(
        given(true, Some(length))["length"],
        serde_json::to_value(length).expect("a time")
    );
}

#[test]
fn states_the_slots_of_the_frame_rate_that_hold_no_frame() {
    assert!(json_value(&example())["video"]["empty_frame_slots"].is_null());
    let mut video = video();
    video.empty_frame_slots = Some(nine_empty_slots());
    let entries = video.not_covered(false);
    let report = Report::new(
        "0.1.0",
        input(),
        video,
        default_viewing_condition(),
        entries,
        vec![itu()],
    )
    .expect("consistent");
    assert_eq!(
        json_value(&report)["video"]["empty_frame_slots"],
        serde_json::json!({
            "count": 9,
            "frame_rate": {"frames_per_second": 25, "numerator": 25, "denominator": 1},
            "first": {
                "seconds": 0.36, "numerator": 36, "denominator": 100,
                "frame": null, "timecode": null, "pass": null
            },
            "last": {
                "seconds": 0.68, "numerator": 68, "denominator": 100,
                "frame": null, "timecode": null, "pass": null
            },
        })
    );
}

#[test]
fn lists_the_evidence_notes_of_each_rule_set() {
    assert_eq!(
        json_value(&example())["rule_sets"][1]["evidence_notes"],
        serde_json::json!([{
            "id": "red-distance-has-thin-evidence",
            "summary": "The distance of 0.2 on the CIE 1976 u'v' diagram rests on thin evidence.",
            "record": "docs/adr/0016-iso-red-flash-definition-for-broadcast-standards.md"
        }])
    );
}

#[test]
fn gives_the_window_of_a_rule_set_and_none_for_the_whole_frame() {
    let value = json_value(&example());

    assert_eq!(value["rule_sets"][1]["window"], serde_json::Value::Null);
    assert_eq!(
        value["rule_sets"][0]["window"],
        serde_json::json!({ "width": 341, "height": 256, "field_pixels": 87_296 })
    );
}

#[test]
fn gives_the_other_windows_of_a_rule_set_or_an_empty_list() {
    let mut stated = wcag();
    stated.other_windows = vec![WindowSize {
        width: NonZeroU32::new(369).expect("non-zero"),
        height: NonZeroU32::new(470).expect("non-zero"),
        field_pixels: NonZeroU64::new(173_343).expect("non-zero"),
    }];
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        not_covered(),
        vec![stated, nhk()],
    )
    .expect("the report is consistent");
    let value = json_value(&report);

    assert_eq!(
        value["rule_sets"][0]["other_windows"],
        serde_json::json!([{ "width": 369, "height": 470, "field_pixels": 173_343 }])
    );
    assert_eq!(
        value["rule_sets"][1]["other_windows"],
        serde_json::json!([])
    );
}

#[test]
fn names_the_photometric_model_of_each_verdict() {
    let value = json_value(&example());

    assert_eq!(
        value["rule_sets"][1]["photometric_model"],
        serde_json::json!({ "curve": "bt1886", "peak_cd_m2": 200, "stated_gamma": null })
    );
    assert_eq!(
        value["rule_sets"][2]["photometric_model"],
        serde_json::json!({ "curve": "pq", "peak_cd_m2": 10000, "stated_gamma": null })
    );
}

#[test]
fn says_when_a_measured_count_is_a_lower_bound() {
    let value = json_value(&example());
    let failures = &value["rule_sets"][1]["failures"];

    assert_eq!(failures[0]["measurements"][0]["lower_bound"], false);
    assert_eq!(failures[1]["measurements"][0]["lower_bound"], true);
}

#[test]
fn says_whether_the_count_stretches_cover_the_video_or_the_failures() {
    let value = json_value(&example());

    assert_eq!(
        value["rule_sets"][1]["transition_counts_scope"],
        "whole_video"
    );
    assert_eq!(
        value["rule_sets"][0]["transition_counts_scope"],
        "failures_only"
    );
}

#[test]
fn a_window_past_the_edge_of_the_frame_keeps_the_whole_window_as_its_region() {
    let placed = seizurecheck_report::Window {
        x: 0,
        y: 0,
        width: std::num::NonZeroU32::new(1920).expect("non-zero"),
        height: std::num::NonZeroU32::new(1080).expect("non-zero"),
    };
    let whole = seizurecheck_report::WindowSize {
        width: std::num::NonZeroU32::new(2000).expect("non-zero"),
        height: std::num::NonZeroU32::new(2000).expect("non-zero"),
        field_pixels: NonZeroU64::new(4_000_000).expect("non-zero"),
    };
    let area = seizurecheck_report::Area::part_of_window(
        1_000_001,
        placed,
        whole,
        number(0.25),
        seizurecheck_report::Comparison::MoreThan,
    );
    let mut rule_set = wcag();
    rule_set.failures[0].area = area;
    rule_set.window = Some(whole);
    let summary = rule_set.failures[0].in_brief_words();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![rule_set],
    )
    .expect("consistent");
    let area = &json_value(&report)["rule_sets"][0]["failures"][0]["area"];

    assert_eq!(area["region_pixels"], 4_000_000);
    assert_eq!(area["share"], 0.250_000_25);
    assert_eq!(area["region"]["width"], 1920);

    let html = report
        .to_html(&[support::still("wcag-2-2-sc-2-3-1", 0)])
        .expect("matching still");
    let basis = "of the 4,000,000 pixels in the full window";
    assert!(summary.contains(basis), "{summary}");
    assert!(html.contains(basis));
    assert!(html.contains("1920 x 1080 pixels inside the frame at column 0, row 0"));
}

#[test]
fn a_report_of_the_whole_file_has_no_time_range() {
    let value = json_value(&example());

    assert_eq!(value["schema_version"], "5.0");
    assert!(value["time_range"].is_null());
    assert_eq!(value["video"]["duration"]["seconds"], 10);
}

#[test]
fn a_time_in_a_loop_gives_its_pass_and_its_time_in_the_file() {
    let time =
        |numerator, denominator| Time::new(numerator, NonZeroU64::new(denominator).expect("not 0"));
    let pass = |at: Time, length| {
        let pass = at.in_a_loop_of(length).pass().expect("a pass");
        let in_the_file = serde_json::to_value(pass.in_the_file()).expect("JSON");
        (
            pass.number(),
            in_the_file["numerator"].as_u64().expect("a number"),
            in_the_file["denominator"].as_u64().expect("a number"),
        )
    };
    let length = time(90, 100);

    assert_eq!(pass(time(0, 100), length), (1, 0, 100));
    assert_eq!(pass(time(89, 100), length), (1, 89, 100));
    assert_eq!(pass(time(90, 100), length), (2, 0, 100));
    assert_eq!(pass(time(100, 100), length), (2, 10, 100));
    // Of other denominators: 7/3 s is two passes of 0.9 s and 8/15 s.
    let (number, numerator, denominator) = pass(time(7, 3), length);
    assert_eq!(number, 3);
    assert_eq!(numerator * 15, denominator * 8);
    assert!(time(1, 1).in_a_loop_of(time(0, 1)).pass().is_none());
}

/// The example, for the time range from 1 s to 7 s of a file whose length was not measured.
fn example_of_a_time_range() -> Result<Report, ReportError> {
    let mut video = video();
    video.duration = None;
    Report::new(
        "0.1.0",
        input(),
        video,
        default_viewing_condition(),
        vec![],
        vec![itu(), wcag(), nhk()],
    )
    .expect("the example report is consistent")
    .of_time_range(one_to_seven_seconds())
}

#[test]
fn a_report_of_a_time_range_says_which_range_and_what_was_read_around_it() {
    let value = json_value(&example_of_a_time_range().expect("every span is inside"));

    assert_eq!(
        value["time_range"],
        serde_json::json!({
            "from": {
                "seconds": 1, "numerator": 1, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
            "to": {
                "seconds": 7, "numerator": 7, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
            "margin_before": {
                "seconds": 1.066, "numerator": 1066, "denominator": 1000,
                "frame": null, "timecode": null, "pass": null
            },
            "margin_after": {
                "seconds": 0, "numerator": 0, "denominator": 1,
                "frame": null, "timecode": null, "pass": null
            },
        })
    );
    assert!(value["video"]["duration"].is_null());
}

#[test]
fn refuses_a_time_range_that_a_failure_reaches_outside() {
    let mut range = one_to_seven_seconds();
    range.from = time(2, 1);
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![],
        vec![itu()],
    )
    .expect("the example report is consistent");

    assert_eq!(
        report.of_time_range(range),
        Err(ReportError::OutsideTheTimeRange {
            rule_set: "itu-r-bt1702-3".to_owned()
        })
    );
}

/// Each result has nothing but one failure or one warning on one side of the range, so the refusal
/// can't come from another entry.
#[test]
fn refuses_a_time_range_that_a_failure_or_a_warning_alone_reaches_outside() {
    // A failure from 2.23 s to 3.5 s.
    let mut failure = itu();
    failure.failures.truncate(1);
    failure.transition_counts.clear();
    // A warning from 2.1 s to 2.5 s.
    let mut warning = itu_with_a_pattern_warning();
    warning.failures.clear();
    warning.transition_counts.clear();
    warning.verdict = Verdict::Pass;
    warning.verdict_under_lenient_readings = Verdict::Pass;

    for (rule_set, inside, starts_late, ends_early) in [
        (failure, (67, 105), (68, 210), (30, 104)),
        (warning, (63, 75), (64, 210), (30, 74)),
    ] {
        let report = Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            vec![],
            vec![rule_set],
        )
        .expect("a consistent report");
        let of_frames = |(from, to)| {
            let mut range = one_to_seven_seconds();
            range.from = time(from, 30);
            range.to = time(to, 30);
            report.clone().of_time_range(range)
        };

        assert!(of_frames(inside).is_ok());
        for outside in [starts_late, ends_early] {
            assert_eq!(
                of_frames(outside),
                Err(ReportError::OutsideTheTimeRange {
                    rule_set: "itu-r-bt1702-3".to_owned()
                }),
                "{outside:?}"
            );
        }
    }
}

#[test]
fn refuses_a_time_range_that_does_not_end_after_it_starts() {
    let mut range = one_to_seven_seconds();
    range.to = range.from;
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![],
        vec![],
    )
    .expect("an empty report is consistent");

    assert_eq!(
        report.of_time_range(range),
        Err(ReportError::EmptyTimeRange)
    );
}

fn nhk_report() -> Report {
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![nhk_failing()],
    )
    .expect("consistent")
}

#[test]
fn names_the_limit_each_failure_of_the_nhk_jba_guideline_breaks() {
    let value = json_value(&nhk_report());
    let limits: Vec<&serde_json::Value> = value["rule_sets"][0]["failures"]
        .as_array()
        .expect("a list of failures")
        .iter()
        .map(|failure| &failure["limit"])
        .collect();

    assert_eq!(
        limits,
        [
            &serde_json::json!({
                "type": "relaxed_strength",
                "change_cd_m2": 40,
                "comparison": "more_than",
                "darker_state_share": { "from_cd_m2": 160, "numerator": 1, "denominator": 4 }
            }),
            &serde_json::json!({ "type": "relaxed_flashes" }),
            &serde_json::json!({
                "type": "relaxed_duration",
                "first_transition": {
                    "seconds": 0.5, "numerator": 2, "denominator": 4,
                    "frame": null, "timecode": null, "pass": null
                },
                "last_transition": {
                    "seconds": 2.75, "numerator": 11, "denominator": 4,
                    "frame": null, "timecode": null, "pass": null
                }
            }),
            &serde_json::json!({ "type": "scene_changes" }),
        ]
    );
    assert_eq!(value["rule_sets"][0]["failures"][3]["kind"], "scene_change");
    assert_eq!(
        value["rule_sets"][0]["failures"][2]["measurements"][1],
        serde_json::json!({
            "quantity": "duration_seconds",
            "measured": 2.25,
            "lower_bound": false,
            "limit": 2,
            "comparison": "more_than"
        })
    );
}

#[test]
fn gives_the_count_above_which_the_relaxed_tier_applies() {
    let value = json_value(&nhk_report());

    assert_eq!(
        value["rule_sets"][0]["count_limits"],
        serde_json::json!([
            { "kind": "luminance_flash", "limit": 6, "effect": "relaxed_tier" },
            { "kind": "luminance_flash", "limit": 10, "effect": "fails" },
            { "kind": "red_flash", "limit": 6, "effect": "fails" },
            { "kind": "scene_change", "limit": 3, "effect": "fails" }
        ])
    );
}

#[test]
fn says_whether_the_clause_of_a_failure_is_a_recommendation() {
    let mut recommended = iso();
    recommended.verdict = Verdict::Fail;
    recommended.verdict_under_lenient_readings = Verdict::Fail;
    recommended.failures = itu_pattern().failures;
    recommended.failures[0].clause = "5.3".to_owned();
    recommended.failures[0].recommendation = true;
    recommended.pattern_rule = true;
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![itu(), recommended],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(
        value["rule_sets"][0]["failures"][0]["recommendation"],
        false
    );
    assert_eq!(value["rule_sets"][1]["failures"][0]["recommendation"], true);
}

#[test]
fn refuses_a_limit_that_does_not_fit_the_kind_of_failure() {
    let cases = [
        (FailureKind::RedFlash, Limit::RelaxedFlashes),
        (FailureKind::SceneChange, Limit::MovingFlashes),
        (FailureKind::LuminanceFlash, Limit::SceneChanges),
        (FailureKind::SceneChange, Limit::FlashLimit),
        (FailureKind::StationaryPattern, Limit::FlashLimit),
        (FailureKind::LuminanceFlash, Limit::PatternArea),
    ];
    for (kind, limit) in cases {
        let mut contradictory = itu();
        contradictory.failures[0].kind = kind;
        contradictory.failures[0].limit = limit.clone();
        contradictory.count_limits = support::limits(&[
            (FailureKind::LuminanceFlash, 6),
            (FailureKind::RedFlash, 6),
            (FailureKind::SceneChange, 3),
        ]);
        contradictory.pattern_rule = true;

        let error = Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![contradictory],
        )
        .expect_err("a limit names what it limits");

        assert_eq!(
            error,
            ReportError::LimitContradictsKind {
                rule_set: "itu-r-bt1702-3".to_owned(),
                kind,
            },
            "{kind:?} with {limit:?}"
        );
    }
}

#[test]
fn refuses_a_duration_limit_that_ends_before_it_starts() {
    let mut backwards = nhk_failing();
    backwards.failures[2].limit = Limit::RelaxedDuration {
        first_transition: time(11, 4),
        last_transition: time(2, 4),
    };

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![backwards],
    )
    .expect_err("a duration runs forwards");

    assert!(
        matches!(error, ReportError::EndBeforeStart { .. }),
        "{error:?}"
    );
}

#[test]
fn accepts_two_count_limits_for_one_kind_with_different_effects() {
    assert!(
        Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![nhk()],
        )
        .is_ok()
    );
}

#[test]
fn gives_what_the_pattern_check_found_in_a_failing_pattern() {
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        Vec::new(),
        vec![itu_pattern()],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(
        value["rule_sets"][0]["failures"][0]["pattern"],
        serde_json::json!({
            "onset": {
                "seconds": 0, "numerator": 0, "denominator": 30,
                "frame": null, "timecode": null, "pass": null
            },
            "shortest_period": {
                "pixels": 9.9375,
                "cycles_per_degree": 5.69,
                "cycles_per_degree_at_coarse_end": 17.071
            },
            "longest_period": {
                "pixels": 20,
                "cycles_per_degree": 2.827,
                "cycles_per_degree_at_coarse_end": 8.482
            },
            "even_pixels": 687_360
        })
    );
    assert_eq!(
        value["rule_sets"][0]["warnings"][1]["uncounted"],
        serde_json::json!({ "incoherent_pixels": 518_400, "checkerboard_pixels": 207_360 })
    );
    assert_eq!(
        value["rule_sets"][0]["warnings"][0]["uncounted"],
        serde_json::Value::Null
    );
}

#[test]
fn a_failure_for_luminance_flashes_says_how_many_of_its_transitions_are_balanced() {
    let value = json_value(&example());
    let failures = &value["rule_sets"][1]["failures"];

    assert_eq!(
        failures[0]["balanced_transitions"],
        serde_json::json!({ "transitions": 2_400_000, "balanced": 1_464_000, "share": 0.61 })
    );
    // With 61% balanced the failure names the interpretation, and it does not rest on it.
    assert_eq!(
        failures[0]["interpretations"],
        serde_json::json!(["motion-counts-as-flashing"])
    );
    assert_eq!(failures[0]["rests_on_interpretation"], false);
    // A red flash has none.
    assert_eq!(failures[1]["balanced_transitions"], serde_json::Value::Null);
    // With 2% balanced the numbers are there and the failure names nothing.
    let under_wcag = &value["rule_sets"][0]["failures"][0];
    assert_eq!(
        under_wcag["balanced_transitions"],
        serde_json::json!({ "transitions": 390_000, "balanced": 7_800, "share": 0.02 })
    );
    assert_eq!(under_wcag["interpretations"], serde_json::json!([]));
}

#[test]
fn no_more_transitions_are_balanced_than_there_are() {
    let ten = NonZeroU64::new(10).expect("non-zero");

    assert!(BalancedTransitions::new(ten, 0).is_some());
    assert!(BalancedTransitions::new(ten, 10).is_some());
    assert!(BalancedTransitions::new(ten, 11).is_none());
}

/// A screen stated as 22 inches seen from 864 mm, with the picture of a 16:9 video.
fn stated_by_its_diagonal() -> ViewingCondition {
    ViewingCondition::Stated {
        screen: "22in".to_owned(),
        screen_diagonal_mm: Number::new(558.8),
        screen_width_mm: Number::new(487.037).expect("a number"),
        screen_height_mm: Number::new(273.958).expect("a number"),
        distance: "864mm".to_owned(),
        viewing_distance_mm: 864.into(),
        farthest_viewing_distance_mm: None,
    }
}

/// The screen of 480 by 270 mm seen from 500 to 864 mm.
fn over_a_range() -> ViewingCondition {
    ViewingCondition::Stated {
        screen: "480x270mm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 480.into(),
        screen_height_mm: 270.into(),
        distance: "500mm..864mm".to_owned(),
        viewing_distance_mm: 500.into(),
        farthest_viewing_distance_mm: Some(864.into()),
    }
}

#[test]
fn refuses_stripe_periods_that_do_not_fit_the_viewing_condition() {
    /// Which of the two periods of a pattern failure give the figure where the coarse end of
    /// the band is taken.
    #[derive(Clone, Copy, Debug)]
    enum FarFigure {
        Both,
        ShortestOnly,
        LongestOnly,
        Neither,
    }
    use FarFigure::{Both, LongestOnly, Neither, ShortestOnly};
    let stated = || ViewingCondition::Stated {
        screen: "480x270mm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 480.into(),
        screen_height_mm: 270.into(),
        distance: "864mm".to_owned(),
        viewing_distance_mm: 864.into(),
        farthest_viewing_distance_mm: None,
    };
    let shown_at = || ViewingCondition::ShownAt {
        shown_width_css_px: NonZeroU32::new(300).expect("above 0"),
        shown_height_css_px: NonZeroU32::new(200).expect("above 0"),
        pattern_nearest_viewing_distance_css_px: 3240,
        pattern_farthest_viewing_distance_css_px: 9720,
    };
    let report = |viewing_condition, rule_sets| {
        Report::new(
            "0.1.0",
            input(),
            video(),
            viewing_condition,
            Vec::new(),
            rule_sets,
        )
        .map(|_| ())
    };
    let refused = |rule_set: &str| {
        Err(ReportError::StripePeriodContradictsViewingCondition {
            rule_set: rule_set.to_owned(),
        })
    };

    for (viewing_condition, far_figure, fits) in [
        // The default viewing condition has two distances, so each period gives both figures.
        (default_viewing_condition(), Both, true),
        (default_viewing_condition(), ShortestOnly, false),
        (default_viewing_condition(), LongestOnly, false),
        (default_viewing_condition(), Neither, false),
        // A screen stated by its width and height has one picture and one distance, so no
        // period gives a second figure.
        (stated(), Neither, true),
        (stated(), ShortestOnly, false),
        (stated(), LongestOnly, false),
        (stated(), Both, false),
        // A range of distances takes the coarse end from its farthest one.
        (over_a_range(), Both, true),
        (over_a_range(), ShortestOnly, false),
        (over_a_range(), LongestOnly, false),
        (over_a_range(), Neither, false),
        // A diagonal takes the coarse end from a second picture.
        (stated_by_its_diagonal(), Both, true),
        (stated_by_its_diagonal(), ShortestOnly, false),
        (stated_by_its_diagonal(), LongestOnly, false),
        (stated_by_its_diagonal(), Neither, false),
        // A size shown at keeps the default's two distances.
        (shown_at(), Both, true),
        (shown_at(), ShortestOnly, false),
        (shown_at(), LongestOnly, false),
        (shown_at(), Neither, false),
    ] {
        let mut result = itu_pattern();
        let found = result.failures[0]
            .pattern
            .as_mut()
            .expect("a pattern failure");
        if matches!(far_figure, LongestOnly | Neither) {
            found.shortest_period.cycles_per_degree_at_coarse_end = None;
        }
        if matches!(far_figure, ShortestOnly | Neither) {
            found.longest_period.cycles_per_degree_at_coarse_end = None;
        }
        let expected = if fits {
            Ok(())
        } else {
            refused("itu-r-bt1702-3")
        };
        assert_eq!(
            report(viewing_condition.clone(), vec![result]),
            expected,
            "{viewing_condition:?}, the far figure on: {far_figure:?}"
        );
    }

    // Every pattern failure of every rule set is read: here the second failure of the second
    // rule set lacks one figure.
    let mut second = itu_pattern();
    let mut later = second.failures[0].clone();
    later.start = time(90, 30);
    later.end = time(120, 30);
    later
        .pattern
        .as_mut()
        .expect("a pattern failure")
        .longest_period
        .cycles_per_degree_at_coarse_end = None;
    second.failures.push(later);
    assert_eq!(
        report(default_viewing_condition(), vec![wcag(), second]),
        refused("itu-r-bt1702-3")
    );
}

/// `pixels` of a frame of a thousand, against a limit of a quarter of it.
fn largest_area(kind: FailureKind, pixels: u32) -> LargestFlashArea {
    LargestFlashArea {
        kind,
        at: time(1, 1),
        area: Area::whole_frame(
            pixels,
            NonZeroU32::new(1_000).expect("a frame has pixels"),
            number(0.25),
            Comparison::MoreThan,
        ),
    }
}

#[test]
fn refuses_findings_that_do_not_fit_the_kind() {
    let mut red_without_evidence = itu();
    red_without_evidence.failures[1].red_transition = None;
    let mut luminance_with_red = itu();
    luminance_with_red.failures[0].red_transition = luminance_with_red.failures[1].red_transition;
    let mut negative = itu();
    negative.failures[1].red_transition = Some(seizurecheck_report::RedTransition::Measured {
        red_cd_m2: number(-1.0),
        other_cd_m2: number(0.0),
    });
    let mut red_with_balanced_transitions = itu();
    red_with_balanced_transitions.failures[1].balanced_transitions =
        red_with_balanced_transitions.failures[0].balanced_transitions;
    let mut flash_with_pattern = itu();
    flash_with_pattern.failures[0].pattern = itu_pattern().failures[0].pattern.clone();
    let mut pattern_without = itu_pattern();
    pattern_without.failures[0].pattern = None;
    let mut late_onset = itu_pattern();
    if let Some(found) = &mut late_onset.failures[0].pattern {
        found.onset = time(61, 30);
    }
    let mut too_even = itu_pattern();
    if let Some(found) = &mut too_even.failures[0].pattern {
        found.even_pixels = 916_481;
    }
    let mut uncounted_elsewhere = itu_pattern();
    uncounted_elsewhere.warnings[0].uncounted = uncounted_elsewhere.warnings[1].uncounted;
    let mut uncounted_missing = itu_pattern();
    uncounted_missing.warnings[1].uncounted = None;
    let mut too_many_uncounted = itu_pattern();
    if let Some(uncounted) = &mut too_many_uncounted.warnings[1].uncounted {
        uncounted.checkerboard_pixels = 622_081;
    }
    let with_largest = |areas| {
        let mut passing = itu();
        passing.verdict = Verdict::Pass;
        passing.verdict_under_lenient_readings = Verdict::Pass;
        passing.failures.clear();
        passing.largest_flash_areas = Some(areas);
        passing
    };
    let over_its_limit = with_largest(vec![largest_area(FailureKind::LuminanceFlash, 251)]);
    let twice = with_largest(vec![
        largest_area(FailureKind::RedFlash, 200),
        largest_area(FailureKind::RedFlash, 100),
    ]);
    let mut beside_a_failure = itu();
    beside_a_failure.largest_flash_areas = Some(vec![largest_area(FailureKind::RedFlash, 200)]);

    for (case, rule_set) in [
        (
            "balanced transitions on a red flash",
            red_with_balanced_transitions,
        ),
        ("a red flash without evidence", red_without_evidence),
        ("a luminance flash with red endpoints", luminance_with_red),
        ("a negative endpoint", negative),
        ("a flash with pattern findings", flash_with_pattern),
        ("a pattern without them", pattern_without),
        ("an onset after the start", late_onset),
        ("more even pixels than the area", too_even),
        ("uncounted pixels on another warning", uncounted_elsewhere),
        ("an uncounted pattern without them", uncounted_missing),
        ("more uncounted pixels than the area", too_many_uncounted),
        ("a largest flash area over its limit", over_its_limit),
        ("two largest flash areas of one kind", twice),
        ("a largest flash area beside a failure", beside_a_failure),
    ] {
        let error = Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![rule_set],
        )
        .expect_err(case);

        assert_eq!(
            error,
            ReportError::FindingsContradictKind {
                rule_set: "itu-r-bt1702-3".to_owned()
            },
            "{case}"
        );
    }
}

#[test]
fn refuses_a_solid_angle_that_does_not_fit_the_warning() {
    let angle = |steradians| SolidAngle {
        steradians: number(steradians),
        limit_steradians: number(0.006),
    };
    let mut angle_elsewhere = itu_pattern();
    angle_elsewhere.warnings[0].solid_angle = Some(angle(0.007));
    let mut angle_missing = itu_pattern();
    angle_missing.warnings[0].kind = WarningKind::LargeInView;
    let mut angle_over_the_area_limit = angle_missing.clone();
    angle_over_the_area_limit.warnings[0].solid_angle = Some(angle(0.007));
    let mut angle_too_small = angle_missing.clone();
    angle_too_small.warnings[0].area = largest_area(FailureKind::LuminanceFlash, 200).area;
    angle_too_small.warnings[0].solid_angle = Some(angle(0.006));

    for (case, rule_set) in [
        ("a solid angle on another warning", angle_elsewhere),
        ("a flash large in the view without one", angle_missing),
        ("a solid angle within its limit", angle_too_small),
        (
            "a flash large in the view over the area limit",
            angle_over_the_area_limit,
        ),
    ] {
        let error = Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![rule_set],
        )
        .expect_err(case);

        assert_eq!(
            error,
            ReportError::FindingsContradictKind {
                rule_set: "itu-r-bt1702-3".to_owned()
            },
            "{case}"
        );
    }
}

#[test]
fn each_interpretation_gives_the_reading_seizurecheck_applies() {
    let value = json_value(&example());

    let interpretation = &value["rule_sets"][1]["interpretations"][2];
    assert_eq!(interpretation["id"], "red-flash-by-the-iso-definition");
    assert_eq!(
        interpretation["applied_reading"],
        "ISO's red flash definition, within the limits of luminance flashes"
    );
}

#[test]
fn gives_the_counted_transitions_of_each_part_of_the_picture() {
    let value = json_value(&example());
    let rule_sets = value["rule_sets"].as_array().expect("rule sets");
    let of = |id: &str| {
        rule_sets
            .iter()
            .find(|rule_set| rule_set["id"] == id)
            .expect("the rule set")
    };

    let map = &of("itu-r-bt1702-3")["flash_map"];
    assert_eq!(map["cell_pixels"], 60);
    assert_eq!(map["columns"], 32);
    assert_eq!(map["rows"], 18);
    let luminance = map["luminance_transitions"].as_array().expect("counts");
    let red = map["red_transitions"].as_array().expect("counts");
    assert_eq!([luminance.len(), red.len()], [576, 576]);
    // Row 7, columns 11 and 12.
    assert_eq!([&luminance[235], &luminance[236]], [28_800, 28_800]);
    assert_eq!([&red[235], &red[236]], [0, 25_200]);
    assert!(of("wcag-2-2-sc-2-3-1")["flash_map"]["red_transitions"].is_null());
    assert!(of("nhk-jba-2020")["flash_map"].is_null());
}

#[test]
fn refuses_a_flash_map_that_does_not_fit_the_picture_or_holds_no_transition() {
    let map = || support::flash_map(8, true);
    let mut other_cells = map();
    other_cells.cell_pixels = NonZeroU32::new(64).expect("non-zero");
    let mut too_few = map();
    too_few.red_transitions.as_mut().expect("red").pop();
    let mut none = map();
    none.luminance_transitions = None;
    none.red_transitions = None;
    let mut zero = map();
    zero.red_transitions = Some(vec![0; 576]);

    for wrong in [other_cells, too_few, none, zero] {
        let mut rule_set = itu();
        rule_set.flash_map = Some(wrong);
        assert_eq!(
            refused(rule_set),
            ReportError::FlashMapDoesNotFit {
                rule_set: "itu-r-bt1702-3".to_owned(),
            }
        );
    }
}

#[test]
fn counts_each_interpretation_once_across_the_rule_sets() {
    let value = json_value(&sharing_an_interpretation());

    let listed = [0, 1].map(|rule_set| {
        value["rule_sets"][rule_set]["interpretations"]
            .as_array()
            .expect("a list")
            .len()
    });
    assert_eq!(listed, [2, 3]);
    assert_eq!(value["interpretation_count"], 4);
}
