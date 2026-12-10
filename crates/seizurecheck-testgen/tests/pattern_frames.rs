//! Renders every test of the pattern set and compares each video with the SHA3-256 digest of the
//! frames that the set's prototype drew, in `data/pattern-video-digests.csv`. `data/README.md`
//! says how the digests were made. Equal digests mean that every platform tests the same frames,
//! and that they are the frames the expected verdicts were measured on.

mod support;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use seizurecheck_testgen::pattern::{
    ExpectedWarning, Pattern, PatternSet, PatternTest, Shape, StatedViewing,
};
use seizurecheck_testgen::trace::Verdict;
use seizurecheck_testgen::{ColourEncoding, Rational, Samples, SharedSamples};
use sha3::{Digest, Sha3_256};
use support::video_digest;

fn synthetic_set() -> &'static PatternSet {
    static SET: OnceLock<PatternSet> = OnceLock::new();
    SET.get_or_init(|| PatternSet::synthetic().expect("the set reads"))
}

/// The frame count of `test` and the digest of its rendered video.
fn rendered_digest(test: &PatternTest) -> (u32, String) {
    let mut frames_iter = test.frames().expect("a test that renders");
    let frame_bytes = u64::from(test.width)
        .saturating_mul(u64::from(test.height))
        .saturating_mul(3);
    let seen_limit = ((64 << 20) / usize::try_from(frame_bytes).unwrap_or(usize::MAX)).clamp(2, 16);
    let mut frames = 0;
    let mut digests = Vec::with_capacity(usize::try_from(test.frames).unwrap_or(0));
    let mut seen: Vec<(SharedSamples, Vec<u8>)> = Vec::new();
    while let Some(frame) = frames_iter.next_shared() {
        let bytes = frame
            .samples
            .eight()
            .unwrap_or_else(|| panic!("{}: the set is 8 bit", test.id));
        let digest = if let Some((_, digest)) = seen
            .iter()
            .find(|(picture, _)| picture.ptr_eq(&frame.samples))
        {
            digest.clone()
        } else if let Some((_, digest)) = seen
            .iter()
            .find(|(picture, _)| picture.eight() == Some(bytes))
        {
            digest.clone()
        } else {
            let digest = Sha3_256::digest(bytes).to_vec();
            if seen.len() == seen_limit {
                seen.remove(0);
            }
            seen.push((frame.samples, digest.clone()));
            digest
        };
        digests.push(digest);
        frames += 1;
    }
    (frames, video_digest(&digests))
}

fn listed_digests() -> BTreeMap<String, (u32, String)> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/pattern-video-digests.csv");
    csv::Reader::from_path(path)
        .expect("the digest list opens")
        .records()
        .map(|record| record.expect("every row reads"))
        .map(|record| {
            (
                record[0].to_owned(),
                (
                    record[1].parse().expect("a frame count"),
                    record[2].to_owned(),
                ),
            )
        })
        .collect()
}

#[test]
fn every_video_of_the_set_has_the_frames_of_its_digest() {
    let set = synthetic_set();
    let tests = set.tests();
    let next = AtomicUsize::new(0);
    let worker_count = thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(8);
    // Up to eight threads share the videos, each rendered on its own.
    let found: BTreeMap<String, (u32, String)> = thread::scope(|scope| {
        let workers: Vec<_> = (0..worker_count)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = Vec::new();
                    while let Some(test) = tests.get(next.fetch_add(1, Ordering::Relaxed)) {
                        found.push((test.id.clone(), rendered_digest(test)));
                    }
                    found
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().expect("a worker that finished"))
            .collect()
    });
    let listed = listed_digests();
    assert_eq!(
        found.keys().collect::<Vec<_>>(),
        listed.keys().collect::<Vec<_>>(),
        "the list has one row per test"
    );
    let differing: Vec<&String> = listed
        .iter()
        .filter(|&(id, digest)| found.get(id) != Some(digest))
        .map(|(id, _)| id)
        .collect();
    assert!(differing.is_empty(), "videos that differ: {differing:?}");
}

#[test]
fn the_set_holds_118_tests_in_the_four_sizes_of_the_pattern_model() {
    let set = synthetic_set();
    assert_eq!(set.tests().len(), 118);
    let mut sizes: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for test in set.tests() {
        *sizes.entry((test.width, test.height)).or_default() += 1;
    }
    assert_eq!(
        sizes,
        BTreeMap::from([((1280, 720), 2), ((1920, 1080), 114), ((3840, 2160), 2)])
    );
}

#[test]
fn a_test_reads_with_its_expectations_and_its_viewing_condition() {
    let set = synthetic_set();
    let pairs = set.get("pairs-6").expect("a test of the set");
    assert_eq!(
        (pairs.width, pairs.height, pairs.frames, pairs.background),
        (1920, 1080, 16, 0)
    );
    assert_eq!(
        pairs.frame_rate(),
        Rational {
            numerator: 30,
            denominator: 1
        }
    );
    assert_eq!(
        [
            pairs.expect.itu,
            pairs.expect.ofcom,
            pairs.expect.iso,
            pairs.expect.nhk
        ],
        [Verdict::Fail, Verdict::Fail, Verdict::Pass, Verdict::Fail]
    );
    assert!(matches!(
        pairs.layers[0].pattern,
        Pattern::Stripes {
            period: 100,
            duty: 50,
            ..
        }
    ));
    assert_eq!(
        pairs.layers[0].shape,
        Shape::Rect {
            x: 0,
            y: 100,
            w: 1920,
            h: 600
        }
    );
    let stated = set.get("viewing-1.6h-period-2").expect("a test of the set");
    assert_eq!(
        stated.viewing,
        Some(StatedViewing {
            screen_width_mm: 480,
            screen_height_mm: 270,
            viewing_distance_mm: 432
        })
    );
    let checker = set.get("checker-8").expect("a test of the set");
    assert_eq!(checker.warns, vec![ExpectedWarning::UncountedPattern]);
}

/// The code value at column `x` and row `y` of frame `frame`.
fn at(test: &PatternTest, frame: u32, x: usize, y: usize) -> u16 {
    test.code_values(frame)[y * usize::try_from(test.width).expect("a width") + x]
}

#[test]
fn stripes_wrap_backwards_across_the_largest_period() {
    let set = synthetic_set();
    let mut test = set.get("pairs-6").expect("a stripe test").clone();
    test.width = 4;
    test.height = 1;
    test.layers[0].shape = Shape::Full;
    test.layers[0].pattern = Pattern::Stripes {
        a: -1,
        b: 0,
        period: i64::MAX,
        duty: 1,
        wave: None,
        light: 255,
        dark: 0,
    };
    assert_eq!(test.code_values(0), [255, 0, 0, 0]);
    test.layers[0].shape = Shape::Rect {
        x: 2,
        y: 0,
        w: 2,
        h: 1,
    };
    if let Pattern::Stripes { a, .. } = &mut test.layers[0].pattern {
        *a = i64::MAX;
    }
    assert_eq!(test.code_values(0), [0, 0, 255, 255]);
}

#[test]
fn stripes_are_light_at_the_start_of_each_period_inside_their_shape() {
    let set = synthetic_set();
    let pairs = set.get("pairs-6").expect("a test of the set");
    // Rows 100 to 699 hold stripes with a period of 100 rows, light for the first 50.
    assert_eq!(at(pairs, 0, 0, 99), 0);
    assert_eq!(at(pairs, 0, 0, 100), 255);
    assert_eq!(at(pairs, 0, 1919, 149), 255);
    assert_eq!(at(pairs, 0, 0, 150), 0);
    assert_eq!(at(pairs, 0, 0, 699), 0);
    assert_eq!(at(pairs, 0, 0, 700), 0);
}

#[test]
fn a_reversed_layer_swaps_light_and_dark_and_a_flashed_one_disappears() {
    let set = synthetic_set();
    // Contrast reversal every 8 frames.
    let reversing = set.get("area-changing-25.00").expect("a test of the set");
    let first = reversing.code_values(0);
    let reversed = reversing.code_values(8);
    let changed = first.iter().zip(&reversed).filter(|(a, b)| a != b).count();
    assert_eq!(
        changed,
        648 * 800,
        "every pixel of the 648 x 800 pattern swaps"
    );
    assert_eq!(reversing.code_values(16), first);
    // Shown for 14 frames, then hidden for 1,000.
    let shown = set.get("shown-14-frames").expect("a test of the set");
    assert!(shown.code_values(13).contains(&255));
    assert!(shown.code_values(14).iter().all(|&value| value == 0));
}

#[test]
fn a_drift_moves_the_stripes_by_its_offset() {
    let set = synthetic_set();
    let drift = set
        .get("drift-3-periods-per-second")
        .expect("a test of the set");
    let Pattern::Stripes { a, b, .. } = drift.layers[0].pattern else {
        panic!("stripes");
    };
    assert_eq!((a, b), (1, 0), "upright stripes along the columns");
    // Two pixels a frame: column 2 of frame 1 shows what column 4 of frame 0 shows.
    assert_eq!(at(drift, 1, 2, 0), at(drift, 0, 4, 0));
    assert_ne!(at(drift, 0, 0, 0), at(drift, 0, 10, 0));
}

#[test]
fn frames_in_other_content_carry_the_code_values_unchanged() {
    let set = synthetic_set();
    let pairs = set.get("pairs-6").expect("a test of the set");
    let frame = pairs
        .frames_as(ColourEncoding::Bt2100Pq, 10)
        .expect("8-bit code values fit 10 bits")
        .next()
        .expect("a first frame");
    assert_eq!(frame.colour_encoding, ColourEncoding::Bt2100Pq);
    let Samples::Sixteen(samples) = frame.samples else {
        panic!("10-bit samples are 16 bits wide");
    };
    let pixel = (100 * 1920) * 3;
    assert_eq!(&samples[pixel..pixel + 3], &[255, 255, 255]);
}

#[test]
fn a_set_that_repeats_an_id_or_has_another_version_is_refused() {
    let test = r#"{"id": "a", "note": "", "width": 4, "height": 4, "fps": [30, 1], "frames": 1,
        "background": 0, "layers": [], "expect": {"itu": "pass", "ofcom": "pass", "iso": "pass",
        "nhk": "pass"}}"#;
    assert!(PatternSet::parse(&format!(r#"{{"schema": 1, "tests": [{test}]}}"#)).is_ok());
    assert!(PatternSet::parse(&format!(r#"{{"schema": 1, "tests": [{test}, {test}]}}"#)).is_err());
    assert!(PatternSet::parse(&format!(r#"{{"schema": 2, "tests": [{test}]}}"#)).is_err());
    let unknown = test.replace(r#""frames": 1"#, r#""frames": 1, "speed": 2"#);
    assert!(PatternSet::parse(&format!(r#"{{"schema": 1, "tests": [{unknown}]}}"#)).is_err());
}

/// A one-test set with `layer` as its only layer.
fn with_layer(layer: &str) -> PatternSet {
    PatternSet::parse(&format!(
        r#"{{"schema": 1, "tests": [{{"id": "a", "note": "", "width": 4, "height": 4,
        "fps": [30, 1], "frames": 2, "background": 0, "layers": [{layer}], "expect": {{"itu":
        "pass", "ofcom": "pass", "iso": "pass", "nhk": "pass"}}}}]}}"#
    ))
    .expect("the set reads")
}

#[test]
fn a_motion_of_type_none_keeps_the_pattern_still() {
    let set = with_layer(
        r#"{"pattern": {"type": "stripes", "a": 1, "b": 0, "period": 2, "duty": 1, "light": 255,
        "dark": 0}, "shape": {"type": "full"}, "motion": {"type": "none"}}"#,
    );
    let test = set.get("a").expect("the test");
    assert_eq!(test.code_values(0), test.code_values(1));
    assert_eq!(test.code_values(0)[..4], [255, 0, 255, 0]);
}

/// The stripes of `with_layer` tests that oscillate once every `period` frames.
fn oscillating(period: u32) -> PatternSet {
    with_layer(&format!(
        r#"{{"pattern": {{"type": "stripes", "a": 1, "b": 0, "period": 2, "duty": 1, "light": 255,
        "dark": 0}}, "shape": {{"type": "full"}}, "motion": {{"type": "oscillate", "amp": 1,
        "period": {period}}}}}"#
    ))
}

#[test]
fn an_oscillation_needs_two_frames_or_more() {
    assert!(oscillating(2).get("a").expect("the test").frames().is_ok());
    let error = oscillating(1).get("a").expect("the test").frames().err();
    assert!(
        error.is_some_and(|error| error.to_string().contains("shorter than two frames")),
        "half a period of 0 frames divides by 0"
    );
}

/// Bars of `widths` along the columns.
fn bars(widths: &str) -> PatternSet {
    with_layer(&format!(
        r#"{{"pattern": {{"type": "bars", "a": 1, "b": 0, "widths": [{widths}], "light": 255,
        "dark": 0}}, "shape": {{"type": "full"}}}}"#
    ))
}

#[test]
fn bars_count_every_prefix_sum_up_to_the_phase() {
    // Widths 3, -2 and 1 repeat every 2 columns and have the prefix sums 3, 1 and 2. At phase 0
    // none is passed, light; at phase 1 one is, the sum 1 after the sum 3, dark.
    let set = bars("3, -2, 1");
    let test = set.get("a").expect("the test");
    assert_eq!(test.code_values(0)[..4], [255, 0, 255, 0]);
}

#[test]
fn bars_need_a_positive_length() {
    assert!(bars("1, 0").get("a").expect("the test").frames().is_ok());
    let error = bars("1, -1").get("a").expect("the test").frames().err();
    assert!(error.is_some_and(|error| error.to_string().contains("no length")));
}
