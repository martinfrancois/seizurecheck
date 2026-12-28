//! Rule 1 (3) on an object that flashes while it moves. No pixel sees enough
//! of it, so the count over the whole frame finds it, see
//! `docs/adr/0465-a-flash-that-moves-is-counted-over-the-whole-frame.md`. The
//! relaxed tier allows it no more than a flash that stands still:
//! `docs/adr/0600-a-flash-that-moves-uses-the-relaxed-tier-only-within-all-its-limits.md`.

use seizurecheck_core::analysis::{Failure, Limit, RuleSetResult, Verdict, WarningKind};
use seizurecheck_core::rule_set::NHK_JBA_2020;
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use super::{GENTLE_BRIGHT, GENTLE_DARK, THIRTY, result};
use crate::moving_flashes::{video, video_over};
use crate::support::{BLACK, RED, WHITE, analyse_from, grey, the_same_at_30_and_25};

/// The columns of the frame, and of the object that moves across it.
const COLUMNS: u32 = 1000;
const OBJECT: u32 = 300;

/// `frames` frames of [`COLUMNS`] by 4 pixels. The object moves 30 columns on
/// each frame, and comes in again on the left where it leaves on the right.
/// So each pixel lies under it for 10 frames out of 33. `colour` gives what
/// the object shows, by frame and column of the object, on `ground`.
fn object(
    frame_rate: (u32, u32),
    frames: u32,
    ground: [u16; 3],
    colour: impl Fn(u32, u32) -> [u16; 3],
) -> VideoDefinition {
    let still = |_, _| ground;
    video_over(
        still,
        (COLUMNS, 4),
        frame_rate,
        frames,
        |frame, column, _| {
            let along = (column + COLUMNS - frame * 30 % COLUMNS) % COLUMNS;
            if along < OBJECT {
                colour(frame, along)
            } else {
                ground
            }
        },
    )
}

/// Whether the object is lit: it is dark at first, and changes at each frame
/// of `changes`.
fn lit(changes: &[u32], frame: u32) -> bool {
    changes.iter().filter(|&&change| change <= frame).count() % 2 == 1
}

/// The object between `darker`, which the ground shows too, and `brighter`.
fn flashing(
    frame_rate: (u32, u32),
    changes: &[u32],
    darker: [u16; 3],
    brighter: [u16; 3],
) -> VideoDefinition {
    let frames = changes.last().expect("a change") + 12;
    object(frame_rate, frames, darker, |frame, _| {
        if lit(changes, frame) {
            brighter
        } else {
            darker
        }
    })
}

/// The object between [`GENTLE_DARK`], which the ground shows too, and
/// [`GENTLE_BRIGHT`]. It moves `speed` columns on each frame up to its last
/// change, so slowly that much of the frame sees all changes of a second.
fn slow(speed: u32, changes: &[u32], frames: u32) -> VideoDefinition {
    let last = *changes.last().expect("a change");
    video_over(
        |_, _| GENTLE_DARK,
        (COLUMNS, 4),
        THIRTY,
        frames,
        |frame, column, _| {
            let left = frame.min(last) * speed;
            if (left..left + OBJECT).contains(&column) && lit(changes, frame) {
                GENTLE_BRIGHT
            } else {
                GENTLE_DARK
            }
        },
    )
}

/// Changes at every third frame from frame 3 to frame `last`: ten in a second
/// at 30 frames per second, and no pixel sees more than six of them.
fn every_third_frame(last: u32) -> Vec<u32> {
    (3..=last).step_by(3).collect()
}

/// What the rule set makes of an object that moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Moving {
    Nothing,
    /// A pass with the warning of the relaxed tier.
    RelaxedTier,
    /// A fail for more changes in a second than this.
    Over(u32),
}

fn found_in(result: &RuleSetResult) -> Moving {
    let of_the_tier = |failure: &Failure| {
        assert_eq!(failure.limit, Limit::MovingFlashes, "{result:#?}");
        assert_eq!(failure.clause, "rule 1 (3)");
        failure.transitions - 1
    };
    let kinds: Vec<_> = result.warnings.iter().map(|warning| warning.kind).collect();
    match (result.failures.as_slice(), kinds.as_slice()) {
        ([], []) => Moving::Nothing,
        ([], [WarningKind::RelaxedTier]) => Moving::RelaxedTier,
        ([failure], []) => {
            assert_eq!(result.verdict, Verdict::Fail);
            Moving::Over(of_the_tier(failure))
        }
        _ => panic!("one finding at most: {result:#?}"),
    }
}

fn found(definition: &VideoDefinition) -> Moving {
    found_in(&result(definition))
}

#[test]
fn a_strong_flash_that_moves_fails_from_the_seventh_change_in_a_second() {
    let changes = |count: u32| (1..=count).map(|change| change * 3).collect::<Vec<_>>();
    for count in 7..=10 {
        let result = result(&flashing(THIRTY, &changes(count), BLACK, WHITE));
        assert_eq!(found_in(&result), Moving::Over(6), "{count} changes");
        assert_eq!(result.failures[0].start.frame, 21, "{count} changes");
        assert_eq!(result.verdict_under_lenient_readings, Verdict::Pass);
    }
    let six = flashing(THIRTY, &changes(6), BLACK, WHITE);
    assert_eq!(found(&six), Moving::Nothing);
}

#[test]
fn a_gentle_flash_that_moves_uses_the_tier_up_to_ten_changes_in_a_second() {
    let gentle = |changes: &[u32]| result(&flashing(THIRTY, changes, GENTLE_DARK, GENTLE_BRIGHT));
    assert_eq!(found_in(&gentle(&every_third_frame(18))), Moving::Nothing);
    for last in [21, 24, 27, 30] {
        let result = gentle(&every_third_frame(last));
        assert_eq!(found_in(&result), Moving::RelaxedTier, "up to {last}");
        let warning = &result.warnings[0];
        assert_eq!((warning.start.frame, warning.area_pixels), (21, 1200));
    }
    // Eleven changes at every other frame, of which a pixel sees six at most.
    let eleven: Vec<u32> = (1..=11).map(|change| change * 2).collect();
    let fast = gentle(&eleven);
    assert_eq!(found_in(&fast), Moving::Over(10));
    assert_eq!(fast.failures[0].start.frame, 22);
    assert_eq!(found_in(&gentle(&eleven[..10])), Moving::RelaxedTier);
}

#[test]
fn a_change_of_40_cd_m2_is_gentle_and_one_unit_more_is_not() {
    // The 16-bit sRGB greys of `relaxed_tier.rs`, exactly 40 cd/m2 and one
    // unit of 1/65,536 cd/m2 more apart.
    let at = |darker: u16, brighter: u16| {
        the_same_at_30_and_25(|rate| {
            let changes = every_third_frame(21);
            let mut definition = flashing(rate, &changes, grey(darker), grey(brighter));
            definition.bit_depth = 16;
            found(&definition)
        })
    };
    assert_eq!(at(407, 31_789), Moving::RelaxedTier);
    assert_eq!(at(522, 31_799), Moving::Over(6));
}

#[test]
fn a_strong_change_counts_over_more_than_a_quarter_of_the_frame() {
    // `strong` columns of the object flash to white, and the others gently.
    let shown = |strong: u32| {
        let changes = every_third_frame(27);
        found(&object(THIRTY, 40, GENTLE_DARK, |frame, along| {
            match (lit(&changes, frame), along < strong) {
                (false, _) => GENTLE_DARK,
                (true, true) => WHITE,
                (true, false) => GENTLE_BRIGHT,
            }
        }))
    };
    assert_eq!(shown(250), Moving::RelaxedTier);
    assert_eq!(shown(251), Moving::Over(6));
}

#[test]
fn a_strong_change_refuses_the_tier_while_it_is_within_the_second() {
    // The first change goes to white, and the others are gentle. It leaves
    // the second at frame 33, and seven gentle changes are over the limit
    // from then on too. That is one use of the tier, which broke a limit.
    let changes = every_third_frame(39);
    let shown = result(&object(THIRTY, 50, GENTLE_DARK, |frame, _| match frame {
        3..6 => WHITE,
        _ if lit(&changes, frame) => GENTLE_BRIGHT,
        _ => GENTLE_DARK,
    }));
    assert_eq!(found_in(&shown), Moving::Over(6));
    let failure = &shown.failures[0];
    // The fall from white at frame 6 is as strong as the rise.
    assert_eq!((failure.start.frame, failure.end.frame), (21, 35));
}

#[test]
fn a_moving_flash_uses_the_tier_for_two_seconds_and_not_a_frame_more() {
    // To the change at frame 63, from that at frame 3 or at frame 2.
    let gentle = |changes: &[u32]| result(&flashing(THIRTY, changes, GENTLE_DARK, GENTLE_BRIGHT));
    assert_eq!(
        found_in(&gentle(&every_third_frame(63))),
        Moving::RelaxedTier
    );
    let mut longer = every_third_frame(63);
    longer[0] = 2;
    let longer = gentle(&longer);
    assert_eq!(found_in(&longer), Moving::Over(6));
    assert_eq!(longer.failures[0].start.frame, 63);
}

#[test]
fn a_moving_flash_that_is_too_fast_and_too_long_fails_once_for_more_than_six_changes() {
    // A change at every second frame, 15 in a second, is over the ten of the tier. Up to frame 60
    // the flash lasts less than two seconds, and up to frame 90 longer.
    let fast = |last: u32| {
        let changes: Vec<u32> = (2..=last).step_by(2).collect();
        result(&flashing(THIRTY, &changes, GENTLE_DARK, GENTLE_BRIGHT))
    };
    assert_eq!(found_in(&fast(60)), Moving::Over(10));
    assert_eq!(found_in(&fast(90)), Moving::Over(6));
}

#[test]
fn a_flash_that_stands_still_and_then_moves_uses_the_tier_once() {
    // Still for 45 frames, then on its way: 1.5 seconds each, and 2.9 seconds
    // of flashing together.
    let shown = |last: u32| {
        let changes = every_third_frame(last);
        result(&video(
            (COLUMNS, 4),
            THIRTY,
            last + 12,
            |frame, column, _| {
                let left = frame.saturating_sub(45) * 30 % COLUMNS;
                let inside = (column + COLUMNS - left) % COLUMNS < OBJECT;
                if inside && lit(&changes, frame) {
                    GENTLE_BRIGHT
                } else {
                    GENTLE_DARK
                }
            },
        ))
    };
    assert_eq!(found_in(&shown(63)), Moving::RelaxedTier);
    let long = shown(90);
    assert_eq!(found_in(&long), Moving::Over(6));
    assert_eq!(long.failures[0].start.frame, 66);
}

#[test]
fn a_moving_flash_within_the_tier_gives_no_area_within_the_area_limit() {
    // The pixels alone would give an area of 23.6% of the frame, and the
    // warning of the tier gives the 30% of the object.
    let result = result(&slow(4, &every_third_frame(21), 45));
    assert_eq!(found_in(&result), Moving::RelaxedTier);
    assert_eq!(result.warnings[0].area_pixels, u64::from(OBJECT) * 4);
    assert_eq!(result.largest_flash_areas, Some(vec![]));
}

#[test]
fn a_range_after_a_moving_flash_broke_the_tier_gives_no_area_and_no_tier_warning() {
    // The object changes eleven times in the second up to frame 22, which is
    // too fast for the tier until frame 31. The range begins at frame 39, where
    // seven of the changes are still within the second. The pixels that saw all
    // seven would give an area of 23.4% of the frame. No failure in the range
    // is about the object, so the warning of a possible moving flash stays.
    let changes: Vec<u32> = (1..=11).map(|change| change * 2).collect();
    let video = slow(6, &changes, 90);
    assert_eq!(found(&video), Moving::Over(10));

    let result = &analyse_from(1_300, &video, &[NHK_JBA_2020]).results[0];
    assert_eq!(result.verdict, Verdict::Pass);
    let [warning] = result.warnings.as_slice() else {
        panic!("one warning: {result:#?}");
    };
    assert_eq!(warning.kind, WarningKind::MovingFlash);
    assert_eq!((warning.start.frame, warning.area_pixels), (39, 1_200));
    assert_eq!(result.largest_flash_areas, Some(vec![]));
}

#[test]
fn a_gentle_flash_that_stands_still_draws_one_warning_of_its_own_pixels() {
    // Columns 100 to 399 and rows 1 to 3 of 1,000 by 16 pixels, whose cells
    // are two pixels wide and high.
    let changes = every_third_frame(30);
    let still = result(&video((COLUMNS, 16), THIRTY, 45, |frame, column, row| {
        let inside = (101..700).contains(&column) && (1..12).contains(&row);
        if inside && lit(&changes, frame) {
            GENTLE_BRIGHT
        } else {
            GENTLE_DARK
        }
    }));
    assert_eq!(found_in(&still), Moving::RelaxedTier);
    let warning = &still.warnings[0];
    assert_eq!(warning.area_pixels, 599 * 11);
    assert_eq!((warning.bounds.left, warning.bounds.top), (101, 1));
}

#[test]
fn vivid_red_in_the_flash_refuses_the_tier() {
    // Red is 33.48 cd/m2 brighter than grey 60, so the change is gentle. One
    // column of the object shows it, far less than the red limit asks for.
    let changes = every_third_frame(27);
    let shown = |bright: [u16; 3]| {
        found(&object(THIRTY, 30, GENTLE_DARK, |frame, along| {
            match (lit(&changes, frame), along == 150) {
                (true, true) => bright,
                (false, true) => grey(60),
                (true, false) => GENTLE_BRIGHT,
                (false, false) => GENTLE_DARK,
            }
        }))
    };
    assert_eq!(shown(RED), Moving::Over(6));
    assert_eq!(shown(grey(120)), Moving::RelaxedTier);
}

#[test]
fn vivid_red_counts_where_the_flash_is_and_within_the_second() {
    // The object is dark up to frame 40 and then flashes. One frame before that
    // is red in a column where the object starts, or in one that it never reaches
    // while it flashes.
    let changes: Vec<u32> = every_third_frame(27).iter().map(|at| at + 38).collect();
    let shown = |red_at: u32, marked: u32| {
        found(&video((2000, 4), THIRTY, 80, |frame, column, _| {
            let left = 30 * frame.saturating_sub(41);
            let inside = (left..left + 600).contains(&column);
            if column == marked && frame == red_at {
                RED
            } else if inside && lit(&changes, frame) {
                GENTLE_BRIGHT
            } else {
                GENTLE_DARK
            }
        }))
    };
    // The seventh change is at frame 59, and a second before it begins at 30.
    assert_eq!(shown(35, 500), Moving::Over(6));
    assert_eq!(shown(35, 1900), Moving::RelaxedTier);
    assert_eq!(shown(10, 500), Moving::RelaxedTier);
}

#[test]
fn what_changes_once_elsewhere_in_the_frame_does_not_refuse_the_tier() {
    // Three tenths of the frame flash gently. At their third change another
    // part of the frame gets brighter once: one column that turns red, or 29%
    // of the frame that turns white.
    let changes = every_third_frame(27);
    let shown = |moves: bool, others: core::ops::Range<u32>, before: [u16; 3], after: [u16; 3]| {
        let ground = |column: u32, _| {
            if others.contains(&column) {
                before
            } else {
                GENTLE_DARK
            }
        };
        let size = (2000, 4);
        found(&video_over(ground, size, THIRTY, 29, |frame, column, _| {
            let left = if moves { 30 * frame } else { 0 };
            if others.contains(&column) {
                if frame < 9 { before } else { after }
            } else if (left..left + 600).contains(&column) && lit(&changes, frame) {
                GENTLE_BRIGHT
            } else {
                GENTLE_DARK
            }
        }))
    };
    for moves in [false, true] {
        let red = shown(moves, 1900..1901, grey(60), RED);
        assert_eq!(red, Moving::RelaxedTier, "moves: {moves}");
        let strong = shown(moves, 1420..2000, GENTLE_DARK, WHITE);
        assert_eq!(strong, Moving::RelaxedTier, "moves: {moves}");
    }
    // The same column in the way of the object refuses it.
    assert_eq!(shown(true, 300..301, grey(60), RED), Moving::Over(6));
}

#[test]
fn a_small_part_of_the_moving_object_refuses_the_tier() {
    // 1,200 of 2,000 columns flash and move 20 columns a frame, so two changes
    // share most of their place. A small part beside them moves on by more
    // than its own width.
    let changes = every_third_frame(27);
    let shown = |part: &dyn Fn(u32, u32) -> Option<[u16; 3]>| {
        let ground = |_: u32, row: u32| if row == 3 { grey(60) } else { GENTLE_DARK };
        let size = (2000, 4);
        found(&video_over(
            ground,
            size,
            THIRTY,
            29,
            |frame, column, row| {
                let along = column.checked_sub(20 * frame);
                along
                    .filter(|_| lit(&changes, frame))
                    .and_then(|along| part(along, row))
                    .unwrap_or_else(|| ground(column, row))
            },
        ))
    };
    let panel = |along: u32, row: u32| (along < 1200 && row < 2).then_some(GENTLE_BRIGHT);
    assert_eq!(shown(&panel), Moving::RelaxedTier);
    for lamp in [600..601, 600..620] {
        let with_a_red_lamp = |along: u32, row: u32| {
            let red = (row == 3 && lamp.contains(&along)).then_some(RED);
            red.or_else(|| panel(along, row))
        };
        assert_eq!(shown(&with_a_red_lamp), Moving::Over(6), "{lamp:?}");
    }
    // White over 24.5% of the frame, and with nine marks beside it over 26.75%.
    let block = |along: u32, row: u32| (along < 980 && row < 2).then_some(WHITE);
    let with_marks = |along: u32, row: u32| {
        let mark = row == 3 && along < 980 && along % 120 < 20;
        mark.then_some(WHITE).or_else(|| block(along, row))
    };
    assert_eq!(shown(&block), Moving::Nothing);
    assert_eq!(shown(&with_marks), Moving::Over(6));
}

#[test]
fn a_moving_flash_on_hdr_content_has_a_quarter_of_the_darker_state() {
    // The code values of `hdr.rs`: 723 is 1,004.19 cd/m2 in PQ, and a quarter
    // more is 1,255.24. Code 744 is 1,251.04 cd/m2 and code 745 is 1,264.19.
    // Below 160 cd/m2 the limit is 40 cd/m2: code 431 is 39.86 cd/m2 above
    // black and code 432 is 40.35.
    let shown = |darker: u16, brighter: u16| {
        let changes = every_third_frame(27);
        let mut definition = video((COLUMNS, 4), THIRTY, 40, |frame, column, row| {
            let along = (column + COLUMNS - frame * 30 % COLUMNS) % COLUMNS;
            if (column, row) == (COLUMNS - 1, 3) {
                // A pixel above 200 cd/m2 brings the reading for HDR content.
                grey(940)
            } else if along < OBJECT && lit(&changes, frame) {
                grey(brighter)
            } else {
                grey(darker)
            }
        });
        definition.bit_depth = 10;
        definition.colour_encoding = ColourEncoding::Bt2100Pq;
        found(&definition)
    };
    assert_eq!(shown(723, 744), Moving::RelaxedTier);
    assert_eq!(shown(723, 745), Moving::Over(6));
    assert_eq!(shown(64, 431), Moving::RelaxedTier);
    assert_eq!(shown(64, 432), Moving::Over(6));
}
