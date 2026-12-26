//! The marked pictures of the HTML report: the first frame of a failure with the pixels over the
//! limit in white.
//!
//! The analysis keeps no picture of the pixels it counts. For the first failures of each rule set
//! the frames before the failure are decoded and counted once more, after the analysis has ended,
//! and only when an HTML report is written. Why:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md`.

use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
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

/// How many stretches are counted at the same time.
const STRETCHES_AT_ONCE: usize = 3;

/// How many decoded frames wait for a rule set that counts more slowly than the decoder reads.
const FRAMES_AHEAD: usize = 4;

/// The file as the analysis read it.
pub(super) struct Source<'a> {
    pub(super) path: &'a Path,
    pub(super) options: &'a Options,
    /// The timestamp of the first frame.
    pub(super) first: Timestamp,
    pub(super) threads: NonZeroUsize,
}

/// A failure to mark, with where its mark goes.
#[derive(Clone)]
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

    /// Counts the frames before the failures to mark once more, several stretches at the same time,
    /// and gives the mark of every failure.
    pub(super) fn carry_out(
        self,
        source: &Source<'_>,
        analysis: &Analysis,
        progress: &dyn Progress,
    ) -> Vec<Mark> {
        let mut marks = self.marks;
        if self.wanted.is_empty() {
            return marks;
        }
        progress.pass("counting the marked pixels", None, 95);
        let stretches = stretches(self.wanted, source.first);
        let most = std::env::var("SC_AT_ONCE")
            .ok()
            .and_then(|most| most.parse().ok())
            .unwrap_or(STRETCHES_AT_ONCE);
        let at_once = stretches.len().min(most).min(source.threads.get());
        let threads = source.threads.get().div_ceil(at_once);
        let next = Mutex::new(stretches.iter());
        let pictures = thread::scope(|scope| {
            let workers: Vec<_> = (0..at_once)
                .map(|_| {
                    scope.spawn(|| {
                        let mut pictures = Vec::new();
                        loop {
                            let stretch =
                                next.lock().unwrap_or_else(PoisonError::into_inner).next();
                            let Some(stretch) = stretch else {
                                return pictures;
                            };
                            pictures
                                .extend(count_again(source, analysis, stretch, threads, progress));
                        }
                    })
                })
                .collect();
            workers.into_iter().flat_map(joined).collect::<Vec<_>>()
        });
        for (mark, picture) in pictures {
            marks[mark].picture = Ok(picture);
        }
        marks
    }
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

/// What a thread of the second count gives. A panic in it goes on in the caller.
fn joined<T>(thread: thread::ScopedJoinHandle<'_, T>) -> T {
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Counts the frames of `stretch` once more and gives the picture of each failure whose count
/// came out the same, with the place of its mark. Whatever goes wrong here costs a picture and no
/// verdict, so an error gives fewer pictures.
///
/// One thread decodes the frames. Each rule set counts them on its own, with its share of
/// `threads`, because no rule set's count depends on another's.
fn count_again(
    source: &Source<'_>,
    analysis: &Analysis,
    stretch: &Stretch,
    threads: usize,
    progress: &dyn Progress,
) -> Vec<(usize, MarkedPicture)> {
    let Some(frames) = frames_from(source, stretch) else {
        return Vec::new();
    };
    let is_set = |name: &str| std::env::var_os(name).is_some_and(|value| value == "1");
    let rule_sets = if is_set("SC_TOGETHER") {
        vec![stretch.wanted.clone()]
    } else {
        by_rule_set(&stretch.wanted)
    };
    let threads = if is_set("SC_SHARE") {
        NonZeroUsize::new(threads.div_ceil(rule_sets.len())).unwrap_or(source.threads)
    } else {
        source.threads
    };
    thread::scope(|scope| {
        let (frames_to, workers): (Vec<_>, Vec<_>) = rule_sets
            .into_iter()
            .map(|wanted| {
                let (frame_to, frames) = mpsc::sync_channel(FRAMES_AHEAD);
                let worker = scope.spawn(move || mark(analysis, &wanted, &frames, threads));
                (frame_to, worker)
            })
            .unzip();
        for frame in frames.take_while(|frame| frame.timestamp().pts <= stretch.to.pts) {
            let frame = Arc::new(frame);
            for frame_to in &frames_to {
                // A count that ended early has hung up.
                let _ = frame_to.send(Arc::clone(&frame));
            }
            progress.frame();
        }
        drop(frames_to);
        workers.into_iter().flat_map(joined).collect()
    })
}

/// `wanted` in one list for each rule set, in the order the rule sets come first.
fn by_rule_set(wanted: &[Wanted]) -> Vec<Vec<Wanted>> {
    let mut lists: Vec<Vec<Wanted>> = Vec::new();
    for wanted in wanted {
        let id = wanted.failure.rule_set.id;
        match lists
            .iter_mut()
            .find(|list| list[0].failure.rule_set.id == id)
        {
            Some(list) => list.push(wanted.clone()),
            None => lists.push(vec![wanted.clone()]),
        }
    }
    lists
}

/// Counts `frames` for the failures `wanted` of one rule set and gives their pictures, as
/// [`count_again`] does.
fn mark(
    analysis: &Analysis,
    wanted: &[Wanted],
    frames: &Receiver<Arc<Frame>>,
    threads: NonZeroUsize,
) -> Vec<(usize, MarkedPicture)> {
    let Ok(mut marker) = Marker::new(
        analysis.viewing_condition,
        analysis.format,
        threads,
        wanted.iter().map(|wanted| wanted.failure).collect(),
    ) else {
        return Vec::new();
    };
    let mut pictures: Vec<Option<Scaled>> = wanted.iter().map(|_| None).collect();
    for frame in frames {
        if marker.push(&frame).is_err() {
            return Vec::new();
        }
        for (picture, wanted) in pictures.iter_mut().zip(wanted) {
            if wanted.failure.failure.start.timestamp == frame.timestamp() {
                *picture = Some(scaled(&frame));
            }
        }
    }
    crate::times::at(&format!(
        "counted {:?}",
        wanted
            .iter()
            .map(|w| (w.failure.rule_set.short_name, w.failure.failure.start.frame))
            .collect::<Vec<_>>()
    ));
    let frame_pixels = u64::from(analysis.format.width) * u64::from(analysis.format.height);
    let mut png_scratch = Vec::new();
    wanted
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
        .collect()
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
fn frames_from(source: &Source<'_>, stretch: &Stretch) -> Option<impl Iterator<Item = Frame>> {
    let open =
        || PresentedVideo::open_with(source.path, source.options, Presentation::StoredPictures);
    let mut video = open().ok()?;
    let mut sought = None;
    if stretch.from.pts > source.first.pts {
        sought = video.seek_replay_from(stretch.from);
        if sought.is_none() {
            let last = stretch.wanted.last()?.failure.failure.start.frame;
            if last > READ_FROM_THE_START {
                return None;
            }
            video = open().ok()?;
        }
    }
    let mut frames = sought
        .into_iter()
        .chain(video.map_while(Result::ok))
        .peekable();
    let mut on_screen = frames.next()?;
    while let Some(next) = frames.next_if(|next| next.timestamp().pts <= stretch.from.pts) {
        on_screen = next;
    }
    Some(std::iter::once(on_screen).chain(frames))
}

#[cfg(test)]
mod tests {
    use super::{Stretch, Wanted, stretches, ticks_at_least};
    use seizurecheck_core::analysis::{Analyzer, Bounds, Limit, ToMark};
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use seizurecheck_core::rule_set::{ITU_R_BT1702_3, NHK_JBA_2020, RuleSet, TRACE_2024};
    use seizurecheck_core::time_range::Seconds;
    use seizurecheck_core::viewing_condition::ViewingCondition;
    use std::num::NonZeroU64;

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
    fn a_time_becomes_at_least_as_many_ticks() {
        let seconds = |numerator, denominator| {
            Seconds::new(numerator, NonZeroU64::new(denominator).expect("not 0"))
        };
        assert_eq!(ticks_at_least(seconds(2, 1), at(0)), 60);
        assert_eq!(ticks_at_least(seconds(66, 1_000), at(0)), 2);
        assert_eq!(ticks_at_least(seconds(0, 1), at(0)), 0);
    }
}
