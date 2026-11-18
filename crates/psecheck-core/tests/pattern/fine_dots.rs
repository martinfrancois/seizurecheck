//! Fine dot rows at the two subpixel phases of issue 246.

use psecheck_core::analysis::Analysis;
use psecheck_core::frame::{BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp};
use psecheck_core::pattern::PatternKind;
use psecheck_core::viewing_condition::ViewingCondition;
use psecheck_testgen::ColourEncoding;

use crate::support::{ALL_PASS, WITH_A_PATTERN_RULE, analyse_frames, colour_of, found};

fn dots(
    pitch: i64,
    (a, b): (i64, i64),
    (phase_u, phase_v): (i64, i64),
    dark_dots: bool,
    full_frame: bool,
) -> Analysis {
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
            let inside = full_frame || ((160..480).contains(&x) && (72..288).contains(&y));
            let dot = inside && u * u + v * v <= (period / 4).pow(2);
            let code = if dot == dark_dots { 0 } else { 255 };
            pixels.extend_from_slice(&[code; 3]);
        }
    }
    let frames = (0..2).map(|pts| {
        Frame::new(
            format,
            Timestamp {
                pts,
                time_base: TimeBase::new(1, 2).unwrap(),
            },
            Pixels::PackedRgb(pixels.clone()),
        )
        .unwrap()
    });
    analyse_frames(ViewingCondition::Default, frames, &WITH_A_PATTERN_RULE)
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
        .map(|phase| stationary_failures(&dots(3, (943, -400), phase, false, true)))
        .collect();
    assert_eq!(counts, [4, 4]);
}

#[test]
fn fine_dot_rows_keep_their_failures_at_nearby_pitches_and_opposite_polarity() {
    for pitch in [3, 4, 5] {
        for phase in [(371, 5811), (6598, 2013)] {
            for dark_dots in [false, true] {
                assert_eq!(
                    stationary_failures(&dots(pitch, (943, -400), phase, dark_dots, true)),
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
                found(&dots(3, (943, -400), phase, dark_dots, false)).verdicts,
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
                stationary_failures(&dots(3, direction, phase, false, true)),
                4,
                "direction {direction:?}, phase {phase:?}",
            );
        }
    }
}
