//! The warning for a possible flash on a moving object: the area that is lit swings back and
//! forth over the area limit more often than the flash limit allows, and the pixels that see as
//! many flashes themselves are within the area limit, see
//! `docs/adr/0463-a-moving-flash-is-warned-of-from-the-lit-area-of-the-frame.md`.
//!
//! Where the changes of the object overlap by more than half, the count of a flash that moves finds
//! them and the rule set fails, see `moving_flashes.rs`. So the objects here jump further than that
//! while they are dark.
//!
//! Every video here has 480 by 270 pixels and 30 frames per second unless a test says otherwise.
//! The count of swings runs at every rate of `FRAME_RATES` and at variable frame times.

use std::num::{NonZeroU64, NonZeroUsize};

use seizurecheck_core::analysis::{
    Analysis, Analyzer, AnalyzerOptions, Failure, Limit, ParallelAnalyzer, ParallelOptions,
    Warning, WarningKind,
};
use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
use seizurecheck_core::frame::{
    BitDepth, ChromaSubsampling, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
};
use seizurecheck_core::rule_set::{OFCOM_ANNEX_1, RULE_SETS, RuleSet, RuleSetId, WCAG_2_3_1};
use seizurecheck_core::time_range::{Seconds, TimeRange};
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{FRAME_RATES, variable_frame_times};

use crate::fine_patterns::{analysis_of_grey_frames_sized, grey_frames_sized, noise};
use crate::support::{BLACK, Pass, RED, WHITE, analyse_frames, toggling};

const WIDTH: u64 = 480;
const HEIGHT: u64 = 270;
const FRAMES: u64 = 45;

const EVERY_RULE_SET: [RuleSetId; RULE_SETS.len()] = [
    RuleSetId::Wcag2_3_1,
    RuleSetId::Trace2024,
    RuleSetId::Iso9241_391,
    RuleSetId::ItuRBt1702,
    RuleSetId::OfcomAnnex1,
    RuleSetId::NhkJba,
];
/// The two rule sets whose area limit is a share of a window. They warn from a tenth of the
/// frame on, the others above a quarter.
const WINDOWED: [RuleSetId; 2] = [RuleSetId::Wcag2_3_1, RuleSetId::Trace2024];

/// The warnings of a result for a possible flash on a moving object.
fn moving(analysis: &Analysis, id: RuleSetId) -> Vec<Warning> {
    analysis
        .result(id)
        .expect("a selected rule set")
        .warnings
        .iter()
        .filter(|warning| warning.kind == WarningKind::MovingFlash)
        .copied()
        .collect()
}

/// The rule sets that warn of a possible flash on a moving object, in the order of
/// [`EVERY_RULE_SET`].
fn warned(analysis: &Analysis) -> Vec<RuleSetId> {
    EVERY_RULE_SET
        .into_iter()
        .filter(|&id| !moving(analysis, id).is_empty())
        .collect()
}

/// The analysis under every rule set of frames that show `code` for a frame, a column and a row.
fn analysis(code: impl Fn(u64, u64, u64) -> u16) -> Analysis {
    analysis_of_grey_frames_sized(
        480,
        270,
        FRAMES,
        |frame, index| code(frame, index % WIDTH, index / WIDTH),
        &RULE_SETS,
    )
}

/// An object of `size` pixels whose left and top edges move by `step` pixels at a time and which
/// comes back in at the opposite edge.
#[derive(Clone, Copy)]
struct Object {
    size: (u64, u64),
    step: (u64, u64),
}

impl Object {
    /// 30% of the columns and every row, 15 columns further right on each frame: no pixel stays
    /// under it for more than 10 frames.
    const ACROSS: Self = Self {
        size: (144, HEIGHT),
        step: (15, 0),
    };

    /// The same object, which jumps past its own width before each flash of [`flashing`]. No pixel
    /// sees more than every fourth flash.
    const JUMPING: Self = Self {
        step: (156, 0),
        ..Self::ACROSS
    };

    /// The place on the object of the pixel at `column` and `row` after `steps`, or `None` beside
    /// it.
    fn at(self, steps: u64, column: u64, row: u64) -> Option<(u64, u64)> {
        let place = |of_frame: u64, size: u64, step: u64, position: u64| {
            if step == 0 {
                return (position < size).then_some(position);
            }
            let track = of_frame + size;
            let from_the_edge = (position + track - (steps * step) % track) % track;
            (from_the_edge < size).then_some(from_the_edge)
        };
        place(WIDTH, self.size.0, self.step.0, column).zip(place(
            HEIGHT,
            self.size.1,
            self.step.1,
            row,
        ))
    }
}

/// Whether an object that changes every `half` frames shows its brighter state.
fn lit(frame: u64, half: u64) -> bool {
    (frame / half).is_multiple_of(2)
}

/// A flash of `object` between white and `darker` over a black background, 7.5 times a second. It
/// moves by a step for each flash.
fn flashing(object: Object, darker: u16) -> Analysis {
    analysis(
        |frame, column, row| match object.at(frame / 4, column, row) {
            Some(_) if lit(frame, 2) => WHITE[0],
            Some(_) => darker,
            None => BLACK[0],
        },
    )
}

fn assert_passes(analysis: &Analysis) {
    for result in &analysis.results {
        assert_eq!(result.verdict, Pass, "{:?}", result.rule_set.id);
        assert_eq!(result.failures, [], "{:?}", result.rule_set.id);
    }
}

#[test]
fn a_flash_on_an_object_that_jumps_draws_a_warning_and_changes_no_verdict() {
    // To black, where the object disappears, and to a grey it never disappears in.
    for darker in [BLACK[0], 128] {
        let analysis = flashing(Object::JUMPING, darker);
        assert_passes(&analysis);
        assert_eq!(warned(&analysis), EVERY_RULE_SET, "white and {darker}");
    }
}

#[test]
fn a_flash_on_an_object_that_moves_slower_fails_and_draws_none() {
    let analysis = analysis(|frame, column, row| {
        let shown = Object::ACROSS.at(frame, column, row).is_some() && lit(frame, 2);
        if shown { WHITE[0] } else { BLACK[0] }
    });
    for result in &analysis.results {
        assert!(!result.failures.is_empty(), "{:?}", result.rule_set.id);
    }
    assert_eq!(warned(&analysis), []);
}

#[test]
fn the_same_object_lit_steadily_draws_none() {
    // At 62 columns a frame it passes each place almost 3 times a second. From 63 on it passes some
    // places more often than that, and they fail on their own.
    for step in (15..55).step_by(8).chain(55..=62) {
        let object = Object {
            step: (step, 0),
            ..Object::ACROSS
        };
        let analysis = analysis(|frame, column, row| {
            object.at(frame, column, row).map_or(BLACK[0], |_| WHITE[0])
        });
        assert_passes(&analysis);
        assert_eq!(warned(&analysis), [], "{step} columns a frame");
    }
}

#[test]
fn the_same_flash_standing_still_fails_and_draws_none() {
    let still = Object {
        step: (0, 0),
        ..Object::ACROSS
    };
    let analysis = flashing(still, BLACK[0]);
    for result in &analysis.results {
        assert!(!result.failures.is_empty(), "{:?}", result.rule_set.id);
    }
    assert_eq!(warned(&analysis), []);
}

#[test]
fn a_flash_that_stands_still_and_then_moves_away_fails_until_it_has_left() {
    let analysis = analysis_of_grey_frames_sized(
        480,
        270,
        92,
        |frame, index| {
            // Still for a second, then on the way until most of it has left the frame. Each pixel
            // sees at most six changes of the object that passes over it.
            let object = Object {
                step: (7, 0),
                ..Object::ACROSS
            };
            let steps = frame.saturating_sub(30);
            let place = object.at(steps, index % WIDTH, index / WIDTH);
            let shown = place.is_some() && lit(frame, 4);
            if shown { WHITE[0] } else { BLACK[0] }
        },
        &RULE_SETS,
    );
    for result in &analysis.results {
        let id = result.rule_set.id;
        let by_pixel = &result.failures[0];
        assert_ne!(by_pixel.limit, Limit::MovingFlashes, "{id:?}");
        // The count of flashes that move takes over from that of each pixel. The relaxed tier of
        // the NHK/JBA guideline allows them, so it warns.
        let last = result.failures.last().expect("a failure");
        let moves_on = id != RuleSetId::NhkJba;
        assert_eq!(last.limit == Limit::MovingFlashes, moves_on, "{id:?}");
        if moves_on {
            assert!(last.end.frame > by_pixel.end.frame + 30, "{result:?}");
        }
        assert_eq!(moving(&analysis, id).is_empty(), moves_on, "{id:?}");
    }
}

#[test]
fn a_pan_over_wide_bars_passes() {
    // White bars and the gaps between them, in columns, and how far they slide on each frame. Each
    // place flashes 2.4 to 2.9 times a second.
    let pans: [(&[u64], u64); 6] = [
        (&[226, 246], 38),
        (&[236, 264], 41),
        (&[274, 296], 54),
        (&[423, 450], 77),
        (&[137, 428, 330, 99], 40),
        (&[474, 272, 389, 428], 73),
    ];
    for (bars, step) in pans {
        let period: u64 = bars.iter().sum();
        assert_passes(&analysis(|frame, column, _| {
            let mut left = (column + step * frame) % period;
            let bar = bars.iter().position(|&width| {
                let inside = left < width;
                left = left.saturating_sub(width);
                inside
            });
            let white = bar.expect("a bar or a gap").is_multiple_of(2);
            if white { WHITE[0] } else { BLACK[0] }
        }));
    }
}

#[test]
fn a_small_flash_over_a_fast_pan_fails_the_rule_sets_that_measure_a_window() {
    // Grey bars of 240 columns, 240 apart, slide 32 columns to the left on each frame, and a patch
    // over 9.9% of the frame moves 16 to the right. The strips that the pan darkens are nearly as
    // large as the patch and lie beside it, but have another shape.
    let over_the_pan = |patch: fn(u64) -> u16| {
        let code = |frame: u64, index: u64| {
            let (column, row) = (index % WIDTH, index / WIDTH);
            let left = 32 + 16 * frame;
            if (left..left + 80).contains(&column) && (64..224).contains(&row) {
                patch(frame)
            } else if (column + 32 * frame) % 480 < 240 {
                188
            } else {
                BLACK[0]
            }
        };
        // Before the pan and the patch together change one pixel more than six times a second.
        analysis_of_grey_frames_sized(480, 270, 20, code, &RULE_SETS)
    };
    let flash = over_the_pan(|frame| if lit(frame, 2) { WHITE[0] } else { BLACK[0] });
    for result in &flash.results {
        let id = result.rule_set.id;
        let limits: Vec<Limit> = result
            .failures
            .iter()
            .map(|failure| failure.limit)
            .collect();
        if WINDOWED.contains(&id) {
            assert_eq!(limits, [Limit::MovingFlashes], "{id:?}");
        } else {
            assert_eq!(limits, [], "{id:?}");
        }
    }
    assert_passes(&over_the_pan(|_| WHITE[0]));
}

#[test]
fn a_flash_that_stands_still_and_then_jumps_fails_and_draws_a_warning() {
    let analysis = analysis_of_grey_frames_sized(
        480,
        270,
        92,
        |frame, index| {
            // Still for a second, then a jump before each flash.
            let steps = frame.saturating_sub(30).div_ceil(4);
            let place = Object::JUMPING.at(steps, index % WIDTH, index / WIDTH);
            let shown = place.is_some() && lit(frame, 2);
            if shown { WHITE[0] } else { BLACK[0] }
        },
        &RULE_SETS,
    );
    for result in &analysis.results {
        let failure = result.failures.last().expect("a failure");
        let warnings = moving(&analysis, result.rule_set.id);
        let warning = warnings.last().expect("a warning");
        assert!(warning.end.frame > failure.end.frame + 30, "{result:?}");
    }
}

#[test]
fn a_warning_inside_a_luminance_flash_failure_is_dropped() {
    // A light over 3.2% of the frame, more than the area limits of the windowed rule sets alone,
    // flashes in place for longer than the object that moves.
    let analysis = analysis_of_grey_frames_sized(
        480,
        270,
        75,
        |frame, index| {
            let (column, row) = (index % WIDTH, index / WIDTH);
            let light = column >= 420 && row < 70;
            let object = (15..60).contains(&frame)
                && column < 420
                && Object::JUMPING.at(frame / 4, column, row).is_some();
            let shown = (light || object) && lit(frame, 2);
            if shown { WHITE[0] } else { BLACK[0] }
        },
        &RULE_SETS,
    );
    let failed: Vec<RuleSetId> = analysis
        .results
        .iter()
        .filter(|result| !result.failures.is_empty())
        .map(|result| result.rule_set.id)
        .collect();
    assert_eq!(failed, WINDOWED);
    assert_eq!(warned(&analysis), EVERY_RULE_SET[2..]);
}

#[test]
fn the_direction_of_the_movement_does_not_matter() {
    let down = Object {
        size: (WIDTH, 81),
        step: (0, 90),
    };
    let across_and_down = Object {
        size: (180, 220),
        step: (180, 12),
    };
    for (object, name) in [(down, "down"), (across_and_down, "across and down")] {
        let analysis = flashing(object, BLACK[0]);
        assert_passes(&analysis);
        assert_eq!(warned(&analysis), EVERY_RULE_SET, "{name}");
    }
}

/// The grey of a square of 8 pixels of a fixed random texture, from 0 to `brightest`.
fn texture(column: u64, row: u64, brightest: u16) -> u16 {
    let square = (row / 8) * 4096 + column / 8;
    let bits = (0..4).fold(0, |bits, bit| bits * 2 + u16::from(noise(bit, square)));
    bits * brightest / 15
}

#[test]
fn a_moving_flash_is_found_over_a_background_that_moves_too() {
    let analysis = analysis(|frame, column, row| {
        match Object::JUMPING.at(frame / 4, column, row) {
            Some(_) if lit(frame, 2) => WHITE[0],
            Some(_) => BLACK[0],
            // Too dark for a critical difference of its own.
            None => texture(column + 4 * frame, row, 70),
        }
    });
    assert_eq!(warned(&analysis), EVERY_RULE_SET);
}

#[test]
fn an_object_that_changes_between_red_and_black_draws_a_warning() {
    let colour = [RED, BLACK];
    let format = FrameFormat {
        width: 480,
        height: 270,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::Srgb,
            matrix: Matrix::Identity,
            range: Range::Full,
        },
        field_order: FieldOrder::Progressive,
    };
    let frames = (0..FRAMES).map(|frame| {
        let shown = colour[usize::from(!lit(frame, 2))];
        let samples = (0..WIDTH * HEIGHT)
            .flat_map(|index| {
                Object::JUMPING
                    .at(frame / 4, index % WIDTH, index / WIDTH)
                    .map_or(BLACK, |_| shown)
            })
            .collect();
        Frame::new(format, at(frame), Pixels::PackedRgb(samples)).expect("a frame")
    });
    let analysis = analyse_frames(ViewingCondition::Default, frames, &RULE_SETS);
    assert_eq!(warned(&analysis), EVERY_RULE_SET);
}

/// The timestamp of a frame at 30 frames per second.
fn at(frame: u64) -> Timestamp {
    Timestamp {
        pts: i64::try_from(frame).expect("a few frames"),
        time_base: TimeBase::new(1, 30).expect("a time base"),
    }
}

#[test]
fn the_area_limits_are_a_quarter_and_for_windows_a_tenth_of_the_frame() {
    // Widths in columns of 480: 120 is the quarter and 48 the tenth.
    let narrow = |width| {
        // It lights up in three places in turn.
        analysis(move |frame, column, _| {
            let left = frame / 4 % 3 * width;
            let inside = column >= left && column < left + width;
            if inside && lit(frame, 2) && frame <= 16 {
                WHITE[0]
            } else {
                BLACK[0]
            }
        })
    };
    assert_eq!(warned(&narrow(126)), EVERY_RULE_SET);
    assert_eq!(warned(&narrow(117)), WINDOWED);
    assert_eq!(warned(&narrow(54)), WINDOWED);
    assert_eq!(warned(&narrow(45)), []);
}

#[test]
fn a_window_with_a_larger_limit_than_a_tenth_of_the_frame_keeps_its_own() {
    // Shown at 480 by 270 CSS pixels, the 341 by 256 window of WCAG covers 67% of the frame,
    // and a quarter of the window is 17% of it.
    let small = ViewingCondition::shown_at(480, 270).expect("a size above 0");
    let warns = |viewing_condition, width| {
        let frames = grey_frames_sized(480, 270, FRAMES, |frame, index| {
            let left = frame / 4 % 3 * width;
            let inside = (left..left + width).contains(&(index % WIDTH));
            let shown = inside && lit(frame, 2) && frame <= 16;
            if shown { WHITE[0] } else { BLACK[0] }
        });
        let analysis = analyse_frames(viewing_condition, frames, &[WCAG_2_3_1]);
        !moving(&analysis, RuleSetId::Wcag2_3_1).is_empty()
    };
    assert!(warns(ViewingCondition::Default, 66), "14% by default");
    assert!(!warns(small, 66), "14% in the large window");
    assert!(warns(small, 96), "20% in the large window");
}

#[test]
fn seven_swings_in_a_second_draw_a_warning_and_six_do_not_at_every_frame_rate() {
    let constant = FRAME_RATES.map(|rate| {
        let (numerator, denominator) = rate.pair();
        let time_base = TimeBase::new(denominator, numerator).expect("a time base");
        let frames = i64::try_from(rate.one_second * 3 / 2).expect("a few frames");
        (time_base, (0..frames).collect())
    });
    let milliseconds = TimeBase::new(1, 1_000).expect("a time base");
    // With a frame at each of the six changes a second.
    let changes = [167, 334, 500, 667, 834, 1_000, 1_167, 1_334, 1_500];
    let uneven = (milliseconds, variable_frame_times(&changes, 1_500));
    for (time_base, times) in constant.into_iter().chain([uneven]) {
        // The object lights up or goes dark `changes` times a second, in three places in turn.
        let warned_at = |changes: i64| {
            let units = i64::from(time_base.denominator());
            let ticks = i64::from(time_base.numerator());
            let format = FrameFormat {
                width: 240,
                height: 135,
                bit_depth: BitDepth::new(8).expect("8 bits"),
                colour: ColourDescription {
                    primaries: Primaries::Bt709,
                    transfer: Transfer::Srgb,
                    matrix: Matrix::Identity,
                    range: Range::Full,
                },
                field_order: FieldOrder::Progressive,
            };
            let frames = times.iter().map(|&pts| {
                let change = pts * ticks * changes / units;
                let left = change / 2 % 3 * 80;
                let shown = change % 2 == 0;
                let samples = (0..240 * 135)
                    .flat_map(|index| {
                        if shown && (left..left + 72).contains(&(index % 240)) {
                            WHITE
                        } else {
                            BLACK
                        }
                    })
                    .collect();
                Frame::new(
                    format,
                    Timestamp { pts, time_base },
                    Pixels::PackedRgb(samples),
                )
                .expect("a frame")
            });
            warned(&analyse_frames(
                ViewingCondition::Default,
                frames,
                &RULE_SETS,
            ))
        };
        assert_eq!(warned_at(7), EVERY_RULE_SET, "7 changes, {time_base:?}");
        assert_eq!(warned_at(6), [], "6 changes, {time_base:?}");
    }
}

#[test]
fn movement_without_a_flash_draws_none() {
    type Code = fn(u64, u64, u64) -> u16;
    let videos: [(&str, Code); 5] = [
        ("a pan across a texture", |frame, column, row| {
            texture(column + 5 * frame, row, 255)
        }),
        ("stripes of 30 pixels", |frame, column, _| {
            stripe(column + 5 * frame, 30)
        }),
        ("stripes of 120 pixels", |frame, column, _| {
            stripe(column + 28 * frame, 120)
        }),
        ("stripes of 240 pixels", |frame, column, _| {
            stripe(column + 45 * frame, 240)
        }),
        ("two halves lit in turn", |frame, column, _| {
            if (column < WIDTH / 2) == lit(frame, 2) {
                WHITE[0]
            } else {
                BLACK[0]
            }
        }),
    ];
    for (name, code) in videos {
        let analysis = analysis(code);
        assert_eq!(warned(&analysis), [], "{name}");
        for result in &analysis.results {
            let moving = |failure: &Failure| failure.limit == Limit::MovingFlashes;
            assert!(!result.failures.iter().any(moving), "{name}");
        }
    }
}

fn stripe(column: u64, width: u64) -> u16 {
    if (column / width).is_multiple_of(2) {
        WHITE[0]
    } else {
        BLACK[0]
    }
}

#[test]
fn fast_flashes_that_stand_still_draw_none() {
    // 72 flashes a second at 144 frames per second. ISO 9241-391 fails their onset and merges the
    // rest. Every pixel changes often enough for the count of the verdict, so no movement hides
    // them, however long they last.
    for frames in [216, 720] {
        let changes: Vec<usize> = (1..frames).collect();
        let video =
            crate::support::Video::full_frame((144, 1), toggling(BLACK, WHITE, &changes, frames));
        let analysis = crate::support::analyse(&video.definition(), &RULE_SETS);
        let iso = analysis
            .result(RuleSetId::Iso9241_391)
            .expect("a selected rule set");
        assert_eq!(iso.failures.len(), 1);
        let failure = iso.failures[0];
        assert_eq!((failure.start.frame, failure.end.frame), (7, 129));
        assert_eq!(warned(&analysis), []);
    }
}

#[test]
fn the_warning_says_when_and_where_and_how_much() {
    // White on frames 10, 11, 14, 15 and so on to 27, on 150 columns and rows 20 to 260.
    let analysis = analysis(|frame, column, row| {
        let left = 30 + frame.saturating_sub(10) / 4 % 3 * 150;
        let inside = (left..left + 150).contains(&column) && (20..260).contains(&row);
        if inside && (10..28).contains(&frame) && lit(frame - 10, 2) {
            WHITE[0]
        } else {
            BLACK[0]
        }
    });
    assert_passes(&analysis);
    let [warning] = moving(&analysis, RuleSetId::ItuRBt1702)[..] else {
        panic!("one warning");
    };
    assert_eq!(warning.clause, "Annex 1, Guideline 1");
    // The first swing is at frame 10, and the seventh from 0 is at frame 22. The last is at
    // frame 28, and the seventh from the last, at frame 16, is a second old at frame 46.
    assert_eq!((warning.start.frame, warning.end.frame), (10, FRAMES - 1));
    assert_eq!(warning.region_pixels, WIDTH * HEIGHT);
    // 150 by 240 pixels.
    let share = warning.area_pixels.abs_diff(36_000);
    assert!(share < 1_300, "{} pixels", warning.area_pixels);
    let bounds = warning.bounds;
    assert!((24..=32).contains(&bounds.left), "{bounds:?}");
    assert!((14..=22).contains(&bounds.top), "{bounds:?}");
    assert!((258..=266).contains(&bounds.bottom), "{bounds:?}");
}

#[test]
fn a_time_range_reports_the_part_inside_it() {
    let code = |frame: u64, index: u64| {
        let shown = Object::JUMPING
            .at(frame / 4, index % WIDTH, index / WIDTH)
            .is_some()
            && (60..120).contains(&frame)
            && lit(frame, 2);
        if shown { WHITE[0] } else { BLACK[0] }
    };
    let frames: Vec<Frame> = crate::fine_patterns::grey_frames_sized(480, 270, 240, code).collect();
    let warnings_in = |from: u64, to: u64| {
        let tenths = |tenths| Seconds::new(tenths, NonZeroU64::new(10).expect("not 0"));
        let range = TimeRange::new(tenths(from), Some(tenths(to))).expect("a range");
        let mut analyzer = Analyzer::with_options(
            &RULE_SETS,
            ViewingCondition::Default,
            *frames[0].format(),
            AnalyzerOptions {
                time_range: Some(range),
                ..Default::default()
            },
        )
        .expect("content the rule sets measure");
        for (index, frame) in frames.iter().enumerate() {
            let next = frames.get(index + 1).map(Frame::timestamp);
            analyzer.offer(frame, next).expect("frames in order");
        }
        let analysis = analyzer.finish().expect("frames in the range");
        moving(&analysis, RuleSetId::OfcomAnnex1)
            .iter()
            .map(|warning| (warning.start.frame, warning.end.frame))
            .collect::<Vec<_>>()
    };
    assert_eq!(warnings_in(0, 10), []);
    assert_eq!(warnings_in(30, 35), [(90, 105)]);
    assert_eq!(warnings_in(60, 75), []);
}

/// Narrow-range 8-bit 4:2:0 frames of a coloured background and `Object::JUMPING`, or
/// `Object::ACROSS` where `it_fails`, that flashes on it for the frames from 40 to 90, as a decoder
/// gives them.
fn video_frames(it_fails: bool) -> Vec<Frame> {
    let format = FrameFormat {
        width: 480,
        height: 272,
        bit_depth: BitDepth::new(8).expect("8 bits"),
        colour: ColourDescription {
            primaries: Primaries::Bt709,
            transfer: Transfer::SdrVideo,
            matrix: Matrix::Bt709,
            range: Range::Narrow,
        },
        field_order: FieldOrder::Progressive,
    };
    (0..130)
        .map(|frame| {
            let luma = (0..WIDTH * 272)
                .map(|index| {
                    let (column, row) = (index % WIDTH, index / WIDTH);
                    let row_of_object = row.min(HEIGHT - 1);
                    let object = if it_fails {
                        Object::ACROSS.at(frame, column, row_of_object)
                    } else {
                        Object::JUMPING.at(frame / 4, column, row_of_object)
                    };
                    if object.is_some() && (40..90).contains(&frame) && lit(frame, 2) {
                        235
                    } else {
                        u8::try_from(20 + texture(column + 3 * frame, row, 20)).expect("dark")
                    }
                })
                .collect();
            let chroma = |value| vec![value; 240 * 136];
            Frame::new(
                format,
                at(frame),
                Pixels::PlanarYCbCr8 {
                    subsampling: ChromaSubsampling::Cs420,
                    y: luma,
                    cb: chroma(120),
                    cr: chroma(134),
                },
            )
            .expect("a frame")
        })
        .collect()
}

#[test]
fn batches_and_threads_give_the_warnings_and_failures_of_single_frames() {
    for it_fails in [false, true] {
        assert_every_way_is_the_same(&video_frames(it_fails), it_fails);
    }
}

fn assert_every_way_is_the_same(frames: &[Frame], it_fails: bool) {
    let format = *frames[0].format();
    let one_by_one = |rule_sets: &[RuleSet], threads: usize| {
        let mut analyzer = Analyzer::with_options(
            rule_sets,
            ViewingCondition::Default,
            format,
            AnalyzerOptions {
                threads: NonZeroUsize::new(threads).expect("a thread"),
                ..Default::default()
            },
        )
        .expect("content the rule sets measure");
        for frame in frames {
            analyzer.push(frame).expect("frames in order");
        }
        analyzer.finish().expect("frames")
    };
    let in_batches = |rule_sets: &[RuleSet]| {
        let options = ParallelOptions {
            threads: NonZeroUsize::new(4).expect("threads"),
            pattern_bounds: true,
            image_bytes: 1 << 22,
            ..Default::default()
        };
        let mut analyzer =
            ParallelAnalyzer::with_options(rule_sets, ViewingCondition::Default, format, options)
                .expect("content the rule sets measure");
        analyzer
            .feed(|offer| {
                for (index, frame) in frames.iter().enumerate() {
                    let next = frames.get(index + 1).map(Frame::timestamp);
                    offer(frame.clone(), next).expect("frames in order");
                }
            })
            .expect("a feed");
        for (first, last) in analyzer.replay_stretches(None) {
            for position in first..=last {
                let index = usize::try_from(position).expect("a few frames");
                analyzer.replay(position, &frames[index]);
            }
        }
        analyzer
            .finish(None)
            .expect("frames")
            .expect("every pattern settled")
    };
    for rule_sets in [&RULE_SETS[..], &[OFCOM_ANNEX_1]] {
        let expected = one_by_one(rule_sets, 1);
        assert!(
            expected.results.iter().all(|result| {
                let warnings = &mut result.warnings.iter();
                let failures = &mut result.failures.iter();
                it_fails == failures.any(|failure| failure.limit == Limit::MovingFlashes)
                    && it_fails != warnings.any(|warning| warning.kind == WarningKind::MovingFlash)
            }),
            "{expected:#?}"
        );
        for (found, how) in [
            (one_by_one(rule_sets, 4), "four threads"),
            (in_batches(rule_sets), "batches"),
        ] {
            for (result, expected) in found.results.iter().zip(&expected.results) {
                let id = result.rule_set.id;
                assert_eq!(result.warnings, expected.warnings, "{how}, {id:?}");
                assert_eq!(result.failures, expected.failures, "{how}, {id:?}");
            }
        }
    }
}
