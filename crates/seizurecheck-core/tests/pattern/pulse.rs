//! A still pattern whose stripes get lighter and darker in place is changing (issue 149). No
//! pixel flips and no edge moves, so the motion stage follows the level of each stripe: the mean
//! of its samples between its edges. A stripe whose level steps by the critical difference one
//! way and back within 0.5 s pulses, and a tile is changing when the pulses within 0.5 s reach
//! half of its pattern pixels, see the section "Motion" of `docs/architecture/pattern-model.md`.
//!
//! The scenes that must pass are those in which the level of a place changes and that of no
//! stripe pulses: a fade, a cut to another pattern, a drift of stripes of two levels, one step,
//! and stripes as narrow as their soft edges that drift by a fraction of a pixel.

use seizurecheck_core::pattern::PatternKind;
use seizurecheck_testgen::{FRAME_RATES, variable_frame_times};

use crate::support::{
    ALL_FAIL, ALL_PASS, WITH_A_PATTERN_RULE, drawn, drawn_by_key, drawn_by_key_analysis,
    drawn_columns, drawn_columns_analysis, drawn_columns_analysis_at, drawn_columns_at,
    fill_row_from, found, largest, on_four_threads, repeat_first_row,
};

/// One pixel, in 1,024ths of a pixel.
const PIXEL: i64 = 1_024;

/// The columns of the pattern of the scenes: 588 of 1,920 over every row, 30.6% of the frame,
/// over the limit of 25% for a changing pattern and under the one of 40% for a stationary one.
const COLUMNS: core::ops::Range<u32> = 100..688;

/// Which stripe of upright stripes of `period` pixels, moved `shift` 1,024ths of a pixel to the
/// right, column `x` lies on: even ones are light.
fn stripe_at(x: u32, period: i64, shift: i64) -> i64 {
    (i64::from(x) * PIXEL - shift).div_euclid(period * PIXEL / 2)
}

/// How far a light stripe that pulses along a triangle of 10 frames lies below code value 255
/// in frame `frame`, 60 at the bottom: 255 is about 200 cd/m2 and 195 about 109 on an sRGB
/// screen, more than four times the critical difference of 20 cd/m2.
fn dip(frame: u32) -> u16 {
    let into = u16::try_from(frame % 10).expect("a frame of the cycle");
    12 * into.min(10 - into)
}

/// Which stripes of [`pulsing`] stripes pulse.
#[derive(Clone, Copy, Debug)]
enum Pulse {
    /// The light ones, all at once.
    Light,
    /// The light ones, every other one half a cycle after its neighbours.
    Opposite,
    /// The dark ones, from code value 20 up to 120 and back: about 1.4 to 37.6 cd/m2.
    Dark,
}

/// The code value at column `x` of upright stripes of `period` pixels, code values 255 and 20,
/// shifted by `shift` 1,024ths of a pixel and dipped by `dipped`, as `pulse` says.
fn pulsing_with(dipped: u16, shift: i64, x: u32, period: i64, pulse: Pulse) -> u16 {
    let stripe = stripe_at(x, period, shift);
    match (pulse, stripe.rem_euclid(4)) {
        (Pulse::Dark, 1 | 3) => 20 + 5 * dipped / 3,
        (_, 1 | 3) => 20,
        (Pulse::Opposite, 2) => 255 - (60 - dipped),
        (Pulse::Light | Pulse::Opposite, _) => 255 - dipped,
        (Pulse::Dark, _) => 255,
    }
}

/// 45 frames of [`pulsing_with`] stripes over [`COLUMNS`] on a grey of 128, analysed against
/// [`WITH_A_PATTERN_RULE`].
fn pulsing_over_columns_analysis(
    period: i64,
    pulse: Pulse,
    every: Option<u32>,
) -> seizurecheck_core::analysis::Analysis {
    drawn_columns_analysis(
        1_920,
        1_080,
        45,
        |frame| {
            let shift = every.map_or(0, |every| i64::from(frame / every) * PIXEL);
            (dip(frame), shift)
        },
        |&(dipped, shift), x| {
            if COLUMNS.contains(&x) {
                pulsing_with(dipped, shift, x, period, pulse)
            } else {
                128
            }
        },
        &WITH_A_PATTERN_RULE,
    )
}

#[test]
fn stripes_that_pulse_in_place_are_changing() {
    // The issue's scene: the middle 1,440 x 720 pixels, half of the frame. The light stripes
    // of 60 pixels have 58 samples between their edges and a whole tile inside, which reads the
    // pulse from the tiles at the stripe's ends.
    let periods = [20, 120];
    let analyses = on_four_threads(&periods, |&period| {
        let row_len = 1_920 * 3;
        drawn_by_key_analysis(
            1_920,
            1_080,
            45,
            dip,
            |&dipped, samples| {
                samples.fill(128);
                let band = &mut samples[180 * row_len..900 * row_len];
                fill_row_from(&mut band[..row_len], |x| {
                    if (240..1_680).contains(&x) {
                        pulsing_with(dipped, 0, x, period, Pulse::Light)
                    } else {
                        128
                    }
                });
                repeat_first_row(band, row_len);
            },
            &WITH_A_PATTERN_RULE,
        )
    });
    for (period, analysis) in periods.into_iter().zip(analyses) {
        assert_eq!(
            largest(&analysis, PatternKind::Changing),
            1_440 * 720,
            "period {period}"
        );
    }
}

#[test]
fn stripes_that_pulse_in_opposite_phase_or_while_they_drift_and_dark_ones_are_changing() {
    // Over 30.6% of the frame, under the limit of 40% for a stationary pattern. Neighbouring
    // light stripes in opposite phase keep the mean of a place level, and each stripe still
    // pulses. Stripes that drift keep their level as they move.
    let scenes = [
        (20, Pulse::Opposite, None),
        (120, Pulse::Opposite, None),
        (20, Pulse::Light, Some(5)),
        (20, Pulse::Light, Some(30)),
        (120, Pulse::Light, Some(30)),
        (20, Pulse::Opposite, Some(5)),
        (20, Pulse::Dark, None),
        (120, Pulse::Dark, None),
    ];
    let found = on_four_threads(&scenes, |&(period, pulse, every)| {
        let analysis = pulsing_over_columns_analysis(period, pulse, every);
        largest(&analysis, PatternKind::Changing)
    });
    // All of the columns, and the few pixels of the grey at their sides that the pattern takes
    // in. Dark stripes are held to a changing area over a quarter of the frame, a failure: at
    // period 20 theirs was 634,658 pixels, 382 fewer than the columns.
    let columns = u64::from(COLUMNS.end - COLUMNS.start) * 1_080;
    let quarter = 1_920 * 1_080 / 4;
    for (scene, changing) in scenes.iter().zip(found) {
        let least = if matches!(scene.1, Pulse::Dark) {
            quarter + 1
        } else {
            columns
        };
        assert!(changing >= least, "{scene:?}: {changing}");
    }
}

#[test]
fn issue_234_light_stripes_of_two_and_three_pixels_that_pulse_are_changing() {
    // The pattern covers 30.6% of the frame. The stationary limit passes it and the
    // changing limit fails it.
    let analyses = on_four_threads(&[4, 6], |&period| {
        pulsing_over_columns_analysis(period, Pulse::Light, None)
    });
    for analysis in analyses {
        assert_eq!(found(&analysis).verdicts, ALL_FAIL);
        assert!(largest(&analysis, PatternKind::Changing) > 1_920 * 1_080 / 4);
    }
}

#[test]
fn issue_234_stripes_pulsing_at_two_pixels_per_frame_are_changing() {
    let scenes = [(2, true), (-2, true), (2, false)];
    let analyses = on_four_threads(&scenes, |&(speed, pulses)| {
        drawn_columns_analysis(
            1_920,
            1_080,
            45,
            |frame| {
                let shift = (i64::from(frame) * speed).rem_euclid(20) * PIXEL;
                let dipped = if pulses { dip(frame) } else { 0 };
                (shift, dipped)
            },
            |&(shift, dipped), x| {
                if !COLUMNS.contains(&x) {
                    128
                } else if stripe_at(x, 20, shift) % 2 != 0 {
                    20
                } else {
                    255 - dipped
                }
            },
            &WITH_A_PATTERN_RULE,
        )
    });
    for ((speed, pulses), analysis) in scenes.into_iter().zip(analyses) {
        let expected = if pulses { ALL_FAIL } else { ALL_PASS };
        assert_eq!(found(&analysis).verdicts, expected, "speed {speed}");
        if pulses {
            assert!(largest(&analysis, PatternKind::Changing) > 1_920 * 1_080 / 4);
        }
    }
}

/// Flashes also fail the 30 fps clip. Check the kind and area in each pattern result.
fn check_pan(fps: u32, expected: bool, grey: impl Fn(u32, u32) -> u16) {
    let analysis = drawn_columns_analysis_at(
        1_920,
        1_080,
        [1, fps],
        &(0..45).collect::<Vec<_>>(),
        |frame| frame,
        |&frame, x| grey(frame, x),
        &WITH_A_PATTERN_RULE,
    );
    for result in &analysis.results {
        let pattern = result.pattern.as_ref().expect("a pattern check");
        let changing = pattern.failures.iter().any(|failure| {
            failure.kind == PatternKind::Changing && failure.area_pixels > 1_920 * 1_080 / 4
        });
        assert_eq!(changing, expected, "{:?}, {fps} fps", result.rule_set.id);
        if !expected {
            assert_eq!(pattern.failures, []);
        }
    }
}

#[test]
fn issue_299_the_displayed_pulse_counts_during_a_pan() {
    for fps in [15, 30] {
        check_pan(fps, true, |frame, x| {
            if COLUMNS.contains(&x) {
                pulsing_with(
                    dip(frame),
                    3 * i64::from(frame) * PIXEL,
                    x,
                    20,
                    Pulse::Light,
                )
            } else {
                128
            }
        });
    }
}

#[test]
fn issue_299_partial_replacement_with_and_without_a_fixed_column() {
    // Each step exposes another panel, with 517 columns of the old picture still visible.
    // The light stripes of the 900-column panel on screen pulse as a group.
    for fixed in [false, true] {
        check_pan(15, true, |frame, x| {
            if fixed && x == 1 {
                return 0;
            }
            let position = i64::from(x) - 1_403 * i64::from(frame) - 800;
            let panel = position.div_euclid(1_400);
            let offset = position.rem_euclid(1_400);
            if offset >= 900 {
                80 + 3 * u16::try_from((offset - 900) / 20).expect("a strip of the surround")
            } else if offset % 100 < 50 {
                255 - dip(u32::try_from((-panel).rem_euclid(10)).expect("a frame of the cycle"))
            } else {
                20
            }
        });
    }
}

#[test]
fn issue_299_a_drift_with_steady_levels_is_not_a_pulse() {
    // At 23 pixels per frame one stripe appears to move three samples and pulse,
    // but the adjacent light stripes show different parts of the cycle.
    for speed in [3, 23] {
        check_pan(15, false, |frame, x| {
            if !COLUMNS.contains(&x) {
                return 128;
            }
            let stripe = stripe_at(x, 20, speed * i64::from(frame) * PIXEL);
            if stripe % 2 != 0 {
                20
            } else if speed == 3 {
                255
            } else {
                255 - dip(u32::try_from((stripe / 2).rem_euclid(10)).expect("a stripe in the cycle"))
            }
        });
    }
}

#[test]
fn issue_299_a_pulse_over_only_half_the_patch_does_not_fail_the_whole() {
    check_pan(15, false, |frame, x| {
        if !COLUMNS.contains(&x) {
            return 128;
        }
        let dipped = if x < 394 { dip(frame) } else { 0 };
        pulsing_with(dipped, 3 * i64::from(frame) * PIXEL, x, 20, Pulse::Light)
    });
}

#[test]
fn issue_299_thin_stripes_with_a_widening_gap_pass() {
    // The peak changes when a stripe lies between samples. Its light is conserved.
    check_pan(15, false, |frame, x| {
        if !COLUMNS.contains(&x) {
            return 128;
        }
        for k in -12..12 {
            let centre = 2 * (394 + 40 * k) + i64::from(frame) * if k < 6 { 1 } else { 3 };
            let codes: &[u16] = if centre % 2 == 0 {
                &[188, 255, 188]
            } else {
                &[138, 225, 225, 138]
            };
            if let Ok(index) = usize::try_from(i64::from(x) - centre.div_euclid(2) + 1)
                && let Some(&code) = codes.get(index)
            {
                return code;
            }
        }
        20
    });
}

/// Light stripes that start every 20 pixels and slide by `slide` pixels a frame, `widths` pixels
/// wide in turn, over [`COLUMNS`]. `light` gives the code value of each from the frame and the
/// number of the stripe.
fn check_slide(
    fps: u32,
    slide: i64,
    widths: [i64; 2],
    expected: bool,
    light: impl Fn(u32, i64) -> u16,
) {
    check_pan(fps, expected, |frame, x| {
        if !COLUMNS.contains(&x) {
            return 128;
        }
        let position = i64::from(x) - slide * i64::from(frame);
        let stripe = position.div_euclid(20);
        let width = widths[usize::from(stripe.rem_euclid(2) == 1)];
        if position.rem_euclid(20) < width {
            light(frame, stripe)
        } else {
            20
        }
    });
}

#[test]
fn issue_1077_a_slide_keeps_the_pulse_of_stripes_narrower_than_their_gaps() {
    // At four pixels a frame less than half of a stripe lies where it lay before.
    for slide in [3, -3, 4] {
        check_slide(15, slide, [7, 7], true, |frame, _| 255 - dip(frame));
    }
}

#[test]
fn issue_1077_a_slide_keeps_the_pulse_of_stripes_of_two_widths() {
    for slide in [3, -3] {
        check_slide(15, slide, [10, 9], true, |frame, _| 255 - dip(frame));
    }
}

/// How far encoding lifts the level of stripe `stripe` in frame `frame`, by 0 to 8 code values.
/// Most neighbours differ by 2 of them and some by 7, about 4 and 13 cd/m2 near white, which is
/// about the spread of an H.264 file of ordinary quality.
fn spread(frame: u32, stripe: i64) -> u16 {
    let mixed = (stripe * 7 + i64::from(frame) * 5).rem_euclid(9);
    u16::try_from(mixed).expect("below 9")
}

#[test]
fn issue_1077_a_slide_keeps_the_pulse_of_stripes_whose_levels_differ_a_little() {
    check_slide(15, 3, [10, 10], true, |frame, stripe| {
        247 - dip(frame) + spread(frame, stripe)
    });
    // The same differences without a pulse are a smooth flow.
    check_slide(15, 3, [10, 10], false, |frame, stripe| {
        247 + spread(frame, stripe)
    });
}

#[test]
fn issue_1077_a_slide_keeps_the_pulse_of_dark_stripes() {
    // Dark stripes of 7 pixels between light ones of 13 go from code value 20 to 120 and back.
    check_pan(15, true, |frame, x| {
        if !COLUMNS.contains(&x) {
            128
        } else if (i64::from(x) - 3 * i64::from(frame)).rem_euclid(20) < 7 {
            20 + 5 * dip(frame) / 3
        } else {
            255
        }
    });
}

#[test]
fn issue_1077_a_slide_keeps_the_pulse_of_level_and_slanted_stripes() {
    // Level stripes of 7 of 20 pixels move by 3 pixels a frame. Slanted ones have 7 of 16 samples
    // along a diagonal, which are two pixels of `x + y` apart, and move by 3 samples.
    let analyses = on_four_threads(&[false, true], |&slanted| {
        drawn(960, 540, 45, |frame, x, y| {
            let (at, period, light, slide) = if slanted {
                (x + y, 32, 14, 6)
            } else {
                (y, 20, 7, 3)
            };
            if !(50..350).contains(&x) {
                128
            } else if (i64::from(at) - slide * i64::from(frame)).rem_euclid(period) < light {
                255 - dip(frame)
            } else {
                20
            }
        })
    });
    for (found, stripes) in analyses.iter().zip(["level", "slanted"]) {
        assert_eq!(found.verdicts, ALL_FAIL, "{stripes} stripes: {found:?}");
    }
}

#[test]
fn issue_1077_a_pulse_among_steady_stripes_is_lost() {
    // A known limit: every other light stripe pulses. Those beside it keep their level, so the
    // neighbours do not agree.
    check_slide(15, 3, [10, 10], false, |frame, stripe| {
        if stripe.rem_euclid(2) == 0 {
            255 - dip(frame)
        } else {
            255
        }
    });
}

#[test]
fn issue_1077_a_pan_over_narrow_stripes_of_steady_levels_is_not_a_pulse() {
    for (slide, widths) in [(23, [7, 7]), (24, [7, 7]), (23, [10, 9]), (17, [10, 9])] {
        check_slide(15, slide, widths, false, |_, stripe| {
            255 - dip(u32::try_from(stripe.rem_euclid(10)).expect("a stripe in the cycle"))
        });
    }
}

#[test]
fn issue_1077_small_differences_between_steady_stripes_do_not_add_up_to_a_pulse() {
    // Neighbours differ by 5 code values, about 8 cd/m2, so each step of the path is within the
    // tolerance. The stripe that had the earlier level is still in view.
    for widths in [[10, 10], [7, 7]] {
        check_slide(15, 23, widths, false, |_, stripe| {
            let into = u16::try_from(stripe.rem_euclid(10)).expect("a stripe in the cycle");
            255 - 5 * into.min(10 - into)
        });
    }
}

#[test]
fn issue_1077_a_pan_by_parts_of_a_pixel_does_not_add_up_to_a_pulse() {
    // The path moves by two pixels in some frames, which needs no neighbour, and by three in the
    // others. At 60 frames a second a whole leg of the path can have moves of two pixels only.
    // One longer move before it is enough to ask for the stripe with the earlier level.
    let narrow = COLUMNS;
    let wide = 100..1_000;
    let pans = [
        (15, 224, narrow.clone()),
        (15, 225, narrow.clone()),
        (15, 227, narrow.clone()),
        (60, 422, narrow.clone()),
        (60, 378, narrow.clone()),
        (60, 624, narrow),
        (60, 222, wide),
    ];
    for (fps, tenths, columns) in pans {
        check_pan(fps, false, |frame, x| {
            if !columns.contains(&x) {
                return 128;
            }
            let position = i64::from(x) - (tenths * i64::from(frame)).div_euclid(10);
            let into = u16::try_from(position.div_euclid(20).rem_euclid(10)).expect("a stripe");
            if position.rem_euclid(20) < 10 {
                255 - 5 * into.min(10 - into)
            } else {
                20
            }
        });
    }
}

#[test]
fn issue_1077_a_pan_over_stripes_of_a_fractional_period_does_not_add_up_to_a_pulse() {
    // About a pixel more than a period a frame. The two ends of a stripe are rounded on their own,
    // so in some frames one moves by two pixels and the other by one, and in most both move by
    // one. That is not a stripe that stays in place. All lengths are in tenths of a pixel.
    let round = |tenths: i64| (tenths + 5).div_euclid(10);
    for (fps, pan, period, width) in [(60, 246, 235, 141), (50, 256, 245, 171)] {
        check_pan(fps, false, |frame, x| {
            if !(100..1_000).contains(&x) {
                return 128;
            }
            let (at, moved) = (i64::from(x), pan * i64::from(frame));
            let guess = (10 * at - moved).div_euclid(period);
            for stripe in guess - 1..=guess + 1 {
                let start = moved + stripe * period;
                if (round(start)..round(start + width)).contains(&at) {
                    let into = u16::try_from(stripe.rem_euclid(8)).expect("a stripe");
                    return 240 - 5 * into.min(8 - into);
                }
            }
            20
        });
    }
}

#[test]
fn issue_1077_a_pan_over_groups_of_equal_stripes_does_not_add_up_to_a_pulse() {
    // In the frame of a longer move both neighbours have the level of the stripe. The path still
    // comes from another stripe. Near one period a frame its next moves of two pixels lead over
    // the edge of a group, and near two periods the longer move itself does.
    for (fps, tenths, light, group) in [
        (60, 222, 14, 10),
        (60, 178, 12, 15),
        (50, 222, 14, 10),
        (60, 424, 14, 10),
        (25, 424, 14, 3),
    ] {
        check_pan(fps, false, |frame, x| {
            if !(100..1_200).contains(&x) {
                return 128;
            }
            let position = i64::from(x) - (tenths * i64::from(frame)).div_euclid(10);
            if position.rem_euclid(20) >= light {
                20
            } else if position.div_euclid(20 * group).rem_euclid(2) == 0 {
                255
            } else {
                195
            }
        });
    }
}

#[test]
fn issue_1077_a_path_that_starts_beside_the_darkest_stripe_does_not_add_up_to_a_pulse() {
    // The next stripes agree with the darkest one of the cycle alone, so the path of a pixel can
    // start there in a frame whose stripes moved by one pixel at one end and two at the other.
    // From there it moves by at most two a frame. Lengths are in tenths of a pixel.
    let found = drawn_columns_at(
        1_920,
        1_080,
        [1, 24],
        &(0..40).collect::<Vec<_>>(),
        |frame| frame,
        |&frame, x| {
            let at = 10 * i64::from(x) - 318 * i64::from(frame) + 1;
            if !COLUMNS.contains(&x) {
                128
            } else if at.rem_euclid(339) < 161 {
                let into = at.div_euclid(339).rem_euclid(8);
                [255, 249, 243, 236, 230][usize::try_from(into.min(8 - into)).expect("a stripe")]
            } else {
                20
            }
        },
    );
    assert_eq!(found.verdicts, ALL_PASS);
}

/// The code value at column `x` of upright stripes with a period of 20 pixels, code values 255
/// and 20, over columns 50 to 349 of a frame 960 pixels wide, 31.25% of it, on a grey of 128.
/// The light stripes are at 195 while `dipped`, about 109 instead of 200 cd/m2.
fn dipping(x: u32, dipped: bool) -> u16 {
    if !(50..350).contains(&x) {
        128
    } else if stripe_at(x, 20, 0) % 2 != 0 {
        20
    } else if dipped {
        195
    } else {
        255
    }
}

#[test]
fn a_stripe_that_steps_back_within_half_a_second_pulses_at_every_rate() {
    // The light stripes step down and, `apart` frames later, back up. Less than 0.5 s apart
    // that is a pulse, and the stripes are changing over 31.25% of the frame, over the limit
    // of 25%; 0.5 s or more apart they are two steps of a stationary pattern.
    let cases: Vec<_> = FRAME_RATES
        .into_iter()
        .flat_map(|frame_rate| {
            let half_second = i64::try_from(frame_rate.half_second).expect("a small count");
            [
                (frame_rate, half_second - 1, ALL_FAIL),
                (frame_rate, half_second, ALL_PASS),
            ]
        })
        .collect();
    let results = on_four_threads(&cases, |&(frame_rate, apart, _)| {
        let half_second = i64::try_from(frame_rate.half_second).expect("a small count");
        let [per_second, seconds] = frame_rate.array();
        let first = half_second + 1;
        let times: Vec<i64> = (0..first + apart + half_second + 2).collect();
        drawn_columns_at(
            960,
            540,
            [seconds, per_second],
            &times,
            |frame| (first..first + apart).contains(&i64::from(frame)),
            |&dipped, x| dipping(x, dipped),
        )
        .verdicts
    });
    for (&(frame_rate, _, expected), verdicts) in cases.iter().zip(results) {
        assert_eq!(verdicts, expected, "{frame_rate:?}");
    }
}

#[test]
fn at_variable_frame_times_a_stripe_that_steps_back_within_half_a_second_pulses() {
    // The light stripes step down at 600 ms and back up 499 or 500 ms later.
    let results = on_four_threads(&[499, 500], |&apart| {
        let times = variable_frame_times(&[600, 600 + apart], 1_800);
        let frame_at = |time: i64| times.iter().position(|&at| at == time).expect("a frame");
        let dipped = frame_at(600)..frame_at(600 + apart);
        drawn_columns_at(
            960,
            540,
            [1, 1_000],
            &times,
            |frame| dipped.contains(&usize::try_from(frame).expect("a small count")),
            |&is_dipped, x| dipping(x, is_dipped),
        )
        .verdicts
    });
    assert_eq!(results[0], ALL_FAIL);
    assert_eq!(results[1], ALL_PASS);
}

/// The code value of a scene that must pass at column `x`, row `y` of frame `frame`, inside
/// [`COLUMNS`].
fn passing(scene: Scene, frame: u32, x: u32, y: u32) -> u16 {
    match scene {
        // Upright stripes with a period of 20 pixels that fade in from black over a second,
        // stay 2 s and fade out over a second: the level steps up in the fade in and down in
        // the fade out, more than 0.5 s later.
        Scene::Fade => {
            let thirtieths = frame.min(30).min(120_u32.saturating_sub(frame));
            if stripe_at(x, 20, 0) % 2 == 0 {
                u16::try_from(255 * thirtieths / 30).expect("a code value")
            } else {
                0
            }
        }
        // Upright stripes at 115.5 cd/m2 cut to level ones at 37.6 cd/m2 in the same place and
        // back a second later: no stripe is both.
        Scene::Cut => {
            if (30..60).contains(&frame) {
                if y % 20 < 10 { 120 } else { 0 }
            } else if stripe_at(x, 20, 0) % 2 == 0 {
                200
            } else {
                0
            }
        }
        // Light stripes of 8 pixels at 115.5 and at 37.6 cd/m2 in turn, a period of 32, that
        // move a pixel to the right every 5 frames: a place gets the other level, a stripe
        // keeps its own.
        Scene::TwoLevels => match stripe_at(x, 16, i64::from(frame / 5) * PIXEL).rem_euclid(4) {
            0 => 200,
            2 => 120,
            _ => 0,
        },
        // The light stripes of stripes with a period of 20 pixels step from 200 to 109 cd/m2
        // once, as at a change of exposure.
        Scene::Step => {
            if stripe_at(x, 20, 0) % 2 != 0 {
                20
            } else if frame < 20 {
                255
            } else {
                195
            }
        }
        Scene::Narrow {
            period,
            light,
            dark,
            drift,
        } => narrow(frame, x, period, light, dark, drift, 2 * PIXEL),
    }
}

/// A scene of [`passing`].
#[derive(Clone, Copy, Debug)]
enum Scene {
    Fade,
    Cut,
    TwoLevels,
    Step,
    /// Issue 180: [`narrow`] stripes.
    Narrow {
        period: i64,
        light: u16,
        dark: u16,
        drift: i64,
    },
}

/// The code value at column `x` of frame `frame` of upright stripes of `period` pixels between
/// code values `light` and `dark` that move `drift` 1,024ths of a pixel to the right a frame,
/// averaging the stripes over `sample_width` 1,024ths of a pixel at each column.
fn narrow(
    frame: u32,
    x: u32,
    period: i64,
    light: u16,
    dark: u16,
    drift: i64,
    sample_width: i64,
) -> u16 {
    let half = period * PIXEL / 2;
    // How much of [0, to) the light stripes cover.
    let light_up_to = |to: i64| {
        let periods = to.div_euclid(period * PIXEL);
        periods * half + (to - periods * period * PIXEL).min(half)
    };
    let from = i64::from(x) * PIXEL - PIXEL / 2 - i64::from(frame) * drift;
    let cover = light_up_to(from + sample_width) - light_up_to(from);
    let grey = i64::from(dark) + (i64::from(light) - i64::from(dark)) * cover / sample_width;
    u16::try_from(grey).expect("a code value")
}

#[test]
fn narrow_stripes_with_one_pixel_soft_edges_can_drift_without_pulsing() {
    let analysis = drawn_columns_analysis(
        1_920,
        1_080,
        60,
        |frame| frame,
        |&frame, x| {
            if COLUMNS.contains(&x) {
                narrow(frame, x, 4, 255, 0, 51, PIXEL)
            } else {
                128
            }
        },
        &WITH_A_PATTERN_RULE,
    );
    assert_eq!(
        found(&analysis).verdicts,
        ALL_PASS,
        "largest changing area in pixels: {}",
        largest(&analysis, PatternKind::Changing)
    );
}

fn passing_verdicts(scene: Scene, frames: u32) -> crate::support::Verdicts {
    match scene {
        Scene::Cut => {
            drawn_by_key(
                1_920,
                1_080,
                frames,
                |frame| (30..60).contains(&frame),
                |&level, samples| {
                    let row_len = 1_920 * 3;
                    if level {
                        for (y, row) in samples.chunks_exact_mut(row_len).enumerate() {
                            let stripe = if y % 20 < 10 { 120 } else { 0 };
                            fill_row_from(row, |x| if COLUMNS.contains(&x) { stripe } else { 128 });
                        }
                    } else {
                        fill_row_from(&mut samples[..row_len], |x| {
                            if COLUMNS.contains(&x) {
                                passing(Scene::Cut, 0, x, 0)
                            } else {
                                128
                            }
                        });
                        repeat_first_row(samples, row_len);
                    }
                },
            )
            .verdicts
        }
        Scene::Fade => {
            drawn_columns(
                1_920,
                1_080,
                frames,
                |frame| frame.min(30).min(120_u32.saturating_sub(frame)),
                |&thirtieths, x| {
                    if !COLUMNS.contains(&x) {
                        128
                    } else if stripe_at(x, 20, 0) % 2 == 0 {
                        u16::try_from(255 * thirtieths / 30).expect("a code value")
                    } else {
                        0
                    }
                },
            )
            .verdicts
        }
        Scene::TwoLevels => {
            drawn_columns(
                1_920,
                1_080,
                frames,
                |frame| frame / 5,
                |&step, x| {
                    if COLUMNS.contains(&x) {
                        passing(Scene::TwoLevels, step * 5, x, 0)
                    } else {
                        128
                    }
                },
            )
            .verdicts
        }
        Scene::Step => {
            drawn_columns(
                1_920,
                1_080,
                frames,
                |frame| frame < 20,
                |&before, x| {
                    if COLUMNS.contains(&x) {
                        passing(Scene::Step, if before { 0 } else { 20 }, x, 0)
                    } else {
                        128
                    }
                },
            )
            .verdicts
        }
        Scene::Narrow { .. } => {
            drawn_columns(
                1_920,
                1_080,
                frames,
                |frame| frame,
                |&frame, x| {
                    if COLUMNS.contains(&x) {
                        passing(scene, frame, x, 0)
                    } else {
                        128
                    }
                },
            )
            .verdicts
        }
    }
}

#[test]
fn a_fade_a_cut_a_drift_of_two_levels_and_a_step_pass() {
    let mut scenes = vec![
        (Scene::Fade, 120),
        (Scene::Cut, 90),
        (Scene::TwoLevels, 60),
        (Scene::Step, 45),
    ];
    // Issue 180: 0.02, 0.05 and 0.1 pixels a frame.
    for period in [4, 5] {
        for (light, dark) in [(255, 0), (200, 40)] {
            for drift in [20, 51, 102] {
                let stripes = Scene::Narrow {
                    period,
                    light,
                    dark,
                    drift,
                };
                scenes.push((stripes, 60));
            }
        }
    }
    let found = on_four_threads(&scenes, |&(scene, frames)| passing_verdicts(scene, frames));
    for ((scene, _), verdicts) in scenes.iter().zip(found) {
        assert_eq!(verdicts, ALL_PASS, "{scene:?}");
    }
}

#[test]
fn issue_241_single_pixel_light_lines_pulsing_in_place_are_changing() {
    let periods = [4, 6, 8, 12, 20];
    let analyses = on_four_threads(&periods, |&period| {
        drawn_columns_analysis(
            1_920,
            1_080,
            45,
            dip,
            |&dipped, x| {
                if !COLUMNS.contains(&x) {
                    128
                } else if (x - COLUMNS.start).is_multiple_of(period) {
                    255 - dipped
                } else {
                    20
                }
            },
            &WITH_A_PATTERN_RULE,
        )
    });
    for (period, analysis) in periods.into_iter().zip(analyses) {
        assert_eq!(
            found(&analysis).verdicts,
            ALL_FAIL,
            "period {period}, changing {}",
            largest(&analysis, PatternKind::Changing)
        );
        assert!(largest(&analysis, PatternKind::Changing) > 1_920 * 1_080 / 4);
    }
}

#[test]
fn issue_241_softened_stationary_pulse_is_changing() {
    let analysis = drawn_columns_analysis(
        640,
        128,
        54,
        dip,
        |&dipped, x| {
            if !(100..300).contains(&x) {
                return 128;
            }
            let peak = 255 - dipped;
            match (x - 100) % 4 {
                0 | 2 => peak / 2,
                1 => peak,
                _ => 0,
            }
        },
        &WITH_A_PATTERN_RULE,
    );
    assert_eq!(
        found(&analysis).verdicts,
        ALL_FAIL,
        "changing {}",
        largest(&analysis, PatternKind::Changing)
    );
    assert!(largest(&analysis, PatternKind::Changing) > 640 * 128 / 4);
}

#[test]
fn issue_241_single_pixel_lines_that_are_still_or_step_once_pass() {
    let scenes: Vec<_> = [4, 6, 8, 12, 20]
        .into_iter()
        .flat_map(|period| [(period, false), (period, true)])
        .collect();
    let analyses = on_four_threads(&scenes, |&(period, step)| {
        drawn_columns_analysis(
            1_920,
            1_080,
            45,
            |frame| step && frame >= 20,
            |&stepped, x| {
                if !COLUMNS.contains(&x) {
                    128
                } else if (x - COLUMNS.start).is_multiple_of(period) {
                    if stepped { 195 } else { 255 }
                } else {
                    20
                }
            },
            &WITH_A_PATTERN_RULE,
        )
    });
    for (scene, analysis) in scenes.iter().zip(analyses) {
        assert_eq!(found(&analysis).verdicts, ALL_PASS, "{scene:?}");
        assert_eq!(largest(&analysis, PatternKind::Changing), 0, "{scene:?}");
    }
}
