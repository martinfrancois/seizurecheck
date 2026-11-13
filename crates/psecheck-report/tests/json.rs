//! The JSON report, tested through the crate's public interface.

#[expect(
    dead_code,
    reason = "the shared fixtures also serve tests in other files"
)]
mod support;

use psecheck_report::{
    CountLimit, CountStretch, FailureKind, Report, ReportError, RuleSetKind, Verdict,
    ViewingCondition, Warning, WarningKind,
};
use support::{default_viewing_condition, input, iso, itu, nhk, number, time, video, wcag};

fn example() -> Report {
    Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![itu(), wcag(), nhk()],
    )
    .expect("the example report is consistent")
}

fn json_value(report: &Report) -> serde_json::Value {
    serde_json::from_str(&report.to_json()).expect("the report is JSON")
}

#[test]
fn writes_the_documented_json_byte_for_byte() {
    let expected = include_str!("data/example-report.json");

    assert_eq!(example().to_json(), expected);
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
            "rule_sets",
            "schema_version",
            "tool_version",
            "video",
            "viewing_condition"
        ]
    );
}

#[test]
fn marks_the_iso_verdict_as_provisional() {
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![iso()],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(value["rule_sets"][0]["provisional"], true);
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
        vec![trace],
    )
    .expect("consistent");

    assert_eq!(json_value(&report)["rule_sets"][0]["kind"], "proposal");
}

#[test]
fn records_a_stated_viewing_condition() {
    let stated = ViewingCondition::Stated {
        screen_width_mm: 1210,
        screen_height_mm: 680,
        viewing_distance_mm: 2500,
    };
    let report = Report::new("0.1.0", input(), video(), stated, vec![itu()]).expect("consistent");

    assert_eq!(
        json_value(&report)["viewing_condition"],
        serde_json::json!({
            "source": "stated",
            "screen_width_mm": 1210,
            "screen_height_mm": 680,
            "viewing_distance_mm": 2500
        })
    );
}

#[test]
fn gives_the_count_limits_of_a_passing_rule_set() {
    let mut rule_set = itu();
    rule_set.verdict = Verdict::Pass;
    rule_set.failures.clear();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![rule_set],
    )
    .expect("consistent");

    assert_eq!(
        json_value(&report)["rule_sets"][0]["count_limits"],
        serde_json::json!([
            { "kind": "luminance_flash", "limit": 6 },
            { "kind": "red_flash", "limit": 6 }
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
        vec![rule_set],
    )
    .expect_err("end before start");

    assert_eq!(
        error,
        ReportError::EndBeforeStart {
            rule_set: "wcag-2-3-1".to_owned()
        }
    );
}

#[test]
fn refuses_a_warning_or_a_stretch_that_ends_before_it_starts() {
    let mut warning = nhk();
    warning.warnings[0].end = time(0, 1);
    let mut stretch = nhk();
    stretch.transition_counts[0].end = time(1, 1);

    for rule_set in [warning, stretch] {
        let error = Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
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
        vec![rule_set],
    );

    assert!(report.is_ok());
}

#[test]
fn refuses_a_failure_with_an_unlisted_interpretation() {
    let mut rule_set = itu();
    rule_set.interpretations.remove(1);

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![rule_set],
    )
    .expect_err("the interpretation must be listed");

    assert_eq!(
        error,
        ReportError::UnlistedInterpretation {
            rule_set: "itu-r-bt1702-3".to_owned(),
            interpretation: "saturated-red".to_owned()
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
        vec![rule_set],
    )
    .expect_err("an interpretation must be named");

    assert_eq!(
        error,
        ReportError::RestsOnNoInterpretation {
            rule_set: "wcag-2-3-1".to_owned()
        }
    );
}

#[test]
fn gives_each_rule_set_its_own_verdict_when_they_disagree() {
    let mut itu_passes = itu();
    itu_passes.verdict = Verdict::Pass;
    itu_passes.failures.clear();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![wcag(), itu_passes],
    )
    .expect("consistent");

    let value = json_value(&report);

    assert_eq!(value["rule_sets"][0]["id"], "wcag-2-3-1");
    assert_eq!(value["rule_sets"][0]["verdict"], "fail");
    assert_eq!(value["rule_sets"][1]["id"], "itu-r-bt1702-3");
    assert_eq!(value["rule_sets"][1]["verdict"], "pass");
}

#[test]
fn reports_extended_flashing_as_a_warning_beside_a_pass() {
    let mut rule_set = itu();
    rule_set.verdict = Verdict::Pass;
    rule_set.failures.clear();
    rule_set.warnings = vec![Warning {
        kind: WarningKind::ExtendedFlashing,
        clause: "Annex 1, Guideline 1".to_owned(),
        start: time(0, 1),
        end: time(6, 1),
        interpretations: vec![],
    }];
    rule_set.transition_counts = vec![CountStretch {
        kind: FailureKind::LuminanceFlash,
        start: time(1, 1),
        end: time(2, 1),
        count: 4,
    }];
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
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
            "start": { "seconds": 0, "numerator": 0, "denominator": 1 },
            "end": { "seconds": 6, "numerator": 6, "denominator": 1 },
            "interpretations": []
        }])
    );
    assert_eq!(
        value["rule_sets"][0]["transition_counts"],
        serde_json::json!([{
            "kind": "luminance_flash",
            "start": { "seconds": 1, "numerator": 1, "denominator": 1 },
            "end": { "seconds": 2, "numerator": 2, "denominator": 1 },
            "count": 4
        }])
    );
}

#[test]
fn refuses_a_rule_set_given_twice() {
    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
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
            end: time(4, 1),
            count: 7,
        },
        CountStretch {
            kind: FailureKind::RedFlash,
            start: time(2, 1),
            end: time(4, 1),
            count: 3,
        },
        CountStretch {
            kind: FailureKind::LuminanceFlash,
            start: time(1, 1),
            end: time(5, 2),
            count: 4,
        },
    ];

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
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
    });

    let error = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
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
        interpretation: "saturated-red".to_owned(),
    };

    assert_eq!(
        error.to_string(),
        "rule set itu-r-bt1702-3 relies on interpretation saturated-red, which it does not list"
    );
}

#[test]
fn a_number_is_finite() {
    assert!(psecheck_report::Number::new(f64::NAN).is_none());
    assert!(psecheck_report::Number::new(f64::INFINITY).is_none());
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
    passing.failures.clear();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![passing, nhk(), iso()],
    )
    .expect("consistent");

    for text in [report.to_json(), psecheck_report::json_schema()] {
        let lower = text.to_lowercase();
        assert!(!lower.contains("safe"), "found the word safe in {text}");
    }
}
