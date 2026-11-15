//! Runs the built `psecheck` binary on findings beyond the flash limit: the relaxed tier and the
//! scene changes of the NHK/JBA guideline, and the pattern check. Each must reach the JSON report,
//! the HTML report and the summary with the limit it broke and what was measured.
//!
//! The inputs are animated PNG files, which the decoder reads as loops: each starts and ends on
//! the same picture and holds it long enough that one pass's flashing ends before the next pass
//! begins.

#[path = "../../psecheck-report/tests/schema_check/mod.rs"]
mod schema_check;
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::{BLACK, Picture, WHITE, psecheck, rule_set, scratch, stderr, stdout, write_apng};

/// sRGB 128 on a screen with white at 200 cd/m2: about 43.2 cd/m2.
const DIM: [u8; 3] = [128, 128, 128];

/// sRGB 160: about 70.3 cd/m2, 27 cd/m2 above `DIM`. That is a transition under the NHK/JBA
/// guideline (20 cd/m2 or more) and not a strong one (more than 40 cd/m2).
const LESS_DIM: [u8; 3] = [160, 160, 160];

const WIDTH: u32 = 64;
const HEIGHT: u32 = 36;

/// `flashing` frames that switch between `even` and `odd`, then `held` frames of `even`, all at
/// `frames_per_second`. `flashing` is odd, so the flashing ends on `even` and the loop joins
/// without a change.
fn flashes(
    directory: &Path,
    name: &str,
    (even, odd): (&Picture, &Picture),
    frames_per_second: u16,
    flashing: usize,
    held: usize,
) -> PathBuf {
    assert_eq!(flashing % 2, 1, "the flashing ends on the first picture");
    let path = directory.join(name);
    let frames: Vec<Picture> = (0..flashing + held)
        .map(|index| {
            if index < flashing && index % 2 == 1 {
                odd.clone()
            } else {
                even.clone()
            }
        })
        .collect();
    write_apng(&path, frames_per_second, frames.iter());
    path
}

fn whole(colour: [u8; 3]) -> Picture {
    Picture::filled(WIDTH, HEIGHT, colour)
}

/// The left half of the frame in `colour` on black.
fn left_half(colour: [u8; 3]) -> Picture {
    whole(BLACK).with_rectangle((0, 0, WIDTH / 2, HEIGHT), colour)
}

/// Squares of 2 pixels on black, white where the square's column and row, counted in squares,
/// both leave the remainder `group` on division by 2.
fn lights(group: u32) -> Picture {
    let mut picture = whole(BLACK);
    for top in (2 * group..HEIGHT).step_by(4) {
        for left in (2 * group..WIDTH).step_by(4) {
            picture = picture.with_rectangle((left, top, 2, 2), WHITE);
        }
    }
    picture
}

/// Runs the NHK/JBA guideline on `video` and gives the exit code, the JSON report, the HTML
/// report and the summary of one run each.
fn nhk_jba(directory: &Path, video: &Path) -> (Option<i32>, Value, String, String) {
    run(directory, video, &["--standard", "nhk-jba-2020"])
}

fn run(directory: &Path, video: &Path, options: &[&str]) -> (Option<i32>, Value, String, String) {
    let json_path = directory.join("report.json");
    let html_path = directory.join("report.html");
    let mut arguments: Vec<&std::ffi::OsStr> = options.iter().map(AsRef::as_ref).collect();
    arguments.extend([
        "--json".as_ref(),
        json_path.as_os_str(),
        "--html".as_ref(),
        html_path.as_os_str(),
        video.as_os_str(),
    ]);
    let output = psecheck(arguments);
    assert_ne!(output.status.code(), Some(2), "{}", stderr(&output));
    let report: Value =
        serde_json::from_str(&fs::read_to_string(&json_path).expect("the JSON report exists"))
            .expect("the JSON report is JSON");
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    (output.status.code(), report, html, stdout(&output))
}

fn schema_errors(report: &Value) -> Vec<String> {
    let schema: Value =
        serde_json::from_str(&psecheck_report::json_schema()).expect("the schema is JSON");
    let mut errors = Vec::new();
    schema_check::check(&schema, &schema, report, "", &mut errors);
    errors
}

fn failures<'a>(entry: &'a Value, limit: &str) -> Vec<&'a Value> {
    entry["failures"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|failure| failure["limit"]["type"] == limit)
        .collect()
}

/// The summary's lines under the rule set whose line starts with `name`, up to the next rule
/// set or the end of the verdicts.
fn lines_under<'a>(summary: &'a str, name: &str) -> Vec<&'a str> {
    summary
        .lines()
        .skip_while(|line| !line.starts_with(name))
        .skip(1)
        .take_while(|line| line.starts_with("  "))
        .collect()
}

#[test]
fn a_pass_through_the_relaxed_tier_is_a_warning() {
    let directory = scratch("a_pass_through_the_relaxed_tier_is_a_warning");
    // 8 transitions within one second over the whole frame, 27 cd/m2 each, for 1.125 s: more
    // than 3 flashes, at most 5, weak, and shorter than 2 s.
    let video = flashes(
        &directory,
        "tier.apng",
        (&whole(DIM), &whole(LESS_DIM)),
        8,
        11,
        16,
    );

    let (code, report, html, summary) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(0), "{summary}");
    let entry = rule_set(&report, "nhk-jba-2020");
    assert_eq!(entry["verdict"], "pass");
    let warnings = entry["warnings"].as_array().expect("a list");
    assert!(!warnings.is_empty(), "{entry}");
    let warning = &warnings[0];
    assert_eq!(warning["kind"], "relaxed_tier");
    assert_eq!(warning["clause"], "rule 1 (3)");
    assert_eq!(warning["area"]["region"]["type"], "whole_frame");
    assert_eq!(warning["area"]["share"], 1);
    assert_eq!(warning["area"]["limit"], 0.25);
    assert_eq!(warning["area"]["comparison"], "more_than");
    assert_eq!(
        entry["count_limits"],
        serde_json::json!([
            { "kind": "luminance_flash", "limit": 6, "effect": "relaxed_tier" },
            { "kind": "luminance_flash", "limit": 10, "effect": "fails" },
            { "kind": "red_flash", "limit": 6, "effect": "fails" },
            { "kind": "scene_change", "limit": 3, "effect": "fails" },
        ])
    );
    assert!(html.contains("Relaxed tier, 0:00."), "{html}");
    assert!(
        html.contains("Relaxed tier for luminance flashes above 6"),
        "the chart has no line for the start of the tier"
    );
    let under = lines_under(&summary, "NHK/JBA guideline (revision of 1 April 2020)");
    let line = under
        .iter()
        .find(|line| {
            line.trim_start()
                .starts_with("Warning: Relaxed tier, 0:00.")
        })
        .unwrap_or_else(|| panic!("no warning line in:\n{summary}"));
    assert!(line.contains("rule 1 (3)"), "{line}");
    assert!(
        line.contains("Area: 100% of the frame (the area limit is 25%)."),
        "{line}"
    );
}

#[test]
fn flashing_too_strong_for_the_relaxed_tier_names_the_strength_limit() {
    let directory = scratch("flashing_too_strong_for_the_relaxed_tier");
    // Half the frame, so no frame is a scene change, flashes 4 times per second between black
    // and white: 200 cd/m2 a run, above the 40 cd/m2 of the tier.
    let video = flashes(
        &directory,
        "strong.apng",
        (&left_half(BLACK), &left_half(WHITE)),
        8,
        11,
        16,
    );

    let (code, report, html, summary) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "nhk-jba-2020");
    let strong = failures(entry, "relaxed_strength");
    assert!(!strong.is_empty(), "{entry}");
    let failure = strong[0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["clause"], "rule 1 (3)");
    assert_eq!(
        failure["limit"],
        serde_json::json!({
            "type": "relaxed_strength",
            "change_cd_m2": 40,
            "comparison": "more_than",
            "darker_state_share": null,
        })
    );
    assert_eq!(
        failure["measurements"],
        serde_json::json!([{
            "quantity": "transitions_in_one_second",
            "measured": 7,
            "lower_bound": true,
            "limit": 6,
            "comparison": "more_than",
        }])
    );
    assert_eq!(failure["area"]["share"], 0.5);
    assert_eq!(failure["area"]["limit"], 0.25);
    assert!(failures(entry, "scene_changes").is_empty(), "{entry}");
    let limit = "Limit: the strength of the relaxed tier, a run of more than 40 cd/m2";
    assert!(html.contains(limit), "{html}");
    assert!(
        html.contains("Area with a stronger run: 50% of the frame"),
        "{html}"
    );
    let under = lines_under(&summary, "NHK/JBA guideline (revision of 1 April 2020)");
    assert!(under.iter().any(|line| line.contains(limit)), "{summary}");
}

#[test]
fn flashing_too_fast_for_the_relaxed_tier_counts_against_ten_transitions() {
    let directory = scratch("flashing_too_fast_for_the_relaxed_tier");
    // 12 weak transitions within one second over the whole frame, for 1.4 s.
    let video = flashes(
        &directory,
        "fast.apng",
        (&whole(DIM), &whole(LESS_DIM)),
        12,
        17,
        24,
    );

    let (code, report, html, _) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(1));
    let entry = rule_set(&report, "nhk-jba-2020");
    let fast = failures(entry, "relaxed_flashes");
    assert!(!fast.is_empty(), "{entry}");
    assert_eq!(
        fast[0]["measurements"],
        serde_json::json!([{
            "quantity": "transitions_in_one_second",
            "measured": 11,
            "lower_bound": true,
            "limit": 10,
            "comparison": "more_than",
        }])
    );
    assert_eq!(fast[0]["area"]["share"], 1);
    assert!(
        html.contains("Limit: the flashes of the relaxed tier"),
        "{html}"
    );
}

#[test]
fn flashing_too_long_for_the_relaxed_tier_gives_its_duration() {
    let directory = scratch("flashing_too_long_for_the_relaxed_tier");
    // 8 weak transitions within one second over the whole frame, for 3.125 s.
    let video = flashes(
        &directory,
        "long.apng",
        (&whole(DIM), &whole(LESS_DIM)),
        8,
        27,
        16,
    );

    let (code, report, html, _) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(1));
    let entry = rule_set(&report, "nhk-jba-2020");
    let long = failures(entry, "relaxed_duration");
    assert!(!long.is_empty(), "{entry}");
    let failure = long[0];
    let since = failure["limit"]["since"]["seconds"]
        .as_f64()
        .expect("a time");
    let until = failure["limit"]["until"]["seconds"]
        .as_f64()
        .expect("a time");
    let measurements = failure["measurements"].as_array().expect("a list");
    assert_eq!(measurements[0]["quantity"], "transitions_in_one_second");
    assert_eq!(measurements[1]["quantity"], "duration_seconds");
    assert_eq!(measurements[1]["lower_bound"], false);
    assert_eq!(measurements[1]["limit"], 2);
    assert_eq!(measurements[1]["comparison"], "more_than");
    let measured = measurements[1]["measured"].as_f64().expect("a number");
    assert!(measured > 2.0, "{measured}");
    assert!((measured - (until - since)).abs() < 1e-9, "{failure}");
    assert!(
        html.contains("Limit: the duration of the relaxed tier, flashing from 0:00."),
        "{html}"
    );
}

#[test]
fn scene_changes_fail_with_their_count_and_the_largest_scene_change() {
    let directory = scratch("scene_changes_fail_with_their_count");
    // The whole frame changes between black and white 8 times within one second.
    let video = flashes(
        &directory,
        "scenes.apng",
        (&whole(BLACK), &whole(WHITE)),
        8,
        11,
        16,
    );

    let (code, report, html, summary) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(1));
    let entry = rule_set(&report, "nhk-jba-2020");
    let scenes = failures(entry, "scene_changes");
    assert!(!scenes.is_empty(), "{entry}");
    let failure = scenes[0];
    assert_eq!(failure["kind"], "scene_change");
    assert_eq!(failure["clause"], "rule 2");
    assert_eq!(
        failure["measurements"],
        serde_json::json!([{
            "quantity": "scene_changes_in_one_second",
            "measured": 4,
            "lower_bound": true,
            "limit": 3,
            "comparison": "more_than",
        }])
    );
    assert_eq!(failure["area"]["share"], 1);
    assert_eq!(failure["area"]["limit"], 0.8);
    assert_eq!(failure["area"]["comparison"], "at_least");
    assert!(
        html.contains("Largest scene change: 100% of the frame"),
        "{html}"
    );
    let under = lines_under(&summary, "NHK/JBA guideline (revision of 1 April 2020)");
    assert!(
        under
            .iter()
            .any(|line| line.trim_start().starts_with("Scene changes, 0:00.")
                && line.contains("Limit: scene changes")),
        "{summary}"
    );
}

#[test]
fn failures_of_one_kind_that_overlap_split_the_count_line() {
    let directory = scratch("failures_of_one_kind_that_overlap_split_the_count_line");
    // Half the frame flashes 12 times within one second between black and white: too strong
    // from the seventh transition and too fast from the eleventh.
    let video = flashes(
        &directory,
        "strong-and-fast.apng",
        (&left_half(BLACK), &left_half(WHITE)),
        12,
        17,
        24,
    );

    let (code, report, _, _) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(1));
    let entry = rule_set(&report, "nhk-jba-2020");
    assert!(!failures(entry, "relaxed_strength").is_empty(), "{entry}");
    assert!(!failures(entry, "relaxed_flashes").is_empty(), "{entry}");
    let stretches: Vec<&Value> = entry["transition_counts"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|stretch| stretch["kind"] == "luminance_flash")
        .collect();
    let counts: Vec<u64> = stretches
        .iter()
        .map(|stretch| stretch["count"].as_u64().expect("a count"))
        .collect();
    assert!(counts.contains(&7) && counts.contains(&11), "{counts:?}");
    for pair in stretches.windows(2) {
        let end = pair[0]["end"]["seconds"].as_f64().expect("a time");
        let start = pair[1]["start"]["seconds"].as_f64().expect("a time");
        assert!(end <= start, "{} overlaps {}", pair[0], pair[1]);
    }
}

/// Upright black and white stripes with a period of 10 pixels over a whole frame of 640 by
/// 360: a stationary pattern of 64 pairs over the whole frame.
fn stripes() -> Picture {
    (0..640)
        .step_by(10)
        .fold(Picture::filled(640, 360, BLACK), |picture, left| {
            picture.with_rectangle((left, 0, 5, 360), WHITE)
        })
}

#[test]
fn a_stationary_pattern_fails_every_rule_set_with_a_pattern_rule() {
    let directory = scratch("a_stationary_pattern_fails_every_rule_set_with_a_pattern_rule");
    let video = directory.join("stripes.apng");
    write_apng(&video, 20, vec![stripes(); 20].iter());

    let (code, report, html, summary) = run(&directory, &video, &[]);

    assert_eq!(code, Some(1), "{summary}");
    for (id, recommendation) in [
        ("itu-r-bt1702-3", false),
        ("ofcom-annex-1", false),
        ("iso-9241-391", true),
        ("nhk-jba-2020", false),
    ] {
        let entry = rule_set(&report, id);
        assert_eq!(entry["verdict"], "fail", "{id}");
        let failure = &failures(entry, "pattern_area")[0];
        assert_eq!(failure["kind"], "stationary_pattern", "{id}");
        assert_eq!(failure["recommendation"], recommendation, "{id}");
        let pairs = &failure["measurements"][0];
        assert_eq!(pairs["quantity"], "stripe_pairs", "{id}");
        assert_eq!(pairs["comparison"], "at_least", "{id}");
        assert!(
            pairs["measured"].as_u64().expect("pairs") > 8,
            "{id}: {pairs}"
        );
        assert_eq!(failure["area"]["region"]["type"], "whole_frame", "{id}");
        assert!(
            failure["area"]["share"].as_f64().expect("a share") > 0.4,
            "{id}: {failure}"
        );
        assert_eq!(failure["area"]["limit"], 0.4, "{id}");
    }
    for id in ["wcag-2-3-1", "trace-2024"] {
        let entry = rule_set(&report, id);
        assert_eq!(entry["verdict"], "pass", "{id}");
        assert_eq!(entry["pattern_rule"], false, "{id}");
    }
    // At 20 frames per second the pattern has been on screen for 0.5 s once frame 9 has been
    // shown, at 0.45 s.
    assert!(html.contains("Stationary pattern, 0:00.45 to "), "{html}");
    assert!(html.contains("light-dark pairs of stripes"), "{html}");
    assert!(html.contains("Stripe period: 10 pixels"), "{html}");
    assert!(
        html.contains("Even stripes: 100% of the pattern area"),
        "{html}"
    );
    assert!(html.contains("On screen from 0:00.00"), "{html}");
    assert!(
        html.contains("Frame at 0:00.45, pattern outlined"),
        "{html}"
    );
    assert!(html.contains("The clause is a recommendation"), "{html}");
    for name in ["ITU-R BT.1702-3 (11/2023)", "NHK/JBA guideline"] {
        assert!(
            lines_under(&summary, name).iter().any(|line| line
                .trim_start()
                .starts_with("Stationary pattern, 0:00.45 to ")),
            "{name}: {summary}"
        );
    }
    assert!(
        lines_under(&summary, "ISO 9241-391")
            .iter()
            .any(|line| line.contains("5.3.1: ")
                && line.ends_with(
                    ". The clause is a recommendation; psecheck reports a pattern over its \
                     limits as a failure.",
                )),
        "{summary}"
    );
}

#[test]
fn a_pattern_shown_for_less_than_half_a_second_is_a_warning() {
    let directory = scratch("a_pattern_shown_for_less_than_half_a_second_is_a_warning");
    let video = directory.join("short.apng");
    // Stripes for 0.25 s between 1 s of black on each side.
    let black = Picture::filled(640, 360, BLACK);
    let frames: Vec<Picture> = std::iter::repeat_n(black.clone(), 20)
        .chain(std::iter::repeat_n(stripes(), 5))
        .chain(std::iter::repeat_n(black, 20))
        .collect();
    write_apng(&video, 20, frames.iter());

    let (code, report, html, summary) = run(&directory, &video, &["--standard", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(0), "{summary}");
    let entry = rule_set(&report, "itu-r-bt1702-3");
    let warning = &entry["warnings"][0];
    assert_eq!(warning["kind"], "short_pattern", "{entry}");
    assert_eq!(
        warning["clause"],
        "Annex 1, Guideline 2, with the numbers of Attachment 1 to Annex 1"
    );
    assert!(
        warning["area"]["share"].as_f64().expect("a share") > 0.25,
        "{warning}"
    );
    assert_eq!(warning["area"]["limit"], 0.25);
    assert!(html.contains("Short pattern, 0:01.00 to "), "{html}");
    assert!(
        summary.contains("  Warning: Short pattern, 0:01.00 to "),
        "{summary}"
    );
}

#[test]
fn flashing_near_the_limit_for_long_is_a_warning_of_extended_flashing() {
    let directory = scratch("flashing_near_the_limit_for_long_is_a_warning_of_extended");
    // The left half changes every frame at 4 frames per second for 8.25 s: 4 transitions in
    // each second over half of the frame, under every limit and near the limit of the three
    // texts that name extended flashing.
    let video = flashes(
        &directory,
        "long.apng",
        (&whole(BLACK), &left_half(WHITE)),
        4,
        33,
        8,
    );

    let (code, report, html, summary) = run(&directory, &video, &[]);

    assert_eq!(code, Some(0), "{summary}");
    let warned: Vec<(&str, &str)> = report["rule_sets"]
        .as_array()
        .expect("a list")
        .iter()
        .flat_map(|entry| {
            entry["warnings"]
                .as_array()
                .expect("a list")
                .iter()
                .filter(|warning| warning["kind"] == "extended_flashing")
                .map(move |warning| {
                    (
                        entry["id"].as_str().expect("an identifier"),
                        warning["clause"].as_str().expect("a clause"),
                    )
                })
        })
        .collect();
    // The loop tail flashes again: 16 frames near the limit, exactly 4 s, in the span that ends
    // with the last frame. So each of the three texts warns twice.
    assert_eq!(
        warned,
        [
            ("itu-r-bt1702-3", "Annex 1, Guideline 1"),
            ("itu-r-bt1702-3", "Annex 1, Guideline 1"),
            ("ofcom-annex-1", "Annex 1, paragraph 2"),
            ("ofcom-annex-1", "Annex 1, paragraph 2"),
            ("iso-9241-391", "5.2.4"),
            ("iso-9241-391", "5.2.4"),
        ]
    );
    let warning = &rule_set(&report, "itu-r-bt1702-3")["warnings"][0];
    assert_eq!(warning["area"]["share"], 0.5);
    assert_eq!(warning["area"]["limit"], 0.25);
    assert!(html.contains("Extended flashing, 0:0"), "{html}");
    let under = lines_under(&summary, "ITU-R BT.1702-3");
    assert!(
        under.iter().any(|line| line
            .trim_start()
            .starts_with("Warning: Extended flashing, 0:0")),
        "no warning line in:\n{summary}"
    );
}

/// The words of the interpretation that a failure names when at least an eighth of its
/// transitions are balanced.
const MOTION_COUNTS_AS_FLASHING: &str = "Transitions are balanced where about as many pixels \
     turned brighter as darker in the same frame. Motion makes such transitions, and so do lights \
     that are lit in turn and noise. psecheck counts all of them as flashing. The still frames of \
     the HTML report show which it is.";

/// Six flashes of the whole frame, two frames each at 30 frames per second, their leading edges
/// `apart` frames apart, in an animated PNG.
fn flashes_apart(directory: &Path, apart: usize) -> PathBuf {
    let path = directory.join(format!("{apart}-frames-apart.apng"));
    let lit: Vec<usize> = (0..6)
        .flat_map(|flash| [2 + apart * flash, 3 + apart * flash])
        .collect();
    let frames: Vec<Picture> = (0..100)
        .map(|frame| whole(if lit.contains(&frame) { WHITE } else { BLACK }))
        .collect();
    write_apng(&path, 30, frames.iter());
    path
}

#[test]
fn a_failure_that_rests_on_an_interpretation_alone_says_so_in_every_report() {
    let directory = scratch("a_failure_that_rests_on_an_interpretation_alone");
    // Ofcom's 9 frames are read as 360 ms, so flashes 300 ms apart fail; read as 9 frames of the
    // video, they would pass.
    let path = flashes_apart(&directory, 9);

    let (code, report, html, summary) = run(&directory, &path, &["--standard", "ofcom-annex-1"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "ofcom-annex-1");
    assert_eq!(entry["verdict"], "fail");
    assert_eq!(entry["verdict_under_lenient_readings"], "pass");
    let failure = &entry["failures"][0];
    assert_eq!(failure["rests_on_interpretation"], true, "{failure}");
    assert_eq!(
        failure["rests_on"],
        serde_json::json!(["nine-frames-are-360-ms"])
    );
    assert_eq!(failure["removed_under_lenient_readings"], true);
    let listed = entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|interpretation| interpretation["id"] == "nine-frames-are-360-ms")
        .unwrap_or_else(|| panic!("the rule set does not list the interpretation: {entry}"));
    assert_eq!(listed["lenient_reading"], "evaluated");
    let rests_on = "This failure rests on nine-frames-are-360-ms alone: under its lenient \
                    reading, psecheck would not report it.";
    let would_pass = "The video would pass under the lenient readings psecheck evaluates for this \
                      rule set.";
    assert!(html.contains(rests_on), "{html}");
    assert!(html.contains(would_pass), "{html}");
    let under = lines_under(&summary, "Ofcom");
    assert!(
        under.iter().any(|line| line.trim_start() == rests_on),
        "{summary}"
    );
    assert!(
        under
            .iter()
            .any(|line| line.trim_start().starts_with(would_pass)),
        "{summary}"
    );
}

#[test]
fn a_failure_that_remains_names_the_decoders_interpretations_it_can_still_rest_on() {
    let directory = scratch("a_failure_that_remains_names_the_decoders_interpretations");
    // 8 frames apart are less than 9 frames under either reading of Ofcom's allowance. The
    // decoder repeats an animated image as a loop, a reading psecheck does not evaluate.
    let path = flashes_apart(&directory, 8);

    let (code, report, html, summary) = run(&directory, &path, &["--standard", "ofcom-annex-1"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "ofcom-annex-1");
    assert_eq!(entry["verdict_under_lenient_readings"], "fail");
    let failure = &entry["failures"][0];
    assert_eq!(failure["rests_on"], serde_json::json!([]), "{failure}");
    assert_eq!(failure["removed_under_lenient_readings"], false);
    let not_evaluated = failure["lenient_readings_not_evaluated"]
        .as_array()
        .expect("a list");
    assert!(
        not_evaluated.contains(&serde_json::json!("animated-image-repeated-as-a-loop")),
        "{failure}"
    );
    let listed = entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|interpretation| interpretation["id"] == "animated-image-repeated-as-a-loop")
        .unwrap_or_else(|| panic!("the rule set does not list the interpretation: {entry}"));
    assert_eq!(listed["lenient_reading"], "not_evaluated");
    let names_it = "so the failure can still rest on one of them.";
    assert!(html.contains("animated-image-repeated-as-a-loop"), "{html}");
    assert!(html.contains(names_it), "{html}");
    assert!(
        lines_under(&summary, "Ofcom").iter().any(|line| {
            line.contains("animated-image-repeated-as-a-loop") && line.ends_with(names_it)
        }),
        "{summary}"
    );
}

#[test]
fn a_failure_whose_transitions_are_balanced_says_so_in_every_report() {
    let directory = scratch("a_failure_whose_transitions_are_balanced");
    // Lights in two groups that are lit in turn, 4 changes per second. A box is 4 pixels a side
    // on this frame and holds one square of each group, so every transition is balanced.
    let video = flashes(
        &directory,
        "lights.apng",
        (&lights(0), &lights(1)),
        8,
        11,
        16,
    );

    let (code, report, html, summary) = run(&directory, &video, &["--standard", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "itu-r-bt1702-3");
    let failure = &entry["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    let balanced = &failure["balanced_transitions"];
    assert_eq!(balanced["share"], 1, "{failure}");
    assert_eq!(balanced["balanced"], balanced["transitions"]);
    assert_eq!(
        failure["interpretations"],
        serde_json::json!(["motion-counts-as-flashing"])
    );
    assert_eq!(failure["rests_on_interpretation"], false);
    let listed = entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|interpretation| interpretation["id"] == "motion-counts-as-flashing")
        .unwrap_or_else(|| panic!("the rule set does not list the interpretation: {entry}"));
    assert_eq!(listed["title"], MOTION_COUNTS_AS_FLASHING);
    assert_eq!(
        listed["record"],
        "docs/adr/0140-motion-stays-in-the-flash-count.md"
    );
    assert!(
        html.contains(&format!(
            "<p class=\"relies-on\">100% of the transitions of this failure are balanced. \
             {MOTION_COUNTS_AS_FLASHING}</p>"
        )),
        "{html}"
    );
    let under = lines_under(&summary, "ITU-R BT.1702-3");
    let line = under
        .iter()
        .find(|line| line.trim_start().starts_with("Luminance flashes, "))
        .unwrap_or_else(|| panic!("no failure line in:\n{summary}"));
    assert!(
        line.ends_with(
            "; 100% of the transitions of this failure are balanced, and psecheck counts them as \
             flashing whatever makes them"
        ),
        "{line}"
    );
    assert!(
        summary.contains(&format!(
            "  {MOTION_COUNTS_AS_FLASHING} (docs/adr/0140-motion-stays-in-the-flash-count.md)"
        )),
        "{summary}"
    );
}

#[test]
fn a_flash_of_the_whole_frame_gives_the_numbers_and_no_words_about_them() {
    let directory = scratch("a_flash_of_the_whole_frame_has_no_balanced_transition");
    let video = flashes(
        &directory,
        "whole.apng",
        (&whole(BLACK), &whole(WHITE)),
        8,
        11,
        16,
    );

    let (code, report, html, summary) = run(&directory, &video, &["--standard", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "itu-r-bt1702-3");
    let failure = &entry["failures"][0];
    assert_eq!(failure["balanced_transitions"]["balanced"], 0, "{failure}");
    assert_eq!(failure["balanced_transitions"]["share"], 0);
    assert_eq!(failure["interpretations"], serde_json::json!([]));
    for text in [&html, &summary] {
        assert!(!text.contains("balanced"), "{text}");
    }
}
