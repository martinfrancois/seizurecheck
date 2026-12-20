//! A flash on an object that moves across the frame.
//!
//! An object that flashes while it moves lights each pixel for a few frames
//! only, so the count of each pixel can miss it, although a third of the
//! frame flashes more than three times within a second. The analysis also
//! links the changes of the whole frame: a change goes on from an opposite one
//! before it when more than half of each lies in the other, in place or
//! where the object has moved to since, see
//! `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md`.
//!
//! Every frame of these tests is black, white and grey, so each change of a
//! pixel between two of them is a transition.

use core::num::NonZeroUsize;

use seizurecheck_core::analysis::{Failure, Limit, RuleSetResult, Verdict, WarningKind};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{
    ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSet, TRACE_2024,
    WCAG_2_3_1,
};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{
    FRAME_RATES, Layer, Mask, Rational, VideoDefinition, variable_frame_times,
};

use crate::support::{
    BLACK, Fail, Pass, WHITE, analyse, analyse_frames, analyse_frames_on_threads, colour_of, grey,
    rendered,
};

/// The rule sets that measure the whole frame.
const WHOLE_FRAME: [RuleSet; 4] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391, NHK_JBA_2020];

/// Those of them that allow no more than three flashes in a second.
const STRICT: [RuleSet; 3] = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391];

const THIRTY: (u32, u32) = (30, 1);

/// A video of `frames` frames, each with the colour `colour` gives for a
/// frame, a column and a row.
pub fn video(
    size: (u32, u32),
    frame_rate: (u32, u32),
    frames: u32,
    colour: impl Fn(u32, u32, u32) -> [u16; 3],
) -> VideoDefinition {
    video_over(|_, _| BLACK, size, frame_rate, frames, colour)
}

/// [`video`] drawn over a still picture, given by column and row, so that it
/// takes a layer only for what differs from that.
fn video_over(
    ground: impl Fn(u32, u32) -> [u16; 3],
    (width, height): (u32, u32),
    (numerator, denominator): (u32, u32),
    frames: u32,
    colour: impl Fn(u32, u32, u32) -> [u16; 3],
) -> VideoDefinition {
    // One layer for each colour that `shown` gives.
    let layers_of = |shown: &dyn Fn(u32, u32) -> Option<[u16; 3]>, drawn: Vec<bool>| {
        let picture: Vec<Option<[u16; 3]>> = (0..height)
            .flat_map(|row| (0..width).map(move |column| shown(column, row)))
            .collect();
        let mut colours: Vec<[u16; 3]> = picture.iter().copied().flatten().collect();
        colours.sort_unstable();
        colours.dedup();
        let layer = |shown| Layer {
            mask: Mask::new(
                width,
                height,
                picture.iter().map(|&at| at == Some(shown)).collect(),
            )
            .expect("one value per pixel"),
            colours: drawn.iter().map(|&drawn| drawn.then_some(shown)).collect(),
        };
        colours.into_iter().map(layer).collect::<Vec<_>>()
    };
    let ground = |column, row| Some(ground(column, row));
    let mut layers = layers_of(&ground, (0..frames).map(|_| true).collect());
    for frame in 0..frames {
        let differs = |column, row| {
            Some(colour(frame, column, row)).filter(|&shown| Some(shown) != ground(column, row))
        };
        for next in layers_of(&differs, (0..=frame).map(|at| at == frame).collect()) {
            // A picture that stays for several frames takes one layer.
            let last = layers.iter_mut().find(|layer| {
                layer.mask == next.mask && layer.colours.last() == next.colours.last()
            });
            match last {
                Some(layer) => layer.colours.extend(&next.colours[layer.colours.len()..]),
                None => layers.push(next),
            }
        }
    }
    VideoDefinition {
        width,
        height,
        bit_depth: 8,
        colour_encoding: seizurecheck_testgen::ColourEncoding::Srgb,
        frame_rate: Rational {
            numerator,
            denominator,
        },
        lead_in: 0,
        background: BLACK,
        layers,
    }
}

fn verdicts<const N: usize>(
    definition: &VideoDefinition,
    rule_sets: &[RuleSet; N],
) -> [Verdict; N] {
    let results = analyse(definition, rule_sets).results;
    core::array::from_fn(|index| results[index].verdict)
}

/// The failures for flashes that move.
fn moving(result: &RuleSetResult) -> Vec<&Failure> {
    result
        .failures
        .iter()
        .filter(|failure| failure.limit == Limit::MovingFlashes)
        .collect()
}

/// White on the frames whose number divided by two is even: a change every
/// second frame, 11 changes in 23 frames.
fn lit(frame: u32) -> bool {
    (frame / 2).is_multiple_of(2)
}

/// [`patch_at`] 30 frames per second, which takes 0.77 s.
fn patch(width: u32, step: u32, colours: [[u16; 3]; 3]) -> VideoDefinition {
    patch_at(THIRTY, width, step, colours)
}

/// 1,000 by 4 pixels, 23 frames. A patch of `width` columns shows `one` and `other` in turn, as [`lit`] says, on
/// `ground`, with its left edge `step` columns further right on each frame.
fn patch_at(
    frame_rate: (u32, u32),
    width: u32,
    step: u32,
    [one, other, ground]: [[u16; 3]; 3],
) -> VideoDefinition {
    video((1000, 4), frame_rate, 23, |frame, column, _| {
        let left = frame * step;
        if !(left..left + width).contains(&column) {
            ground
        } else if lit(frame) {
            one
        } else {
            other
        }
    })
}

const VANISHING: [[u16; 3]; 3] = [WHITE, BLACK, BLACK];

/// The count of a flash that moves merges fast changes under ISO 9241-391, and its plain count
/// sees each pixel alone. So a fast burst that leaves each pixel within the limit passes with a
/// warning, see `docs/adr/0456-iso-counts-short-bursts-and-merges-fast-flashes.md`.
#[test]
fn a_fast_burst_that_moves_draws_the_warning_of_iso() {
    // 72 flashes a second. The patch lies over each pixel for five of the twelve frames.
    let burst = |step| {
        video((1000, 4), (144, 1), 12, move |frame, column, _| {
            let left = frame * step;
            if (left..left + 300).contains(&column) && frame % 2 == 0 {
                WHITE
            } else {
                BLACK
            }
        })
    };
    assert_eq!(
        verdicts(&burst(60), &[ITU_R_BT1702_3, ISO_9241_391]),
        [Fail, Pass]
    );
    let warnings = |step| {
        let analysis = analyse(&burst(step), &[ISO_9241_391]);
        let kinds = analysis.results[0]
            .warnings
            .iter()
            .map(|warning| warning.kind);
        kinds.collect::<Vec<_>>()
    };
    assert_eq!(warnings(60), [WarningKind::MovingFlash]);
    // Where it stands still, each pixel sees eleven changes.
    assert_eq!(verdicts(&burst(0), &[ISO_9241_391]), [Fail]);
    assert_eq!(warnings(0), []);
}

#[test]
fn a_patch_that_flashes_fails_where_it_stands_still() {
    // Both counts find it, and it is reported once.
    let analysis = analyse(&patch(300, 0, VANISHING), &WHOLE_FRAME);
    for result in &analysis.results {
        let id = result.rule_set.id.as_str();
        assert_eq!(result.verdict, Fail, "{id}");
        assert_eq!(moving(result), Vec::<&Failure>::new(), "{id}");
    }
}

#[test]
fn a_patch_that_flashes_fails_when_it_moves_its_width_in_ten_frames() {
    // 30 columns a frame: a pixel lies under the patch for 10 frames and
    // sees at most 6 transitions there, the arrival, four changes and the
    // departure. The patch covers 30% of the frame on every frame.
    let analysis = analyse(&patch(300, 30, VANISHING), &WHOLE_FRAME);
    for result in &analysis.results {
        let id = result.rule_set.id.as_str();
        let [failure] = result.failures.as_slice() else {
            panic!("{id}: {:#?}", result.failures);
        };
        assert_eq!(failure.limit, Limit::MovingFlashes, "{id}");
        assert_eq!(
            (failure.area_pixels, failure.region_pixels),
            (1200, 4000),
            "{id}"
        );
        assert_eq!(failure.balanced_transitions, None, "{id}");
        // The verdict says that it takes a flash that moves for one flash.
        let named: Vec<_> = result
            .rests_on(failure.lenient)
            .map(|interpretation| interpretation.id)
            .collect();
        assert_eq!(named, ["a-flash-that-moves-counts"], "{id}");
        assert_eq!(result.verdict_under_lenient_readings, Pass, "{id}");
    }
}

#[test]
fn the_failure_begins_at_the_change_that_breaks_the_limit() {
    // The changes come at frames 2, 4, 6 and so on. The seventh is at frame
    // 14, the eleventh, which breaks the relaxed tier of the NHK/JBA
    // guideline, at frame 22.
    let analysis = analyse(&patch(300, 30, VANISHING), &WHOLE_FRAME);
    let starts: Vec<_> = analysis
        .results
        .iter()
        .map(|result| result.failures[0].start.frame)
        .collect();
    assert_eq!(starts, [14, 14, 14, 22]);
}

#[test]
fn a_lit_sheet_that_shows_the_same_frames_gets_the_same_verdict() {
    // A sheet of 300 columns with bands eight rows high, white and black in
    // turn. It moves 30 columns to the right and four rows up on each frame,
    // under steady light. The frame shows four of its rows.
    let sheet = video((1000, 4), THIRTY, 23, |frame, column, row| {
        let left = frame * 30;
        let band = (row + 4 * frame) / 8;
        if (left..left + 300).contains(&column) && band.is_multiple_of(2) {
            WHITE
        } else {
            BLACK
        }
    });
    let flash = patch(300, 30, VANISHING);
    let frames = |definition| rendered(definition, colour_of(flash.colour_encoding));
    assert!(frames(&sheet).eq(frames(&flash)));
    assert_eq!(verdicts(&sheet, &WHOLE_FRAME), [Fail; 4]);
}

#[test]
fn a_moving_flash_over_a_quarter_of_the_frame_passes_and_over_more_fails() {
    // The area is one frame's pixels, which the rate cannot change. So one other rate is enough.
    for rate in [THIRTY, (25, 1)] {
        let shown = |width| {
            let definition = patch_at(rate, width, 30, VANISHING);
            verdicts(&definition, &WHOLE_FRAME)
        };
        assert_eq!(shown(250), [Pass; 4], "{rate:?}");
        assert_eq!(shown(251), [Fail; 4], "{rate:?}");
    }
}

#[test]
fn a_moving_object_that_stays_visible_fails_when_it_flashes() {
    // White and dark grey on black, and white and light grey on dark grey.
    for colours in [[WHITE, grey(90), BLACK], [WHITE, grey(150), grey(60)]] {
        assert_eq!(
            verdicts(&patch(300, 30, colours), &WHOLE_FRAME),
            [Fail; 4],
            "{colours:?}"
        );
    }
}

#[test]
fn an_object_that_moves_without_flashing_passes() {
    for step in [10, 30, 60] {
        let steady = patch(300, step, [WHITE, WHITE, BLACK]);
        assert_eq!(verdicts(&steady, &WHOLE_FRAME), [Pass; 4], "{step}");
    }
}

#[test]
fn a_moving_flash_that_is_partly_hidden_fails() {
    // Bars of 10 columns, 40 apart, hide a fifth of the patch and leave 32%
    // of the frame. A pixel lies under the patch for 10 frames.
    let behind_bars = video((1000, 4), THIRTY, 23, |frame, column, _| {
        let left = frame * 40;
        let covered = (left..left + 400).contains(&column) && column % 50 >= 10;
        if covered && lit(frame) { WHITE } else { BLACK }
    });
    assert_eq!(verdicts(&behind_bars, &STRICT), [Fail; 3]);
}

#[test]
fn an_object_that_moves_on_while_it_is_hidden_fails_where_its_movement_says_so() {
    // The patch covers 520 of 2,000 columns, 26% of the frame, and goes out
    // for two frames at a time. It comes back 270 columns from where it was
    // last seen, so it shares 48% with its last place. `left` gives its
    // left edge.
    let hidden = |left: fn(u32) -> u32| {
        video((2000, 4), THIRTY, 18, |frame, column, _| {
            let covered = (left(frame)..left(frame) + 520).contains(&column);
            if covered && lit(frame) { WHITE } else { BLACK }
        })
    };
    // It moves 90 columns on every frame, and so while it is seen too.
    let moves = hidden(|frame| 90 * frame);
    assert_eq!(verdicts(&moves, &STRICT), [Fail; 3]);
    // It stands still while it is seen, and jumps while it is hidden.
    let jumps = hidden(|frame| 270 * (frame / 4));
    assert_eq!(verdicts(&jumps, &STRICT), [Pass; 3]);
}

/// Seven lights of 600 columns that come on one after the other, each
/// `step` columns to the right of the last one, and go out before the next
/// one comes on.
fn in_turn(step: u32) -> VideoDefinition {
    video((2000, 4), THIRTY, 28, |frame, column, _| {
        let left = frame / 4 * step;
        // 600 of 2,000 columns, 30% of the frame.
        if frame % 4 >= 2 && (left..left + 600).contains(&column) {
            WHITE
        } else {
            BLACK
        }
    })
}

#[test]
fn lights_in_turn_pass_until_they_share_more_than_half() {
    // Two lights that follow each other share the given columns of their
    // 600. A pixel sees two transitions for each light over it, and at most
    // three lights share one.
    let shared = |columns: u32| verdicts(&in_turn(600 - columns), &WHOLE_FRAME);
    assert_eq!(shared(240), [Pass; 4]);
    assert_eq!(shared(300), [Pass; 4]);
    assert_eq!(shared(301), [Fail; 4]);
    assert_eq!(shared(400), [Fail; 4]);
}

#[test]
fn two_lights_far_apart_pass() {
    // Each light changes six times, and the two together twelve times.
    let two = video((1000, 4), THIRTY, 26, |frame, column, _| {
        let left = if (frame / 4).is_multiple_of(2) {
            0
        } else {
            500
        };
        let inside = (left..left + 300).contains(&column);
        if frame % 4 >= 2 && inside {
            WHITE
        } else {
            BLACK
        }
    });
    assert_eq!(verdicts(&two, &WHOLE_FRAME), [Pass; 4]);
}

#[test]
fn a_seventh_change_inside_one_second_fails_at_every_frame_rate() {
    // The object covers 600 of 2,000 columns and comes back 200 columns
    // further on after each time it is hidden, so no pixel sees more than
    // six changes. The seventh change comes `seventh` frames after the first.
    let shown = |rate: (u32, u32), seventh: u32| {
        let changes: Vec<u32> = (0..=6).map(|change| 1 + change * seventh / 6).collect();
        let definition = video((2000, 4), rate, seventh + 3, |frame, column, _| {
            let seen = changes.iter().filter(|&&change| change <= frame).count();
            let seen = u32::try_from(seen).expect("a few changes");
            let left = seen / 2 * 200;
            let inside = (left..left + 600).contains(&column);
            if seen % 2 == 1 && inside {
                WHITE
            } else {
                BLACK
            }
        });
        verdicts(&definition, &STRICT)
    };
    for rate in FRAME_RATES {
        let second = u32::try_from(rate.one_second).expect("a few frames");
        let rate = (rate.rate.numerator, rate.rate.denominator);
        assert_eq!(shown(rate, second), [Pass; 3], "{rate:?}");
        assert_eq!(shown(rate, second - 1), [Fail; 3], "{rate:?}");
    }
}

#[test]
fn a_seventh_change_inside_one_second_fails_at_uneven_frame_times() {
    // The object of the test above on a grid of milliseconds, with frames of
    // uneven length. The first change comes at 120 ms.
    let shown = |seventh: i64| {
        let changes: Vec<i64> = (0..=6).map(|change| 120 + change * seventh / 6).collect();
        let format = FrameFormat {
            width: 2000,
            height: 4,
            bit_depth: BitDepth::new(8).expect("8 bits"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let frames = variable_frame_times(&changes, 1_300)
            .into_iter()
            .map(|pts| {
                let seen = changes.iter().filter(|&&change| change <= pts).count();
                let left = seen / 2 * 200;
                let row = (0..2000).flat_map(|column| {
                    let inside = seen % 2 == 1 && (left..left + 600).contains(&column);
                    if inside { WHITE } else { BLACK }
                });
                let row: Vec<u16> = row.collect();
                let time_base = TimeBase::new(1, 1_000).expect("a time base");
                let at = Timestamp { pts, time_base };
                Frame::new(format, at, Pixels::PackedRgb(row.repeat(4))).expect("a frame")
            });
        let results = analyse_frames(ViewingCondition::Default, frames, &STRICT).results;
        STRICT.map(|rule_set| {
            let result = results
                .iter()
                .find(|result| result.rule_set.id == rule_set.id);
            result.expect("a selected rule set").verdict
        })
    };
    assert_eq!(shown(1_000), [Pass; 3]);
    assert_eq!(shown(999), [Fail; 3]);
}

#[test]
fn a_moving_flash_over_a_quarter_of_a_window_fails_and_a_column_less_passes() {
    // A patch `width` columns wide and as high as the whole cells of the
    // window, which moves 10 columns a frame. The window of WCAG stands for
    // 44,143 pixels here and holds 176 rows of whole cells. The patch has to
    // cover more than a quarter of it. The window of the Trace proposal is
    // 416 by 416 pixels, and a quarter is enough.
    let verdict = |size, height: u32, width: u32, rule_set| {
        let definition = video(size, THIRTY, 23, |frame, column, row| {
            let left = 10 * frame;
            let covered = (left..left + width).contains(&column) && row < height;
            if covered && lit(frame) { WHITE } else { BLACK }
        });
        let result = &analyse(&definition, &[rule_set]).results[0];
        for failure in &result.failures {
            assert_eq!(failure.limit, Limit::MovingFlashes);
            let placed = failure.window.expect("the place of the window");
            let window = result.window.expect("a rule set with a window");
            let size = (placed.right - placed.left, placed.bottom - placed.top);
            assert_eq!(size, (window.width, window.height));
        }
        result.verdict
    };
    // 63 * 176 = 11,088 pixels, over 44,143 / 4 = 11,035.75.
    assert_eq!(verdict((1024, 768), 176, 62, WCAG_2_3_1), Pass);
    assert_eq!(verdict((1024, 768), 176, 63, WCAG_2_3_1), Fail);
    // 104 * 416 = 416 * 416 / 4.
    assert_eq!(verdict((1920, 1080), 416, 103, TRACE_2024), Pass);
    assert_eq!(verdict((1920, 1080), 416, 104, TRACE_2024), Fail);
}

#[test]
fn small_objects_that_flash_in_opposite_step_pass_when_they_move() {
    // Two patches side by side, each over 20% of the frame, of which one is
    // lit while the other is dark. Neither is over the area limit, and as
    // much brightens as darkens on each frame. This is a limit of the count,
    // see `docs/what-a-pass-does-not-cover.md`.
    let both = |step: u32| {
        video((1000, 4), THIRTY, 20, |frame, column, _| {
            let left = step * frame;
            let first = (left..left + 200).contains(&column);
            let second = (left + 200..left + 400).contains(&column);
            if (first && lit(frame)) || (second && !lit(frame)) {
                WHITE
            } else {
                BLACK
            }
        })
    };
    assert_eq!(verdicts(&both(0), &STRICT), [Fail; 3]);
    assert_eq!(verdicts(&both(30), &STRICT), [Pass; 3]);
}

/// 640 by 360 pixels and 70 frames at 30 frames per second: a disc 220 pixels
/// wide that flashes and moves 24 columns and four rows a frame for 20
/// frames, over grey stripes that stand still. It comes again from frame 50
/// on. A pixel lies under it for ten frames at most.
fn flashing_disc() -> VideoDefinition {
    let stripes = |column: u32, _| {
        grey(if (column / 40).is_multiple_of(2) {
            60
        } else {
            70
        })
    };
    video_over(stripes, (640, 360), THIRTY, 70, |frame, column, row| {
        let shown = frame % 50;
        let across = i64::from(column) - 100 - i64::from(24 * shown);
        let down = i64::from(row) - 120 - i64::from(4 * shown);
        if shown >= 20 || across * across + down * down >= 110 * 110 {
            stripes(column, row)
        } else if lit(shown) {
            WHITE
        } else {
            BLACK
        }
    })
}

#[test]
fn a_small_moving_flash_fails_the_rule_sets_that_measure_a_window() {
    // The disc covers 16.5% of the frame, and more than a quarter of the
    // window of WCAG and of the Trace proposal.
    let analysis = analyse(&flashing_disc(), &RULE_SETS);
    for result in &analysis.results {
        let windowed = [WCAG_2_3_1.id, TRACE_2024.id].contains(&result.rule_set.id);
        let expected = if windowed { Fail } else { Pass };
        let id = result.rule_set.id.as_str();
        assert_eq!(result.verdict, expected, "{id}");
        assert_eq!(!moving(result).is_empty(), windowed, "{id}");
    }
}

#[test]
fn a_moving_flash_gives_the_same_result_alone_together_and_on_any_threads() {
    let definition = flashing_disc();
    let on = |rule_sets: &[RuleSet], threads: usize| {
        analyse_frames_on_threads(
            ViewingCondition::Default,
            rendered(&definition, colour_of(definition.colour_encoding)),
            rule_sets,
            NonZeroUsize::new(threads).expect("at least one thread"),
        )
        .results
    };
    let together = on(&RULE_SETS, 1);
    for threads in [2, 5] {
        assert_eq!(on(&RULE_SETS, threads), together, "{threads} threads");
    }
    for (rule_set, result) in RULE_SETS.iter().zip(&together) {
        for threads in [1, 3] {
            let alone = on(&[*rule_set], threads);
            assert_eq!(
                alone.as_slice(),
                core::slice::from_ref(result),
                "{threads} threads"
            );
        }
    }
}
