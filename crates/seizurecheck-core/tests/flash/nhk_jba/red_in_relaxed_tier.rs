//! Rule 1 (3): the relaxed tier applies only after rule 1 (1) is met, so vivid
//! red inside the luminance flash area refuses the relaxed tier and fails the
//! three-flash limit under rule 1 (3). Vivid red outside the luminance flash
//! area does not affect the tier.

use seizurecheck_core::analysis::Limit;
use seizurecheck_core::rule_set::FlashKind;

use super::{Broken, EIGHT_BY_EIGHT, Found, GENTLE_BRIGHT, GENTLE_DARK, areas, found_in, result};
use crate::red::JUST_OVER_0_2;
use crate::support::{RED, grey, toggling};

const TEN_BY_TEN: (u32, u32) = (10, 10);

#[test]
fn red20_grey30_fails_rule_1_3_while_dim20_grey30_passes_and_red26_grey30_fails_both() {
    let total = 72;
    let changes = [2, 4, 6, 8, 10, 12, 14];
    // Red (42.52 cd/m2) vs grey 60 (9.04 cd/m2): 33.48 cd/m2 (gentle, <= 40 cd/m2) and vivid red.
    let red_gentle = toggling(grey(60), RED, &changes, total);
    let grey_gentle = toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, total);

    // 20% vivid red + 30% gentle grey = 50% luminance flash area (> 25%), red area 20% (<= 25%):
    // rule 1 (1) does not fail, yet vivid red inside the flash area refuses the relaxed tier.
    let red20_grey30 = areas(
        TEN_BY_TEN,
        GENTLE_DARK,
        vec![(20, red_gentle.clone()), (30, grey_gentle.clone())],
    );
    let r = result(&red20_grey30);
    assert_eq!(found_in(&r), Found::Broke(vec![Broken::LuminanceFlashes]));
    assert_eq!(r.warnings, []);
    let f = &r.failures[0];
    assert_eq!(f.kind, FlashKind::Luminance);
    assert_eq!(f.clause, "rule 1 (3)");
    assert_eq!(f.limit, Limit::Flashes);

    // Same 50% gentle luminance flashing with non-red pixels passes through the relaxed tier.
    let dim_non_red = toggling(grey(60), grey(120), &changes, total);
    let dim20_grey30 = areas(
        TEN_BY_TEN,
        GENTLE_DARK,
        vec![(20, dim_non_red), (30, grey_gentle.clone())],
    );
    assert_eq!(found_in(&result(&dim20_grey30)), Found::RelaxedTier);

    // 26% vivid red (> 25%) + 30% gentle grey fails both rule 1 (3) and rule 1 (1).
    let red26_grey30 = areas(
        TEN_BY_TEN,
        GENTLE_DARK,
        vec![(26, red_gentle), (30, grey_gentle)],
    );
    let r26 = result(&red26_grey30);
    assert_eq!(
        found_in(&r26),
        Found::Broke(vec![Broken::LuminanceFlashes, Broken::RedFlashes])
    );
    assert_eq!(r26.warnings, []);
}

#[test]
fn one_red_pixel_inside_the_flash_area_denies_the_tier_and_outside_does_not() {
    let total = 72;
    let changes = [2, 4, 6, 8, 10, 12, 14];
    let gentle = toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, total);
    let red_gentle = toggling(grey(60), RED, &changes, total);

    // 17 flashing pixels (> 25% of 8x8), 1 of which has vivid red transitions -> denies the tier.
    let inside = areas(
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![(1, red_gentle), (16, gentle.clone())],
    );
    assert_eq!(
        found_in(&result(&inside)),
        Found::Broke(vec![Broken::LuminanceFlashes])
    );

    // 17 flashing grey pixels + 1 equal-luminance vivid red pixel outside -> tier still passes.
    let (red_eq, other_eq) = JUST_OVER_0_2;
    let outside = areas(
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![
            (17, gentle),
            (1, toggling(other_eq, red_eq, &changes, total)),
        ],
    );
    assert_eq!(found_in(&result(&outside)), Found::RelaxedTier);
}

#[test]
fn a_red_transition_earlier_in_the_same_second_denies_the_tier_and_after_one_second_does_not() {
    let total = 100;
    let gentle_late = toggling(
        GENTLE_DARK,
        GENTLE_BRIGHT,
        &[40, 42, 44, 46, 48, 50, 52],
        total,
    );

    // Red transition at frame 28 is inside the 1-second window [23..=52] at frame 52.
    let mut with_early_red = gentle_late.clone();
    with_early_red[28] = RED;
    with_early_red[29] = grey(60);
    let inside_window = areas(
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![(1, with_early_red), (16, gentle_late.clone())],
    );
    assert_eq!(
        found_in(&result(&inside_window)),
        Found::Broke(vec![Broken::LuminanceFlashes])
    );

    // Red transition at frames 2..3 (and return at frame 4) is more than 1 second before frame 40.
    let mut with_old_red = gentle_late.clone();
    with_old_red[2] = RED;
    with_old_red[3] = grey(60);
    let outside_window = areas(
        EIGHT_BY_EIGHT,
        GENTLE_DARK,
        vec![(1, with_old_red), (16, gentle_late)],
    );
    assert_eq!(found_in(&result(&outside_window)), Found::RelaxedTier);
}

#[test]
fn a_red_pixel_elsewhere_keeps_the_relaxed_duration_failure() {
    let changes: Vec<usize> = (1..=31).map(|transition| transition * 3).collect();
    let (red, other) = JUST_OVER_0_2;
    for red_pixels in [0, 1, 24] {
        let mut layers = vec![(40, toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, 120))];
        if red_pixels > 0 {
            layers.push((red_pixels, toggling(other, red, &changes, 120)));
        }
        let result = result(&areas(EIGHT_BY_EIGHT, GENTLE_DARK, layers));
        assert!(
            result
                .failures
                .iter()
                .any(|failure| format!("{:?}", failure.limit).starts_with("RelaxedDuration")),
            "{red_pixels} red pixels: {:?}",
            result.failures,
        );
    }
}

#[test]
fn wide_frame_batch_path_matches_streaming_for_red_inside_and_outside_flash_area() {
    // 64x16 (width multiple of 64) exercises bit-sliced / batch_all6 counter overlap.
    let size = (64, 16);
    let total = 48;
    let changes = [2, 4, 6, 8, 10, 12, 14];
    let gentle = toggling(GENTLE_DARK, GENTLE_BRIGHT, &changes, total);
    let red_gentle = toggling(grey(60), RED, &changes, total);
    let (red_eq, other_eq) = JUST_OVER_0_2;

    // 1024 pixels: 200 red + 300 gentle grey = 500 (> 256), red 200 (<= 256).
    let inside = areas(
        size,
        GENTLE_DARK,
        vec![(200, red_gentle), (300, gentle.clone())],
    );
    assert_eq!(
        found_in(&result(&inside)),
        Found::Broke(vec![Broken::LuminanceFlashes])
    );

    // 300 gentle grey + 1 equal-luminance red outside.
    let outside = areas(
        size,
        GENTLE_DARK,
        vec![
            (300, gentle),
            (1, toggling(other_eq, red_eq, &changes, total)),
        ],
    );
    assert_eq!(found_in(&result(&outside)), Found::RelaxedTier);
}

#[test]
fn one_gradual_red_transition_inside_the_gentle_flash_area_denies_the_tier() {
    // The blue ramp ends just below or above a distance of 0.2 from red.
    // Each step stays below it. See the single-channel excursion test in red.rs.
    let gentle = toggling(
        GENTLE_BRIGHT,
        GENTLE_DARK,
        &[15, 17, 19, 21, 23, 25, 27],
        60,
    );
    for (peak, expected) in [
        (216, Found::RelaxedTier),
        (217, Found::Broke(vec![Broken::LuminanceFlashes])),
    ] {
        // Stay near magenta after the ramp. Changing straight to grey would
        // itself finish a gradual transition from the initial red.
        let mut ramp = toggling(
            [255, 0, peak],
            [185, 0, 145],
            &[15, 17, 19, 21, 23, 25, 27],
            60,
        );
        for step in 0_u16..=10 {
            ramp[usize::from(step)] = [255, 0, step * peak / 10];
        }
        let video = areas(
            EIGHT_BY_EIGHT,
            GENTLE_BRIGHT,
            vec![(1, ramp), (16, gentle.clone())],
        );
        assert_eq!(found_in(&result(&video)), expected, "blue rises to {peak}");
    }
}

#[test]
fn red_under_the_bt709_test_alone_denies_the_tier() {
    use seizurecheck_core::colour::{ColourDescription, Primaries};
    use seizurecheck_core::viewing_condition::ViewingCondition;

    use crate::support::{BLACK, analyse_as, colour_of};

    // The adjacent Display P3 reds in red_primaries.rs straddle a BT.709
    // red share of 0.8. Both own shares are below 0.8.
    let gentle = toggling(GENTLE_DARK, GENTLE_BRIGHT, &[8, 10, 12, 14, 16, 18, 20], 60);
    for (code, expected) in [
        (139, Found::RelaxedTier),
        (140, Found::Broke(vec![Broken::LuminanceFlashes])),
    ] {
        let mut red = gentle.clone();
        red[..2].fill(BLACK);
        red[2] = [code, 60, 60];
        let video = areas(
            EIGHT_BY_EIGHT,
            GENTLE_DARK,
            vec![(1, red), (16, gentle.clone())],
        );
        let colour = ColourDescription {
            primaries: Primaries::P3D65,
            ..colour_of(video.colour_encoding)
        };
        let result =
            super::result_with(|sets| analyse_as(ViewingCondition::Default, &video, colour, sets));
        assert_eq!(found_in(&result), expected, "red code {code}");
    }
}
