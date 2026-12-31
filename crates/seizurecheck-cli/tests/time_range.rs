//! Runs the built `seizurecheck` binary with `--from` and `--to` and checks that a time range
//! reports the failures in it, says in every output that it covers the range only, and gives no
//! verdict for a range the file does not have.
//!
//! The core's own tests show at several frame rates that a range gets exactly what the frames it
//! read get as a video of their own. These show that the options reach the core and the reports.

#[path = "../../seizurecheck-report/tests/schema_check/mod.rs"]
mod schema_check;
mod support;

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::Value;

use support::{
    BLACK, GREY, Picture, WHITE, alternating, assert_refused, fixture, json, labelled_values,
    row_of, rule_set, scratch, seizurecheck, stderr, stdout, write_apng,
};

/// Frames per second of the test video.
const FRAME_RATE: usize = 20;

/// Grey for 3 s, then the whole frame switches between black and white on every frame for 1 s,
/// then grey for 2 s: a failure under every rule set from 3 s to 4 s. The image is analysed as a
/// loop, so the flashing comes again from 9 s to 10 s
/// (`docs/adr/0078-animated-images-are-analysed-as-loops.md`).
fn video(directory: &Path) -> PathBuf {
    let path = directory.join("burst.apng");
    let grey = Picture::filled(64, 36, GREY);
    let frames: Vec<Picture> = std::iter::repeat_n(grey.clone(), 3 * FRAME_RATE)
        .chain(alternating(
            &Picture::filled(64, 36, BLACK),
            &Picture::filled(64, 36, WHITE),
            FRAME_RATE,
        ))
        .chain(std::iter::repeat_n(grey, 2 * FRAME_RATE))
        .collect();
    write_apng(
        &path,
        u16::try_from(FRAME_RATE).expect("small"),
        frames.iter(),
    );
    path
}

fn json_of(video: &Path, options: &[&str]) -> (Option<i32>, Value) {
    let mut arguments: Vec<&OsStr> = options.iter().map(OsStr::new).collect();
    arguments.extend([OsStr::new("--json"), OsStr::new("-"), video.as_os_str()]);
    let output = seizurecheck(arguments);
    assert_eq!(stderr(&output), "");
    (output.status.code(), json(&output))
}

fn schema_errors(report: &Value) -> Vec<String> {
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let mut errors = Vec::new();
    schema_check::check(&schema, &schema, report, "", &mut errors);
    errors
}

/// The failures of each rule set that start by `seconds`.
fn failures_by(report: &Value, seconds: f64) -> Vec<(String, Vec<Value>)> {
    report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .map(|entry| {
            let failures = entry["failures"]
                .as_array()
                .expect("a list of failures")
                .iter()
                .filter(|failure| failure["start"]["seconds"].as_f64() <= Some(seconds))
                .cloned()
                .collect();
            (
                entry["id"].as_str().expect("an identifier").to_owned(),
                failures,
            )
        })
        .collect()
}

/// Makes every `pass` in `value` null.
fn without_passes(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                if name == "pass" {
                    *value = Value::Null;
                } else {
                    without_passes(value);
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(without_passes),
        _ => {}
    }
}

#[test]
fn a_time_range_around_a_failure_reports_it_as_the_whole_file_does() {
    let directory = scratch("a_time_range_around_a_failure_reports_it_as_the_whole_file_does");
    let video = video(&directory);

    let (whole_code, whole) = json_of(&video, &[]);
    let (code, range) = json_of(&video, &["--from", "2", "--to", "0:05"]);

    assert_eq!(whole_code, Some(1));
    assert_eq!(code, Some(1));
    // Reading stopped before the first pass of the loop ended, so its times say no pass.
    let mut in_the_whole = failures_by(&whole, 5.0);
    for failure in in_the_whole.iter_mut().flat_map(|(_, failures)| failures) {
        without_passes(failure);
    }
    assert_eq!(failures_by(&range, 5.0), in_the_whole);
    assert_eq!(failures_by(&range, 5.0), failures_by(&range, f64::MAX));
    assert_eq!(schema_errors(&range), Vec::<String>::new());
    assert_eq!(whole["time_range"], Value::Null);
    assert_eq!(range["time_range"]["from"]["seconds"], 2);
    assert_eq!(range["time_range"]["to"]["seconds"], 5);
    // ISO 9241-391 looks back furthest: the 5 s span of its warning for extended flashing, two
    // counting windows, its lookback and its merge interval, about 7.081 s. That reaches back past
    // the start of the file, so reading starts at 0 s. The synchrony gate of the Trace Center
    // proposal reads 20 ms on.
    assert_eq!(range["time_range"]["margin_before"]["seconds"], 2);
    assert_eq!(range["time_range"]["margin_after"]["seconds"], 0.02);
    // Decoding stopped after the margin, so the file's length was not measured.
    assert_eq!(range["video"]["duration"], Value::Null);
}

#[test]
fn a_failure_that_starts_before_the_range_is_reported_from_where_the_range_starts() {
    let directory = scratch("a_failure_that_starts_before_the_range_is_reported_from_where");
    let video = video(&directory);

    let (code, range) = json_of(
        &video,
        &[
            "--rule-set",
            "itu-r-bt1702-3",
            "--from",
            "3.5",
            "--to",
            "4.5",
        ],
    );

    assert_eq!(code, Some(1));
    let failures = rule_set(&range, "itu-r-bt1702-3")["failures"]
        .as_array()
        .expect("a list of failures");
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0]["start"]["seconds"], 3.5);
}

#[test]
fn a_scene_change_failure_that_starts_before_the_range_keeps_the_area_of_its_scene_changes() {
    let directory = scratch("a_scene_change_failure_that_starts_before_the_range_keeps");
    let video = video(&directory);
    let json = directory.join("report.json");
    let html = directory.join("report.html");

    // NHK/JBA fails the scene changes of the flashing from 0:03.15 to 0:04.80, and the frames
    // from 0:04.70 on are grey: the range holds the end of the failure and none of its scene
    // changes.
    let output = seizurecheck([
        OsStr::new("--rule-set"),
        OsStr::new("nhk-jba-2020"),
        OsStr::new("--from"),
        OsStr::new("4.7"),
        OsStr::new("--to"),
        OsStr::new("8"),
        OsStr::new("--json"),
        json.as_os_str(),
        OsStr::new("--html"),
        html.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let report: Value =
        serde_json::from_str(&std::fs::read_to_string(&json).expect("the JSON report is written"))
            .expect("the report is JSON");
    let failures = rule_set(&report, "nhk-jba-2020")["failures"]
        .as_array()
        .expect("a list of failures");
    let [failure] = failures.as_slice() else {
        panic!("one failure: {failures:?}");
    };
    assert_eq!(failure["kind"], "scene_change");
    assert_eq!(failure["start"]["seconds"], 4.7);
    assert_eq!(failure["area"]["share"], 1);
    let largest = "Largest scene change: 100% of the frame";
    let page = std::fs::read_to_string(&html).expect("the HTML report is written");
    assert!(page.contains(largest), "{page}");
    let (span, words) = row_of(&stdout(&output), "NHK/JBA 2020", "scene changes");
    assert_eq!(span, "0:04.70–0:04.80");
    assert!(
        words.contains(", largest scene change 100% of the frame (80% or more makes one)"),
        "{words}"
    );
}

#[test]
fn a_time_range_before_the_flashing_passes_and_says_it_covers_the_range_only() {
    let directory = scratch("a_time_range_before_the_flashing_passes_and_says_first");
    let video = video(&directory);

    let output = seizurecheck([OsStr::new("--to"), OsStr::new("2.5"), video.as_os_str()]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let summary = stdout(&output);
    let mut lines = summary.lines();
    assert!(
        lines
            .next()
            .is_some_and(|line| line.starts_with("✔ Passes 6 of 6 rule sets  ")),
        "{summary}"
    );
    // The range comes right after the answer, before the rule sets.
    assert!(
        lines
            .next()
            .is_some_and(|line| line.starts_with("Checked      0:00.00–0:02.50 only")),
        "{summary}"
    );
    assert_eq!(
        labelled_values(&summary, "Checked"),
        [
            "0:00.00–0:02.50 only, read from 0:00.00; the verdicts say nothing about the rest of \
          the file, and a check of the whole file can differ in this range"
        ],
        "{summary}"
    );
}

#[test]
fn a_time_range_after_the_flashing_passes() {
    let directory = scratch("a_time_range_after_the_flashing_passes");
    let video = video(&directory);

    // The scene changes of NHK/JBA fail up to 0:04.80.
    let (code, range) = json_of(&video, &["--from", "4.85", "--to", "8"]);

    assert_eq!(code, Some(0));
    assert_eq!(schema_errors(&range), Vec::<String>::new());
}

#[test]
fn a_time_range_that_ends_on_the_frame_before_the_flashing_passes() {
    let directory = scratch("a_time_range_that_ends_on_the_frame_before_the_flashing_passes");
    let video = video(&directory);

    let (_, whole) = json_of(&video, &[]);
    // The first failing frame, in hundredths of a second: frames start every 5.
    let first = failures_by(&whole, 5.0)
        .iter()
        .flat_map(|(_, failures)| failures)
        .map(|failure| {
            let start = &failure["start"];
            start["numerator"].as_u64().expect("a numerator") * 100
                / start["denominator"].as_u64().expect("a denominator")
        })
        .min()
        .expect("the flashing fails");
    let time = |hundredths: u64| format!("{}.{:02}", hundredths / 100, hundredths % 100);

    let (before, _) = json_of(&video, &["--from", "2", "--to", &time(first - 5)]);
    let (on, _) = json_of(&video, &["--from", "2", "--to", &time(first)]);

    assert_eq!(before, Some(0), "the frame before {}", time(first));
    assert_eq!(on, Some(1));
}

#[test]
fn a_time_range_that_ends_where_the_file_ends_gets_a_verdict() {
    let directory = scratch("a_time_range_that_ends_where_the_file_ends_gets_a_verdict");
    let video = video(&directory);

    let (code, range) = json_of(&video, &["--from", "4.7", "--to", "11"]);

    // The loop flashes again from 9 s.
    assert_eq!(code, Some(1));
    assert_eq!(range["time_range"]["to"]["seconds"], 11);
}

#[test]
fn a_time_range_that_ends_after_the_file_checks_to_the_end() {
    let directory = scratch("a_time_range_that_ends_after_the_file_checks_to_the_end");
    let video = video(&directory);

    let (to_end_code, to_end) = json_of(&video, &["--from", "4.7"]);
    let (code, range) = json_of(&video, &["--from", "4.7", "--to", "20"]);

    // The loop flashes again from 9 s, so the range to the end fails.
    assert_eq!(code, Some(1));
    assert_eq!(code, to_end_code);
    assert_eq!(range["time_range"]["to"], to_end["time_range"]["to"]);
    // The loop ends 5 s after the 6 s of the file.
    assert_eq!(range["time_range"]["to"]["seconds"], 11);
    assert_eq!(
        failures_by(&range, f64::MAX),
        failures_by(&to_end, f64::MAX)
    );

    let html = directory.join("report.html");
    let output = seizurecheck([
        OsStr::new("--from"),
        OsStr::new("4.7"),
        OsStr::new("--to"),
        OsStr::new("20"),
        OsStr::new("--html"),
        html.as_os_str(),
        video.as_os_str(),
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    assert!(
        labelled_values(&summary, "Checked")
            .join(" ")
            .contains("0:04.70–0:11.00 only, where the loop ends"),
        "{summary}"
    );
    assert!(
        labelled_values(&summary, "Video")
            .join(" ")
            .contains("0:06.00 long, analysed as a loop over 0:11.00, "),
        "{summary}"
    );
    let page = std::fs::read_to_string(&html).expect("the HTML report is written");
    assert!(
        page.contains("the file is 0:06.00 long, analysed as a loop to 0:11.00"),
        "{page}"
    );
}

#[test]
fn a_time_range_without_an_end_runs_to_the_end_of_the_file() {
    let directory = scratch("a_time_range_without_an_end_runs_to_the_end_of_the_file");
    let video = video(&directory);

    let (code, range) = json_of(&video, &["--from", "4.7"]);

    // The loop flashes again from 9 s.
    assert_eq!(code, Some(1));
    assert_eq!(schema_errors(&range), Vec::<String>::new());
    assert_eq!(range["time_range"]["to"]["seconds"], 11);
    assert_eq!(range["video"]["loop_duration"]["seconds"], 11);
    assert_eq!(range["video"]["duration"]["seconds"], 6);
}

#[test]
fn the_html_report_of_a_time_range_says_so() {
    let directory = scratch("the_html_report_of_a_time_range_says_so");
    let video = video(&directory);
    let html = directory.join("report.html");

    let output = seizurecheck([
        OsStr::new("--from"),
        OsStr::new("9"),
        OsStr::new("--to"),
        OsStr::new("11"),
        OsStr::new("--html"),
        html.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let page = std::fs::read_to_string(&html).expect("the report is written");
    // The default selection includes WCAG, whose luminance turning points need
    // context from the beginning of the input.
    assert!(
        page.contains(
            "Only part of the file was checked: from 0:09.00 to 0:11.00, where the loop ends. \
             seizurecheck read from 0:00.00, so that the flashes and patterns just before the \
             range count."
        ),
        "{page}"
    );
}

/// The run could not finish: the range does not fit the file, which says nothing about the file.
/// It says why and writes no report.
fn assert_range_not_checked(directory: &Path, video: &Path, options: &[&str], reason: &str) {
    let report = directory.join("report.json");
    let mut arguments: Vec<&OsStr> = options.iter().map(OsStr::new).collect();
    arguments.extend([OsStr::new("--json"), report.as_os_str(), video.as_os_str()]);

    let output = seizurecheck(arguments);

    assert_eq!(output.status.code(), Some(3), "{options:?}");
    assert_eq!(stdout(&output), "", "{options:?}");
    assert!(
        stderr(&output).contains(reason),
        "{options:?}: {}",
        stderr(&output)
    );
    assert!(!report.exists(), "{options:?}");
}

#[test]
fn a_time_range_the_file_does_not_have_gets_no_verdict() {
    let directory = scratch("a_time_range_the_file_does_not_have_gets_no_verdict");
    let video = video(&directory);
    let (_, whole) = json_of(&video, &[]);
    let end = whole["video"]["loop_duration"]["seconds"]
        .as_f64()
        .expect("the length of the loop the image is analysed as");
    let after = format!("{}", end + 1.0);

    assert_range_not_checked(
        &directory,
        &video,
        &["--from", &after],
        "the time range starts at",
    );
    assert_range_not_checked(
        &directory,
        &video,
        &["--from", &format!("{end}")],
        "the time range starts at",
    );
    // Frames start at 1.00 s and 1.05 s, so none starts in between.
    assert_range_not_checked(
        &directory,
        &video,
        &["--from", "1.01", "--to", "1.04"],
        "no frame of the video starts inside the time range",
    );
    // --from and --to both past the end of the file gives no verdict.
    assert_range_not_checked(
        &directory,
        &video,
        &["--from", &after, "--to", &format!("{}", end + 2.0)],
        "the time range starts at",
    );
}

#[test]
fn an_empty_reversed_or_unreadable_time_range_is_refused() {
    let directory = scratch("an_empty_reversed_or_unreadable_time_range_is_refused");
    let video = video(&directory);

    assert_range_not_checked(
        &directory,
        &video,
        &["--from", "3", "--to", "0:03.0"],
        "ends where it starts",
    );
    assert_range_not_checked(
        &directory,
        &video,
        &["--from", "3", "--to", "2.9"],
        "seizurecheck: --from and --to: the time range ends before it starts",
    );
    assert_range_not_checked(&directory, &video, &["--from", "1:5"], "is not a time");
    assert_range_not_checked(&directory, &video, &["--to=-1"], "is not a time");
}

/// The failures of every rule set, without the times that tell where the reading began.
fn failures_of(report: &Value) -> Vec<Value> {
    report["rule_sets"]
        .as_array()
        .expect("a list of rule sets")
        .iter()
        .map(|entry| entry["failures"].clone())
        .collect()
}

#[test]
fn a_range_given_by_timecode_or_frame_checks_the_same_frames() {
    // 25 frames a second from 10:00:00:00: 10:00:01:19 is frame 44, at 1.76 s, and
    // 10:00:02:24 is frame 74, at 2.96 s.
    let video = fixture("timecode-10h-flash.mxf");
    let standard = ["--rule-set", "itu-r-bt1702-3"];
    let (code, seconds) = json_of(
        &video,
        &[&standard[..], &["--from", "1.76", "--to", "2.96"]].concat(),
    );
    assert_eq!(code, Some(1));
    assert_eq!(seconds["time_range"]["from"]["frame"], 44);
    assert_eq!(seconds["time_range"]["from"]["timecode"], "10:00:01:19");
    for range in [
        ["--from", "10:00:01:19", "--to", "10:00:02:24"],
        ["--from", "44f", "--to", "74f"],
    ] {
        let (code, report) = json_of(&video, &[&standard[..], &range[..]].concat());
        assert_eq!(code, Some(1), "{range:?}");
        for (bound, frame, timecode) in [("from", 44, "10:00:01:19"), ("to", 74, "10:00:02:24")] {
            assert_eq!(report["time_range"][bound]["frame"], frame, "{range:?}");
            assert_eq!(
                report["time_range"][bound]["timecode"], timecode,
                "{range:?}"
            );
        }
        assert_eq!(failures_of(&report), failures_of(&seconds), "{range:?}");
    }
}

#[test]
fn a_timecode_or_frame_the_file_cannot_place_gets_no_verdict() {
    let directory = scratch("a_timecode_or_frame_the_file_cannot_place_gets_no_verdict");
    assert_range_not_checked(
        &directory,
        &fixture("timecode-10h-flash.mxf"),
        &["--from", "09:59:59:00"],
        ": --from and --to: the timecode lies before the timecode of the first frame, 10:00:00:00",
    );
    assert_range_not_checked(
        &directory,
        &fixture("h264-missing-frame.mkv"),
        &["--from", "00:00:01:00"],
        "a timecode needs a file that states the timecode of its first frame",
    );
    // Its frames sit on the grid of no rate, so a frame number names no time of it.
    assert_range_not_checked(
        &directory,
        &fixture("h264-vfr.mkv"),
        &["--from", "1f"],
        ": --from and --to: the time range counts frames",
    );
}

#[test]
fn damage_after_the_time_range_does_not_take_the_verdict_away() {
    let directory = scratch("damage_after_the_time_range_does_not_take_the_verdict_away");
    let video = video(&directory);
    // The checksum of the last frame's data, the 4 bytes before the 12 of the closing chunk.
    let mut bytes = std::fs::read(&video).expect("the test video");
    let checksum = bytes.len() - 13;
    bytes[checksum] ^= 0xff;
    std::fs::write(&video, bytes).expect("the damaged video is written");

    let whole = seizurecheck([video.as_os_str()]);
    let range = seizurecheck([OsStr::new("--to"), OsStr::new("2"), video.as_os_str()]);

    assert_eq!(whole.status.code(), Some(2), "{}", stderr(&whole));
    assert_eq!(range.status.code(), Some(0), "{}", stderr(&range));
}

#[test]
fn damage_after_the_time_range_gets_the_same_verdict_in_every_run() {
    // Fifty FFV1 frames at 25 per second, with the data of the 21st, 0.8 s in, damaged. The
    // range and the margin after it end before that frame.
    const RUNS: usize = 11;
    let video = fixture("damaged-data-ffv1-at-frame-21.mkv");
    let check = || seizurecheck([OsStr::new("--to"), OsStr::new("0.7"), video.as_os_str()]);
    let first = check();
    assert_eq!(first.status.code(), Some(1), "{}", stderr(&first));
    for _ in 1..RUNS {
        let again = check();
        assert_eq!(again.status.code(), Some(1), "{}", stderr(&again));
        assert_eq!(stdout(&again), stdout(&first));
    }
}

/// The files are cut in the sound after their last picture. The flashing is shown from 0 s to 0.68 s,
/// which only the edit list tells: without it, the first 0.6 s are grey. See
/// <https://github.com/martinfrancois/seizurecheck/issues/1246>.
#[test]
fn a_time_range_before_a_cut_gets_a_verdict_only_with_an_edit_list_that_can_be_read() {
    for name in ["cut", "fragmented-cut"] {
        let check = |edit_list: &str, options: &[&str]| {
            let video = fixture(&format!("damaged-{name}-with-{edit_list}.mp4"));
            let mut arguments: Vec<&OsStr> = options.iter().map(OsStr::new).collect();
            arguments.push(video.as_os_str());
            seizurecheck(arguments)
        };
        let readable = "a-late-edit-list";
        let unreadable = "an-edit-list-stating-2-edits-and-holding-1";

        let range = check(readable, &["--to", "0.6"]);
        assert_eq!(range.status.code(), Some(1), "{name}: {}", stderr(&range));
        assert_refused(&check(readable, &[]));
        for options in [&["--to", "0.6"][..], &[]] {
            let refused = check(unreadable, options);
            assert_refused(&refused);
            for reason in ["states 2 edits and holds 12 bytes", "bytes fit"] {
                assert!(
                    stderr(&refused).contains(reason),
                    "{name}: {}",
                    stderr(&refused)
                );
            }
        }
    }
    // Nor does one whose edit list lies outside the movie box.
    for name in [
        "damaged-cut-with-the-track-outside-the-movie-box.mp4",
        "track-outside-the-movie-box-with-a-late-edit-list.mp4",
    ] {
        let video = fixture(name);
        assert_refused(&seizurecheck([
            OsStr::new("--to"),
            OsStr::new("0.6"),
            video.as_os_str(),
        ]));
    }
}

/// The verdicts, the times and the range of a report, without what names the file or says how sure
/// its length is.
fn measured(report: &Value) -> Vec<&Value> {
    let video = &report["video"];
    vec![
        &report["rule_sets"],
        &report["time_range"],
        &report["interpretation_count"],
        &video["duration"],
        &video["frames"],
        &video["frame_rate"],
        &video["empty_frame_slots"],
        &video["start_left_out"],
    ]
}

/// The grey of the videos changes every 160 ms from 0.04 s to 1 s. FFmpeg moves the frames of most of
/// the fragmented ones 40 or 80 ms later from 0.08, 0.12, 0.2 or 1 s on:
/// `docs/adr/0736-the-shift-ffmpeg-adds-to-a-part-of-the-frame-times-is-taken-out.md`.
#[test]
fn a_fragmented_file_gets_the_verdicts_and_times_of_the_file_without_fragments() {
    let ordinary = fixture("growing-offsets-without-fragments.mp4");
    let ranges: [&[&str]; 6] = [
        &[],
        &["--to", "0.04"],
        &["--from", "0.04", "--to", "1"],
        &["--from", "0.12"],
        &["--to", "1.04"],
        &["--from", "1.04", "--to", "2"],
    ];
    let expected = ranges.map(|range| json_of(&ordinary, range));
    let codes = expected.each_ref().map(|(code, _)| *code);
    assert_eq!(
        codes,
        [Some(1), Some(0), Some(1), Some(1), Some(1), Some(0)]
    );
    assert_eq!(expected[0].1["video"]["duration"]["seconds"], 6);
    assert_eq!(expected[0].1["video"]["empty_frame_slots"], Value::Null);
    for name in [
        "equal-offsets-with-an-index.mp4",
        "growing-offsets-without-an-index.mp4",
        "growing-offsets-with-an-index.mp4",
        "growing-offsets-twice.mp4",
        "growing-offsets-from-one-frame-to-two.mp4",
        "growing-offsets-with-an-index-of-each-fragment.mp4",
        "growing-offsets-after-a-sample-table.mp4",
        "negative-offsets-in-a-sample-table-before-indexed-fragments.mp4",
        "negative-offsets-in-a-sample-table-before-fragments.mp4",
        "negative-offsets-in-a-sample-table-with-an-edit-list.mp4",
        "negative-offsets-in-a-sample-table-with-an-edit-list-after-a-delay.mp4",
    ] {
        for (range, (code, report)) in ranges.iter().zip(&expected) {
            let (own_code, own_report) = json_of(&fixture(name), range);
            assert_eq!(own_code, *code, "{name} {range:?}");
            assert_eq!(measured(&own_report), measured(report), "{name} {range:?}");
        }
    }
}

/// FFmpeg goes on behind such a fragment by the index and leaves out its pictures, which flash here.
#[test]
fn a_damaged_fragment_header_in_an_indexed_file_takes_the_verdict_from_a_time_range_too() {
    let directory = scratch(
        "a_damaged_fragment_header_in_an_indexed_file_takes_the_verdict_from_a_time_range_too",
    );
    let video = directory.join("damaged.mp4");
    let mut bytes = std::fs::read(fixture("equal-offsets-with-an-index.mp4")).expect("the fixture");
    let (second, _) = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, kind)| *kind == b"moof")
        .nth(1)
        .expect("a second fragment");
    // The size of a box comes before its type, and its header alone needs 8 bytes.
    bytes[second - 4..second].copy_from_slice(&4_u32.to_be_bytes());
    std::fs::write(&video, bytes).expect("the damaged video is written");
    for options in [&["--to", "5"][..], &[]] {
        let mut arguments: Vec<&OsStr> = options.iter().map(OsStr::new).collect();
        arguments.push(video.as_os_str());
        let refused = seizurecheck(arguments);
        assert_refused(&refused);
        assert!(
            stderr(&refused).contains("states a size of 4 bytes"),
            "{options:?}: {}",
            stderr(&refused)
        );
    }
}
