//! Keeps the README in step with the program: its option table and its rule set table name what
//! `seizurecheck --help` names, it holds the text of the two recordings `docs/demo/record.sh` made,
//! and the clips under `docs/demo` keep their verdicts. Why: `docs/agents/readme.md`.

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
fn first_column(page: &str, heading: &str) -> BTreeSet<String> {
    let section = page
        .split_once(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("the page has no heading {heading}"))
        .1;
    section
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .flat_map(|row| {
            let cell = row
                .split('|')
                .nth(1)
                .expect("a row has a first cell")
                .trim();
            cell.split(", ").map(|item| {
                let name = item.trim_matches('`');
                name.split_once(" <")
                    .map_or(name, |(flag, _)| flag)
                    .to_owned()
            })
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
        .flat_map(|line| {
            assert!(
                line.trim_start().starts_with('-'),
                "piped help wrapped at {line:?}"
            );
            line.split_whitespace()
                .take_while(|word| word.starts_with('-'))
        })
        .map(|word| word.trim_end_matches(',').to_owned())
        .collect();
    assert!(options.contains("--rule-set"), "{help}");

    assert_eq!(
        first_column(&repository_file("README.md"), "### Options"),
        options
    );
}

#[test]
fn the_rule_set_table_names_every_identifier_of_the_help_and_no_other() {
    let help = help();
    let identifiers: BTreeSet<String> = help
        .split_once("Rule sets, each checked unless --rule-set selects some:\n")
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

/// A pipeline acts on the code alone, so the four places that explain the codes list the same.
/// Why: `docs/adr/0521-a-refused-file-and-an-unfinished-run-have-exit-codes-of-their-own.md`.
#[test]
fn every_text_about_the_exit_codes_lists_the_same() {
    let help = help();
    let words: Vec<&str> = help
        .split_once("Exit codes: ")
        .expect("the help lists the exit codes")
        .1
        .split_once(". ")
        .expect("the list ends with a sentence")
        .0
        .split_whitespace()
        .collect();
    let codes: BTreeSet<String> = words
        .windows(2)
        .filter(|pair| pair[1] == "when")
        .map(|pair| pair[0].to_owned())
        .collect();

    assert_eq!(codes, ["0", "1", "2", "3"].map(str::to_owned).into());
    assert_eq!(
        first_column(&repository_file("README.md"), "### Exit codes"),
        codes
    );
    assert_eq!(
        first_column(
            &repository_file("docs/reading-the-output.md"),
            "## Exit codes"
        ),
        codes
    );

    // The README of the release archives says it in a paragraph: "Exit code 0: ... 1: ...".
    let archive = repository_file("release/README.txt");
    let paragraph = archive
        .split_once("Exit code ")
        .expect("the README of the archives explains the exit codes")
        .1
        .split_once("\n\n")
        .expect("the paragraph ends")
        .0;
    let listed: BTreeSet<String> = paragraph
        .split_whitespace()
        .filter_map(|word| word.strip_suffix(':'))
        .filter(|word| word.parse::<u8>().is_ok())
        .map(str::to_owned)
        .collect();
    assert_eq!(listed, codes);
}

#[test]
fn the_readme_holds_the_text_of_both_recordings() {
    let readme = repository_file("README.md");

    for name in ["pass", "fail"] {
        let text = repository_file(&format!("docs/demo/{name}.txt"));
        assert!(
            readme.contains(&format!("```text\n{text}```")),
            "the README's text of the {name} recording differs from docs/demo/{name}.txt; copy the \
             file into its block under <summary>Text of the recordings</summary>"
        );
    }
}

/// The first line of each block that comes right after a table, outside fenced code. A line that
/// starts with a superscript digit that table uses begins one of its footnotes, which is skipped
/// with the lines that continue it; a footnote that table does not use counts as loose text.
fn lines_after_tables(readme: &str) -> Vec<String> {
    const FOOTNOTE: [char; 9] = ['¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut found = Vec::new();
    let mut in_code = false;
    let mut table = String::new();
    let mut after_table = false;
    let mut in_footnotes = false;
    let mut in_table = false;
    for line in readme.lines() {
        if line.starts_with("```") {
            in_code = !in_code;
        }
        if in_code {
            after_table = false;
            in_table = false;
            continue;
        }
        let row = line.starts_with('|');
        if row {
            if !in_table {
                table.clear();
            }
            table.push_str(line);
            after_table = true;
        } else if line.trim().is_empty() {
            in_footnotes = false;
        } else if after_table {
            match line.chars().next().filter(|mark| FOOTNOTE.contains(mark)) {
                Some(mark) if table.contains(mark) => in_footnotes = true,
                None if in_footnotes => {}
                _ => {
                    found.push(line.to_owned());
                    after_table = false;
                }
            }
        }
        in_table = row;
    }
    found
}

/// Whether a line is a Markdown heading: one to six `#` and a space.
fn is_heading(line: &str) -> bool {
    let level = line.chars().take_while(|&c| c == '#').count();
    (1..=6).contains(&level) && line[level..].starts_with(' ')
}

#[test]
fn no_paragraph_follows_a_table_apart_from_its_footnotes() {
    let loose: Vec<String> = lines_after_tables(&repository_file("README.md"))
        .into_iter()
        .filter(|line| !is_heading(line))
        .collect();

    assert!(
        loose.is_empty(),
        "a table of the README is followed by text other than a heading or its footnotes; put \
         the text in a cell, in the lead-in above the table or on the linked page \
         (docs/agents/readme.md, Form before words): {loose:?}"
    );
}

#[test]
fn a_footnote_its_own_table_does_not_use_and_a_hashtag_count_as_loose_text() {
    let readme = "| Cell¹ |\n| --- |\n\n¹ First,\ncontinued<br>\n² Second\n\n| Cell |\n| --- |\n\n¹ Unused\n\n| Cell |\n| --- |\n#hashtag\n";
    let loose = lines_after_tables(readme);

    assert_eq!(loose, ["² Second", "¹ Unused", "#hashtag"]);
    assert!(!is_heading(&loose[2]));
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
        let expected: &[&str] = if ["wcag-2-2-sc-2-3-1", "trace-2024"].contains(&id.as_str()) {
            &["luminance_flash", "red_flash"]
        } else {
            &["luminance_flash"]
        };
        let expected: BTreeSet<String> = expected.iter().map(|kind| (*kind).to_owned()).collect();
        assert_eq!(kinds, expected, "{id}");
    }
}
