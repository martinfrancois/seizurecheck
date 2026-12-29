//! Runs the built `seizurecheck` binary on files of 100, 120,000/1,001 and 120 frames per second,
//! from the file to the verdict: H.264 and HEVC in MP4 and Matroska, `ProRes` in MOV and H.264 in
//! MXF. The decoder fixtures `*-bursts-at-*` of `generate.sh` change the whole picture between
//! black and white in two bursts of seven transitions. The first burst spans the frames of one
//! second and passes; the second spans one frame less and fails. A frame time rounded on the way,
//! as Matroska stores it to the millisecond, would move a transition and with it the verdict or
//! the times of the failure.
//!
//! The same frames given to the analysis at the same rate fail at the same frames, see
//! `the_bursts_of_the_decoder_fixtures_above_60_frames_per_second_fail_in_their_second_burst` in
//! `crates/seizurecheck-core/tests/flash/frame_rates.rs`.

mod support;

use serde_json::Value;
use support::{fixture, json, seizurecheck, stderr};

/// The six rule sets the command checks when none is named, in the order of the report.
const RULE_SETS: [&str; 6] = [
    "wcag-2-2-sc-2-3-1",
    "trace-2024",
    "iso-9241-391-2016",
    "itu-r-bt1702-3",
    "ofcom-2017",
    "nhk-jba-2020",
];

/// A fraction in lowest terms.
fn lowest((numerator, denominator): (u64, u64)) -> (u64, u64) {
    let mut divisor = (numerator, denominator);
    while divisor.1 != 0 {
        divisor = (divisor.1, divisor.0 % divisor.1);
    }
    (numerator / divisor.0, denominator / divisor.0)
}

/// A time of the report: its frame and its seconds as a fraction in lowest terms.
fn time(time: &Value) -> (Option<u64>, (u64, u64)) {
    let numerator = time["numerator"].as_u64().expect("a numerator");
    let denominator = time["denominator"].as_u64().expect("a denominator");
    (time["frame"].as_u64(), lowest((numerator, denominator)))
}

#[test]
fn files_above_60_frames_per_second_fail_in_their_second_burst_only() {
    // The flash count fails at the seventh transition of the second burst. NHK/JBA also counts
    // each change as a scene change and fails each burst from its fourth change on, until the last
    // frame within one second of the fourth change from the end.
    for (rate, (numerator, denominator, frames), seventh, scene_changes) in [
        ("100", (100, 1, 349), 319, [(58, 157), (268, 348)]),
        (
            "120000-over-1001",
            (120_000, 1001, 409),
            379,
            [(70, 189), (320, 408)],
        ),
        ("120", (120, 1, 409), 379, [(70, 189), (320, 408)]),
    ] {
        // Frame n is shown n * denominator / numerator seconds after the first.
        let at = |frame: u64| (Some(frame), lowest((frame * denominator, numerator)));
        let mut names: Vec<String> = [
            "h264-bursts-at-{}.mp4",
            "h264-bursts-at-{}.mkv",
            "hevc-bursts-at-{}.mp4",
            "hevc-bursts-at-{}.mkv",
            "prores-bursts-at-{}.mov",
        ]
        .iter()
        .map(|name| name.replace("{}", rate))
        .collect();
        if rate == "120000-over-1001" {
            names.push("h264-bursts-at-120000-over-1001.mxf".to_owned());
        }
        for name in names {
            let output =
                seizurecheck([fixture(&name).as_os_str(), "--json".as_ref(), "-".as_ref()]);
            assert_eq!(output.status.code(), Some(1), "{name}: {}", stderr(&output));
            let report = json(&output);
            let video = &report["video"];
            assert_eq!(
                (
                    video["frame_rate"]["numerator"].as_u64(),
                    video["frame_rate"]["denominator"].as_u64(),
                    video["frames"].as_u64(),
                ),
                (Some(numerator), Some(denominator), Some(frames)),
                "{name}"
            );
            let rule_sets = report["rule_sets"].as_array().expect("the rule sets");
            let ids: Vec<&str> = rule_sets
                .iter()
                .map(|rule_set| rule_set["id"].as_str().expect("an id"))
                .collect();
            assert_eq!(ids, RULE_SETS, "{name}");
            for rule_set in rule_sets {
                let id = rule_set["id"].as_str().expect("an id");
                assert_eq!(rule_set["verdict"], "fail", "{name} {id}");
                let found: Vec<_> = rule_set["failures"]
                    .as_array()
                    .expect("the failures")
                    .iter()
                    .map(|found| {
                        (
                            found["kind"].as_str().expect("a kind"),
                            time(&found["start"]),
                            time(&found["end"]),
                        )
                    })
                    .collect();
                let mut expected = Vec::new();
                if id == "nhk-jba-2020" {
                    for (start, end) in scene_changes {
                        expected.push(("scene_change", at(start), at(end)));
                    }
                }
                expected.push(("luminance_flash", at(seventh), at(seventh)));
                assert_eq!(found, expected, "{name} {id}");
            }
        }
    }
}
