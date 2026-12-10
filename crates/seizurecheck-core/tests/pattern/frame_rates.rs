//! The limits of a changing pattern at every rate of `FRAME_RATES` and at variable frame times.
//! A pattern is changing by what its pixels do within the last 0.5 s, so the frame rate decides
//! how many frames that window holds. The tests are those of the synthetic set that reverse
//! the contrast of stripes, at 960 x 540, half of 1920 x 1080 each way, with every length
//! halved and the reversals about as far apart in time as at 30 frames per second.
//! `area-changing-25.00`, `area-changing-25.04`, `changing-5-pairs` and `iso-changing-6-pairs`
//! test them at 1920 x 1080. One more test oscillates coarse stripes by the least the detector
//! sees, whose tiles turn changing by the moves of their stripes' ends.

use seizurecheck_testgen::pattern::{Motion, Pattern, Shape};
use seizurecheck_testgen::{FRAME_RATES, FrameRate, variable_frame_times};

use crate::support::{
    ALL_FAIL, ALL_PASS, Found, Layered, Verdicts, drawn_columns_at, flowing, layer,
    on_four_threads, rect, upright_stripes,
};

/// Level stripes with a period of `period` pixels, light at row 0.
fn level_stripes(period: i64) -> Pattern {
    Pattern::Stripes {
        a: 0,
        b: 1,
        period,
        duty: period / 2,
        light: 255,
        dark: 0,
        wave: None,
    }
}

/// `pattern` on `shape`, its contrast reversed every `every` frames, in a video of `frames`
/// frames at `fps`.
fn reversing(pattern: Pattern, shape: Shape, every: i64, fps: [u32; 2], frames: u32) -> Layered {
    Layered {
        fps,
        ..Layered::half_hd(
            frames,
            vec![layer(pattern, shape, Some(Motion::Reverse { every }))],
        )
    }
}

/// Upright stripes with a period of 10 pixels over `width` x 400 pixels from column 50 and row
/// 50. The frame has 518,400 pixels, and 324 x 400 are exactly a quarter of them.
///
/// The rows end 2 rows after the edge of a tile of 8 rows. That tile row fails the coherence
/// test on its own, because the last row has no stripe below it, and counts as the edge of the
/// pattern above it, see
/// `docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md`.
fn stripes_over(width: u32) -> (Pattern, Shape) {
    (upright_stripes(10, 255, 0), rect(50, 50, width, 400))
}

/// Level stripes over 960 x 300 pixels: 5 light stripes with a period of 60
/// pixels from row 60, or 6 with a period of 50 from row 50.
fn pairs(light_stripes: u32) -> (Pattern, Shape) {
    match light_stripes {
        5 => (level_stripes(60), rect(0, 60, 960, 300)),
        6 => (level_stripes(50), rect(0, 50, 960, 300)),
        _ => panic!("a test of 5 or 6 stripes"),
    }
}

/// The verdicts on `(pattern, shape)` reversing about every 0.27 s, as every 8 frames at 30
/// frames per second, for about 1.33 s.
fn at_rate(frame_rate: FrameRate, (pattern, shape): (Pattern, Shape)) -> Verdicts {
    let every = (8 * frame_rate.one_second).div_ceil(30);
    let frames = 4 * frame_rate.one_second / 3;
    reversing(
        pattern,
        shape,
        i64::try_from(every).expect("a small count"),
        frame_rate.array(),
        u32::try_from(frames).expect("a small count"),
    )
    .found()
    .verdicts
}

#[test]
fn a_changing_pattern_over_a_quarter_of_the_frame_fails_and_one_over_exactly_a_quarter_passes() {
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|rate| [(rate, 324, ALL_PASS), (rate, 325, ALL_FAIL)])
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, width, _)| {
        at_rate(frame_rate, stripes_over(width))
    });
    for (&(frame_rate, _, expected), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, expected, "{frame_rate:?}");
    }
}

#[test]
fn a_changing_pattern_of_six_pairs_fails_every_rule_set_and_one_of_five_passes() {
    // ISO 9241-391 needs more than 8 pairs when the pattern is stationary, so six pairs fail it
    // only because they change.
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|rate| [(rate, 5, ALL_PASS), (rate, 6, ALL_FAIL)])
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, count, _)| {
        at_rate(frame_rate, pairs(count))
    });
    for (&(frame_rate, _, expected), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, expected, "{frame_rate:?}");
    }
}

/// Upright stripes with a period of 40 pixels, stripes wider than a tile, over `width` x 400
/// pixels from column 50 and row 50, moving to and fro by half a pixel each way, the least the
/// detector sees, once every `every` frames, in a video of `frames` frames at `fps`. A stripe
/// end moves once each way per cycle. See `oscillation.rs` for the other stripes and amplitudes.
fn oscillating(width: u32, every: i64, fps: [u32; 2], frames: u32) -> Layered {
    let stripes = Pattern::Stripes {
        a: 1_024,
        b: 0,
        period: 40 * 1_024,
        duty: 20 * 1_024,
        light: 255,
        dark: 0,
        wave: None,
    };
    let motion = Motion::Oscillate {
        amp: 512,
        period: every,
    };
    Layered {
        fps,
        ..Layered::half_hd(
            frames,
            vec![layer(stripes, rect(50, 50, width, 400), Some(motion))],
        )
    }
}

/// The verdicts on [`oscillating`] stripes with a cycle of about 0.33 s, 10 frames at 30 frames
/// per second, for about 1.33 s, so the two moves of a turn fall within 0.5 s.
fn oscillating_at(frame_rate: FrameRate, width: u32) -> Verdicts {
    let every = (10 * frame_rate.one_second).div_ceil(30);
    let frames = 4 * frame_rate.one_second / 3;
    oscillating(
        width,
        i64::try_from(every).expect("a small count"),
        frame_rate.array(),
        u32::try_from(frames).expect("a small count"),
    )
    .found()
    .verdicts
}

#[test]
fn a_pattern_that_oscillates_by_the_least_the_detector_sees_fails_over_a_quarter_at_every_rate() {
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|rate| [(rate, 324, ALL_PASS), (rate, 325, ALL_FAIL)])
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, width, _)| {
        oscillating_at(frame_rate, width)
    });
    for (&(frame_rate, _, expected), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, expected, "{frame_rate:?}");
    }
}

/// The verdicts on [`oscillating`] stripes with a cycle of about a second, for about 1.5 s. The
/// move one way and the move back are about 0.5 s apart, so they never fall into one window, and
/// the tiles go by the way their edges last agreed on.
fn oscillating_once_a_second_at(frame_rate: FrameRate, width: u32) -> Verdicts {
    oscillating(
        width,
        i64::try_from(frame_rate.one_second).expect("a small count"),
        frame_rate.array(),
        u32::try_from(3 * frame_rate.one_second / 2).expect("a small count"),
    )
    .found()
    .verdicts
}

#[test]
fn a_pattern_that_oscillates_once_a_second_fails_over_a_quarter_at_every_rate() {
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|rate| [(rate, 324, ALL_PASS), (rate, 325, ALL_FAIL)])
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, width, _)| {
        oscillating_once_a_second_at(frame_rate, width)
    });
    for (&(frame_rate, _, expected), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, expected, "{frame_rate:?}");
    }
}

#[test]
fn at_variable_frame_times_the_limits_of_a_changing_pattern_hold() {
    enum Case {
        Reversing((Pattern, Shape), Verdicts),
        Oscillating(u32, Verdicts),
        OnceASecond(u32, Verdicts),
    }

    // The frames come 17, 33 and 50 ms apart for 1.33 s, the contrast reverses every 8 frames,
    // and the oscillating stripes have a cycle of 10 frames.
    let short_times = variable_frame_times(&[], 1_333);
    let short_frames = u32::try_from(short_times.len()).expect("a small count");
    // A cycle of 30 frames is about a second here, for 1.5 s.
    let long_times = variable_frame_times(&[], 1_500);
    let long_frames = u32::try_from(long_times.len()).expect("a small count");

    let cases = [
        Case::Reversing(stripes_over(324), ALL_PASS),
        Case::Reversing(stripes_over(325), ALL_FAIL),
        Case::Reversing(pairs(5), ALL_PASS),
        Case::Reversing(pairs(6), ALL_FAIL),
        Case::Oscillating(324, ALL_PASS),
        Case::Oscillating(325, ALL_FAIL),
        Case::OnceASecond(324, ALL_PASS),
        Case::OnceASecond(325, ALL_FAIL),
    ];
    let results = on_four_threads(&cases, |case| match case {
        Case::Reversing((pattern, shape), _) => {
            reversing(pattern.clone(), *shape, 8, [1_000, 1], short_frames)
                .found_at_milliseconds(&short_times)
                .verdicts
        }
        &Case::Oscillating(width, _) => {
            oscillating(width, 10, [1_000, 1], short_frames)
                .found_at_milliseconds(&short_times)
                .verdicts
        }
        &Case::OnceASecond(width, _) => {
            oscillating(width, 30, [1_000, 1], long_frames)
                .found_at_milliseconds(&long_times)
                .verdicts
        }
    });
    for (case, verdicts) in cases.iter().zip(results) {
        let expected = match *case {
            Case::Reversing(_, expected)
            | Case::Oscillating(_, expected)
            | Case::OnceASecond(_, expected) => expected,
        };
        assert_eq!(verdicts, expected);
    }
}

/// The code value at column `x` of upright stripes with a period of 10 pixels over columns 50
/// to 349 of a frame 960 pixels wide, 31.25% of it, on a grey of 128, in a left and a right
/// half of 15.6% each. The stripes of each half that `moved` lie a pixel to the right.
fn halves(x: u32, moved: [bool; 2]) -> u16 {
    if !(50..350).contains(&x) {
        return 128;
    }
    let shift = u32::from(moved[usize::from(x >= 200)]);
    if (x - 40 - shift) % 10 >= 5 { 0 } else { 255 }
}

#[test]
fn a_supported_turn_remains_read_at_half_a_second_at_every_rate() {
    // Both observed reversals retain corresponding support. ADR 0269 extends their readable
    // lifetime across the former half-second boundary; both cases now fail.
    // The stripes of each half move a pixel and, more than 0.5 s later, move back: a turn. One
    // half alone is changing over 15.6% of the frame and passes. The right half does the same
    // `apart` frames after the left. While the frame after the left half's move back lies in
    // the window of the frame after the right half's, both are changing, over the limit of 25%.
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|frame_rate| {
            let half_second = i64::try_from(frame_rate.half_second).expect("a small count");
            [(frame_rate, half_second - 1), (frame_rate, half_second)]
        })
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, apart)| {
        let half_second = i64::try_from(frame_rate.half_second).expect("a small count");
        let [per_second, seconds] = frame_rate.array();
        let (first, back) = (half_second + 1, 3 * half_second + 5);
        let times: Vec<i64> = (0..back + apart + half_second + 3).collect();
        drawn_columns_at(
            960,
            540,
            [seconds, per_second],
            &times,
            |frame| {
                let moved = |later: i64| (first + later..back + later).contains(&i64::from(frame));
                [moved(0), moved(apart)]
            },
            |&moved, x| halves(x, moved),
        )
        .verdicts
    });
    for (&(frame_rate, _), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, ALL_FAIL, "{frame_rate:?}");
    }
}

#[test]
fn a_supported_turn_remains_read_at_half_a_second_with_variable_frame_times() {
    // Continuous corresponding support keeps both turns eligible beyond half a second.
    // ADR 0269 changes the old 500 ms expectation from pass to fail.
    // The left half moves at 300 ms and back in the frame before the one at 1,500 ms, the right
    // half at 800 ms and back in the frame before the one 499 or 500 ms after that.
    let results = on_four_threads(&[499, 500], |&apart| {
        let times = variable_frame_times(&[300, 800, 1_500, 1_500 + apart], 2_700);
        let frame_at = |time: i64| times.iter().position(|&at| at == time).expect("a frame");
        let moved =
            |frame: usize, from: i64, to: i64| (frame_at(from)..frame_at(to) - 1).contains(&frame);
        drawn_columns_at(
            960,
            540,
            [1, 1_000],
            &times,
            |frame| {
                let frame = usize::try_from(frame).expect("a small count");
                [moved(frame, 300, 1_500), moved(frame, 800, 1_500 + apart)]
            },
            |&moved, x| halves(x, moved),
        )
        .verdicts
    });
    assert_eq!(results[0], ALL_FAIL);
    assert_eq!(results[1], ALL_FAIL);
}

/// Stripes with a period of 12 pixels, turned by 30 degrees, over a whole frame of 640 x 360
/// pixels, that pan by `per_frame[0] / per_frame[1]` of 1/1,024 pixel a frame for `frames`
/// frames at `fps`.
fn slow_slanted_pan(fps: [u32; 2], frames: usize, per_frame: [i64; 2]) -> Layered {
    let stripes = Pattern::Stripes {
        a: 887,
        b: 512,
        period: 12 * 1_024,
        duty: 6 * 1_024,
        light: 255,
        dark: 0,
        wave: None,
    };
    let motion = Motion::Drift {
        num: per_frame[0],
        den: per_frame[1],
    };
    Layered {
        width: 640,
        height: 360,
        fps,
        ..Layered::hd(
            u32::try_from(frames).expect("a small count"),
            vec![layer(stripes, Shape::Full, Some(motion))],
        )
    }
}

/// What the rule sets find in a [`slow_slanted_pan`] by 0.6 periods a second for 1.5 s at
/// `frame_rate`.
fn slow_slanted_pan_at(frame_rate: FrameRate) -> Found {
    let [per_second, seconds] = frame_rate.array();
    slow_slanted_pan(
        frame_rate.array(),
        3 * frame_rate.one_second / 2,
        [
            6 * 12 * 1_024 * i64::from(seconds) / 10,
            i64::from(per_second),
        ],
    )
    .found()
}

#[test]
fn a_slow_pan_across_slanted_stripes_flows_at_every_rate() {
    // The edges of slanted stripes cross a sample on a few lines in each frame, fewer than
    // agree at one frame from 50 frames per second on, and they agree over the frames of the
    // window of 0.5 s. A pan flows and meets no limit. The window has no other side to test
    // here: the flips that make a tile flow are counted over the same frames, so a pan whose
    // edges moved too long ago has no flips left either and is stationary.
    let results = on_four_threads(&FRAME_RATES, |&frame_rate| slow_slanted_pan_at(frame_rate));
    for (frame_rate, found) in FRAME_RATES.into_iter().zip(results) {
        assert_eq!(found, flowing(), "{frame_rate:?}");
    }
}

#[test]
fn at_variable_frame_times_a_slow_pan_across_slanted_stripes_flows() {
    // The frames come 17, 33 and 50 ms apart for 1.5 s, and the stripes move 0.24 pixels a
    // frame, 0.6 periods a second at the mean of 30 frames per second.
    let times = variable_frame_times(&[], 1_500);
    let pan = slow_slanted_pan([1_000, 1], times.len(), [6 * 12 * 1_024, 300]);
    assert_eq!(pan.found_at_milliseconds(&times), flowing());
}

#[test]
fn a_supported_turn_expires_at_one_second_with_variable_frame_times() {
    // Only the observed-turn lifetime is extended; the count and pulse windows remain 0.5 s.
    // These unchanged stripes preserve the support required by ADR 0269.
    // The actual returns occur at 1,500 ms and 999 or 1000 ms after it.
    // Observation age, rather than the following frame, determines concurrent eligibility.
    let results = on_four_threads(&[999, 1_000], |&apart| {
        let times = variable_frame_times(&[300, 800, 1_500, 1_500 + apart], 3_300);
        let frame_at = |time: i64| times.iter().position(|&at| at == time).expect("a frame");
        let moved =
            |frame: usize, from: i64, to: i64| (frame_at(from)..frame_at(to)).contains(&frame);
        for (from, to, x) in [(300, 1_500, 50), (800, 1_500 + apart, 200)] {
            let at = frame_at(to);
            assert_eq!(times[at], to);
            assert!(moved(at - 1, from, to));
            assert!(!moved(at, from, to));
            let side = usize::from(x >= 200);
            let mut before = [false; 2];
            before[side] = true;
            assert_ne!(halves(x, before), halves(x, [false; 2]));
        }
        drawn_columns_at(
            960,
            540,
            [1, 1_000],
            &times,
            |frame| {
                let frame = usize::try_from(frame).expect("a small count");
                [moved(frame, 300, 1_500), moved(frame, 800, 1_500 + apart)]
            },
            |&moved, x| halves(x, moved),
        )
        .verdicts
    });
    assert_eq!(results[0], ALL_FAIL);
    assert_eq!(results[1], ALL_PASS);
}

#[test]
fn a_supported_turn_expires_at_one_second_at_every_rate() {
    // Only the observed-turn lifetime is extended; the count and pulse windows remain 0.5 s.
    // These unchanged stripes preserve the support required by ADR 0269.
    // The stripes of each half move a pixel and, more than 0.5 s later, move back: a turn. One
    // half alone is changing over 15.6% of the frame and passes. The right half does the same
    // `apart` frames after the left. Each return is consumed on its observation frame.
    // Both halves are changing when the first return is less than one second old at the
    // second return, so their combined area exceeds 25%.
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|frame_rate| {
            let one_second = i64::try_from(frame_rate.one_second).expect("a small count");
            [
                (frame_rate, one_second - 1, ALL_FAIL),
                (frame_rate, one_second, ALL_PASS),
            ]
        })
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, apart, _)| {
        let half_second = i64::try_from(frame_rate.half_second).expect("a small count");
        let [per_second, seconds] = frame_rate.array();
        let (first, back) = (half_second + 1, 3 * half_second + 5);
        let times: Vec<i64> = (0..back + apart + half_second + 3).collect();
        drawn_columns_at(
            960,
            540,
            [seconds, per_second],
            &times,
            |frame| {
                let moved = |later: i64| (first + later..back + later).contains(&i64::from(frame));
                [moved(0), moved(apart)]
            },
            |&moved, x| halves(x, moved),
        )
        .verdicts
    });
    for (&(frame_rate, _, expected), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, expected, "{frame_rate:?}");
    }
}

#[test]
fn duplicate_frames_do_not_revive_turns_across_a_timestamp_gap() {
    let sparse = [0, 100, 200, 300, 1500, 1600, 1700, 2000, 2500, 2600];
    let dense: Vec<i64> = (0..=2600).step_by(100).collect();
    let moved_at = |time: i64| [(100..300).contains(&time), (200..1600).contains(&time)];
    for &time in &dense {
        let held = *sparse.iter().rev().find(|&&at| at <= time).unwrap();
        for x in 0..960 {
            assert_eq!(halves(x, moved_at(time)), halves(x, moved_at(held)));
        }
    }
    let check = |times: &[i64]| {
        drawn_columns_at(
            960,
            540,
            [1, 1000],
            times,
            |frame| moved_at(times[usize::try_from(frame).unwrap()]),
            |&moved, x| halves(x, moved),
        )
        .verdicts
    };
    let expected = check(&dense);
    assert_eq!(expected, ALL_PASS);
    assert_eq!(check(&sparse), expected);
}
