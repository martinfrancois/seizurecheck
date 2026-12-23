//! Trace's display focus does not change its frame-wide failure measurements.

use seizurecheck_core::analysis::Bounds;
use seizurecheck_core::rule_set::{FlashKind, TRACE_2024, WCAG_2_3_1};

use crate::support::{BLACK, RED, WHITE, analyse, layered, mask, toggling};

#[test]
fn trace_focus_selects_the_densest_failing_place_at_the_first_frame() {
    // The default Trace field is 41.6 pixels a side on a 192 x 108 frame, in
    // a window of 42 x 42. Each block reaches its 433-pixel admission
    // threshold, a quarter of the field's 1,730.56 pixels rounded up; the
    // right block is denser.
    for colour in [WHITE, RED] {
        let pixels = mask(192, 108, |x, y| {
            (10..31).contains(&x) && (10..31).contains(&y)
                || (130..152).contains(&x) && (60..82).contains(&y)
        });
        let definition = layered(
            (30, 1),
            vec![(pixels, toggling(BLACK, colour, &[2, 3, 4, 5, 6, 7, 8], 12))],
        );
        let analysis = analyse(&definition, &[TRACE_2024, WCAG_2_3_1]);
        let trace = &analysis.results[0];
        assert_ne!(trace.failures.len(), 0);
        for failure in &trace.failures {
            assert_eq!(failure.start.frame, 8);
            assert_eq!(failure.area_pixels, 925);
            assert_eq!(
                failure.bounds,
                Bounds {
                    left: 10,
                    top: 10,
                    right: 152,
                    bottom: 82
                }
            );
            assert_eq!(failure.window, None);
            assert_eq!(
                failure.focus,
                Some(Bounds {
                    left: 110,
                    top: 40,
                    right: 152,
                    bottom: 82
                })
            );
        }
        if colour == RED {
            assert!(
                trace
                    .failures
                    .iter()
                    .any(|failure| failure.kind == FlashKind::Red)
            );
        }
        assert!(
            analysis.results[1]
                .failures
                .iter()
                .all(|failure| failure.focus.is_none())
        );
    }
}

#[test]
fn trace_focus_ties_use_row_order_and_edges_clip_to_the_frame() {
    use crate::support::{flashing_block, seven_transitions};
    let tied = layered(
        (25, 1),
        vec![(
            mask(192, 108, |x, y| {
                (50..71).contains(&x) && (20..41).contains(&y)
                    || (130..151).contains(&x) && (60..81).contains(&y)
            }),
            seven_transitions(),
        )],
    );
    let result = analyse(&tied, &[TRACE_2024]);
    assert_eq!(
        result.results[0].failures[0].focus,
        Some(Bounds {
            left: 29,
            top: 0,
            right: 71,
            bottom: 42
        })
    );
    for (definition, expected) in [
        (
            flashing_block((192, 108), (171, 87), 21, 441),
            Bounds {
                left: 150,
                top: 66,
                right: 192,
                bottom: 108,
            },
        ),
        (
            flashing_block((4, 4), (2, 2), 1, 1),
            Bounds {
                left: 1,
                top: 1,
                right: 3,
                bottom: 3,
            },
        ),
        (
            flashing_block((20, 108), (0, 78), 20, 600),
            Bounds {
                left: 0,
                top: 66,
                right: 20,
                bottom: 108,
            },
        ),
    ] {
        let result = analyse(&definition, &[TRACE_2024]);
        assert_eq!(result.results[0].failures[0].focus, Some(expected));
    }
}

#[test]
fn a_larger_later_cluster_does_not_move_the_first_frame_focus() {
    let result = analyse(&later_cluster(), &[TRACE_2024]);
    let [failure] = result.results[0].failures.as_slice() else {
        panic!("one span")
    };
    assert_eq!(failure.start.frame, 8);
    assert_eq!(failure.area_pixels, 1465);
    assert_eq!(
        failure.focus,
        Some(Bounds {
            left: 0,
            top: 0,
            right: 42,
            bottom: 42
        })
    );
    assert_eq!(
        failure.bounds,
        Bounds {
            left: 10,
            top: 10,
            right: 162,
            bottom: 92
        }
    );
}

fn later_cluster() -> seizurecheck_testgen::VideoDefinition {
    layered(
        (30, 1),
        vec![
            (
                mask(192, 108, |x, y| {
                    (10..31).contains(&x) && (10..31).contains(&y)
                }),
                toggling(BLACK, WHITE, &[2, 3, 4, 5, 6, 7, 8], 14),
            ),
            (
                mask(192, 108, |x, y| {
                    (130..162).contains(&x) && (60..92).contains(&y)
                }),
                toggling(BLACK, WHITE, &[4, 5, 6, 7, 8, 9, 10], 14),
            ),
        ],
    )
}

#[test]
fn a_time_range_focus_uses_its_first_reported_frame() {
    use crate::support::{colour_of, rendered};
    use seizurecheck_core::analysis::{Analyzer, AnalyzerOptions};
    use seizurecheck_core::time_range::{Seconds, TimeRange};
    use seizurecheck_core::viewing_condition::ViewingCondition;
    use std::num::NonZeroU64;

    let definition = later_cluster();
    let frames: Vec<_> = rendered(&definition, colour_of(definition.colour_encoding)).collect();
    let from = Seconds::new(1, NonZeroU64::new(3).unwrap());
    let mut analyzer = Analyzer::with_options(
        &[TRACE_2024],
        ViewingCondition::Default,
        *frames[0].format(),
        AnalyzerOptions {
            time_range: Some(TimeRange::new(from, None).unwrap()),
            ..Default::default()
        },
    )
    .unwrap();
    for (index, frame) in frames.iter().enumerate() {
        analyzer
            .offer(
                frame,
                frames
                    .get(index + 1)
                    .map(seizurecheck_core::frame::Frame::timestamp),
            )
            .unwrap();
    }
    let result = analyzer.finish().unwrap();
    let [failure] = result.results[0].failures.as_slice() else {
        panic!("one span")
    };
    assert_eq!(failure.start.frame, 10);
    assert_eq!(
        failure.focus,
        Some(Bounds {
            left: 120,
            top: 50,
            right: 162,
            bottom: 92
        })
    );
}

#[test]
fn focus_uses_the_stated_viewing_window_and_is_independent_of_threads() {
    use crate::support::{analyse_frames_on_threads, colour_of, rendered};
    use seizurecheck_core::viewing_condition::{Length, Screen, ViewingCondition};
    use std::num::NonZeroUsize;

    let definition = later_cluster();
    // At 0.1 pixels per millimetre and a 2000 mm viewing distance, the
    // 10-degree square is 31.01 pixels a side, in a window of 32 x 32, not
    // the default 42 x 42.
    let viewing =
        ViewingCondition::stated(Screen::millimetres(1920, 1080), Length::millimetres(2000))
            .unwrap();
    let run = |threads| {
        analyse_frames_on_threads(
            viewing,
            rendered(&definition, colour_of(definition.colour_encoding)),
            &[TRACE_2024],
            NonZeroUsize::new(threads).unwrap(),
        )
    };
    let first = run(1);
    assert_eq!(
        first.results[0].failures[0].focus,
        Some(Bounds {
            left: 0,
            top: 0,
            right: 32,
            bottom: 32
        })
    );
    for threads in [2, 3, 16] {
        assert_eq!(run(threads), first);
    }
}

#[test]
fn only_trace_failures_have_a_display_focus() {
    use crate::support::flashing_block;
    use seizurecheck_core::rule_set::{RULE_SETS, RuleSetId};
    let analysis = analyse(&flashing_block((4, 4), (0, 0), 4, 16), &RULE_SETS);
    for result in &analysis.results {
        for failure in &result.failures {
            assert_eq!(
                failure.focus.is_some(),
                result.rule_set.id == RuleSetId::Trace2024
            );
        }
    }
}
