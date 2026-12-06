//! Each warning of the pattern check, and its counterpart that raises none. A warning never
//! changes a verdict, so every video here passes but the lines at 45 degrees, which show that
//! the checkerboard test drops checkerboards and not stripes. The table "Failures and warnings"
//! of `docs/architecture/pattern-model.md` says when each is raised.

use seizurecheck_core::pattern::PatternWarningKind::{
    self, FlowingPattern, PatternsAddUp, ShortPattern, UncountedPattern,
};
use seizurecheck_testgen::pattern::{Motion, Pattern, Shape};

use crate::support::{
    ALL_FAIL, ALL_PASS, Found, Layered, Warnings, drawn, layer, rect, upright_stripes,
};

/// A pass of every rule set with `warnings`, in the order ITU-R, Ofcom, ISO, NHK/JBA.
fn passes_with(warnings: Warnings) -> Found {
    Found {
        verdicts: ALL_PASS,
        warnings,
    }
}

/// The same warning under every rule set.
fn everywhere(kind: PatternWarningKind) -> Warnings {
    core::array::from_fn(|_| vec![kind])
}

fn none() -> Warnings {
    Default::default()
}

#[test]
fn two_changing_patterns_that_add_up_to_more_than_25_percent() {
    // Two patterns of 294 x 1,080, 15.3% each and 30.6% together, 406 pixels apart, that reverse
    // their contrast once a second: each is under the changing limit of 25%, both are over it.
    let reversing = |x| {
        layer(
            upright_stripes(20, 255, 0),
            rect(x, 0, 294, 1080),
            Some(Motion::Reverse { every: 15 }),
        )
    };
    let found = Layered::hd(45, vec![reversing(100), reversing(800)]).found();
    assert_eq!(found, passes_with(everywhere(PatternsAddUp)));
}

/// A checkerboard of squares of 20 pixels over 588 x 1,080 pixels, 30.6% of the frame, shown
/// for the first `shown` of 16 frames.
fn checkerboard(shown: i64) -> Found {
    let squares = Pattern::Checker {
        a: 1,
        b: 0,
        size: 20,
        light: 255,
        dark: 0,
    };
    Layered::hd(
        16,
        vec![layer(
            squares,
            rect(100, 0, 588, 1080),
            Some(Motion::Flash {
                on: shown,
                off: 1_000,
            }),
        )],
    )
    .found()
}

#[test]
fn a_checkerboard_over_25_percent_is_an_uncounted_pattern() {
    assert_eq!(checkerboard(16), passes_with(everywhere(UncountedPattern)));
}

#[test]
fn a_checkerboard_shown_for_less_than_half_a_second_is_no_uncounted_pattern() {
    // 14 frames at 30 frames per second last 0.467 s.
    assert_eq!(checkerboard(14), passes_with(none()));
}

/// The frames on which a checkerboard of squares of 2 pixels has its period along a diagonal,
/// 2.83 pixels, in the band under the default viewing condition. At 1920 x 1080 the band ends at
/// about 3.26 pixels.
const FRAMES_WITH_A_DIAGONAL_IN_THE_BAND: [(u32, u32); 6] = [
    (64, 36),
    (128, 72),
    (256, 144),
    (640, 360),
    (1_280, 720),
    (1_600, 900),
];

#[test]
fn a_checkerboard_of_squares_of_2_pixels_is_an_uncounted_pattern_on_any_frame() {
    // Issue 129. Along each diagonal through a pixel the squares are one colour or change at
    // every pixel, so no pixel has a chain along both diagonals. Half of the pixels have one
    // along each, which is what the checkerboard test counts.
    for (width, height) in FRAMES_WITH_A_DIAGONAL_IN_THE_BAND {
        let found = drawn(width, height, 16, |_, x, y| {
            if (x / 2 + y / 2).is_multiple_of(2) {
                255
            } else {
                0
            }
        });
        assert_eq!(
            found,
            passes_with(everywhere(UncountedPattern)),
            "{width} x {height}"
        );
    }
}

#[test]
fn lines_one_pixel_wide_at_45_degrees_count_on_the_same_frames() {
    // Every fourth diagonal down and to the left is light. Along the other diagonal half of the
    // lines change at every pixel and half hold no edge, and the diagonals the lines lie on hold
    // none either, so the tile has chains along one diagonal only: stripes, not a checkerboard.
    for (width, height) in FRAMES_WITH_A_DIAGONAL_IN_THE_BAND {
        let found = drawn(width, height, 16, |_, x, y| {
            if (x + y).is_multiple_of(4) { 255 } else { 0 }
        });
        assert_eq!(found.verdicts, ALL_FAIL, "{width} x {height}");
    }
}

#[test]
fn binary_noise_over_the_frame_is_an_uncounted_pattern() {
    // Light and dark pixels at random make chains of edges along the scan lines that do not
    // continue on the next line, so the coherence test drops them.
    let noise = Pattern::Noise {
        seed: 1,
        cell: 1,
        binary: true,
        live: false,
        lo: 0,
        hi: 0,
        light: 255,
        dark: 0,
    };
    let found = Layered::hd(16, vec![layer(noise, Shape::Full, None)]).found();
    assert_eq!(found, passes_with(everywhere(UncountedPattern)));
}

/// Stripes `width` pixels wide and 1,080 high that flow at one period a second, 2 pixels every 3
/// frames, for 45 frames.
fn flowing_stripes(width: u32) -> Found {
    Layered::hd(
        45,
        vec![layer(
            upright_stripes(20, 255, 0),
            rect(100, 0, width, 1080),
            Some(Motion::Drift { num: 2, den: 3 }),
        )],
    )
    .found()
}

#[test]
fn a_flowing_pattern_over_25_percent_raises_a_warning() {
    // 588 x 1,080 is 30.6% of the frame.
    assert_eq!(
        flowing_stripes(588),
        passes_with(everywhere(FlowingPattern))
    );
}

#[test]
fn a_flowing_pattern_of_25_percent_or_less_raises_none() {
    // 388 x 1,080 is 20.2% of the frame.
    assert_eq!(flowing_stripes(388), passes_with(none()));
}

#[test]
fn a_pattern_over_40_percent_shown_for_14_frames_is_short() {
    // 968 x 1,080 is 50.4% of the frame, and 14 frames at 30 frames per second last 0.467 s.
    // ISO 9241-391 states the time on screen itself, so its verdict relies on no reading of it.
    let found = Layered::hd(
        30,
        vec![layer(
            upright_stripes(20, 255, 0),
            rect(100, 0, 968, 1080),
            Some(Motion::Flash { on: 14, off: 1_000 }),
        )],
    )
    .found();
    assert_eq!(
        found,
        passes_with([
            vec![ShortPattern],
            vec![ShortPattern],
            vec![],
            vec![ShortPattern]
        ])
    );
}

#[test]
fn a_pattern_that_stays_on_screen_is_not_short() {
    // 588 x 1,080 is 30.6%: no pattern pixel is on screen in the first 14 frames, but the
    // pattern stays, under the stationary limit.
    let found = Layered::hd(
        30,
        vec![layer(
            upright_stripes(20, 255, 0),
            rect(100, 0, 588, 1080),
            None,
        )],
    )
    .found();
    assert_eq!(found, passes_with(none()));
}
