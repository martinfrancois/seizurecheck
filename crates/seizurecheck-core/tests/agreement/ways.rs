//! The ways seizurecheck can analyse the same frames, and what differs between them.
//!
//! The result of a rule set must not depend on the way: with the other rule sets or without, one
//! frame at a time or in batches, on one thread or on several. The reference is one frame at a
//! time and each rule set alone, because no runs are shared then and no frames are batched.

use std::fmt::Debug;
use std::num::NonZeroUsize;
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};

use seizurecheck_core::analysis::{
    Analysis, Analyzer, AnalyzerOptions, FlashFailures, ParallelAnalyzer, ParallelOptions,
    RuleSetResult, ToMark, Verdict,
};
use seizurecheck_core::frame::{Frame, Timestamp};
use seizurecheck_core::rule_set::{RULE_SETS, RuleSet, RuleSetId};
use seizurecheck_core::viewing_condition::ViewingCondition;

/// What the comparison of one clip found.
#[derive(Default)]
pub struct Compared {
    /// Whether each rule set of [`RULE_SETS`] fails the clip, by the reference.
    pub fails: [bool; RULE_SETS.len()],
    /// The ways whose result differs from the reference, with the first place it does.
    pub differences: Vec<String>,
    /// How many failures for flashes were known before the patterns were read again.
    pub known_ahead: u64,
}

/// Compares every way of analysing `frames`. The batches come in `ranges`.
pub fn compare(frames: &[Frame], ranges: &[Range<usize>]) -> Compared {
    let mut compared = Compared::default();
    let mut known_ahead = 0;
    let mut references = Vec::new();
    for (rule_set, fails) in RULE_SETS.iter().zip(&mut compared.fails) {
        match caught(|| one_at_a_time(&[*rule_set], frames, 1)) {
            Ok(analysis) => {
                *fails = analysis.results[0].verdict == Verdict::Fail;
                references.push(analysis);
            }
            Err(message) => {
                let name = rule_set.short_name;
                let difference = format!("{name} alone, one frame at a time: {message}");
                compared.differences.push(difference);
                return compared;
            }
        }
    }
    let mut check =
        |way: &str, analysis: Result<Analysis, String>, references: &[Analysis]| match analysis {
            Ok(analysis) => {
                for (result, reference) in analysis.results.iter().zip(references) {
                    let expected = &reference.results[0];
                    if result != expected {
                        let place = first_difference(result, expected);
                        let name = expected.rule_set.short_name;
                        compared.differences.push(format!("{way}, {name}: {place}"));
                    }
                }
            }
            Err(message) => compared.differences.push(format!("{way}: {message}")),
        };
    let all = caught(|| one_at_a_time(&RULE_SETS, frames, 4));
    check("together, one frame at a time", all, &references);
    let all = caught(|| in_batches(&RULE_SETS, frames, ranges));
    check("together, in batches", all, &references);
    let all = caught(|| as_the_command(&RULE_SETS, frames, &mut known_ahead));
    check("together, as the command", all, &references);
    let all = caught(|| as_the_command_with_less_memory(&RULE_SETS, frames));
    check(
        "together, as the command with less memory",
        all,
        &references,
    );
    for (rule_set, reference) in RULE_SETS.iter().zip(&references) {
        let alone = caught(|| in_batches(&[*rule_set], frames, ranges));
        check("alone, in batches", alone, std::slice::from_ref(reference));
        if rule_set.pattern.is_some() {
            let alone = caught(|| as_the_command(&[*rule_set], frames, &mut known_ahead));
            check(
                "alone, as the command",
                alone,
                std::slice::from_ref(reference),
            );
        }
        if [RuleSetId::OfcomAnnex1, RuleSetId::Iso9241_391].contains(&rule_set.id) {
            let alone = caught(|| as_the_command_with_less_memory(&[*rule_set], frames));
            check(
                "alone, as the command with less memory",
                alone,
                std::slice::from_ref(reference),
            );
        }
    }
    compared.known_ahead = known_ahead;
    compared
}

/// What `analysis` gives, or the message it panicked with.
fn caught(analysis: impl FnOnce() -> Analysis) -> Result<Analysis, String> {
    catch_unwind(AssertUnwindSafe(analysis)).map_err(|panic| {
        let message = panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(ToString::to_string));
        format!("panicked: {}", message.unwrap_or_default())
    })
}

fn threads(count: usize) -> NonZeroUsize {
    NonZeroUsize::new(count).expect("at least one thread")
}

fn one_at_a_time(rule_sets: &[RuleSet], frames: &[Frame], count: usize) -> Analysis {
    let options = AnalyzerOptions {
        threads: threads(count),
        flash_maps: true,
        ..AnalyzerOptions::default()
    };
    let format = *frames[0].format();
    let mut analyzer =
        Analyzer::with_options(rule_sets, ViewingCondition::Default, format, options)
            .expect("content the rule sets measure");
    for frame in frames {
        analyzer.push(frame).expect("frames in order");
    }
    analyzer.finish().expect("frames")
}

/// The options of a batched analysis on `count` threads.
fn options(count: usize) -> ParallelOptions {
    ParallelOptions {
        threads: threads(count),
        pattern_bounds: true,
        image_bytes: 1 << 22,
        queue_capacity: 64,
        flash_maps: true,
        ..ParallelOptions::default()
    }
}

fn parallel(rule_sets: &[RuleSet], frames: &[Frame], options: ParallelOptions) -> ParallelAnalyzer {
    let format = *frames[0].format();
    ParallelAnalyzer::with_options(rule_sets, ViewingCondition::Default, format, options)
        .expect("content the rule sets measure")
}

/// Feeds the frames of `range`, each with the time of the frame after it.
fn feed(analyzer: &mut ParallelAnalyzer, frames: &[Frame], range: Range<usize>) {
    analyzer
        .feed(|offer| {
            for index in range {
                let next = frames.get(index + 1).map(Frame::timestamp);
                offer(frames[index].clone(), next).expect("frames in order");
            }
        })
        .expect("a feed");
}

/// Reads the stretches again that the patterns need, and finishes. Patterns that stay open are
/// measured one frame at a time on every frame, as the command does.
fn replay_and_finish(
    mut analyzer: ParallelAnalyzer,
    rule_sets: &[RuleSet],
    frames: &[Frame],
) -> Analysis {
    let mut stretches = analyzer.replay_stretches(None);
    while !stretches.is_empty() {
        for position in stretches.into_iter().flat_map(|(first, last)| first..=last) {
            let index = usize::try_from(position).expect("a frame");
            analyzer.replay(position, &frames[index]);
            if analyzer.replay_needs_retry() {
                break;
            }
        }
        stretches = analyzer.retry_stretches();
    }
    let analysis = analyzer.finish(None).expect("frames");
    analysis.unwrap_or_else(|| one_at_a_time(rule_sets, frames, 4))
}

fn in_batches(rule_sets: &[RuleSet], frames: &[Frame], ranges: &[Range<usize>]) -> Analysis {
    let mut analyzer = parallel(rule_sets, frames, options(4));
    for range in ranges {
        feed(&mut analyzer, frames, range.clone());
    }
    replay_and_finish(analyzer, rule_sets, frames)
}

/// The analysis with all that the command turns on when it has the memory: recent frames kept
/// for the patterns, more pattern workers, buffers given back early and stretches read again
/// side by side. Adds to `known_ahead` the failures for flashes known before that.
fn as_the_command(rule_sets: &[RuleSet], frames: &[Frame], known_ahead: &mut u64) -> Analysis {
    let format = frames[0].format();
    let pixels = usize::try_from(format.width * format.height).expect("a small picture");
    let options = ParallelOptions {
        pattern_workers: Some(4),
        recent_bytes: pixels * 6 * 256,
        ..options(8)
    };
    let mut analyzer = parallel(rule_sets, frames, options);
    feed(&mut analyzer, frames, 0..frames.len());
    analyzer.replay_recent(None, |_, _| {});
    analyzer.allow_retry();
    let released = analyzer.release_pass1_buffers_if_ready();
    let ahead = analyzer.flash_failures_before_the_replay();
    let read = |(): &mut (),
                first: u64,
                last: u64,
                _: Option<Timestamp>,
                needed: &dyn Fn(u64) -> bool,
                emit: &mut dyn FnMut(u64, Option<Frame>) -> bool| {
        for position in first..=last {
            let frame = &frames[usize::try_from(position).expect("a frame")];
            if !emit(position, needed(position).then(|| frame.clone())) {
                break;
            }
        }
    };
    if analyzer.replay_parallel(None, 2, || (), read) {
        let analysis = analyzer.finish(None).expect("frames");
        let analysis = analysis.unwrap_or_else(|| one_at_a_time(rule_sets, frames, 4));
        assert!(
            released,
            "a replay side by side begins with the buffers given back"
        );
        if let Some(ahead) = ahead {
            *known_ahead += assert_known_ahead(&ahead, &analysis);
        }
        return analysis;
    }
    replay_and_finish(analyzer, rule_sets, frames)
}

/// The command counts the pixels of a failure before the analysis ends when it knows the failure
/// already. Once the buffers of the first pass are given back, these are all the failures of the result,
/// in the same order. Gives how many there are.
fn assert_known_ahead(ahead: &[FlashFailures], analysis: &Analysis) -> u64 {
    assert_eq!(ahead.len(), analysis.results.len());
    let mut known = 0;
    for (ahead, result) in ahead.iter().zip(&analysis.results) {
        let to_mark = |failure: &_| ToMark {
            rule_set: result.rule_set,
            numbers: result.numbers,
            failure: *failure,
        };
        assert_eq!(
            (ahead.rule_set, ahead.numbers),
            (result.rule_set, result.numbers)
        );
        let mut found = ahead
            .failures
            .iter()
            .filter(|failure| ToMark::counts_each_pixel(failure));
        let wanted = result
            .failures
            .iter()
            .filter(|failure| ToMark::counts_each_pixel(failure));
        for failure in wanted {
            let found = found.next().map(&to_mark);
            assert!(
                found.is_some_and(|found| found.counts_as(&to_mark(failure))),
                "{}: {failure:?} is not known ahead, but {found:?}",
                result.rule_set.short_name
            );
            known += 1;
        }
        let more = found.next();
        assert!(more.is_none(), "{}: {more:?}", result.rule_set.short_name);
    }
    known
}

/// The analysis as the command runs it when the memory is not enough for all of that: small
/// batches, short queues, and the buffers given back before the stretches are read again.
fn as_the_command_with_less_memory(rule_sets: &[RuleSet], frames: &[Frame]) -> Analysis {
    let options = ParallelOptions {
        image_bytes: 0,
        queue_capacity: 4,
        pattern_workers: Some(2),
        pattern_queue: Some(8),
        batch_frames: Some(4),
        ..options(4)
    };
    let mut analyzer = parallel(rule_sets, frames, options);
    feed(&mut analyzer, frames, 0..frames.len());
    analyzer.replay_recent(None, |_, _| {});
    analyzer.allow_retry();
    analyzer.release_pass1_buffers_if_ready();
    replay_and_finish(analyzer, rule_sets, frames)
}

/// The first place where two results differ, with some of what comes before it.
fn first_difference(result: &RuleSetResult, expected: &RuleSetResult) -> String {
    let verdicts = if result.verdict == expected.verdict {
        String::new()
    } else {
        format!(
            "VERDICT {:?}, expected {:?}. ",
            result.verdict, expected.verdict
        )
    };
    let parts: [(&str, &dyn Debug, &dyn Debug); 5] = [
        ("failures", &result.failures, &expected.failures),
        (
            "transition counts",
            &result.transition_counts,
            &expected.transition_counts,
        ),
        ("warnings", &result.warnings, &expected.warnings),
        ("patterns", &result.pattern, &expected.pattern),
        ("the result", result, expected),
    ];
    for (name, got, wanted) in parts {
        let (got, wanted) = (format!("{got:?}"), format!("{wanted:?}"));
        if got != wanted {
            let same = got
                .bytes()
                .zip(wanted.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let part = |text: &str| -> String {
                let from = same.saturating_sub(150);
                let bytes = text.as_bytes();
                let to = bytes.len().min(same + 100);
                String::from_utf8_lossy(&bytes[from.min(to)..to]).into_owned()
            };
            return format!(
                "{verdicts}{name}:\n      got      ...{}\n      expected ...{}",
                part(&got),
                part(&wanted)
            );
        }
    }
    format!("{verdicts}equal in print")
}
