//! Presentation metadata is checked against final reported failures.

mod schema_check;
#[expect(dead_code, reason = "shared fixtures serve other report tests")]
mod support;

use seizurecheck_report::{
    FieldOrderOrigin, PresentationFailure, PresentationField, PresentationIntervalOrigin,
    PresentationModel, PresentationOrder, PresentationReport, Report, SourceSample,
};

fn report() -> Report {
    Report::new(
        "test",
        support::input(),
        support::video(),
        support::default_viewing_condition(),
        vec![],
        vec![support::wcag()],
    )
    .unwrap()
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
        failures: vec![PresentationFailure {
            rule_set: "wcag-2-3-1".to_owned(),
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
fn presentation_rejects_missing_duplicate_and_unknown_failure_identities() {
    assert!(report().with_presentation(presentation()).is_ok());
    let mut missing = presentation();
    missing.failures.clear();
    let mut duplicate = presentation();
    duplicate.failures.push(duplicate.failures[0].clone());
    let mut unknown_rule = presentation();
    unknown_rule.failures[0].rule_set = "unknown".to_owned();
    let mut unknown_failure = presentation();
    unknown_failure.failures[0].failure = 1;
    for invalid in [missing, duplicate, unknown_rule, unknown_failure] {
        assert!(report().with_presentation(invalid).is_err());
    }
}

#[test]
fn presentation_rejects_counts_indices_and_inconsistent_still_identity() {
    let mut beyond_sample = presentation();
    beyond_sample.failures[0].last.sample = 200;
    let mut beyond_picture = presentation();
    beyond_picture.failures[0].last.picture = 100;
    let mut wrong_field = presentation();
    wrong_field.failures[0].first.field = PresentationField::Top;
    let mut wrong_time = presentation();
    wrong_time.failures[0].still.time = support::time(0, 30);
    let mut wrong_picture = presentation();
    wrong_picture.failures[0].still.picture = 34;
    let mut wrong_count = presentation();
    wrong_count.source_pictures = 99;
    let mut wrong_focus = presentation();
    wrong_focus.failures[0].focus = Some(wrong_focus.failures[0].first.clone());
    for invalid in [
        beyond_sample,
        beyond_picture,
        wrong_field,
        wrong_time,
        wrong_picture,
        wrong_count,
        wrong_focus,
    ] {
        assert!(report().with_presentation(invalid).is_err());
    }
}

#[test]
fn presentation_compares_times_as_exact_fractions() {
    let mut metadata = presentation();
    metadata.failures[0].first.time = support::time(134, 60);
    metadata.failures[0].still.time = support::time(201, 90);
    assert!(report().with_presentation(metadata).is_ok());
}

#[test]
fn presentation_html_rejects_a_still_from_another_time() {
    let report = report().with_presentation(presentation()).unwrap();
    let mut still = support::still("wcag-2-3-1", 0);
    assert!(report.to_html(&[still.clone()]).is_err());
    still.time = support::time(67, 30);
    assert!(report.to_html(&[still]).is_ok());
}

#[test]
fn explicit_presentation_satisfies_the_schema_and_fixed_names_reject_typos() {
    let schema: serde_json::Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(
        &report()
            .with_presentation(presentation())
            .unwrap()
            .to_json(),
    )
    .unwrap();
    let mut errors = vec![];
    schema_check::check(&schema, &schema, &json, "", &mut errors);
    assert_eq!(errors, [] as [String; 0]);
    json["presentation"]["model"] = serde_json::json!("spatial-bob-repeet");
    schema_check::check(&schema, &schema, &json, "", &mut errors);
    assert_ne!(errors, [] as [String; 0]);
}

#[test]
fn presentation_rejects_two_times_for_one_sample() {
    let mut metadata = presentation();
    metadata.failures[0].last.sample = 67;
    metadata.failures[0].last.picture = 33;
    assert!(report().with_presentation(metadata).is_err());
}

#[test]
fn presentation_html_names_counts_and_duration_provenance() {
    let report = report().with_presentation(presentation()).unwrap();
    let mut still = support::still("wcag-2-3-1", 0);
    still.time = support::time(67, 30);
    let html = report.to_html(&[still]).unwrap();
    assert!(html.contains("100 source pictures; 200 presentation samples"));
    assert!(html.contains("Duration provenance: AVI stream header"));
}

#[test]
fn presentation_checks_sample_times_across_failures() {
    let mut rule = support::wcag();
    let mut later = rule.failures[0].clone();
    later.start = support::time(68, 30);
    rule.failures.push(later);
    let report = Report::new(
        "test",
        support::input(),
        support::video(),
        support::default_viewing_condition(),
        vec![],
        vec![rule],
    )
    .unwrap();
    let mut metadata = presentation();
    let mut later = metadata.failures[0].clone();
    later.failure = 1;
    later.first.time = support::time(68, 30);
    later.still.time = support::time(68, 30);
    metadata.failures.push(later);
    assert!(report.clone().with_presentation(metadata.clone()).is_err());
    metadata.failures[1].first.sample = 68;
    metadata.failures[1].first.picture = 34;
    metadata.failures[1].first.field = PresentationField::Top;
    metadata.failures[1].still = metadata.failures[1].first.clone();
    assert!(report.with_presentation(metadata).is_ok());
}
