//! Red flashes on content whose primaries are not BT.709's. A colour is a
//! saturated red when its red share is 0.8 or more in the content's own
//! primaries or in BT.709 primaries, and the red rule is read under each of
//! the two tests apart
//! (`docs/adr/0334-a-saturated-red-is-one-in-the-contents-own-primaries-or-in-bt709-primaries.md`).
//!
//! The code values, shares, distances and luminances in the comments were
//! computed outside this code base: the light from the formulas of the
//! photometric models, and its conversion with the matrices in units of
//! 1/65,536, each entry rounded from exact fractions of the chromaticities.
//! "Own" is the red share of the content's own light, "BT.709" the share of
//! the same light in BT.709 primaries. The tests of PQ and HLG content in
//! BT.2020 primaries are in `hdr.rs`.

use seizurecheck_core::analysis::{Bounds, CountKind, RuleSetResult, Verdict, WarningKind, Window};
use seizurecheck_core::colour::{ColourDescription, Primaries};
use seizurecheck_core::rule_set::FlashKind::{self, Red};
use seizurecheck_core::rule_set::{NHK_JBA_2020, RULE_SETS, RuleSet, TRACE_2024, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use crate::support::{Fail, Pass, Video, analyse, analyse_as, colour_of, layered, mask, toggling};

/// In `RULE_SETS` order, these are the verdicts for WCAG 2.3.1, the Trace Center 2024
/// proposal, ISO 9241-391, ITU-R BT.1702-3, Ofcom and NHK/JBA.
type SixVerdicts = [Verdict; 6];

const ALL_SIX_PASS: SixVerdicts = [Pass; 6];
const ALL_SIX_FAIL: SixVerdicts = [Fail; 6];

/// The rule sets that measure SDR video on a BT.1886 display fail: ITU-R
/// BT.1702-3, WCAG 2.3.1, the Trace Center 2024 proposal and NHK/JBA. Ofcom
/// and ISO 9241-391 measure with the curve of Ofcom's voltage table.
const ONLY_BT1886: SixVerdicts = [Fail, Fail, Pass, Fail, Pass, Fail];

/// What the six rule sets find on a full frame that changes seven times
/// within a quarter of a second between `first` and `other`, rendered as
/// `encoding` at `bit_depth` and read with `primaries`: the six verdicts, and
/// the kinds of flash the failures have, each kind once. Every rule set is
/// analysed together with the others and on its own, and both must agree.
fn found(
    encoding: ColourEncoding,
    bit_depth: u8,
    primaries: Primaries,
    first: [u16; 3],
    other: [u16; 3],
) -> (SixVerdicts, Vec<FlashKind>) {
    let definition = Video {
        bit_depth,
        colour_encoding: encoding,
        background: first,
        ..Video::full_frame((25, 1), toggling(first, other, &[2, 3, 4, 5, 6, 7, 8], 40))
    }
    .definition();
    found_on(&definition, primaries)
}

/// The same on any video, read with `primaries`.
fn found_on(definition: &VideoDefinition, primaries: Primaries) -> (SixVerdicts, Vec<FlashKind>) {
    let colour = ColourDescription {
        primaries,
        ..colour_of(definition.colour_encoding)
    };
    let analyse = |rule_sets: &[RuleSet]| {
        analyse_as(ViewingCondition::Default, definition, colour, rule_sets)
    };
    let together = analyse(&RULE_SETS);
    let mut kinds = Vec::new();
    for (rule_set, shared) in RULE_SETS.iter().zip(&together.results) {
        assert_eq!(
            &analyse(&[*rule_set]).results[0],
            shared,
            "{} gives another result on its own than together with the other rule sets",
            rule_set.standard
        );
        for failure in &shared.failures {
            if !kinds.contains(&failure.kind) {
                kinds.push(failure.kind);
            }
        }
    }
    (
        core::array::from_fn(|index| together.results[index].verdict),
        kinds,
    )
}

/// The ids of the interpretations that the verdict of each rule set lists
/// on a frame of 8-bit sRGB code values read with `primaries`.
fn listed(primaries: Primaries) -> Vec<Vec<&'static str>> {
    let definition = Video::full_frame((25, 1), vec![[255, 0, 0]; 2]).definition();
    let colour = ColourDescription {
        primaries,
        ..colour_of(ColourEncoding::Srgb)
    };
    analyse_as(ViewingCondition::Default, &definition, colour, &RULE_SETS)
        .results
        .iter()
        .map(|result| {
            result
                .interpretations
                .iter()
                .map(|interpretation| interpretation.id)
                .collect()
        })
        .collect()
}

// The two clips of the issue that found this: a red of BT.709 light
// (1, 0.05, 0.05) in turn with the green of the same luminance,
// (0, 0.3524, 0), as 10-bit narrow-range SDR video.

/// In BT.709 primaries the red is (940, 315, 315) and the green
/// (64, 631, 64). The red share is 0.9094 on a BT.1886 display and 0.8717 on
/// Ofcom's table, the two are 0.2760 and 0.2573 apart on the u'v' diagram,
/// and their luminances differ by less than 3 cd/m2.
#[test]
fn a_red_flash_in_bt709_primaries_fails_every_rule_set() {
    assert_eq!(
        found(
            ColourEncoding::Bt709Video,
            10,
            Primaries::Bt709,
            [940, 315, 315],
            [64, 631, 64]
        ),
        (ALL_SIX_FAIL, vec![Red])
    );
}

/// The same light in BT.2020 primaries is (794, 421, 345) and
/// (421, 612, 270). The red has an own share of 0.7808 on a BT.1886 display
/// and 0.7358 on Ofcom's table, and a BT.709 share of 0.9089 and 0.8643.
/// The two are 0.2756 and 0.2422 apart, and their luminances differ by 0.03
/// and 1.4 cd/m2.
#[test]
fn the_same_light_in_bt2020_primaries_fails_every_rule_set_too() {
    assert_eq!(
        found(
            ColourEncoding::Bt709Video,
            10,
            Primaries::Bt2020,
            [794, 421, 345],
            [421, 612, 270]
        ),
        (ALL_SIX_FAIL, vec![Red])
    );
}

// The share of 0.8 in BT.709 primaries, on content in other primaries. A
// share compares one state with a limit, so the frame rate can't move it.

/// Display P3: P3 primaries with the D65 white and the sRGB curve, full
/// range. (139, 60, 60) has an own share of 0.74072 and a BT.709 share of
/// 0.79852, (140, 60, 60) 0.74371 and 0.80162. Both are below 19 cd/m2, so
/// black is no luminance transition away.
#[test]
fn a_display_p3_red_on_both_sides_of_a_bt709_share_of_0_8() {
    let against_black = |red| found(ColourEncoding::Srgb, 8, Primaries::P3D65, red, [0, 0, 0]);
    assert_eq!(against_black([140, 60, 60]), (ALL_SIX_FAIL, vec![Red]));
    assert_eq!(against_black([139, 60, 60]), (ALL_SIX_PASS, vec![]));
}

/// (16, 106, 198) is a blue of 25.9 cd/m2 on a BT.1886 display and 31.3 on
/// Ofcom's table in 625-line primaries, at least 0.25 on the u'v' diagram
/// and at most 11.2 cd/m2 from each red of
/// `a_625_line_red_on_both_sides_of_a_bt709_share_of_0_8`.
const BLUE_FOR_625_LINES: [u16; 3] = [16, 106, 198];

/// 8-bit narrow-range SDR video in the primaries of 625-line systems. On a
/// BT.1886 display (168, 90, 70) has an own share of 0.79293 and a BT.709
/// share of 0.79802, and (169, 90, 70) 0.79550 and 0.80057. On Ofcom's table
/// both are below 0.754. There (189, 90, 70) has 0.79362 and 0.79886 and
/// (190, 90, 70) 0.79562 and 0.80083, and on a BT.1886 display both have an
/// own share above 0.839.
#[test]
fn a_625_line_red_on_both_sides_of_a_bt709_share_of_0_8() {
    let against_blue = |red| {
        found(
            ColourEncoding::Bt709Video,
            8,
            Primaries::Bt601Line625,
            red,
            BLUE_FOR_625_LINES,
        )
    };
    assert_eq!(against_blue([168, 90, 70]), (ALL_SIX_PASS, vec![]));
    assert_eq!(against_blue([169, 90, 70]), (ONLY_BT1886, vec![Red]));
    assert_eq!(against_blue([189, 90, 70]), (ONLY_BT1886, vec![Red]));
    assert_eq!(against_blue([190, 90, 70]), (ALL_SIX_FAIL, vec![Red]));
}

/// 8-bit narrow-range SDR video in the primaries of 525-line systems. In
/// its light the BT.709 test is r >= 4.3380 g + 4.6625 b, so every colour
/// that passes it passes the own test r >= 4 g + 4 b: the own share decides. On a BT.1886
/// display (170, 90, 70) has an own share of 0.79803 and (171, 90, 70) one
/// of 0.80052, with BT.709 shares of 0.78210 and 0.78454. On Ofcom's table
/// both are below 0.753. (16, 84, 198) is a blue at least 0.275 and at most
/// 11.9 cd/m2 from both.
#[test]
fn a_525_line_red_on_both_sides_of_an_own_share_of_0_8() {
    let against_blue = |red| {
        found(
            ColourEncoding::Bt709Video,
            8,
            Primaries::Bt601Line525,
            red,
            [16, 84, 198],
        )
    };
    assert_eq!(against_blue([170, 90, 70]), (ALL_SIX_PASS, vec![]));
    assert_eq!(against_blue([171, 90, 70]), (ONLY_BT1886, vec![Red]));
}

// What the result says.

const IN_OWN_PRIMARIES: &str = "red-on-linear-light-counted-apart";
const IN_BT709_PRIMARIES: &str = "red-share-in-bt709-primaries";

/// Every verdict lists the reading of the red share in the content's own
/// primaries. One on 625-line, P3 or BT.2020 content lists the reading in
/// BT.709 primaries beside it, and one on BT.709 or 525-line content does
/// not, although the list of interpretations of every rule set holds the
/// reading, as it holds every reading the rule set can rely on.
#[test]
fn a_result_says_when_it_read_the_red_share_in_bt709_primaries_too() {
    for rule_set in &RULE_SETS {
        assert!(
            rule_set
                .interpretations
                .iter()
                .any(|reading| reading.id == IN_BT709_PRIMARIES),
            "{}",
            rule_set.standard
        );
    }
    for (primaries, in_bt709_too) in [
        (Primaries::Bt709, false),
        (Primaries::Bt601Line525, false),
        (Primaries::Bt601Line625, true),
        (Primaries::Bt2020, true),
        (Primaries::P3D65, true),
        (Primaries::P3Cinema, true),
    ] {
        for ids in listed(primaries) {
            assert!(ids.contains(&IN_OWN_PRIMARIES), "{primaries:?}");
            assert_eq!(
                ids.contains(&IN_BT709_PRIMARIES),
                in_bt709_too,
                "{primaries:?}"
            );
        }
    }
}

/// A gradual flash keeps its count on the red share of the content's own
/// primaries beside the one on the share in BT.709 primaries (ADR 0334).
/// 8-bit Display P3 at 120 frames per second: (70, 0, 33) for one frame,
/// (70, 34, 0) for nine, (35, 27, 0) for one and (70, 34, 0) for nine. The
/// shares in the content's own primaries are 0.8011, 0.7929 and 0.6053, so
/// the share falls from the first colour, a saturated red, to the third,
/// 0.2170 from it, and rises back: twelve transitions a second. In BT.709
/// primaries the shares are 0.8530, 0.8599 and 0.6556: there the second
/// colour is the peak, and it is 0.0899 from the third. Nine frames keep
/// the first and the third colour more than 66 ms apart, so the Trace
/// Center 2024 proposal passes, and every change moves two components.
#[test]
fn a_gradual_display_p3_flash_counts_on_the_share_of_its_own_primaries() {
    let cycle = [[70, 0, 33]]
        .into_iter()
        .chain([[70, 34, 0]; 9])
        .chain([[35, 27, 0]])
        .chain([[70, 34, 0]; 9]);
    let definition =
        Video::full_frame((120, 1), cycle.cycle().take(8 * 20 + 1).collect()).definition();
    assert_eq!(
        found_on(&definition, Primaries::P3D65),
        ([Fail, Pass, Fail, Fail, Fail, Fail], vec![Red])
    );
}

// What the state of the second red test adds to a result. It judges red
// flashes alone, and its findings join those of the own test: a frame fails
// when it fails under either (ADR 0334).

/// The result of each rule set on `definition` read with `primaries`.
fn results_in(definition: &VideoDefinition, primaries: Primaries) -> Vec<RuleSetResult> {
    let colour = ColourDescription {
        primaries,
        ..colour_of(definition.colour_encoding)
    };
    analyse_as(ViewingCondition::Default, definition, colour, &RULE_SETS).results
}

/// A grey has the same luminance in every set of primaries and is no red
/// under either test, so a video of greys has the findings, the warnings
/// and the counts it has in BT.709 primaries. At 15 frames per second these
/// greys use the relaxed tier of the NHK/JBA guideline under one reading of
/// luminance transitions and break it under the other, which leaves no
/// warning of the tier (ADR 0325). The second red test must not bring one
/// back.
#[test]
fn greys_have_the_findings_they_have_in_bt709_primaries() {
    let codes: [u16; 23] = [
        0, 69, 97, 69, 118, 0, 0, 108, 108, 0, 0, 108, 108, 0, 0, 108, 108, 108, 0, 97, 85, 0, 149,
    ];
    let greys = codes.map(|code| [code; 3]).to_vec();
    let definition = Video::full_frame((15, 1), greys).definition();
    let in_bt709 = results_in(&definition, Primaries::Bt709);
    // No rule set has a warning of the tier in BT.709 primaries.
    for result in &in_bt709 {
        assert!(
            result
                .warnings
                .iter()
                .all(|warning| warning.kind != WarningKind::RelaxedTier),
            "{}",
            result.rule_set.standard
        );
    }
    for primaries in [
        Primaries::Bt601Line625,
        Primaries::P3D65,
        Primaries::P3Cinema,
        Primaries::Bt2020,
    ] {
        for (found, expected) in results_in(&definition, primaries).iter().zip(&in_bt709) {
            let standard = expected.rule_set.standard;
            assert_eq!(found.verdict, expected.verdict, "{primaries:?} {standard}");
            assert_eq!(
                found.failures, expected.failures,
                "{primaries:?} {standard}"
            );
            assert_eq!(
                found.warnings, expected.warnings,
                "{primaries:?} {standard}"
            );
            assert_eq!(
                found.transition_counts, expected.transition_counts,
                "{primaries:?} {standard}"
            );
        }
    }
}

// Three colours of 10-bit narrow-range PQ in BT.2020 primaries, at 76.69,
// 76.36 and 77.35 cd/m2, so no change between them is a luminance
// transition. `OWN_RED` is a saturated red under both tests (shares 0.9530
// and 1.0578), `BT709_RED` under the BT.709 test alone (0.7030 and 0.8288),
// and `BLUE` under neither. `OWN_RED` and `BT709_RED` are 0.20000012 apart,
// so the own test alone counts a change between them. `BT709_RED` and
// `BLUE` are 0.4432 apart, and the BT.709 test alone counts a change
// between them.
const OWN_RED: [u16; 3] = [600, 300, 300];
const BT709_RED: [u16; 3] = [544, 457, 311];
const BLUE: [u16; 3] = [64, 64, 748];

/// A frame of 192 by 108 pixels of that content on black at 30 frames per
/// second. The pixels of `own` change between `BT709_RED` and `OWN_RED` at
/// each frame of `own_changes`, and the pixels of `in_bt709` between `BLUE`
/// and `BT709_RED` at each of the frames 2 to 8.
fn two_blocks(
    own: impl Fn(u32, u32) -> bool,
    own_changes: &[usize],
    in_bt709: impl Fn(u32, u32) -> bool,
) -> VideoDefinition {
    VideoDefinition {
        bit_depth: 10,
        colour_encoding: ColourEncoding::Bt2100Pq,
        background: [64, 64, 64],
        ..layered(
            (30, 1),
            vec![
                (
                    mask(192, 108, own),
                    toggling(BT709_RED, OWN_RED, own_changes, 14),
                ),
                (
                    mask(192, 108, in_bt709),
                    toggling(BLUE, BT709_RED, &[2, 3, 4, 5, 6, 7, 8], 14),
                ),
            ],
        )
    }
}

/// The Trace Center 2024 proposal shows one focus per failure. Its window
/// is 42 by 42 pixels on this frame. A block of 21 by 21 pixels, 441,
/// flashes under the own test alone, and one of 22 by 22, 484, under the
/// BT.709 test alone. Where both begin at one frame, the focus is the one
/// that holds more pixels, the block of 484. Where the own test begins a
/// frame earlier, the focus is its block, the first reported frame's. The
/// area is the larger of the two readings and the bounds hold both.
#[test]
fn a_trace_focus_is_the_denser_of_the_two_red_tests_at_the_first_frame() {
    let left = |x: u32, y: u32| (10..31).contains(&x) && (10..31).contains(&y);
    let right = |x: u32, y: u32| (130..152).contains(&x) && (60..82).contains(&y);
    for (own_changes, start, focus) in [
        (
            [2, 3, 4, 5, 6, 7, 8],
            8,
            Bounds {
                left: 110,
                top: 40,
                right: 152,
                bottom: 82,
            },
        ),
        (
            [1, 2, 3, 4, 5, 6, 7],
            7,
            Bounds {
                left: 0,
                top: 0,
                right: 42,
                bottom: 42,
            },
        ),
    ] {
        let definition = two_blocks(left, &own_changes, right);
        let trace = &analyse(&definition, &[TRACE_2024]).results[0];
        assert_eq!(trace.failures.len(), 1);
        let failure = &trace.failures[0];
        assert_eq!(failure.kind, Red);
        assert_eq!(failure.start.frame, start);
        assert_eq!(failure.area_pixels, 484);
        assert_eq!(
            failure.bounds,
            Bounds {
                left: 10,
                top: 10,
                right: 152,
                bottom: 82
            }
        );
        assert_eq!(failure.focus, Some(focus));
    }
}

/// WCAG 2.3.1 measures the flash area in a window of 35 by 26 pixels on
/// this frame and names the first window in row order that holds the
/// largest area. Two blocks of 20 by 15 pixels, 300 each, on the same rows:
/// the right one flashes under the own test alone, the left one under the
/// BT.709 test alone. Both readings have an area of 300, and the failure
/// names the window of the left block.
#[test]
fn a_window_tie_between_the_two_red_tests_goes_to_the_first_in_row_order() {
    let left = |x: u32, y: u32| (10..30).contains(&x) && (30..45).contains(&y);
    let right = |x: u32, y: u32| (130..150).contains(&x) && (30..45).contains(&y);
    let definition = two_blocks(right, &[2, 3, 4, 5, 6, 7, 8], left);
    let wcag = &analyse(&definition, &[WCAG_2_3_1]).results[0];
    assert_eq!(wcag.failures.len(), 1);
    let failure = &wcag.failures[0];
    assert_eq!(failure.kind, Red);
    assert_eq!(failure.area_pixels, 300);
    assert_eq!(
        failure.window,
        Some(Bounds {
            left: 0,
            top: 19,
            right: 35,
            bottom: 45
        })
    );
    assert_eq!(
        failure.bounds,
        Bounds {
            left: 10,
            top: 30,
            right: 150,
            bottom: 45
        }
    );
}

/// On content with two red tests the count timelines of a result come
/// luminance, red, then scene changes, whichever red test counted the red
/// transitions. One cut from black to
/// `BT709_RED` is a luminance transition, a scene change under the NHK/JBA
/// guideline and a red transition under the BT.709 test alone.
#[test]
fn a_red_count_of_the_bt709_test_comes_before_the_scene_changes() {
    let mut colours = vec![[64, 64, 64]; 5];
    colours.resize(10, BT709_RED);
    let definition = Video {
        bit_depth: 10,
        colour_encoding: ColourEncoding::Bt2100Pq,
        background: [64, 64, 64],
        ..Video::full_frame((25, 1), colours)
    }
    .definition();
    let result = &analyse(&definition, &[NHK_JBA_2020]).results[0];
    let mut kinds = Vec::new();
    for stretch in &result.transition_counts {
        if !kinds.contains(&stretch.kind) {
            kinds.push(stretch.kind);
        }
    }
    assert_eq!(
        kinds,
        [CountKind::Luminance, CountKind::Red, CountKind::SceneChange]
    );
}

/// On a stated screen the windows of the other fields join too, and the
/// counts keep that order. On 192 by 108 pixels of Display P3 for a screen
/// of 509 by 286 mm seen from 711 mm, WCAG measures 47 by 36 pixels and also
/// 37 by 47. A block of 32 by 32 pixels changes between black and
/// (140, 60, 60), a red under the BT.709 test alone, and a full-height
/// column 10 pixels wide between black and white. The column covers 360
/// pixels of the first window and 470 of the second. Only the second field
/// counts luminance flashes, and only the BT.709 test counts red ones.
#[test]
fn the_counts_of_another_field_come_luminance_then_red() {
    let changes = [2, 3, 4, 5, 6, 7, 8];
    let definition = layered(
        (30, 1),
        vec![
            (
                mask(192, 108, |x, y| x < 32 && y < 32),
                toggling([0, 0, 0], [140, 60, 60], &changes, 14),
            ),
            (
                mask(192, 108, |x, _| (150..160).contains(&x)),
                toggling([0, 0, 0], [255, 255, 255], &changes, 14),
            ),
        ],
    );
    let colour = ColourDescription {
        primaries: Primaries::P3D65,
        ..colour_of(ColourEncoding::Srgb)
    };
    let stated = ViewingCondition::stated(Screen::millimetres(509, 286), Length::millimetres(711))
        .expect("a screen and a distance");
    let result = &analyse_as(stated, &definition, colour, &[WCAG_2_3_1]).results[0];
    let size = |window: Window| (window.width, window.height, window.field_pixels());
    assert_eq!(result.window.map(size), Some((47, 36, 1_646)));
    assert_eq!(
        result
            .other_windows
            .iter()
            .copied()
            .map(size)
            .collect::<Vec<_>>(),
        [(37, 47, 1_733)]
    );
    let mut kinds = Vec::new();
    for stretch in &result.transition_counts {
        if !kinds.contains(&stretch.kind) {
            kinds.push(stretch.kind);
        }
    }
    assert_eq!(kinds, [CountKind::Luminance, CountKind::Red]);
}

/// A failure that the BT.709 test alone finds rests on the reading of the
/// red share in BT.709 primaries: read in the content's own primaries alone
/// it is gone, and a result says so (ADR 0165). Display P3 (140, 60, 60) is
/// a saturated red in BT.709 primaries only. (150, 20, 20) is one in its
/// own primaries too, with shares of 0.9561 and 1.0119 at 15.0 cd/m2, and
/// its failure stays under that reading.
#[test]
fn a_failure_of_the_bt709_test_alone_rests_on_that_reading() {
    for (red, rests_on_it) in [([140, 60, 60], true), ([150, 20, 20], false)] {
        let definition = Video::full_frame(
            (25, 1),
            toggling([0, 0, 0], red, &[2, 3, 4, 5, 6, 7, 8], 40),
        )
        .definition();
        for result in results_in(&definition, Primaries::P3D65) {
            let standard = result.rule_set.standard;
            assert_ne!(result.failures.len(), 0, "{standard}");
            for failure in &result.failures {
                assert_eq!(failure.kind, Red, "{standard}");
                let rests_on_the_reading = result
                    .rests_on(failure.lenient)
                    .any(|interpretation| interpretation.id == IN_BT709_PRIMARIES);
                assert_eq!(rests_on_the_reading, rests_on_it, "{standard}");
            }
            if rests_on_it {
                assert_eq!(result.verdict_under_lenient_readings, Pass, "{standard}");
            }
        }
    }
}
