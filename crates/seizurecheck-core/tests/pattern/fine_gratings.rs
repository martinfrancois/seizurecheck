//! Fine gratings between the four scan directions.

use seizurecheck_core::analysis::Analysis;
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::pattern::PatternKind;
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::ColourEncoding;

use crate::support::{ALL_PASS, WITH_A_PATTERN_RULE, analyse_frames, colour_of, found};

fn grating(pitch: i64, (a, b): (i64, i64), phase: i64, full_frame: bool) -> Analysis {
    let format = FrameFormat {
        width: 640,
        height: 360,
        bit_depth: BitDepth::new(8).unwrap(),
        colour: colour_of(ColourEncoding::Srgb),
        field_order: FieldOrder::Progressive,
    };
    let period = pitch * 1024;
    let mut pixels = Vec::with_capacity(640 * 360 * 3);
    for y in 0..360 {
        for x in 0..640 {
            let across = (a * x + b * y + phase).rem_euclid(period) - period / 2;
            let inside = full_frame || ((160..480).contains(&x) && (72..288).contains(&y));
            let code = if inside && across.abs() <= period / 4 {
                255
            } else {
                0
            };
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
fn fine_gratings_at_both_reported_phases_fail() {
    let counts: Vec<usize> = [5811, 2013]
        .into_iter()
        .map(|phase| stationary_failures(&grating(3, (400, 943), phase, true)))
        .collect();
    assert_eq!(counts, [4, 4]);
}

#[test]
fn fine_gratings_at_nearby_pitches_and_both_diagonal_slopes_fail() {
    // Normals for stripe angles of 20, 23, 26 and 45 degrees.
    for (a, b) in [(350, 962), (400, 943), (449, 920), (724, 724)] {
        for direction in [(a, b), (-a, b), (b, a), (b, -a)] {
            for pitch in [3, 4] {
                for phase in [5811, 2013] {
                    assert_eq!(
                        stationary_failures(&grating(pitch, direction, phase, true)),
                        4,
                        "pitch {pitch}, direction {direction:?}, phase {phase}"
                    );
                }
            }
        }
    }
}

#[test]
fn fine_gratings_below_the_stationary_area_limit_pass() {
    for direction in [(400, 943), (-400, 943), (943, 400), (943, -400)] {
        for phase in [5811, 2013] {
            assert_eq!(
                found(&grating(3, direction, phase, false)).verdicts,
                ALL_PASS
            );
        }
    }
}
