//! Keeps the README in step with the program: its option table and its rule set table name what
//! `seizurecheck --help` names, it holds the text of the demo that `docs/demo/record.sh`
//! recorded, and the clips under `docs/demo` keep their verdicts. Why: `docs/agents/readme.md`.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::{json, seizurecheck, seizurecheck_as_given, stdout};

fn repository_file(path: &str) -> String {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    fs::read_to_string(&file).unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

fn help() -> String {
    let output = seizurecheck_as_given(["--help"]);
    assert_eq!(output.status.code(), Some(0));
    stdout(&output)
}

/// The first cell of each row of the table under `heading`, without its backticks and without a
/// placeholder such as `<ID>`.
fn first_column(readme: &str, heading: &str) -> BTreeSet<String> {
    let section = readme
        .split_once(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("the README has no heading {heading}"))
        .1;
    section
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .map(|row| {
            let cell = row
                .split('|')
                .nth(1)
                .expect("a row has a first cell")
                .trim();
            let cell = cell.trim_matches('`');
            cell.split_once(" <")
                .map_or(cell, |(name, _)| name)
                .to_owned()
        })
        .collect()
}

#[test]
fn the_option_table_names_every_option_of_the_help_and_no_other() {
    let help = help();
    let options: BTreeSet<String> = help
        .split_once("Options:\n")
        .expect("the help lists its options")
        .1
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.trim_start().strip_prefix("--"))
        .map(|rest| format!("--{}", rest.split([' ', '<']).next().unwrap_or_default()))
        .collect();
    assert!(options.contains("--standard"), "{help}");

    assert_eq!(
        first_column(&repository_file("README.md"), "### Options"),
        options
    );
}

#[test]
fn the_rule_set_table_names_every_identifier_of_the_help_and_no_other() {
    let help = help();
    let identifiers: BTreeSet<String> = help
        .split_once("Rule sets, each checked unless --standard selects some:\n")
        .expect("the help lists the rule sets")
        .1
        .lines()
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.split_whitespace().next())
        .map(str::to_owned)
        .collect();
    assert!(!identifiers.is_empty(), "{help}");

    assert_eq!(
        first_column(&repository_file("README.md"), "### Rule sets"),
        identifiers
    );
}

#[test]
fn the_readme_holds_the_text_of_the_recorded_demo() {
    let demo = repository_file("docs/demo/demo.txt");
    let readme = repository_file("README.md");

    assert!(
        readme.contains(&format!("```text\n{demo}```")),
        "the README's text of the recording differs from docs/demo/demo.txt; copy the file into \
         the block under <summary>Text of the recording</summary>"
    );
}

/// The kinds of failure in each rule set of a report, by rule set identifier.
fn failure_kinds(report: &Value) -> Vec<(String, BTreeSet<String>)> {
    let text = |value: &Value| value.as_str().expect("a string").to_owned();
    report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .map(|rule_set| {
            let kinds = rule_set["failures"]
                .as_array()
                .expect("a list of failures")
                .iter()
                .map(|failure| text(&failure["kind"]))
                .collect();
            (text(&rule_set["id"]), kinds)
        })
        .collect()
}

/// Get started checks `docs/demo/intro.mp4`, which passes every rule set. `teaser.mp4` fails each
/// one with luminance flashes, from its left half, and WCAG and the Trace Center proposal also
/// with red flashes, from its red square, as the animated PNG it was encoded from does. A change
/// in decoding that changed either would make the README wrong.
#[test]
fn the_demo_clips_keep_their_verdicts() {
    let clip = |name: &str| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/demo")
            .join(name)
    };
    let intro = seizurecheck([clip("intro.mp4")]);
    let teaser = seizurecheck([&clip("teaser.mp4"), Path::new("--json"), Path::new("-")]);

    assert_eq!(intro.status.code(), Some(0), "{}", stdout(&intro));
    assert_eq!(teaser.status.code(), Some(1));
    let rule_sets = failure_kinds(&json(&teaser));
    assert_eq!(rule_sets.len(), 6, "{rule_sets:?}");
    for (id, kinds) in rule_sets {
        let expected: &[&str] = if ["wcag-2-3-1", "trace-2024"].contains(&id.as_str()) {
            &["luminance_flash", "red_flash"]
        } else {
            &["luminance_flash"]
        };
        let expected: BTreeSet<String> = expected.iter().map(|kind| (*kind).to_owned()).collect();
        assert_eq!(kinds, expected, "{id}");
    }
}
