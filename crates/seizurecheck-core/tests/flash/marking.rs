//! The pixels over a limit at the first frame of a failure, marked from a
//! second count of the frames before it.

use core::num::{NonZeroU64, NonZeroUsize};

use seizurecheck_core::analysis::{
    Analysis, Failure, FrameArea, Limit, Marker, ParallelAnalyzer, ParallelOptions, SecondCount,
    ToMark,
};
use seizurecheck_core::colour::{ColourDescription, Primaries};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, OFCOM_ANNEX_1, RULE_SETS, RuleSetId,
};
use seizurecheck_core::time_range::Seconds;
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::{ColourEncoding, VideoDefinition};

use crate::support::{
    BLACK, GREY, RED, WHITE, analyse, colour_of, grey, layered, mask, rendered, toggling,
};

/// A ring and a bar, so that neither the failure's rectangle nor its window
/// is the shape that flashes.
fn flashes(x: u32, y: u32) -> bool {
    let from_centre = x.abs_diff(70).pow(2) + y.abs_diff(54).pow(2);
    (900..=2_500).contains(&from_centre) || (130..185).contains(&x) && (30..90).contains(&y)
}

/// The shape changes between black and `colour` at the frames of `changes`,
/// beside a strip that changes once.
fn shape(colour: [u16; 3], changes: &[usize], frames: usize) -> VideoDefinition {
    shape_at(30, colour, changes, frames)
}

/// [`shape`] at another frame rate.
fn shape_at(
    frames_per_second: u32,
    colour: [u16; 3],
    changes: &[usize],
    frames: usize,
) -> VideoDefinition {
    layered(
        (frames_per_second, 1),
        vec![
            (
                mask(192, 108, |_, y| y < 3),
                toggling(BLACK, WHITE, &[60], frames),
            ),
            (
                mask(192, 108, flashes),
                toggling(BLACK, colour, changes, frames),
            ),
        ],
    )
}

fn to_mark(analysis: &Analysis) -> Vec<ToMark> {
    analysis
        .results
        .iter()
        .flat_map(|result| {
            result
                .failures
                .iter()
                .filter(|failure| ToMark::counts_each_pixel(failure))
                .map(|&failure| ToMark {
                    rule_set: result.rule_set,
                    numbers: result.numbers,
                    failure,
                })
        })
        .collect()
}

/// Counts the `frames` from `before` ahead of the first frame of `wanted` a second time.
fn counted_again(frames: &[Frame], wanted: &ToMark, before: u64) -> SecondCount {
    let start = wanted.failure.start.frame;
    let first = usize::try_from(start.saturating_sub(before)).expect("a small frame number");
    let last = usize::try_from(start + 30).expect("a small frame number");
    let mut marker = Marker::new(
        ViewingCondition::Default,
        *frames[0].format(),
        NonZeroUsize::new(2).expect("two threads"),
        vec![*wanted],
    )
    .expect("content the rule sets can measure");
    for frame in &frames[first..frames.len().min(last)] {
        marker.push(frame).expect("frames in order");
    }
    marker.finish().remove(0)
}

fn margin_in_frames(wanted: &ToMark, frames_per_second: u32) -> u64 {
    let rate = NonZeroU64::new(frames_per_second.into()).expect("a rate above 0");
    (0..1_000)
        .find(|&frame| Seconds::new(frame, rate) >= wanted.margins().before)
        .expect("a margin of a few seconds")
}

fn assert_marks_the_shape(
    definition: &VideoDefinition,
    expected: &[(RuleSetId, FlashKind, Limit)],
) {
    let analysis = analyse(definition, &RULE_SETS);
    let frames: Vec<Frame> = rendered(definition, colour_of(definition.colour_encoding)).collect();
    let wanted = to_mark(&analysis);
    for &(rule_set, kind, limit) in expected {
        assert!(
            wanted.iter().any(|wanted| wanted.rule_set.id == rule_set
                && wanted.failure.kind == kind
                && core::mem::discriminant(&wanted.failure.limit)
                    == core::mem::discriminant(&limit)),
            "{rule_set:?} fails for {kind:?} by {limit:?}"
        );
    }
    let places: Vec<(u32, u32)> = (0..108)
        .flat_map(|y| (0..192).map(move |x| (x, y)))
        .collect();
    let pixels = places
        .iter()
        .map(|&(x, y)| u64::from(flashes(x, y)))
        .sum::<u64>();
    let rate = definition.frame_rate;
    assert_eq!(rate.denominator, 1);
    for wanted in &wanted {
        let before = margin_in_frames(wanted, rate.numerator);
        let SecondCount::Marked(found) = counted_again(&frames, wanted, before) else {
            panic!("no pixels marked for {wanted:?}");
        };
        assert_eq!(found.pixels(), pixels, "{wanted:?}");
        assert_eq!(found.area(), wanted.failure.at_start, "{wanted:?}");
        // A marked pixel has at least one transition too many, whatever the highest count is.
        let too_many = match wanted.failure.limit {
            Limit::RelaxedFlashes => 11,
            _ => 7,
        };
        assert_eq!(found.transitions(), too_many, "{wanted:?}");
        assert!(wanted.failure.transitions >= too_many, "{wanted:?}");
        assert!(
            places
                .iter()
                .all(|&(x, y)| found.is_marked(x as usize, y as usize) == flashes(x, y)),
            "another shape is marked for {wanted:?}"
        );
    }
}

#[test]
fn the_pixels_that_flash_are_marked_for_every_rule_set_and_kind() {
    // The first frame of each failure lies further into the video than any rule set looks back.
    let changes: Vec<usize> = (300..330).step_by(2).collect();
    let every_rule_set = |kind| {
        RULE_SETS.map(|rule_set| {
            let limit = if rule_set.id == RuleSetId::NhkJba && kind == FlashKind::Luminance {
                Limit::RelaxedStrength
            } else {
                Limit::Flashes
            };
            (rule_set.id, kind, limit)
        })
    };
    assert_marks_the_shape(
        &shape(WHITE, &changes, 360),
        &every_rule_set(FlashKind::Luminance),
    );
    assert_marks_the_shape(&shape(RED, &changes, 360), &every_rule_set(FlashKind::Red));
}

#[test]
fn a_short_burst_of_fast_flashes_is_marked_under_iso() {
    // A change at every frame for 20 frames. ISO merges flashes this fast, and only its count before
    // merging is over the limit (`docs/adr/0456-iso-counts-short-bursts-and-merges-fast-flashes.md`).
    let changes: Vec<usize> = (300..320).collect();
    assert_marks_the_shape(
        &shape_at(144, WHITE, &changes, 400),
        &[ITU_R_BT1702_3.id, ISO_9241_391.id]
            .map(|rule_set| (rule_set, FlashKind::Luminance, Limit::Flashes)),
    );
}

#[test]
fn each_limit_of_the_relaxed_tier_marks_its_own_pixels() {
    // Faint flashes: more than five in a second, then, more slowly, for longer than two seconds.
    let fast: Vec<usize> = (300..340).step_by(2).collect();
    let slow: Vec<usize> = (300..420).step_by(4).collect();
    for (changes, limit) in [
        (fast, Limit::RelaxedFlashes),
        (
            slow,
            Limit::RelaxedDuration {
                since: frame_time(),
                until: frame_time(),
            },
        ),
    ] {
        let definition = layered(
            (30, 1),
            vec![(
                mask(192, 108, flashes),
                toggling(grey(108), grey(142), &changes, 450),
            )],
        );
        assert_marks_the_shape(
            &definition,
            &[(NHK_JBA_2020.id, FlashKind::Luminance, limit)],
        );
    }
}

fn frame_time() -> seizurecheck_core::analysis::FrameTime {
    analyse(
        &shape(WHITE, &[1, 2, 3, 4, 5, 6, 7, 8], 12),
        &[RULE_SETS[0]],
    )
    .results[0]
        .failures[0]
        .start
}

#[test]
fn a_stretch_that_counts_less_than_the_whole_video_marks_nothing() {
    let changes: Vec<usize> = (300..330).step_by(2).collect();
    let definition = shape(WHITE, &changes, 360);
    let analysis = analyse(&definition, &RULE_SETS);
    let frames: Vec<Frame> = rendered(&definition, colour_of(definition.colour_encoding)).collect();
    let wanted = to_mark(&analysis);
    assert_ne!(wanted.len(), 0);
    for wanted in &wanted {
        assert_eq!(
            counted_again(&frames, wanted, 5),
            SecondCount::Missing,
            "{wanted:?}"
        );
    }
}

/// The shape flashes from frame 300 on. A strip beside it, `columns` wide, has its last turning
/// point 200 frames earlier, so only a count of all frames gives it the first transition.
fn shape_beside_a_strip_that_rose_earlier(columns: u32) -> VideoDefinition {
    let changes: Vec<usize> = (300..330).step_by(2).collect();
    let strip = toggling(BLACK, WHITE, &changes, 360)
        .into_iter()
        .enumerate()
        .map(|(frame, colour)| match frame {
            0..100 => BLACK,
            100..300 => grey(80),
            300..302 => grey(115),
            _ => colour,
        })
        .collect();
    layered(
        (30, 1),
        vec![
            (
                mask(192, 108, flashes),
                toggling(BLACK, WHITE, &changes, 360),
            ),
            (
                mask(192, 108, |x, y| {
                    (186..186 + columns).contains(&x) && (10..90).contains(&y)
                }),
                strip,
            ),
        ],
    )
}

/// `docs/adr/0676-pixels-are-marked-when-the-second-count-is-within-2-percent.md`
#[test]
fn a_second_count_a_little_smaller_than_the_analysis_marks_its_own_pixels() {
    let shape = (0..108)
        .flat_map(|y| (0..192).map(move |x| u64::from(flashes(x, y))))
        .sum::<u64>();
    // One column is 1% of the flash area, three are 3%.
    for columns in [1, 3] {
        let definition = shape_beside_a_strip_that_rose_earlier(columns);
        for (wanted, frames) in failures_on_the_whole_frame(&definition) {
            let analysed = wanted.failure.at_start;
            assert_eq!(analysed.area_pixels, shape + u64::from(80 * columns));
            // The strip is the right edge of the rectangle, which the second count lacks.
            assert_eq!(analysed.bounds.right, 186 + columns);
            assert_eq!(area_from_the_start(&frames, &wanted), analysed);

            let again = counted_again(&frames, &wanted, margin_in_frames(&wanted, 30));
            if columns == 1 {
                let SecondCount::Marked(found) = again else {
                    panic!("no pixels marked for {wanted:?}");
                };
                assert_eq!((found.area().area_pixels, found.pixels()), (shape, shape));
                assert!(!found.is_marked(186, 50));
                assert!(found.is_marked(150, 50));
            } else {
                let SecondCount::TooFar(area) = again else {
                    panic!("pixels marked for {wanted:?}");
                };
                assert_eq!(area.area_pixels, shape);
            }
        }
    }
}

/// Seven changes, four frames apart, from frame 300 on. A slow rise less than a second before leaves
/// the count between turning points with six transitions, and the one within 66 ms with seven.
fn burst_after_a_slow_rise() -> Vec<[u16; 3]> {
    (0..360_usize)
        .map(|frame| match frame {
            0..282 => BLACK,
            282..290 => grey([38, 56, 68, 79, 89, 96, 103, 110][frame - 282]),
            290..300 => grey(110),
            300..328 if (frame - 300) / 4 % 2 == 1 => grey(110),
            _ => WHITE,
        })
        .collect()
}

/// The same burst with the same counts, but a part of the slow rise came long before. A second count
/// that does not know of it finds seven transitions in both ways.
fn burst_after_an_old_rise() -> Vec<[u16; 3]> {
    let burst = burst_after_a_slow_rise().into_iter().enumerate();
    burst
        .map(|(frame, colour)| match frame {
            0..100 => BLACK,
            100..290 => grey(80),
            _ => colour,
        })
        .collect()
}

#[test]
fn a_reading_that_grew_over_the_same_pixels_leaves_the_marks() {
    let part = mask(192, 108, |x, _| x < 60);
    let definition = layered((30, 1), vec![(part, burst_after_an_old_rise())]);
    for (wanted, frames) in failures_on_the_whole_frame(&definition) {
        let analysed = wanted.failure.at_start;
        assert_eq!(areas_of(analysed), [Some(60 * 108), None]);

        let again = counted_again(&frames, &wanted, margin_in_frames(&wanted, 30));
        let SecondCount::Marked(found) = again else {
            panic!("no pixels marked for {wanted:?}");
        };
        assert_eq!(areas_of(found.area()), [Some(60 * 108); 2]);
        assert_eq!(found.area().bounds, analysed.bounds);
        assert_eq!(found.pixels(), 60 * 108);
    }
}

/// Whether a pixel, by column and row, is in a part of the picture.
type Part = fn(u32, u32) -> bool;

/// Two parts of the picture fail at the same frame, each under one of the two readings of a rule
/// set alone. The larger one decides the flash area. The second count loses the smaller one, whose
/// first transition began long before, and the area stays the same.
#[test]
fn a_second_count_without_one_of_two_readings_marks_nothing() {
    // The first change of the smaller part reaches 20 cd/m2 only from the black of long before.
    let smaller: Vec<[u16; 3]> = (0..360_usize)
        .map(|frame| match frame {
            0..100 => BLACK,
            100..300 => grey(80),
            300..304 => grey(115),
            304..328 if (frame - 300) / 4 % 2 == 1 => BLACK,
            _ => WHITE,
        })
        .collect();
    let apart: (Part, Part) = (|x, _| x < 60, |x, _| (120..174).contains(&x));
    let within: (Part, Part) = (
        |x, _| x < 30 || (150..180).contains(&x),
        |x, _| (60..114).contains(&x),
    );
    for ((large, small), larger, readings) in [
        (apart, burst_after_a_slow_rise(), [Some(60 * 108), None]),
        (within, burst_after_a_slow_rise(), [Some(60 * 108), None]),
        (within, burst_after_an_old_rise(), [Some(60 * 108); 2]),
    ] {
        let definition = layered(
            (30, 1),
            vec![
                (mask(192, 108, large), larger.clone()),
                (mask(192, 108, small), smaller.clone()),
            ],
        );
        for (wanted, frames) in failures_on_the_whole_frame(&definition) {
            let analysed = wanted.failure.at_start;
            assert_eq!(areas_of(analysed), [Some(60 * 108), Some(54 * 108)]);
            assert_eq!(area_from_the_start(&frames, &wanted), analysed);

            let again = counted_again(&frames, &wanted, margin_in_frames(&wanted, 30));
            let SecondCount::TooFar(area) = again else {
                panic!("a part of the picture is missing: {wanted:?}");
            };
            assert_eq!(areas_of(area), readings);
        }
    }
}

/// The failures of `definition` under the rule sets that count between turning points and within
/// 66 ms and measure the area on the whole frame, each with the frames.
fn failures_on_the_whole_frame(definition: &VideoDefinition) -> Vec<(ToMark, Vec<Frame>)> {
    let frames: Vec<Frame> = rendered(definition, colour_of(definition.colour_encoding)).collect();
    let rule_sets = [ITU_R_BT1702_3, OFCOM_ANNEX_1, ISO_9241_391];
    let wanted = to_mark(&analyse(definition, &rule_sets));
    assert_eq!(wanted.len(), 3);
    wanted
        .into_iter()
        .map(|wanted| (wanted, frames.clone()))
        .collect()
}

/// The flash areas of the readings.
fn areas_of(area: FrameArea) -> [Option<u64>; 2] {
    area.readings
        .map(|reading| reading.map(|reading| reading.area_pixels))
}

/// The flash area that a second count from the first frame finds.
fn area_from_the_start(frames: &[Frame], wanted: &ToMark) -> FrameArea {
    let SecondCount::Marked(all) = counted_again(frames, wanted, wanted.failure.start.frame) else {
        panic!("a count of all frames is that of the analysis: {wanted:?}");
    };
    all.area()
}

/// The failures to mark in `definition`, which have to be known from its frames alone, before the
/// analysis reads any pattern again and ends.
fn known_before_the_end(definition: &VideoDefinition, colour: ColourDescription) -> Vec<ToMark> {
    let frames: Vec<Frame> = rendered(definition, colour).collect();
    let mut analyzer = ParallelAnalyzer::with_options(
        &RULE_SETS,
        ViewingCondition::Default,
        *frames[0].format(),
        ParallelOptions::default(),
    )
    .expect("content the rule sets measure");
    analyzer
        .feed(|offer| {
            for (index, frame) in frames.iter().enumerate() {
                let next = frames.get(index + 1).map(Frame::timestamp);
                offer(frame.clone(), next).expect("frames in order");
            }
        })
        .expect("a feed");
    let known = analyzer
        .flash_failures_before_the_replay()
        .expect("no red waits for a replay");
    let analysis = analyzer.finish(None).expect("frames").expect("no pattern");
    let wanted = to_mark(&analysis);
    let known: Vec<ToMark> = known
        .iter()
        .flat_map(|found| {
            found.failures.iter().map(|&failure| ToMark {
                rule_set: found.rule_set,
                numbers: found.numbers,
                failure,
            })
        })
        .filter(|known| ToMark::counts_each_pixel(&known.failure))
        .collect();
    assert_eq!(known.len(), wanted.len());
    for (known, wanted) in known.iter().zip(&wanted) {
        assert!(known.counts_as(wanted), "{known:?} is not {wanted:?}");
    }
    wanted
}

/// This red of Display P3 is a saturated red in BT.709 primaries only, so just the second of the two
/// red tests finds the failure of each rule set.
#[test]
fn a_failure_that_only_the_second_red_test_finds_is_known_before_the_end() {
    let changes: Vec<usize> = (10..20).collect();
    let colour = ColourDescription {
        primaries: Primaries::P3D65,
        ..colour_of(ColourEncoding::Srgb)
    };
    let known = known_before_the_end(&shape([140, 60, 60], &changes, 60), colour);
    let red = known
        .iter()
        .filter(|known| known.failure.kind == FlashKind::Red);
    assert_eq!(red.count(), RULE_SETS.len());
}

/// The grey is as bright as the red, so the first flashes are red ones only. Where a rule set counts
/// them as a synchronized red flash, no pixel of them is marked.
#[test]
fn a_red_failure_before_a_luminance_one_is_known_first_before_the_end() {
    let definition = layered(
        (30, 1),
        vec![
            (
                mask(192, 108, |x, y| !flashes(x, y)),
                toggling(BLACK, WHITE, &(80..90).collect::<Vec<_>>(), 140),
            ),
            (
                mask(192, 108, flashes),
                toggling(GREY, RED, &(10..20).collect::<Vec<_>>(), 140),
            ),
        ],
    );
    let known = known_before_the_end(&definition, colour_of(definition.colour_encoding));
    let red_first = RULE_SETS.iter().any(|rule_set| {
        let kinds: Vec<FlashKind> = known
            .iter()
            .filter(|known| known.rule_set.id == rule_set.id)
            .map(|known| known.failure.kind)
            .collect();
        kinds == [FlashKind::Red, FlashKind::Luminance]
    });
    assert!(red_first, "{known:?}");
}

#[test]
fn a_failure_of_the_relaxed_tier_is_known_before_the_end() {
    // The clips of `each_limit_of_the_relaxed_tier_marks_its_own_pixels`, without the start.
    for (step, lasts) in [(2, false), (4, true)] {
        let changes: Vec<usize> = (10..130).step_by(step).collect();
        let changes = if lasts { &changes[..] } else { &changes[..20] };
        let definition = layered(
            (30, 1),
            vec![(
                mask(192, 108, flashes),
                toggling(grey(108), grey(142), changes, 180),
            )],
        );
        let known = known_before_the_end(&definition, colour_of(definition.colour_encoding));
        assert!(
            known.iter().any(|known| match known.failure.limit {
                Limit::RelaxedFlashes => !lasts,
                Limit::RelaxedDuration { .. } => lasts,
                _ => false,
            }),
            "every {step} frames: {known:?}"
        );
    }
}

#[test]
fn a_failure_says_its_flash_area_at_its_first_frame() {
    // The whole frame joins the shape's flashes later, so the largest area is not the first one.
    let changes: Vec<usize> = (10..60).step_by(2).collect();
    let later: Vec<usize> = (30..60).step_by(2).collect();
    let definition = layered(
        (30, 1),
        vec![
            (
                mask(192, 108, |_, _| true),
                toggling(BLACK, WHITE, &later, 80),
            ),
            (
                mask(192, 108, flashes),
                toggling(BLACK, WHITE, &changes, 80),
            ),
        ],
    );
    // ITU-R measures the area on the whole frame.
    let analysis = analyse(&definition, &[ITU_R_BT1702_3]);
    let failure: &Failure = &analysis.results[0].failures[0];
    let shape = (0..108)
        .flat_map(|y| (0..192).map(move |x| u64::from(flashes(x, y))))
        .sum::<u64>();
    assert_eq!(failure.at_start.area_pixels, shape);
    assert_eq!(failure.area_pixels, 192 * 108);
    assert_eq!(
        (failure.at_start.bounds.left, failure.at_start.bounds.right),
        (20, 185)
    );
}
