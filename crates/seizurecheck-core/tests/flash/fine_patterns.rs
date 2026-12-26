//! WCAG's exception for fine, balanced patterns. The definition of the
//! thresholds names "white noise or an alternating checkerboard pattern with
//! squares smaller than 0.1 degree". seizurecheck drops a transition under WCAG
//! when no square of 0.1 degree around it changes in one direction and the
//! rising and falling transitions near it are in balance, see
//! `docs/adr/0055-wcag-fine-balanced-patterns-by-a-block-and-balance-test.md`.
//!
//! At 1920 by 1080 pixels 0.1 degree is 3.41 pixels: squares of up to 3
//! pixels are fine, and squares of 4 pixels are not. The expected verdicts
//! of the noise tests come from a model of the test in another language,
//! run outside this code base.

use seizurecheck_core::analysis::{Analysis, Verdict};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{ITU_R_BT1702_3, RuleSet, RuleSetId, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::VideoDefinition;

use crate::support::{self, BLACK, Fail, Pass, WHITE, analyse, swapping, verdicts, verdicts_of};

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;

/// ITU-R BT.1702-3 and WCAG, in that order. Without the exception the two
/// agree on a pattern that covers the whole frame.
const ITU_R_AND_WCAG: [RuleSet; 2] = [ITU_R_BT1702_3, WCAG_2_3_1];

/// A checkerboard with squares of `side` pixels that swap black and white.
fn checkerboard(side: u32) -> VideoDefinition {
    support::checkerboard(BLACK, WHITE, side)
}

/// Vertical bars of `width` pixels.
fn bars(width: u32) -> VideoDefinition {
    swapping(BLACK, WHITE, move |column, _| {
        (column / width).is_multiple_of(2)
    })
}

fn itu_r_and_wcag(definition: &VideoDefinition) -> [Verdict; 2] {
    verdicts_of(ViewingCondition::Default, definition, &ITU_R_AND_WCAG)
}

#[test]
fn checkerboards_with_squares_of_1_to_3_pixels_do_not_count_under_wcag() {
    for side in [1, 2, 3] {
        assert_eq!(
            itu_r_and_wcag(&checkerboard(side)),
            [Fail, Pass],
            "squares of {side} pixels"
        );
    }
}

#[test]
fn checkerboards_with_squares_of_4_and_5_pixels_count_in_full() {
    for side in [4, 5] {
        assert_eq!(
            itu_r_and_wcag(&checkerboard(side)),
            [Fail, Fail],
            "squares of {side} pixels"
        );
    }
}

#[test]
fn only_wcag_has_the_exception() {
    // Half of every Trace window rises in step, and half of it falls.
    assert_eq!(verdicts(&checkerboard(2)), [Fail, Fail, Pass, Fail, Fail]);
}

#[test]
fn bars_behave_as_the_decision_record_says() {
    // Bars of 1 and 3 pixels are in balance in every box of 6 pixels. Bars
    // of 2 pixels are in balance in every second column only, which keeps
    // half the frame. Bars of 4 pixels hold squares of 0.1 degree.
    assert_eq!(itu_r_and_wcag(&bars(1)), [Fail, Pass]);
    assert_eq!(itu_r_and_wcag(&bars(2)), [Fail, Fail]);
    assert_eq!(itu_r_and_wcag(&bars(3)), [Fail, Pass]);
    assert_eq!(itu_r_and_wcag(&bars(4)), [Fail, Fail]);
}

/// A pattern that repeats a tile of six by six pixels over the frame. The
/// pixels marked `#` start white and the others black, and the two swap.
/// Every box of six by six pixels holds each pixel of the tile once, so it
/// has as many falling transitions as the tile has `#` and as many rising
/// ones as it has `.`, or the other way round.
fn tiles(tile: [&'static str; 6]) -> VideoDefinition {
    swapping(WHITE, BLACK, move |column, row| {
        tile[row as usize % 6].as_bytes()[column as usize % 6] == b'#'
    })
}

#[test]
fn a_pattern_is_balanced_when_its_directions_differ_by_a_quarter_or_less() {
    // Every row of the tiles has a `#` in each run of four pixels, so no
    // square of four by four pixels changes in one direction.
    //
    // 14 and 22 of 36 transitions: they differ by 8, less than a quarter of
    // 36. The pattern is balanced and does not count. The boxes of the
    // pixels at the edge of the frame are cut off and not in balance, and
    // those pixels are too few to fail.
    let balanced = tiles(["##.#..", ".#..#.", "..#..#", "##.#..", ".#..#.", "..#..#"]);
    assert_eq!(itu_r_and_wcag(&balanced), [Fail, Pass]);
    // 13 and 23: they differ by 10, more than a quarter of 36, so every
    // transition counts.
    let unbalanced = tiles(["##.#..", ".#..#.", "..#..#", "#..#..", ".#..#.", "..#..#"]);
    assert_eq!(itu_r_and_wcag(&unbalanced), [Fail, Fail]);
}

#[test]
fn a_uniform_area_next_to_a_fine_pattern_still_counts() {
    // A checkerboard with squares of 2 pixels, and inside it a block of 341
    // by 65 pixels that changes as one: 22,165 pixels, more than a quarter
    // of the window.
    let in_block =
        |column: u32, row: u32| column.wrapping_sub(700) < 341 && row.wrapping_sub(500) < 65;
    let with_block = |block: bool| {
        swapping(BLACK, WHITE, move |column, row| {
            (block && in_block(column, row)) || (column / 2 + row / 2).is_multiple_of(2)
        })
    };
    assert_eq!(itu_r_and_wcag(&with_block(true)), [Fail, Fail]);
    assert_eq!(itu_r_and_wcag(&with_block(false)), [Fail, Pass]);
}

fn interpretation_ids(analysis: &Analysis, id: RuleSetId) -> Vec<&'static str> {
    analysis
        .result(id)
        .expect("a selected rule set")
        .interpretations
        .iter()
        .map(|interpretation| interpretation.id)
        .collect()
}

#[test]
fn a_verdict_that_dropped_a_fine_pattern_says_so() {
    const DROPPED: &str = "fine-balanced-patterns-do-not-count";
    let fine = analyse(&checkerboard(2), &ITU_R_AND_WCAG);
    assert!(interpretation_ids(&fine, RuleSetId::Wcag2_3_1).contains(&DROPPED));
    assert!(!interpretation_ids(&fine, RuleSetId::ItuRBt1702).contains(&DROPPED));
    // Squares of 4 pixels are kept, so the verdict did not rely on the
    // exception.
    let coarse = analyse(&checkerboard(4), &[WCAG_2_3_1]);
    assert!(!interpretation_ids(&coarse, RuleSetId::Wcag2_3_1).contains(&DROPPED));
}

/// Whether the pixel `index` of frame `frame` of the noise is white: one bit
/// of the `SplitMix64` mix of the two numbers, so every run and the model
/// outside this code base see the same noise.
pub fn noise(frame: u64, index: u64) -> bool {
    let mut mixed = ((frame << 32) + index).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    mixed ^= mixed >> 30;
    mixed = mixed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed ^= mixed >> 27;
    mixed = mixed.wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^= mixed >> 31;
    mixed & 1 == 1
}

/// The analysis of 1920 by 1080 frames of black and white pixels at 30
/// frames per second against `rule_sets`. `white` says for a frame and a
/// pixel, counted in row order, whether the pixel is white.
pub fn analysis_of_frames(
    frames: u64,
    white: impl Fn(u64, u64) -> bool,
    rule_sets: &[RuleSet],
) -> Analysis {
    analysis_of_grey_frames_sized(
        WIDTH,
        HEIGHT,
        frames,
        move |frame, index| grey_of(white(frame, index)),
        rule_sets,
    )
}

/// The same for frames of `width` by `height` grey pixels: `code` gives the
/// value of a frame's pixel from 0 for black to 255 for white.
pub fn analysis_of_grey_frames_sized(
    width: u32,
    height: u32,
    frames: u64,
    code: impl Fn(u64, u64) -> u16,
    rule_sets: &[RuleSet],
) -> Analysis {
    // Through the helper, so that this large analysis waits for its share
    // of the memory the tests hold at once.
    support::analyse_frames(
        ViewingCondition::Default,
        grey_frames_sized(width, height, frames, code),
        rule_sets,
    )
}

/// The value of a white pixel and of a black one.
pub fn grey_of(white: bool) -> u16 {
    if white { WHITE[0] } else { BLACK[0] }
}

/// `frames` frames of `width` by `height` black and white pixels at 30
/// frames per second, of which `white` says for a frame and a pixel, counted
/// in row order, whether the pixel is white.
pub fn frames_sized(
    width: u32,
    height: u32,
    frames: u64,
    white: impl Fn(u64, u64) -> bool,
) -> impl Iterator<Item = Frame> {
    grey_frames_sized(width, height, frames, move |frame, index| {
        grey_of(white(frame, index))
    })
}

/// `frames` frames of `width` by `height` grey pixels at 30 frames per
/// second, of which `code` gives for a frame and a pixel, counted in row
/// order, the value from 0 for black to 255 for white.
pub fn grey_frames_sized(
    width: u32,
    height: u32,
    frames: u64,
    code: impl Fn(u64, u64) -> u16,
) -> impl Iterator<Item = Frame> {
    let format = FrameFormat {
        width,
        height,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::Srgb,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
        field_order: FieldOrder::Progressive,
    };
    let time_base = TimeBase::new(1, 30).expect("a time base");
    (0..frames).map(move |frame| {
        let samples = (0..u64::from(width * height))
            .flat_map(|index| [code(frame, index); 3])
            .collect();
        let timestamp = Timestamp {
            pts: i64::try_from(frame).expect("a small frame number"),
            time_base,
        };
        Frame::new(format, timestamp, Pixels::PackedRgb(samples)).expect("a valid frame")
    })
}

/// The verdicts of ITU-R BT.1702-3 and WCAG on such frames.
fn verdicts_on_frames(frames: u64, white: impl Fn(u64, u64) -> bool) -> [Verdict; 2] {
    let analysis = analysis_of_frames(frames, white, &ITU_R_AND_WCAG);
    [analysis.results[0].verdict, analysis.results[1].verdict]
}

#[test]
fn noise_that_inverts_at_every_frame_passes_under_wcag() {
    // Every pixel changes at every frame from frame 1 to frame 7. In the
    // model 13.4% of the pixels keep their transitions, and the fullest
    // window holds 12,645 of them, where 21,825 would fail.
    let white = |frame: u64, index: u64| {
        let inverted = frame.min(7) % 2 == 1;
        noise(0, index) != inverted
    };
    assert_eq!(verdicts_on_frames(10, white), [Fail, Pass]);
}

#[test]
fn noise_that_inverts_at_every_frame_passes_under_wcag_at_720_lines() {
    // A box of 16 pixels that all change is out of balance by more than a
    // quarter when 11 or more of them go one way, a chance of 21.0%. Blocks
    // of 3 by 3 pixels that change alike by chance add a little: in the model
    // the fullest window counts 23.6%, just under the limit of 25%. Any lower
    // balance limit counts 10 of 16 too, a chance of 45.4%, and fails.
    let frames = grey_frames_sized(1280, 720, 10, |frame, index| {
        grey_of(noise(0, index) != (frame.min(7) % 2 == 1))
    });
    let analysis = support::analyse_frames(ViewingCondition::Default, frames, &ITU_R_AND_WCAG);
    let verdicts = [0, 1].map(|index| analysis.results[index].verdict);
    assert_eq!(verdicts, [Fail, Pass]);
}

#[test]
fn new_noise_in_every_frame_passes_under_wcag() {
    // 40 frames of noise. In the model a pixel sees up to 17 admitted runs
    // in a second, and the fullest window holds 3,350 pixels with seven or
    // more, where 21,825 would fail. Without the exception 2,072,224 of the
    // 2,073,600 pixels see seven or more.
    assert_eq!(verdicts_on_frames(40, noise), [Fail, Pass]);
}
