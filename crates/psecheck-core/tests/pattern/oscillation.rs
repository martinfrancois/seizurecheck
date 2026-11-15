//! An oscillating pattern is a changing pattern whatever the width of its stripes and however
//! little it moves. The motion stage sorts each tile by the flips of its pixels, and a pixel
//! flips only when an edge of its stripe passes it, so a tile that lies between the edges of
//! stripes that move to and fro sees no flip. Such a tile is judged by the moves of its stripes'
//! ends, see the section "Motion" of `docs/architecture/pattern-model.md`.
//!
//! The rectangles lie on a grey surround that differs critically from both stripes, as in
//! `tile_edges.rs`. Upright stripes are found along rows and level ones along columns, so the
//! rectangles of the limits are at least 6 periods of the coarsest stripes long in that
//! direction.

use psecheck_core::analysis::Analysis;
use psecheck_core::pattern::{PatternKind, PatternWarningKind};
use psecheck_core::rule_set::ITU_R_BT1702_3;
use psecheck_testgen::pattern::{Motion, Pattern, PatternLayer, Shape};

use crate::support::{
    ALL_FAIL, ALL_PASS, Layered, Verdicts, drawn, drawn_analysis, layer, rect, warning_kinds,
};

/// Stripes of `period` pixels, half light and half dark, whose normal is turned by `degrees`
/// from the rows: 0 is upright, 90 level. The weights are 1,024 times the cosine and sine, and
/// lengths are in 1/1,024 pixel.
fn stripes(degrees: u32, period: i64) -> Pattern {
    let (a, b) = match degrees {
        0 => (1_024, 0),
        30 => (887, 512),
        45 => (DIAGONAL, DIAGONAL),
        90 => (0, 1_024),
        _ => panic!("an angle of the tests"),
    };
    Pattern::Stripes {
        a,
        b,
        period: period * 1_024,
        duty: period * 512,
        light: 255,
        dark: 0,
        wave: None,
    }
}

/// 1,024 times the cosine of 45 degrees: the weight of either axis in stripes at 45 degrees, and
/// the half of a diagonal step of 1.414 pixels, in 1,024ths of a pixel.
const DIAGONAL: i64 = 724;

/// The orientations: upright, level and two slants.
const ANGLES: [u32; 4] = [0, 90, 45, 30];

/// The layers of `pattern` on `shape` over a grey of 128.
fn on_grey(pattern: Pattern, shape: Shape, motion: Option<Motion>) -> Vec<PatternLayer> {
    vec![
        layer(
            Pattern::Flat {
                grey: 128,
                light: 0,
                dark: 0,
            },
            Shape::Full,
            None,
        ),
        layer(pattern, shape, motion),
    ]
}

/// Stripes of `period` pixels turned by `degrees` over `shape` at 1920 x 1080, moving to and fro
/// by up to `amp` 1,024ths of a pixel each way once every `every` frames, for 30 frames.
fn oscillating(degrees: u32, period: i64, amp: i64, every: i64, shape: Shape) -> Layered {
    let motion = Motion::Oscillate { amp, period: every };
    Layered::hd(30, on_grey(stripes(degrees, period), shape, Some(motion)))
}

/// The verdicts of [`oscillating`] stripes with a cycle of 10 frames.
fn verdicts(degrees: u32, period: i64, amp: i64, shape: Shape) -> Verdicts {
    oscillating(degrees, period, amp, 10, shape)
        .found()
        .verdicts
}

/// The largest area of a failure of `kind` under ITU-R, 0 when there is none.
fn largest(analysis: &Analysis, kind: PatternKind) -> u64 {
    analysis.results[0]
        .pattern
        .as_ref()
        .map_or(&[][..], |pattern| &pattern.failures[..])
        .iter()
        .filter(|failure| failure.kind == kind)
        .map(|failure| failure.area_pixels)
        .max()
        .unwrap_or(0)
}

/// The issue's coarse stripes: a period of 120 pixels, stripes 60 wide.
const COARSE: i64 = 120;

/// One pixel, in the generator's units.
const PIXEL: i64 = 1_024;

/// The least movement the detector sees in stripes turned by `degrees`: each edge moves by one
/// sample of the line the stripes are found along at every turn. Upright and level stripes are
/// found along rows or columns, a step of one pixel, so they move by half a pixel each way.
/// Stripes at 30 degrees are found along rows too, and half a pixel across them moves their edges
/// by more than half a pixel along a row. Stripes at 45 degrees are found along a diagonal, a step
/// of 1.414 pixels, so they move by 0.707 pixels each way. Less than that leaves the edges on some
/// lines where they are, and stripes whose edges never move are a stationary pattern.
fn floor(degrees: u32) -> i64 {
    if degrees == 45 { DIAGONAL } else { PIXEL / 2 }
}

/// 888 x 584 pixels from column and row 106, 25.009% of the frame, and the same turned: 888
/// pixels hold more than 7 periods of the coarse stripes.
const OVER_A_QUARTER: [Shape; 2] = [rect(106, 106, 888, 584), rect(106, 106, 584, 888)];

/// 760 x 682 pixels from column and row 106, 24.996% of the frame, and the same turned.
const UNDER_A_QUARTER: [Shape; 2] = [rect(106, 106, 760, 682), rect(106, 106, 682, 760)];

#[test]
fn an_oscillating_pattern_of_coarse_stripes_over_a_quarter_fails() {
    // Issue 102: stripes 60 pixels wide that move to and fro by up to 5 pixels. Their edges
    // cross only the tiles at the stripes' edges, and the tiles between see no flip.
    for (degrees, shape) in [0, 90].into_iter().zip(OVER_A_QUARTER) {
        assert_eq!(
            verdicts(degrees, COARSE, 5 * PIXEL, shape),
            ALL_FAIL,
            "{degrees} degrees"
        );
    }
}

#[test]
fn a_pattern_that_oscillates_by_one_pixel_over_a_quarter_fails() {
    // The measurement in the comments of issue 102: stripes with a period of 20 pixels moving to
    // and fro by up to 1 pixel. A tile that holds one edge per line flips 6 of 16 pixels within
    // 0.5 s, fewer than half.
    for period in [20, COARSE] {
        for (degrees, shape) in [0, 90].into_iter().zip(OVER_A_QUARTER) {
            assert_eq!(
                verdicts(degrees, period, PIXEL, shape),
                ALL_FAIL,
                "period {period}, {degrees} degrees"
            );
        }
    }
}

#[test]
fn a_pattern_whose_edges_move_by_one_pixel_over_a_quarter_fails() {
    // The least movement the detector sees, see [`floor`].
    for period in [20, COARSE] {
        for (degrees, shape) in [0, 90].into_iter().zip(OVER_A_QUARTER) {
            assert_eq!(
                verdicts(degrees, period, floor(degrees), shape),
                ALL_FAIL,
                "period {period}, {degrees} degrees"
            );
        }
    }
}

#[test]
fn an_oscillating_pattern_at_or_under_a_quarter_passes_whatever_its_stripes() {
    for period in [20, COARSE] {
        for amp in [PIXEL / 2, PIXEL, 5 * PIXEL] {
            for (degrees, shape) in [0, 90].into_iter().zip(UNDER_A_QUARTER) {
                assert_eq!(
                    verdicts(degrees, period, amp, shape),
                    ALL_PASS,
                    "period {period}, amplitude {amp}, {degrees} degrees"
                );
            }
        }
    }
}

#[test]
fn every_tile_of_an_oscillating_pattern_is_changing_in_every_orientation() {
    // 1,440 x 720 pixels from column and row 96, half of the frame: the largest changing area is
    // the whole area the stationary limit counts, for coarse and fine stripes moving by 5 pixels,
    // by 1 pixel and by the least the detector sees each way.
    for degrees in ANGLES {
        for period in [20, COARSE] {
            for amp in [floor(degrees), PIXEL, 5 * PIXEL] {
                let analysis = oscillating(degrees, period, amp, 10, rect(96, 96, 1_440, 720))
                    .analysis(&[ITU_R_BT1702_3]);
                let stationary = largest(&analysis, PatternKind::Stationary);
                assert!(stationary > 0, "{degrees} degrees, period {period}");
                assert_eq!(
                    largest(&analysis, PatternKind::Changing),
                    stationary,
                    "{degrees} degrees, period {period}, amplitude {amp}"
                );
            }
        }
    }
}

#[test]
fn every_tile_of_an_oscillating_pattern_is_changing_at_640_x_360() {
    // 480 x 288 pixels from column and row 32, 60% of the frame, where tiles are 8 pixels a
    // side: fine and coarse stripes for that frame, moving by the least the detector sees and by
    // 1 pixel each way.
    for degrees in ANGLES {
        for period in [8, 40] {
            for amp in [floor(degrees), PIXEL] {
                let analysis = Layered {
                    width: 640,
                    height: 360,
                    ..oscillating(degrees, period, amp, 10, rect(32, 32, 480, 288))
                }
                .analysis(&[ITU_R_BT1702_3]);
                let stationary = largest(&analysis, PatternKind::Stationary);
                assert!(stationary > 0, "{degrees} degrees, period {period}");
                assert_eq!(
                    largest(&analysis, PatternKind::Changing),
                    stationary,
                    "{degrees} degrees, period {period}, amplitude {amp}"
                );
            }
        }
    }
}

#[test]
fn a_drift_that_speeds_up_is_never_changing() {
    // Upright stripes with a period of 20 pixels over 1,440 x 720 pixels from column and row 96
    // drift at 0.1 pixels a frame, and 0.04 pixels a frame faster at every frame, for 60 frames.
    // Every stripe moves one way, so no tile turns, and once it is fast enough the pattern
    // flows.
    let analysis = drawn_analysis(
        1_920,
        1_080,
        60,
        |frame, x, y| {
            if !(96..1_536).contains(&x) || !(96..816).contains(&y) {
                return 128;
            }
            let frame = i64::from(frame);
            // 0.1 frame + 0.02 frame^2 pixels, in 1,024ths of a pixel.
            let offset = (2 * 1_024 * frame + 4 * 1_024 * frame * frame / 10) / 20;
            let along = (i64::from(x) * PIXEL - offset).rem_euclid(20 * PIXEL);
            if along < 10 * PIXEL { 255 } else { 0 }
        },
        &[ITU_R_BT1702_3],
    );
    assert_eq!(largest(&analysis, PatternKind::Changing), 0);
    assert!(
        warning_kinds(analysis.results[0].pattern.as_ref())
            .contains(&PatternWarningKind::FlowingPattern)
    );
}

/// A number from -2 to 2 for the pixel at `x`, `y` of `frame`, from a fixed hash, so every run
/// sees the same noise.
fn uniform(frame: u32, x: u32, y: u32, salt: u64) -> i64 {
    let seed = (u64::from(frame) << 42) ^ (u64::from(y) << 21) ^ u64::from(x);
    let mixed = (seed * 2 + salt).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    i64::try_from((mixed ^ (mixed >> 29)) % 5).expect("a small number") - 2
}

/// Upright stripes of `period` pixels, code values 120 and 60, over 588 x 1,080 pixels from
/// column 100, 30.6% of the frame, on a grey of 128, for 45 frames. Each edge is a ramp 2
/// pixels wide, and every pixel gets noise with a standard deviation of 2 code values, new in
/// each frame. From frame 15 on, the stripes jump `amp` 1,024ths of a pixel to one side and
/// back once every 5 frames.
fn noisy(period: i64, amp: i64) -> Verdicts {
    const RAMP: i64 = 2 * PIXEL;
    drawn(1920, 1080, 45, |frame, x, y| {
        let offset = if frame >= 15 && frame / 5 % 2 == 1 {
            amp
        } else {
            0
        };
        let grey = if (100..688).contains(&x) {
            // The distance to the nearer edge along the row, positive in the light stripe.
            let along = (i64::from(x) * PIXEL + PIXEL / 2 - offset).rem_euclid(period * PIXEL);
            let half = period * PIXEL / 2;
            let distance = if along < half {
                along.min(half - along)
            } else {
                -(along - half).min(period * PIXEL - along)
            };
            60 + 60 * (distance + RAMP / 2).clamp(0, RAMP) / RAMP
        } else {
            128
        };
        let noise = uniform(frame, x, y, 0) + uniform(frame, x, y, 1);
        u16::try_from((grey + noise).clamp(0, 255)).expect("a code value")
    })
    .verdicts
}

#[test]
fn a_still_pattern_under_noise_stays_stationary() {
    // Noise moves the ends of a stripe by a pixel here and there, each end on its own, so it
    // changes the width of the stripes about as often as it moves them. The pattern stays
    // stationary and under the limit of 40%.
    for period in [20, 48, COARSE] {
        assert_eq!(noisy(period, 0), ALL_PASS, "period {period}");
    }
}

#[test]
fn an_oscillating_pattern_under_noise_is_changing() {
    // The same stripes and noise, jumping by 1 pixel to one side and back: a changing pattern
    // over the limit of 25%.
    for period in [20, 48, COARSE] {
        assert_eq!(noisy(period, PIXEL), ALL_FAIL, "period {period}");
    }
}
