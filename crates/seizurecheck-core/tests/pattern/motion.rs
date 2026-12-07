//! Motion the synthetic set does not hold: a pattern that turns about its centre, camera shake
//! on a stationary pattern, and a pan across a fence. The section "Motion" of
//! `docs/architecture/pattern-model.md` gives the class of each: shake is changing once half of
//! the pattern pixels flip within 0.5 s, and a turn and a pan flow where the flips of most tiles
//! have a side. Where a turn and a pan across unequal stripes stay partly changing, the tests
//! assert the shares, which the prototype of the model gives too, see
//! `docs/adr/0117-turning-patterns-and-pans-across-unequal-stripes-stay-partly-changing.md`.

use seizurecheck_core::analysis::Analysis;
use seizurecheck_core::pattern::PatternKind;
use seizurecheck_testgen::pattern::{Motion, Pattern, Shape};

use crate::support::{
    ALL_FAIL, ALL_PASS, Found, Layered, Verdicts, WITH_A_PATTERN_RULE, drawn, flowing, found,
    from_3_2_picture_heights, layer,
};

/// The kind of each pattern failure under ITU-R and the largest share of the frame it covered,
/// in tenths of a percent, rounded down.
fn failed_shares(analysis: &Analysis) -> Vec<(PatternKind, u64)> {
    analysis.results[0]
        .pattern
        .as_ref()
        .map_or(&[][..], |pattern| &pattern.failures[..])
        .iter()
        .map(|failure| {
            (
                failure.kind,
                1_000 * failure.area_pixels / failure.region_pixels,
            )
        })
        .collect()
}

#[test]
fn spokes_that_turn_at_one_period_a_second_are_partly_changing() {
    // 60 light spokes, still, fail every rule set in the synthetic set (`radial-60`). Here they
    // turn by 1/30 of a period a frame. The generator moves spokes in 1/64 of a spoke, and one
    // period is two spokes: 128 units a second, 64/15 a frame. Spokes widen with the radius, so
    // every point of the frame sees one period a second. A known limit of the motion rule: much
    // of the frame is in flowing tiles, but 36.8% is in changing tiles, over the limit of 25%,
    // and with the stationary ones the pattern covers 58.0% against the limit of 40%.
    let turning = Layered::hd(
        45,
        vec![layer(
            Pattern::Radial {
                cx: 960,
                cy: 540,
                spokes: 60,
                light: 255,
                dark: 0,
            },
            Shape::Full,
            Some(Motion::Drift { num: 64, den: 15 }),
        )],
    );
    // From 3.2 picture heights, the band the prototype measured with. With the default's coarse
    // end more scan lines find the outer spokes and more of the frame flows: 51.6% is then in
    // stationary and changing tiles and 37.1% in changing ones.
    let analysis = turning.analysis_under(from_3_2_picture_heights(), &WITH_A_PATTERN_RULE);
    // The prototype measured 57.78% and 37.28%. It dropped the tiles at the border of the
    // coherent spokes in the frames where they failed the coherence test, so their pixels came
    // back after an absence, which counts as flashing. The analysis keeps them as edge tiles,
    // see `docs/adr/0175-a-tile-at-the-edge-of-a-pattern-counts-toward-the-pattern-next-to-it.md`.
    assert_eq!(
        failed_shares(&analysis),
        [(PatternKind::Stationary, 579), (PatternKind::Changing, 367)]
    );
    assert_eq!(
        found(&analysis),
        Found {
            verdicts: ALL_FAIL,
            ..flowing()
        }
    );
}

/// The offset of camera shake of up to `amplitude` pixels at frame `frame`: a new offset in
/// each frame, from a fixed hash, so every run sees the same shake.
fn shake(frame: u32, amplitude: u32) -> (i64, i64) {
    let hash = |salt: u64| {
        let mixed = (u64::from(frame) * 2 + salt).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        mixed ^ (mixed >> 29)
    };
    let span = u64::from(2 * amplitude + 1);
    let offset =
        |salt| i64::try_from(hash(salt) % span).expect("a small offset") - i64::from(amplitude);
    (offset(0), offset(1))
}

/// Upright stripes with a period of 20 pixels over 588 x 1,080 pixels, 30.6% of the frame, on
/// black, the whole picture moved by camera shake of up to `amplitude` pixels each way, for
/// 45 frames.
fn shaken(amplitude: u32) -> Verdicts {
    drawn(1920, 1080, 45, |frame, x, y| {
        let (dx, dy) = shake(frame, amplitude);
        let (x, y) = (i64::from(x) - dx, i64::from(y) - dy);
        let inside = (100..688).contains(&x) && (0..1080).contains(&y);
        if inside && x.rem_euclid(20) < 10 {
            255
        } else {
            0
        }
    })
    .verdicts
}

#[test]
fn camera_shake_of_one_pixel_makes_a_stationary_pattern_changing() {
    // Still, the stripes are a stationary pattern of 30.6%, under the limit of 40%. Shaken by up
    // to one pixel each frame, the pixels at the stripes' edges flip back and forth, more than
    // half of the pattern's pixels within 0.5 s, so the pattern is changing and over the limit
    // of 25%.
    assert_eq!(shaken(0), ALL_PASS);
    assert_eq!(shaken(1), ALL_FAIL);
}

#[test]
fn camera_shake_of_five_pixels_makes_a_stationary_pattern_changing() {
    assert_eq!(shaken(5), ALL_FAIL);
}

/// A fence of light boards `board` pixels wide with dark gaps between them, one board every 36
/// pixels, over the whole frame for 60 frames, moved by `motion`.
fn fence(board: i64, motion: Option<Motion>) -> Analysis {
    let boards = Pattern::Stripes {
        a: 1,
        b: 0,
        period: 36,
        duty: board,
        light: 255,
        dark: 0,
        wave: None,
    };
    Layered::hd(60, vec![layer(boards, Shape::Full, motion)]).analysis(&WITH_A_PATTERN_RULE)
}

/// One period a second: 36 pixels a second, 6 pixels every 5 frames.
const ONE_PERIOD_A_SECOND: Motion = Motion::Drift { num: 6, den: 5 };

#[test]
fn a_pan_across_a_fence_of_equal_boards_and_gaps_flows() {
    assert_eq!(found(&fence(18, None)).verdicts, ALL_FAIL);
    assert_eq!(found(&fence(18, Some(ONE_PERIOD_A_SECOND))), flowing());
}

/// Stripes with a period of 12 pixels whose normal points along `(a, b)`, over the whole frame
/// for 45 frames, that pan by one pixel a frame.
fn slanted_pan(a: i64, b: i64) -> Found {
    let stripes = Pattern::Stripes {
        a,
        b,
        period: 12 * 1_024,
        duty: 6 * 1_024,
        light: 255,
        dark: 0,
        wave: None,
    };
    let motion = Motion::Drift { num: 1_024, den: 1 };
    found(
        &Layered::hd(45, vec![layer(stripes, Shape::Full, Some(motion))])
            .analysis(&WITH_A_PATTERN_RULE),
    )
}

#[test]
fn a_pan_across_stripes_halfway_between_two_scan_directions_flows() {
    // Stripes turned by 22.5 degrees lie halfway between the rows and a diagonal, so their
    // pixels take either as their primary direction. A pan moves their edges forward along the
    // rows and back along the diagonal from the top right to the bottom left, and both ways at
    // once say nothing about where the pattern goes. The mirror image, between the rows and the
    // other diagonal, moves its edges forward along both.
    assert_eq!(slanted_pan(946, -392), flowing());
    assert_eq!(slanted_pan(946, 392), flowing());
}

#[test]
fn a_pan_across_a_fence_with_narrow_gaps_is_partly_changing() {
    // A known limit of the motion rule: a flip has a side only when the pixel leaves the wider
    // stripe, so at the edges where the boards of 24 pixels advance into the gaps of 12 no flip
    // has one. Tiles that only those edges cross within 0.5 s are changing, up to 34.2% of the
    // frame, over the limit of 25%.
    let analysis = fence(24, Some(ONE_PERIOD_A_SECOND));
    // The changing tiles come and go as the boards pass, so the failure breaks into several
    // spans. The largest share is the 34.17% the prototype measured.
    let shares = failed_shares(&analysis);
    assert!(
        shares
            .iter()
            .all(|&(kind, _)| kind == PatternKind::Changing)
    );
    assert_eq!(shares.iter().map(|&(_, share)| share).max(), Some(341));
    assert_eq!(
        found(&analysis),
        Found {
            verdicts: ALL_FAIL,
            ..flowing()
        }
    );
}
