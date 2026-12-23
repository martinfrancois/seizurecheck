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

use seizurecheck_core::pattern::{PatternKind, PatternWarningKind};
use seizurecheck_core::rule_set::ITU_R_BT1702_3;
use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
use seizurecheck_testgen::pattern::{Motion, Pattern, PatternLayer, Shape};

use crate::support::{
    ALL_FAIL, ALL_PASS, Ending, Layered, Verdicts, WITH_A_PATTERN_RULE, analyse_frames,
    analyse_frames_ending, drawn_by_key, drawn_by_key_analysis, drawn_by_key_frames, drawn_columns,
    drawn_columns_analysis, fill_row_from, found, from_3_2_picture_heights, largest, layer,
    on_four_threads, rect, repeat_first_row, warning_kinds,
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

/// The issue's coarse stripes: a period of 120 pixels, stripes 60 wide.
const COARSE: i64 = 120;

/// One pixel, in the generator's units.
const PIXEL: i64 = 1_024;

/// The least movement the detector sees, each way: at every turn each edge moves by one sample
/// of the line its stripes are found along. Upright and level stripes are found along rows or
/// columns, a step of one pixel. Stripes at 30 degrees are found along rows too, and half a pixel
/// across them moves their edges by more than half a pixel along a row. Stripes at 45 degrees are
/// found along a diagonal, a step of 1.414 pixels: half a pixel across them moves the edge on
/// some of those lines and leaves it on others, and the edges that moved agree on a way, which
/// turns their tiles (issue 132). Stripes whose edges never move are a stationary pattern.
const FLOOR: i64 = PIXEL / 2;

/// 888 x 584 pixels from column and row 106, 25.009% of the frame, and the same turned: 888
/// pixels hold more than 7 periods of the coarse stripes.
const OVER_A_QUARTER: [Shape; 2] = [rect(106, 106, 888, 584), rect(106, 106, 584, 888)];

/// 760 x 682 pixels from column and row 106, 24.996% of the frame, and the same turned.
const UNDER_A_QUARTER: [Shape; 2] = [rect(106, 106, 760, 682), rect(106, 106, 682, 760)];

#[test]
fn an_oscillating_pattern_of_coarse_stripes_over_a_quarter_fails() {
    // Issue 102: stripes 60 pixels wide that move to and fro by up to 5 pixels. Their edges
    // cross only the tiles at the stripes' edges, and the tiles between see no flip.
    let cases = [(0, OVER_A_QUARTER[0]), (90, OVER_A_QUARTER[1])];
    let results = on_four_threads(&cases, |&(degrees, shape)| {
        verdicts(degrees, COARSE, 5 * PIXEL, shape)
    });
    for (&(degrees, _), found) in cases.iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "{degrees} degrees");
    }
}

#[test]
fn a_pattern_that_oscillates_by_one_pixel_over_a_quarter_fails() {
    // The measurement in the comments of issue 102: stripes with a period of 20 pixels moving to
    // and fro by up to 1 pixel. A tile that holds one edge per line flips 6 of 16 pixels within
    // 0.5 s, fewer than half.
    let cases: Vec<_> = [20, COARSE]
        .into_iter()
        .flat_map(|period| {
            [0, 90]
                .into_iter()
                .zip(OVER_A_QUARTER)
                .map(move |(degrees, shape)| (period, degrees, shape))
        })
        .collect();
    let results = on_four_threads(&cases, |&(period, degrees, shape)| {
        verdicts(degrees, period, PIXEL, shape)
    });
    for (&(period, degrees, _), found) in cases.iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "period {period}, {degrees} degrees");
    }
}

#[test]
fn a_pattern_whose_edges_move_by_one_pixel_over_a_quarter_fails() {
    // The least movement the detector sees, see [`FLOOR`].
    let cases: Vec<_> = [20, COARSE]
        .into_iter()
        .flat_map(|period| {
            [0, 90]
                .into_iter()
                .zip(OVER_A_QUARTER)
                .map(move |(degrees, shape)| (period, degrees, shape))
        })
        .collect();
    let results = on_four_threads(&cases, |&(period, degrees, shape)| {
        verdicts(degrees, period, FLOOR, shape)
    });
    for (&(period, degrees, _), found) in cases.iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "period {period}, {degrees} degrees");
    }
}

#[test]
fn an_oscillating_pattern_at_or_under_a_quarter_passes_whatever_its_stripes() {
    let mut cases = Vec::new();
    for period in [20, COARSE] {
        for amp in [PIXEL / 2, PIXEL, 5 * PIXEL] {
            for (degrees, shape) in [0, 90].into_iter().zip(UNDER_A_QUARTER) {
                cases.push((period, amp, degrees, shape));
            }
        }
    }
    let results = on_four_threads(&cases, |&(period, amp, degrees, shape)| {
        verdicts(degrees, period, amp, shape)
    });
    for (&(period, amp, degrees, _), found) in cases.iter().zip(results) {
        assert_eq!(
            found, ALL_PASS,
            "period {period}, amplitude {amp}, {degrees} degrees"
        );
    }
}

#[test]
fn every_tile_of_an_oscillating_pattern_is_changing_in_every_orientation() {
    // 1,440 x 720 pixels from column and row 96, half of the frame: the largest changing area is
    // the whole area the stationary limit counts, for coarse and fine stripes moving by 5 pixels,
    // by 1 pixel and by the least the detector sees each way.
    let mut cases = Vec::new();
    for degrees in ANGLES {
        for period in [20, COARSE] {
            for amp in [FLOOR, PIXEL, 5 * PIXEL] {
                cases.push((degrees, period, amp));
            }
        }
    }
    let analyses = on_four_threads(&cases, |&(degrees, period, amp)| {
        oscillating(degrees, period, amp, 10, rect(96, 96, 1_440, 720)).analysis(&[ITU_R_BT1702_3])
    });
    for (&(degrees, period, amp), analysis) in cases.iter().zip(&analyses) {
        let stationary = largest(analysis, PatternKind::Stationary);
        assert!(stationary > 0, "{degrees} degrees, period {period}");
        assert_eq!(
            largest(analysis, PatternKind::Changing),
            stationary,
            "{degrees} degrees, period {period}, amplitude {amp}"
        );
    }
}

#[test]
fn every_tile_of_an_oscillating_pattern_is_changing_at_640_x_360() {
    // 480 x 288 pixels from column and row 32, 60% of the frame, where tiles are 8 pixels a
    // side: fine and coarse stripes for that frame, moving by the least the detector sees and by
    // 1 pixel each way.
    let mut cases = Vec::new();
    for degrees in ANGLES {
        for period in [8, 40] {
            for amp in [FLOOR, PIXEL] {
                cases.push((degrees, period, amp));
            }
        }
    }
    let analyses = on_four_threads(&cases, |&(degrees, period, amp)| {
        Layered {
            width: 640,
            height: 360,
            ..oscillating(degrees, period, amp, 10, rect(32, 32, 480, 288))
        }
        .analysis(&[ITU_R_BT1702_3])
    });
    for (&(degrees, period, amp), analysis) in cases.iter().zip(&analyses) {
        let stationary = largest(analysis, PatternKind::Stationary);
        assert!(stationary > 0, "{degrees} degrees, period {period}");
        assert_eq!(
            largest(analysis, PatternKind::Changing),
            stationary,
            "{degrees} degrees, period {period}, amplitude {amp}"
        );
    }
}

#[test]
fn a_drift_that_speeds_up_is_never_changing() {
    // Upright stripes with a period of 20 pixels over 1,440 x 720 pixels from column and row 96
    // drift at 0.1 pixels a frame, and 0.04 pixels a frame faster at every frame, for 60 frames.
    // Every stripe moves one way, so no tile turns, and once it is fast enough the pattern
    // flows.
    let row_len = 1_920 * 3;
    let analysis = drawn_by_key_analysis(
        1_920,
        1_080,
        60,
        |frame| {
            let frame = i64::from(frame);
            // 0.1 frame + 0.02 frame^2 pixels, in 1,024ths of a pixel.
            (2 * 1_024 * frame + 4 * 1_024 * frame * frame / 10) / 20
        },
        |&offset, samples| {
            samples.fill(128);
            let band = &mut samples[96 * row_len..816 * row_len];
            fill_row_from(&mut band[..row_len], |x| {
                if !(96..1_536).contains(&x) {
                    return 128;
                }
                let along = (i64::from(x) * PIXEL - offset).rem_euclid(20 * PIXEL);
                if along < 10 * PIXEL { 255 } else { 0 }
            });
            repeat_first_row(band, row_len);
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
    let base_row = |offset: i64| -> Vec<i64> {
        (0..1_920_u32)
            .map(|x| {
                if (100..688).contains(&x) {
                    // The distance to the nearer edge along the row, positive in the light stripe.
                    let along =
                        (i64::from(x) * PIXEL + PIXEL / 2 - offset).rem_euclid(period * PIXEL);
                    let half = period * PIXEL / 2;
                    let distance = if along < half {
                        along.min(half - along)
                    } else {
                        -(along - half).min(period * PIXEL - along)
                    };
                    60 + 60 * (distance + RAMP / 2).clamp(0, RAMP) / RAMP
                } else {
                    128
                }
            })
            .collect()
    };
    let still_row = base_row(0);
    let shifted_row = base_row(amp);
    drawn_by_key(
        1_920,
        1_080,
        45,
        |frame| frame,
        move |&frame, samples| {
            let row_base = if frame >= 15 && frame / 5 % 2 == 1 {
                &shifted_row
            } else {
                &still_row
            };
            for (y, row) in samples
                .as_chunks_mut::<{ 1_920 * 3 }>()
                .0
                .iter_mut()
                .enumerate()
            {
                let y = u32::try_from(y).expect("row fits in u32");
                for (x, (pixel, &grey)) in row
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(row_base)
                    .enumerate()
                {
                    let x = u32::try_from(x).expect("column fits in u32");
                    let noise = uniform(frame, x, y, 0) + uniform(frame, x, y, 1);
                    let value = u16::try_from((grey + noise).clamp(0, 255)).expect("a code value");
                    *pixel = [value; 3];
                }
            }
        },
    )
    .verdicts
}

#[test]
fn a_still_pattern_under_noise_stays_stationary() {
    // Noise moves the ends of a stripe by a pixel here and there, each end on its own, so it
    // changes the width of the stripes about as often as it moves them. The pattern stays
    // stationary and under the limit of 40%. With a period of 8 pixels the ramps of the edges
    // are half of each stripe, so the light and the dark stripes have the same width only when
    // each edge lies at the middle between them; with unequal widths the flips of the noise at
    // the edges would have a side and the tiles would flow by them (issue 157).
    let periods = [8, 20, 48, COARSE];
    let results = on_four_threads(&periods, |&period| noisy(period, 0));
    for (period, found) in periods.into_iter().zip(results) {
        assert_eq!(found, ALL_PASS, "period {period}");
    }
}

/// What the rule sets find in still upright stripes with a period of 20 pixels between code
/// values `light` and `dark` over columns 100 to 687, 30.6% of the frame, on a grey of 128, for
/// 60 frames. The pixels on either side of each edge lie a quarter of the way from their
/// stripe's code value to the other's in the first 15 frames of every 30, and at their stripe's
/// value in the rest: the edges get softer and sharper in place, twice a second, as MPEG-2
/// makes them at its I-frames (issue 156).
fn sharper_and_softer(light: i64, dark: i64) -> Verdicts {
    drawn_columns(
        1_920,
        1_080,
        60,
        |frame| frame % 30 < 15,
        move |&soft, x| {
            if !(100..688).contains(&x) {
                return 128;
            }
            let along = (i64::from(x) - 100).rem_euclid(20);
            let (own, other) = if along < 10 {
                (light, dark)
            } else {
                (dark, light)
            };
            let beside_an_edge = matches!(along, 0 | 9 | 10 | 19);
            let grey = if soft && beside_an_edge {
                own + (other - own) / 4
            } else {
                own
            };
            u16::try_from(grey).expect("a code value")
        },
    )
    .verdicts
}

#[test]
fn a_still_pattern_whose_edges_get_sharper_and_softer_stays_stationary() {
    // The middle between the two stripes stays where it is, and so does every edge.
    let pairs = [(120, 60), (255, 0)];
    let results = on_four_threads(&pairs, |&(light, dark)| sharper_and_softer(light, dark));
    for ((light, dark), found) in pairs.into_iter().zip(results) {
        assert_eq!(found, ALL_PASS, "code values {light} and {dark}");
    }
}

/// What the rule sets find in upright stripes with a period of 20 pixels over columns 112 to
/// 671, 29.2% of the frame, on a grey of 128, for 60 frames. Every edge has one sample between
/// the two stripes. In the first 15 frames of every 30 that sample is on the light side of the
/// middle at a rising edge and on the dark side at a falling one; in the rest it is on the other
/// side, and the light sample beside it changes by as much the other way, so that the code
/// values of each edge add up to the same in every frame. A reading of the middle alone places
/// every edge a pixel further along the row and back, as it does in MPEG-2 encodes of still
/// stripes at their I-frames (issue 205). The picture `moved` 1/8 of a pixel along the row in
/// the frames whose edges read further on when `moved`.
fn edge_samples_across_the_middle(moved: bool) -> Verdicts {
    edge_samples_across_the_middle_moved(|later, _| moved && later)
}

/// The stripes of [`edge_samples_across_the_middle`], with the picture of row `y` 1/8 of a pixel
/// further along the row where `moved(later, y)`. `later` says that the frame is one of the last
/// 15 of every 30, whose edges read further on.
fn edge_samples_across_the_middle_moved(moved: impl Fn(bool, u32) -> bool) -> Verdicts {
    let row_len = 1_920 * 3;
    drawn_by_key(
        1_920,
        1_080,
        60,
        |frame| frame % 30 >= 15,
        move |&later, samples| {
            let profile = |along: u32| match (along % 20, later) {
                (0, false) | (10, true) => 200,
                (0, true) | (10, false) => 176,
                (1, false) | (9, true) => 231,
                (1..=9, _) => 255,
                _ => 0,
            };
            let mut still_row = vec![0_u16; row_len];
            fill_row_from(&mut still_row, |x| {
                if (112..672).contains(&x) {
                    profile(x - 112)
                } else {
                    128
                }
            });
            let mut moved_row = vec![0_u16; row_len];
            fill_row_from(&mut moved_row, |x| {
                if (112..672).contains(&x) {
                    let along = x - 112;
                    (7 * profile(along) + profile(along + 19)) / 8
                } else {
                    128
                }
            });
            for (y, row) in samples.chunks_exact_mut(row_len).enumerate() {
                let y = u32::try_from(y).expect("row fits in u32");
                if moved(later, y) {
                    row.copy_from_slice(&moved_row);
                } else {
                    row.copy_from_slice(&still_row);
                }
            }
        },
    )
    .verdicts
}

#[test]
fn still_stripes_whose_edge_samples_cross_the_middle_stay_stationary() {
    assert_eq!(edge_samples_across_the_middle(false), ALL_PASS);
}

#[test]
fn stripes_that_move_an_eighth_of_a_pixel_while_their_edge_samples_cross_the_middle_are_changing() {
    assert_eq!(edge_samples_across_the_middle(true), ALL_FAIL);
}

#[test]
fn bands_that_move_an_eighth_of_a_pixel_opposite_ways_are_not_seen() {
    // A known limit, see `docs/what-a-pass-does-not-cover.md`: bands of 64 rows, 4 tiles, take
    // turns to lie 1/8 of a pixel further along. The place the code values give is the mean
    // over 9 by 9 tiles, where the bands cancel. A reading that sees them fails this test.
    let found = edge_samples_across_the_middle_moved(|later, y| later != ((y / 64) % 2 == 1));
    assert_eq!(found, ALL_PASS);
}

/// What the rule sets find in upright stripes with a period of `period` pixels over the 540
/// columns from 112 on, or more to end on a whole period, 28.1% of the frame, on a grey of 128,
/// for 60 frames. Every `half` frames the stripes of
/// every other band of `rows` rows go a pixel one way and those of the bands between them a pixel
/// the other way, in `steps` frames, and `half` frames later back. Summed over a tile the two
/// cancel in the grey code values, and the window of each edge alone shows how far it went.
fn opposite_ways(period: u32, rows: u32, steps: u32, half: u32) -> Verdicts {
    bands_that_move(period, rows, steps, half, [(0, period - 1), (0, 1)])
}

/// [`opposite_ways`] with the stripes of the even bands `along[0].0` pixels further along at the
/// start and `along[0].1` pixels further along once they moved, and those of the odd bands as
/// `along[1]` says, both modulo the period.
fn bands_that_move(
    period: u32,
    rows: u32,
    steps: u32,
    half: u32,
    along: [(u32, u32); 2],
) -> Verdicts {
    let row_len = 1_920 * 3;
    let striped = 112..112 + 540_u32.next_multiple_of(period);
    drawn_by_key(
        1_920,
        1_080,
        60,
        move |frame| {
            // How far the stripes are from where they began, in parts of `steps` of a pixel.
            if frame < half {
                0
            } else {
                match frame % (2 * half) {
                    at if at < half => (steps - 1).saturating_sub(at),
                    at => (at + 1 - half).min(steps),
                }
            }
        },
        move |&gone, samples| {
            let stripe = |along: u32| {
                if along % period < period / 2 { 255 } else { 0 }
            };
            let build_row = |(start, delta): (u32, u32)| {
                let mut row = vec![0_u16; row_len];
                fill_row_from(&mut row, |x| {
                    if !striped.contains(&x) {
                        return 128;
                    }
                    let along = x - 112 + start;
                    let (here, there) = (stripe(along), stripe(along + delta));
                    u16::try_from(((steps - gone) * here + gone * there) / steps).expect("a grey")
                });
                row
            };
            let even_row = build_row(along[0]);
            let odd_row = build_row(along[1]);
            for (y, row) in samples.chunks_exact_mut(row_len).enumerate() {
                let y = u32::try_from(y).expect("row fits in u32");
                if (y / rows) % 2 == 1 {
                    row.copy_from_slice(&odd_row);
                } else {
                    row.copy_from_slice(&even_row);
                }
            }
        },
    )
    .verdicts
}

#[test]
fn lines_that_go_a_pixel_opposite_ways_are_changing() {
    // Single rows lie a pixel or two apart once they moved. At each edge the pixels between the
    // two places alternate light and dark down the column, a period of 2 pixels that is finer
    // than the band. Those pixels stay in the stripes along the row all the same, so single rows
    // fail as bands of 8 rows do, at every timing (issue 312).
    let cases = [
        (20, 8, 1, 15),
        (20, 1, 1, 15),
        // A pixel in four frames: no edge goes half a sample in one frame.
        (20, 8, 4, 15),
        (20, 1, 4, 15),
        // One jump, at the frame at which the reference frame has left the turn memory.
        (20, 8, 1, 30),
        (20, 1, 1, 30),
        // Stripes that each fill a column of tiles, so that no tile shows both kinds.
        (32, 1, 4, 15),
        (32, 1, 1, 30),
    ];
    let results = on_four_threads(&cases, |&(period, rows, steps, half)| {
        opposite_ways(period, rows, steps, half)
    });
    for (case, found) in cases.into_iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "{case:?}");
    }
}

#[test]
fn single_rows_half_a_period_apart_that_go_a_pixel_together_are_not_seen() {
    // Every other row lies 10 pixels, half the period, further along, and all go a pixel the
    // same way and back. Down every column light and dark alternate, a period of 2 pixels finer
    // than the band, so no pixel of a stripe stays in the pattern (issue 312).
    let cases = [(1, 15), (4, 15), (1, 30)];
    let results = on_four_threads(&cases, |&(steps, half)| {
        bands_that_move(20, 1, steps, half, [(0, 1), (10, 1)])
    });
    for (case, found) in cases.into_iter().zip(results) {
        assert_eq!(found, ALL_PASS, "{case:?}");
    }
}

/// What the rule sets find in 60 frames of 960 by 540 pixels shown at `shown_at` CSS pixels. The
/// left third is white where `light` says so for the column, the row and what `moved` says of the
/// frame, and black elsewhere. The rest is a grey of 128.
fn left_third(
    shown_at: (u32, u32),
    moved: fn(u32) -> bool,
    light: impl Fn(u32, u32, bool) -> bool,
) -> Verdicts {
    let times: Vec<i64> = (0..60).collect();
    let frames = drawn_by_key_frames(960, 540, [1, 30], &times, moved, |&later, samples| {
        for (y, row) in (0_u32..).zip(samples.as_chunks_mut::<{ 960 * 3 }>().0) {
            fill_row_from(row, |x| match x {
                320.. => 128,
                _ if light(x, y, later) => 255,
                _ => 0,
            });
        }
    });
    let (width, height) = shown_at;
    let shown_at = ViewingCondition::shown_at(width, height).expect("a size above 0");
    found(&analyse_frames(shown_at, frames, &WITH_A_PATTERN_RULE)).verdicts
}

/// Whether `frame` is one of the last 15 of every 30.
fn every_half_second(frame: u32) -> bool {
    frame / 15 % 2 == 1
}

#[test]
fn a_slanted_grating_finer_than_the_band_that_jumps_is_not_seen() {
    // Stripes 40 pixels apart along the rows, each row 5 pixels further along than the one
    // above. Across the stripes they lie about 7.8 pixels apart, finer than the band, which
    // starts at 9.2, and down the columns 8 pixels, finer too. Every pixel is masked, so the
    // rows' period of 40 makes no pattern of them (issue 312).
    let found = left_third((320, 180), every_half_second, |x, y, later| {
        (x + 5 * y + u32::from(later)) % 40 < 20
    });
    assert_eq!(found, ALL_PASS);
}

#[test]
fn dots_half_a_pitch_apart_that_jump_are_not_seen() {
    // White dots of `wide` pixels every 8 or 10 along the rows, every other row half a pitch
    // further along. Seven of ten pixels and more agree with the row below, all of them dark.
    // Every pixel of a dot is masked, so the dark ground stays without the pixels between two
    // dots and the third of the frame stays under the limit of 25% (issue 312).
    let cases = [(8, 1), (10, 1)];
    let results = on_four_threads(&cases, |&(pitch, wide)| {
        left_third((480, 270), every_half_second, |x, y, later| {
            (x + pitch / 2 * (y % 2) + pitch - u32::from(later)) % pitch < wide
        })
    });
    for (case, found) in cases.into_iter().zip(results) {
        assert_eq!(found, ALL_PASS, "{case:?}");
    }
}

#[test]
fn single_rows_and_columns_of_thin_stripes_that_go_a_pixel_opposite_ways_are_changing() {
    // Light stripes `wide` pixels wide every `period`, single lines a pixel either side of where
    // they began from frame 30 on. At 4 pixels half of each light stripe is masked, at 3 pixels
    // two thirds. The columns of level stripes read as the rows of upright ones (issue 312).
    let cases = [(12, 4, false), (12, 4, true), (12, 3, false), (12, 3, true)];
    let results = on_four_threads(&cases, |&(period, wide, level)| {
        left_third(
            (960, 540),
            |frame| frame >= 30,
            |x, y, later| {
                let (along, line) = if level { (y, x) } else { (x, y) };
                let gone = match (later, line % 2) {
                    (false, _) => 0,
                    (true, 0) => 1,
                    (true, _) => period - 1,
                };
                (along + gone) % period < wide
            },
        )
    });
    for (case, found) in cases.into_iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "{case:?}");
    }
}

#[test]
fn still_stripes_that_ripple_for_a_frame_stay_stationary() {
    // Twice a second the two middle samples of every light stripe dip by 20 code values for one
    // frame, a quarter of the dip an I-frame leaves inside the white stripes of issue 205. A
    // critical difference without a level for the darker state reads the dip as two more edges,
    // and the stripes are no regular pattern in that frame.
    let found = drawn_columns(
        1_920,
        1_080,
        60,
        |frame| frame % 15 == 0 && frame > 0,
        |&ripple, x| {
            if !(112..672).contains(&x) {
                return 128;
            }
            match (x - 112) % 20 {
                4 | 5 if ripple => 235,
                0..=9 => 255,
                _ => 0,
            }
        },
    );
    assert_eq!(found.verdicts, ALL_PASS);
}

#[test]
fn an_oscillating_pattern_under_noise_is_changing() {
    // The same stripes and noise, jumping by 1 pixel to one side and back: a changing pattern
    // over the limit of 25%.
    let periods = [8, 20, 48, COARSE];
    let results = on_four_threads(&periods, |&period| noisy(period, PIXEL));
    for (period, found) in periods.into_iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "period {period}");
    }
}

/// [`oscillating`] stripes for 45 frames, moving to and fro once every 30 frames: a turn every
/// 0.5 s, so the move one way and the move back never fall into the same window.
fn once_a_second(degrees: u32, period: i64, amp: i64, shape: Shape) -> Layered {
    Layered {
        frames: 45,
        ..oscillating(degrees, period, amp, 30, shape)
    }
}

#[test]
fn a_pattern_that_oscillates_once_a_second_over_a_quarter_fails() {
    // Issue 137: each edge moves once forward and, 15 frames later, once back. The tiles
    // remember the way their edges last agreed on, however long ago.
    //
    // From column 106 the coarse stripe at the start is 15 pixels wide and, one pixel along,
    // 14: a period of 74 beside one of 120, outside the tolerance of 3/8. The chain takes it as
    // a stripe that the side of the pattern cuts, so the pattern keeps it and covers more than
    // a quarter in every frame (issue 159).
    let mut cases = Vec::new();
    for period in [20, COARSE] {
        for amp in [PIXEL / 2, PIXEL] {
            for (degrees, shape) in [0, 90].into_iter().zip(OVER_A_QUARTER) {
                cases.push((period, amp, degrees, shape));
            }
        }
    }
    let results = on_four_threads(&cases, |&(period, amp, degrees, shape)| {
        once_a_second(degrees, period, amp, shape).found().verdicts
    });
    for (&(period, amp, degrees, _), found) in cases.iter().zip(results) {
        assert_eq!(
            found, ALL_FAIL,
            "period {period}, amplitude {amp}, {degrees} degrees"
        );
    }
}

#[test]
fn every_tile_of_a_pattern_that_oscillates_once_a_second_is_changing() {
    // 1,440 x 720 pixels from column and row 96, as for the cycle of 10 frames, by 1 pixel each
    // way in all four orientations.
    let mut cases = Vec::new();
    for degrees in ANGLES {
        for period in [20, COARSE] {
            cases.push((degrees, period));
        }
    }
    let analyses = on_four_threads(&cases, |&(degrees, period)| {
        once_a_second(degrees, period, PIXEL, rect(96, 96, 1_440, 720)).analysis(&[ITU_R_BT1702_3])
    });
    for (&(degrees, period), analysis) in cases.iter().zip(&analyses) {
        let stationary = largest(analysis, PatternKind::Stationary);
        assert!(stationary > 0, "{degrees} degrees, period {period}");
        assert_eq!(
            largest(analysis, PatternKind::Changing),
            stationary,
            "{degrees} degrees, period {period}"
        );
    }
}

#[test]
fn slanted_stripes_that_move_too_few_edges_in_a_frame_are_changing() {
    // Issue 137: half a pixel across stripes at 30 degrees moves the edges on some lines only,
    // and a move of a pixel each way every 3 seconds moves a few in a frame. No frame moves
    // enough edges of a neighbourhood to agree on a way, and the window of 0.5 s does, one way
    // and later the other. All of the pattern but a hundredth at its side is changing.
    let cases = [(20, PIXEL / 2, 30), (COARSE, PIXEL, 90)];
    let analyses = on_four_threads(&cases, |&(period, amp, every)| {
        Layered {
            frames: u32::try_from(every).expect("a cycle of the tests") + 30,
            ..oscillating(30, period, amp, every, rect(96, 96, 1_440, 720))
        }
        .analysis(&[ITU_R_BT1702_3])
    });
    for (&(period, _, every), analysis) in cases.iter().zip(&analyses) {
        let stationary = largest(analysis, PatternKind::Stationary);
        assert!(stationary > 0, "period {period}");
        assert!(
            100 * largest(analysis, PatternKind::Changing) >= 99 * stationary,
            "period {period}"
        );
        // Each half of a cycle of 1 s is a turn, and each turn is read for 0.5 s: the pattern
        // is changing from its first turn on, in one span.
        if every == 30 {
            let spans = analysis.results[0].pattern.as_ref().map_or(0, |pattern| {
                pattern
                    .failures
                    .iter()
                    .filter(|failure| failure.kind == PatternKind::Changing)
                    .count()
            });
            assert_eq!(spans, 1);
        }
    }
}

/// How much of the span from `from` to `to` along a row lies on a light stripe, when a light
/// stripe `light` long starts at every multiple of `period`. All in 1/1,024 pixel.
fn lit(from: i64, to: i64, period: i64, light: i64) -> i64 {
    let up_to = |at: i64| at.div_euclid(period) * light + at.rem_euclid(period).min(light);
    up_to(to) - up_to(from)
}

/// The code value of a pixel of which `lit` of `span` lies on a stripe of code value `light`
/// and the rest on one of `dark`.
fn shade(lit: i64, span: i64, light: i64, dark: i64) -> u16 {
    u16::try_from(dark + (light - dark) * lit / span).expect("a code value")
}

/// A triangle from 0 up to `amp` and back once every `every` frames, at `frame`.
fn triangle(frame: u32, every: i64, amp: i64) -> i64 {
    let half = every / 2;
    amp * (half - (i64::from(frame) % every - half).abs()) / half
}

/// The largest changing failure under ITU-R of black and white upright stripes of `period`
/// pixels over 1,440 x 720 pixels from column and row 96 on a grey of 128, 50% of the frame,
/// whose light stripes grow by up to `grow` pixels on each side and shrink back once every 10
/// frames, for 45 frames. The period stays and the duty changes.
fn breathing(period: i64, grow: i64) -> u64 {
    let row_len = 1_920 * 3;
    let analysis = drawn_by_key_analysis(
        1_920,
        1_080,
        45,
        |frame| triangle(frame, 10, grow * PIXEL),
        |&by, samples| {
            samples.fill(128);
            let band = &mut samples[96 * row_len..816 * row_len];
            fill_row_from(&mut band[..row_len], |x| {
                if !(96..1_536).contains(&x) {
                    return 128;
                }
                let from = i64::from(x) * PIXEL + by;
                let light = period * PIXEL / 2 + 2 * by;
                shade(
                    lit(from, from + PIXEL, period * PIXEL, light),
                    PIXEL,
                    255,
                    0,
                )
            });
            repeat_first_row(band, row_len);
        },
        &[ITU_R_BT1702_3],
    );
    largest(&analysis, PatternKind::Changing)
}

#[test]
fn stripes_that_change_width_in_place_are_changing() {
    // Issue 138: each edge moves to and fro against its neighbour, so no stripe moves. The
    // rising edges of a neighbourhood agree on a way and turn, and so do the falling ones.
    let cases: Vec<_> = [20, COARSE]
        .into_iter()
        .flat_map(|period| [1, 2, 5].into_iter().map(move |grow| (period, grow)))
        .collect();
    let results = on_four_threads(&cases, |&(period, grow)| breathing(period, grow));
    for (&(period, grow), area) in cases.iter().zip(results) {
        assert_eq!(area, 1_036_800, "period {period}, {grow} pixels");
    }
}

/// What the rule sets find in upright stripes of `period` pixels between code values 120 and
/// 60 over columns 100 to 687, 30.6% of the frame, on a grey of 128. The stripes are scaled
/// about column 394 so that the sides of the pattern move by up to `by` pixels and back once
/// every `every` frames, for 45 frames.
fn zooming(period: i64, by: i64, every: i64) -> Verdicts {
    const CENTRE: i64 = 394 * PIXEL;
    const HALF: i64 = 294 * PIXEL;
    drawn_columns(
        1_920,
        1_080,
        45,
        |frame| HALF + triangle(frame, every, by * PIXEL),
        |&grown, x| {
            if !(100..688).contains(&x) {
                return 128;
            }
            let source = |at: i64| CENTRE + (at * PIXEL - CENTRE) * HALF / grown;
            let (from, to) = (source(i64::from(x)), source(i64::from(x) + 1));
            let period = period * PIXEL;
            shade(lit(from, to, period, period / 2), to - from, 120, 60)
        },
    )
    .verdicts
}

#[test]
fn a_pattern_that_zooms_in_and_out_over_a_quarter_fails() {
    // Issue 144: the stripes left of the centre move one way and those right of it the other,
    // and each neighbourhood turns with its own. The edges are drawn to a fraction of a pixel,
    // so an end moves when its sample has changed by little, a few times a second.
    let mut cases = Vec::new();
    for period in [20, 48, COARSE] {
        for by in [5, 10] {
            for every in [10, 30] {
                cases.push((period, by, every));
            }
        }
    }
    let results = on_four_threads(&cases, |&(period, by, every)| zooming(period, by, every));
    for (&(period, by, every), found) in cases.iter().zip(results) {
        assert_eq!(
            found, ALL_FAIL,
            "period {period}, {by} pixels, every {every} frames"
        );
    }
}

#[test]
fn a_pattern_whose_halves_move_opposite_ways_over_a_quarter_fails() {
    // Upright stripes over columns 100 to 687 whose upper 540 rows jump a pixel forward while
    // the lower 540 jump a pixel back, and return 15 frames later. A neighbourhood inside one
    // half sees its own way.
    let periods = [20, COARSE];
    let results = on_four_threads(&periods, |&period| {
        let row_len = 1_920 * 3;
        drawn_by_key(
            1_920,
            1_080,
            45,
            |frame| if frame % 30 < 15 { PIXEL } else { 0 },
            |&jump, samples| {
                let period_units = period * PIXEL;
                let (upper, lower) = samples.split_at_mut(540 * row_len);
                fill_row_from(&mut upper[..row_len], |x| {
                    if !(100..688).contains(&x) {
                        return 128;
                    }
                    let from = i64::from(x) * PIXEL - jump;
                    shade(
                        lit(from, from + PIXEL, period_units, period_units / 2),
                        PIXEL,
                        255,
                        0,
                    )
                });
                repeat_first_row(upper, row_len);
                fill_row_from(&mut lower[..row_len], |x| {
                    if !(100..688).contains(&x) {
                        return 128;
                    }
                    let from = i64::from(x) * PIXEL + jump;
                    shade(
                        lit(from, from + PIXEL, period_units, period_units / 2),
                        PIXEL,
                        255,
                        0,
                    )
                });
                repeat_first_row(lower, row_len);
            },
        )
        .verdicts
    });
    for (period, found) in periods.into_iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "period {period}");
    }
}

#[test]
fn coarse_stripes_in_bands_that_jump_opposite_ways_over_a_quarter_fail() {
    // The stripes of the test above in level bands of 24 or 48 rows: every other band jumps a
    // pixel forward while the bands between jump a pixel back. Where two bands meet, the two
    // pixels between their edges form level stripes while the bands are apart, so the pixel
    // an edge leaves is found along the columns after one of the two moves, and the pixel the
    // edge arrives at counts that move (issue 158).
    let band_rows = [24, 48];
    let results = on_four_threads(&band_rows, |&rows| {
        let row_len = 1_920 * 3;
        drawn_by_key(
            1_920,
            1_080,
            45,
            |frame| i64::from(frame % 30 < 15),
            |&jump, samples| {
                let build_row = |delta: i64| {
                    let mut row = vec![0_u16; row_len];
                    fill_row_from(&mut row, |x| {
                        if !(100..688).contains(&x) {
                            return 128;
                        }
                        let from = i64::from(x) + delta;
                        if from.rem_euclid(COARSE) < COARSE / 2 {
                            255
                        } else {
                            0
                        }
                    });
                    row
                };
                let even_row = build_row(-jump);
                let odd_row = build_row(jump);
                for (y, row) in samples.chunks_exact_mut(row_len).enumerate() {
                    let y = u32::try_from(y).expect("row fits in u32");
                    if (y / rows) % 2 == 0 {
                        row.copy_from_slice(&even_row);
                    } else {
                        row.copy_from_slice(&odd_row);
                    }
                }
            },
        )
        .verdicts
    });
    for (rows, found) in band_rows.into_iter().zip(results) {
        assert_eq!(found, ALL_FAIL, "bands of {rows} rows");
    }
}

#[test]
fn two_moves_of_a_pixel_more_than_a_window_apart_are_a_change_of_direction() {
    // 640 x 360, upright stripes over columns 33 to 228, 30.6% of the frame: one pixel forward
    // at frame 30 and back at frame 75, 1.5 s later. The way of the edges has no time limit.
    // A pattern that moved once and stays there is still.
    let cases = [
        (8, 75, ALL_FAIL, "period 8"),
        (8, 90, ALL_PASS, "period 8, no move back"),
        (40, 75, ALL_FAIL, "period 40"),
        (40, 90, ALL_PASS, "period 40, no move back"),
    ];
    let results = on_four_threads(&cases, |&(period, back_at, _, _)| {
        drawn_columns(
            640,
            360,
            90,
            |frame| i64::from((30..back_at).contains(&frame)),
            |&moved, x| {
                if !(33..229).contains(&x) {
                    return 128;
                }
                if (i64::from(x) - moved).rem_euclid(period) < period / 2 {
                    255
                } else {
                    0
                }
            },
        )
        .verdicts
    });
    for (&(_, _, expected, label), found) in cases.iter().zip(results) {
        assert_eq!(found, expected, "{label}");
    }
}

/// What the rule sets find at 3840 x 2160 in upright stripes with a period of 580 pixels, the
/// light ones 540 pixels wide, over the 800 rows from row 600, 37.0% of the frame, on a screen of
/// 1,600 by 900 mm seen from 5,760 mm, where stripes of up to 588 pixels are in the band. The
/// pattern moves by `motion`.
fn wide_stripes(motion: Option<Motion>) -> Verdicts {
    let stripes = Pattern::Stripes {
        a: 1_024,
        b: 0,
        period: 580 * PIXEL,
        duty: 540 * PIXEL,
        light: 255,
        dark: 0,
        wave: None,
    };
    let screen =
        ViewingCondition::stated(Screen::millimetres(1_600, 900), Length::millimetres(5_760))
            .expect("a screen");
    Layered {
        width: 3_840,
        height: 2_160,
        ..Layered::hd(30, on_grey(stripes, rect(0, 600, 3_840, 800), motion))
    }
    .found_under(screen)
    .verdicts
}

#[test]
fn stripes_wider_than_the_frame_map_reaches_are_changing_when_they_oscillate() {
    // Issue 139: a pixel in the middle of a light stripe is 270 samples from both ends of it,
    // which a distance of one byte could not reach. The stripes move to and fro by 2 pixels each
    // way every 10 frames, and the flips reach only the tiles at their edges. The pixels read the
    // turns there since the frame map reaches 65,534 samples
    // (`docs/adr/0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md`).
    let to_and_fro = Motion::Oscillate {
        amp: 2 * PIXEL,
        period: 10,
    };
    assert_eq!(wide_stripes(Some(to_and_fro)), ALL_FAIL);
    // Still, they are a stationary pattern on 37.0% of the frame, below the 40% of the limit.
    assert_eq!(wide_stripes(None), ALL_PASS);
}

#[test]
fn still_fine_stripes_with_soft_edges_never_flow_under_noise() {
    // Issue 130: stripes with a period of 8 pixels between code values 120 and 60 over the
    // middle 1,440 x 720 pixels, half of the frame, each edge a ramp 2 pixels wide, under noise
    // with a standard deviation of 2.8 code values. The flips of the noise at the soft edges
    // have one side more often than the other, and no edge moves with them. A pattern over half
    // of the frame fails unless it flows, because a flowing pattern counts toward no limit.
    // Issue 157: it fails as a stationary pattern with no changing failure.
    const RAMP: i64 = 2 * PIXEL;
    let stripe_row: Vec<i64> = (0..1_920_u32)
        .map(|x| {
            if (240..1_680).contains(&x) {
                let along = (i64::from(x) * PIXEL + PIXEL / 2).rem_euclid(8 * PIXEL);
                let half = 4 * PIXEL;
                let distance = if along < half {
                    along.min(half - along)
                } else {
                    -(along - half).min(8 * PIXEL - along)
                };
                60 + 60 * (distance + RAMP / 2).clamp(0, RAMP) / RAMP
            } else {
                128
            }
        })
        .collect();
    let analysis = drawn_by_key_analysis(
        1_920,
        1_080,
        45,
        |frame| frame,
        move |&frame, samples| {
            for (y, row) in samples
                .as_chunks_mut::<{ 1_920 * 3 }>()
                .0
                .iter_mut()
                .enumerate()
            {
                let y = u32::try_from(y).expect("row fits in u32");
                let in_band = (180..900).contains(&y);
                for (x, pixel) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let grey = if in_band { stripe_row[x] } else { 128 };
                    let x = u32::try_from(x).expect("column fits in u32");
                    let noise: i64 = (0..4_u64).map(|salt| uniform(frame, x, y, salt)).sum();
                    let value = u16::try_from((grey + noise).clamp(0, 255)).expect("a code value");
                    *pixel = [value; 3];
                }
            }
        },
        &WITH_A_PATTERN_RULE,
    );
    assert_eq!(found(&analysis).verdicts, ALL_FAIL);
    assert!(largest(&analysis, PatternKind::Stationary) > 0);
    assert_eq!(largest(&analysis, PatternKind::Changing), 0);
}

#[test]
fn half_pixel_diagonal_oscillation_over_a_quarter_is_changing() {
    let analysis = Layered {
        frames: 150,
        ..oscillating(45, 120, PIXEL / 2, 60, rect(96, 96, 1008, 720))
    }
    .analysis(&WITH_A_PATTERN_RULE);

    assert_eq!(found(&analysis).verdicts, ALL_FAIL);
    for result in &analysis.results {
        let pattern = result.pattern.as_ref().expect("a pattern rule");
        assert!(pattern.failures.iter().any(|failure| {
            failure.kind == PatternKind::Changing && failure.area_pixels > 518_400
        }));
    }
}

#[test]
fn turn_memory_does_not_extend_into_rotated_still_stripes() {
    let row_len = 640 * 3;
    let analysis = drawn_by_key_analysis(
        640,
        360,
        105,
        |frame| (frame >= 45, u32::from((15..30).contains(&frame))),
        |&(rotated, shift), samples| {
            if rotated {
                for (y, row) in samples.chunks_exact_mut(row_len).enumerate() {
                    let y = u32::try_from(y).expect("row fits in u32");
                    let value = if (y + shift) % 20 < 10 { 255 } else { 0 };
                    fill_row_from(row, |x| if (32..228).contains(&x) { value } else { 128 });
                }
            } else {
                fill_row_from(&mut samples[..row_len], |x| {
                    if !(32..228).contains(&x) {
                        128
                    } else if (x + shift) % 20 < 10 {
                        255
                    } else {
                        0
                    }
                });
                repeat_first_row(samples, row_len);
            }
        },
        &WITH_A_PATTERN_RULE,
    );

    for result in &analysis.results {
        let pattern = result.pattern.as_ref().expect("a pattern rule");
        assert!(
            pattern
                .failures
                .iter()
                .any(|f| f.kind == PatternKind::Changing)
        );
        assert!(
            pattern
                .failures
                .iter()
                .filter(|f| f.kind == PatternKind::Changing)
                .all(|f| f.end.frame <= 45),
            "{:?}",
            pattern.failures
        );
    }
}

#[test]
fn retained_turns_preserve_exact_spans_across_support_changes() {
    let cases = [
        "new_turn_after_replacement",
        "boundary_crossing",
        "pulse_replacement",
        "mixed_replacement",
    ];
    let analyses = on_four_threads(&cases, |&case| {
        let row_len = 640 * 3;
        drawn_by_key_analysis(
            640,
            360,
            135,
            |frame| match case {
                "boundary_crossing" => (
                    false,
                    u32::from(frame >= 15 && (frame - 15) / 30 % 2 == 0),
                    255_u16,
                ),
                "pulse_replacement" => (
                    frame >= 30,
                    0,
                    if (15..25).contains(&frame) { 195 } else { 255 },
                ),
                _ => {
                    let later_move =
                        case == "new_turn_after_replacement" && (65..80).contains(&frame);
                    (
                        frame >= 45,
                        u32::from((15..30).contains(&frame) || later_move),
                        255_u16,
                    )
                }
            },
            |&(replaced, shift, light), samples| {
                if case == "boundary_crossing" {
                    fill_row_from(&mut samples[..row_len], |x| {
                        if !(32..228).contains(&x) {
                            128
                        } else if (x + shift) % 16 < 8 {
                            255
                        } else {
                            0
                        }
                    });
                    repeat_first_row(samples, row_len);
                    return;
                }
                let dark = if case == "pulse_replacement" { 20 } else { 0 };
                let mut upright_row = vec![0_u16; row_len];
                fill_row_from(&mut upright_row, |x| {
                    if !(32..228).contains(&x) {
                        128
                    } else if (x + shift) % 20 < 10 {
                        light
                    } else {
                        dark
                    }
                });
                if !replaced {
                    samples[..row_len].copy_from_slice(&upright_row);
                    repeat_first_row(samples, row_len);
                    return;
                }
                for (y, row) in samples.chunks_exact_mut(row_len).enumerate() {
                    let y = u32::try_from(y).expect("row fits in u32");
                    let keep_row = case == "mixed_replacement" && y % 8 == 0;
                    if keep_row {
                        row.copy_from_slice(&upright_row);
                    } else {
                        let value = if (y + shift) % 20 < 10 { light } else { dark };
                        fill_row_from(row, |x| if (32..228).contains(&x) { value } else { 128 });
                    }
                }
            },
            &WITH_A_PATTERN_RULE,
        )
    });
    for (case, analysis) in cases.into_iter().zip(&analyses) {
        // Turns are consumed at returns 30/80, not at the following sample. Replacement
        // at 45 or 30 ends the original support before that frame reads its marks.
        // A retained turn at 80 expires at 110; the last eligible sample is 109.
        let expected: &[(u64, u64)] = match case {
            "new_turn_after_replacement" => &[(30, 44), (80, 109)],
            "boundary_crossing" => &[(45, 134)],
            "pulse_replacement" => &[(25, 29)],
            "mixed_replacement" => &[(30, 44)],
            _ => unreachable!("the four generated controls"),
        };
        for result in &analysis.results {
            let pattern = result.pattern.as_ref().expect("a pattern rule");
            let spans: Vec<_> = pattern
                .failures
                .iter()
                .filter(|failure| failure.kind == PatternKind::Changing)
                .map(|failure| (failure.start.frame, failure.end.frame))
                .collect();
            assert_eq!(spans, expected, "{case}: {}", result.rule_set.id.as_str());
        }
    }
}

/// The stripe offset of the drawn prefix through frame 120, followed by a hold or a reversal
/// into steady drift.
fn wide_stripes_offset(frame: u32, drift: bool) -> i64 {
    let phase = i64::from(frame.min(120)).rem_euclid(120);
    let triangle = if phase <= 60 { phase } else { 120 - phase };
    (PIXEL * triangle).div_euclid(60) - PIXEL / 2
        + if drift {
            17 * i64::from(frame.saturating_sub(120))
        } else {
            0
        }
}

/// Draws one 1920 x 1080 frame of the diagonal stripes at `offset` over columns `96..1216` and
/// rows `96..816` on grey `128`.
fn draw_wide_stripes(offset: i64, samples: &mut [u16]) {
    const MIN_SUM: usize = 96 + 96;
    const DIAG_LEN: usize = (1_216 - 96) + (816 - 96) - 1;
    let mut diag = vec![0_u16; DIAG_LEN * 3];
    for (k, pixel) in diag.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let sum = i64::try_from(MIN_SUM + k).expect("coordinate sum fits in i64");
        let along = (DIAGONAL * sum + offset).rem_euclid(120 * PIXEL);
        let value = if along < 60 * PIXEL { 255 } else { 0 };
        *pixel = [value; 3];
    }
    samples.fill(128);
    let row_len = 1_920 * 3;
    let span = (1_216 - 96) * 3;
    for y in 96..816 {
        let dst = y * row_len + 96 * 3;
        let src = (y - 96) * 3;
        samples[dst..dst + span].copy_from_slice(&diag[src..src + span]);
    }
}

#[test]
fn observed_turns_expire_after_diagonal_oscillation_stops() {
    // The tile-only reading at 217be525 pins these moving-prefix spans independently
    // of the additional observed turn. Keep their gaps and the separate suffix guard.
    const TILE_ONLY: [(u64, u64); 4] = [(89, 92), (95, 96), (99, 99), (101, 104)];
    const ADDITIONAL: (u64, u64) = (64, 88);

    // Issue 137: retain the observed turns while the stripes oscillate, then let them expire
    // when the same supported pattern stops. The 38.89% patch stays below the stationary limit.
    // From 3.2 picture heights these stripes are in the band along a diagonal only: their 169.7
    // pixels along a row are past its coarse end, so the turns are all the analysis sees of
    // the movement. With the default's coarse end rows and columns find the stripes too.
    let times: Vec<i64> = (0..240).collect();
    let analysis = analyse_frames_ending(
        from_3_2_picture_heights(),
        drawn_by_key_frames(
            1_920,
            1_080,
            [1, 30],
            &times,
            |frame| wide_stripes_offset(frame, false),
            |&offset, samples| draw_wide_stripes(offset, samples),
        ),
        &WITH_A_PATTERN_RULE,
        Ending::Unstated,
    );

    assert_eq!(found(&analysis).verdicts, ALL_FAIL);
    for result in &analysis.results {
        let pattern = result.pattern.as_ref().expect("a pattern rule");
        let spans: Vec<_> = pattern
            .failures
            .iter()
            .filter(|failure| failure.kind == PatternKind::Changing)
            .map(|failure| (failure.start.frame, failure.end.frame))
            .collect();
        // No failure reaches one second after motion stops at 120. This suffix
        // assertion protects expiry independently of the moving-prefix span pins.
        assert!(spans.iter().all(|&(_, end)| end < 150), "{spans:?}");
        let historical: Vec<_> = spans
            .iter()
            .filter_map(|&(start, end)| {
                let start = start.max(TILE_ONLY[0].0);
                (start <= end).then_some((start, end))
            })
            .collect();
        let added: Vec<_> = spans
            .iter()
            .filter_map(|&(start, end)| {
                let end = end.min(TILE_ONLY[0].0 - 1);
                (start <= end).then_some((start, end))
            })
            .collect();
        assert_eq!(spans.first(), Some(&(ADDITIONAL.0, TILE_ONLY[0].1)));
        assert_eq!(historical, TILE_ONLY, "{}", result.rule_set.id.as_str());
        assert_eq!(added, [ADDITIONAL], "{}", result.rule_set.id.as_str());
    }
}

#[test]
fn a_reversal_into_steady_drift_expires_in_full_and_finite_histories() {
    use core::num::NonZeroU64;
    use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};

    // Ticks at 120 Hz. Duplicate every fifth picture one tick after it appears.
    // A span ends on the last failing sample, including a duplicate at 609 or 649.
    let seconds = |ticks| Seconds::new(ticks, NonZeroU64::new(120).unwrap());
    let range = TimeRange::new(seconds(496), Some(seconds(660))).unwrap();
    let margins = Margins::for_rule_sets(&WITH_A_PATTERN_RULE);
    let cases = [
        (
            false,
            Ending::Unstated,
            &[
                (256, 368),
                (380, 384),
                (396, 396),
                (404, 416),
                (496, 608),
                (644, 648),
            ][..],
        ),
        (
            true,
            Ending::Range(range, margins),
            &[(496, 609), (644, 649)][..],
        ),
        // This caller supplies only three pictures of preroll. It starts on the
        // outgoing leg at 121, so the analysis has never observed a reversal.
        (
            true,
            Ending::Range(
                range,
                Margins {
                    from_start: false,
                    before: seconds(12),
                    after: margins.after,
                },
            ),
            &[][..],
        ),
    ];
    let analyses = on_four_threads(&cases, |&(duplicate, ending, _)| {
        wide_drift_analysis(duplicate, ending)
    });
    for (&(_, _, expected), analysis) in cases.iter().zip(analyses) {
        for result in analysis.results {
            let actual: Vec<_> = result
                .pattern
                .unwrap()
                .failures
                .into_iter()
                .filter(|f| f.kind == PatternKind::Changing)
                .map(|f| (f.start.timestamp.pts, f.end.timestamp.pts))
                .collect();
            assert_eq!(actual, expected, "{}", result.rule_set.id.as_str());
        }
    }
}

/// The stripes of [`wide_stripes_offset`] with their drift, seen from 3.2 picture heights,
/// where they are in the band along a diagonal only.
fn wide_drift_analysis(duplicate: bool, ending: Ending) -> seizurecheck_core::analysis::Analysis {
    let times: Vec<i64> = (0..180)
        .flat_map(|f| {
            [Some(4 * f), (duplicate && f % 5 == 2).then_some(4 * f + 1)]
                .into_iter()
                .flatten()
        })
        .collect();
    analyse_frames_ending(
        from_3_2_picture_heights(),
        drawn_by_key_frames(
            1_920,
            1_080,
            [1, 120],
            &times,
            |i| {
                let frame = u32::try_from(times[i as usize] / 4).unwrap();
                wide_stripes_offset(frame, true)
            },
            |&offset, samples| draw_wide_stripes(offset, samples),
        ),
        &WITH_A_PATTERN_RULE,
        ending,
    )
}

#[test]
fn turns_seen_only_in_preroll_are_absent_from_the_reported_interpretations() {
    use core::num::NonZeroU64;
    use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};

    // The last supplemental claim is at frame 152. The requested interval
    // contains the native failure at 161–162 and keeps the earlier turn in preroll.
    let seconds = |ticks| Seconds::new(ticks, NonZeroU64::new(120).unwrap());
    let range = TimeRange::new(seconds(612), Some(seconds(660))).unwrap();
    let analysis = wide_drift_analysis(
        true,
        Ending::Range(range, Margins::for_rule_sets(&WITH_A_PATTERN_RULE)),
    );
    for result in analysis.results {
        assert!(
            !result
                .interpretations
                .iter()
                .any(|reading| reading.id == "bounded-flat-stripe-turns")
        );
        let spans: Vec<_> = result
            .pattern
            .unwrap()
            .failures
            .into_iter()
            .filter(|f| f.kind == PatternKind::Changing)
            .map(|f| (f.start.timestamp.pts, f.end.timestamp.pts))
            .collect();
        assert_eq!(spans, [(644, 649)]);
    }
}

#[test]
fn three_second_half_pixel_diagonal_oscillation_remains_changing() {
    let analysis = Layered {
        frames: 225,
        ..oscillating(45, 120, PIXEL / 2, 90, rect(96, 96, 1008, 720))
    }
    .analysis(&WITH_A_PATTERN_RULE);

    assert_eq!(found(&analysis).verdicts, ALL_FAIL);
}

#[test]
fn eighth_pixel_oscillation_survives_changes_in_edge_steepness() {
    // The stripe shoulders change steepness every 15 frames. Move the stripes
    // at the same time, seven frames out of phase, or in the opposite phase.
    let phases = [0, 7, 15];
    let analyses = on_four_threads(&phases, |&phase| {
        drawn_columns_analysis(
            640,
            360,
            60,
            |frame| (frame % 30 < 15, ((frame + phase) / 15).is_multiple_of(2)),
            |&(steep, still), x| {
                if !(32..228).contains(&x) {
                    return 128;
                }
                let shoulder = if steep { 64 } else { 85 };
                let profile = |offset| match offset % 20 {
                    0 | 9 => 255 - shoulder,
                    10 | 19 => shoulder,
                    1..=8 => 255,
                    _ => 0,
                };
                let offset = x - 32;
                let here = profile(offset);
                if still {
                    here
                } else {
                    (7 * here + profile(offset + 1)) / 8
                }
            },
            &WITH_A_PATTERN_RULE,
        )
    });
    for (phase, analysis) in phases.into_iter().zip(&analyses) {
        for result in &analysis.results {
            let pattern = result.pattern.as_ref().expect("a pattern rule");
            assert!(
                pattern
                    .failures
                    .iter()
                    .any(|failure| failure.kind == PatternKind::Changing),
                "{:?} missed the changing pattern at phase {phase}",
                result.rule_set.id
            );
        }
    }
}

#[test]
fn four_second_half_pixel_diagonal_oscillation_is_changing() {
    // From 3.2 picture heights, where stripes of 120 pixels at 45 degrees are in the band along
    // a diagonal only and the reading of bounded flat stripes is what finds the half pixel.
    let analysis = Layered {
        frames: 180,
        ..oscillating(45, 120, PIXEL / 2, 120, rect(96, 96, 1008, 720))
    }
    .analysis_under(from_3_2_picture_heights(), &WITH_A_PATTERN_RULE);
    assert_eq!(found(&analysis).verdicts, ALL_FAIL);
    for result in &analysis.results {
        let reading = result
            .interpretations
            .iter()
            .find(|reading| reading.id == "bounded-flat-stripe-turns")
            .expect("the reported frames use local stripe motion");
        assert_eq!(
            reading.record,
            "docs/adr/0281-count-observed-turns-of-bounded-flat-stripes.md"
        );
        let pattern = result.pattern.as_ref().expect("a pattern rule");
        assert!(
            pattern.failures.iter().any(|failure| {
                failure.kind == PatternKind::Changing
                    && failure.area_pixels > 518_400
                    && result
                        .rests_on(failure.lenient)
                        .any(|reading| reading.id == "bounded-flat-stripe-turns")
            }),
            "{}",
            result.rule_set.id.as_str()
        );
    }
}

#[path = "../fixtures/held_stripes.rs"]
mod held_stripes;
use held_stripes::HeldPart;

fn fill_diag(
    part: HeldPart,
    frame: u32,
    min_sum: usize,
    len: usize,
    coord: impl Fn(u32) -> (u32, u32),
) -> Vec<u16> {
    let mut diag = vec![0_u16; len * 3];
    for (k, pixel) in diag.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        let sum = u32::try_from(min_sum + k).expect("coordinate sum fits in u32");
        let (x, y) = coord(sum);
        let value = part.grey(frame, x, y);
        *pixel = [value; 3];
    }
    diag
}

fn partially_moving(part: HeldPart) -> Verdicts {
    let row_len = 1_920 * 3;
    let span = (1_104 - 96) * 3;
    found(&drawn_by_key_analysis(
        1_920,
        1_080,
        180,
        |frame| {
            let t = frame % 120;
            t.min(120 - t)
        },
        move |&rep_frame, samples| {
            samples.fill(128);
            match part {
                HeldPart::LowerHalf | HeldPart::UnequalLowerHalf => {
                    let moving = fill_diag(part, rep_frame, 96 + 96, 1_008 + 360 - 1, |sum| {
                        if sum < 1_104 + 96 {
                            (sum - 96, 96)
                        } else {
                            (1_103, sum - 1_103)
                        }
                    });
                    let held = fill_diag(part, rep_frame, 96 + 456, 1_008 + 360 - 1, |sum| {
                        if sum < 1_104 + 456 {
                            (sum - 456, 456)
                        } else {
                            (1_103, sum - 1_103)
                        }
                    });
                    for y in 96..456 {
                        let dst = y * row_len + 96 * 3;
                        let src = (y - 96) * 3;
                        samples[dst..dst + span].copy_from_slice(&moving[src..src + span]);
                    }
                    for y in 456..816 {
                        let dst = y * row_len + 96 * 3;
                        let src = (y - 456) * 3;
                        samples[dst..dst + span].copy_from_slice(&held[src..src + span]);
                    }
                }
                HeldPart::Center => {
                    let moving = fill_diag(part, rep_frame, 96 + 96, 1_008 + 720 - 1, |sum| {
                        if sum < 1_104 + 96 {
                            (sum - 96, 96)
                        } else {
                            (1_103, sum - 1_103)
                        }
                    });
                    let held = fill_diag(part, rep_frame, 264 + 216, 672 + 480 - 1, |sum| {
                        if sum < 936 + 216 {
                            (sum - 216, 216)
                        } else {
                            (935, sum - 935)
                        }
                    });
                    for y in 96..816 {
                        let dst = y * row_len + 96 * 3;
                        let src = (y - 96) * 3;
                        samples[dst..dst + span].copy_from_slice(&moving[src..src + span]);
                    }
                    let held_span = (936 - 264) * 3;
                    for y in 216..696 {
                        let dst = y * row_len + 264 * 3;
                        let src = (y - 216) * 3;
                        samples[dst..dst + held_span].copy_from_slice(&held[src..src + held_span]);
                    }
                }
            }
        },
        &WITH_A_PATTERN_RULE,
    ))
    .verdicts
}

#[test]
fn moving_stripes_above_held_stripes_stay_under_a_quarter() {
    assert_eq!(partially_moving(HeldPart::LowerHalf), ALL_PASS);
}

#[test]
fn moving_ring_around_held_stripes_stays_under_a_quarter() {
    assert_eq!(partially_moving(HeldPart::Center), ALL_PASS);
}

#[test]
fn moving_stripes_beside_stationary_unequal_stripes_stay_under_a_quarter() {
    assert_eq!(partially_moving(HeldPart::UnequalLowerHalf), ALL_PASS);
}
