//! Coarse stripes on a screen stated by its diagonal. A diagonal gives the picture of the
//! video's own shape, the largest any screen of that diagonal shows, and the fine end of the
//! band is taken from it. The coarse end is taken from the video on a 16:9 screen of the same
//! diagonal turned the other way from the video, where its picture is smaller and its stripes
//! look finer. See
//! `docs/adr/0442-a-screen-stated-by-its-diagonal-takes-the-coarse-end-from-a-16-9-screen-turned-the-other-way.md`.
//!
//! A 1080 x 1920 video on a 27 inch screen seen from 70 cm is 336.2 by 597.7 mm in its own
//! shape, 39.24 pixels per degree, so the coarse end there is 95.7 pixels a pair, 103.6 along a
//! scan line. On a 27 inch 16:9 screen lying on its side the video is 189.1 by 336.2 mm, 69.77
//! pixels per degree, and the coarse end is 170.2 pixels a pair, 184.1 along a scan line. A
//! 1920 x 1080 video gets the same two figures, from a 16:9 screen standing upright. The band
//! does not depend on the frame rate, so the rates of the other tests are not repeated here.

use seizurecheck_core::analysis::Verdict;
use seizurecheck_core::viewing_condition::{Length, LengthUnit, Screen, ViewingCondition};
use seizurecheck_testgen::pattern::{Pattern, Shape};

use crate::support::{
    ALL_FAIL, ALL_PASS, Layered, Verdicts, WITH_A_PATTERN_RULE, layer, upright_stripes,
};

/// A screen with a diagonal of 27 inches seen from 70 cm.
fn twenty_seven_inches() -> ViewingCondition {
    ViewingCondition::stated(
        Screen::Diagonal(Length::new(685_800, LengthUnit::Inch)),
        Length::new(700_000, LengthUnit::Centimetre),
    )
    .expect("a screen")
}

/// The same video's own picture on that screen, stated by its width and height.
fn its_own_picture_stated() -> ViewingCondition {
    ViewingCondition::stated(
        Screen::Picture {
            width: Length::new(336_222, LengthUnit::Millimetre),
            height: Length::new(597_727, LengthUnit::Millimetre),
        },
        Length::new(700_000, LengthUnit::Centimetre),
    )
    .expect("a screen")
}

/// Level stripes of `period` pixels a pair, light at row 0.
fn level_stripes(period: i64) -> Pattern {
    Pattern::Stripes {
        a: 0,
        b: 1,
        period,
        duty: period / 2,
        light: 255,
        dark: 0,
        wave: None,
    }
}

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

/// The pattern verdicts of `video` under `viewing_condition`.
fn verdicts(video: Layered, viewing_condition: ViewingCondition) -> Verdicts {
    video.found_under(viewing_condition).verdicts
}

#[test]
fn a_vertical_video_on_a_diagonal_fails_coarse_stripes_that_a_16_9_screen_shows() {
    // 176 pixels a pair are 0.223 cycles per degree on the vertical picture of 27 inches, far
    // past its coarse end of 103.6 pixels along a scan line, and 0.396 on the 16:9 screen, just
    // below 0.41 but inside the 184.1 pixels a scan line counts there. 1920 rows hold ten pairs
    // and more. 192 pixels a pair are past 184.1 on either picture.
    for fps in [30, 25] {
        assert_eq!(
            verdicts(
                still(1080, 1920, fps, level_stripes(176)),
                twenty_seven_inches()
            ),
            ALL_FAIL,
            "176 pixels at {fps} frames per second"
        );
    }
    assert_eq!(
        verdicts(
            still(1080, 1920, 30, level_stripes(192)),
            twenty_seven_inches()
        ),
        ALL_PASS,
        "192 pixels"
    );
    // Stated by its width and height, the picture is the one picture there is.
    assert_eq!(
        verdicts(
            still(1080, 1920, 30, level_stripes(176)),
            its_own_picture_stated()
        ),
        ALL_PASS,
        "176 pixels on the stated picture"
    );
}

#[test]
fn a_landscape_video_on_a_diagonal_takes_its_coarse_end_from_a_screen_standing_upright() {
    // 160 pixels a pair are twelve pairs across 1920 pixels: 0.245 cycles per degree on the
    // picture of the video's shape and 0.436 on a 16:9 screen standing upright.
    assert_eq!(
        verdicts(
            still(1920, 1080, 30, upright_stripes(160, 255, 0)),
            twenty_seven_inches()
        ),
        ALL_FAIL
    );
}

#[test]
fn a_failure_on_a_diagonal_names_the_screen_its_coarse_end_assumes() {
    let ids = |viewing_condition| -> Vec<&'static str> {
        let analysis = still(1080, 1920, 30, level_stripes(176))
            .analysis_under(viewing_condition, &WITH_A_PATTERN_RULE);
        analysis
            .results
            .iter()
            .flat_map(|result| {
                assert_eq!(
                    result.verdict,
                    Verdict::Fail,
                    "{}",
                    result.rule_set.standard
                );
                result
                    .interpretations
                    .iter()
                    .map(|interpretation| interpretation.id)
            })
            .collect()
    };
    let diagonal = ids(twenty_seven_inches());
    assert_eq!(
        diagonal
            .iter()
            .filter(|id| **id == "pattern-coarse-end-on-a-16-9-screen")
            .count(),
        WITH_A_PATTERN_RULE.len(),
        "{diagonal:?}"
    );
    let shown_at = ids(ViewingCondition::shown_at(1080, 1920).expect("a size above 0"));
    assert!(
        !shown_at.contains(&"pattern-coarse-end-on-a-16-9-screen"),
        "{shown_at:?}"
    );
}
