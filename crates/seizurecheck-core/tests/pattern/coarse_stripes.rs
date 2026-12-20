//! Stripes wider than 510 pixels and periods longer than 4,096 pixels. The default band reaches
//! them in frames more than about 4,700 pixels wide, because its coarse end, from 9 picture
//! heights, grows with the frame. The frame map holds the distance from a pixel to each end of
//! its stripe and the mean period of its chain, and both must reach that far, or a still
//! grating reads as changing and its period comes out too short. See
//! `docs/adr/0434-the-frame-map-reaches-every-end-of-a-stripe-on-its-line.md`.

use seizurecheck_core::analysis::{Analysis, Verdict};
use seizurecheck_core::pattern::{PatternKind, PatternResult};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::pattern::Shape;

use crate::support::{Layered, WITH_A_PATTERN_RULE, layer, upright_stripes};

/// ITU-R, Ofcom and NHK/JBA fail a stationary pattern from six pairs of stripes, and ISO
/// 9241-391 from nine.
const ALL_BUT_ISO_STATIONARY: [&[PatternKind]; WITH_A_PATTERN_RULE.len()] = [
    &[PatternKind::Stationary],
    &[PatternKind::Stationary],
    &[],
    &[PatternKind::Stationary],
];

/// Still upright black and white stripes of `period` pixels a pair over a `width` x `height`
/// frame, 16 frames at 30 frames per second, with no viewing condition stated.
fn still_stripes(width: u32, height: u32, period: i64) -> Analysis {
    Layered {
        width,
        height,
        ..Layered::hd(
            16,
            vec![layer(upright_stripes(period, 255, 0), Shape::Full, None)],
        )
    }
    .analysis_under(ViewingCondition::Default, &WITH_A_PATTERN_RULE)
}

/// The pattern result of each rule set, which must give one, in the order of
/// [`WITH_A_PATTERN_RULE`].
fn patterns(analysis: &Analysis) -> [&PatternResult; WITH_A_PATTERN_RULE.len()] {
    core::array::from_fn(|index| {
        let result = &analysis.results[index];
        let pattern = result
            .pattern
            .as_ref()
            .expect("a rule set with a pattern rule gives a pattern result");
        assert_eq!(result.failures, [], "a still picture has no flash");
        assert_eq!(
            result.verdict == Verdict::Fail,
            !pattern.failures.is_empty(),
            "the verdict follows the pattern failures"
        );
        pattern
    })
}

/// The kinds of the pattern failures under each rule set.
fn kinds(analysis: &Analysis) -> [Vec<PatternKind>; WITH_A_PATTERN_RULE.len()] {
    patterns(analysis).map(|pattern| {
        pattern
            .failures
            .iter()
            .map(|failure| failure.kind)
            .collect()
    })
}

#[test]
fn still_stripes_wider_than_510_pixels_are_a_stationary_pattern() {
    // A frame of 7680 x 240 has the band of 7680 x 4320, with a fraction of its pixels: the band
    // follows the larger of the two scales to 1920 x 1080, here the width. It reaches 1,655
    // pixels a pair, four times its 413.8 at 1920 x 1080. Stripes of 700 and 720 pixels hold
    // pixels more than 255 samples from both ends of their stripe, which a distance of one byte
    // could not reach. Both gratings have eleven stripes across the frame, of which the side of
    // the frame cuts the last, and the scan takes the sides as edges, so six pairs.
    for period in [1_400, 1_440] {
        assert_eq!(
            kinds(&still_stripes(7_680, 240, period)),
            ALL_BUT_ISO_STATIONARY,
            "{period} pixels a pair"
        );
    }
}

#[test]
fn a_period_longer_than_4096_pixels_is_measured_in_full() {
    // At 30,000 x 64 the default band reaches 6,466 pixels a pair. Twelve stripes of 2,500
    // pixels are six pairs of 5,000 pixels, 80,000 sixteenths of a pixel.
    let analysis = still_stripes(30_000, 64, 5_000);
    assert_eq!(kinds(&analysis), ALL_BUT_ISO_STATIONARY);
    for (pattern, rule_set) in patterns(&analysis).into_iter().zip(WITH_A_PATTERN_RULE) {
        for failure in &pattern.failures {
            assert_eq!(
                [
                    failure.shortest_period.sixteenths_of_a_pixel,
                    failure.longest_period.sixteenths_of_a_pixel
                ],
                [80_000, 80_000],
                "{}",
                rule_set.standard
            );
        }
    }
}
