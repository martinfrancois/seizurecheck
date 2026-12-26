//! The marked pictures of the HTML report: the first frame of a failure with the pixels over the
//! limit in white.
//!
//! The analysis keeps no picture of the pixels it counts. For the first failures of each rule set
//! the frames before the failure are decoded and counted once more, after the analysis has ended,
//! and only when an HTML report is written. Why:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.

use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::thread;

use seizurecheck_core::analysis::{Analysis, Bounds, Failure, Limit, MarkedPixels, Marker, ToMark};
use seizurecheck_core::frame::{Frame, Timestamp};
use seizurecheck_core::time_range::Seconds;
use seizurecheck_decode::{Options, Presentation, PresentedVideo};
use seizurecheck_report::{Mark, MarkedPicture, NotMarked};

use crate::mapping::Entry;
use crate::steps::Progress;
use crate::stills::{Scaled, encode_scaled, outline_for, scaled};

/// How many failures of each rule set get a marked picture.
const MARKED_FAILURES: NonZeroU32 = NonZeroU32::new(3).expect("three is above 0");

/// Where the decoder cannot seek, the last frame up to which it reads the file from the start
/// instead: about half a minute of video.
const READ_FROM_THE_START: u64 = 1_000;

/// The most stretches counted at the same time.
const STRETCHES_AT_ONCE: usize = 3;

/// The threads that one stretch keeps busy at least. With fewer for each, stretches counted at the
/// same time only wait for each other.
const THREADS_OF_A_STRETCH: usize = 4;

/// How many stretches to count at the same time on `threads` threads each, on a machine with
/// `processors`, with `left` bytes of memory, when one needs `estimate` bytes at most. At least
/// one, and no more than one when the memory is not known or when the user keeps processors free
/// with fewer threads.
pub(super) fn stretches_at_once(
    threads: NonZeroUsize,
    processors: NonZeroUsize,
    left: Option<u64>,
    estimate: u64,
) -> usize {
    if threads < processors {
        return 1;
    }
    let fitting = left.map_or(1, |left| left / estimate.max(1));
    usize::try_from(fitting)
        .unwrap_or(usize::MAX)
        .min(threads.get() / THREADS_OF_A_STRETCH)
        .clamp(1, STRETCHES_AT_ONCE)
}

/// The file as the analysis read it.
pub(super) struct Source<'a> {
    pub(super) path: &'a Path,
    pub(super) options: &'a Options,
    /// The timestamp of the first frame.
    pub(super) first: Timestamp,
    pub(super) threads: NonZeroUsize,
}

/// A failure to mark, with where its mark goes.
struct Wanted {
    failure: ToMark,
    /// The rectangle its still frames outline.
    outline: Bounds,
    /// The place of its mark in the list of marks.
    mark: usize,
}

/// Frames to count once more, by timestamp and inclusive, for the failures that start in them.
struct Stretch {
    from: Timestamp,
    to: Timestamp,
    wanted: Vec<Wanted>,
}

/// What the report shows of the pixels over the limit, before any frame is counted once more.
pub(super) struct Plan {
    marks: Vec<Mark>,
    wanted: Vec<Wanted>,
}

/// Plans a mark for each failure that `analysis` found in the frames as decoded, which `entries`
/// holds in the report's words. `one_display` says whether the file was measured with the light of
/// one display.
pub(super) fn plan(analysis: &Analysis, entries: &[Entry], one_display: bool) -> Plan {
    let mut marks = Vec::new();
    let mut wanted = Vec::new();
    for (result, entry) in analysis.results.iter().zip(entries) {
        let mut marked = 0;
        for (index, still) in entry.stills.iter().enumerate() {
            let reason = if one_display {
                match result.failures.get(index) {
                    // The pattern failures follow the flash failures.
                    None => NotMarked::Pattern,
                    Some(failure) => match why_uncountable(failure) {
                        Some(reason) => reason,
                        None if marked == MARKED_FAILURES.get() => {
                            NotMarked::AfterTheFirst(MARKED_FAILURES)
                        }
                        None => {
                            marked += 1;
                            wanted.push(Wanted {
                                failure: ToMark {
                                    rule_set: result.rule_set,
                                    numbers: result.numbers,
                                    failure: *failure,
                                },
                                outline: still.outline,
                                mark: marks.len(),
                            });
                            NotMarked::NotCountedAgain
                        }
                    },
                }
            } else {
                NotMarked::SeveralDisplays
            };
            marks.push(Mark {
                rule_set: entry.result.id.clone(),
                failure: index,
                picture: Err(reason),
            });
        }
    }
    Plan { marks, wanted }
}

impl Plan {
    /// Whether [`Self::carry_out`] reads the file again.
    pub(super) fn reads_the_file(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// Counts the frames before the failures to mark once more, up to `at_once` stretches at the
    /// same time, and gives the mark of every failure.
    pub(super) fn carry_out(
        self,
        source: &Source<'_>,
        analysis: &Analysis,
        at_once: usize,
        progress: &dyn Progress,
    ) -> Vec<Mark> {
        let mut marks = self.marks;
        if self.wanted.is_empty() {
            return marks;
        }
        progress.pass("counting the marked pixels", None, 95);
        let stretches = stretches(self.wanted, source.first);
        let pictures = side_by_side(&stretches, at_once, |stretch| {
            count_again(source, analysis, stretch, progress)
        });
        for (mark, picture) in pictures.into_iter().flatten() {
            marks[mark].picture = Ok(picture);
        }
        marks
    }
}

/// The threads or the decoder of a count could not be started.
struct NotStarted;

/// What `count` gives for each of `items`, in any order, with up to `at_once` counted at the same
/// time. One that could not start beside the others is counted alone after them, so that no
/// result depends on how many run at once.
fn side_by_side<T: Sync, R: Send>(
    items: &[T],
    at_once: usize,
    count: impl Fn(&T) -> Result<R, NotStarted> + Sync,
) -> Vec<R> {
    let next = Mutex::new(items.iter());
    let work = || {
        let mut results = Vec::new();
        loop {
            let item = next.lock().unwrap_or_else(PoisonError::into_inner).next();
            let Some(item) = item else {
                return results;
            };
            results.push(count(item).map_err(|NotStarted| item));
        }
    };
    let results = thread::scope(|scope| {
        // Without another thread this one counts every item.
        let others: Vec<_> = (1..at_once.min(items.len()))
            .filter_map(|_| thread::Builder::new().spawn_scoped(scope, work).ok())
            .collect();
        let mut results = work();
        for other in others {
            results.extend(
                other
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            );
        }
        results
    });
    results
        .into_iter()
        .filter_map(|result| match result {
            Ok(result) => Some(result),
            Err(item) if at_once > 1 => count(item).ok(),
            Err(_) => None,
        })
        .collect()
}

/// The marks of the failures found in the fields, which follow those found in the frames in each
/// rule set's list: none has a picture.
pub(super) fn of_fields(fields: &[Entry], frames: &[Entry]) -> Vec<Mark> {
    fields
        .iter()
        .zip(frames)
        .flat_map(|(fields, frames)| {
            let before = frames.result.failures.len();
            (0..fields.result.failures.len()).map(move |index| Mark {
                rule_set: fields.result.id.clone(),
                failure: before + index,
                picture: Err(NotMarked::FoundInFields),
            })
        })
        .collect()
}

/// Why no count of single pixels decided `failure`, or `None` when one did.
fn why_uncountable(failure: &Failure) -> Option<NotMarked> {
    match failure.limit {
        Limit::SceneChanges => Some(NotMarked::CountedOverTheWholePicture),
        Limit::MovingFlashes => Some(NotMarked::MovesAcrossThePicture),
        Limit::Flashes
        | Limit::RelaxedFlashes
        | Limit::RelaxedStrength
        | Limit::RelaxedDuration { .. } => {
            (!ToMark::counts_each_pixel(failure)).then_some(NotMarked::ChangesTogether)
        }
    }
}

/// The frames to count for each of `wanted`, with those that overlap in one stretch. No stretch
/// starts before `first`, the first frame of the file.
fn stretches(mut wanted: Vec<Wanted>, first: Timestamp) -> Vec<Stretch> {
    wanted.sort_by_key(|wanted| wanted.failure.failure.start.frame);
    let mut stretches: Vec<Stretch> = Vec::new();
    for wanted in wanted {
        let margins = wanted.failure.margins();
        let start = wanted.failure.failure.start.timestamp;
        let ticks = |seconds| ticks_at_least(seconds, start);
        let from = Timestamp {
            pts: start
                .pts
                .saturating_sub(ticks(margins.before))
                .max(first.pts),
            ..start
        };
        let to = Timestamp {
            pts: start.pts.saturating_add(ticks(margins.after)),
            ..start
        };
        match stretches.last_mut() {
            Some(last) if from.pts <= last.to.pts => {
                // A failure that looks back further can start before the stretch it joins.
                last.from.pts = last.from.pts.min(from.pts);
                last.to.pts = last.to.pts.max(to.pts);
                last.wanted.push(wanted);
            }
            _ => stretches.push(Stretch {
                from,
                to,
                wanted: vec![wanted],
            }),
        }
    }
    stretches
}

/// `seconds` in ticks of the time base of `at`, rounded up.
fn ticks_at_least(seconds: Seconds, at: Timestamp) -> i64 {
    let ticks = u128::from(seconds.numerator()) * u128::from(at.time_base.denominator());
    let per_second = u128::from(seconds.denominator().get()) * u128::from(at.time_base.numerator());
    i64::try_from(ticks.div_ceil(per_second)).unwrap_or(i64::MAX)
}

/// Counts the frames of `stretch` once more and gives the picture of each failure whose count
/// came out the same, with the place of its mark. Whatever goes wrong here costs a picture and no
/// verdict, so an error gives fewer pictures. Only a count that did not start is told apart.
fn count_again(
    source: &Source<'_>,
    analysis: &Analysis,
    stretch: &Stretch,
    progress: &dyn Progress,
) -> Result<Vec<(usize, MarkedPicture)>, NotStarted> {
    let mut marker = Marker::new(
        analysis.viewing_condition,
        analysis.format,
        source.threads,
        stretch.wanted.iter().map(|wanted| wanted.failure).collect(),
    )
    .map_err(|_| NotStarted)?;
    let Some(frames) = frames_from(source, stretch)? else {
        return Ok(Vec::new());
    };
    let mut pictures: Vec<Option<Scaled>> = stretch.wanted.iter().map(|_| None).collect();
    for frame in frames.take_while(|frame| frame.timestamp().pts <= stretch.to.pts) {
        if marker.push(&frame).is_err() {
            return Ok(Vec::new());
        }
        progress.frame();
        for (picture, wanted) in pictures.iter_mut().zip(&stretch.wanted) {
            if wanted.failure.failure.start.timestamp == frame.timestamp() {
                *picture = Some(scaled(&frame));
            }
        }
    }
    let frame_pixels = u64::from(analysis.format.width) * u64::from(analysis.format.height);
    let mut png_scratch = Vec::new();
    let counted = stretch
        .wanted
        .iter()
        .zip(marker.finish())
        .zip(pictures)
        .filter_map(|((wanted, pixels), picture)| {
            let (pixels, picture) = (pixels?, picture?);
            let (width, height) = (picture.image.width, picture.image.height);
            let shown = Scaled {
                image: picture
                    .image
                    .with_marked_pixels(&scaled_marks(&pixels, analysis, &picture)),
                factor: picture.factor,
            };
            Some((
                wanted.mark,
                MarkedPicture {
                    width,
                    height,
                    data_uri: encode_scaled(&shown, &mut png_scratch).data_uri,
                    outline: outline_for(wanted.outline, width, height, picture.factor),
                    pixels: pixels.pixels(),
                    frame_pixels: NonZeroU64::new(frame_pixels)?,
                    transitions: pixels.transitions(),
                },
            ))
        })
        .collect();
    Ok(counted)
}

/// For each pixel of `picture`, whether any pixel of the frame that it stands for is marked, so
/// that a small marked area does not vanish.
fn scaled_marks(pixels: &MarkedPixels, analysis: &Analysis, picture: &Scaled) -> Vec<bool> {
    let size = |value: u32| usize::try_from(value).expect("a frame fits in memory");
    let (width, height) = (size(analysis.format.width), size(analysis.format.height));
    let (columns, factor) = (size(picture.image.width.get()), size(picture.factor));
    let mut marked = vec![false; columns * size(picture.image.height.get())];
    for y in 0..height {
        for x in 0..width {
            marked[y / factor * columns + x / factor] |= pixels.is_marked(x, y);
        }
    }
    marked
}

/// The frames of the file from the one on screen at the start of `stretch` on, or `None` when they
/// cannot be reached without reading much of the file again.
fn frames_from(
    source: &Source<'_>,
    stretch: &Stretch,
) -> Result<Option<impl Iterator<Item = Frame>>, NotStarted> {
    let open = || {
        PresentedVideo::open_with(source.path, source.options, Presentation::StoredPictures)
            .map_err(|_| NotStarted)
    };
    let mut video = open()?;
    let mut sought = None;
    if stretch.from.pts > source.first.pts {
        sought = video.seek_replay_from(stretch.from);
        if sought.is_none() {
            let last = stretch.wanted.last();
            if last.is_none_or(|last| last.failure.failure.start.frame > READ_FROM_THE_START) {
                return Ok(None);
            }
            video = open()?;
        }
    }
    let mut frames = sought
        .into_iter()
        .chain(video.map_while(Result::ok))
        .peekable();
    let Some(mut on_screen) = frames.next() else {
        return Ok(None);
    };
    while let Some(next) = frames.next_if(|next| next.timestamp().pts <= stretch.from.pts) {
        on_screen = next;
    }
    Ok(Some(std::iter::once(on_screen).chain(frames)))
}

#[cfg(test)]
mod tests {
    use super::{
        NotStarted, Stretch, Wanted, side_by_side, stretches, stretches_at_once, ticks_at_least,
    };
    use seizurecheck_core::analysis::{Analyzer, Bounds, Limit, ToMark};
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use seizurecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RuleSet, TRACE_2024};
    use seizurecheck_core::time_range::Seconds;
    use seizurecheck_core::viewing_condition::ViewingCondition;
    use std::num::{NonZeroU64, NonZeroUsize};
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    fn at(pts: i64) -> Timestamp {
        Timestamp {
            pts,
            time_base: TimeBase::new(1, 30).expect("a time base"),
        }
    }

    /// A failure of `rule_set` that starts at frame `start`, taken from an analysis of a flash.
    fn wanted(rule_set: &RuleSet, start: i64) -> Wanted {
        let format = FrameFormat {
            width: 8,
            height: 8,
            bit_depth: BitDepth::new(8).expect("a bit depth"),
            colour: ColourDescription {
                primaries: Primaries::Bt709,
                transfer: Transfer::Srgb,
                matrix: Matrix::Identity,
                range: Range::Full,
            },
            field_order: FieldOrder::Progressive,
        };
        let mut analyzer = Analyzer::new(&[ITU_R_BT1702_3], ViewingCondition::Default, format)
            .expect("a format to analyse");
        for index in 0..30 {
            let level = if index % 2 == 0 { 0 } else { 255 };
            let frame = Frame::new(format, at(index), Pixels::PackedRgb(vec![level; 8 * 8 * 3]))
                .expect("a frame");
            analyzer.push(&frame).expect("frames in order");
        }
        let analysis = analyzer.finish().expect("some frames");
        let mut failure = analysis.results[0].failures[0];
        failure.start.timestamp = at(start);
        failure.start.frame = u64::try_from(start).expect("a frame number");
        Wanted {
            failure: ToMark {
                rule_set: *rule_set,
                numbers: analysis.results[0].numbers,
                failure,
            },
            outline: Bounds {
                left: 0,
                top: 0,
                right: 8,
                bottom: 8,
            },
            mark: 0,
        }
    }

    fn spans(stretches: &[Stretch]) -> Vec<(i64, i64, usize)> {
        stretches
            .iter()
            .map(|stretch| (stretch.from.pts, stretch.to.pts, stretch.wanted.len()))
            .collect()
    }

    #[test]
    fn a_stretch_starts_as_far_back_as_the_rule_set_looks_and_not_before_the_file() {
        // ITU-R looks back three seconds and 66 ms, 91.98 frames of 1/30 s, and waits for none.
        let far = stretches(vec![wanted(&ITU_R_BT1702_3, 900)], at(0));
        assert_eq!(spans(&far), [(808, 900, 1)]);
        let near = stretches(vec![wanted(&ITU_R_BT1702_3, 20)], at(5));
        assert_eq!(spans(&near), [(5, 20, 1)]);
        // Trace waits for the frames of its synchrony interval.
        let [trace] = &stretches(vec![wanted(&TRACE_2024, 900)], at(0))[..] else {
            panic!("one stretch");
        };
        assert!(trace.from.pts < 838 && trace.to.pts > 900);
    }

    #[test]
    fn failures_whose_stretches_overlap_are_counted_together() {
        // How long relaxed flashes lasted takes a longer look back.
        let mut lasting = wanted(&NHK_JBA_2020, 910);
        let start = lasting.failure.failure.start;
        lasting.failure.failure.limit = Limit::RelaxedDuration {
            since: start,
            until: start,
        };
        let joined = stretches(
            vec![
                wanted(&ITU_R_BT1702_3, 2_000),
                wanted(&ITU_R_BT1702_3, 900),
                lasting,
            ],
            at(0),
        );
        assert_eq!(joined.len(), 2);
        // The stretch starts where the failure that looks back further needs it.
        assert!(joined[0].from.pts < 808, "{}", joined[0].from.pts);
        assert_eq!((joined[0].to.pts, joined[0].wanted.len()), (910, 2));
        assert_eq!(spans(&joined[1..]), [(1_908, 2_000, 1)]);
    }

    #[test]
    fn as_many_stretches_are_counted_at_once_as_the_memory_and_the_threads_allow() {
        let number = |number| NonZeroUsize::new(number).expect("above 0");
        let at_once = |threads, left| stretches_at_once(number(threads), number(1), left, 5_000);
        assert_eq!(at_once(24, Some(9_999)), 1);
        assert_eq!(at_once(24, Some(10_000)), 2);
        assert_eq!(at_once(24, Some(u64::MAX)), 3);
        assert_eq!(at_once(24, Some(0)), 1);
        assert_eq!(at_once(24, None), 1);
        assert_eq!(at_once(12, Some(u64::MAX)), 3);
        assert_eq!(at_once(11, Some(u64::MAX)), 2);
        assert_eq!(at_once(7, Some(u64::MAX)), 1);
        assert_eq!(at_once(1, Some(u64::MAX)), 1);
        // Whoever asks for fewer threads than there are processors keeps the others free.
        let on_24_processors =
            |threads| stretches_at_once(number(threads), number(24), Some(u64::MAX), 5_000);
        assert_eq!(on_24_processors(23), 1);
        assert_eq!(on_24_processors(24), 3);
    }

    #[test]
    fn what_cannot_start_beside_the_others_is_counted_alone_after_them() {
        // The first three calls wait for each other, so three threads take one item each. Only the
        // calling thread can start its count.
        let (together, calls) = (Barrier::new(3), AtomicUsize::new(0));
        let caller = thread::current().id();
        let mut counted = side_by_side(&[1, 2, 3], 3, |item| {
            if calls.fetch_add(1, Ordering::SeqCst) < 3 {
                together.wait();
            }
            (thread::current().id() == caller)
                .then_some(item * 10)
                .ok_or(NotStarted)
        });
        counted.sort_unstable();
        assert_eq!(counted, [10, 20, 30]);
        assert_eq!(calls.into_inner(), 5);
    }

    #[test]
    fn what_cannot_start_alone_is_left_out_after_one_try() {
        let calls = AtomicUsize::new(0);
        let counted = side_by_side(&[1, 2, 3], 1, |item| {
            calls.fetch_add(1, Ordering::SeqCst);
            (*item != 2).then_some(*item).ok_or(NotStarted)
        });
        assert_eq!(counted, [1, 3]);
        assert_eq!(calls.into_inner(), 3);
    }

    #[test]
    fn a_time_becomes_at_least_as_many_ticks() {
        let seconds = |numerator, denominator| {
            Seconds::new(numerator, NonZeroU64::new(denominator).expect("not 0"))
        };
        assert_eq!(ticks_at_least(seconds(2, 1), at(0)), 60);
        assert_eq!(ticks_at_least(seconds(66, 1_000), at(0)), 2);
        assert_eq!(ticks_at_least(seconds(0, 1), at(0)), 0);
    }
}
