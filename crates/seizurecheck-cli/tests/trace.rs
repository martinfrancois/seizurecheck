//! A sample of the Trace Center's test videos, written as animated PNG files at 1920 by 1080 and
//! checked with the built binary: the command must give the verdict Trace lists under every rule
//! set the set applies to.
//!
//! The analysis core checks all of Trace's videos on decoded frames in its own tests. This sample
//! shows that the frames reach the core unchanged through a file, the decoder and the command.
//!
//! An animated image is analysed as a loop (`docs/adr/0078-animated-images-are-analysed-as-loops.md`).
//! So that the loop adds no flash, the sample takes only videos whose last frame equals the
//! first, and holds the last frame for 5 s (151/30 s total), longer than both the one-second
//! flash window and the five-second extended-flashing window.

mod support;

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Instant;

use seizurecheck_testgen::TraceMedia;
use seizurecheck_testgen::trace::{RuleSet as TraceRuleSet, TraceTest, Verdict as TraceVerdict};

use support::{Apng, json, rule_set, scratch, seizurecheck_as_given, stderr};

/// The sets the sample comes from: one for each group of rule sets Trace's lists apply to.
const SETS: [&str; 4] = [
    "30fps_alternating_01",
    "broadcast_30fps_red01",
    "wcagc_30fps_area01",
    "trace24_30fps_01",
];

/// Videos whose listed verdict the analysis does not meet, for reasons the core's Trace tests
/// give. The sample skips them.
const NOT_MET: [(&str, &str); 1] = [("wcagc_30fps_area01", "f011f014")];

/// Delay of the last frame in ticks of 1/30 s: its own 1/30 s plus a 5 s hold (150/30 s).
const LAST_FRAME_HOLD_TICKS: u16 = 151;

/// The identifier `--standard` takes for a rule set of Trace's lists.
fn identifier(rule_set: TraceRuleSet) -> &'static str {
    match rule_set {
        TraceRuleSet::ItuR => "itu-r-bt1702-3",
        TraceRuleSet::Ofcom => "ofcom-annex-1",
        TraceRuleSet::Iso => "iso-9241-391",
        TraceRuleSet::Wcag => "wcag-2-3-1",
        TraceRuleSet::Trace2024 => "trace-2024",
        TraceRuleSet::NhkJba => "nhk-jba-2020",
    }
}

/// Whether the video's last frame equals its first.
fn ends_as_it_starts(media: &TraceMedia, test: &TraceTest) -> bool {
    let definition = media.definition(test).expect("a readable definition");
    let mut frames = definition.frames().expect("a valid definition");
    let first = frames.next_shared().expect("a first frame");
    let last_index = frames.len();
    let last = if last_index == 0 {
        return true;
    } else {
        frames.nth(last_index - 1).expect("a last frame")
    };
    let seizurecheck_testgen::Samples::Eight(last_bytes) = last.samples else {
        panic!("Trace's frames have 8 bits per sample");
    };
    first.samples.eight() == Some(last_bytes.as_slice())
}

/// Writes the video with every frame at 1/30 s and its last frame held for 5 s, giving the
/// number of frames written.
fn write(media: &TraceMedia, test: &TraceTest, path: &Path) -> u32 {
    let definition = media.definition(test).expect("a readable definition");
    assert_eq!(definition.frame_rate.numerator, 30);
    assert_eq!(definition.frame_rate.denominator, 1);
    let count = u32::try_from(definition.frame_count()).expect("a countable video");
    assert!(count >= 1, "a non-empty video");
    let mut apng = Apng::create(path, definition.width, definition.height, count, 30);
    let mut frames = definition.frames().expect("a valid definition");
    let mut index = 0_u32;
    while let Some(frame) = frames.next_shared() {
        let rgb = frame
            .samples
            .eight()
            .expect("Trace's frames have 8 bits per sample");
        let delay = if index + 1 == count {
            (LAST_FRAME_HOLD_TICKS, 30)
        } else {
            (1, 30)
        };
        apng.push_rgb(rgb, delay);
        index += 1;
    }
    apng.finish();
    count
}

/// The first passing and the first failing video of each set that end as they start.
fn sample(media: &TraceMedia) -> Vec<&TraceTest> {
    let mut sample = Vec::new();
    for set in SETS {
        for wanted in [TraceVerdict::Pass, TraceVerdict::Fail] {
            let test = media
                .tests()
                .filter(|test| test.set() == set && test.expected().verdict() == wanted)
                .filter(|test| !NOT_MET.contains(&(test.set(), test.name())))
                .find(|test| ends_as_it_starts(media, test))
                .unwrap_or_else(|| panic!("{set} has no {wanted:?} video that ends as it starts"));
            sample.push(test);
        }
    }
    sample
}

#[test]
fn a_sample_of_trace_s_videos_gets_the_listed_verdicts_through_the_command() {
    let media = TraceMedia::vendored().expect("the vendored Trace media");
    let directory = scratch("a_sample_of_trace_s_videos_gets_the_listed_verdicts");
    let selected = sample(&media);
    let encoded: Vec<(&TraceTest, PathBuf, u32)> = thread::scope(|scope| {
        let handles: Vec<_> = selected
            .iter()
            .enumerate()
            .map(|(index, &test)| {
                let path = directory.join(format!("trace-{index}.apng"));
                let media = &media;
                scope.spawn(move || {
                    let frames = write(media, test, &path);
                    (test, path, frames)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("an APNG encoder finished"))
            .collect()
    });

    let mut checked = 0;
    for (test, path, frames) in encoded {
        let rule_sets: Vec<TraceRuleSet> = media
            .sets()
            .iter()
            .find(|set| set.name() == test.set())
            .expect("the test's set")
            .rule_sets()
            .to_vec();
        let standards: Vec<&str> = rule_sets.iter().copied().map(identifier).collect();
        let started = Instant::now();
        // The only test of this file, so each command runs alone and takes every processor.
        let output = seizurecheck_as_given([
            "--json".as_ref(),
            "-".as_ref(),
            "--standard".as_ref(),
            standards.join(",").as_ref(),
            path.as_os_str(),
        ]);
        let _ = std::fs::remove_file(&path);
        let seconds = started.elapsed().as_secs_f64();
        assert!(
            matches!(output.status.code(), Some(0 | 1)),
            "{}/{}: {}",
            test.set(),
            test.name(),
            stderr(&output)
        );
        let report = json(&output);
        for rule_set_name in rule_sets {
            let verdict = &rule_set(&report, identifier(rule_set_name))["verdict"];
            let expected = match test.expected().verdict() {
                TraceVerdict::Pass => "pass",
                TraceVerdict::Fail => "fail",
            };
            assert_eq!(
                verdict,
                expected,
                "{}/{} under {rule_set_name:?}",
                test.set(),
                test.name()
            );
            checked += 1;
        }
        eprintln!(
            "{}/{}: {frames} frames written, {} s analysed with the loop, in {seconds:.1} s",
            test.set(),
            test.name(),
            report["video"]["duration"]["seconds"]
        );
    }
    eprintln!("{checked} verdicts agree with Trace's lists");
    assert_eq!(checked, 2 * (5 + 3 + 1 + 1));
}
