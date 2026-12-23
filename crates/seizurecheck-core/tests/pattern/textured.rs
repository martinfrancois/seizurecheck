//! Held full-frame stripes with grain inside each stripe.

use crate::support::{
    Ending, WITH_A_PATTERN_RULE, analyse_frames_ending, drawn_analysis_at, drawn_frames,
    from_3_2_picture_heights,
};
use seizurecheck_core::pattern::PatternKind;
use seizurecheck_core::viewing_condition::ViewingCondition;

fn grain(x: u32, y: u32) -> bool {
    // A fixed integer hash gives each sample a level independent of the stripe boundary.
    let mut bits = (x + y * 640 + 37).wrapping_mul(0x7feb_352d);
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
    bits >> 31 != 0
}

fn level(light: bool, high: bool) -> u16 {
    match (light, high) {
        (true, true) => 255,
        (true, false) => 190,
        (false, true) => 100,
        (false, false) => 0,
    }
}

#[test]
fn textured_stripes_cover_the_original_frame_and_its_transpose_from_the_first_picture() {
    for transpose in [false, true] {
        let (w, h) = if transpose { (360, 640) } else { (640, 360) };
        let analysis = drawn_analysis_at(
            w,
            h,
            [1, 2],
            &[0, 1, 2],
            |_, x, y| {
                let (x, y) = if transpose { (y, x) } else { (x, y) };
                level((x / 10).is_multiple_of(2), grain(x, y))
            },
            &WITH_A_PATTERN_RULE,
            Ending::Unstated,
        );
        for result in analysis.results {
            let findings = &result.pattern.as_ref().unwrap().failures;
            assert_eq!(findings.len(), 1, "{transpose} / {:?}", result.rule_set.id);
            let failure = &findings[0];
            assert!(
                result
                    .rests_on(failure.lenient)
                    .any(|i| i.id == "held-textured-stripes")
            );
            assert_eq!(failure.kind, PatternKind::Stationary);
            assert_eq!(
                (failure.onset.frame, failure.start.frame, failure.end.frame),
                (0, 0, 2)
            );
            assert_eq!(
                (failure.area_pixels, failure.even_pixels, failure.pairs),
                (230_400, 230_400, 32)
            );
            assert_eq!(failure.shortest_period.sixteenths_of_a_pixel, 320);
            assert_eq!(failure.longest_period, failure.shortest_period);
            assert_eq!(
                (
                    failure.bounds.left,
                    failure.bounds.top,
                    failure.bounds.right,
                    failure.bounds.bottom
                ),
                (0, 0, w, h)
            );
        }
    }
}

#[test]
fn overlapping_stripe_ranges_supply_no_stationary_failure() {
    for control in ["dark grain", "light grain", "checker", "interior outlier"] {
        let analysis = drawn_analysis_at(
            640,
            360,
            [1, 2],
            &[0, 1, 2],
            |_, x, y| {
                let light = (x / 10).is_multiple_of(2);
                let high = grain(x, y);
                match control {
                    "dark grain" => level(false, high),
                    "light grain" => level(true, high),
                    "checker" => level(light ^ (y % 10 >= 8), high),
                    _ if (x, y) == (2, 25) => 0,
                    _ => level(light, high),
                }
            },
            &WITH_A_PATTERN_RULE,
            Ending::Unstated,
        );
        for r in analysis.results {
            assert!(
                r.pattern.unwrap().failures.is_empty(),
                "{control}: {:?}",
                r.rule_set.id
            );
        }
    }
}

#[test]
fn textured_stripes_use_the_stationary_pair_threshold_of_each_rule() {
    // Narrow the picture without changing its height, so the period stays in band.
    for (w, expected) in [
        (100, [false; 4]),
        (120, [true, true, false, true]),
        (160, [true, true, false, true]),
        (180, [true; 4]),
    ] {
        let analysis = drawn_analysis_at(
            w,
            360,
            [1, 2],
            &[0, 1],
            |_, x, y| level((x / 10).is_multiple_of(2), grain(x, y)),
            &WITH_A_PATTERN_RULE,
            Ending::Unstated,
        );
        let failed: Vec<_> = analysis
            .results
            .into_iter()
            .map(|r| !r.pattern.unwrap().failures.is_empty())
            .collect();
        assert_eq!(failed, expected, "{w}");
    }
}

#[test]
fn held_stripes_use_the_callers_pair_limit_and_exact_end_time() {
    use seizurecheck_core::frame::{TimeBase, Timestamp};
    use seizurecheck_core::rule_set::{ITU_R_BT1702_3, Interval};

    let base = TimeBase::new(1, 1000).unwrap();
    // Both widths have fewer pairs than the default detector retains.
    for (width, pairs, until, expected) in [
        (20, 1, 250, true),
        (80, 4, 249, false),
        (80, 4, 250, true),
        (80, 5, 250, false),
    ] {
        let mut rule_set = ITU_R_BT1702_3;
        let rule = rule_set.pattern.as_mut().unwrap();
        rule.stationary_pairs = pairs;
        rule.changing_pairs = pairs;
        rule.time_on_screen = Interval::milliseconds(250);
        let result = drawn_analysis_at(
            width,
            360,
            [1, 1000],
            &[0, 17],
            |_, x, y| level((x / 10).is_multiple_of(2), grain(x, y)),
            &[rule_set],
            Ending::At(Timestamp {
                pts: until,
                time_base: base,
            }),
        );
        let failures = &result.results[0].pattern.as_ref().unwrap().failures;
        assert_eq!(!failures.is_empty(), expected, "{pairs} / {until}");
        if expected {
            assert_eq!((failures[0].start.frame, failures[0].onset.frame), (1, 0));
        }
    }
}

#[test]
fn one_picture_with_a_stated_half_second_end_does_not_establish_a_hold() {
    use seizurecheck_core::frame::{TimeBase, Timestamp};
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    let analysis = drawn_analysis_at(
        180,
        360,
        [1, 1000],
        &[0],
        |_, x, y| level((x / 10).is_multiple_of(2), grain(x, y)),
        &[OFCOM_ANNEX_1],
        Ending::At(Timestamp {
            pts: 500,
            time_base: TimeBase::new(1, 1000).unwrap(),
        }),
    );
    let rule = &analysis.results[0];
    assert_eq!(rule.pattern.as_ref().unwrap().failures, []);
    assert!(
        rule.interpretations
            .iter()
            .all(|i| i.id != "held-textured-stripes")
    );
}

#[test]
fn a_changed_pixel_ends_the_hold_and_its_replacement_starts_at_its_own_time() {
    let analysis = drawn_analysis_at(
        180,
        360,
        [1, 1000],
        &[0, 100, 499, 700, 999, 1000],
        |frame, x, y| {
            let high = grain(x, y) ^ (frame >= 2 && x == 2 && y == 25);
            level((x / 10).is_multiple_of(2), high)
        },
        &WITH_A_PATTERN_RULE,
        Ending::Unstated,
    );
    for rule in analysis.results {
        let failures = rule.pattern.unwrap().failures;
        assert_eq!(failures.len(), 1);
        assert_eq!(
            (
                failures[0].start.timestamp.pts,
                failures[0].onset.timestamp.pts
            ),
            (700, 499)
        );
    }
}

#[test]
fn held_stripes_in_a_time_range_use_the_margin_and_clip_the_reported_onset() {
    use core::num::NonZeroU64;
    use seizurecheck_core::time_range::{Margins, Seconds, TimeRange};

    let ms = |value| Seconds::new(value, NonZeroU64::new(1000).unwrap());
    let range = TimeRange::new(ms(500), Some(ms(1000))).unwrap();
    let margins = Margins {
        from_start: true,
        before: Seconds::ZERO,
        after: ms(500),
    };
    let analysis = drawn_analysis_at(
        180,
        360,
        [1, 1000],
        &[0, 200, 500, 700, 1000, 2000],
        |_, x, y| level((x / 10).is_multiple_of(2), grain(x, y)),
        &WITH_A_PATTERN_RULE,
        Ending::Range(range, margins),
    );
    for rule in analysis.results {
        let failures = rule.pattern.unwrap().failures;
        assert_eq!(failures.len(), 1);
        let f = &failures[0];
        assert_eq!(
            (
                f.onset.timestamp.pts,
                f.start.timestamp.pts,
                f.end.timestamp.pts
            ),
            (500, 500, 1000)
        );
    }
}

#[test]
fn a_reversing_pattern_inside_stationary_stripes_keeps_its_changing_failure() {
    let times: Vec<_> = (0..24).collect();
    let analysis = drawn_analysis_at(
        640,
        360,
        [1, 12],
        &times,
        |f, x, y| {
            level(
                !(x / 10).is_multiple_of(2),
                !(y / 4 + f / 4).is_multiple_of(2),
            )
        },
        &WITH_A_PATTERN_RULE,
        Ending::Unstated,
    );
    for r in analysis.results {
        let pattern = r.pattern.unwrap();
        for kind in [PatternKind::Stationary, PatternKind::Changing] {
            let f = pattern.failures.iter().find(|f| f.kind == kind).unwrap();
            assert_eq!(
                (f.start.frame, f.end.frame, f.area_pixels),
                (5, 23, 230_400)
            );
        }
    }
}

#[test]
fn a_translated_pattern_starts_its_hold_on_the_last_step() {
    let times: Vec<_> = (0..36).collect();
    let analysis = drawn_analysis_at(
        180,
        360,
        [1, 12],
        &times,
        |f, x, y| {
            let source = (x + 180 - f.min(13)) % 180;
            level((source / 10).is_multiple_of(2), grain(source, y))
        },
        &WITH_A_PATTERN_RULE,
        Ending::Unstated,
    );
    for r in analysis.results {
        let findings = r.pattern.unwrap().failures;
        assert_eq!(findings.len(), 1);
        let f = &findings[0];
        assert_eq!(
            (f.kind, f.onset.frame, f.start.frame, f.end.frame, f.pairs),
            (PatternKind::Stationary, 13, 18, 35, 9)
        );
    }
}

#[test]
fn the_stripe_period_must_lie_in_the_band_of_the_frame() {
    // At height 720 the fine limit is 2.04 pixels. At height 360 the coarse limit from 3.2
    // picture heights is 49.04. The default's coarse limit is past the nine pairs these frames
    // hold, so the coarse end is tested from a stated distance.
    for (height, stripe, viewing_condition, expected) in [
        (720, 1, ViewingCondition::Default, false),
        (720, 2, ViewingCondition::Default, true),
        (360, 24, from_3_2_picture_heights(), true),
        (360, 25, from_3_2_picture_heights(), false),
    ] {
        let a = analyse_frames_ending(
            viewing_condition,
            drawn_frames(18 * stripe, height, [1, 2], &[0, 1], |_, x, y| {
                level((x / stripe).is_multiple_of(2), grain(x, y))
            }),
            &WITH_A_PATTERN_RULE,
            Ending::Unstated,
        );
        let whole_frame = u64::from(18 * stripe * height);
        for r in a.results {
            assert_eq!(
                r.interpretations
                    .iter()
                    .any(|i| i.id == "held-textured-stripes"),
                expected,
                "{stripe}"
            );
            // Out of the band the stripes add no area. What fails at one pixel a stripe is the
            // grain, on less than the frame.
            let failures = &r.pattern.as_ref().unwrap().failures;
            assert_eq!(
                failures
                    .iter()
                    .any(|f| (f.area_pixels, f.pairs) == (whole_frame, 9)),
                expected,
                "{stripe}: {failures:?}"
            );
            assert!(
                expected || failures.iter().all(|f| f.area_pixels < whole_frame),
                "{stripe}: {failures:?}"
            );
        }
    }
}

#[test]
fn a_critical_step_in_two_columns_inside_one_stripe_keeps_the_whole_pattern() {
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    for first_is_light in [false, true] {
        let result = drawn_analysis_at(
            640,
            360,
            [1, 2],
            &[0, 1],
            |_, x, y| {
                let high = match x {
                    2 => false,
                    3 => true,
                    _ => grain(x, y),
                };
                level((x / 10).is_multiple_of(2) == first_is_light, high)
            },
            &[OFCOM_ANNEX_1],
            Ending::Unstated,
        );
        let rule = &result.results[0];
        let failures = &rule.pattern.as_ref().unwrap().failures;
        assert_eq!(failures.len(), 1);
        let f = &failures[0];
        assert_eq!((f.pairs, f.area_pixels), (32, 230_400));
        assert_eq!(
            rule.rests_on(f.lenient).map(|i| i.id).collect::<Vec<_>>(),
            ["held-textured-stripes"]
        );
        assert!(f.lenient.removed_together);
    }
}

#[test]
fn a_hold_that_starts_inside_a_native_failure_keeps_the_mature_area() {
    use seizurecheck_core::pattern::PatternWarningKind;
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    let times: Vec<_> = (0..22).collect();
    for changing_pairs in [6, 20] {
        let mut rule_set = OFCOM_ANNEX_1;
        rule_set.pattern.as_mut().unwrap().changing_pairs = changing_pairs;
        let result = drawn_analysis_at(
            180,
            360,
            [1, 30],
            &times,
            |f, x, y| {
                if (x / 10).is_multiple_of(2) {
                    190 + u16::from(f >= 20 && x == 1 && y == 1)
                } else {
                    100
                }
            },
            &[rule_set],
            Ending::Unstated,
        );
        let rule = &result.results[0];
        let pattern = rule.pattern.as_ref().unwrap();
        assert_eq!(pattern.failures.len(), 1);
        assert!(
            pattern
                .warnings
                .iter()
                .all(|w| w.kind != PatternWarningKind::ShortPattern)
        );
        let f = &pattern.failures[0];
        // On screen from frame 0, so for half a second at the end of frame 14. The hold that starts
        // at frame 20 starts neither of them again.
        assert_eq!(
            (f.onset.frame, f.start.frame, f.end.frame, f.area_pixels),
            (0, 14, 21, 180 * 360)
        );
        assert_eq!(rule.rests_on(f.lenient).count(), 0);
        assert!(!f.lenient.removed_together);
    }
}

#[test]
fn a_new_hold_keeps_native_exposure_at_the_lower_pair_threshold() {
    use seizurecheck_core::pattern::PatternWarningKind;
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    let mut rule = OFCOM_ANNEX_1;
    rule.pattern.as_mut().unwrap().changing_pairs = 32;
    // Grain in the middle breaks the native scans into runs shorter than 32 pairs.
    // The one-code change starts a new full-frame hold after those runs mature.
    let times: Vec<_> = (0..22).collect();
    let analysis = drawn_analysis_at(
        640,
        120,
        [1, 30],
        &times,
        |f, x, y| {
            if (310..330).contains(&x) {
                level((x / 10).is_multiple_of(2), grain(x, y))
            } else if (x / 10).is_multiple_of(2) {
                190 + u16::from(f >= 20 && x == 1 && y == 1)
            } else {
                100
            }
        },
        &[rule],
        Ending::Unstated,
    );
    let pattern = analysis.results[0].pattern.as_ref().unwrap();
    assert_eq!(pattern.failures.len(), 1);
    let f = &pattern.failures[0];
    assert_eq!(f.pairs, 32);
    // On screen from frame 0, so for half a second at the end of frame 14, before the hold that
    // starts at frame 20.
    assert_eq!(
        (f.onset.frame, f.start.frame, f.end.frame, f.area_pixels),
        (0, 14, 21, 640 * 120)
    );
    assert!(
        pattern
            .warnings
            .iter()
            .all(|w| w.kind != PatternWarningKind::ShortPattern),
        "{:?}",
        pattern.warnings
    );
}

#[test]
fn the_report_keeps_the_number_of_full_frame_pairs_above_255() {
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    let r = drawn_analysis_at(
        1536,
        96,
        [1, 2],
        &[0, 1],
        |_, x, y| level((x / 3).is_multiple_of(2), grain(x, y)),
        &[OFCOM_ANNEX_1],
        Ending::Unstated,
    );
    let findings = &r.results[0].pattern.as_ref().unwrap().failures;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].pairs, 256);
}

#[test]
fn a_textured_hold_reaches_half_a_second_at_each_frame_rate() {
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    for rate in seizurecheck_testgen::FRAME_RATES {
        let threshold = i64::try_from(rate.half_second).unwrap();
        let times: Vec<_> = (0..=threshold).collect();
        let unit = [rate.rate.denominator, rate.rate.numerator];
        let r = drawn_analysis_at(
            48,
            64,
            unit,
            &times,
            |_, x, y| level((x / 2).is_multiple_of(2), grain(x, y)),
            &[OFCOM_ANNEX_1],
            Ending::Unstated,
        );
        let failures = &r.results[0].pattern.as_ref().unwrap().failures;
        assert_eq!(failures.len(), 1, "{rate:?}");
        assert_eq!(failures[0].start.timestamp.pts, threshold - 1, "{rate:?}");
    }
}

#[test]
fn native_scan_chains_can_independently_exceed_the_stationary_limit_on_textured_stripes() {
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    let analysis = drawn_analysis_at(
        180,
        360,
        [1, 2],
        &[0, 1],
        |_, x, y| {
            if (x / 10).is_multiple_of(2) {
                190 + u16::from(grain(x, y))
            } else {
                100
            }
        },
        &[OFCOM_ANNEX_1],
        Ending::Unstated,
    );
    let rule = &analysis.results[0];
    let f = &rule.pattern.as_ref().unwrap().failures[0];
    assert!(
        rule.interpretations
            .iter()
            .any(|i| i.id == "held-textured-stripes")
    );
    assert_eq!(rule.rests_on(f.lenient).count(), 0);
    assert!(!f.lenient.removed_together);
}

#[test]
fn held_stripes_at_variable_frame_times_count_at_500_milliseconds() {
    use seizurecheck_core::frame::{TimeBase, Timestamp};
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    let times = [0, 100, 117, 299, 370, 410];
    for (end, fails) in [(499, false), (500, true)] {
        let analysis = drawn_analysis_at(
            120,
            360,
            [1, 1000],
            &times,
            |_, x, y| level((x / 10).is_multiple_of(2), grain(x, y)),
            &[OFCOM_ANNEX_1],
            Ending::At(Timestamp {
                pts: end,
                time_base: TimeBase::new(1, 1000).unwrap(),
            }),
        );
        let findings = &analysis.results[0].pattern.as_ref().unwrap().failures;
        assert_eq!(!findings.is_empty(), fails);
        if fails {
            assert_eq!(
                (
                    findings[0].start.timestamp.pts,
                    findings[0].onset.timestamp.pts
                ),
                (410, 0)
            );
        }
    }
}

#[test]
fn textured_stripes_that_step_and_repeat_keep_the_flowing_warning() {
    use seizurecheck_core::pattern::PatternWarningKind;
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    // One pixel every two frames is three quarters of the period per second.
    let times: Vec<_> = (0..78).collect();
    let analysis = drawn_analysis_at(
        180,
        360,
        [1, 30],
        &times,
        |f, x, y| {
            if ((x + 180 - f / 2) / 10).is_multiple_of(2) {
                100
            } else {
                190 + u16::from(y.is_multiple_of(2))
            }
        },
        &[OFCOM_ANNEX_1],
        Ending::Unstated,
    );
    let pattern = analysis.results[0].pattern.as_ref().unwrap();
    assert_eq!(pattern.failures, []);
    let flow = pattern
        .warnings
        .iter()
        .find(|w| w.kind == PatternWarningKind::FlowingPattern)
        .unwrap();
    assert_eq!((flow.start.frame, flow.end.frame), (14, 77));
}

#[test]
fn a_short_textured_pattern_needs_the_warning_pair_count() {
    use seizurecheck_core::pattern::PatternWarningKind;
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    for (changing, warns) in [(4, true), (6, false)] {
        let mut rule_set = OFCOM_ANNEX_1;
        let rule = rule_set.pattern.as_mut().unwrap();
        rule.stationary_pairs = 4;
        rule.changing_pairs = changing;
        let result = drawn_analysis_at(
            80,
            360,
            [1, 30],
            &[0, 1],
            |_, x, y| level((x / 10).is_multiple_of(2), grain(x, y)),
            &[rule_set],
            Ending::Unstated,
        );
        let pattern = result.results[0].pattern.as_ref().unwrap();
        assert_eq!(
            pattern
                .warnings
                .iter()
                .any(|w| w.kind == PatternWarningKind::ShortPattern),
            warns,
            "{changing}"
        );
    }
}

#[test]
fn a_stripe_straddling_the_bright_state_cutoff_uses_actual_samples_on_both_sides() {
    use seizurecheck_core::rule_set::{
        Comparison, CriticalDifference, MichelsonContrast, OFCOM_ANNEX_1,
    };
    let mut rule = OFCOM_ANNEX_1;
    rule.luminance_flash.critical_difference = CriticalDifference {
        least_change_cd_m2: 40,
        darker_state_below_cd_m2: Some(160),
        bright_state_contrast: Some(MichelsonContrast {
            numerator: 1,
            denominator: 17,
            comparison: Comparison::MoreThan,
        }),
    };
    // Code 232 is 161.39 cd/m². Code 246 exceeds code 220 by 41.18 cd/m²,
    // and code 221 by 39.71 cd/m². At 244 and 245 the bright-state contrasts
    // against 232 are 0.0571 and 0.0617, either side of 1/17.
    for (low, light, qualifies) in [
        (220, 246, true),
        (221, 246, false),
        (190, 244, false),
        (190, 245, true),
    ] {
        let result = drawn_analysis_at(
            180,
            360,
            [1, 2],
            &[0, 1],
            |_, x, y| {
                if (x / 10).is_multiple_of(2) {
                    light
                } else if grain(x, y) {
                    232
                } else {
                    low
                }
            },
            &[rule],
            Ending::Unstated,
        );
        assert_eq!(
            result.results[0]
                .interpretations
                .iter()
                .any(|i| i.id == "held-textured-stripes"),
            qualifies,
            "{low}, {light}"
        );
    }
}
