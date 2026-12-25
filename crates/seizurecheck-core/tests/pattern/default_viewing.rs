//! The ends of the band under the default viewing condition. Without a stated viewing condition
//! the fine end of the band is taken from 3 picture heights and the coarse end from 9, because
//! stripes look finer from further away. At 1920 x 1080 the fine end is then 3.06 pixels a pair
//! and the coarse end 413.8. The tests compare with a stated distance of 3.2 picture heights,
//! where the fine end is 3.26 pixels a pair and the coarse end 147.1, or 159.2 along a scan line.
//! Six pairs of 413.8 pixels do not fit the frame, so by default the number of pairs bounds
//! coarse stripes and the band does not. See
//! `docs/adr/0339-the-default-pattern-band-reaches-from-3-2-to-9-picture-heights.md` for the
//! coarse end and
//! `docs/adr/0431-the-default-pattern-band-reaches-from-3-to-9-picture-heights.md` for the fine
//! end.

use seizurecheck_core::analysis::Verdict;
use seizurecheck_core::pattern::PatternKind;
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::pattern::{Pattern, Shape};

use crate::support::{
    Layered, WITH_A_PATTERN_RULE, from_3_2_picture_heights, layer, upright_stripes,
};

/// The kinds of the pattern failures under each rule set with a pattern rule, in the order of
/// [`WITH_A_PATTERN_RULE`].
type Kinds = [Vec<PatternKind>; WITH_A_PATTERN_RULE.len()];

/// One stationary pattern failure.
const STATIONARY: &[PatternKind] = &[PatternKind::Stationary];

/// No pattern failure.
const NO_FAILURE: &[PatternKind] = &[];

/// What a test expects under each rule set, in the order of [`WITH_A_PATTERN_RULE`].
type Expected = [&'static [PatternKind]; WITH_A_PATTERN_RULE.len()];

/// Every rule set fails for a stationary pattern and for nothing else.
const ALL_STATIONARY: Expected = [STATIONARY; WITH_A_PATTERN_RULE.len()];

/// ITU-R, Ofcom and NHK/JBA fail a stationary pattern from six pairs of stripes, and ISO
/// 9241-391 from nine.
const ALL_BUT_ISO_STATIONARY: Expected = [STATIONARY, STATIONARY, NO_FAILURE, STATIONARY];

/// Every rule set passes, with a pattern result that holds no failure.
const ALL_PASS: Expected = [NO_FAILURE; WITH_A_PATTERN_RULE.len()];

/// A still `width` x `height` picture of `pattern` over the whole frame, 16 frames at `fps`
/// frames per second.
fn still(width: u32, height: u32, fps: u32, pattern: Pattern) -> Layered {
    Layered {
        width,
        height,
        fps: [fps, 1],
        ..Layered::hd(16, vec![layer(pattern, Shape::Full, None)])
    }
}

/// The kinds of the pattern failures on `video` under `viewing_condition`. Each rule set must
/// give a pattern result and no flash failure, and fail exactly when it has a pattern failure,
/// so an empty list is a pass of a pattern check that ran.
fn kinds(video: Layered, viewing_condition: ViewingCondition) -> Kinds {
    let analysis = video.analysis_under(viewing_condition, &WITH_A_PATTERN_RULE);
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
            .failures
            .iter()
            .map(|failure| failure.kind)
            .collect()
    })
}

/// The kinds of the pattern failures on still upright stripes of `period` pixels over a
/// 1920 x 1080 frame under `viewing_condition`.
fn kinds_under(viewing_condition: ViewingCondition, period: i64) -> Kinds {
    kinds(
        still(1920, 1080, 30, upright_stripes(period, 255, 0)),
        viewing_condition,
    )
}

#[test]
fn stripes_past_the_coarse_end_of_3_2_picture_heights_fail_without_a_stated_viewing_condition() {
    // 160 pixels a pair are 0.377 cycles per degree from 3.2 picture heights and 180 pixels
    // 0.335, both below the band's 0.41. From 9 picture heights they are 1.06 and 0.94. 160
    // pixels are 12 pairs across the frame and 180 pixels more than 10.
    for period in [160, 180] {
        assert_eq!(
            kinds_under(ViewingCondition::Default, period),
            ALL_STATIONARY,
            "{period} pixels by default"
        );
        assert_eq!(
            kinds_under(from_3_2_picture_heights(), period),
            ALL_PASS,
            "{period} pixels from 3.2 picture heights"
        );
    }
}

#[test]
fn by_default_the_pairs_bound_coarse_stripes() {
    // 320 pixels a pair are six pairs across 1920 pixels, 0.53 cycles per degree from 9 picture
    // heights: the six pairs of ITU-R, Ofcom and NHK/JBA, short of ISO's nine.
    assert_eq!(
        kinds_under(ViewingCondition::Default, 320),
        ALL_BUT_ISO_STATIONARY
    );
    // 350 pixels a pair are eleven stripes across the frame, the last one cut by its side. The
    // scan takes the sides of the frame as edges, counts six pairs and measures 349.1 pixels a
    // pair, twice the width over eleven stripes. From 7 picture heights the coarse end would be
    // 321.8 pixels a pair, 348.2 along a scan line, and these stripes would pass.
    assert_eq!(
        kinds_under(ViewingCondition::Default, 350),
        ALL_BUT_ISO_STATIONARY
    );
    // 384 pixels a pair are ten stripes and five pairs, inside the coarse end of 413.8 pixels
    // and too few.
    assert_eq!(kinds_under(ViewingCondition::Default, 384), ALL_PASS);
}

#[test]
fn iso_counts_coarse_stripes_from_nine_pairs_by_default() {
    // 214 pixels a pair are eighteen stripes across the frame, nine pairs, and 240 pixels
    // sixteen stripes, eight pairs.
    assert_eq!(kinds_under(ViewingCondition::Default, 214), ALL_STATIONARY);
    assert_eq!(
        kinds_under(ViewingCondition::Default, 240),
        ALL_BUT_ISO_STATIONARY
    );
}

#[test]
fn the_coarse_end_scales_with_the_frame() {
    // At 640 x 360 a pixel is three times as wide in degrees: the coarse end of 3.2 picture
    // heights is 49.0 pixels a pair and the default's 137.9. 80 pixels a pair are eight pairs.
    let small = || still(640, 360, 30, upright_stripes(80, 255, 0));
    assert_eq!(
        kinds(small(), ViewingCondition::Default),
        ALL_BUT_ISO_STATIONARY
    );
    assert_eq!(kinds(small(), from_3_2_picture_heights()), ALL_PASS);
    // A portrait frame of 1080 x 1920 is fitted to the display by its height, so a pixel is
    // 1080/1920 as wide in degrees: the coarse end of 3.2 picture heights is 261.5 pixels a
    // pair, 283.0 along a scan line, and the default's 735.6. Level stripes of 300 pixels a
    // pair are more than six pairs down the frame.
    let level = Pattern::Stripes {
        a: 0,
        b: 1,
        period: 300,
        duty: 150,
        light: 255,
        dark: 0,
        wave: None,
    };
    assert_eq!(
        kinds(still(1080, 1920, 30, level), ViewingCondition::Default),
        ALL_BUT_ISO_STATIONARY
    );
}

#[test]
fn the_default_coarse_end_holds_at_25_frames_per_second() {
    // The period and the pairs of a stationary pattern are measured in one frame, so the frame
    // rate cannot move them, and the tests above decide them. The 16 frames span 0.64 s at 25
    // frames per second, so the pattern is on screen long enough.
    let at_25 = |period| {
        kinds(
            still(1920, 1080, 25, upright_stripes(period, 255, 0)),
            ViewingCondition::Default,
        )
    };
    assert_eq!(at_25(180), ALL_STATIONARY);
    assert_eq!(at_25(320), ALL_BUT_ISO_STATIONARY);
    assert_eq!(at_25(384), ALL_PASS);
}

/// Bars of `widths` pixels along each row, light and dark in turn, repeated over the frame.
fn upright_bars(widths: &[i64]) -> Pattern {
    Pattern::Bars {
        a: 1,
        b: 0,
        widths: widths.to_vec(),
        light: 255,
        dark: 0,
    }
}

/// The kinds of the pattern failures on still upright bars of `widths` over a 1920 x 1080 frame
/// under `viewing_condition`.
fn bars_under(viewing_condition: ViewingCondition, widths: &[i64]) -> Kinds {
    kinds(
        still(1920, 1080, 30, upright_bars(widths)),
        viewing_condition,
    )
}

#[test]
fn stripes_finer_than_3_2_picture_heights_allow_fail_without_a_stated_viewing_condition() {
    // Pairs of 2 and 1 pixels six times, then of 2 and 2 once: a mean period of 22/7 pixels,
    // 3.14. From 3 picture heights that is 18.0 cycles per degree, inside the band, and from
    // 3.2 picture heights 19.2, past its fine end of 3.26 pixels a pair.
    let mean_of_22_over_7 = [2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 2];
    assert_eq!(
        bars_under(ViewingCondition::Default, &mean_of_22_over_7),
        ALL_STATIONARY,
        "a mean period of 22/7 pixels by default"
    );
    assert_eq!(
        bars_under(from_3_2_picture_heights(), &mean_of_22_over_7),
        ALL_PASS,
        "a mean period of 22/7 pixels from 3.2 picture heights"
    );
}

#[test]
fn the_default_fine_end_counts_a_chain_from_a_mean_period_of_3_pixels() {
    // The fine end from 3 picture heights is 783/256 pixels a pair, 3.06. A chain's mean period
    // is held in 1/16 pixel, rounded down, and counts when its upper end is inside the band, so
    // a mean of 3 pixels counts and one of 47/16 pixels, 2.94, does not. Stripes of 3 pixels a
    // pair are 18.8 cycles per degree from 3 picture heights, 1.9% past the band.
    assert_eq!(
        kinds_under(ViewingCondition::Default, 3),
        ALL_STATIONARY,
        "3 pixels by default"
    );
    let mean_of_47_over_16 = [
        2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1, 2, 1,
        1, 1,
    ];
    assert_eq!(
        bars_under(ViewingCondition::Default, &mean_of_47_over_16),
        ALL_PASS,
        "a mean period of 47/16 pixels by default"
    );
}

#[test]
fn stripes_of_one_line_count_up_to_728_lines_by_default() {
    // From 3 picture heights the fine end is 522/256 pixels a pair at 720 lines, 527/256 at 728
    // and 528/256 at 729. A chain of 2 pixels has its upper end at 528/256, which must lie above
    // the fine end.
    for (height, expected) in [
        (720, ALL_STATIONARY),
        (728, ALL_STATIONARY),
        (729, ALL_PASS),
    ] {
        let lines = Pattern::Stripes {
            a: 0,
            b: 1,
            period: 2,
            duty: 1,
            light: 255,
            dark: 0,
            wave: None,
        };
        assert_eq!(
            kinds(still(1280, height, 30, lines), ViewingCondition::Default),
            expected,
            "{height} lines"
        );
    }
}
