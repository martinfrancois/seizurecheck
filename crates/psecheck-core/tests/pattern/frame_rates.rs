//! The limits of a changing pattern at every rate of `FRAME_RATES` and at variable frame times.
//! A pattern is changing by what its pixels do within the last 0.5 s, so the frame rate decides
//! how many frames that window holds. The tests are those of the synthetic set that reverse
//! the contrast of stripes, at 960 x 540, half of 1920 x 1080 each way, with every length
//! halved and the reversals about as far apart in time as at 30 frames per second.
//! `area-changing-25.00`, `area-changing-25.04`, `changing-5-pairs` and `iso-changing-6-pairs`
//! test them at 1920 x 1080.

use psecheck_testgen::pattern::{Motion, Pattern, Shape};
use psecheck_testgen::{FRAME_RATES, FrameRate, variable_frame_times};

use crate::support::{ALL_FAIL, ALL_PASS, Layered, Verdicts, layer, rect, upright_stripes};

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
    for frame_rate in FRAME_RATES {
        assert_eq!(
            at_rate(frame_rate, stripes_over(324)),
            ALL_PASS,
            "{frame_rate:?}"
        );
        assert_eq!(
            at_rate(frame_rate, stripes_over(325)),
            ALL_FAIL,
            "{frame_rate:?}"
        );
    }
}

#[test]
fn a_changing_pattern_of_six_pairs_fails_every_rule_set_and_one_of_five_passes() {
    // ISO 9241-391 needs more than 8 pairs when the pattern is stationary, so six pairs fail it
    // only because they change.
    for frame_rate in FRAME_RATES {
        assert_eq!(at_rate(frame_rate, pairs(5)), ALL_PASS, "{frame_rate:?}");
        assert_eq!(at_rate(frame_rate, pairs(6)), ALL_FAIL, "{frame_rate:?}");
    }
}

#[test]
fn at_variable_frame_times_the_limits_of_a_changing_pattern_hold() {
    // The frames come 17, 33 and 50 ms apart for 1.33 s, and the contrast reverses every 8
    // frames.
    let times = variable_frame_times(&[], 1_333);
    let frames = u32::try_from(times.len()).expect("a small count");
    let verdicts = |(pattern, shape): (Pattern, Shape)| {
        reversing(pattern, shape, 8, [1_000, 1], frames)
            .found_at_milliseconds(&times)
            .verdicts
    };
    assert_eq!(verdicts(stripes_over(324)), ALL_PASS);
    assert_eq!(verdicts(stripes_over(325)), ALL_FAIL);
    assert_eq!(verdicts(pairs(5)), ALL_PASS);
    assert_eq!(verdicts(pairs(6)), ALL_FAIL);
}
