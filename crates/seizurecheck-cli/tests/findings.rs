//! Runs the built `seizurecheck` binary on findings beyond the flash limit: the relaxed tier and the
//! scene changes of the NHK/JBA guideline, and the pattern check. Each must reach the JSON report,
//! the HTML report and the summary with the limit it broke and what was measured.
//!
//! The inputs are animated PNG files, which the decoder reads as loops: each starts and ends on
//! the same picture and holds it long enough that one pass's flashing ends before the next pass
//! begins.

#[path = "../../seizurecheck-report/tests/schema_check/mod.rs"]
mod schema_check;
mod support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::{
    Apng, BLACK, Picture, WHITE, fixture, row_of, rule_set, scratch, seizurecheck, stderr, stdout,
    summary_verdicts, write_apng,
};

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
    run(directory, video, &["--rule-set", "nhk-jba-2020"])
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
    let output = seizurecheck(arguments);
    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "{}",
        stderr(&output)
    );
    let report: Value =
        serde_json::from_str(&fs::read_to_string(&json_path).expect("the JSON report exists"))
            .expect("the JSON report is JSON");
    assert_eq!(schema_errors(&report), Vec::<String>::new());
    let html = fs::read_to_string(&html_path).expect("the HTML report exists");
    (output.status.code(), report, html, stdout(&output))
}

fn schema_errors(report: &Value) -> Vec<String> {
    let schema: Value =
        serde_json::from_str(&seizurecheck_report::json_schema()).expect("the schema is JSON");
    let mut errors = Vec::new();
    schema_check::check(&schema, &schema, report, "", &mut errors);
    errors
}

#[test]
fn a_report_discloses_first_member_run_dating_without_claiming_pass_dependence() {
    let directory = scratch("first_member_run_dating_disclosure");
    // The rise at frame 7 dates the run continued by the burst at frame 15, as in issue 186.
    let mut two_frame_rise = vec![0; 6];
    two_frame_rise.push(77);
    two_frame_rise.extend([110; 8]);
    for _ in 0..3 {
        two_frame_rise.extend([255; 4]);
        two_frame_rise.extend([110; 4]);
    }
    two_frame_rise.extend([255; 8]);
    let mut one_frame_rise = two_frame_rise.clone();
    one_frame_rise[6] = 0;
    let without_prior_rise = two_frame_rise[10..].to_vec();
    let rules = [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "wcag-2-2-sc-2-3-1",
        "iso-9241-391-2016",
        "trace-2024",
    ];
    let selected = rules.join(",");
    for (name, mut levels, expected, code) in [
        ("one-frame-rise", one_frame_rise, "pass", 0),
        ("two-frame-rise", two_frame_rise, "pass", 0),
        ("without-prior-rise", without_prior_rise, "fail", 1),
    ] {
        // Separate the reset from the burst and hold the initial level through the loop join.
        levels.extend([255; 60]);
        levels.extend([levels[0]; 60]);
        let frames: Vec<_> = levels.into_iter().map(|level| whole([level; 3])).collect();
        let path = directory.join(format!("{name}.png"));
        write_apng(&path, 30, frames.iter());
        let (actual_code, report, html, summary) =
            run(&directory, &path, &["--rule-set", &selected]);
        assert_eq!(actual_code, Some(code), "{name}: {summary}");
        for id in rules {
            let entry = rule_set(&report, id);
            assert_eq!(entry["verdict"], expected, "{name}: {id}");
            let interpretation = entry["interpretations"]
                .as_array()
                .expect("interpretations")
                .iter()
                .find(|note| note["id"] == "runs-in-a-half-open-second")
                .expect("the applied run-dating interpretation");
            assert_eq!(interpretation["lenient_reading"], "evaluated");
            let text = interpretation["title"]
                .as_str()
                .expect("the interpretation text");
            for disclosure in [
                "When the first change of a burst continues a run dated before the counting second, that change adds no run within the second.",
                "Counting each second from its own transitions is a stricter reading that is not evaluated.",
                "The evaluated lenient reading instead lets a direction persist without expiring.",
                "The analysis does not determine whether a pass depends on that earlier transition.",
            ] {
                assert!(text.contains(disclosure), "{name}: {id}: {text}");
                assert!(html.contains(disclosure), "{name}: HTML omits {disclosure}");
            }
        }
    }
}

fn failures<'a>(entry: &'a Value, limit: &str) -> Vec<&'a Value> {
    entry["failures"]
        .as_array()
        .expect("a list")
        .iter()
        .filter(|failure| failure["limit"]["type"] == limit)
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
        html.contains(
            "Limit for red flashes: 6, more than 6 fails; relaxed tier for luminance flashes \
             above 6"
        ),
        "the chart has no line for the start of the tier"
    );
    // The summary gives the warning's span and its area against the limit it is over; the
    // clause is in the reports.
    let (span, words) = row_of(&summary, "NHK/JBA 2020", "warning: ");
    assert!(span.starts_with("0:00."), "{summary}");
    assert_eq!(
        words,
        "warning: flashing within the limits only under the relaxed tier, on 100% of the frame \
         (limit 25%)"
    );
    assert_eq!(
        summary_verdicts(&summary),
        [("NHK/JBA 2020".to_owned(), "pass".to_owned())]
    );
}

#[test]
fn the_report_explains_why_one_red_transition_rules_out_the_relaxed_tier() {
    let directory = scratch("one_red_transition_rules_out_the_relaxed_tier");
    let path = directory.join("red-in-tier.apng");
    // The eighth gentle transition takes one pixel to red. Keep it red until the
    // flashing has left the one-second window so only one red transition counts.
    let red = whole(DIM).with_rectangle((0, 0, 1, 1), [255, 0, 0]);
    let frames: Vec<Picture> = (0..8)
        .map(|index| whole(if index % 2 == 1 { LESS_DIM } else { DIM }))
        .chain(std::iter::repeat_n(red, 10))
        .chain(std::iter::repeat_n(whole(DIM), 8))
        .collect();
    write_apng(&path, 8, frames.iter());

    let (code, report, html, summary) = nhk_jba(&directory, &path);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "nhk-jba-2020");
    let failures = entry["failures"].as_array().expect("a list");
    // The animation repeats every 3.25 seconds. The same flash fails on each pass.
    assert_eq!(failures.len(), 3, "{failures:?}");
    assert!(failures.iter().all(|failure| {
        failure["kind"] == "luminance_flash"
            && failure["clause"] == "rule 1 (3)"
            && failure["limit"]["type"] == "flash_limit"
    }));
    let tier = entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|item| item["id"] == "relaxed-tier-above-three-flashes")
        .expect("the interpretation of the relaxed tier");
    let reason = "A single red transition under either red test at any pixel in that flash area \
                  during the same second rules out the relaxed tier (ADR 0407).";
    assert!(
        tier["title"].as_str().expect("a title").contains(reason),
        "{tier}"
    );
    assert!(html.contains(reason));
}

/// What a relaxed-tier warning says about the flashing of its time span. The warning comes under
/// a pass and under a fail alike, so it speaks of that flashing and never of the video.
const WITHIN_THE_TIER: &str = "the flashing in this time span stays within the limits only under \
     the tier of this rule set that allows more flashes for a short time.";

#[test]
fn a_relaxed_tier_warning_under_a_fail_speaks_of_its_flashing_and_not_of_the_video() {
    let directory = scratch("a_relaxed_tier_warning_under_a_fail");
    // First the whole frame flashes weakly, 27 cd/m2 a run, within the relaxed tier, as in
    // `a_pass_through_the_relaxed_tier_is_a_warning`. 3 s later the left half flashes between
    // `DIM` and white, 157 cd/m2 a run, too strong for the tier.
    let path = directory.join("tier-then-strong.apng");
    let strong = whole(DIM).with_rectangle((0, 0, WIDTH / 2, HEIGHT), WHITE);
    let frames: Vec<Picture> = (0..11)
        .map(|index| whole(if index % 2 == 1 { LESS_DIM } else { DIM }))
        .chain(std::iter::repeat_n(whole(DIM), 24))
        .chain((0..11).map(|index| {
            if index % 2 == 1 {
                strong.clone()
            } else {
                whole(DIM)
            }
        }))
        .chain(std::iter::repeat_n(whole(DIM), 24))
        .collect();
    write_apng(&path, 8, frames.iter());

    let (code, report, html, summary) = nhk_jba(&directory, &path);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "nhk-jba-2020");
    assert_eq!(entry["verdict"], "fail");
    assert!(!failures(entry, "relaxed_strength").is_empty(), "{entry}");
    let warning = entry["warnings"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|warning| warning["kind"] == "relaxed_tier")
        .unwrap_or_else(|| panic!("no relaxed-tier warning: {entry}"));
    assert_eq!(
        warning["start"]["seconds"].as_f64().map(f64::floor),
        Some(0.0)
    );
    let start = "Relaxed tier, 0:00.";
    let at = html
        .find(start)
        .unwrap_or_else(|| panic!("no relaxed-tier warning in:\n{html}"));
    let sentence = &html[at..];
    let words = sentence
        .split_once(": ")
        .map(|(_, words)| words)
        .expect("the warning gives its span first");
    assert!(words.starts_with(WITHIN_THE_TIER), "{sentence}");
    // The summary speaks of the flashing of the warning's span too.
    let (span, words) = row_of(&summary, "NHK/JBA 2020", "warning: ");
    assert!(span.starts_with("0:00."), "{summary}");
    assert!(
        words.starts_with("warning: flashing within the limits only under the relaxed tier"),
        "{summary}"
    );
    for text in [&html, &summary] {
        assert!(!text.contains("the video passes"), "{text}");
    }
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
            "measured": 8,
            "lower_bound": false,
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
    // The summary marks the tier and gives the strength limit with the area of the stronger runs.
    // The count is the one above which the tier applies, which caps nothing on its own.
    let (span, words) = row_of(&summary, "NHK/JBA 2020", "luminance flashes");
    assert_eq!(span, "0:00.87–0:01.37", "{summary}");
    assert!(
        words.starts_with(
            "luminance flashes (relaxed tier): 8 transitions a second (more than 6), runs of \
             more than 40 cd/m2 on 50% of the frame (max 25%)"
        ),
        "{summary}"
    );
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
            "measured": 12,
            "lower_bound": false,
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

    let (code, report, html, summary) = nhk_jba(&directory, &video);

    assert_eq!(code, Some(1));
    let entry = rule_set(&report, "nhk-jba-2020");
    let long = failures(entry, "relaxed_duration");
    assert!(!long.is_empty(), "{entry}");
    let failure = long[0];
    let first = failure["limit"]["first_transition"]["seconds"]
        .as_f64()
        .expect("a time");
    let last = failure["limit"]["last_transition"]["seconds"]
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
    assert!((measured - (last - first)).abs() < 1e-9, "{failure}");
    assert!(
        html.contains("Limit: the duration of the relaxed tier, flashing from 0:00."),
        "{html}"
    );
    // The failure starts once the flashing has lasted too long, so the summary says when it
    // began.
    let (_, words) = row_of(&summary, "NHK/JBA 2020", "luminance flashes");
    assert!(
        words.starts_with(
            "luminance flashes (relaxed tier): 8 transitions a second (more than 6), lasted "
        ),
        "{summary}"
    );
    assert!(words.contains(" s from 0:00."), "{summary}");
    assert!(words.contains(" (max 2 s), "), "{summary}");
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
    // The count is what fails. 80% of the frame is what makes a frame a scene change, and the
    // measurement already gives the limit, so no line says "Limit: scene changes".
    let area = "100% of the frame (80% or more makes a frame a scene change)";
    assert!(
        html.contains(&format!("Largest scene change: {area}")),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            "Scene changes: at least 4 scene changes in one second (the limit is 3; more than 3 \
             fails), over {area}, from 0:00.50 to 0:01.75."
        )),
        "{html}"
    );
    let (span, words) = row_of(&summary, "NHK/JBA 2020", "scene changes");
    assert_eq!(span, "0:00.50–0:01.75", "{summary}");
    assert!(
        words.starts_with(
            "scene changes: 4+ scene changes a second (max 3), largest scene change 100% of the \
             frame (80% or more makes one)"
        ),
        "{summary}"
    );
    for text in [&html, &summary] {
        assert!(!text.contains("Limit: scene changes"), "{text}");
    }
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
        let end = pair[0]["until"]["seconds"].as_f64().expect("a time");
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

/// The verdicts of ITU-R BT.1702-3, Ofcom, ISO 9241-391 and NHK/JBA on an animated PNG of
/// `pictures`, each shown for its delay in seconds as a fraction.
fn pattern_verdicts(test: &str, pictures: &[(Picture, (u16, u16))]) -> [String; 4] {
    let directory = scratch(test);
    let video = directory.join("held.apng");
    let frames = u32::try_from(pictures.len()).expect("a few pictures");
    let mut apng = Apng::create(&video, 640, 360, frames, 20);
    for (picture, delay) in pictures {
        apng.push_for(picture, *delay);
    }
    apng.finish();
    let (_, report, _, summary) = run(&directory, &video, &[]);
    [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "iso-9241-391-2016",
        "nhk-jba-2020",
    ]
    .map(|id| {
        let verdict = &rule_set(&report, id)["verdict"];
        verdict
            .as_str()
            .unwrap_or_else(|| panic!("{id}: {summary}"))
            .to_owned()
    })
}

#[test]
fn a_pattern_in_a_last_frame_held_for_half_a_second_fails_and_one_held_shorter_passes() {
    // Black for 2.2 s, then the stripes for the delay of the last frame, played as a loop for 5 s
    // after the first pass. The black is longer than 0.5 s, so each showing of the stripes counts
    // on its own. The last frame read is the stripes of the third pass: lasting the 2.2 s since
    // the frame before instead of its own delay, stripes held for 0.49 s would count.
    let held = |delay: (u16, u16)| {
        pattern_verdicts(
            &format!("a_pattern_in_a_last_frame_held_for_{}_{}", delay.0, delay.1),
            &[
                (Picture::filled(640, 360, BLACK), (11, 5)),
                (stripes(), delay),
            ],
        )
    };
    assert_eq!(held((1, 2)), ["fail"; 4]);
    assert_eq!(held((49, 100)), ["pass"; 4]);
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
        ("ofcom-2017", false),
        ("iso-9241-391-2016", true),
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
        // A 640 x 360 frame fitted to the 1920 x 1080 display has 18.850 pixels per degree from
        // 3 picture heights and 56.549 from 9.
        let period = &failure["pattern"]["shortest_period"];
        assert_eq!(period["pixels"].as_f64(), Some(10.0), "{id}");
        assert_eq!(period["cycles_per_degree"].as_f64(), Some(1.885), "{id}");
        assert_eq!(
            period["cycles_per_degree_at_coarse_end"].as_f64(),
            Some(5.655),
            "{id}"
        );
    }
    for id in ["wcag-2-2-sc-2-3-1", "trace-2024"] {
        let entry = rule_set(&report, id);
        assert_eq!(entry["verdict"], "pass", "{id}");
        assert_eq!(entry["pattern_rule"], false, "{id}");
    }
    // At 20 frames per second the pattern has been on screen for 0.5 s once frame 9 has been
    // shown, at 0.45 s.
    assert!(html.contains("Stationary pattern, 0:00.45 to "), "{html}");
    assert!(html.contains("light-dark pairs of stripes"), "{html}");
    assert!(
        html.contains(
            "<li>Stripe period: 10 pixels, 1.89 cycles per degree from the nearest viewing \
             distance, 5.66 from the farthest</li>"
        ),
        "{html}"
    );
    assert!(
        html.contains("Even stripes: 100% of the pattern area"),
        "{html}"
    );
    assert!(html.contains("On screen from 0:00.00"), "{html}");
    assert!(
        html.contains("First frame at 0:00.45, pattern outlined"),
        "{html}"
    );
    assert!(html.contains("The clause is a recommendation"), "{html}");
    let iso_failure = &failures(rule_set(&report, "iso-9241-391-2016"), "pattern_area")[0];
    assert_eq!(iso_failure["clause"], "5.3", "{iso_failure}");
    assert!(html.contains("<p>Clause: 5.3</p>"), "{html}");
    // The summary gives the pairs and the area against their limits: a pattern of 6 or more
    // pairs counts under ITU-R, and 40% of the frame or more fails. What the check found and
    // the clause are in the reports.
    for name in ["ITU-R BT.1702-3", "Ofcom 2017", "NHK/JBA 2020"] {
        let (span, words) = row_of(&summary, name, "stationary pattern");
        assert!(span.starts_with("0:00.45–"), "{name}: {summary}");
        assert_eq!(
            words,
            "stationary pattern: 64 light-dark stripe pairs (below 6), 100% of the frame (max 40%) \
             from 0:00.45 of the file in the first pass to 0:00.95 in the sixth pass",
            "{name}: {summary}"
        );
    }
    assert!(
        !summary.contains("The clause is a recommendation"),
        "{summary}"
    );

    // A stated viewing condition has one distance: 3.2 picture heights here.
    let stated = ["--screen", "480x270mm", "--distance", "864mm"];
    let (code, report, html, summary) = run(&directory, &video, &stated);
    assert_eq!(code, Some(1), "{summary}");
    let failure = &failures(rule_set(&report, "itu-r-bt1702-3"), "pattern_area")[0];
    let period = &failure["pattern"]["shortest_period"];
    assert_eq!(period["cycles_per_degree"].as_f64(), Some(2.011));
    // The key is there and holds null.
    assert_eq!(
        period.get("cycles_per_degree_at_coarse_end"),
        Some(&Value::Null),
        "{period}"
    );
    assert!(
        html.contains("<li>Stripe period: 10 pixels, 2.01 cycles per degree</li>"),
        "{html}"
    );
}

#[test]
fn a_pattern_under_a_range_of_distances_gives_a_figure_from_each_end() {
    let directory = scratch("a_pattern_under_a_range_of_distances_gives_a_figure_from_each_end");
    let video = directory.join("stripes.apng");
    write_apng(&video, 20, vec![stripes(); 20].iter());

    // The 640 pixel wide frame has 11.64 pixels per degree on 480 mm from 500 mm and 20.11 from
    // 864 mm. On a diagonal of 24 inches it has 7.36 from 35 cm on the picture of its own shape,
    // and 26.16 from 70 cm on a 16:9 screen standing upright.
    for (screen, distance, figures, words) in [
        (
            "480x270mm",
            "500mm..864mm",
            [1.164, 2.011],
            "1.16 cycles per degree from the nearest viewing distance, 2.01 from the farthest",
        ),
        (
            "24in",
            "35cm..70cm",
            [0.736, 2.616],
            "0.74 cycles per degree from the nearest viewing distance on the picture of the \
             video&#39;s shape, 2.62 from the farthest distance on a 16:9 screen turned the other \
             way",
        ),
    ] {
        let options = ["--screen", screen, "--distance", distance];
        let (code, report, html, summary) = run(&directory, &video, &options);
        assert_eq!(code, Some(1), "{summary}");
        let failure = &failures(rule_set(&report, "itu-r-bt1702-3"), "pattern_area")[0];
        let period = &failure["pattern"]["shortest_period"];
        assert_eq!(
            ["cycles_per_degree", "cycles_per_degree_at_coarse_end"]
                .map(|field| period[field].as_f64()),
            figures.map(Some),
            "{period}"
        );
        assert!(
            html.contains(&format!("<li>Stripe period: 10 pixels, {words}</li>")),
            "{distance}: {html}"
        );
    }
}

#[test]
fn a_pattern_on_a_screen_stated_by_its_diagonal_gives_both_figures() {
    let directory = scratch("a_pattern_on_a_screen_stated_by_its_diagonal_gives_both_figures");
    let video = directory.join("stripes.apng");
    write_apng(&video, 20, vec![stripes(); 20].iter());

    // A diagonal of 24 inches gives the frame a picture of 531.313 by 298.864 mm, 14.72 pixels
    // per degree from 70 cm, and on a 16:9 screen of 24 inches standing upright 298.863 mm
    // wide, 26.16 pixels per degree.
    let diagonal = ["--screen", "24in", "--distance", "70cm"];
    let (code, report, html, summary) = run(&directory, &video, &diagonal);
    assert_eq!(code, Some(1), "{summary}");
    let failure = &failures(rule_set(&report, "itu-r-bt1702-3"), "pattern_area")[0];
    let period = &failure["pattern"]["shortest_period"];
    assert_eq!(
        period["cycles_per_degree"].as_f64(),
        Some(1.472),
        "{period}"
    );
    assert_eq!(
        period["cycles_per_degree_at_coarse_end"].as_f64(),
        Some(2.616),
        "{period}"
    );
    assert!(
        html.contains(
            "<li>Stripe period: 10 pixels, 1.47 cycles per degree on the picture of the \
             video&#39;s shape, 2.62 on a 16:9 screen turned the other way</li>"
        ),
        "{html}"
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

    let (code, report, html, summary) = run(&directory, &video, &["--rule-set", "itu-r-bt1702-3"]);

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
    let (span, words) = row_of(&summary, "ITU-R BT.1702-3", "warning: a pattern on ");
    assert!(span.starts_with("0:01.00–"), "{summary}");
    assert!(words.contains(" left before 0.5 s;"), "{summary}");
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
            ("iso-9241-391-2016", "5.2.4"),
            ("iso-9241-391-2016", "5.2.4"),
            ("itu-r-bt1702-3", "Annex 1, Guideline 1"),
            ("itu-r-bt1702-3", "Annex 1, Guideline 1"),
            ("ofcom-2017", "Annex 1, paragraph 2"),
            ("ofcom-2017", "Annex 1, paragraph 2"),
        ]
    );
    let warning = &rule_set(&report, "itu-r-bt1702-3")["warnings"][0];
    assert_eq!(warning["area"]["share"], 0.5);
    assert_eq!(warning["area"]["limit"], 0.25);
    assert!(html.contains("Extended flashing, 0:0"), "{html}");
    assert!(
        html.contains(
            "fixing-a-failure.md#extended-flashing\">How to fix it: extended flashing</a>"
        ),
        "{html}"
    );
    let (span, words) = row_of(&summary, "ITU-R BT.1702-3", "warning: ");
    assert!(span.starts_with("0:0"), "{summary}");
    assert!(
        words.starts_with(
            "warning: flashing near the limits for a long stretch, on 50% of the frame"
        ),
        "{summary}"
    );
}

#[test]
fn extended_flashing_on_a_small_area_gives_its_area_below_the_area_limit() {
    let directory = scratch("extended_flashing_on_a_small_area_gives_its_area_below_the_area");
    // 46 of 2,304 pixels, 2% of the frame, change at each frame, 15 times a second for more than
    // 6 s. That is over the count limit and far below the area limit.
    let small = whole(BLACK).with_rectangle((0, 0, 23, 2), WHITE);
    let video = flashes(
        &directory,
        "small.apng",
        (&whole(BLACK), &small),
        15,
        91,
        30,
    );

    let (code, report, _, summary) = run(&directory, &video, &["--rule-set", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(0), "{summary}");
    let warning = &rule_set(&report, "itu-r-bt1702-3")["warnings"][0];
    assert_eq!(warning["kind"], "extended_flashing");
    assert_eq!(warning["area"]["share"], 46.0 / 2304.0);
    assert_eq!(warning["area"]["limit"], 0.25);
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "warning: ");
    assert!(words.contains("on 2% of the frame"), "{summary}");
}

#[test]
fn a_flash_on_an_object_that_jumps_is_a_warning_in_every_report() {
    let directory = scratch("a_flash_on_an_object_that_jumps_is_a_warning_in_every_report");
    // White over 19 of 64 columns, in three places in turn with a dark moment between: no pixel
    // sees more than four of the changes, and no change overlaps the last one. The picture then
    // stays black until a second after the last of them, so that the loop's next pass adds none.
    let video = directory.join("moving.apng");
    let frames: Vec<Picture> = (0..70_u32)
        .map(|frame| {
            if frame < 24 && (frame / 2).is_multiple_of(2) {
                whole(BLACK).with_rectangle((frame / 4 % 3 * 20, 0, 19, HEIGHT), WHITE)
            } else {
                whole(BLACK)
            }
        })
        .collect();
    write_apng(&video, 30, frames.iter());

    let (code, report, html, summary) = run(&directory, &video, &[]);

    assert_eq!(code, Some(0), "{summary}");
    for (id, limit) in [
        ("wcag-2-2-sc-2-3-1", 0.1),
        ("trace-2024", 0.1),
        ("iso-9241-391-2016", 0.25),
        ("itu-r-bt1702-3", 0.25),
        ("ofcom-2017", 0.25),
        ("nhk-jba-2020", 0.25),
    ] {
        let result = rule_set(&report, id);
        assert_eq!(result["verdict"], "pass", "{id}");
        let warning = &result["warnings"][0];
        assert_eq!(warning["kind"], "moving_flash", "{id}");
        assert_eq!(warning["area"]["limit"], limit, "{id}");
    }
    assert!(
        html.contains("Possible flash on a moving object, 0:0"),
        "{html}"
    );
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "warning: ");
    assert!(
        words.starts_with("warning: possible flash on a moving object, on "),
        "{summary}"
    );
}

/// The words of the interpretation that a failure names when at least an eighth of its
/// transitions are balanced, as the JSON report gives them.
const MOTION_COUNTS_AS_FLASHING: &str = "Transitions are balanced where about as many pixels \
     turned brighter as darker in the same frame. Motion makes such transitions: a pan, \
     scrolling text or a moving object. So do areas that flash in opposite directions, such as \
     words that turn from black to white while their background turns from white to black, or \
     lights that are lit in turn, and so does noise. seizurecheck cannot tell them apart and counts \
     all of them as flashing, so the verdict is a fail either way. Where motion alone made them, \
     the failure may be a false alarm. Where an area lights up and goes dark in place, the \
     flashing is real. The still frames of the HTML report show which it is.";

/// The same words in the HTML report, which holds the still frames itself.
const MOTION_COUNTS_AS_FLASHING_IN_HTML: &str = "Transitions are balanced where about as many \
     pixels turned brighter as darker in the same frame. Motion makes such transitions: a pan, \
     scrolling text or a moving object. So do areas that flash in opposite directions, such as \
     words that turn from black to white while their background turns from white to black, or \
     lights that are lit in turn, and so does noise. seizurecheck cannot tell them apart and counts \
     all of them as flashing, so the verdict is a fail either way. Where motion alone made them, \
     the failure may be a false alarm. Where an area lights up and goes dark in place, the \
     flashing is real. The still frames of this report show which it is.";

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

    let (code, report, html, summary) = run(&directory, &path, &["--rule-set", "ofcom-2017"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "ofcom-2017");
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
    let rests_on = "This failure rests on one interpretation alone, and under its lenient \
                    reading seizurecheck would not report it: the 9 frames are 360 ms, 9 frames at 25 \
                    frames per second (nine-frames-are-360-ms).";
    let would_pass = "The video would pass under the lenient readings seizurecheck evaluates for this \
                      rule set.";
    assert!(html.contains(rests_on), "{html}");
    assert!(html.contains(would_pass), "{html}");
    // The summary leaves the lenient readings to the reports.
    assert!(!summary.contains(rests_on), "{summary}");
    assert!(!summary.contains(would_pass), "{summary}");
    // Every failure rests on a reading where the text is silent and seizurecheck takes the
    // stricter side, so the summary's row and the HTML verdict name it.
    let side = "the stricter side seizurecheck takes where the text is silent: the 9 frames \
                are 360 ms, 9 frames at 25 frames per second (nine-frames-are-360-ms)";
    let row = summary
        .lines()
        .skip_while(|line| !line.contains("Ofcom 2017"))
        .collect::<Vec<_>>()
        .join(" ");
    let row = row.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        row.starts_with(&format!("✘ Ofcom 2017 fail every failure rests on {side}")),
        "{summary}"
    );
    assert!(
        html.contains(&format!(
            "<p class=\"stricter-side\">Every failure rests on {side}.</p>"
        )),
        "{html}"
    );
}

/// A part of a frame: its left and top edge, its width and its height.
type Rectangle = (u32, u32, u32, u32);

#[test]
fn a_flash_that_moves_beside_the_failure_leaves_the_verdict_without_a_stricter_side() {
    let directory = scratch("a_flash_that_moves_beside_the_failure");
    // At 50 frames per second a part of the frame flashes 9 frames apart, which fails only where
    // Ofcom's 9 frames are 360 ms. From frame 60 on, a smaller patch changes at every fourth frame
    // while it moves, so it breaks the limit too, but not counted pixel by pixel.
    let video = |name: &str, still: &[Rectangle], patch: fn(u32) -> Option<Rectangle>| {
        let pictures: Vec<Picture> = (0..230_u32)
            .map(|frame| {
                let mut picture = Picture::filled(400, 200, BLACK);
                if frame < 170 && frame % 9 < 2 {
                    for &part in still {
                        picture = picture.with_rectangle(part, WHITE);
                    }
                }
                let patch = frame
                    .checked_sub(60)
                    .filter(|at| *at < 28 && at / 4 % 2 == 0)
                    .and_then(patch);
                match patch {
                    Some(patch) => picture.with_rectangle(patch, WHITE),
                    None => picture,
                }
            })
            .collect();
        let path = directory.join(name);
        write_apng(&path, 50, pictures.iter());
        path
    };
    let named = "every failure rests on the stricter side";
    let left: &[Rectangle] = &[(0, 0, 115, 200)];
    let sides: &[Rectangle] = &[(0, 0, 90, 120), (310, 0, 90, 120)];
    let clips = [
        (video("left.apng", left, |_| None), true),
        // The patch moves down on the right.
        (
            video("beside.apng", left, |at| Some((128, 4 * at, 272, 77))),
            false,
        ),
        (video("sides.apng", sides, |_| None), true),
        // The patch starts between the sides, and grows as it moves out below them.
        (
            video("out.apng", sides, |at| Some((96, 2 * at, 208, at + 104))),
            false,
        ),
    ];
    for (path, names) in clips {
        let (code, report, html, summary) = run(&directory, &path, &["--rule-set", "ofcom-2017"]);

        // The patch moves during a failure of the part, so no failure is listed for it.
        assert_eq!(code, Some(1), "{summary}");
        let entry = rule_set(&report, "ofcom-2017");
        for failure in entry["failures"].as_array().expect("a list") {
            assert_eq!(failure["limit"]["type"], "flash_limit", "{failure}");
            assert_eq!(
                failure["rests_on"],
                serde_json::json!(["nine-frames-are-360-ms"])
            );
        }
        let words = summary.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words.contains(named), names, "{summary}");
        assert_eq!(html.contains("class=\"stricter-side\""), names, "{html}");
    }
}

#[test]
fn a_flash_that_moves_across_the_picture_fails_and_says_so_in_every_report() {
    let directory = scratch("a_flash_that_moves_across_the_picture");
    // A patch over 30% of the frame changes at every second frame, 15 times a second, and moves
    // its width in ten frames, so no pixel sees more than six changes. A second of black keeps
    // the loop's next pass apart.
    let pictures: Vec<Picture> = (0..23 + 31)
        .map(|frame| {
            let lit = frame < 23 && frame / 2 % 2 == 0;
            let frame = frame.min(23);
            let shown = if lit { WHITE } else { BLACK };
            Picture::filled(200, 100, BLACK).with_rectangle((6 * frame, 0, 60, 100), shown)
        })
        .collect();
    let video = directory.join("moving.apng");
    write_apng(&video, 30, pictures.iter());

    let (code, report, html, summary) = run(&directory, &video, &["--rule-set", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(entry["verdict_under_lenient_readings"], "pass");
    let failure = &entry["failures"][0];
    assert_eq!(failure["kind"], "luminance_flash");
    assert_eq!(failure["limit"]["type"], "moving_flashes", "{failure}");
    assert_eq!(failure["area"]["share"], 0.3);
    assert_eq!(failure["measurements"][0]["measured"], 7);
    assert_eq!(failure["measurements"][0]["limit"], 6);
    assert_eq!(
        failure["rests_on"],
        serde_json::json!(["a-flash-that-moves-counts"])
    );
    // The other readings are read on the counts of single pixels, which found nothing.
    let not_evaluated = failure["lenient_readings_not_evaluated"].to_string();
    assert!(
        not_evaluated.contains("runs-in-a-half-open-second"),
        "{failure}"
    );
    assert!(
        html.contains("Limit: flashes that move across the picture"),
        "{html}"
    );
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "luminance flashes");
    assert!(
        words.starts_with("luminance flashes (moving): 7+ transitions a second"),
        "{summary}"
    );
    // The text does not say whether each change must be in the same place, so the verdict names
    // the stricter side.
    let side = "very failure rests on the stricter side seizurecheck takes where the text is \
                silent: a flash that moves across the picture counts as one flash \
                (a-flash-that-moves-counts)";
    let words = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains(side), "{summary}");
    assert!(html.contains(side), "{html}");

    // The rule sets that measure a window report the whole window, not the cells it was read on.
    let windowed = [
        "--rule-set",
        "wcag-2-2-sc-2-3-1",
        "--rule-set",
        "trace-2024",
    ];
    let (code, report, _, summary) = run(&directory, &video, &windowed);

    assert_eq!(code, Some(1), "{summary}");
    for id in ["wcag-2-2-sc-2-3-1", "trace-2024"] {
        let failure = &rule_set(&report, id)["failures"][0];
        assert_eq!(failure["limit"]["type"], "moving_flashes", "{failure}");
    }
}

#[test]
fn a_red_flash_that_moves_across_the_picture_fails_and_says_so_in_every_report() {
    let directory = scratch("a_red_flash_that_moves_across_the_picture");
    // The patch of the test above on a grey as bright as the red, so no luminance changes.
    let (red, grey) = ([255, 0, 0], [127, 127, 127]);
    let pictures: Vec<Picture> = (0..23 + 31)
        .map(|frame| {
            let lit = frame < 23 && frame / 2 % 2 == 0;
            let frame = frame.min(23);
            let shown = if lit { red } else { grey };
            Picture::filled(200, 100, grey).with_rectangle((6 * frame, 0, 60, 100), shown)
        })
        .collect();
    let video = directory.join("moving-red.apng");
    write_apng(&video, 30, pictures.iter());
    let ids = [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "iso-9241-391-2016",
        "nhk-jba-2020",
        "wcag-2-2-sc-2-3-1",
        "trace-2024",
    ];
    let all: Vec<&str> = ids.iter().flat_map(|id| ["--rule-set", id]).collect();

    let (code, report, html, summary) = run(&directory, &video, &all);

    assert_eq!(code, Some(1), "{summary}");
    for id in ids {
        let failures = rule_set(&report, id)["failures"].as_array().unwrap();
        assert!(!failures.is_empty(), "{id}: {summary}");
        for failure in failures {
            assert_eq!(failure["kind"], "red_flash", "{id}: {failure}");
            assert_eq!(failure["limit"]["type"], "moving_flashes", "{failure}");
            assert_eq!(failure["measurements"][0]["limit"], 6, "{id}: {failure}");
        }
    }
    assert!(
        html.contains("Limit: flashes that move across the picture"),
        "{html}"
    );
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "red flashes");
    assert!(
        words.starts_with("red flashes (moving): 7+ transitions a second"),
        "{summary}"
    );
}

#[test]
fn a_moving_flash_over_nhk_jba_names_the_limit_it_broke() {
    let directory = scratch("a_moving_flash_over_nhk_jba_names_the_limit_it_broke");
    // The patch of the test above. A strong flash is over the limit of 6 from its seventh change.
    // A weak one, 27 cd/m2 each time, has the relaxed tier up to its tenth.
    for (name, (dark, bright), changes, limit) in [
        ("strong", (BLACK, WHITE), 7, Some(6)),
        ("weak", (DIM, LESS_DIM), 10, None),
        ("weak and fast", (DIM, LESS_DIM), 11, Some(10)),
    ] {
        let pictures: Vec<Picture> = (0..2 * changes + 33)
            .map(|frame| {
                let lit = (frame / 2).min(changes) % 2 == 1;
                let left = 6 * frame.min(2 * changes + 1);
                let shown = if lit { bright } else { dark };
                Picture::filled(200, 100, dark).with_rectangle((left, 0, 60, 100), shown)
            })
            .collect();
        let video = directory.join(format!("{name}.apng"));
        write_apng(&video, 30, pictures.iter());

        let (code, report, _, summary) = nhk_jba(&directory, &video);

        let entry = rule_set(&report, "nhk-jba-2020");
        let Some(limit) = limit else {
            assert_eq!(code, Some(0), "{name}: {summary}");
            assert_eq!(entry["warnings"][0]["kind"], "relaxed_tier", "{name}");
            continue;
        };
        assert_eq!(code, Some(1), "{name}: {summary}");
        let failure = &entry["failures"][0];
        assert_eq!(failure["limit"]["type"], "moving_flashes", "{failure}");
        assert_eq!(failure["clause"], "rule 1 (3)", "{name}");
        assert_eq!(failure["measurements"][0]["measured"], changes, "{name}");
        assert_eq!(failure["measurements"][0]["limit"], limit, "{name}");
    }
}

#[test]
fn a_failure_that_remains_names_the_decoders_interpretations_it_can_still_rest_on() {
    let directory = scratch("a_failure_that_remains_names_the_decoders_interpretations");
    // 8 frames apart are less than 9 frames under either reading of Ofcom's allowance. The
    // decoder repeats an animated image as a loop, a reading seizurecheck does not evaluate.
    let path = flashes_apart(&directory, 8);

    let (code, report, html, summary) = run(&directory, &path, &["--rule-set", "ofcom-2017"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "ofcom-2017");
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
    let not_evaluated = "seizurecheck does not evaluate the lenient readings of these \
                         interpretations, so the failure can still rest on one of them: ";
    let named = "the animated image analysed as a loop (animated-image-repeated-as-a-loop).";
    assert!(html.contains(not_evaluated), "{html}");
    assert!(html.contains(named), "{html}");
    assert!(!summary.contains(not_evaluated), "{summary}");
    // The failure rests on no reading alone, so the verdict names none.
    assert!(!summary.contains("every failure rests on"), "{summary}");
    assert!(!html.contains("stricter-side"), "{html}");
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

    let (code, report, html, summary) = run(&directory, &video, &["--rule-set", "itu-r-bt1702-3"]);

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
             {MOTION_COUNTS_AS_FLASHING_IN_HTML}</p>"
        )),
        "{html}"
    );
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "luminance flashes");
    assert!(words.contains(MOTION_NOTE), "{summary}");
    assert!(!summary.contains(MOTION_COUNTS_AS_FLASHING), "{summary}");
}

/// What the summary says after the values of a failure whose transitions are all balanced.
const MOTION_NOTE: &str = "100% of the transitions of this failure are balanced: it may be a \
     false alarm if motion alone made them, real if an area flashes; they count as flashing either \
     way, and the report's stills show which";

/// Square dots of 2 pixels in a checkerboard, black on white, or white on black when
/// `inverted`. The dots are bold text: they cover half of the frame and half of every box of 4
/// pixels a side, the box of balanced transitions on this frame.
fn text_on_its_background(inverted: bool) -> Picture {
    let mut picture = whole(if inverted { BLACK } else { WHITE });
    let ink = if inverted { WHITE } else { BLACK };
    for top in (0..HEIGHT).step_by(2) {
        for left in (0..WIDTH).step_by(2) {
            if (left / 2 + top / 2) % 2 == 0 {
                picture = picture.with_rectangle((left, top, 2, 2), ink);
            }
        }
    }
    picture
}

#[test]
fn text_that_flashes_against_its_background_carries_the_note_in_every_report() {
    let directory = scratch("text_that_flashes_against_its_background");
    // The text turns from black to white while its background turns from white to black, 4
    // times per second. Every pixel flashes, and in every box as many turn brighter as darker.
    let video = flashes(
        &directory,
        "text.apng",
        (
            &text_on_its_background(false),
            &text_on_its_background(true),
        ),
        8,
        11,
        16,
    );

    let (code, report, html, summary) = run(&directory, &video, &["--rule-set", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "itu-r-bt1702-3");
    assert_eq!(entry["verdict"], "fail");
    let failure = &entry["failures"][0];
    assert_eq!(failure["balanced_transitions"]["share"], 1, "{failure}");
    assert_eq!(
        failure["interpretations"],
        serde_json::json!(["motion-counts-as-flashing"])
    );
    let listed = entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|interpretation| interpretation["id"] == "motion-counts-as-flashing")
        .unwrap_or_else(|| panic!("the rule set does not list the interpretation: {entry}"));
    assert_eq!(listed["title"], MOTION_COUNTS_AS_FLASHING);
    assert!(
        html.contains(&format!(
            "100% of the transitions of this failure are balanced. \
             {MOTION_COUNTS_AS_FLASHING_IN_HTML}"
        )),
        "{html}"
    );
    // Inside the HTML report the stills are those of the report itself.
    assert!(!html.contains("the HTML report"), "{html}");
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "luminance flashes");
    assert!(words.contains(MOTION_NOTE), "{summary}");
}

/// What the summary says after the values when no HTML report was written, so no stills exist.
const MOTION_NOTE_WITHOUT_REPORT: &str = "100% of the transitions of this failure are balanced: \
     it may be a false alarm if motion alone made them, real if an area flashes; they count as \
     flashing either way; run again with --html PATH to write the report whose stills show which";

/// The flashing video whose failure may come from motion, as the tests of the motion note use it.
fn lights_in_turn(directory: &Path) -> PathBuf {
    flashes(
        directory,
        "lights.apng",
        (&lights(0), &lights(1)),
        8,
        11,
        16,
    )
}

#[test]
fn the_motion_note_points_at_the_stills_of_the_automatic_report() {
    let directory = scratch("the_motion_note_points_at_the_stills_of_the_automatic_report");
    let video = lights_in_turn(&directory);
    let json_path = directory.join("report.json");

    // No --html and no --no-html: the run writes its automatic HTML report.
    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--json".as_ref(),
        json_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "luminance flashes");
    assert!(words.contains(MOTION_NOTE), "{summary}");
    assert!(!summary.contains("--html PATH"), "{summary}");
}

#[test]
fn without_an_html_report_the_motion_note_says_how_to_get_the_stills() {
    let directory = scratch("without_an_html_report_the_motion_note_says_how_to_get_the_stills");
    let video = lights_in_turn(&directory);
    let json_path = directory.join("report.json");

    let output = seizurecheck([
        "--rule-set".as_ref(),
        "itu-r-bt1702-3".as_ref(),
        "--no-html".as_ref(),
        "--json".as_ref(),
        json_path.as_os_str(),
        video.as_os_str(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let summary = stdout(&output);
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "luminance flashes");
    assert!(words.contains(MOTION_NOTE_WITHOUT_REPORT), "{summary}");
    assert!(
        !summary.contains("the report's stills show which"),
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

    let (code, report, html, summary) = run(&directory, &video, &["--rule-set", "itu-r-bt1702-3"]);

    assert_eq!(code, Some(1), "{summary}");
    let entry = rule_set(&report, "itu-r-bt1702-3");
    let failure = &entry["failures"][0];
    assert_eq!(failure["balanced_transitions"]["balanced"], 0, "{failure}");
    assert_eq!(failure["balanced_transitions"]["share"], 0);
    assert_eq!(failure["interpretations"], serde_json::json!([]));
    for text in [&html, &summary] {
        assert!(!text.contains("are balanced"), "{text}");
    }
}

/// The example of issue 448: a flash just under a quarter of the frame passes the rule sets that
/// measure the whole frame, and every report says how large it was and when. The seventh change of
/// the box comes on the eighth of 12 frames a second, 7/12 s after the first.
#[test]
fn a_pass_says_how_large_a_flash_came_within_the_area_limit() {
    let directory = scratch("a_pass_says_how_large_a_flash_came");
    let broadcast = [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "iso-9241-391-2016",
        "nhk-jba-2020",
    ];
    let selected = broadcast.join(",");
    // On a screen this far away the box is not large in the view.
    let options = [
        "--rule-set",
        &selected,
        "--screen",
        "20in",
        "--distance",
        "3m",
    ];
    // 32 x 17 of 64 x 36 pixels are 23.61% of the frame.
    let boxed = whole(BLACK).with_rectangle((0, 0, 32, 17), WHITE);
    let video = flashes(&directory, "box.apng", (&whole(BLACK), &boxed), 12, 13, 24);

    let (code, report, html, summary) = run(&directory, &video, &options);

    assert_eq!(code, Some(0), "{summary}");
    for id in broadcast {
        let entry = rule_set(&report, id);
        assert_eq!(entry["warnings"], serde_json::json!([]), "{id}");
        let areas = entry["largest_flash_areas"].as_array().expect("a list");
        assert_eq!(areas.len(), 1, "{id}: {areas:?}");
        assert_eq!(areas[0]["kind"], "luminance_flash");
        let (numerator, denominator) = (
            areas[0]["at"]["numerator"].as_u64().expect("a number"),
            areas[0]["at"]["denominator"].as_u64().expect("a number"),
        );
        assert_eq!(12 * numerator, 7 * denominator, "{id}: {areas:?}");
        assert_eq!(areas[0]["area"]["pixels"], 544);
        assert_eq!(areas[0]["area"]["limit"], 0.25);
    }
    let sentence = "Largest area of luminance flashes within the area limit: 23.6% of the frame \
                    (the area limit is 25%) at 0:00.58.";
    assert_eq!(html.matches(sentence).count(), broadcast.len(), "{html}");
    let line = "0:00.58  largest luminance flash area: 23.6% of the frame (limit 25%)";
    assert_eq!(summary.matches(line).count(), broadcast.len(), "{summary}");

    let still = flashes(
        &directory,
        "still.apng",
        (&whole(BLACK), &whole(BLACK)),
        12,
        13,
        24,
    );
    let (code, report, html, summary) = run(&directory, &still, &[]);
    assert_eq!(code, Some(0), "{summary}");
    for id in broadcast {
        assert_eq!(
            rule_set(&report, id)["largest_flash_areas"],
            serde_json::json!([])
        );
    }
    // These two do not measure it, so an empty list would claim too much.
    for id in ["wcag-2-2-sc-2-3-1", "trace-2024"] {
        assert_eq!(
            rule_set(&report, id).get("largest_flash_areas"),
            Some(&serde_json::Value::Null),
            "{id}"
        );
    }
    for text in [&html, &summary] {
        assert!(!text.to_lowercase().contains("largest area of"), "{text}");
        assert!(!text.contains("flash area:"), "{text}");
    }
}

/// A flash over a tenth of the frame is within the area limit and draws a warning on the screen
/// assumed, with how much of the view it covers. On a small screen far away it draws none.
#[test]
fn a_flash_within_the_area_limit_that_is_large_in_the_view_draws_a_warning() {
    let directory = scratch("a_flash_large_in_the_view");
    let broadcast = [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "iso-9241-391-2016",
        "nhk-jba-2020",
    ];
    let selected = broadcast.join(",");
    // 16 x 15 of 64 x 36 pixels are 10.4% of a frame that covers 16/81 sr of the view. The box
    // flashes in three bursts.
    let boxed = whole(BLACK).with_rectangle((0, 0, 16, 15), WHITE);
    let video = flashes(&directory, "box.apng", (&whole(BLACK), &boxed), 12, 13, 24);

    let (code, report, html, summary) = run(&directory, &video, &["--rule-set", &selected]);

    assert_eq!(code, Some(0), "{summary}");
    for id in broadcast {
        let warnings = rule_set(&report, id)["warnings"]
            .as_array()
            .expect("a list");
        assert_eq!(warnings.len(), 3, "{id}: {warnings:?}");
        assert_eq!(warnings[0]["kind"], "large_in_view", "{id}");
        let start = &warnings[0]["start"];
        assert_eq!(
            12 * start["numerator"].as_u64().expect("a number"),
            7 * start["denominator"].as_u64().expect("a number"),
            "{id}"
        );
        assert_eq!(warnings[0]["area"]["pixels"], 240, "{id}");
        assert_eq!(warnings[0]["area"]["limit"], 0.25, "{id}");
        assert_eq!(
            warnings[0]["solid_angle"],
            serde_json::json!({ "steradians": 0.020_577, "limit_steradians": 0.006 }),
            "{id}"
        );
    }
    let sentence = "it covers 0.021 sr of the view";
    assert_eq!(
        html.matches(sentence).count(),
        3 * broadcast.len(),
        "{html}"
    );
    let (_, words) = row_of(&summary, "ITU-R BT.1702-3", "warning: ");
    assert!(
        words.starts_with(
            "warning: large flash within the area limit, on 10.4% of the frame (limit 25%), \
             0.021 sr of the view (over 0.006); changes no verdict"
        ),
        "{summary}"
    );
    // The warning gives the area already.
    assert!(
        !summary.contains("largest luminance flash area"),
        "{summary}"
    );

    // The box covers 0.00968 sr of the view from 1 m, 0.00213 sr from 2133.6 mm and less from 3 m. A
    // range takes its nearest distance.
    for (distance, steradians) in [
        ("2133.6mm", None),
        ("2133.6mm..3m", None),
        ("1m..2133.6mm", Some(0.009_678)),
    ] {
        let options = [
            "--rule-set",
            &selected,
            "--screen",
            "406.4x304.8mm",
            "--distance",
            distance,
        ];
        let (code, report, html, summary) = run(&directory, &video, &options);
        assert_eq!(code, Some(0), "{summary}");
        for id in broadcast {
            let warnings = rule_set(&report, id)["warnings"]
                .as_array()
                .expect("a list");
            assert_eq!(
                warnings.len(),
                steradians.map_or(0, |_| 3),
                "{id} from {distance}"
            );
            for warning in warnings {
                assert_eq!(
                    warning["solid_angle"]["steradians"].as_f64(),
                    steradians,
                    "{id}"
                );
            }
        }
        assert_eq!(
            html.contains("from the nearest distance this report assumes, it covers 0.01 sr of"),
            steradians.is_some(),
            "{distance}"
        );
    }
}

/// A failure says how many transitions its flashing had, so that a reader can tell a flash just
/// over the limit from a strobe.
#[test]
fn a_failure_says_how_far_over_the_limit_its_flashing_went() {
    let directory = scratch("a_failure_says_how_far_over_the_limit");
    let ids = [
        "itu-r-bt1702-3",
        "ofcom-2017",
        "iso-9241-391-2016",
        "nhk-jba-2020",
        "wcag-2-2-sc-2-3-1",
        "trace-2024",
    ];
    let selected = ids.join(",");
    for (flashes, transitions) in [(4, 8_u64), (8, 16), (12, 24)] {
        let path = directory.join(format!("{flashes}-flashes.apng"));
        let frames: Vec<Picture> = (0_u64..150)
            .map(|frame| {
                // Two seconds of flashes at 50 frames per second.
                let changes = (frame * transitions).div_ceil(50).min(2 * transitions);
                whole(if changes % 2 == 0 { BLACK } else { WHITE })
            })
            .collect();
        write_apng(&path, 50, frames.iter());

        let (code, report, html, summary) = run(&directory, &path, &["--rule-set", &selected]);

        assert_eq!(code, Some(1), "{summary}");
        for id in ids {
            let entry = rule_set(&report, id);
            let failure = entry["failures"]
                .as_array()
                .expect("a list")
                .iter()
                .find(|failure| failure["kind"] == "luminance_flash")
                .unwrap_or_else(|| panic!("{id} finds no flash: {entry}"));
            let measured = &failure["measurements"][0];
            assert_eq!(
                (&measured["quantity"], &measured["measured"]),
                (&"transitions_in_one_second".into(), &transitions.into()),
                "{id}: {measured}"
            );
            assert_eq!(measured["lower_bound"], false, "{id}");
            let highest = entry["transition_counts"]
                .as_array()
                .expect("a list")
                .iter()
                .filter(|stretch| stretch["kind"] == "luminance_flash")
                .filter_map(|stretch| stretch["count"].as_u64())
                .max();
            assert_eq!(highest, Some(transitions), "{id}");
        }
        assert!(
            summary.contains(&format!("{transitions} transitions a second (max 6)")),
            "{summary}"
        );
        assert!(!summary.contains("+ transitions"), "{summary}");
        assert!(
            html.contains(&format!("{transitions} transitions in one second")),
            "{flashes}"
        );
        assert!(
            html.contains(&format!("Highest count: {transitions} ")),
            "{flashes}"
        );
    }
}

/// The verdict of ITU-R BT.1702-3 on `video` under `options`, its stationary pattern, if any,
/// and whether the verdict names the picture as stretched to square pixels.
fn itu_pattern(directory: &Path, video: &Path, options: &[&str]) -> (String, Option<Value>, bool) {
    let (_, report, _, _) = run(directory, video, options);
    let entry = rule_set(&report, "itu-r-bt1702-3");
    let pattern = failures(entry, "pattern_area")
        .into_iter()
        .find(|failure| failure["kind"] == "stationary_pattern")
        .cloned();
    let stretched = entry["interpretations"]
        .as_array()
        .expect("a list")
        .iter()
        .any(|interpretation| interpretation["id"] == "picture-stretched-to-square-pixels");
    (
        entry["verdict"].as_str().expect("a verdict").to_owned(),
        pattern,
        stretched,
    )
}

/// Fine vertical stripes of HDV, 1440 x 1080 pixels of 4:3 shown as 1920 x 1080: two columns
/// light and one dark, seen from a stated 3.2 picture heights. As stored, a period of 3 pixels is
/// 20.1 cycles per degree, finer than the band. A player shows each period 4 pixels wide, 15.08
/// cycles per degree, inside it. The default band starts at 3 picture heights, where 3 pixels
/// already count, so only a stated distance shows the difference. Why the picture is stretched:
/// `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`.
#[test]
fn fine_stripes_of_pixels_wider_than_square_are_measured_as_shown() {
    let directory = scratch("fine_stripes_of_pixels_wider_than_square_are_measured_as_shown");
    let wide = fixture("fine-stripes-of-pixels-4-3.nut");
    let square = fixture("fine-stripes-of-pixels-1-1.nut");
    let stated = ["--screen", "480x270mm", "--distance", "864mm"];

    let (verdict, pattern, stretched) = itu_pattern(&directory, &wide, &stated);
    assert_eq!((verdict.as_str(), stretched), ("fail", true));
    let period = &pattern.expect("a stationary pattern")["pattern"]["shortest_period"];
    assert_eq!(period["pixels"].as_f64(), Some(4.0), "{period}");
    assert_eq!(
        period["cycles_per_degree"].as_f64(),
        Some(15.08),
        "{period}"
    );

    assert_eq!(
        itu_pattern(&directory, &square, &stated),
        ("pass".to_owned(), None, false)
    );
}

/// The stripes of HDV above with each of the three columns dark, over the whole picture. Which columns
/// are shown twice must not decide whether they are one pattern:
/// `docs/adr/0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md`.
#[test]
fn fine_stripes_fail_whichever_column_is_dark() {
    let directory = scratch("fine_stripes_fail_whichever_column_is_dark");
    for name in [
        "fine-stripes-of-pixels-4-3-first-column-dark.mp4",
        "fine-stripes-of-pixels-4-3-second-column-dark.mp4",
        "fine-stripes-of-pixels-4-3.nut",
    ] {
        let (code, report, _, summary) = run(&directory, &fixture(name), &[]);
        assert_eq!(code, Some(1), "{name}: {summary}");
        for id in [
            "iso-9241-391-2016",
            "itu-r-bt1702-3",
            "ofcom-2017",
            "nhk-jba-2020",
        ] {
            let entry = rule_set(&report, id);
            assert_eq!(entry["verdict"], "fail", "{name} {id}: {summary}");
            let kinds: Vec<_> = failures(entry, "pattern_area")
                .into_iter()
                .map(|failure| failure["kind"].clone())
                .collect();
            assert_eq!(kinds, ["stationary_pattern"], "{name} {id}");
        }
    }
}

/// Fine stripes that slant are one pattern only while the repeated rows and columns lie at even
/// distances: `docs/adr/0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md`.
#[test]
fn fine_stripes_that_slant_fail_where_lines_are_repeated() {
    let directory = scratch("fine_stripes_that_slant_fail_where_lines_are_repeated");
    for name in [
        "fine-slanted-stripes-of-pixels-4-3.mp4",
        "h264-slanted-stripes-before-larger-pictures.h264",
    ] {
        let (code, report, _, summary) = run(&directory, &fixture(name), &[]);
        assert_eq!(code, Some(1), "{name}: {summary}");
        assert_eq!(report["video"]["width"], 480, "{name}");
        assert_eq!(report["video"]["height"], 270, "{name}");
        for id in [
            "iso-9241-391-2016",
            "itu-r-bt1702-3",
            "ofcom-2017",
            "nhk-jba-2020",
        ] {
            let entry = rule_set(&report, id);
            assert_eq!(entry["verdict"], "fail", "{name} {id}: {summary}");
            let kinds: Vec<_> = failures(entry, "pattern_area")
                .into_iter()
                .map(|failure| failure["kind"].clone())
                .collect();
            assert_eq!(kinds, ["stationary_pattern"], "{name} {id}");
        }
    }
}

/// Coarse vertical stripes of 720 x 480 pixels of 10:11, shown as 720 x 528, 88 pixels a pair,
/// on a picture 480 by 270 mm seen from 1 m. The picture as shown is taller, so each pixel is
/// smaller on the screen: along a scan line the coarse end of the band lies at 90.08 pixels a
/// pair as shown and at 81.89 as stored, and the stripes count only as shown.
#[test]
fn coarse_stripes_of_pixels_narrower_than_square_are_measured_as_shown() {
    let directory = scratch("coarse_stripes_of_pixels_narrower_than_square_are_measured_as_shown");
    let narrow = fixture("coarse-stripes-of-pixels-10-11.nut");
    let square = fixture("coarse-stripes-of-pixels-1-1.nut");
    let far = ["--screen", "480x270mm", "--distance", "1000mm"];

    let (verdict, pattern, stretched) = itu_pattern(&directory, &narrow, &far);
    assert_eq!((verdict.as_str(), stretched), ("fail", true));
    let period = &pattern.expect("a stationary pattern")["pattern"]["shortest_period"];
    let pixels = period["pixels"].as_f64().expect("a period in pixels");
    assert!((81.89..90.08).contains(&pixels), "{period}");

    assert_eq!(
        itu_pattern(&directory, &square, &far),
        ("pass".to_owned(), None, false)
    );
}

/// Columns one pixel wide in square pixels or in pixels of 4:3, before larger grey pictures whose
/// pixels are not square. Enlarging the columns first and making them square after rounds twice and
/// makes neighbouring pairs too unequal for a pattern. Why it takes one step:
/// `docs/adr/0563-pictures-of-another-size-are-enlarged-to-the-largest-picture-of-the-video.md`.
#[test]
fn fine_stripes_before_a_larger_picture_of_other_pixels_still_fail() {
    let directory = scratch("fine_stripes_before_a_larger_picture_of_other_pixels_still_fail");
    for (name, size) in [
        (
            "h264-columns-of-480x270-before-640x540.h264",
            (960, 540, "3:2"),
        ),
        (
            "h264-columns-of-360x270-before-480x360.h264",
            (640, 360, "4:3"),
        ),
    ] {
        let video = fixture(name);
        // The first range ends before the size changes, so the columns are read on their own.
        for (range, whole) in [(&["--to", "0.7"][..], None), (&[], Some(size))] {
            let options = [&["--rule-set", "itu-r-bt1702-3"], range].concat();
            let (_, report, _, summary) = run(&directory, &video, &options);
            let entry = rule_set(&report, "itu-r-bt1702-3");
            assert_eq!(entry["verdict"], "fail", "{name} {range:?}: {summary}");
            assert_eq!(
                failures(entry, "pattern_area")[0]["kind"],
                "stationary_pattern",
                "{name} {range:?}"
            );
            if let Some((width, height, shape)) = whole {
                assert_eq!(report["video"]["width"], width, "{name}");
                assert_eq!(report["video"]["height"], height, "{name}");
                let title = |id: &str| {
                    entry["interpretations"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|interpretation| interpretation["id"] == id)
                        .and_then(|interpretation| interpretation["title"].as_str())
                        .unwrap_or_else(|| panic!("{name} does not list {id}"))
                };
                let enlarged = title("pictures-of-another-size-enlarged");
                assert!(enlarged.contains("10 frames were enlarged"), "{enlarged}");
                let square = title("picture-stretched-to-square-pixels");
                assert!(
                    square.contains(&format!("a pixel shape of {shape},")),
                    "{square}"
                );
            }
        }
    }
}

/// A flash in every second row or column of the top 60 % of the picture covers 30 % of it, above the
/// 25 % that ITU-R allows. The picture is shown with half as many rows or columns again. With every
/// second one repeated, the flash would cover a fifth of it or two fifths. Why:
/// `docs/adr/0612-repeated-rows-and-columns-keep-the-share-of-single-lines.md`.
#[test]
fn a_flash_in_every_second_line_keeps_its_share_where_lines_are_repeated() {
    let directory =
        scratch("a_flash_in_every_second_line_keeps_its_share_where_lines_are_repeated");
    for name in [
        "h264-flash-in-every-second-row-before-larger-pictures.h264",
        "h264-flash-in-every-second-column-of-pixels-3-2.h264",
    ] {
        let options = ["--rule-set", "itu-r-bt1702-3"];
        let (code, report, _, summary) = run(&directory, &fixture(name), &options);
        assert_eq!(code, Some(1), "{name}: {summary}");
        assert_eq!(report["video"]["width"], 1920, "{name}");
        assert_eq!(report["video"]["height"], 1080, "{name}");
        let failures = failures(rule_set(&report, "itu-r-bt1702-3"), "flash_limit");
        let share = failures[0]["area"]["share"].as_f64().expect("a share");
        assert!((0.299..0.301).contains(&share), "{name}: {share}");
    }
}

/// The names of the rule sets that a report says failed.
fn failed(report: &Value) -> Vec<&str> {
    report["rule_sets"]
        .as_array()
        .expect("the rule sets")
        .iter()
        .filter(|entry| entry["verdict"] == "fail")
        .map(|entry| entry["id"].as_str().expect("a name"))
        .collect()
}

/// Each part of a file whose picture changes from portrait to landscape, or back, gets the verdicts it
/// has on its own. A block that covers a quarter of the window of WCAG and Trace covers 7 % of its
/// picture. Stretched to the frame, the small block would cover that much too. The top 30 % of the
/// portrait picture would be 10 % of the frame with black beside it. Why:
/// `docs/adr/0613-a-video-whose-shape-changes-is-measured-in-frames-of-the-shape-of-the-screen.md`.
#[test]
fn a_flash_in_a_portrait_part_counts_before_and_after_a_landscape_one() {
    const WINDOWS: [&str; 2] = ["wcag-2-2-sc-2-3-1", "trace-2024"];
    const ALL: [&str; 6] = [
        "wcag-2-2-sc-2-3-1",
        "trace-2024",
        "iso-9241-391-2016",
        "itu-r-bt1702-3",
        "ofcom-2017",
        "nhk-jba-2020",
    ];
    let directory = scratch("a_flash_in_a_portrait_part_counts_before_and_after_a_landscape_one");
    let read = |name: &str| fs::read(fixture(name)).expect("read the fixture");
    let landscape = read("h264-landscape-black.h264");
    let in_other_colours = read("h264-bt601-landscape-black.h264");
    for (part, failing) in [
        ("block", &WINDOWS[..]),
        ("small-block", &[]),
        ("top-part", &ALL),
    ] {
        let portrait = read(&format!("h264-portrait-with-a-flash-in-its-{part}.h264"));
        for (order, parts) in [
            ("alone", vec![&portrait]),
            ("first", vec![&portrait, &landscape]),
            ("last", vec![&landscape, &portrait]),
            // The colours change with the shape.
            ("first in its colours", vec![&portrait, &in_other_colours]),
            ("last in its colours", vec![&in_other_colours, &portrait]),
        ] {
            let video = directory.join(format!("{part}-{order}.h264"));
            let bytes: Vec<u8> = parts.into_iter().flatten().copied().collect();
            fs::write(&video, bytes).expect("write the video");
            let (_, report, html, summary) = run(&directory, &video, &[]);
            assert_eq!(failed(&report), failing, "{part} {order}: {summary}");
            if order != "alone" {
                // From a second before the change of the shape to a second after it.
                let range = ["--from", "1", "--to", "3"];
                let (_, report, _, summary) = run(&directory, &video, &range);
                assert_eq!(
                    failed(&report),
                    failing,
                    "{part} {order}, a range: {summary}"
                );
            }
            // Drawn at one size, the pictures keep the verdicts of the part drawn at that size.
            let page = ["--shown-at", "1920x1080px"];
            let (_, report, _, summary) = run(&directory, &video, &page);
            // The small block is 315 by 100 CSS pixels there: above a quarter of the window of WCAG, and
            // below that of Trace.
            let on_the_page = match part {
                "small-block" => &["wcag-2-2-sc-2-3-1"][..],
                _ => failing,
            };
            assert_eq!(
                failed(&report),
                on_the_page,
                "{part} {order}, a page: {summary}"
            );
            let size = if order == "alone" {
                (360, 640)
            } else {
                (1137, 640)
            };
            assert_eq!(report["video"]["width"], size.0, "{part} {order}");
            assert_eq!(report["video"]["height"], size.1, "{part} {order}");
            // WCAG and Trace read the file in other frames than the rest, and their failures have marked
            // pictures too.
            let marked = html.contains("in white:");
            assert_eq!(marked, !failing.is_empty(), "{part} {order}");
            // The maps of the two kinds of frames can't share the picture below them.
            let has_a_frame = html.contains(", over the darkened frame at");
            assert_eq!(has_a_frame, order == "alone", "{part} {order}");
        }
    }
}

/// The window of a picture of 360 by 640 pixels is a quarter full above 7,663.75 of them, and it stays so
/// in the frames of a file whose shape changes.
#[test]
fn a_portrait_part_keeps_the_exact_area_limit_of_wcag_beside_a_landscape_one() {
    let directory =
        scratch("a_portrait_part_keeps_the_exact_area_limit_of_wcag_beside_a_landscape_one");
    let read = |name: &str| fs::read(fixture(name)).expect("read the fixture");
    let landscape = read("h264-landscape-black.h264");
    for (pixels, verdict) in [(7663, "pass"), (7665, "fail")] {
        let part = read(&format!(
            "h264-portrait-with-a-flash-in-its-block-of-{pixels}-pixels.h264"
        ));
        for (order, bytes) in [
            ("alone", part.clone()),
            ("first", [&part[..], &landscape].concat()),
            ("last", [&landscape[..], &part].concat()),
        ] {
            let video = directory.join(format!("{pixels}-{order}.h264"));
            fs::write(&video, bytes).expect("write the video");
            let (_, report, _, summary) =
                run(&directory, &video, &["--rule-set", "wcag-2-2-sc-2-3-1"]);
            let entry = rule_set(&report, "wcag-2-2-sc-2-3-1");
            assert_eq!(entry["verdict"], verdict, "{pixels} {order}: {summary}");
        }
    }
}

/// The names of the rule sets that fail `parts`, joined to one H.264 stream, with the report and the
/// summary.
fn failed_when_joined(directory: &Path, parts: &[&str]) -> (Vec<String>, Value, String) {
    let video = directory.join(format!("{}.h264", parts.join("-and-")));
    let bytes: Vec<u8> = parts
        .iter()
        .flat_map(|part| fs::read(fixture(&format!("h264-{part}.h264"))).expect("read the part"))
        .collect();
    fs::write(&video, bytes).expect("write the video");
    let (_, report, _, summary) = run(directory, &video, &[]);
    let failed = report["rule_sets"]
        .as_array()
        .unwrap_or_else(|| panic!("{parts:?} has rule sets: {summary}"))
        .iter()
        .filter(|entry| entry["verdict"] == "fail")
        .map(|entry| entry["id"].as_str().expect("a name").to_owned())
        .collect();
    (failed, report, summary)
}

/// Seven changes between black and grey in 0.8 seconds fail every rule set, also where the colours of the
/// video change after the third. Each half passes on its own. Why:
/// `docs/adr/0614-a-video-whose-colour-tags-change-is-measured-once-in-each-description.md`.
#[test]
fn a_flash_across_a_change_of_the_colours_fails_every_rule_set() {
    let directory = scratch("a_flash_across_a_change_of_the_colours_fails_every_rule_set");
    let (sd, hd) = ("bt601-flash-of-grey", "bt709-flash-of-grey");
    for part in [sd, hd] {
        let (failed, _, summary) = failed_when_joined(&directory, &[part]);
        assert_eq!(failed, [""; 0], "{part}: {summary}");
    }
    for parts in [[sd, hd], [hd, sd]] {
        let (failed, report, summary) = failed_when_joined(&directory, &parts);
        assert_eq!(failed.len(), 6, "{parts:?}: {summary}");
        for entry in report["rule_sets"].as_array().expect("the rule sets") {
            let ids: Vec<_> = entry["interpretations"]
                .as_array()
                .expect("the interpretations")
                .iter()
                .filter(|interpretation| {
                    interpretation["id"] == "colours-that-change-measured-in-each-description"
                })
                .collect();
            assert_eq!(ids.len(), 1, "{parts:?} {}: {summary}", entry["id"]);
        }
    }
}

/// A red can be saturated in the primaries of its own part and not in those of the other, and the other way
/// round. Each part counts as it is stored, whichever comes first.
#[test]
fn a_part_with_other_colours_gets_the_verdicts_it_has_on_its_own() {
    let directory = scratch("a_part_with_other_colours_gets_the_verdicts_it_has_on_its_own");
    for (part, still, fails) in [
        ("bt601-flash-of-red", "bt709-still", true),
        ("bt709-flash-of-red-between-stills", "bt601-still", false),
    ] {
        let (alone, _, summary) = failed_when_joined(&directory, &[part]);
        assert_eq!(!alone.is_empty(), fails, "{part}: {summary}");
        for parts in [[part, still], [still, part]] {
            let (joined, _, summary) = failed_when_joined(&directory, &parts);
            assert_eq!(joined, alone, "{parts:?}: {summary}");
        }
        // The last second of the second part, with the margin before it.
        let video = directory.join(format!("{still}-and-{part}.h264"));
        let range = ["--from", "2.5", "--to", "4"];
        let (_, report, _, summary) = run(&directory, &video, &range);
        assert_eq!(failed(&report), alone, "{part}, a range: {summary}");
    }
}

/// The names of the rule sets that fail an interlaced file, which all fail it in its fields alone, with the
/// report and the summary.
fn failed_in_the_fields(directory: &Path, name: &str) -> (Vec<String>, Value, String) {
    let (_, report, _, summary) = run(directory, &fixture(name), &[]);
    let failed: Vec<String> = failed(&report).into_iter().map(str::to_owned).collect();
    for id in &failed {
        for failure in rule_set(&report, id)["failures"]
            .as_array()
            .expect("the failures")
        {
            assert_eq!(failure["found_in"], "fields", "{name} {id}: {summary}");
        }
    }
    (failed, report, summary)
}

/// Four fields in turn grey and black at the end of a part and four at the start of the next, with other
/// colours and more lines. Woven, the two fields of a picture stand side by side. Why:
/// `docs/adr/0622-the-fields-of-a-picture-of-another-size-are-enlarged-each-on-its-own.md`.
#[test]
fn a_flash_between_the_fields_counts_across_a_change_of_the_size_and_the_colours() {
    let directory =
        scratch("a_flash_between_the_fields_counts_across_a_change_of_the_size_and_the_colours");
    for (name, count) in [
        ("h264-interlaced-flash-at-the-end-of-64-lines.ts", 0),
        ("h264-interlaced-flash-at-the-start-of-96-lines.ts", 0),
        ("h264-interlaced-flash-across-larger-pictures.ts", 6),
    ] {
        let (failed, report, summary) = failed_in_the_fields(&directory, name);
        assert_eq!(failed.len(), count, "{name}: {summary}");
        assert_eq!(report["presentation"]["stopped"], Value::Null, "{name}");
    }
}

/// The rule sets that fail a second of saturated red and a colour of the same luminance in turn, as they fail
/// the progressive `h264-bt601-flash-of-red.h264`.
const FAILED_BY_THE_RED_FIELDS: [&str; 4] = [
    "wcag-2-2-sc-2-3-1",
    "trace-2024",
    "itu-r-bt1702-3",
    "nhk-jba-2020",
];

/// The red of the fields is saturated in the primaries of 525 lines, and that of the last file is not in
/// those of BT.709, which it is stored in.
#[test]
fn an_interlaced_part_gets_the_verdicts_it_has_on_its_own() {
    let directory = scratch("an_interlaced_part_gets_the_verdicts_it_has_on_its_own");
    let (alone, _, summary) = failed_in_the_fields(&directory, "h264-interlaced-red-fields.ts");
    assert_eq!(alone, FAILED_BY_THE_RED_FIELDS, "{summary}");
    for name in [
        "h264-interlaced-red-fields-before-larger-pictures.ts",
        "h264-interlaced-red-fields-after-larger-pictures.ts",
        "h264-interlaced-red-fields-before-another-shape.ts",
    ] {
        let (failed, report, summary) = failed_in_the_fields(&directory, name);
        assert_eq!(failed, alone, "{name}: {summary}");
        assert_eq!(report["presentation"]["stopped"], Value::Null, "{name}");
    }
    let (failed, _, summary) = failed_in_the_fields(
        &directory,
        "h264-interlaced-bt709-red-fields-before-larger-pictures.ts",
    );
    assert_eq!(failed, [""; 0], "{summary}");
}

/// The fields are measured up to the first progressive picture, and the frames to the end.
#[test]
fn a_change_from_interlaced_to_progressive_pictures_ends_the_measurement_of_the_fields() {
    let directory = scratch(
        "a_change_from_interlaced_to_progressive_pictures_ends_the_measurement_of_the_fields",
    );
    let name = "h264-interlaced-red-fields-before-progressive-pictures.ts";
    let (failed, report, summary) = failed_in_the_fields(&directory, name);
    assert_eq!(failed, FAILED_BY_THE_RED_FIELDS, "{summary}");
    assert_eq!(report["video"]["frames"], 50, "{summary}");
    assert_eq!(report["presentation"]["source_pictures"], 25, "{summary}");
    let stopped = &report["presentation"]["stopped"];
    assert_eq!(stopped["at"]["seconds"], 1.0, "{summary}");
    assert_eq!(
        stopped["reason"],
        "a progressive picture comes after the interlaced ones, and the field model measures interlaced \
         pictures alone"
    );
}

/// A picture lasts an odd number of ticks, so its fields have a clock of their own, also in the notes on
/// the gap.
#[test]
fn a_gap_before_larger_interlaced_pictures_ends_the_measurement_of_the_fields() {
    let directory =
        scratch("a_gap_before_larger_interlaced_pictures_ends_the_measurement_of_the_fields");
    let name = "h264-interlaced-gap-before-larger-pictures-at-29.97.ts";
    let (_, report, summary) = failed_in_the_fields(&directory, name);
    assert_eq!(report["video"]["frames"], 12, "{summary}");
    let presentation = &report["presentation"];
    assert_eq!(presentation["source_pictures"], 6, "{summary}");
    assert_eq!(
        presentation["stopped"]["at"]["seconds"], 0.2002,
        "{summary}"
    );
}

/// No conversion bridges two transfer functions, so there is no verdict for any rule set.
#[test]
fn a_change_from_sdr_to_pq_gets_no_verdict() {
    let directory = scratch("a_change_from_sdr_to_pq_gets_no_verdict");
    let video = directory.join("sdr-then-pq.h264");
    let bytes = ["h264-bt709-still.h264", "h264-bt2020-pq-still.h264"]
        .map(|part| fs::read(fixture(part)).expect("read the part"))
        .concat();
    fs::write(&video, bytes).expect("write the video");

    let output = seizurecheck([video.as_os_str()]);

    assert_eq!(output.status.code(), Some(2));
    let message = stderr(&output);
    assert!(
        message.contains("the transfer function changes from "),
        "{message}"
    );
}

#[test]
fn a_pixel_shape_that_stretches_the_picture_more_than_four_times_gets_no_verdict() {
    let video = fixture("grey-pixels-5-1.nut");

    let output = seizurecheck([video.as_os_str()]);

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the file states a pixel shape of 5:1, width to height, which \
             stretches the picture more than 4 times. seizurecheck makes pixels square by \
             repeating whole columns or rows only for a shape that stretches the picture at \
             most 4 times, so it cannot analyse the picture as shown. There is no verdict.\n",
            video.display()
        )
    );
}

/// A PNG states the size of its pixels in its pHYs chunk. Web browsers show the picture with
/// square pixels whatever it states, and FFmpeg reads the chunk the other way round from the PNG
/// specification, so the ffmpeg program stretches the picture the wrong way. A pixel shape that
/// only the header of a picture format states gets no verdict. Why:
/// `docs/adr/0436-the-picture-is-stretched-to-square-pixels-by-repeating-whole-columns-or-rows.md`.
#[test]
fn pixels_that_only_a_picture_header_states_as_not_square_get_no_verdict() {
    let video = fixture("apng-pixels-not-square.apng");

    let output = seizurecheck([video.as_os_str()]);

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        stderr(&output),
        format!(
            "seizurecheck: {}: the picture's header states that its pixels are not square. Web \
             browsers ignore this and show square pixels, while the ffmpeg program stretches \
             the picture, so seizurecheck cannot tell how it is shown. There is no verdict.\n",
            video.display()
        )
    );
}
