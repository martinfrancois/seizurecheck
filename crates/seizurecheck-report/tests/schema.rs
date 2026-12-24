//! The published JSON Schema: it must match the report's types, and reports must be valid
//! against it.
//!
//! The check of a report against the schema is in `schema_check`, which the tests of the
//! command use too.

mod schema_check;
#[expect(
    dead_code,
    reason = "the shared fixtures also serve tests in other files"
)]
mod support;

use std::path::PathBuf;

use serde_json::Value;

use schema_check::check;
use seizurecheck_report::{Number, Report, ViewingCondition};
use support::{
    default_viewing_condition, input, iso, itu, itu_pattern, nhk, nhk_failing, video, wcag,
};

/// Set this variable to rewrite the checked-in schema from the types.
const WRITE_VARIABLE: &str = "SEIZURECHECK_WRITE_SCHEMA";

fn schema_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/report.schema.json")
}

#[test]
fn checked_in_schema_matches_the_types() {
    let generated = seizurecheck_report::json_schema();
    let path = schema_path();
    if std::env::var_os(WRITE_VARIABLE).is_some() {
        std::fs::write(&path, &generated).expect("the schema file is writable");
    }
    let checked_in = std::fs::read_to_string(&path).unwrap_or_default();

    assert!(
        checked_in == generated,
        "{} differs from the schema the types generate. If the change to the report is \
         intended, set the schema version as ADR 0060 and ADR 0329 say, then run \
         `{WRITE_VARIABLE}=1 cargo test -p seizurecheck-report --test schema` and commit the file.",
        path.display()
    );
}

#[test]
fn schema_version_in_the_schema_is_the_one_reports_carry() {
    let schema: serde_json::Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");

    assert_eq!(
        schema["properties"]["schema_version"]["const"],
        seizurecheck_report::SCHEMA_VERSION
    );
    assert_eq!(seizurecheck_report::SCHEMA_VERSION, "4.0");
}

/// Every schema of an object, with the path to it, wherever it stands in the report's schema.
fn object_schemas<'a>(schema: &'a Value, path: &str, found: &mut Vec<(String, &'a Value)>) {
    match schema {
        Value::Object(members) => {
            if members.contains_key("properties") {
                found.push((path.to_owned(), schema));
            }
            for (name, member) in members {
                object_schemas(member, &format!("{path}/{name}"), found);
            }
        }
        Value::Array(members) => {
            for (index, member) in members.iter().enumerate() {
                object_schemas(member, &format!("{path}/{index}"), found);
            }
        }
        _ => {}
    }
}

/// A script reads a field without asking first whether it is there. ADR 0631.
#[test]
fn every_field_is_always_in_the_report() {
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let mut objects = Vec::new();
    object_schemas(&schema, "", &mut objects);
    assert!(objects.len() > 20, "{}", objects.len());
    for (path, object) in objects {
        let named = object["properties"].as_object().expect("an object").keys();
        let required: Vec<&str> = object["required"]
            .as_array()
            .unwrap_or_else(|| panic!("{path}: requires no field"))
            .iter()
            .filter_map(Value::as_str)
            .collect();
        for field in named {
            assert!(required.contains(&field.as_str()), "{path}: {field}");
        }
    }
}

/// The values of an enumeration are spelled one way. An identifier, such as the one of a rule
/// set or an interpretation, is another kind of name and has hyphens. ADR 0631.
#[test]
fn every_value_of_an_enumeration_is_in_snake_case() {
    fn values<'a>(schema: &'a Value, found: &mut Vec<&'a str>) {
        match schema {
            Value::Object(members) => {
                for (name, member) in members {
                    match (name.as_str(), member) {
                        ("enum", Value::Array(names)) => {
                            found.extend(names.iter().filter_map(Value::as_str));
                        }
                        ("const", Value::String(value)) => found.push(value),
                        _ => values(member, found),
                    }
                }
            }
            Value::Array(members) => members.iter().for_each(|member| values(member, found)),
            _ => {}
        }
    }
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let mut found = Vec::new();
    values(&schema, &mut found);
    assert!(found.contains(&"spatial_bob_repeat"), "{found:?}");
    assert!(found.contains(&"mxf_edit_rate"), "{found:?}");
    let version = seizurecheck_report::SCHEMA_VERSION;
    for value in found.into_iter().filter(|value| *value != version) {
        assert!(
            value
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'),
            "{value}"
        );
    }
}

#[test]
fn reports_are_valid_against_the_schema() {
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let stated = ViewingCondition::Stated {
        screen: "121x68cm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 1210.into(),
        screen_height_mm: 680.into(),
        distance: "2.5m".to_owned(),
        viewing_distance_mm: 2500.into(),
        farthest_viewing_distance_mm: None,
    };
    // A diagonal of 55 inches on a 16:9 picture.
    let diagonal = ViewingCondition::Stated {
        screen: "55in".to_owned(),
        screen_diagonal_mm: Number::new(1397.0),
        screen_width_mm: Number::new(1217.592).expect("a number"),
        screen_height_mm: Number::new(684.895).expect("a number"),
        distance: "2.5m".to_owned(),
        viewing_distance_mm: 2500.into(),
        farthest_viewing_distance_mm: None,
    };
    let over_a_range = ViewingCondition::Stated {
        screen: "121x68cm".to_owned(),
        screen_diagonal_mm: None,
        screen_width_mm: 1210.into(),
        screen_height_mm: 680.into(),
        distance: "2.5m..4m".to_owned(),
        viewing_distance_mm: 2500.into(),
        farthest_viewing_distance_mm: Some(4000.into()),
    };
    let reports = [
        Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![wcag(), iso(), itu(), nhk()],
        ),
        Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![itu_pattern(), nhk_failing()],
        ),
        Report::new("0.1.0", input(), video(), stated, Vec::new(), vec![]),
        Report::new("0.1.0", input(), video(), diagonal, Vec::new(), vec![]),
        Report::new("0.1.0", input(), video(), over_a_range, Vec::new(), vec![]),
    ];

    for report in reports {
        let json: Value =
            serde_json::from_str(&report.expect("consistent").to_json()).expect("JSON");
        let mut errors = Vec::new();
        check(&schema, &schema, &json, "", &mut errors);
        assert!(errors.is_empty(), "{errors:#?}");
    }
}

#[test]
fn the_schema_check_finds_a_wrong_report() {
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let mut json: Value = serde_json::from_str(
        &Report::new(
            "0.1.0",
            input(),
            video(),
            default_viewing_condition(),
            Vec::new(),
            vec![itu()],
        )
        .expect("consistent")
        .to_json(),
    )
    .expect("JSON");
    json["schema_version"] = Value::from("0.9");
    json["rule_sets"][0]["verdict"] = Value::from("unknown");
    json["input"]["sha3_256"] = Value::from("ABC");
    json["video"]["width"] = Value::from(-1);
    json["rule_sets"][0]["failures"][0]["area"]["region"] = serde_json::json!({ "type": "circle" });
    json["viewing_condition"]
        .as_object_mut()
        .expect("an object")
        .remove("display_width_css_px");
    json["rule_sets"][0]["extra"] = Value::from(1);

    let mut errors = Vec::new();
    check(&schema, &schema, &json, "", &mut errors);

    assert_eq!(
        errors,
        [
            "/input/sha3_256: does not match the digest pattern",
            "/rule_sets/0/failures/0/area/region: matches 0 of the alternatives, not exactly 1",
            "/rule_sets/0/verdict: matches 0 of the alternatives, not exactly 1",
            "/rule_sets/0: has a key the schema does not name: extra",
            "/schema_version: is not the constant",
            "/video/width: is below the minimum",
            "/viewing_condition: matches 0 of the alternatives, not exactly 1",
        ]
    );
}

#[test]
fn display_focus_is_a_rectangle_or_null() {
    let schema: Value = serde_json::from_str(&seizurecheck_report::json_schema()).unwrap();
    let report = Report::new(
        "0.1.0",
        input(),
        video(),
        default_viewing_condition(),
        vec![],
        vec![itu()],
    )
    .unwrap();
    let mut json: Value = serde_json::from_str(&report.to_json()).unwrap();
    for focus in [
        Value::Null,
        serde_json::json!({"x":111,"y":41,"width":41,"height":41}),
    ] {
        json["rule_sets"][0]["failures"][0]["focus"] = focus;
        let mut errors = vec![];
        check(&schema, &schema, &json, "", &mut errors);
        assert!(errors.is_empty(), "{errors:?}");
    }
    json["rule_sets"][0]["failures"][0]
        .as_object_mut()
        .unwrap()
        .remove("focus");
    let mut errors = vec![];
    check(&schema, &schema, &json, "", &mut errors);
    assert_eq!(errors, ["/rule_sets/0/failures/0: lacks the key focus"]);
}
