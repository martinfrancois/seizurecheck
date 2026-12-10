//! The limits of a stationary pattern on SDR video, PQ and HLG: the 20 cd/m2 that a pair of
//! stripes needs where the darker stripe is below 160 cd/m2, and the pairs, the area and the band
//! of periods of the synthetic set's tests in that content at 25 frames per second.

use seizurecheck_core::rule_set::NHK_JBA_2020;
use seizurecheck_testgen::pattern::{Pattern, PatternSet, PatternTest, Shape};
use seizurecheck_testgen::{ColourEncoding, PAL};

use crate::photometry::{HLG, PQ, stripes};
use crate::support::{ALL_FAIL, ALL_PASS, Layered, layer, on_four_threads, upright_stripes};
use crate::synthetic::{STATIONARY_LIMITS, mismatch_in, test_of};

#[test]
fn pq_stripes_on_both_sides_of_20_cd_m2() {
    // Black is code value 64. Code 376 is 19.80 cd/m2 and code 377 20.07, as in the flash tests
    // of `tests/flash/hdr.rs`. The other two pairs are the nearest to the limit among all pairs
    // of 10-bit greys whose darker grey is below 160 cd/m2. Code 303 is 7.05 cd/m2 and code 400
    // 27.05: 19.99987 apart, the nearest under 20 cd/m2. Code 236 is 2.29 cd/m2 and code 385
    // 22.29: 20.00058 apart, the nearest at or over it. No two greys are exactly 20 cd/m2 apart.
    assert_eq!(stripes(PQ, 10, 64, 376), ALL_PASS);
    assert_eq!(stripes(PQ, 10, 64, 377), ALL_FAIL);
    assert_eq!(stripes(PQ, 10, 303, 400), ALL_PASS);
    assert_eq!(stripes(PQ, 10, 236, 385), ALL_FAIL);
}

#[test]
fn hlg_stripes_on_both_sides_of_20_cd_m2() {
    // Black is code value 64. Code 361 is 19.96 cd/m2 and code 362 20.12, as in the flash tests.
    // The other two pairs are the nearest to the limit among all pairs of 10-bit greys whose
    // darker grey is below 160 cd/m2. Code 312 is 12.95 cd/m2 and code 430 32.95: 19.99994 apart,
    // the nearest under 20 cd/m2. Code 279 is 9.19 cd/m2 and code 412 29.19: 20.00044 apart, the
    // nearest at or over it. No two greys are exactly 20 cd/m2 apart.
    assert_eq!(stripes(HLG, 10, 64, 361), ALL_PASS);
    assert_eq!(stripes(HLG, 10, 64, 362), ALL_FAIL);
    assert_eq!(stripes(HLG, 10, 312, 430), ALL_PASS);
    assert_eq!(stripes(HLG, 10, 279, 412), ALL_FAIL);
}

#[test]
fn hdr_stages_judge_each_selection_as_it_is_judged_alone_below_the_sdr_limit() {
    let rules = [5, 10, 15].map(|cutoff| {
        let mut rule = NHK_JBA_2020;
        rule.luminance_flash.critical_difference.least_change_cd_m2 = 5;
        rule.luminance_flash
            .critical_difference
            .darker_state_below_cd_m2 = Some(cutoff);
        rule
    });
    // The two greys are 7.05 and 27.05 cd/m², both below the HDR threshold.
    let clip = || Layered {
        width: 96,
        height: 54,
        encoding: PQ,
        bit_depth: 10,
        ..Layered::hd(
            16,
            vec![layer(upright_stripes(4, 400, 303), Shape::Full, None)],
        )
    };
    let together = clip().analysis(&rules);
    for (selection, rule) in rules.iter().enumerate() {
        let alone = clip().analysis(core::slice::from_ref(rule));
        assert_eq!(together.results[selection], alone.results[0]);
    }
}

/// Content at its bit depth, with the code values of its black and of a bright grey.
struct Content {
    encoding: ColourEncoding,
    bit_depth: u8,
    black: u16,
    bright: u16,
}

/// The black and the bright grey of the flash tests' `CONTENTS` in `tests/flash/support.rs`:
/// code 235 is 200 cd/m2 on a BT.1886 display and more on Ofcom's table, PQ code 509 is
/// 99.91 cd/m2 and HLG code 616 100.29. Each bright grey is far more than 20 cd/m2 above a black below
/// 160 cd/m2, so every rule set counts a pair of the two.
const CONTENTS: [Content; 3] = [
    Content {
        encoding: ColourEncoding::Bt709Video,
        bit_depth: 8,
        black: 16,
        bright: 235,
    },
    Content {
        encoding: PQ,
        bit_depth: 10,
        black: 64,
        bright: 509,
    },
    Content {
        encoding: HLG,
        bit_depth: 10,
        black: 64,
        bright: 616,
    },
];

/// `test` with its white read as `content`'s bright grey and its black as `content`'s black, at
/// 25 frames per second, or nothing where it holds other code values.
fn in_content(test: &PatternTest, content: &Content) -> Option<PatternTest> {
    let white_on_black = |pattern: &Pattern| {
        matches!(
            pattern,
            Pattern::Stripes {
                light: 255,
                dark: 0,
                ..
            }
        )
    };
    if test.background != 0
        || !test
            .layers
            .iter()
            .all(|layer| white_on_black(&layer.pattern))
    {
        return None;
    }
    let mut moved = PatternTest {
        fps: PAL.array(),
        background: content.black,
        ..test.clone()
    };
    for layer in &mut moved.layers {
        if let Pattern::Stripes { light, dark, .. } = &mut layer.pattern {
            *light = content.bright;
            *dark = content.black;
        }
    }
    Some(moved)
}

#[test]
fn the_pairs_area_and_band_of_a_stationary_pattern_hold_on_video_pq_and_hlg_at_25_fps() {
    // The tests of the set on the limits of a stationary pattern whose stripes are white on
    // black. The tests of the contrast and of the darker stripe's 160 cd/m2 hold other code
    // values, which belong to sRGB, so they stay out. The pairs, the area and the period are
    // counted in one frame's pixels once the stripes differ, so the content and the frame rate
    // cannot move them. Each test must give the verdicts and warnings the set states for sRGB at
    // 30 frames per second.
    let set = PatternSet::synthetic().expect("the set reads");
    let cases: Vec<(&Content, PatternTest)> = CONTENTS
        .iter()
        .flat_map(|content| {
            STATIONARY_LIMITS
                .iter()
                .filter_map(|id| in_content(test_of(&set, id), content))
                .map(move |test| (content, test))
                .collect::<Vec<_>>()
        })
        .collect();
    // A test of the list that a change makes other than white on black drops out here.
    assert_eq!(
        cases.len(),
        10 * CONTENTS.len(),
        "ten limits in each content"
    );
    let mismatches: Vec<String> = on_four_threads(&cases, |(content, test)| {
        mismatch_in(test, content.encoding, content.bit_depth)
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}
