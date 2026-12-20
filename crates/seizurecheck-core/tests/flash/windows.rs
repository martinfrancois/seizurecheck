//! The area limits of WCAG 2.3.1 and of the Trace Center 2024 proposal under
//! the default viewing condition and on a phone. Each measures a share of a 10
//! degree field of view that scales with the frame.
//!
//! By default WCAG fails a flash area of more than 25% of any window of 341 by 256 CSS
//! pixels. The proposal counts transitions on 25% or more of any window of
//! 416 by 416 CSS pixels. A frame is taken to fill a display of 1920 by 1080
//! CSS pixels as far as its shape allows, so the field measures the listed
//! size times the larger of width / 1920 and height / 1080. The window is
//! the field's width and height rounded up, and the area limit is a share of
//! the field's own area: rounded down for WCAG's "more than" and up for
//! Trace's "or more", which keeps the comparison exact for whole pixels.
//! The expected sizes and counts come from these ratios and, for the phone,
//! the stated fields of ADR 0367, worked out independently of the analysis.

use seizurecheck_core::analysis::{Bounds, Failure, FrameTime, Window};
use seizurecheck_core::frame::{TimeBase, Timestamp};
use seizurecheck_core::rule_set::{FlashKind, RuleSetId, TRACE_2024, WCAG_2_3_1};
use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
use seizurecheck_testgen::{PAL, VideoDefinition};

use crate::support::{
    BLACK, BOTH_FAIL, BOTH_PASS, CONTENTS, Fail, ONLY_WCAG_FAILS, Pass, WHITE, WINDOWED,
    WindowedVerdicts, analyse, analyse_under, block_showing, flashing_block, in_block, in_content,
    layered, mask, seven_transitions, toggling, verdicts, windowed_verdicts,
};

const ONLY_TRACE_FAILS: WindowedVerdicts = [Pass, Fail];

/// The window each of the two rule sets measured `definition` in, as its
/// width, its height and the pixels of the field the area limit is a share
/// of.
fn windows(definition: &VideoDefinition) -> [(u32, u32, u64); 2] {
    let analysis = analyse(definition, &WINDOWED);
    [0, 1].map(|index| {
        let window = analysis.results[index]
            .window
            .expect("a rule set that measures windows");
        sizes(window)
    })
}

fn sizes(window: Window) -> (u32, u32, u64) {
    (window.width, window.height, window.field_pixels())
}

// 1920 by 1080: the WCAG window is 341 by 256 pixels, 87,296 in all, and a
// quarter of it is 21,824. The Trace window is 416 by 416, 173,056 in all,
// and a quarter of it is 43,264.

const FULL_HD: (u32, u32) = (1920, 1080);

#[test]
fn at_1920_by_1080_the_windows_have_their_listed_sizes() {
    let definition = flashing_block(FULL_HD, (0, 0), 341, 1);
    assert_eq!(
        windows(&definition),
        [(341, 256, 87_296), (416, 416, 173_056)]
    );
}

#[test]
fn exactly_a_quarter_of_the_wcag_window_passes_and_one_pixel_more_fails() {
    // 64 rows of 341 pixels are 21,824.
    let exactly = flashing_block(FULL_HD, (700, 500), 341, 21_824);
    assert_eq!(windowed_verdicts(&exactly), BOTH_PASS);
    let one_more = flashing_block(FULL_HD, (700, 500), 341, 21_825);
    assert_eq!(windowed_verdicts(&one_more), ONLY_WCAG_FAILS);
}

#[test]
fn exactly_a_quarter_of_the_trace_window_fails_and_one_pixel_less_passes() {
    // 104 rows of 416 pixels are 43,264. A WCAG window holds 341 columns of
    // them, 35,464 pixels, so WCAG fails both videos.
    let exactly = flashing_block(FULL_HD, (1_500, 800), 416, 43_264);
    assert_eq!(windowed_verdicts(&exactly), BOTH_FAIL);
    let one_less = flashing_block(FULL_HD, (1_500, 800), 416, 43_263);
    assert_eq!(windowed_verdicts(&one_less), ONLY_WCAG_FAILS);
}

/// Every fourth row of a square of 416 by 416 pixels at the column and row
/// (300, 200) of a 1920 by 1080 frame, without the last `left_out` pixels of
/// the last such row.
fn every_fourth_row(left_out: u32) -> VideoDefinition {
    let rows = mask(1920, 1080, |column, row| {
        let (column, row) = (column.wrapping_sub(300), row.wrapping_sub(200));
        let in_square = column < 416 && row < 416 && row % 4 == 0;
        in_square && !(row == 412 && column >= 416 - left_out)
    });
    layered((30, 1), vec![(rows, seven_transitions())])
}

#[test]
fn the_same_pixels_can_pass_wcag_and_fail_trace() {
    // 104 rows of 416 pixels are 43,264: a quarter of the Trace window. Any
    // 256 rows hold 64 of the flashing rows, so a WCAG window holds at most
    // 64 times 341 pixels, which is exactly its quarter.
    assert_eq!(windowed_verdicts(&every_fourth_row(0)), ONLY_TRACE_FAILS);
    assert_eq!(windowed_verdicts(&every_fourth_row(1)), BOTH_PASS);
}

/// Two blocks of 341 pixels a row and `pixels_each` pixels each, 800 columns
/// apart, on a 1920 by 1080 frame.
fn two_blocks_apart(pixels_each: u32) -> VideoDefinition {
    let blocks = mask(1920, 1080, |column, row| {
        in_block((100, 300), 341, pixels_each, column, row)
            || in_block((900, 300), 341, pixels_each, column, row)
    });
    layered((30, 1), vec![(blocks, seven_transitions())])
}

#[test]
fn a_flash_area_spread_over_more_than_one_window_is_measured_per_window() {
    // 43,648 pixels flash, more than a quarter of either window. No window
    // holds more than one block of 21,824.
    assert_eq!(windowed_verdicts(&two_blocks_apart(21_824)), BOTH_PASS);
    // The same number of pixels in one block of 416 pixels a row.
    let together = flashing_block(FULL_HD, (100, 300), 416, 43_648);
    assert_eq!(windowed_verdicts(&together), BOTH_FAIL);
}

#[test]
fn the_whole_frame_rule_sets_pass_what_fails_in_a_window() {
    // 43,264 of 2,073,600 pixels are 2.1% of the frame.
    let definition = flashing_block(FULL_HD, (1_500, 800), 416, 43_264);
    assert_eq!(verdicts(&definition), [Pass, Pass, Fail, Pass, Fail]);
}

#[test]
fn a_window_fits_against_the_last_column_and_row_of_the_frame() {
    // The block ends in the last column and row.
    let corner = flashing_block(FULL_HD, (1_579, 1_015), 341, 21_825);
    assert_eq!(windowed_verdicts(&corner), ONLY_WCAG_FAILS);
    let corner = flashing_block(FULL_HD, (1_504, 976), 416, 43_264);
    assert_eq!(windowed_verdicts(&corner), BOTH_FAIL);
}

// 480 by 270, a quarter of 1920 by 1080 each way: the WCAG field is 85.25
// by 64 pixels, in a window of 86 by 64, and a quarter of it is 1,364; the
// Trace window is 104 by 104 and a quarter of it 2,704. A window's area limit is a count of pixels at one
// frame, so the frame rate can't move it, and the content changes only which
// changes are transitions. The tests at 30 frames per second decide the
// limits; this one checks them at 25 on every kind of content, for
// luminance and for red flashes.

#[test]
fn the_window_limits_hold_at_25_frames_per_second_on_every_kind_of_content() {
    for content in CONTENTS {
        for (kind, pair) in [("luminance", content.luminance()), ("red", content.red())] {
            let at = format!("{kind} on {content:?}");
            let block = |row_width, pixels| {
                let (first, other) = pair;
                let colours = toggling(first, other, &[2, 3, 4, 5, 6, 7, 8], 40);
                let definition = block_showing((480, 270), (100, 100), row_width, pixels, colours);
                windowed_verdicts(&in_content(definition, content, PAL.pair(), first))
            };
            // 15 rows of 86 pixels and 74 more are 1,364.
            assert_eq!(block(86, 1_364), BOTH_PASS, "{at}");
            assert_eq!(block(86, 1_365), ONLY_WCAG_FAILS, "{at}");
            // 26 rows of 104 pixels are 2,704. A WCAG window holds 86
            // columns of them, 2,236 pixels.
            assert_eq!(block(104, 2_704), BOTH_FAIL, "{at}");
            assert_eq!(block(104, 2_703), ONLY_WCAG_FAILS, "{at}");
        }
    }
}

// 1280 by 720, two thirds of 1920 by 1080: the WCAG field is 227 1/3 by
// 170 2/3 pixels, 38,798 2/9 in all, so the window is 228 by 171 and more
// than a quarter of the field starts at 9,700 pixels. The Trace field is
// 277 1/3 by 277 1/3, 76,913 7/9 in all, so the window is 278 by 278 and a
// quarter or more starts at 19,229.

const HD: (u32, u32) = (1280, 720);

#[test]
fn at_1280_by_720_the_windows_shrink_by_a_third() {
    let definition = flashing_block(HD, (0, 0), 228, 1);
    assert_eq!(
        windows(&definition),
        [(228, 171, 38_798), (278, 278, 76_914)]
    );
}

#[test]
fn at_1280_by_720_wcag_fails_from_9700_pixels() {
    assert_eq!(
        windowed_verdicts(&flashing_block(HD, (500, 300), 228, 9_699)),
        BOTH_PASS
    );
    assert_eq!(
        windowed_verdicts(&flashing_block(HD, (500, 300), 228, 9_700)),
        ONLY_WCAG_FAILS
    );
}

#[test]
fn at_1280_by_720_trace_fails_from_19229_pixels() {
    assert_eq!(
        windowed_verdicts(&flashing_block(HD, (500, 300), 278, 19_228)),
        ONLY_WCAG_FAILS
    );
    assert_eq!(
        windowed_verdicts(&flashing_block(HD, (500, 300), 278, 19_229)),
        BOTH_FAIL
    );
}

// 3840 by 2160, twice 1920 by 1080: the WCAG window is 682 by 512 pixels,
// 349,184 in all, and a quarter of it is 87,296. The Trace window is 832 by
// 832, 692,224 in all, and a quarter of it is 173,056.

const UHD: (u32, u32) = (3840, 2160);

#[test]
fn at_3840_by_2160_the_windows_double() {
    let definition = flashing_block(UHD, (0, 0), 682, 87_296);
    assert_eq!(
        windows(&definition),
        [(682, 512, 349_184), (832, 832, 692_224)]
    );
    assert_eq!(windowed_verdicts(&definition), BOTH_PASS);
    let one_more = flashing_block(UHD, (2_000, 1_000), 682, 87_297);
    assert_eq!(windowed_verdicts(&one_more), ONLY_WCAG_FAILS);
}

#[test]
fn at_3840_by_2160_trace_fails_from_173056_pixels() {
    let one_less = flashing_block(UHD, (2_000, 1_000), 832, 173_055);
    assert_eq!(windowed_verdicts(&one_less), ONLY_WCAG_FAILS);
    let exactly = flashing_block(UHD, (2_000, 1_000), 832, 173_056);
    assert_eq!(windowed_verdicts(&exactly), BOTH_FAIL);
}

// 640 by 480, a 4:3 frame: on a 1920 by 1080 display its height fills the
// screen, so the scale is 480 / 1080 = 4/9. The WCAG field is 151 5/9 by
// 113 7/9 pixels, 17,243 53/81 in all, so the window is 152 by 114 and more
// than a quarter starts at 4,311. The Trace field is 184 8/9 by 184 8/9,
// 34,183 73/81 in all, so the window is 185 by 185 and a quarter or more
// starts at 8,546.

const VGA: (u32, u32) = (640, 480);

#[test]
fn a_4_to_3_frame_scales_by_its_height() {
    let definition = flashing_block(VGA, (0, 0), 152, 1);
    assert_eq!(
        windows(&definition),
        [(152, 114, 17_243), (185, 185, 34_184)]
    );
}

#[test]
fn at_640_by_480_wcag_fails_from_4311_pixels() {
    assert_eq!(
        windowed_verdicts(&flashing_block(VGA, (200, 100), 152, 4_310)),
        BOTH_PASS
    );
    assert_eq!(
        windowed_verdicts(&flashing_block(VGA, (200, 100), 152, 4_311)),
        ONLY_WCAG_FAILS
    );
}

#[test]
fn at_640_by_480_trace_fails_from_8546_pixels() {
    assert_eq!(
        windowed_verdicts(&flashing_block(VGA, (200, 100), 185, 8_545)),
        ONLY_WCAG_FAILS
    );
    assert_eq!(
        windowed_verdicts(&flashing_block(VGA, (200, 100), 185, 8_546)),
        BOTH_FAIL
    );
}

// 1080 by 1920, a portrait frame: its height fills the screen, so the scale
// is 1920 / 1080 = 16/9. The WCAG field is 606 2/9 by 455 1/9 pixels,
// 275,898 38/81 in all, so the window is 607 by 456 and more than a quarter
// starts at 68,975. The Trace field is 739 5/9 by 739 5/9, 546,942 34/81 in
// all, so the window is 740 by 740 and a quarter or more starts at 136,736.

const PORTRAIT: (u32, u32) = (1080, 1920);

#[test]
fn a_portrait_frame_scales_by_its_height() {
    let definition = flashing_block(PORTRAIT, (0, 0), 607, 1);
    assert_eq!(
        windows(&definition),
        [(607, 456, 275_898), (740, 740, 546_943)]
    );
}

#[test]
fn at_1080_by_1920_wcag_fails_from_68975_pixels() {
    assert_eq!(
        windowed_verdicts(&flashing_block(PORTRAIT, (300, 900), 607, 68_974)),
        BOTH_PASS
    );
    assert_eq!(
        windowed_verdicts(&flashing_block(PORTRAIT, (300, 900), 607, 68_975)),
        ONLY_WCAG_FAILS
    );
}

#[test]
fn at_1080_by_1920_trace_fails_from_136736_pixels() {
    assert_eq!(
        windowed_verdicts(&flashing_block(PORTRAIT, (300, 900), 740, 136_735)),
        ONLY_WCAG_FAILS
    );
    assert_eq!(
        windowed_verdicts(&flashing_block(PORTRAIT, (300, 900), 740, 136_736)),
        BOTH_FAIL
    );
}

/// Each block fits inside one window. Check the window as its width, its
/// height and the pixels of its field, the last passing area and the first
/// failing area for WCAG and then for Trace.
fn check_limits(
    size: (u32, u32),
    viewing: ViewingCondition,
    limits: [((u32, u32, u64), u32, u32); 2],
) {
    for (rule, (field, passes, fails)) in WINDOWED.into_iter().zip(limits) {
        for (pixels, expected) in [(passes, Pass), (fails, Fail)] {
            let block = flashing_block(size, (0, 0), field.0, pixels);
            let analysis = analyse_under(viewing, &block, &[rule]);
            let result = &analysis.results[0];
            assert_eq!(
                (result.window.map(sizes), result.verdict),
                (Some(field), expected),
                "{size:?}, {}, {pixels} flashing pixels",
                rule.standard
            );
        }
    }
}

#[test]
fn square_and_scope_keep_the_default_window_sizes() {
    // The square fills the height and the scope picture fills the width.
    // Both keep the fields of a 1920 by 1080 picture, whole pixels each way.
    for size in [(1080, 1080), (1920, 804)] {
        check_limits(
            size,
            ViewingCondition::Default,
            [
                ((341, 256, 87_296), 21_824, 21_825),
                ((416, 416, 173_056), 43_263, 43_264),
            ],
        );
    }
}

#[test]
fn a_four_by_five_frame_scales_the_windows_by_five_fourths() {
    // 1350 rows fill the height. WCAG's field is 426.25 by 320 pixels,
    // 136,400 in all, in a window of 427 by 320; more than a quarter of the
    // field starts at 34,101. Trace's 520 by 520 is whole.
    check_limits(
        (1080, 1350),
        ViewingCondition::Default,
        [
            ((427, 320, 136_400), 34_100, 34_101),
            ((520, 520, 270_400), 67_599, 67_600),
        ],
    );
}

#[test]
fn a_portrait_phone_fits_the_portrait_picture_to_its_width() {
    // At 1080 pixels per 70 mm, WCAG's G176 rectangle measures 52.35 by
    // 39.27 mm, a field of 807.69 by 605.88 pixels, 489,360.62 in all. The
    // square of the Trace proposal has a side of 46.52 mm, 717.75 pixels,
    // 515,166.22 in all.
    let phone = ViewingCondition::stated(Screen::millimetres(70, 150), Length::millimetres(300))
        .expect("a phone held upright");
    check_limits(
        PORTRAIT,
        phone,
        [
            ((808, 606, 489_360), 122_340, 122_341),
            ((718, 718, 515_167), 128_791, 128_792),
        ],
    );
}

#[test]
fn odd_frame_sizes_round_each_side_up_to_at_least_one_pixel() {
    // At 15 by 7 the scale is 1/128: WCAG's field is 2.66 by 2 pixels, 5.33
    // in all, and Trace's 3.25 by 3.25, 10.56 in all.
    check_limits(
        (15, 7),
        ViewingCondition::Default,
        [((3, 2, 5), 1, 2), ((4, 4, 11), 2, 3)],
    );
    // At 5 by 5 the scale is 1/216: WCAG's field is 1.58 by 1.19 pixels, 1.87
    // in all, and Trace's 1.93 by 1.93, 3.71 in all.
    check_limits(
        (5, 5),
        ViewingCondition::Default,
        [((2, 2, 1), 0, 1), ((2, 2, 4), 0, 1)],
    );
}

#[test]
fn a_single_row_and_a_narrow_strip_fill_less_than_a_quarter_of_either_window() {
    // At most 341 and 416 pixels of the row fit in a window. On the strip
    // the windows hold at most 16 by 137 and 16 by 223 flashing pixels.
    for (size, fields) in [
        ((1920, 1), [(341, 256, 87_296), (416, 416, 173_056)]),
        ((16, 577), [(183, 137, 24_917), (223, 223, 49_396)]),
    ] {
        let whole = flashing_block(size, (0, 0), size.0, size.0 * size.1);
        assert_eq!(windows(&whole), fields, "{size:?}");
        assert_eq!(verdicts(&whole), [Fail, Fail, Pass, Fail, Pass], "{size:?}");
    }
    // ITU-R, Ofcom and ISO measure the frame itself, even for a single row.
    let row = |pixels| flashing_block((1920, 1), (0, 0), 1920, pixels);
    assert_eq!(verdicts(&row(480)), [Pass; 5]);
    assert_eq!(verdicts(&row(481)), [Fail, Fail, Pass, Fail, Pass]);
}

// 100 by 1080, a strip as high as the display: the scale is 1, and both
// windows are wider than the frame. A window keeps its size for the limit,
// because the strip covers that much less of the viewer's 10 degrees.

const STRIP: (u32, u32) = (100, 1080);

#[test]
fn a_window_wider_than_the_frame_keeps_its_size_for_the_limit() {
    let definition = flashing_block(STRIP, (0, 400), 100, 21_824);
    assert_eq!(
        windows(&definition),
        [(341, 256, 87_296), (416, 416, 173_056)]
    );
    // 218 rows and 24 pixels of the strip are a quarter of the WCAG window.
    assert_eq!(windowed_verdicts(&definition), BOTH_PASS);
    let one_more = flashing_block(STRIP, (0, 400), 100, 21_825);
    assert_eq!(windowed_verdicts(&one_more), ONLY_WCAG_FAILS);
}

#[test]
fn a_frame_that_fills_less_than_a_quarter_of_the_trace_window_can_not_fail_trace() {
    // The Trace window holds 416 rows of the strip, 41,600 pixels, and its
    // quarter is 43,264. The whole frame flashes: every other rule set
    // fails.
    let whole_frame = flashing_block(STRIP, (0, 0), 100, 108_000);
    assert_eq!(verdicts(&whole_frame), [Fail, Fail, Fail, Fail, Pass]);
}

#[test]
fn on_a_tiny_frame_one_flashing_pixel_breaks_both_limits() {
    // Four by four pixels, at a scale of 4/1080: the WCAG field is 1 71/270
    // by 256/270 pixels, so the window is 2 by 1 and the field's 1.2 pixels
    // round down to 1. The Trace field is 1 73/135 pixels each way, so the
    // window is 2 by 2 and the field's 2.4 pixels round up to 3.
    let definition = flashing_block((4, 4), (2, 2), 1, 1);
    assert_eq!(windows(&definition), [(2, 1, 1), (2, 2, 3)]);
    assert_eq!(windowed_verdicts(&definition), BOTH_FAIL);
}

// 100 by 256: its height fills the display, so the scale is 256 / 1080. The
// WCAG field is 80.8 by 60.7 pixels, 4,904.9 in all, so the window is 81 by
// 61 and more than a quarter of the field starts at 1,227 pixels. A window
// of 80 by 60, the field rounded down, left out the 81st column and the
// 61st row that the field reaches into.

#[test]
fn a_window_holds_the_pixels_its_field_reaches_into() {
    // Columns 0 to 19 and 80 to 99 flash at full height. The window at
    // column 0 holds 21 of those columns over 61 rows, 1,281 pixels. A
    // window of 80 by 60 held at most 20 columns over 60 rows, 1,200
    // pixels: exactly a quarter of its 4,800, which passed WCAG.
    let columns = mask(100, 256, |column, _| !(20..80).contains(&column));
    let definition = layered((30, 1), vec![(columns, seven_transitions())]);
    assert_eq!(windows(&definition), [(81, 61, 4_904), (99, 99, 9_724)]);
    assert_eq!(windowed_verdicts(&definition), BOTH_FAIL);
}

fn frame_at(frame: u64) -> FrameTime {
    FrameTime {
        frame,
        timestamp: Timestamp {
            pts: i64::try_from(frame).expect("a small frame number"),
            time_base: TimeBase::new(1, 30).expect("a time base"),
        },
    }
}

/// A block with rows of `row_width` pixels at the column and row (700, 500)
/// of a 1920 by 1080 frame. The seventh transition is at frame 8. The first,
/// at frame 2, is one second old at frame 32.
fn block_for_a_second(row_width: u32, pixels: u32) -> VideoDefinition {
    let colours = toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 40);
    block_showing(FULL_HD, (700, 500), row_width, pixels, colours)
}

#[test]
fn a_wcag_failure_names_the_window_with_the_most_of_the_flash_area() {
    // 64 rows of 341 pixels and one pixel more.
    let analysis = analyse(&block_for_a_second(341, 21_825), &[WCAG_2_3_1]);
    let result = analysis
        .result(RuleSetId::Wcag2_3_1)
        .expect("the selected rule set");
    let [failure] = result.failures[..] else {
        panic!("one failure expected, found {:?}", result.failures);
    };
    let Failure {
        kind,
        clause,
        start,
        end,
        transitions,
        area_pixels,
        region_pixels,
        bounds,
        window,
        ..
    } = failure;
    assert_eq!(kind, FlashKind::Luminance);
    assert_eq!(clause, "general flash and red flash thresholds");
    assert_eq!((start, end), (frame_at(8), frame_at(31)));
    assert_eq!(transitions, 7);
    assert_eq!(area_pixels, 21_825);
    assert_eq!(region_pixels, 87_296);
    let block = Bounds {
        left: 700,
        top: 500,
        right: 1_041,
        bottom: 565,
    };
    assert_eq!(bounds, block);
    // The block is as wide as the window and 65 rows high. The first window
    // in row order that holds all of it ends with the block's last row.
    assert_eq!(window, Some(Bounds { top: 309, ..block }));
}

#[test]
fn a_trace_failure_reports_every_pixel_over_the_count() {
    // 104 rows of 416 pixels.
    let analysis = analyse(&block_for_a_second(416, 43_264), &[TRACE_2024]);
    let result = analysis
        .result(RuleSetId::Trace2024)
        .expect("the selected rule set");
    let [failure] = result.failures[..] else {
        panic!("one failure expected, found {:?}", result.failures);
    };
    assert_eq!(failure.clause, "main provision, luminance transitions");
    // The gate decides a frame after later frames have arrived. The failure
    // still starts at the frame of the seventh transition.
    assert_eq!((failure.start, failure.end), (frame_at(8), frame_at(31)));
    assert_eq!(failure.transitions, 7);
    assert_eq!(failure.area_pixels, 43_264);
    assert_eq!(failure.region_pixels, 173_056);
    assert_eq!(
        failure.bounds,
        Bounds {
            left: 700,
            top: 500,
            right: 1_116,
            bottom: 604,
        }
    );
    // The area limit was applied to each transition, not to this area.
    assert_eq!(failure.window, None);
    assert_eq!(result.window.map(sizes), Some((416, 416, 173_056)));
}
