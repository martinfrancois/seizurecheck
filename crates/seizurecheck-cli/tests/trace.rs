//! A sample of the Trace Center's test videos, written as animated PNG files at 1920 by 1080 and
//! checked with the built binary: the command must give the verdict Trace lists under every rule
//! set the set applies to.
//!
//! The analysis core checks all of Trace's videos on decoded frames in its own tests. This sample
//! shows that the frames reach the core unchanged through a file, the decoder and the command.
//!
//! An animated image is analysed as a loop (`docs/adr/0078-animated-images-are-analysed-as-loops.md`).
//! So that the loop adds no flash, the sample takes only videos whose last frame equals the
//! first, and holds the last frame for 1.5 s, longer than the one second flashes are counted in.

mod support;

use std::path::Path;
use std::time::Instant;

use seizurecheck_testgen::TraceMedia;
use seizurecheck_testgen::frame::Samples;
use seizurecheck_testgen::trace::{RuleSet as TraceRuleSet, TraceTest, Verdict as TraceVerdict};

use support::{Apng, Picture, json, rule_set, scratch, seizurecheck_as_given, stderr};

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

/// How long the last frame is held, in frames of 1/30 s.
const HOLD_FRAMES: u32 = 45;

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

fn picture(frame: seizurecheck_testgen::frame::Frame) -> Picture {
    let Samples::Eight(rgb) = frame.samples else {
        panic!("Trace's frames have 8 bits per sample");
    };
    Picture {
        width: frame.width,
        height: frame.height,
        rgb,
    }
}

/// Whether the video's last frame equals its first.
fn ends_as_it_starts(media: &TraceMedia, test: &TraceTest) -> bool {
    let definition = media.definition(test).expect("a readable definition");
    let mut frames = definition.frames().expect("a valid definition");
    let first = frames.next().expect("a first frame");
    frames
        .last()
        .is_some_and(|last| last.samples == first.samples)
}

/// Writes the video with its last frame held and gives the number of frames written.
fn write(media: &TraceMedia, test: &TraceTest, path: &Path) -> u32 {
    let definition = media.definition(test).expect("a readable definition");
    assert_eq!(definition.frame_rate.numerator, 30);
    assert_eq!(definition.frame_rate.denominator, 1);
    let count = u32::try_from(definition.frame_count()).expect("a countable video") + HOLD_FRAMES;
    let mut apng = Apng::create(path, definition.width, definition.height, count, 30);
    let mut last = None;
    for frame in definition.frames().expect("a valid definition") {
        let frame = picture(frame);
        apng.push(&frame);
        last = Some(frame);
    }
    let last = last.expect("a frame");
    for _ in 0..HOLD_FRAMES {
        apng.push(&last);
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
    let path = directory.join("trace.apng");
    let mut checked = 0;
    for test in sample(&media) {
        let frames = write(&media, test, &path);
        let rule_sets: Vec<TraceRuleSet> = media
            .sets()
            .iter()
            .find(|set| set.name() == test.set())
            .expect("the test's set")
            .rule_sets()
            .to_vec();
        let standards: Vec<&str> = rule_sets.iter().copied().map(identifier).collect();
        let started = Instant::now();
        // The only test of this file, so its command runs alone and takes every processor.
        let output = seizurecheck_as_given([
            "--json".as_ref(),
            "-".as_ref(),
            "--standard".as_ref(),
            standards.join(",").as_ref(),
            path.as_os_str(),
        ]);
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
