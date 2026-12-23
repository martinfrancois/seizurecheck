//! The pixels over a limit at the first frame of a failure, marked from a
//! second count of the frames before it.

use core::num::{NonZeroU64, NonZeroUsize};

use seizurecheck_core::analysis::{Analysis, Failure, Limit, MarkedPixels, Marker, ToMark};
use seizurecheck_core::frame::Frame;
use seizurecheck_core::rule_set::{
    FlashKind, ISO_9241_391, ITU_R_BT1702_3, NHK_JBA_2020, RULE_SETS, RuleSetId,
};
use seizurecheck_core::time_range::Seconds;
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_testgen::VideoDefinition;

use crate::support::{
    BLACK, RED, WHITE, analyse, colour_of, grey, layered, mask, rendered, toggling,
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

/// Marks each of `wanted` in the `frames` from `before` ahead of its first frame.
fn marked(frames: &[Frame], wanted: &ToMark, before: u64) -> Option<MarkedPixels> {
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
        let found = marked(&frames, wanted, margin_in_frames(wanted, rate.numerator))
            .unwrap_or_else(|| panic!("no pixels marked for {wanted:?}"));
        assert_eq!(found.pixels(), pixels, "{wanted:?}");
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
        assert_eq!(marked(&frames, wanted, 5), None, "{wanted:?}");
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
