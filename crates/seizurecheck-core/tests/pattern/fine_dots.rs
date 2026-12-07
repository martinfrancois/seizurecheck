//! Fine dot rows at the two subpixel phases of issue 246.

use seizurecheck_core::analysis::Analysis;
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::pattern::PatternKind;
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::ColourEncoding;

use crate::support::{ALL_PASS, WITH_A_PATTERN_RULE, analyse_frames, colour_of, found};

const FULL: (i64, i64, i64, i64) = (0, 0, 640, 360);
const SMALL: (i64, i64, i64, i64) = (160, 72, 480, 288);

fn dot_frames(
    pitch: i64,
    (a, b): (i64, i64),
    (phase_u, phase_v): (i64, i64),
    dark_dots: bool,
    bounds: (i64, i64, i64, i64),
) -> impl Iterator<Item = Frame> {
    let format = FrameFormat {
        width: 640,
        height: 360,
        bit_depth: BitDepth::new(8).unwrap(),
        colour: colour_of(ColourEncoding::Srgb),
        field_order: FieldOrder::Progressive,
    };
    let period = pitch * 1024;
    // The basis and phase use the issue's units of 1/1024 pixel.
    let mut pixels = Vec::with_capacity(640 * 360 * 3);
    for y in 0..360 {
        for x in 0..640 {
            let u = (a * x + b * y + phase_u).rem_euclid(period) - period / 2;
            let v = (-b * x + a * y + phase_v).rem_euclid(period) - period / 2;
            let inside = (bounds.0..bounds.2).contains(&x) && (bounds.1..bounds.3).contains(&y);
            let dot = inside && u * u + v * v <= (period / 4).pow(2);
            let code = if dot == dark_dots { 0 } else { 255 };
            pixels.extend_from_slice(&[code; 3]);
        }
    }
    (0..3).map(move |pts| {
        Frame::new(
            format,
            Timestamp {
                pts,
                time_base: TimeBase::new(1, 2).unwrap(),
            },
            Pixels::PackedRgb(pixels.clone()),
        )
        .unwrap()
    })
}

fn dots(
    pitch: i64,
    direction: (i64, i64),
    phase: (i64, i64),
    dark_dots: bool,
    bounds: (i64, i64, i64, i64),
) -> Analysis {
    analyse_frames(
        ViewingCondition::Default,
        dot_frames(pitch, direction, phase, dark_dots, bounds).take(2),
        &WITH_A_PATTERN_RULE,
    )
}

fn stationary_failures(analysis: &Analysis) -> usize {
    analysis
        .results
        .iter()
        .filter(|result| {
            result
                .pattern
                .as_ref()
                .unwrap()
                .failures
                .iter()
                .any(|failure| failure.kind == PatternKind::Stationary)
        })
        .count()
}

#[test]
fn fine_dot_rows_at_both_reported_phases_fail() {
    let counts: Vec<usize> = [(371, 5811), (6598, 2013)]
        .into_iter()
        .map(|phase| stationary_failures(&dots(3, (943, -400), phase, false, FULL)))
        .collect();
    assert_eq!(counts, [4, 4]);
}

#[test]
fn fine_dot_rows_keep_their_failures_at_nearby_pitches_and_opposite_polarity() {
    for pitch in [3, 4, 5] {
        for phase in [(371, 5811), (6598, 2013)] {
            for dark_dots in [false, true] {
                assert_eq!(
                    stationary_failures(&dots(pitch, (943, -400), phase, dark_dots, FULL)),
                    4,
                    "pitch {pitch}, phase {phase:?}, dark dots {dark_dots}",
                );
            }
        }
    }
}

#[test]
fn fine_dot_rows_below_the_stationary_area_limit_pass() {
    for phase in [(371, 5811), (6598, 2013)] {
        for dark_dots in [false, true] {
            assert_eq!(
                found(&dots(3, (943, -400), phase, dark_dots, SMALL)).verdicts,
                ALL_PASS
            );
        }
    }
}

#[test]
fn fine_dot_rows_retain_detection_at_other_angles() {
    // -36, -8, 8 and 29 degrees, rounded in units of 1/1024 pixel.
    for direction in [(828, -602), (1014, -143), (1014, 143), (896, 496)] {
        for phase in [(371, 5811), (6598, 2013)] {
            assert_eq!(
                stationary_failures(&dots(3, direction, phase, false, FULL)),
                4,
                "direction {direction:?}, phase {phase:?}",
            );
        }
    }
}

#[test]
fn a_stationary_turned_dot_patch_over_the_limit_fails() {
    use crate::support::analyse_frames_on_threads;
    use core::num::NonZeroUsize;
    for dark_dots in [false, true] {
        let analyse = |threads| {
            analyse_frames_on_threads(
                ViewingCondition::Default,
                dot_frames(20, (1002, 213), (0, 0), dark_dots, (64, 36, 576, 324)),
                &WITH_A_PATTERN_RULE,
                NonZeroUsize::new(threads).unwrap(),
            )
        };
        let expected = analyse(1);
        for (r, pixels) in expected
            .results
            .iter()
            .zip([95_931, 95_931, 95_602, 95_931])
        {
            let failures = &r.pattern.as_ref().unwrap().failures;
            assert_eq!(failures.len(), 1);
            let f = &failures[0];
            assert_eq!(
                (f.kind, f.onset.frame, f.start.frame, f.end.frame),
                (PatternKind::Stationary, 0, 0, 2)
            );
            assert_eq!((f.area_pixels, f.region_pixels), (pixels, 230_400));
        }
        for threads in [2, 3, 16] {
            assert_eq!(analyse(threads), expected);
        }
    }
}

fn disk(x: u32, y: u32, cosine: i64, sine: i64, period: i64, phase: i64) -> bool {
    let (x, y) = (i64::from(x), i64::from(y));
    let u = (cosine * x + sine * y + phase).rem_euclid(period) - period / 2;
    let v = (cosine * y - sine * x + phase).rem_euclid(period) - period / 2;
    u * u + v * v <= (period / 4).pow(2)
}

#[test]
fn partial_rows_use_complete_cells_and_the_original_area_and_time() {
    use crate::support::{Ending, drawn_analysis_at};
    use seizurecheck_core::frame::Timestamp;
    use seizurecheck_core::rule_set::ITU_R_BT1702_3;
    for (end, pairs, expected) in [(499, 6, false), (500, 6, true), (500, 40, false)] {
        let mut set = ITU_R_BT1702_3;
        set.pattern.as_mut().unwrap().stationary_pairs = pairs;
        let result = drawn_analysis_at(
            640,
            360,
            [1, 1000],
            &[0, 17],
            |_, x, y| {
                let in_panel = (64..576).contains(&x) && (36..324).contains(&y);
                255 * u16::from(in_panel && disk(x, y, 1002, 213, 20480, 0))
            },
            &[set],
            Ending::At(Timestamp {
                pts: end,
                time_base: TimeBase::new(1, 1000).unwrap(),
            }),
        );
        let result = &result.results[0];
        let failures = &result.pattern.as_ref().unwrap().failures;
        assert_eq!(!failures.is_empty(), expected);
        if expected {
            let f = &failures[0];
            assert_eq!(
                (f.kind, f.onset.frame, f.start.frame),
                (PatternKind::Stationary, 0, 1)
            );
            assert_eq!(f.region_pixels, 230_400);
            assert!(f.area_pixels > 92_160 && f.area_pixels <= 110_896);
            assert!(
                result
                    .rests_on(f.lenient)
                    .any(|i| i.id == "held-dot-rectangle")
            );
        }
    }
}

#[test]
fn a_shifted_lattice_with_an_independently_rounded_basis_still_fails() {
    use crate::support::{Ending, drawn_analysis_at};
    // Sine and cosine of 12 degrees rounded to millionths. Translate the panel with its contents.
    for (dx, dy) in [(0, 0), (1, 0), (7, 7)] {
        let result = drawn_analysis_at(
            640,
            360,
            [1, 2],
            &[0, 1],
            |_, x, y| {
                let inside = (64 + dx..576 + dx).contains(&x) && (36 + dy..324 + dy).contains(&y);
                255 * u16::from(
                    inside && disk(x - dx, y - dy, 978_148, 207_912, 20_000_000, 370_000),
                )
            },
            &WITH_A_PATTERN_RULE,
            Ending::Unstated,
        );
        assert_eq!(stationary_failures(&result), 4);
    }
}

#[test]
fn a_gap_between_two_phases_supplies_no_stationary_area_across_the_gap() {
    use crate::support::{Ending, drawn_analysis_at};
    for (pitch, gap, mark) in [(16, 8, false), (16, 8, true), (5, 20, false)] {
        let result = drawn_analysis_at(
            640,
            360,
            [1, 2],
            &[0, 1],
            |_, x, y| {
                let inside = (65..577).contains(&x) && (36..324).contains(&y);
                let gutter = (260 - gap / 2..260 + gap / 2).contains(&x);
                let phase = if x < 260 {
                    0
                } else if pitch == 5 {
                    2560
                } else {
                    512
                };
                let ink = inside && !gutter && disk(x, y, 1002, 213, 1024 * pitch, phase);
                255 * u16::from(ink || (mark && x == 260 && y == 42))
            },
            &WITH_A_PATTERN_RULE,
            Ending::Unstated,
        );
        assert_eq!(found(&result).verdicts, ALL_PASS);
    }
}

#[test]
fn partial_rows_count_native_overlap_once_at_each_pair_threshold() {
    use crate::support::{Ending, analyse_frames_ending, drawn_frames, from_3_2_picture_heights};
    use seizurecheck_core::pattern::PatternWarningKind;
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;

    // The two masks overlap on 75,578 pixels at the short warning's nine-pair
    // threshold and on 75,586 at the stationary limit's six-pair threshold. The areas are
    // those of the band from 3.2 picture heights. With the default's coarse end they come out
    // a few hundred pixels different.
    for (end, limit) in [(499, 45), (500, 45), (500, 1)] {
        let mut set = OFCOM_ANNEX_1;
        let rule = set.pattern.as_mut().unwrap();
        rule.stationary_area.numerator = limit;
        rule.stationary_area.denominator = 100;
        rule.changing_pairs = 9;
        let analysis = analyse_frames_ending(
            from_3_2_picture_heights(),
            drawn_frames(640, 360, [1, 1000], &[0, 17], |_, x, y| {
                255 * u16::from(
                    (64..576).contains(&x)
                        && (36..324).contains(&y)
                        && disk(x, y, 1023, 54, 20480, 0),
                )
            }),
            &[set],
            Ending::At(Timestamp {
                pts: end,
                time_base: TimeBase::new(1, 1000).unwrap(),
            }),
        );
        let r = &analysis.results[0];
        let pattern = r.pattern.as_ref().unwrap();
        if limit == 1 {
            assert!(
                r.interpretations
                    .iter()
                    .any(|i| i.id == "held-dot-rectangle")
            );
            assert_eq!(pattern.failures.len(), 1);
            let f = &pattern.failures[0];
            assert_eq!(f.area_pixels, 96_079);
            assert!(!r.rests_on(f.lenient).any(|i| i.id == "held-dot-rectangle"));
            assert_eq!(pattern.warnings, []);
        } else {
            assert_eq!(pattern.failures, []);
            assert_eq!(pattern.warnings.len(), 1);
            let warning = &pattern.warnings[0];
            let expected = if end == 499 {
                (PatternWarningKind::ShortPattern, 119_877, 0, 1)
            } else {
                (PatternWarningKind::PatternsAddUp, 119_897, 1, 1)
            };
            assert_eq!(
                (
                    warning.kind,
                    warning.area_pixels,
                    warning.start.frame,
                    warning.end.frame
                ),
                expected
            );
        }
    }
}

#[test]
fn native_motion_at_the_panel_edge_leaves_disjoint_stationary_rows() {
    use crate::support::{Ending, analyse_frames_ending, drawn_frames, from_3_2_picture_heights};
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    // The area is that of the band from 3.2 picture heights. With the default's coarse end it
    // comes out 128 pixels smaller.
    for (edge, expected) in [(80, Some(93_658)), (112, None)] {
        let times = [0, 25, 50, 75, 100, 125, 150, 175, 200, 201];
        let a = analyse_frames_ending(
            from_3_2_picture_heights(),
            drawn_frames(640, 360, [1, 1000], &times, |f, x, y| {
                let inside = (64..576).contains(&x) && (36..324).contains(&y);
                let ink = if x < edge && f < 8 {
                    (x / 4 + f).is_multiple_of(2)
                } else {
                    disk(x, y, 1023, 54, 20480, 0)
                };
                255 * u16::from(inside && ink)
            }),
            &[OFCOM_ANNEX_1],
            Ending::At(Timestamp {
                pts: 700,
                time_base: TimeBase::new(1, 1000).unwrap(),
            }),
        );
        let r = &a.results[0];
        let failures = &r.pattern.as_ref().unwrap().failures;
        assert_eq!(
            r.interpretations
                .iter()
                .any(|i| i.id == "held-dot-rectangle"),
            expected.is_some()
        );
        match expected {
            Some(area) => {
                assert_eq!(failures.len(), 1);
                let f = &failures[0];
                assert_eq!(
                    (f.kind, f.area_pixels, f.onset.frame, f.start.frame),
                    (PatternKind::Stationary, area, 8, 9)
                );
            }
            None => assert_eq!(failures.as_slice(), []),
        }
    }
}

#[test]
fn two_failing_dot_components_contribute_their_bounds_and_the_larger_area() {
    use crate::support::{Ending, drawn_analysis_at};
    use seizurecheck_core::rule_set::OFCOM_ANNEX_1;
    // The retained left and right components measure 29,443 and 31,999 pixels.
    for (percent, left) in [(12, 99), (13, 347)] {
        let mut set = OFCOM_ANNEX_1;
        let rule = set.pattern.as_mut().unwrap();
        rule.stationary_area.numerator = percent;
        rule.stationary_area.denominator = 100;
        let result = drawn_analysis_at(
            640,
            360,
            [1, 1000],
            &[0, 25, 50, 75, 100, 125, 150, 175, 200, 201],
            |frame, x, y| {
                let inside = (64..576).contains(&x) && (36..324).contains(&y);
                let ink = if (290..335).contains(&x) && frame < 8 {
                    (x / 4 + frame).is_multiple_of(2)
                } else {
                    disk(x, y, 1021, 80, 20480, 0)
                };
                255 * u16::from(inside && ink)
            },
            &[set],
            Ending::At(Timestamp {
                pts: 700,
                time_base: TimeBase::new(1, 1000).unwrap(),
            }),
        );
        let r = &result.results[0];
        let failures = &r.pattern.as_ref().unwrap().failures;
        assert_eq!(failures.len(), 1);
        let f = &failures[0];
        assert!(r.rests_on(f.lenient).any(|i| i.id == "held-dot-rectangle"));
        assert_eq!(f.area_pixels, 31_999);
        assert_eq!(
            (f.bounds.left, f.bounds.top, f.bounds.right, f.bounds.bottom),
            (left, 71, 541, 289)
        );
    }
}
