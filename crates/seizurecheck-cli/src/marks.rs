//! The marked pictures of the HTML report: the first frame of a failure with the pixels over the
//! limit in white.
//!
//! The analysis keeps no picture of the pixels it counts. For the first failures of each rule set
//! the frames before the failure are decoded and counted once more, from when the first worker of the
//! replay has ended, and only when an HTML report is written. Why:
//! `docs/adr/0511-the-report-marks-the-pixels-over-the-limit-from-a-second-count.md` and
//! `docs/adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md`.

use std::cell::Cell;
use std::cmp::Reverse;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use seizurecheck_core::analysis::{
    Analysis, Bounds, Failure, FlashFailures, FrameArea, Limit, MarkedPixels, Marker, SecondCount,
    ToMark,
};
use seizurecheck_core::frame::{Frame, FrameFormat, Timestamp};
use seizurecheck_core::time_range::Seconds;
use seizurecheck_core::viewing_condition::ViewingCondition;
use seizurecheck_decode::{Options, Presentation, PresentedVideo};
use seizurecheck_report::{Mark, MarkPicture, MarkedPicture, NotMarked, TwoAreas};

use crate::mapping::Entry;
use crate::run::replay_decode_threads;
use crate::steps::Progress;
use crate::stills::{Scaled, encode_scaled, outline_for, scaled};

/// How many failures of each rule set get a marked picture.
const MARKED_FAILURES: NonZeroU32 = NonZeroU32::new(3).expect("three is above 0");

/// Where the decoder cannot seek, the last frame up to which it reads the file from the start
/// instead: about half a minute of video.
const READ_FROM_THE_START: u64 = 1_000;

/// The bytes set aside for each pixel of a frame and each stretch that is counted at the same time. At
/// most about 250 were measured, in 1080p with 8 bits for each sample. More bits can take more.
const BYTES_PER_PIXEL: u64 = 400;

/// How many threads draw what an early count found by the time the report is written.
const DRAWING: usize = 4;

/// How long such a thread waits for the next result before it looks whether it should give up.
const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// The file as the analysis read it.
#[derive(Clone, Copy)]
pub(super) struct Source<'a> {
    pub(super) path: &'a Path,
    pub(super) options: &'a Options,
    /// The timestamp of the first frame.
    pub(super) first: Timestamp,
    pub(super) threads: NonZeroUsize,
    /// How many stretches are counted at the same time at most, each on this share of the threads.
    pub(super) at_once: NonZeroUsize,
    /// How the analysis read the frames.
    pub(super) format: FrameFormat,
    pub(super) viewing_condition: ViewingCondition,
}

impl Source<'_> {
    /// The memory a count can take, on the safe side.
    pub(super) fn bytes_to_count(&self) -> u64 {
        let pixels = u64::from(self.format.width) * u64::from(self.format.height);
        let at_once = u64::try_from(self.at_once.get()).unwrap_or(u64::MAX);
        (pixels * BYTES_PER_PIXEL).saturating_mul(at_once)
    }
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
    /// The failures, each with its place in the list of all.
    wanted: Vec<(usize, ToMark)>,
}

/// What a second count gave for one failure.
enum Counted {
    /// The pixels over the limit and the picture of its first frame.
    Pixels(MarkedPixels, Scaled),
    /// The count is too far from the analysis, and would be another time. The flash area it found.
    Differs(Option<FrameArea>),
    /// The frames were not all counted, because of an error or because the count was stopped.
    Incomplete,
}

/// What the report shows of the pixels over the limit, before any frame is counted once more.
pub(super) struct Plan {
    marks: Vec<Mark>,
    wanted: Vec<Wanted>,
}

/// Plans a mark for each failure that `analysis` found in the frames as decoded, which `entries`
/// holds in the report's words. The report lists `before` failures of each rule set ahead of them.
/// `one_display` says whether the file was measured with the light of
/// one display.
pub(super) fn plan(
    analysis: &Analysis,
    entries: &[Entry],
    before: &[usize],
    one_display: bool,
) -> Plan {
    let mut marks = Vec::new();
    let mut wanted = Vec::new();
    for ((result, entry), before) in analysis.results.iter().zip(entries).zip(before) {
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
                            NotMarked::NotCountedAgain(None)
                        }
                    },
                }
            } else {
                NotMarked::SeveralDisplays
            };
            marks.push(Mark {
                rule_set: entry.result.id.clone(),
                failure: before + index,
                picture: Err(reason).into(),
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

    /// Counts the frames before the failures to mark once more and gives the mark of every failure.
    pub(super) fn carry_out(mut self, source: &Source<'_>, progress: &dyn Progress) -> Vec<Mark> {
        if !self.wanted.is_empty() {
            progress.pass("counting the marked pixels", None, 95);
            let failures: Vec<ToMark> = self.wanted.iter().map(|wanted| wanted.failure).collect();
            let counted = count(source, &failures, &|| progress.frame());
            self.draw(counted, source.format);
        }
        self.marks
    }

    /// Gives each failure to mark its picture in frames of `format`, from the pixels `counted`, or
    /// says how far apart the counts are.
    fn draw(&mut self, counted: Vec<Counted>, format: FrameFormat) {
        let mut png_scratch = Vec::new();
        for (wanted, found) in self.wanted.drain(..).zip(counted) {
            if let Some(picture) = drawn(&wanted, found, format, &mut png_scratch) {
                self.marks[wanted.mark].picture = picture.into();
            }
        }
    }

    /// The marks for a report that is written while their pixels are counted, and that count.
    /// `ahead` is one that was begun before the analysis ended.
    pub(super) fn beside_the_report(mut self, ahead: Option<CountAhead>) -> (Vec<Mark>, LateCount) {
        let mut late = Vec::new();
        for wanted in self.wanted {
            let picture = MarkPicture::default();
            self.marks[wanted.mark].picture = picture.clone();
            late.push((wanted, picture));
        }
        let count = LateCount {
            wanted: late,
            ahead,
            frames: Arc::default(),
        };
        (self.marks, count)
    }
}

/// A count of the marked pixels that runs while the report is written. However it ends, each mark gets
/// its picture or the reason why it has none, because the writer of the report waits for it. Why:
/// `docs/adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md`.
pub(super) struct LateCount {
    wanted: Vec<(Wanted, MarkPicture)>,
    ahead: Option<CountAhead>,
    frames: Arc<AtomicU64>,
}

impl LateCount {
    /// How many frames were counted after the analysis so far, not by a count begun before.
    pub(super) fn frames(&self) -> Arc<AtomicU64> {
        Arc::clone(&self.frames)
    }

    /// The work of this count on the file of `source`, for a thread that outlives `source`. It gives up
    /// when its flag says so. A panic in it costs its pictures and never the verdict.
    pub(super) fn into_work(
        self,
        source: &Source<'_>,
    ) -> impl FnOnce(&AtomicBool) + Send + use<> + 'static {
        let (path, options) = (source.path.to_owned(), source.options.clone());
        let Source {
            first,
            threads,
            at_once,
            format,
            viewing_condition,
            ..
        } = *source;
        move |stop| {
            let source = Source {
                path: &path,
                options: &options,
                first,
                threads,
                at_once,
                format,
                viewing_condition,
            };
            // Dropping the count gives each mark that is still open its reason.
            drop(catch_unwind(AssertUnwindSafe(|| {
                self.carry_out(&source, stop);
            })));
            options.plane_pool.clear();
        }
    }

    fn carry_out(mut self, source: &Source<'_>, stop: &AtomicBool) {
        let failures: Vec<ToMark> = self
            .wanted
            .iter()
            .map(|(wanted, _)| wanted.failure)
            .collect();
        if let Some(ahead) = self.ahead.take()
            && ahead.is_of(&failures)
        {
            self.draw_from(&ahead, source.format, stop);
        }
        count_each(
            source,
            self.still_open(stretches(&failures, source.first)),
            stop,
            &|_| (),
            &|| {
                self.frames.fetch_add(1, Ordering::Relaxed);
            },
            &|place, counted| self.draw(place, counted, source.format, &mut Vec::new()),
        );
    }

    /// Those of `stretches` with a mark that has nothing yet. Each stays whole, because all failures in
    /// it say what is counted.
    fn still_open(&self, mut stretches: Vec<Stretch>) -> Vec<Stretch> {
        let open = |&(place, _): &(usize, ToMark)| self.wanted[place].1.get().is_none();
        stretches.retain(|stretch| stretch.wanted.iter().any(open));
        stretches
    }

    /// Draws what `ahead` finds as soon as it is there, until it ends.
    fn draw_from(&self, ahead: &CountAhead, format: FrameFormat, stop: &AtomicBool) {
        let draw = || {
            let mut png_scratch = Vec::new();
            while !stop.load(Ordering::Relaxed) {
                let next = ahead
                    .counted
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .recv_timeout(LOOK_AGAIN);
                match next {
                    Ok((place, counted)) => self.draw(place, counted, format, &mut png_scratch),
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        thread::scope(|scope| {
            for _ in 1..DRAWING {
                // Without a thread the others draw its pictures too.
                let _ = thread::Builder::new().spawn_scoped(scope, draw);
            }
            draw();
        });
    }

    /// Gives the mark at `place` its picture, unless an earlier count did.
    fn draw(&self, place: usize, counted: Counted, format: FrameFormat, png_scratch: &mut Vec<u8>) {
        let (wanted, picture) = &self.wanted[place];
        if picture.get().is_none()
            && let Some(drawn) = drawn(wanted, counted, format, png_scratch)
        {
            picture.set(drawn);
        }
    }
}

impl Drop for LateCount {
    fn drop(&mut self) {
        for (_, picture) in &self.wanted {
            // One that is there already stays.
            picture.set(Err(NotMarked::NotCountedAgain(None)));
        }
    }
}

/// The marked picture of `wanted` in frames of `format`, or how far apart the counts are. `None`
/// when its frames were not all counted.
fn drawn(
    wanted: &Wanted,
    found: Counted,
    format: FrameFormat,
    png_scratch: &mut Vec<u8>,
) -> Option<Result<MarkedPicture, NotMarked>> {
    let failure = &wanted.failure.failure;
    let check = failure.at_start;
    let areas = |found: FrameArea| TwoAreas {
        check: check.area_pixels,
        second_count: found.area_pixels,
        in_window: failure.window.is_some(),
    };
    match found {
        Counted::Pixels(pixels, picture) => {
            let area = pixels.area();
            let areas = (area != check).then(|| areas(area));
            draw(
                format,
                wanted.outline,
                &pixels,
                areas,
                &picture,
                png_scratch,
            )
            .map(Ok)
        }
        Counted::Differs(area) => Some(Err(NotMarked::NotCountedAgain(area.map(areas)))),
        Counted::Incomplete => None,
    }
}

/// How many workers of the replay have ended and given back their memory. Each leaves room for one
/// stretch of the count.
#[derive(Debug, Default)]
pub(super) struct Ended {
    workers: Mutex<usize>,
    another: Condvar,
}

impl Ended {
    /// One more worker has ended.
    pub(super) fn one_more(&self) {
        let mut workers = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        *workers = workers.saturating_add(1);
        self.another.notify_all();
    }

    /// The replay is over, however many workers it had.
    pub(super) fn all(&self) {
        *self.workers.lock().unwrap_or_else(PoisonError::into_inner) = usize::MAX;
        self.another.notify_all();
    }

    /// Waits until more than `workers` have ended.
    fn wait_for_more_than(&self, workers: usize) {
        let ended = self.workers.lock().unwrap_or_else(PoisonError::into_inner);
        drop(
            self.another
                .wait_while(ended, |ended| *ended <= workers)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

/// A count of the marked pixels that starts when a worker of the replay has ended. The failures to mark
/// are known since the first pass, which finishes its counts of flashes. Dropping it stops the count. Why:
/// `docs/adr/0675-marked-pixels-are-counted-in-the-place-of-ended-replay-workers.md`.
pub(super) struct CountAhead {
    failures: Vec<ToMark>,
    stop: Arc<AtomicBool>,
    ended: Arc<Ended>,
    /// What was counted, each with the place of its failure.
    counted: Mutex<mpsc::Receiver<(usize, Counted)>>,
    thread: Option<JoinHandle<()>>,
}

impl CountAhead {
    /// Starts to count the pixels of the failures to mark among `found`, or gives `None` when there
    /// is nothing to mark or no thread for it. Each stretch counted at the same time waits for one
    /// more worker in `ended`.
    pub(super) fn start(
        source: &Source<'_>,
        found: &[FlashFailures],
        ended: &Arc<Ended>,
    ) -> Option<Self> {
        let failures: Vec<ToMark> = found.iter().flat_map(first_to_mark).collect();
        if failures.is_empty() {
            return None;
        }
        let room = Arc::clone(ended);
        let stop = Arc::new(AtomicBool::new(false));
        let (path, options) = (source.path.to_owned(), source.options.clone());
        let (source, wanted) = (*source, failures.clone());
        let Source {
            first,
            threads,
            at_once,
            format,
            viewing_condition,
            ..
        } = source;
        let stopped = Arc::clone(&stop);
        let (give, results) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("marks".to_owned())
            .spawn(move || {
                let source = Source {
                    path: &path,
                    options: &options,
                    first,
                    threads,
                    at_once,
                    format,
                    viewing_condition,
                };
                count_each(
                    &source,
                    stretches(&wanted, first),
                    &stopped,
                    &|lane| room.wait_for_more_than(lane),
                    &|| (),
                    &|place, counted| drop(give.send((place, counted))),
                );
            })
            .ok()?;
        Some(Self {
            failures,
            stop,
            ended: Arc::clone(ended),
            counted: Mutex::new(results),
            thread: Some(thread),
        })
    }

    /// Whether the count is of `failures`, in this order.
    fn is_of(&self, failures: &[ToMark]) -> bool {
        self.failures.len() == failures.len()
            && self
                .failures
                .iter()
                .zip(failures)
                .all(|(counted, wanted)| counted.counts_as(wanted))
    }
}

impl Drop for CountAhead {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.ended.all();
        if let Some(thread) = self.thread.take() {
            // A count that failed costs nothing: the marks are counted again.
            drop(thread.join());
        }
    }
}

/// The failures of `found` that get a marked picture.
fn first_to_mark(found: &FlashFailures) -> impl Iterator<Item = ToMark> {
    let (rule_set, numbers) = (found.rule_set, found.numbers);
    let most = usize::try_from(MARKED_FAILURES.get()).expect("a small number");
    found
        .failures
        .iter()
        .filter(|failure| why_uncountable(failure).is_none())
        .take(most)
        .map(move |&failure| ToMark {
            rule_set,
            numbers,
            failure,
        })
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
                picture: Err(NotMarked::FoundInFields).into(),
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

/// The frames to count for each of `failures`, with those that overlap in one stretch. No stretch
/// starts before `first`, the first frame of the file.
fn stretches(failures: &[ToMark], first: Timestamp) -> Vec<Stretch> {
    let mut wanted: Vec<(usize, ToMark)> = failures.iter().copied().enumerate().collect();
    wanted.sort_by_key(|(_, wanted)| wanted.failure.start.frame);
    let mut stretches: Vec<Stretch> = Vec::new();
    for wanted in wanted {
        let margins = wanted.1.margins();
        let start = wanted.1.failure.start.timestamp;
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
pub(super) fn ticks_at_least(seconds: Seconds, at: Timestamp) -> i64 {
    let ticks = u128::from(seconds.numerator()) * u128::from(at.time_base.denominator());
    let per_second = u128::from(seconds.denominator().get()) * u128::from(at.time_base.numerator());
    i64::try_from(ticks.div_ceil(per_second)).unwrap_or(i64::MAX)
}

/// Counts the frames before `failures` once more and gives what that found, in their order.
/// `counted` hears of every frame.
fn count(source: &Source<'_>, failures: &[ToMark], counted: &(dyn Fn() + Sync)) -> Vec<Counted> {
    let found: Vec<Counted> = failures.iter().map(|_| Counted::Incomplete).collect();
    let found = Mutex::new(found);
    count_each(
        source,
        stretches(failures, source.first),
        &AtomicBool::new(false),
        &|_| (),
        counted,
        &|place, counted| {
            found.lock().unwrap_or_else(PoisonError::into_inner)[place] = counted;
        },
    );
    found.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// Counts the frames of `stretches`, several at the same time, until `stop` says to give up. Each of
/// those has a number from 0 and calls `begin` with it before its first stretch. `counted` hears of
/// every frame. `give` gets what was counted for a failure and its place as soon as its stretch is
/// over.
fn count_each(
    source: &Source<'_>,
    mut stretches: Vec<Stretch>,
    stop: &AtomicBool,
    begin: &(dyn Fn(usize) + Sync),
    counted: &(dyn Fn() + Sync),
    give: &(dyn Fn(usize, Counted) + Sync),
) {
    let lanes = source.at_once.get().min(stretches.len());
    if lanes == 0 {
        return;
    }
    // The longest first, or the others would wait for it at the end.
    stretches.sort_by_key(|stretch| Reverse(stretch.to.pts - stretch.from.pts));
    let mut options = source.options.clone();
    if source.at_once > NonZeroUsize::MIN {
        // The pictures that decoder threads hold are counted for the readers of the replay.
        options.decode_threads = options.decode_threads.min(replay_decode_threads(
            source.at_once.get(),
            source.threads.get(),
        ));
    }
    // The share of one worker of the replay, also when there are fewer stretches: other workers can
    // still run.
    let share = Source {
        options: &options,
        threads: NonZeroUsize::new(source.threads.get() / source.at_once)
            .unwrap_or(NonZeroUsize::MIN),
        ..*source
    };
    let next = AtomicUsize::new(0);
    let lane = |number| {
        begin(number);
        while !stop.load(Ordering::Relaxed)
            && let Some(stretch) = stretches.get(next.fetch_add(1, Ordering::Relaxed))
        {
            let found = count_again(&share, stretch, stop, counted);
            for (&(place, _), found) in stretch.wanted.iter().zip(found) {
                give(place, found);
            }
        }
    };
    thread::scope(|scope| {
        // Without a thread the others count its stretches too.
        let others: Vec<_> = (1..lanes)
            .map_while(|number| {
                let lane = &lane;
                thread::Builder::new()
                    .spawn_scoped(scope, move || lane(number))
                    .ok()
            })
            .collect();
        lane(0);
        for other in others {
            // The scope would pass a panic on in words of its own.
            other
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        }
    });
}

/// Counts the frames of `stretch` once more and gives what that found for each of its failures, in
/// their order, or nothing when they can't be read or `stop` said to give up. Whatever goes wrong here
/// costs a picture and no verdict. `counted` hears of every frame.
fn count_again(
    source: &Source<'_>,
    stretch: &Stretch,
    stop: &AtomicBool,
    counted: &dyn Fn(),
) -> Vec<Counted> {
    let Ok(mut marker) = Marker::new(
        source.viewing_condition,
        source.format,
        source.threads,
        stretch.wanted.iter().map(|&(_, wanted)| wanted).collect(),
    ) else {
        return Vec::new();
    };
    let failed = Cell::new(false);
    let Some(frames) = frames_from(source, stretch, stop, &failed) else {
        return Vec::new();
    };
    let mut pictures: Vec<Option<Scaled>> = stretch.wanted.iter().map(|_| None).collect();
    for frame in frames.take_while(|frame| frame.timestamp().pts <= stretch.to.pts) {
        if stop.load(Ordering::Relaxed) || marker.push(&frame).is_err() {
            return Vec::new();
        }
        counted();
        for (picture, (_, wanted)) in pictures.iter_mut().zip(&stretch.wanted) {
            if wanted.failure.start.timestamp == frame.timestamp() {
                *picture = Some(scaled(&frame));
            }
        }
    }
    marker
        .finish()
        .into_iter()
        .zip(pictures)
        .map(|counted| match counted {
            (SecondCount::Marked(pixels), Some(picture)) => Counted::Pixels(pixels, picture),
            _ if failed.get() => Counted::Incomplete,
            (SecondCount::TooFar(area), _) => Counted::Differs(Some(area)),
            _ => Counted::Differs(None),
        })
        .collect()
}

/// The marked picture of a failure in frames of `format`.
fn draw(
    format: FrameFormat,
    outline: Bounds,
    pixels: &MarkedPixels,
    areas: Option<TwoAreas>,
    picture: &Scaled,
    png_scratch: &mut Vec<u8>,
) -> Option<MarkedPicture> {
    let (width, height) = (picture.image.width, picture.image.height);
    let marked = scaled_marks(pixels, format, picture);
    let shown = Scaled {
        image: picture.image.with_marked_pixels(&marked),
        factor: picture.factor,
    };
    Some(MarkedPicture {
        width,
        height,
        data_uri: encode_scaled(&shown, png_scratch).data_uri,
        outline: outline_for(outline, width, height, shown.factor),
        pixels: pixels.pixels(),
        areas,
        frame_pixels: NonZeroU64::new(u64::from(format.width) * u64::from(format.height))?,
        transitions: pixels.transitions(),
    })
}

/// For each pixel of `picture`, whether any pixel of the frame that it stands for is marked, so
/// that a small marked area does not vanish.
fn scaled_marks(pixels: &MarkedPixels, format: FrameFormat, picture: &Scaled) -> Vec<bool> {
    let size = |value: u32| usize::try_from(value).expect("a frame fits in memory");
    let (width, height) = (size(format.width), size(format.height));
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
/// cannot be reached without reading much of the file again, or `stop` says to give up on the way
/// there. An error of the decoder ends them, and `failed` then says so.
fn frames_from(
    source: &Source<'_>,
    stretch: &Stretch,
    stop: &AtomicBool,
    failed: &Cell<bool>,
) -> Option<impl Iterator<Item = Frame>> {
    let open =
        || PresentedVideo::open_with(source.path, source.options, Presentation::StoredPictures);
    let mut video = open().ok()?;
    let mut sought = None;
    if stretch.from.pts > source.first.pts {
        sought = video.seek_replay_from(stretch.from);
        if sought.is_none() {
            let last = stretch.wanted.last()?.1.failure.start.frame;
            if last > READ_FROM_THE_START {
                return None;
            }
            video = open().ok()?;
        }
    }
    let mut frames = sought
        .into_iter()
        .chain(video.map_while(|frame| {
            failed.set(frame.is_err());
            frame.ok()
        }))
        .peekable();
    let mut on_screen = frames.next()?;
    while let Some(next) = frames.next_if(|next| next.timestamp().pts <= stretch.from.pts) {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        on_screen = next;
    }
    Some(std::iter::once(on_screen).chain(frames))
}

#[cfg(test)]
mod tests {
    use super::{
        CountAhead, Counted, Ended, LateCount, Plan, Source, Stretch, Wanted, count, count_each,
        scaled, stretches, ticks_at_least,
    };
    use crate::fingerprint::{Input, PendingUnchanged};
    use seizurecheck_core::analysis::{Analyzer, Limit, Marker, SecondCount, ToMark};
    use seizurecheck_core::colour::{ColourDescription, Matrix, Primaries, Range, Transfer};
    use seizurecheck_core::frame::{
        BitDepth, FieldOrder, Frame, FrameFormat, Pixels, TimeBase, Timestamp,
    };
    use seizurecheck_core::rule_set::{
        FlashKind, ITU_R_BT1702_3, NHK_JBA_2020, Numbers, RuleSet, TRACE_2024,
    };
    use seizurecheck_core::time_range::Seconds;
    use seizurecheck_core::viewing_condition::ViewingCondition;
    use seizurecheck_decode::{Options, Presentation, PresentedVideo};
    use seizurecheck_report::{Mark, MarkPicture, NotMarked};
    use std::num::{NonZeroU64, NonZeroUsize};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Condvar, Mutex, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    /// How long a test waits for what should come at once.
    const LIMIT: Duration = Duration::from_secs(30);

    fn at(pts: i64) -> Timestamp {
        Timestamp {
            pts,
            time_base: TimeBase::new(1, 30).expect("a time base"),
        }
    }

    fn format() -> FrameFormat {
        FrameFormat {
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
        }
    }

    /// Thirty frames that are black and white in turn.
    fn flash() -> impl Iterator<Item = Frame> {
        (0..30).map(|index| {
            let level = if index % 2 == 0 { 0 } else { 255 };
            Frame::new(
                format(),
                at(index),
                Pixels::PackedRgb(vec![level; 8 * 8 * 3]),
            )
            .expect("a frame")
        })
    }

    /// The failure of [`flash`] under `ITU_R_BT1702_3`.
    fn failure_of_the_flash() -> ToMark {
        let mut analyzer = Analyzer::new(&[ITU_R_BT1702_3], ViewingCondition::Default, format())
            .expect("a format to analyse");
        for frame in flash() {
            analyzer.push(&frame).expect("frames in order");
        }
        let analysis = analyzer.finish().expect("some frames");
        ToMark {
            rule_set: ITU_R_BT1702_3,
            numbers: analysis.results[0].numbers,
            failure: analysis.results[0].failures[0],
        }
    }

    /// A failure of `rule_set` that starts at frame `start`, taken from an analysis of a flash.
    fn wanted(rule_set: &RuleSet, start: i64) -> ToMark {
        let mut wanted = failure_of_the_flash();
        wanted.rule_set = *rule_set;
        wanted.failure.start.timestamp = at(start);
        wanted.failure.start.frame = u64::try_from(start).expect("a frame number");
        wanted
    }

    /// What a count of [`flash`] gives.
    fn counted() -> Counted {
        let mut marker = Marker::new(
            ViewingCondition::Default,
            format(),
            NonZeroUsize::MIN,
            vec![failure_of_the_flash()],
        )
        .expect("a format to analyse");
        for frame in flash() {
            marker.push(&frame).expect("frames in order");
        }
        let SecondCount::Marked(pixels) = marker.finish().remove(0) else {
            panic!("the pixels of the flash");
        };
        Counted::Pixels(pixels, scaled(&flash().next().expect("a frame")))
    }

    /// A count of `failures` that `gives` what it found once it knows whether it was stopped.
    fn ahead(
        failures: &[ToMark],
        gives: impl FnOnce(&AtomicBool) -> Vec<Counted> + Send + 'static,
    ) -> CountAhead {
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let (give, results) = mpsc::channel();
        CountAhead {
            failures: failures.to_vec(),
            stop,
            ended: Arc::default(),
            counted: Mutex::new(results),
            thread: Some(thread::spawn(move || {
                let found = gives(&stopped);
                // The latest stretch can be over first.
                for found in found.into_iter().enumerate().rev() {
                    drop(give.send(found));
                }
            })),
        }
    }

    #[test]
    fn a_wait_ends_when_enough_workers_have_ended_or_the_replay_is_over() {
        let ended = Arc::new(Ended::default());
        let (sender, went_on) = mpsc::channel();
        for lane in 0..3 {
            let (ended, sender) = (Arc::clone(&ended), sender.clone());
            thread::spawn(move || {
                ended.wait_for_more_than(lane);
                sender.send(lane)
            });
        }
        let soon = Duration::from_millis(50);
        assert!(went_on.recv_timeout(soon).is_err(), "no worker has ended");
        for lane in 0..2 {
            ended.one_more();
            assert_eq!(went_on.recv_timeout(LIMIT), Ok(lane));
            assert!(went_on.recv_timeout(soon).is_err(), "{lane}: too many");
        }
        ended.all();
        assert_eq!(went_on.recv_timeout(LIMIT), Ok(2));
        ended.one_more();
        ended.wait_for_more_than(9);
    }

    /// A video of 50 frames at 25 a second with a damaged one after 0.8 seconds and no flash, and its
    /// first frame.
    fn damaged() -> (PathBuf, Frame) {
        let media = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seizurecheck-decode/tests/fixtures/media/damaged-data-ffv1-at-frame-21.mkv");
        let options = Options::default();
        let first = PresentedVideo::open_with(&media, &options, Presentation::StoredPictures)
            .expect("the fixture opens")
            .next()
            .expect("a frame")
            .expect("the first frame is whole");
        (media, first)
    }

    /// A failure that begins `tenths` of a second after the frame `first`.
    fn failure_after(first: &Frame, tenths: u64) -> ToMark {
        let seconds = Seconds::new(tenths, NonZeroU64::new(10).expect("not 0"));
        let mut failure = failure_of_the_flash();
        failure.failure.start.timestamp = Timestamp {
            pts: first.timestamp().pts + ticks_at_least(seconds, first.timestamp()),
            ..first.timestamp()
        };
        failure
    }

    /// The file at `path` with frames like `first`, for one stretch at a time on one thread.
    fn source<'a>(path: &'a Path, options: &'a Options, first: &Frame) -> Source<'a> {
        Source {
            path,
            options,
            first: first.timestamp(),
            threads: NonZeroUsize::MIN,
            at_once: NonZeroUsize::MIN,
            format: *first.format(),
            viewing_condition: ViewingCondition::Default,
        }
    }

    #[test]
    fn a_count_that_an_error_ends_is_not_one_that_differs() {
        let (media, first) = damaged();
        let outcome = |path: &Path, tenths| {
            let options = Options::default();
            let source = source(path, &options, &first);
            match count(&source, &[failure_after(&first, tenths)], &|| ())[..] {
                [Counted::Pixels(..)] => "marked",
                [Counted::Differs(_)] => "differs",
                [Counted::Incomplete] => "not counted",
                _ => "not one failure",
            }
        };
        assert_eq!(outcome(&media, 4), "differs");
        assert_eq!(outcome(&media, 12), "not counted");
        assert_eq!(outcome(Path::new("no such file"), 4), "not counted");
    }

    /// The count of `failures` for a report, with the place each mark gets its picture in.
    fn late(failures: &[ToMark], ahead: Option<CountAhead>) -> (Vec<MarkPicture>, LateCount) {
        let pictures: Vec<MarkPicture> = failures.iter().map(|_| MarkPicture::default()).collect();
        let wanted = failures
            .iter()
            .zip(&pictures)
            .map(|(&failure, picture)| {
                let wanted = Wanted {
                    failure,
                    outline: failure.failure.bounds,
                    mark: 0,
                };
                (wanted, picture.clone())
            })
            .collect();
        let count = LateCount {
            wanted,
            ahead,
            frames: Arc::default(),
        };
        (pictures, count)
    }

    /// A count that did not come out the same would not come out the same another time.
    #[test]
    fn a_count_ahead_that_differs_is_not_repeated() {
        let (media, first) = damaged();
        let options = Options::default();
        let frames_after = |found: fn() -> Counted, stop| {
            let failures = [failure_after(&first, 4)];
            let begun_before = ahead(&failures, move |_| vec![found()]);
            let (pictures, count) = late(&failures, Some(begun_before));
            let frames = count.frames();
            count.into_work(&source(&media, &options, &first))(&AtomicBool::new(stop));
            // The video has no flash, so no count gives the pixels of one.
            assert!(matches!(
                pictures[0].get(),
                Some(Err(NotMarked::NotCountedAgain(_)))
            ));
            frames.load(Ordering::Relaxed)
        };
        assert_eq!(frames_after(|| Counted::Differs(None), false), 0);
        assert!(frames_after(|| Counted::Incomplete, false) > 0);
        assert_eq!(frames_after(|| Counted::Incomplete, true), 0, "stopped");
    }

    #[test]
    fn only_stretches_with_an_open_mark_are_counted_again() {
        let failures = [900, 905, 2_000, 3_000].map(|frame| wanted(&ITU_R_BT1702_3, frame));
        let (pictures, count) = late(&failures, None);
        for place in [0, 2] {
            pictures[place].set(Err(NotMarked::NotCountedAgain(None)));
        }
        // The first two failures share a stretch.
        let open = count.still_open(stretches(&failures, at(0)));
        assert_eq!(spans(&open), [(808, 905, 2), (2_908, 3_000, 1)]);
    }

    /// The second count found nothing, and that costs no verdict.
    #[test]
    fn a_panic_in_the_count_beside_the_report_leaves_the_last_look_at_the_file() {
        let (media, first) = damaged();
        let input = Input::read(&media, NonZeroUsize::MIN, None).expect("read");
        let failures = [failure_after(&first, 4)];
        // There is no second failure to draw.
        let too_many = ahead(&failures, |_| vec![Counted::Incomplete, counted()]);
        let (pictures, count) = late(&failures, Some(too_many));
        let work = count.into_work(&source(&media, &Options::default(), &first));
        PendingUnchanged::start_after(&media, &input, work)
            .finish()
            .expect("the file is the same");
        assert_eq!(
            pictures[0].get(),
            Some(&Err(NotMarked::NotCountedAgain(None)))
        );
    }

    /// Which of two failures got a marked picture from `ahead`, a count of them begun before. What it
    /// left out is counted in a file that is not there.
    fn said_beside_the_report(
        ahead: impl FnOnce(&[ToMark]) -> Option<CountAhead>,
        stop: bool,
    ) -> [bool; 2] {
        let failures = [wanted(&ITU_R_BT1702_3, 900), wanted(&TRACE_2024, 2_000)];
        let mark = |rule_set: &str| Mark {
            rule_set: rule_set.to_owned(),
            failure: 0,
            picture: MarkPicture::default(),
        };
        let plan = Plan {
            // The first one has nothing to count.
            marks: vec![
                Mark {
                    picture: Err(NotMarked::Pattern).into(),
                    ..mark("wcag-2-2-sc-2-3-1")
                },
                mark("itu-r-bt1702-3"),
                mark("trace-2024"),
            ],
            wanted: failures
                .iter()
                .zip([1, 2])
                .map(|(&failure, mark)| Wanted {
                    failure,
                    outline: failure.failure.bounds,
                    mark,
                })
                .collect(),
        };
        let (marks, count) = plan.beside_the_report(ahead(&failures));
        assert_eq!(marks[0].picture.get(), Some(&Err(NotMarked::Pattern)));
        assert!(marks[1..].iter().all(|mark| mark.picture.get().is_none()));
        let options = Options::default();
        let source = Source {
            path: Path::new("no such file"),
            options: &options,
            first: at(0),
            threads: NonZeroUsize::new(4).expect("not 0"),
            at_once: NonZeroUsize::MIN,
            format: format(),
            viewing_condition: ViewingCondition::Default,
        };
        let work = count.into_work(&source);
        let ends = catch_unwind(AssertUnwindSafe(|| work(&AtomicBool::new(stop))));
        assert!(ends.is_ok(), "a count costs no more than a picture");
        [&marks[1], &marks[2]].map(|mark| match mark.picture.get() {
            Some(Ok(_)) => true,
            Some(Err(reason)) => {
                assert_eq!(*reason, NotMarked::NotCountedAgain(None));
                false
            }
            None => panic!("the writer of the report would wait for ever"),
        })
    }

    #[test]
    fn a_report_gets_the_pictures_of_a_count_begun_before() {
        let whole = |failures: &[ToMark]| Some(ahead(failures, |_| vec![counted(), counted()]));
        assert_eq!(said_beside_the_report(whole, false), [true, true]);
    }

    #[test]
    fn a_count_ahead_is_used_only_for_the_failures_it_is_of() {
        type Change = fn(&mut Vec<ToMark>);
        let changes: [(&str, Change); 9] = [
            ("one less", |failures| failures.truncate(1)),
            ("another order", |failures| failures.reverse()),
            ("a later start", |failures| {
                failures[1] = wanted(&TRACE_2024, 2_001);
            }),
            ("another rule set", |failures| {
                failures[1] = wanted(&ITU_R_BT1702_3, 2_000);
            }),
            ("another limit", |failures| {
                failures[1].failure.limit = Limit::RelaxedFlashes;
            }),
            ("another area", |failures| {
                failures[1].failure.at_start.area_pixels -= 1;
            }),
            ("another kind", |failures| {
                failures[1].failure.kind = FlashKind::Red;
            }),
            ("another red", |failures| {
                failures[1].failure.synchronized_red = true;
            }),
            ("other numbers", |failures| {
                failures[1].numbers = Numbers::Hdr;
            }),
        ];
        for (name, change) in changes {
            let of_others = |failures: &[ToMark]| {
                let mut others = failures.to_vec();
                change(&mut others);
                // It is told to stop at once. Its pixels come later, and no mark may get them.
                Some(ahead(&others, |stopped| {
                    let begun = Instant::now();
                    while !stopped.load(Ordering::Relaxed) && begun.elapsed() < LIMIT {
                        thread::yield_now();
                    }
                    vec![counted(), counted()]
                }))
            };
            let said = said_beside_the_report(of_others, false);
            assert_eq!(said, [false, false], "{name}");
        }
    }

    #[test]
    fn a_mark_never_stays_open_however_its_count_ends() {
        assert_eq!(said_beside_the_report(|_| None, false), [false, false]);
        let partly =
            |failures: &[ToMark]| Some(ahead(failures, |_| vec![Counted::Incomplete, counted()]));
        assert_eq!(said_beside_the_report(partly, false), [false, true]);
        let failed = |failures: &[ToMark]| Some(ahead(failures, |_| panic!("the count failed")));
        assert_eq!(said_beside_the_report(failed, false), [false, false]);
        // It counts until it is told to stop.
        let endless = |failures: &[ToMark]| {
            Some(ahead(failures, |stopped| {
                while !stopped.load(Ordering::Relaxed) {
                    thread::yield_now();
                }
                vec![Counted::Incomplete, Counted::Incomplete]
            }))
        };
        assert_eq!(said_beside_the_report(endless, true), [false, false]);
    }

    #[test]
    fn a_count_that_nobody_carries_out_leaves_no_mark_open() {
        let (pictures, count) = late(&[failure_of_the_flash()], None);
        drop(count);
        assert_eq!(
            pictures[0].get(),
            Some(&Err(NotMarked::NotCountedAgain(None)))
        );
    }

    /// Four failures so far apart that each has a stretch of its own.
    fn far_apart() -> [ToMark; 4] {
        [900, 2_000, 3_000, 4_000].map(|frame| wanted(&ITU_R_BT1702_3, frame))
    }

    /// Begins the count of `failures` in a file that is not there, three stretches at once.
    fn begin_counting(failures: &[ToMark], begin: &(dyn Fn(usize) + Sync)) {
        let source = Source {
            path: Path::new("no such file"),
            options: &Options::default(),
            first: at(0),
            threads: NonZeroUsize::new(8).expect("not 0"),
            at_once: NonZeroUsize::new(3).expect("not 0"),
            format: format(),
            viewing_condition: ViewingCondition::Default,
        };
        count_each(
            &source,
            stretches(failures, source.first),
            &AtomicBool::new(false),
            begin,
            &|| panic!("no frame could be read"),
            &|_, _| panic!("no frame could be counted"),
        );
    }

    #[test]
    fn as_many_stretches_are_counted_at_once_as_asked_for() {
        let (begun, another) = (Mutex::new(Vec::new()), Condvar::new());
        begin_counting(&far_apart(), &|lane| {
            let mut begun = begun.lock().expect("no panic");
            begun.push(lane);
            another.notify_all();
            // Held back, or one lane could be done before the next one begins.
            drop(another.wait_timeout_while(begun, LIMIT, |begun| begun.len() < 3));
        });
        let mut begun = begun.into_inner().expect("no panic");
        begun.sort_unstable();
        assert_eq!(begun, [0, 1, 2]);
        // No more than there are stretches.
        begin_counting(&far_apart()[..1], &|lane| assert_eq!(lane, 0));
    }

    #[test]
    fn a_panic_beside_other_stretches_reaches_the_caller() {
        for broken in 0..3 {
            let count = || {
                begin_counting(&far_apart(), &|lane| {
                    assert_ne!(lane, broken, "a broken lane");
                });
            };
            let panic = catch_unwind(AssertUnwindSafe(count)).expect_err("a panic");
            let words = panic.downcast_ref::<String>().expect("words");
            assert!(words.contains("a broken lane"), "lane {broken}: {words}");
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
        let far = stretches(&[wanted(&ITU_R_BT1702_3, 900)], at(0));
        assert_eq!(spans(&far), [(808, 900, 1)]);
        let near = stretches(&[wanted(&ITU_R_BT1702_3, 20)], at(5));
        assert_eq!(spans(&near), [(5, 20, 1)]);
        // Trace waits for the frames of its synchrony interval.
        let [trace] = &stretches(&[wanted(&TRACE_2024, 900)], at(0))[..] else {
            panic!("one stretch");
        };
        assert!(trace.from.pts < 838 && trace.to.pts > 900);
    }

    #[test]
    fn failures_whose_stretches_overlap_are_counted_together() {
        // How long relaxed flashes lasted takes a longer look back.
        let mut lasting = wanted(&NHK_JBA_2020, 910);
        let start = lasting.failure.start;
        lasting.failure.limit = Limit::RelaxedDuration {
            since: start,
            until: start,
        };
        let joined = stretches(
            &[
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
