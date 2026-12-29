//! The synthetic set of the pattern model: every test gives its expected verdict under ITU-R,
//! Ofcom, ISO and NHK/JBA, and raises the warnings it names.

use std::num::NonZeroUsize;

use seizurecheck_core::analysis::{Analysis, RuleSetResult};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::pattern::{PatternKind, PatternWarningKind};
use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
use seizurecheck_testgen::ColourEncoding;
use seizurecheck_testgen::pattern::{ExpectedWarning, Motion, Pattern, PatternSet, PatternTest};
use seizurecheck_testgen::trace::Verdict;

use crate::support::{
    WITH_A_PATTERN_RULE, analyse_frames, analyse_frames_on_threads, core_frame, on_four_threads,
    pattern_failed, warning_kinds,
};

fn analyse_on_threads(test: &PatternTest, threads: NonZeroUsize) -> Analysis {
    analyse_frames_on_threads(
        viewing_condition(test),
        frames(test),
        &WITH_A_PATTERN_RULE,
        threads,
    )
}

fn viewing_condition(test: &PatternTest) -> ViewingCondition {
    test.viewing.map_or(ViewingCondition::Default, |viewing| {
        ViewingCondition::stated(
            Screen::millimetres(viewing.screen_width_mm, viewing.screen_height_mm),
            Length::millimetres(viewing.viewing_distance_mm),
        )
        .expect("a screen of the set")
    })
}

fn frames(test: &PatternTest) -> impl Iterator<Item = Frame> + '_ {
    frames_in(test, ColourEncoding::Srgb, 8)
}

/// The frames of `test` with its code values read in `encoding` at `bit_depth`.
fn frames_in(
    test: &PatternTest,
    encoding: ColourEncoding,
    bit_depth: u8,
) -> impl Iterator<Item = Frame> + '_ {
    test.frames_as(encoding, bit_depth)
        .unwrap_or_else(|error| panic!("{}: {error}", test.id))
        .map(core_frame)
}

/// The test of the set with the id `id`.
pub fn test_of<'a>(set: &'a PatternSet, id: &str) -> &'a PatternTest {
    set.tests()
        .iter()
        .find(|test| test.id == id)
        .unwrap_or_else(|| panic!("{id} is in the set"))
}

fn expected_kind(warning: ExpectedWarning) -> PatternWarningKind {
    match warning {
        ExpectedWarning::PatternsAddUp => PatternWarningKind::PatternsAddUp,
        ExpectedWarning::UncountedPattern => PatternWarningKind::UncountedPattern,
        ExpectedWarning::Flowing => PatternWarningKind::FlowingPattern,
        ExpectedWarning::Short => PatternWarningKind::ShortPattern,
    }
}

/// The warnings `test` names that `result` did not raise. Every rule set raises them, except
/// that the pattern model raises the short-pattern warning under ITU-R, Ofcom and NHK/JBA only:
/// ISO 9241-391 states the time on screen itself.
fn missing_warnings<'a>(
    test: &PatternTest,
    result: &'a RuleSetResult,
) -> Vec<(&'a str, PatternWarningKind)> {
    let id = result.rule_set.id.as_str();
    let raised = warning_kinds(result.pattern.as_ref());
    test.warns
        .iter()
        .map(|&warning| expected_kind(warning))
        .filter(|&kind| !(kind == PatternWarningKind::ShortPattern && id == "iso-9241-391-2016"))
        .filter(|kind| !raised.contains(kind))
        .map(|kind| (id, kind))
        .collect()
}

/// What one test gave, in words, when it differs from what it should give.
fn mismatch(test: &PatternTest) -> Option<String> {
    mismatch_in(test, ColourEncoding::Srgb, 8)
}

/// What one test gave with its code values read in `encoding` at `bit_depth`, in words, when it
/// differs from what the set says it should give.
pub fn mismatch_in(test: &PatternTest, encoding: ColourEncoding, bit_depth: u8) -> Option<String> {
    let analysis = analyse_frames(
        viewing_condition(test),
        frames_in(test, encoding, bit_depth),
        &WITH_A_PATTERN_RULE,
    );
    let expected = [
        test.expect.itu,
        test.expect.ofcom,
        test.expect.iso,
        test.expect.nhk,
    ];
    let found: Vec<Verdict> = analysis
        .results
        .iter()
        .map(|result| {
            if pattern_failed(result.pattern.as_ref()) {
                Verdict::Fail
            } else {
                Verdict::Pass
            }
        })
        .collect();
    let missing: Vec<(&str, PatternWarningKind)> = analysis
        .results
        .iter()
        .flat_map(|result| missing_warnings(test, result))
        .collect();
    (found != expected || !missing.is_empty()).then(|| {
        format!(
            "{} in {encoding:?}: verdicts ITU-R, Ofcom, ISO, NHK/JBA {found:?}, expected {expected:?}; missing warnings {missing:?}",
            test.id
        )
    })
}

#[test]
fn full_frame_dot_rows_turned_twelve_degrees_fail() {
    let set = PatternSet::synthetic().expect("the set reads");
    let test = test_of(&set, "dots-square-turned-12");
    let analysis = analyse_frames(viewing_condition(test), frames(test), &WITH_A_PATTERN_RULE);
    for result in analysis.results {
        let failures = result.pattern.expect("a pattern rule").failures;
        assert_eq!(failures.len(), 1, "{}", result.rule_set.standard);
        let failure = &failures[0];
        assert_eq!(failure.kind, PatternKind::Stationary);
        assert!(5 * failure.area_pixels > 2 * failure.region_pixels);
    }
}

#[test]
fn turned_dot_rows_at_other_pitches_and_phases_fail() {
    let set = PatternSet::synthetic().expect("the set reads");
    for (a, b, pitch, phase, light, dark) in [
        (1002, 213, 7, 0, 255, 0),  // 12 degrees, dots 3.5 pixels wide
        (979, -299, 16, 3, 0, 255), // -17 degrees, dark dots
        (946, 392, 24, 9, 255, 0),  // 22.5 degrees
        (869, 543, 28, 15, 255, 0), // 32 degrees
    ] {
        let mut test = test_of(&set, "dots-square-turned-12").clone();
        test.width = 640;
        test.height = 360;
        test.frames = 2;
        test.fps = [2, 1];
        test.layers[0].pattern = Pattern::Dots {
            a,
            b,
            pitch_u: pitch * 1024,
            pitch_v: pitch * 1024,
            diam: pitch * 512,
            light,
            dark,
            square: false,
            hex: false,
        };
        test.layers[0].motion = Some(Motion::Drift {
            num: phase * 1024,
            den: 1,
        });
        // Hold the second frame, whose dots have moved to the requested phase.
        let picture = test.frames().unwrap().nth(1).unwrap();
        let frames = (0..2).map(|timestamp| {
            let mut frame = picture.clone();
            frame.timestamp = timestamp;
            core_frame(frame)
        });
        let analysis = analyse_frames(ViewingCondition::Default, frames, &WITH_A_PATTERN_RULE);
        assert_eq!(
            crate::support::found(&analysis).verdicts,
            crate::support::ALL_FAIL,
            "direction ({a}, {b}), pitch {pitch}, phase {phase}"
        );
    }
}

/// The tests of the set in share `share`: every `SHARES`th test from the one at index `share`.
fn in_share(set: &PatternSet, share: usize) -> Vec<&PatternTest> {
    set.tests().iter().skip(share).step_by(SHARES).collect()
}

fn every_test_of_the_share_gives_its_expected_verdicts_and_warnings(share: usize) {
    let set = PatternSet::synthetic().expect("the set reads");
    let tests = in_share(&set, share);
    let mismatches: Vec<String> = on_four_threads(&tests, |test| mismatch(test))
        .into_iter()
        .flatten()
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of the {} tests of share {share} differ:\n{}",
        mismatches.len(),
        tests.len(),
        mismatches.join("\n")
    );
}

/// One test per share of the set, so that the parts of the hosted check can run the shares on
/// runners side by side: the whole set took 25 to 31 minutes on a hosted runner. See
/// docs/adr/0373-the-hosted-jobs-run-the-checks-in-parts-side-by-side.md
macro_rules! shares {
    ($($test:ident = $share:literal),+ $(,)?) => {
        /// The shares, numbered from 0.
        const SHARE_NUMBERS: &[usize] = &[$($share),+];
        const SHARES: usize = SHARE_NUMBERS.len();
        $(
            #[test]
            fn $test() {
                every_test_of_the_share_gives_its_expected_verdicts_and_warnings($share);
            }
        )+
    };
}

shares!(
    every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_0 = 0,
    every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_1 = 1,
    every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_2 = 2,
    every_test_of_the_set_gives_its_expected_verdicts_and_warnings_in_share_3 = 3,
);

#[test]
fn the_shares_hold_every_test_of_the_set_once() {
    let set = PatternSet::synthetic().expect("the set reads");
    let mut ids: Vec<&str> = SHARE_NUMBERS
        .iter()
        .flat_map(|&share| in_share(&set, share))
        .map(|test| test.id.as_str())
        .collect();
    ids.sort_unstable();
    let mut all: Vec<&str> = set.tests().iter().map(|test| test.id.as_str()).collect();
    all.sort_unstable();
    assert_eq!(ids, all);
}

/// The tests of the set on both sides of the limits of a stationary pattern: the pairs of
/// stripes, the area, both ends of the band of periods, the contrast between the stripes and the
/// darker stripe's 160 cd/m2 of NHK/JBA. The coarse end of the band is the one of a stated
/// viewing condition, because by default the pairs bound coarse stripes before the band does.
pub const STATIONARY_LIMITS: [&str; 14] = [
    "pairs-5",
    "pairs-6",
    "pairs-8",
    "pairs-9",
    "area-stationary-40.00",
    "area-stationary-40.04",
    "band-period-3",
    "band-period-4",
    "viewing-1.6h-period-79",
    "viewing-1.6h-period-80",
    "contrast-19.998",
    "contrast-20.002",
    "dark-159.82",
    "dark-161.39",
];

#[test]
fn the_limits_of_a_stationary_pattern_hold_at_25_frames_per_second() {
    // The pairs, the area, the period and the light of a stationary pattern are measured in one
    // frame, so the frame rate cannot move them. The time on screen can, and the tests in
    // `time.rs` run it at every rate. The 16 frames of each test span 0.64 s at 25 frames per
    // second, so the pattern is still on screen long enough.
    let set = PatternSet::synthetic().expect("the set reads");
    let tests: Vec<PatternTest> = STATIONARY_LIMITS
        .iter()
        .map(|id| PatternTest {
            fps: [25, 1],
            ..test_of(&set, id).clone()
        })
        .collect();
    let mismatches: Vec<String> = on_four_threads(&tests, mismatch)
        .into_iter()
        .flatten()
        .collect();
    assert!(
        mismatches.is_empty(),
        "at 25 frames per second:\n{}",
        mismatches.join("\n")
    );
}

/// Tests of the set whose chains run along all four directions of the scan, cross the bands of
/// rows at an angle, move, or cover only part of the frame.
const ON_SEVERAL_THREADS: [&str; 7] = [
    "angle-22.5",
    "angle-135",
    "concentric",
    "dots-hex-10-of-20",
    "dots-square-turned-12",
    "area-changing-25.04",
    "checker-3",
];

#[test]
fn every_number_of_threads_gives_the_same_analysis_of_patterns() {
    let set = PatternSet::synthetic().expect("the set reads");
    let tests: Vec<&PatternTest> = ON_SEVERAL_THREADS
        .iter()
        .map(|id| test_of(&set, id))
        .collect();
    let differ: Vec<String> = on_four_threads(&tests, |test| {
        let on_one_thread = analyse_on_threads(test, NonZeroUsize::MIN);
        [2, 3, 16]
            .into_iter()
            .filter(|&threads| {
                let threads = NonZeroUsize::new(threads).expect("above zero");
                analyse_on_threads(test, threads) != on_one_thread
            })
            .map(|threads| format!("{} on {threads} threads", test.id))
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(
        differ.is_empty(),
        "another analysis than on one thread: {differ:?}"
    );
}
