//! Frames of another shape than 16:9. The default viewing condition fits the video to a
//! 1920 x 1080 display and puts the viewers 3 to 9 heights of that display away, so a 4:3
//! picture 1080 rows high has the band of 1920 x 1080, and a portrait picture 1920 rows high is
//! seen at 1920/1080 times as many pixels per degree, 100.5 from 3 heights. Its tiles are 28
//! pixels, 16 scaled with the frame. The area limits are shares of the video's own frame.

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
