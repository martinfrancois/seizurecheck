//! The page about automatic pipelines: its example, run as it stands on the page, and the fields
//! and exit codes the page names. Why the example is a Node program:
//! `docs/adr/0550-the-pipeline-example-is-a-node-program-that-reads-standard-output.md`.

mod support;

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

use serde_json::Value;
use support::{
    BLACK, GREY, Picture, WHITE, alternating, fixture, scratch, stderr, stdout, write_apng,
};

const NO_VIOLATIONS: &str = "no violations found under the selected rule sets";

fn repository_file(path: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    // A checkout on Windows can have CR LF at the line ends.
    fs::read_to_string(&file)
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
        .replace("\r\n", "\n")
}

fn page() -> String {
    repository_file("docs/automatic-pipeline.md")
}

/// The program in the page's one JavaScript block.
fn example() -> String {
    let page = page();
    let mut blocks = page.split("\n```js\n").skip(1);
    let block = blocks.next().expect("the page has the example");
    assert!(blocks.next().is_none(), "the page has a second example");
    block
        .split_once("```\n")
        .expect("the block of the example ends")
        .0
        .to_owned()
}

/// The example with `from` replaced by `to`, as a reader changes it for their service.
fn example_with(from: &str, to: &str) -> String {
    let example = example();
    assert_eq!(example.matches(from).count(), 1, "{from} in:\n{example}");
    example.replace(from, to)
}

/// The file of the Node that `mise.toml` pins. mise picks the version by the working directory, and
/// the tests run the example outside the repository.
fn node() -> String {
    let output = Command::new("node")
        .args(["--print", "process.execPath"])
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .expect("node starts; mise.toml has its version");
    assert!(output.status.success(), "{}", stderr(&output));
    stdout(&output).trim_end().to_owned()
}

/// Runs `program` in `directory` on `video` with the `seizurecheck` of this build on the PATH, and
/// gives what it prints. Only the outcome "pass" may end with code 0, so that
/// `node check-upload.mjs video.mp4 && publish` publishes nothing else.
fn run(program: &str, directory: &Path, video: &Path) -> Value {
    fs::write(directory.join("check-upload.mjs"), program).expect("the example is written");
    let seizurecheck = Path::new(env!("CARGO_BIN_EXE_seizurecheck"))
        .parent()
        .expect("the program is in a directory");
    let path = env::var_os("PATH").unwrap_or_default();
    let path =
        env::join_paths(std::iter::once(seizurecheck.to_owned()).chain(env::split_paths(&path)))
            .expect("the directories make a PATH");
    let output = Command::new(node())
        .arg("check-upload.mjs")
        .arg(video)
        .env("PATH", path)
        .current_dir(directory)
        .output()
        .expect("node starts");
    let printed = stdout(&output);
    let result: Value = serde_json::from_str(&printed)
        .unwrap_or_else(|error| panic!("{error} in {printed:?}: {}", stderr(&output)));
    assert_eq!(
        output.status.code(),
        Some(i32::from(result["outcome"] != "pass")),
        "{result}"
    );
    assert!(!printed.to_lowercase().contains("safe"), "{printed}");
    result
}

fn reasons(result: &Value) -> Vec<&str> {
    result["reasons"]
        .as_array()
        .expect("the reasons are a list")
        .iter()
        .map(|reason| reason.as_str().expect("a reason is text"))
        .collect()
}

fn write_passing_video(path: &Path) {
    let grey = Picture::filled(64, 36, GREY);
    write_apng(path, 20, [grey.clone(), grey].iter());
}

/// White over 19 of 64 columns, in three places in turn with a dark moment between, which passes
/// with the warning of a possible flash on a moving object. The picture then stays black until a
/// second after the last change, so that the loop's next pass adds none.
fn write_video_with_a_warning(path: &Path) {
    let frames: Vec<Picture> = (0..70_u32)
        .map(|frame| {
            let black = Picture::filled(64, 36, BLACK);
            if frame < 24 && (frame / 2).is_multiple_of(2) {
                black.with_rectangle((frame / 4 % 3 * 20, 0, 19, 36), WHITE)
            } else {
                black
            }
        })
        .collect();
    write_apng(path, 30, frames.iter());
}

fn assert_no_verdict(result: &Value, refused: bool, reason: &str) {
    assert_eq!(result["outcome"], "no verdict", "{result}");
    assert_eq!(result["refused"], refused, "{result}");
    assert!(
        reasons(result).iter().any(|given| given.contains(reason)),
        "no {reason:?} in {result}"
    );
    assert!(result.get("record").is_none(), "{result}");
}

#[test]
fn the_example_sorts_videos_into_four_outcomes() {
    let directory = scratch("the_example_sorts_videos_into_four_outcomes");
    let example = example();

    let video = directory.join("a pass.png");
    write_passing_video(&video);
    let passes = run(&example, &directory, &video);
    assert_eq!(passes["outcome"], "pass", "{passes}");
    assert_eq!(passes["message"], NO_VIOLATIONS);
    assert_eq!(reasons(&passes), [""; 0]);

    // The record holds what the report says of this file, this program and these options.
    let options: Vec<&str> = passes["record"]["options"]
        .as_array()
        .expect("the options are a list")
        .iter()
        .map(|option| option.as_str().expect("an option is text"))
        .collect();
    let mut arguments = options.clone();
    let path = video.to_str().expect("the path is Unicode");
    arguments.extend(["--json", "-", path]);
    let report = support::json(&support::seizurecheck(arguments));
    for (field, value) in [
        ("sha3_256", &report["input"]["sha3_256"]),
        ("tool_version", &report["tool_version"]),
        ("schema_version", &report["schema_version"]),
    ] {
        assert!(value.is_string(), "{field}: {report}");
        assert_eq!(&passes["record"][field], value);
    }
    assert_eq!(
        passes["record"]["viewing_condition"],
        report["viewing_condition"]
    );
    let recorded = passes["record"]["rule_sets"]
        .as_array()
        .expect("the rule sets are a list");
    let reported = report["rule_sets"]
        .as_array()
        .expect("the rule sets are a list");
    assert_eq!(recorded.len(), reported.len());
    for (recorded, reported) in recorded.iter().zip(reported) {
        for field in ["id", "analysis_version", "verdict"] {
            assert!(!recorded[field].is_null(), "{field}: {recorded}");
            assert_eq!(recorded[field], reported[field], "{field}");
        }
    }

    // A name that starts with a dash is a file and not an option.
    fs::copy(&video, directory.join("--version")).expect("the copy is made");
    let dashed = run(&example, &directory, Path::new("--version"));
    assert_eq!(dashed["outcome"], "pass", "{dashed}");

    let video = directory.join("a warning.png");
    write_video_with_a_warning(&video);
    let warned = run(&example, &directory, &video);
    assert_eq!(warned["outcome"], "pass that needs attention", "{warned}");
    assert_eq!(warned["message"], NO_VIOLATIONS);
    for rule_set in ["wcag-2-2-sc-2-3-1", "trace-2024"] {
        let warning = format!("{rule_set}: warning moving_flash at 0.");
        assert!(
            reasons(&warned)
                .iter()
                .any(|reason| reason.starts_with(&warning)),
            "no {warning:?} in {warned}"
        );
    }
    assert_eq!(
        warned["record"]["sha3_256"].as_str().map(str::len),
        Some(64)
    );

    let video = directory.join("a fail.png");
    let (black, white) = (
        Picture::filled(64, 36, BLACK),
        Picture::filled(64, 36, WHITE),
    );
    write_apng(&video, 20, alternating(&black, &white, 20).iter());
    let fails = run(&example, &directory, &video);
    assert_eq!(fails["outcome"], "fail", "{fails}");
    assert_eq!(
        reasons(&fails),
        ["fails wcag-2-2-sc-2-3-1", "fails trace-2024"]
    );
    assert!(fails.get("message").is_none(), "{fails}");

    // Reports of a pass, left by an earlier run where a program would look for this one's.
    let video = directory.join("damaged.mp4");
    fs::copy(fixture("damaged-truncated-in-last-frame.mp4"), &video).expect("the copy is made");
    for name in ["damaged.mp4.json", "report.json", "-"] {
        fs::write(directory.join(name), report.to_string()).expect("the old report is written");
    }
    let damaged = run(&example, &directory, &video);
    assert_no_verdict(&damaged, true, "damaged.mp4: the file is damaged");
}

#[test]
fn the_example_checks_every_rule_set_when_it_names_none() {
    let directory = scratch("the_example_checks_every_rule_set_when_it_names_none");
    let program = example_with(
        "RULE_SETS = ['wcag-2-2-sc-2-3-1', 'trace-2024']",
        "RULE_SETS = []",
    );
    let video = directory.join("video.png");
    write_passing_video(&video);
    let path = video.to_str().expect("the path is Unicode");
    let report = support::json(&support::seizurecheck(["--json", "-", path]));
    let ids = |rule_sets: &Value| -> Vec<Value> {
        let rule_sets = rule_sets.as_array().expect("the rule sets are a list");
        rule_sets.iter().map(|one| one["id"].clone()).collect()
    };

    let passes = run(&program, &directory, &video);
    assert_eq!(passes["outcome"], "pass", "{passes}");
    let checked = ids(&passes["record"]["rule_sets"]);
    assert!(checked.len() > 2, "{passes}");
    assert_eq!(checked, ids(&report["rule_sets"]));

    let nothing = program.replace("report.rule_sets.map(({ id }) => id)", "[]");
    assert_ne!(nothing, program);
    let nothing = run(&nothing, &directory, &video);
    assert_no_verdict(&nothing, false, "it covers");
}

#[test]
fn the_example_gives_no_verdict_when_the_check_did_not_finish() {
    let directory = scratch("the_example_gives_no_verdict_when_the_check_did_not_finish");
    let video = directory.join("video.png");
    write_passing_video(&video);

    let missing = run(&example(), &directory, &directory.join("missing.mp4"));
    assert_no_verdict(&missing, false, "missing.mp4");

    for (from, to, reason) in [
        (
            "spawnSync('seizurecheck'",
            "spawnSync('no-such-program'",
            "ENOENT",
        ),
        ("60 * 60 * 1000", "1", "ETIMEDOUT"),
        ("256 * 1024 * 1024", "100", "ENOBUFS"),
        // A report of a version whose fields the program was not written for.
        (
            "REPORT_VERSION = '5'",
            "REPORT_VERSION = '4'",
            "schema_version",
        ),
        // A report that says nothing of a rule set the service relies on.
        ("RULE_SETS.join(',')", "RULE_SETS[0]", "wcag-2-2-sc-2-3-1"),
        // A report that contradicts the exit code.
        ("(code === 0)", "(code === 1)", "exit code"),
    ] {
        let result = run(&example_with(from, to), &directory, &video);
        assert_no_verdict(&result, false, reason);
    }
}

#[test]
fn the_example_asks_for_attention_when_a_pass_left_something_out() {
    let directory = scratch("the_example_asks_for_attention_when_a_pass_left_something_out");
    let attention = |program: &str, video: &Path, expected: &[&str]| {
        let result = run(program, &directory, video);
        assert_eq!(result["outcome"], "pass that needs attention", "{result}");
        let given = reasons(&result);
        assert_eq!(given.len(), expected.len(), "{result}");
        for (given, expected) in given.iter().zip(expected) {
            assert!(given.starts_with(expected), "no {expected:?} in {result}");
        }
    };

    attention(
        &example(),
        &fixture("mpeg2-field-patch-missing-pts.ts"),
        &[
            "not covered: flashes-between-fields: flashes between the two fields of an \
             interlaced frame. The fields were not measured: ",
            "not covered: unstated-length: ",
        ],
    );
    attention(
        &example(),
        &fixture("cut-before-a-group-header.mkv"),
        &["not covered: start-left-out: the first 0:00.12 of the video, "],
    );
    attention(
        &example(),
        &fixture("hevc-joined-behind-the-end-of-the-edit.mp4"),
        &["not covered: dropped-pictures: 2 pictures that FFmpeg dropped "],
    );

    let passing = directory.join("a pass.png");
    write_passing_video(&passing);
    // The program does not know this identifier, as one that an update adds.
    let accepted = "'moving-flashes'";
    attention(
        &example_with(accepted, ""),
        &passing,
        &["not covered: moving-flashes: some flashes on an object that moves across the picture"],
    );
}

/// Whether the JSON report's schema has the field at `path`, such as `rule_sets[].warnings`.
fn is_in_the_schema(schema: &Value, path: &str) -> bool {
    /// The schemas `at` stands for: itself, what it refers to, and each alternative.
    fn meanings<'a>(schema: &'a Value, at: &'a Value, found: &mut Vec<&'a Value>) {
        found.push(at);
        if let Some(name) = at["$ref"].as_str() {
            let target = name.strip_prefix('#').expect("a reference in the schema");
            meanings(schema, schema.pointer(target).expect("it exists"), found);
        }
        for list in ["anyOf", "oneOf", "allOf"] {
            for alternative in at[list].as_array().into_iter().flatten() {
                meanings(schema, alternative, found);
            }
        }
    }
    let mut reached = vec![schema];
    for part in path.split('.') {
        let (name, item) = part
            .strip_suffix("[]")
            .map_or((part, false), |name| (name, true));
        let mut next = Vec::new();
        for at in reached {
            let mut found = Vec::new();
            meanings(schema, at, &mut found);
            next.extend(found.iter().filter_map(|at| at["properties"].get(name)));
        }
        if item {
            let lists = std::mem::take(&mut next);
            for at in lists {
                let mut found = Vec::new();
                meanings(schema, at, &mut found);
                next.extend(found.iter().filter_map(|at| at.get("items")));
            }
        }
        reached = next;
    }
    !reached.is_empty()
}

/// The code spans in the first cell of each table row under `heading`.
fn first_cells(page: &str, heading: &str) -> BTreeSet<String> {
    page.split_once(&format!("\n{heading}\n"))
        .unwrap_or_else(|| panic!("the page has no heading {heading}"))
        .1
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .flat_map(|row| {
            let cell = row.split('|').nth(1).expect("a row has a first cell");
            cell.split('`')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn every_field_the_page_names_is_in_the_report() {
    let page = page();
    let schema: Value = serde_json::from_str(&repository_file(
        "crates/seizurecheck-report/schema/report.schema.json",
    ))
    .expect("the schema is JSON");

    assert!(!is_in_the_schema(&schema, "rule_sets[].no_such_field"));
    for heading in ["### 2. The JSON report", "## What to store"] {
        let fields = first_cells(&page, heading);
        assert!(fields.len() > 3, "{heading}: {fields:?}");
        for field in fields {
            assert!(is_in_the_schema(&schema, &field), "{heading}: {field}");
        }
    }
}

#[test]
fn the_page_lists_the_exit_codes_of_the_readme() {
    let page = first_cells(&page(), "### 1. The exit code");
    let readme = repository_file("README.md");
    let readme: BTreeSet<String> = readme
        .split_once("\n### Exit codes\n")
        .expect("the README lists the exit codes")
        .1
        .lines()
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'))
        .skip(2)
        .filter_map(|row| Some(row.split('|').nth(1)?.trim().to_owned()))
        .collect();
    assert_eq!(page, readme);
}
