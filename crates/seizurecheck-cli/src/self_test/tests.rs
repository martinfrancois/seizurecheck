use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{ExitStatus, Output};

use seizurecheck_core::frame::Pixels;
use seizurecheck_decode::{Options, VideoFile};
use seizurecheck_testgen::pattern::PatternSet;
use seizurecheck_testgen::trace::{RuleSet as TraceRuleSet, Verdict};
use seizurecheck_testgen::{SharedFrame, SharedSamples, TraceMedia};

use super::clips::CLIPS;
use super::{Answer, Clip, Outcome, answer, check, outcome_of};

const TWO_CLIPS: &[Clip] = &[
    Clip {
        name: "one",
        video: b"",
        pass: &["ofcom-2017"],
        fail: &["trace-2024"],
    },
    Clip {
        name: "two",
        video: b"",
        pass: &[],
        fail: &["ofcom-2017"],
    },
];

fn verdicts(verdicts: &[(&str, bool)]) -> Answer {
    Answer::Verdicts(
        verdicts
            .iter()
            .map(|&(rule_set, passes)| (rule_set.to_owned(), passes))
            .collect(),
    )
}

fn outcome(answers: &[Answer; 2]) -> Outcome {
    outcome_of(TWO_CLIPS, |position, _| answers[position].clone())
}

#[test]
fn every_expected_verdict_gives_one_line_and_code_0() {
    let outcome = outcome(&[
        verdicts(&[("ofcom-2017", true), ("trace-2024", false)]),
        verdicts(&[("ofcom-2017", false)]),
    ]);
    assert_eq!(
        outcome.text,
        "Self-test: 3 of 3 cases gave the expected verdict.\n"
    );
    assert_eq!(outcome.exit_code, 0);
}

#[test]
fn another_verdict_is_listed_and_gives_code_1() {
    let outcome = outcome(&[
        verdicts(&[("ofcom-2017", false)]),
        verdicts(&[("ofcom-2017", false)]),
    ]);
    let mut lines = outcome.text.lines();
    assert_eq!(
        lines.next(),
        Some("Self-test: 1 of 3 cases gave the expected verdict.")
    );
    assert_eq!(
        lines.next(),
        Some("  one under ofcom-2017: expected pass, got fail")
    );
    assert_eq!(
        lines.next(),
        Some("  one under trace-2024: expected fail, got no verdict")
    );
    assert_eq!(outcome.exit_code, 1);
}

#[test]
fn a_refused_clip_gives_code_1_and_an_unfinished_check_alone_gives_code_3() {
    let good = verdicts(&[("ofcom-2017", true), ("trace-2024", false)]);
    let refused = Answer::Wrong("damaged".to_owned());
    let unfinished = Answer::Unfinished("too little memory".to_owned());

    let one = outcome(&[good.clone(), refused.clone()]);
    assert_eq!(one.exit_code, 1);
    assert!(one.text.contains("  two: no verdict. damaged\n"), "{one:?}");

    let two = outcome(&[good, unfinished.clone()]);
    assert_eq!(two.exit_code, 3);
    assert!(
        two.text
            .starts_with("Self-test: 2 of 3 cases gave the expected verdict.\n"),
        "{two:?}"
    );
    assert!(
        two.text.contains("  two: not checked. too little memory\n"),
        "{two:?}"
    );

    let other_verdict = verdicts(&[("ofcom-2017", false), ("trace-2024", false)]);
    for (wrong, line) in [
        (refused, "  one: no verdict. damaged\n"),
        (
            other_verdict,
            "  one under ofcom-2017: expected pass, got fail\n",
        ),
    ] {
        let both = outcome(&[wrong, unfinished.clone()]);
        assert_eq!(both.exit_code, 1);
        assert!(both.text.contains(line), "{both:?}");
        assert!(
            both.text
                .contains("  two: not checked. too little memory\n"),
            "{both:?}"
        );
    }
}

/// A process that ended with `code`.
#[cfg(unix)]
fn exited(code: u8) -> ExitStatus {
    std::os::unix::process::ExitStatusExt::from_raw(i32::from(code) << 8)
}

/// A process that ended with `code`.
#[cfg(windows)]
fn exited(code: u8) -> ExitStatus {
    std::os::windows::process::ExitStatusExt::from_raw(u32::from(code))
}

fn answer_to(status: ExitStatus, stdout: &[u8]) -> Answer {
    answer(&Output {
        status,
        stdout: stdout.to_vec(),
        stderr: b"seizurecheck: the reason\n".to_vec(),
    })
}

const PASS: &[u8] = br#"{"rule_sets":[{"id":"ofcom-2017","verdict":"pass"}]}"#;
const FAIL: &[u8] = br#"{"rule_sets":[{"id":"ofcom-2017","verdict":"fail"}]}"#;

#[test]
fn the_exit_code_of_a_check_has_to_agree_with_its_report() {
    assert_eq!(
        answer_to(exited(0), PASS),
        verdicts(&[("ofcom-2017", true)])
    );
    assert_eq!(
        answer_to(exited(1), FAIL),
        verdicts(&[("ofcom-2017", false)])
    );
    for (code, report) in [(0, FAIL), (1, PASS), (0, b"{}"), (1, b"")] {
        let answer = answer_to(exited(code), report);
        assert!(matches!(answer, Answer::Wrong(_)), "{code}: {answer:?}");
    }
}

#[test]
fn a_refused_clip_is_a_wrong_answer_and_any_other_end_leaves_the_clip_unchecked() {
    let reason = "seizurecheck: the reason".to_owned();
    assert_eq!(answer_to(exited(2), b""), Answer::Wrong(reason.clone()));
    assert_eq!(answer_to(exited(3), b""), Answer::Unfinished(reason));
    // A panic ends with 101. A report beside it counts for nothing.
    let Answer::Unfinished(crash) = answer_to(exited(101), PASS) else {
        panic!("the clip was not checked");
    };
    assert!(crash.contains("101"), "{crash}");
    assert!(crash.ends_with(". seizurecheck: the reason"), "{crash}");
}

/// The status of a process that signal 9 ended, as a system short of memory does.
#[cfg(unix)]
#[test]
fn a_check_the_system_ends_leaves_the_clip_unchecked() {
    let killed = std::os::unix::process::ExitStatusExt::from_raw(9);
    let Answer::Unfinished(reason) = answer_to(killed, b"") else {
        panic!("the clip was not checked");
    };
    assert!(reason.contains("signal: 9"), "{reason}");
}

#[test]
fn a_clip_that_cannot_be_written_or_started_is_not_checked() {
    let directory = tempfile::Builder::new().tempdir().expect("a directory");
    let nowhere = directory.path().join("missing");
    let unfinished = |program: &Path, path: &Path| match check(program, &TWO_CLIPS[0], path) {
        Answer::Unfinished(reason) => reason,
        other => panic!("{other:?}"),
    };

    let reason = unfinished(&nowhere, &nowhere.join("one.mp4"));
    assert!(reason.starts_with("cannot write "), "{reason}");
    let reason = unfinished(&nowhere, &directory.path().join("one.mp4"));
    assert!(reason.starts_with("cannot start "), "{reason}");
}

/// The clip's name as `<set>` and `<test>`, or `None` for a clip of the pattern set.
fn trace_name(clip: &Clip) -> Option<(&'static str, &'static str)> {
    clip.name
        .split_once('-')
        .filter(|&(set, _)| set != "pattern")
}

fn identifier(rule_set: TraceRuleSet) -> &'static str {
    match rule_set {
        TraceRuleSet::ItuR => "itu-r-bt1702-3",
        TraceRuleSet::Ofcom => "ofcom-2017",
        TraceRuleSet::Iso => "iso-9241-391-2016",
        TraceRuleSet::Wcag => "wcag-2-2-sc-2-3-1",
        TraceRuleSet::Trace2024 => "trace-2024",
        TraceRuleSet::NhkJba => "nhk-jba-2020",
    }
}

const RULE_SETS: [TraceRuleSet; 6] = [
    TraceRuleSet::ItuR,
    TraceRuleSet::Ofcom,
    TraceRuleSet::Iso,
    TraceRuleSet::Wcag,
    TraceRuleSet::Trace2024,
    TraceRuleSet::NhkJba,
];

#[test]
fn the_expected_verdicts_are_those_of_the_reference_lists() {
    let media = TraceMedia::vendored().expect("the vendored Trace media");
    let patterns = PatternSet::synthetic().expect("the pattern set");
    for clip in CLIPS {
        let listed: BTreeMap<&str, bool> = if let Some((set, name)) = trace_name(clip) {
            let test = media.test(set, name).expect("a test of Trace");
            RULE_SETS
                .into_iter()
                .filter_map(|rule_set| Some((identifier(rule_set), test.verdict(rule_set)?)))
                .map(|(rule_set, verdict)| (rule_set, verdict == Verdict::Pass))
                .collect()
        } else {
            let id = clip.name.strip_prefix("pattern-").expect("a pattern clip");
            let expected = patterns.get(id).expect("a test of the pattern set").expect;
            [
                ("itu-r-bt1702-3", expected.itu),
                ("ofcom-2017", expected.ofcom),
                ("iso-9241-391-2016", expected.iso),
                ("nhk-jba-2020", expected.nhk),
            ]
            .into_iter()
            .map(|(rule_set, verdict)| (rule_set, verdict == Verdict::Pass))
            .collect()
        };
        let expected: BTreeMap<&str, bool> = clip.cases().collect();
        assert_eq!(expected, listed, "{}", clip.name);
    }
}

#[test]
fn every_rule_set_has_a_clip_that_passes_and_one_that_fails() {
    let offered: BTreeSet<&str> = RULE_SETS.into_iter().map(identifier).collect();
    let having = |passes: bool| -> BTreeSet<&str> {
        CLIPS
            .iter()
            .flat_map(Clip::cases)
            .filter(|&(_, case)| case == passes)
            .map(|(rule_set, _)| rule_set)
            .collect()
    };
    assert_eq!(having(true), offered);
    assert_eq!(having(false), offered);
}

#[test]
fn every_file_beside_the_generator_is_a_clip_of_the_list() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("self-test");
    let files: BTreeSet<String> = fs::read_dir(directory)
        .expect("the directory of the clips")
        .filter_map(|entry| entry.expect("an entry").file_name().into_string().ok())
        .filter_map(|name| name.strip_suffix(".mp4").map(str::to_owned))
        .collect();
    let listed: BTreeSet<String> = CLIPS.iter().map(|clip| clip.name.to_owned()).collect();
    assert_eq!(files, listed);
}

#[test]
fn the_licence_beside_the_clips_is_the_one_of_the_test_media() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let read = |path: &str| fs::read_to_string(crates.join(path)).expect("a licence");
    assert_eq!(
        read("seizurecheck-cli/self-test/LICENSE-pse-test-media"),
        read("seizurecheck-testgen/vendor/pse-test-media/LICENSE")
    );
}

/// The Homebrew formula installs NOTICE and no licence file of its own for the clips.
#[test]
fn the_notice_holds_the_licence_of_the_clips() {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let licence = fs::read_to_string(root.join("self-test/LICENSE-pse-test-media"));
    let notice = fs::read_to_string(root.join("../../NOTICE"));
    assert!(words(&notice.expect("NOTICE")).contains(&words(&licence.expect("the licence"))));
}

/// The rendered frames of a clip's original.
fn original<T>(
    media: &TraceMedia,
    patterns: &PatternSet,
    clip: &Clip,
    with: impl FnOnce(&mut dyn FnMut() -> Option<SharedFrame>) -> T,
) -> T {
    if let Some((set, name)) = trace_name(clip) {
        let test = media.test(set, name).expect("a test of Trace");
        let definition = media.definition(test).expect("a definition");
        let mut frames = definition.frames().expect("frames");
        with(&mut || frames.next_shared())
    } else {
        let id = clip.name.strip_prefix("pattern-").expect("a pattern clip");
        let test = patterns.get(id).expect("a test of the pattern set");
        let mut frames = test.frames().expect("frames");
        with(&mut || frames.next_shared())
    }
}

/// Whether `code` is within one step of `offset + scale * numerator / denominator`.
fn is_near(code: u8, offset: i64, scale: i64, numerator: i64, denominator: i64) -> bool {
    let exact = offset * denominator + scale * numerator;
    (i64::from(code) * denominator - exact).abs() <= denominator
}

/// Whether narrow-range Y'CbCr with the BT.709 matrix, in 4:2:0 or 4:4:4, shows the RGB picture
/// `rgb`. A chroma sample is compared only where the picture has one colour around it, because an
/// encoder may filter the colours at an edge in more than one way.
fn shows(rgb: &[u8], width: usize, y: &[u8], cb: &[u8], cr: &[u8]) -> bool {
    let height = y.len() / width;
    let pixel = |column: usize, row: usize| {
        let at = (row * width + column) * 3;
        [rgb[at], rgb[at + 1], rgb[at + 2]].map(i64::from)
    };
    // Ten thousand times the luma.
    let luma = |[r, g, b]: [i64; 3]| 2126 * r + 7152 * g + 722 * b;
    let luma_agrees = (0..y.len()).all(|at| {
        let rgb = pixel(at % width, at / width);
        is_near(y[at], 16, 219, luma(rgb), 10_000 * 255)
    });
    // How many columns, and rows, share a chroma sample.
    let step = if cb.len() == y.len() { 1 } else { 2 };
    let chroma_agrees = (0..cb.len()).all(|at| {
        let (column, row) = (at % (width / step) * step, at / (width / step) * step);
        let rgb = pixel(column, row);
        let around = |at: usize, end: usize| at.saturating_sub(2)..(at + 4).min(end);
        let flat = around(row, height)
            .all(|row| around(column, width).all(|column| pixel(column, row) == rgb));
        !flat
            || (is_near(cb[at], 128, 224, 10_000 * rgb[2] - luma(rgb), 18_556 * 255)
                && is_near(cr[at], 128, 224, 10_000 * rgb[0] - luma(rgb), 15_748 * 255))
    });
    luma_agrees && chroma_agrees
}

#[test]
fn every_clip_decodes_to_the_rendered_original() {
    let media = TraceMedia::vendored().expect("the vendored Trace media");
    let patterns = PatternSet::synthetic().expect("the pattern set");
    let directory = tempfile::Builder::new().tempdir().expect("a directory");
    let (mut lossless, mut converted) = (0, 0);
    for clip in CLIPS {
        let path = directory.path().join(format!("{}.mp4", clip.name));
        fs::write(&path, clip.video).expect("the clip is written");
        let video = VideoFile::open_with(&path, &Options::default()).expect("the clip opens");
        original(&media, &patterns, clip, |next| {
            let mut count = 0;
            let mut known = Vec::new();
            for decoded in video {
                let decoded = decoded.expect("the frame decodes");
                let rendered = next().unwrap_or_else(|| panic!("{}: too many frames", clip.name));
                let rgb = rendered.samples.eight().expect("8 bits per sample");
                count += 1;
                let pixels = decoded.into_pixels();
                match pixels {
                    Pixels::PackedRgb(_) => lossless += 1,
                    _ => converted += 1,
                }
                // The renderer hands out one buffer for a picture that repeats.
                let is_known = known
                    .iter()
                    .any(|(samples, other): &(SharedSamples, Pixels)| {
                        samples.ptr_eq(&rendered.samples) && *other == pixels
                    });
                if is_known {
                    continue;
                }
                let agrees = match &pixels {
                    Pixels::PackedRgb(samples) => {
                        samples.len() == rgb.len()
                            && samples
                                .iter()
                                .zip(rgb)
                                .all(|(&one, &other)| one == u16::from(other))
                    }
                    Pixels::PlanarYCbCr8 { y, cb, cr, .. } => {
                        let width = usize::try_from(rendered.width).expect("a width");
                        shows(rgb, width, y, cb, cr)
                    }
                    Pixels::PlanarYCbCr { .. } => panic!("{}: more than 8 bits", clip.name),
                };
                assert!(agrees, "{}: frame {count} differs", clip.name);
                known.push((rendered.samples, pixels));
            }
            assert!(next().is_none(), "{}: only {count} frames", clip.name);
        });
    }
    // The clips cover a decoder that converts no colours and one that does.
    assert!(lossless > 0 && converted > 0, "{lossless} {converted}");
}
