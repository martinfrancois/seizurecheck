//! Patterns under a stated range of viewing distances. The fine end of the band is taken from the
//! nearest distance and the coarse end from the farthest, so stripes that are in the band only
//! from a distance between the two count. See
//! `docs/adr/0590-a-range-of-distances-checks-patterns-over-the-range-and-flashes-from-its-ends.md`.
//!
//! On a picture 480 by 270 mm a 1920 x 1080 video has 4 pixels per millimetre. From 100 mm the
//! coarse end is 17.03 pixels a pair, 18.42 along a scan line, and from 6 m the fine end is 22.64.
//! Stripes of 20 pixels a pair lie between the two: too coarse for the nearest viewer, too fine
//! for the farthest, and 3.49 cycles per degree from 1 m. The band does not depend on the frame
//! rate, so the rates of the other tests are not repeated here.

use seizurecheck_core::analysis::{Analysis, Verdict};
use seizurecheck_core::viewing_condition::{Distance, Length, Screen, ViewingCondition};
use seizurecheck_testgen::pattern::Shape;

use crate::support::{
    ALL_FAIL, ALL_PASS, Layered, Verdicts, WITH_A_PATTERN_RULE, layer, upright_stripes,
};

/// The interpretation a result under a range of distances lists.
const OVER_A_RANGE: &str = "pattern-band-over-a-range-of-distances";

/// The analysis of still stripes of 20 pixels a pair on a picture 480 by 270 mm seen from
/// `distance`.
fn stripes_from(distance: impl Into<Distance>) -> Analysis {
    Layered::hd(
        16,
        vec![layer(upright_stripes(20, 255, 0), Shape::Full, None)],
    )
    .analysis_under(
        ViewingCondition::stated(Screen::millimetres(480, 270), distance).expect("a screen"),
        &WITH_A_PATTERN_RULE,
    )
}

fn verdicts(analysis: &Analysis) -> Verdicts {
    core::array::from_fn(|index| analysis.results[index].verdict)
}

#[test]
fn a_range_finds_a_pattern_that_its_two_ends_miss() {
    let (nearest, farthest) = (Length::millimetres(100), Length::millimetres(6_000));
    for end in [nearest, farthest] {
        let at_the_end = stripes_from(end);
        assert_eq!(verdicts(&at_the_end), ALL_PASS, "{end:?}");
    }
    assert_eq!(
        verdicts(&stripes_from(Length::millimetres(1_000))),
        ALL_FAIL
    );

    let over_the_range = stripes_from(Distance::Range { nearest, farthest });
    assert_eq!(verdicts(&over_the_range), ALL_FAIL);
}

#[test]
fn a_verdict_under_a_range_of_distances_names_the_reading_of_the_band() {
    let lists = |distance: Distance| {
        stripes_from(distance).results.iter().all(|result| {
            assert_eq!(
                result.verdict,
                Verdict::Fail,
                "{}",
                result.rule_set.standard
            );
            result
                .interpretations
                .iter()
                .any(|interpretation| interpretation.id == OVER_A_RANGE)
        })
    };
    let one = Length::millimetres(1_000);
    assert!(lists(Distance::Range {
        nearest: one,
        farthest: Length::millimetres(1_500),
    }));
    assert!(!lists(one.into()));
}
