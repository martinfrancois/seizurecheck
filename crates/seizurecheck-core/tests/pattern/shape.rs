//! Frames of another shape than 16:9. The default viewing condition fits the video to a
//! 1920 x 1080 display and puts the viewers 3 to 9 heights of that display away, so a 4:3
//! picture 1080 rows high has the band of 1920 x 1080, and a portrait picture 1920 rows high is
//! seen at 1920/1080 times as many pixels per degree, 100.5 from 3 heights. Its tiles are 28
//! pixels, 16 scaled with the frame. The area limits are shares of the video's own frame.

use seizurecheck_core::analysis::Verdict::{Fail, Pass};
use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
use seizurecheck_testgen::pattern::{Pattern, Shape};

use crate::support::{ALL_FAIL, ALL_PASS, Layered, Verdicts, layer, rect, upright_stripes};

/// The pattern verdicts on a still `width` x `height` picture of `pattern` on `shape`, 16
/// frames at 30 frames per second.
fn verdicts(width: u32, height: u32, pattern: Pattern, shape: Shape) -> Verdicts {
    Layered {
        width,
        height,
        ..Layered::hd(16, vec![layer(pattern, shape, None)])
    }
    .found()
    .verdicts
}

/// Level stripes with a period of 20 pixels, light at row 0.
fn level_stripes() -> Pattern {
    Pattern::Stripes {
        a: 0,
        b: 1,
        period: 20,
        duty: 10,
        light: 255,
        dark: 0,
        wave: None,
    }
}

/// Three identical frames at 4 Hz keep the stripes on screen for at least
/// half a second. The frame rate does not move the band of stripe periods.
fn still(width: u32, height: u32, pattern: Pattern) -> Layered {
    Layered {
        width,
        height,
        fps: [4, 1],
        ..Layered::hd(3, vec![layer(pattern, Shape::Full, None)])
    }
}

#[test]
fn square_scope_and_four_by_five_frames_use_the_side_that_fills_the_display() {
    // At the nearest default distance, 3 picture heights, the square and
    // scope pictures have 56.6 pixels per degree. The 4:5 picture has 70.7.
    // The fine end of the band at 18.5 cycles per degree falls at 3.06 and
    // 3.82 pixels a pair.
    for (width, height, too_fine, in_band) in
        [(1080, 1080, 2, 3), (1920, 804, 2, 3), (1080, 1350, 3, 4)]
    {
        let stripes = |period| {
            still(width, height, upright_stripes(period, 255, 0))
                .found()
                .verdicts
        };
        assert_eq!(stripes(too_fine), ALL_PASS, "{width} by {height}");
        assert_eq!(stripes(in_band), ALL_FAIL, "{width} by {height}");
    }
}

#[test]
fn a_portrait_phone_brings_five_pixel_pairs_into_the_band() {
    // The width fills 70 mm. From 300 mm away, 80.8 pixels span one degree.
    // Pairs of 4 and 5 pixels give 20.2 and 16.2 cycles per degree. The
    // same 5 pixels give 20.1 on the default display and pass there.
    let phone = ViewingCondition::stated(Screen::millimetres(70, 150), Length::millimetres(300))
        .expect("a phone held upright");
    let stripes = |period| {
        still(1080, 1920, upright_stripes(period, 255, 0))
            .found_under(phone)
            .verdicts
    };
    assert_eq!(stripes(4), ALL_PASS);
    assert_eq!(stripes(5), ALL_FAIL);
}

#[test]
fn level_stripes_fill_a_narrow_strip_but_one_row_has_no_neighbour() {
    for (width, height) in [(100, 1080), (16, 577)] {
        assert_eq!(
            still(width, height, level_stripes()).found().verdicts,
            ALL_FAIL,
            "{width} by {height}"
        );
    }
    // A single row has no second line to confirm its stripes (ADR 0096).
    assert_eq!(
        still(1920, 1, upright_stripes(20, 255, 0)).found().verdicts,
        ALL_PASS
    );
}

#[test]
fn tiny_frames_count_only_the_pairs_they_hold() {
    let stripes = |width, height, period| {
        still(width, height, upright_stripes(period, 255, 0))
            .found()
            .verdicts
    };
    assert_eq!(stripes(4, 4, 2), ALL_PASS);
    assert_eq!(stripes(5, 5, 2), ALL_PASS);
    // At 15 by 7 both periods are in the band. Five pairs pass. Seven
    // complete pairs exceed the stationary limit of five but not ISO's eight.
    assert_eq!(stripes(15, 7, 3), ALL_PASS);
    assert_eq!(stripes(15, 7, 2), [Fail, Fail, Pass, Fail]);
}

#[test]
fn a_4_3_frame_has_the_band_of_1920_x_1080() {
    // A period of 2 pixels is 28.3 cycles per degree and of 3 pixels 18.8, as at 1920 x 1080. The
    // band counts 3 pixels a pair, as it does at 1920 x 1080, because it widens its fine end for
    // the rounding of the period.
    assert_eq!(
        verdicts(1440, 1080, upright_stripes(2, 255, 0), Shape::Full),
        ALL_PASS
    );
    assert_eq!(
        verdicts(1440, 1080, upright_stripes(3, 255, 0), Shape::Full),
        ALL_FAIL
    );
}

#[test]
fn the_area_limit_is_a_share_of_a_4_3_frame() {
    // 768 x 810 is exactly 40% of 1440 x 1080, and 769 x 810 is 40.05%.
    assert_eq!(
        verdicts(
            1440,
            1080,
            upright_stripes(20, 255, 0),
            rect(100, 100, 768, 810)
        ),
        ALL_PASS
    );
    assert_eq!(
        verdicts(
            1440,
            1080,
            upright_stripes(20, 255, 0),
            rect(100, 100, 769, 810)
        ),
        ALL_FAIL
    );
}

#[test]
fn a_portrait_frame_is_seen_at_more_pixels_per_degree() {
    // A period of 5 pixels is 20.1 cycles per degree, outside the band, though it counts at
    // 1920 x 1080. A period of 6 pixels is 16.8 cycles per degree.
    assert_eq!(
        verdicts(1080, 1920, upright_stripes(5, 255, 0), Shape::Full),
        ALL_PASS
    );
    assert_eq!(
        verdicts(1080, 1920, upright_stripes(6, 255, 0), Shape::Full),
        ALL_FAIL
    );
}

#[test]
fn the_area_limit_is_a_share_of_a_portrait_frame() {
    // 810 x 1,024 is exactly 40% of 1080 x 1920, and 810 x 1,025 is 40.04%.
    assert_eq!(
        verdicts(1080, 1920, level_stripes(), rect(100, 100, 810, 1024)),
        ALL_PASS
    );
    assert_eq!(
        verdicts(1080, 1920, level_stripes(), rect(100, 100, 810, 1025)),
        ALL_FAIL
    );
}

#[test]
fn sparse_slanted_stripes_keep_their_gaps() {
    let stripes = Pattern::Stripes {
        a: 2,
        b: 1,
        period: 20,
        duty: 5,
        light: 255,
        dark: 0,
        wave: None,
    };
    assert_eq!(verdicts(640, 360, stripes, Shape::Full), ALL_FAIL);
}

#[test]
fn a_patch_of_turned_dots_under_the_stationary_area_limit_passes() {
    let dots = Pattern::Dots {
        a: 1002,
        b: 213,
        pitch_u: 20480,
        pitch_v: 20480,
        diam: 10240,
        light: 255,
        dark: 0,
        square: false,
        hex: false,
    };
    assert_eq!(verdicts(640, 360, dots, rect(160, 72, 320, 216)), ALL_PASS);
}
